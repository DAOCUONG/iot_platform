// API Key Authentication Module

use crate::api::routes::AppState;
use crate::db::ApiKey;
use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::Json,
};
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::sync::Arc;

/// Generate a new API key
pub fn generate_api_key() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let random = rand_simple();
    format!("iot_{:x}{:x}", timestamp, random)
}

fn rand_simple() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    RandomState::new().build_hasher().finish()
}

/// Hash the API key for storage
pub fn hash_api_key(key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Verify an API key against stored hash
pub fn verify_key_hash(key: &str, stored_hash: &str) -> bool {
    hash_api_key(key) == stored_hash
}

/// Extract API key from request headers
pub fn extract_api_key(headers: &axum::http::HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            if v.starts_with("ApiKey ") {
                Some(v[7..].to_string())
            } else {
                None
            }
        })
}

/// Authenticate request using API key
pub async fn authenticate_request(
    state: &Arc<AppState>,
    headers: &axum::http::HeaderMap,
) -> Result<Option<ApiKey>, StatusCode> {
    let key = extract_api_key(headers).ok_or(StatusCode::UNAUTHORIZED)?;

    let key_hash = hash_api_key(&key);

    let api_key = tokio::task::spawn_blocking({
        let state = state.clone();
        let key_hash = key_hash.clone();
        move || state.db.get_api_key_by_hash(&key_hash)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if let Some(ref api_key) = api_key {
        // Check if expired
        if let Some(expires_at) = api_key.expires_at {
            if expires_at < Utc::now().timestamp() {
                return Err(StatusCode::UNAUTHORIZED);
            }
        }

        // Update last used
        let _ = tokio::task::spawn_blocking({
            let state = state.clone();
            let api_key_id = api_key.id.clone();
            move || state.db.update_api_key_last_used(&uuid::Uuid::parse_str(&api_key_id).unwrap_or_default())
        });
    }

    Ok(api_key)
}

/// Check if API key has required permission
pub fn has_permission(api_key: &ApiKey, required_permission: &str) -> bool {
    api_key.permissions
        .split(',')
        .any(|p| p.trim() == required_permission || p.trim() == "*")
}

// ============== AUTHENTICATION MIDDLEWARE ==============

use crate::api::jwt;
use axum::{
    body::Body,
    http::Request,
    middleware::Next,
    response::Response,
};

/// Auth middleware that checks for valid API key or JWT token
pub async fn auth_middleware(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
    next: Next,
) -> Result<Response, StatusCode> {
    // Skip auth for public endpoints
    let path = request.uri().path();
    let public_paths = [
        "/health",
        "/v1/auth/api-keys",  // Allow creating API keys
        "/v1/auth/jwt",       // Allow creating JWT
        "/v1/auth/verify",
        "/v1/auth/jwt/verify",
        "/api/auth/login",
        "/api/auth/callback",
        "/api/auth/session",
    ];

    if public_paths.iter().any(|p| path.starts_with(p)) {
        return Ok(next.run(request).await);
    }

    // Try JWT first
    if let Some(token) = jwt::extract_jwt(request.headers()) {
        if let Ok(claims) = jwt::verify_jwt(&token) {
            // JWT is valid, continue
            let mut request = request;
            request.extensions_mut().insert(jwt::AuthContext {
                user_id: Some(claims.sub.clone()),
                entity_type: claims.entity_type.clone(),
                permissions: claims.permissions.clone(),
                auth_type: "jwt".to_string(),
            });
            return Ok(next.run(request).await);
        }
    }

    // Try API key
    if let Some(key) = extract_api_key(request.headers()) {
        let key_hash = hash_api_key(&key);

        let api_key = tokio::task::spawn_blocking({
            let state = state.clone();
            move || state.db.get_api_key_by_hash(&key_hash)
        })
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::UNAUTHORIZED)?;

        // Check if expired
        if let Some(expires_at) = api_key.expires_at {
            if expires_at < Utc::now().timestamp() {
                return Err(StatusCode::UNAUTHORIZED);
            }
        }

        // Check if revoked
        if api_key.revoked {
            return Err(StatusCode::UNAUTHORIZED);
        }

        // Update last used
        let state = state.clone();
        let api_key_id = api_key.id.clone();
        tokio::spawn(async move {
            let _ = tokio::task::spawn_blocking({
                let state = state.clone();
                move || {
                    if let Ok(uuid) = uuid::Uuid::parse_str(&api_key_id) {
                        let _ = state.db.update_api_key_last_used(&uuid);
                    }
                }
            }).await;
        });

        // Add API key info to request extensions
        let mut request = request;
        request.extensions_mut().insert(api_key);

        return Ok(next.run(request).await);
    }

    Err(StatusCode::UNAUTHORIZED)
}

// ============== AUTH API HANDLERS ==============

use crate::api::profiles::ApiResponse;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub description: Option<String>,
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub permissions: String,
    pub expires_at: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct ApiKeyResponse {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub permissions: String,
    pub expires_at: Option<i64>,
    pub last_used_at: Option<i64>,
    pub created_at: i64,
    pub revoked: bool,
}

#[derive(Debug, Serialize)]
pub struct CreateApiKeyResponse {
    pub api_key: ApiKeyResponse,
    pub plain_key: String,
}

pub async fn create_api_key(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateApiKeyRequest>,
) -> std::result::Result<Json<ApiResponse<CreateApiKeyResponse>>, StatusCode> {
    let id = Uuid::new_v4();
    let plain_key = generate_api_key();
    let key_hash = hash_api_key(&plain_key);

    state
        .db
        .create_api_key(
            &id,
            &key_hash,
            &req.name,
            req.description.as_deref(),
            &req.entity_type,
            req.entity_id.as_deref(),
            &req.permissions,
            req.expires_at,
        )
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let response = CreateApiKeyResponse {
        api_key: ApiKeyResponse {
            id: id.to_string(),
            name: req.name,
            description: req.description,
            entity_type: req.entity_type,
            entity_id: req.entity_id,
            permissions: req.permissions,
            expires_at: req.expires_at,
            last_used_at: None,
            created_at: Utc::now().timestamp(),
            revoked: false,
        },
        plain_key,
    };

    Ok(Json(ApiResponse::ok(response)))
}

pub async fn list_api_keys(
    State(state): State<Arc<AppState>>,
    Query(params): Query<ApiKeyListParams>,
) -> std::result::Result<Json<ApiResponse<Vec<ApiKeyResponse>>>, StatusCode> {
    let keys = state
        .db
        .list_api_keys(params.entity_type.as_deref(), params.entity_id.as_deref())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let response: Vec<ApiKeyResponse> = keys
        .into_iter()
        .map(|k| ApiKeyResponse {
            id: k.id,
            name: k.name,
            description: k.description,
            entity_type: k.entity_type,
            entity_id: k.entity_id,
            permissions: k.permissions,
            expires_at: k.expires_at,
            last_used_at: k.last_used_at,
            created_at: k.created_at,
            revoked: k.revoked,
        })
        .collect();

    Ok(Json(ApiResponse::ok(response)))
}

#[derive(Debug, Deserialize)]
pub struct ApiKeyListParams {
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
}

pub async fn revoke_api_key(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<String>,
) -> std::result::Result<Json<ApiResponse<()>>, StatusCode> {
    let uuid = Uuid::parse_str(&key_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let revoked = state
        .db
        .revoke_api_key(&uuid)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if revoked {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

pub async fn delete_api_key(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<String>,
) -> std::result::Result<Json<ApiResponse<()>>, StatusCode> {
    let uuid = Uuid::parse_str(&key_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deleted = state
        .db
        .delete_api_key(&uuid)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

/// Verify API key endpoint (for testing)
pub async fn verify_key(
    State(state): State<Arc<AppState>>,
) -> std::result::Result<Json<ApiResponse<ApiKeyResponse>>, StatusCode> {
    // This would be used with middleware in production
    // For now, just return unauthorized
    Err(StatusCode::UNAUTHORIZED)
}

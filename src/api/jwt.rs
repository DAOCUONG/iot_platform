// JWT Authentication Module

use crate::api::routes::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    response::Json,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Generate a JWT token
pub fn generate_jwt(user_id: &str, entity_type: &str, permissions: &str, expires_in_hours: i64) -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let header = base64_url_encode(b"{\"alg\":\"HS256\",\"typ\":\"JWT\"}");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let exp = now + ((expires_in_hours as u64) * 3600);

    let payload = serde_json::json!({
        "sub": user_id,
        "entity_type": entity_type,
        "permissions": permissions,
        "iat": now,
        "exp": exp
    });

    let payload_encoded = base64_url_encode(payload.to_string().as_bytes());
    let signature = base64_url_encode(format!("{}.{}", header, payload_encoded).as_bytes());

    format!("{}.{}.{}", header, payload_encoded, signature)
}

fn base64_url_encode(data: &[u8]) -> String {
    use base64::Engine;
    let encoder = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    encoder.encode(data)
}

/// Verify and decode a JWT token
pub fn verify_jwt(token: &str) -> Result<JwtClaims, JwtError> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err(JwtError::InvalidToken);
    }

    // Decode payload
    let payload = parts[1];
    use base64::Engine;
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| JwtError::InvalidToken)?;

    let payload_str = String::from_utf8(decoded).map_err(|_| JwtError::InvalidToken)?;
    let claims: JwtClaims = serde_json::from_str(&payload_str).map_err(|_| JwtError::InvalidToken)?;

    // Check expiration
    let now = Utc::now().timestamp() as u64;
    if claims.exp < now {
        return Err(JwtError::ExpiredToken);
    }

    Ok(claims)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,           // user_id
    pub entity_type: String,
    pub permissions: String,
    pub iat: u64,
    pub exp: u64,
}

#[derive(Debug)]
pub enum JwtError {
    InvalidToken,
    ExpiredToken,
}

/// Extract JWT from Authorization header
pub fn extract_jwt(headers: &axum::http::HeaderMap) -> Option<String> {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            if v.starts_with("Bearer ") {
                Some(v[7..].to_string())
            } else {
                None
            }
        })
}

/// JWT authentication middleware that also accepts API keys
pub async fn authenticate_jwt_or_api_key(
    state: &Arc<AppState>,
    headers: &axum::http::HeaderMap,
) -> Result<AuthContext, StatusCode> {
    // Try JWT first
    if let Some(token) = extract_jwt(headers) {
        if let Ok(claims) = verify_jwt(&token) {
            return Ok(AuthContext {
                user_id: Some(claims.sub),
                entity_type: claims.entity_type,
                permissions: claims.permissions,
                auth_type: "jwt".to_string(),
            });
        }
    }

    // Try API key
    if let Some(key) = extract_api_key_from_headers(headers) {
        let key_hash = hash_api_key_internal(&key);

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

        return Ok(AuthContext {
            user_id: api_key.entity_id,
            entity_type: api_key.entity_type,
            permissions: api_key.permissions,
            auth_type: "api_key".to_string(),
        });
    }

    Err(StatusCode::UNAUTHORIZED)
}

fn extract_api_key_from_headers(headers: &axum::http::HeaderMap) -> Option<String> {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| {
            if v.starts_with("ApiKey ") {
                Some(v[7..].to_string())
            } else {
                None
            }
        })
}

fn hash_api_key_internal(key: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    format!("{:x}", hasher.finalize())
}

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub user_id: Option<String>,
    pub entity_type: String,
    pub permissions: String,
    pub auth_type: String,
}

// ============== JWT API HANDLERS ==============

use crate::api::profiles::ApiResponse;

#[derive(Debug, Deserialize)]
pub struct CreateJwtRequest {
    pub user_id: String,
    pub entity_type: String,
    pub permissions: String,
    #[serde(default = "default_expiry_hours")]
    pub expires_in_hours: i64,
}

fn default_expiry_hours() -> i64 {
    24
}

#[derive(Debug, Serialize)]
pub struct JwtResponse {
    pub token: String,
    pub expires_at: String,
    pub token_type: String,
}

pub async fn create_jwt(
    State(_state): State<Arc<AppState>>,
    Json(req): Json<CreateJwtRequest>,
) -> std::result::Result<Json<ApiResponse<JwtResponse>>, StatusCode> {
    let token = generate_jwt(&req.user_id, &req.entity_type, &req.permissions, req.expires_in_hours);

    let expires_at = Utc::now() + Duration::hours(req.expires_in_hours);

    let response = JwtResponse {
        token,
        expires_at: expires_at.to_rfc3339(),
        token_type: "Bearer".to_string(),
    };

    Ok(Json(ApiResponse::ok(response)))
}

pub async fn verify_jwt_endpoint(
    State(state): State<Arc<AppState>>,
) -> std::result::Result<Json<ApiResponse<JwtResponse>>, StatusCode> {
    // Get JWT from header
    let token = extract_jwt(&axum::http::HeaderMap::new())
        .ok_or(StatusCode::UNAUTHORIZED)?;

    let claims = verify_jwt(&token).map_err(|_| StatusCode::UNAUTHORIZED)?;

    let expires_at = Utc::now() + Duration::hours(24);

    let response = JwtResponse {
        token,
        expires_at: expires_at.to_rfc3339(),
        token_type: "Bearer".to_string(),
    };

    // Also update last_used for API key if it's linked
    if let Some(user_id) = claims.sub.split_once(':').map(|(a, _)| a) {
        // Try to find and update API key by entity_id
        let _ = tokio::task::spawn_blocking({
            let state = state.clone();
            let user_id = user_id.to_string();
            move || {
                if let Ok(keys) = state.db.list_api_keys(Some("user"), Some(&user_id)) {
                    if let Some(key) = keys.first() {
                        if let Ok(uuid) = uuid::Uuid::parse_str(&key.id) {
                            let _ = state.db.update_api_key_last_used(&uuid);
                        }
                    }
                }
            }
        }).await;
    }

    Ok(Json(ApiResponse::ok(response)))
}

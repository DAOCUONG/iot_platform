// User API handlers

use crate::api::routes::AppState;
use crate::api::profiles::ApiResponse;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

type ApiResult<T> = std::result::Result<Json<T>, StatusCode>;

// ============== REQUEST/RESPONSE TYPES ==============

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub name: String,
    pub password: Option<String>,
    #[serde(default = "default_role")]
    pub role: String,
}

fn default_role() -> String {
    "user".to_string()
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub name: Option<String>,
    pub role: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePasswordRequest {
    pub old_password: Option<String>,
    pub new_password: String,
}

#[derive(Debug, Serialize)]
pub struct UserResponse {
    pub id: String,
    pub email: String,
    pub name: String,
    pub role: String,
    pub status: String,
    pub last_login_at: Option<i64>,
    pub created_at: i64,
}

impl From<crate::db::User> for UserResponse {
    fn from(u: crate::db::User) -> Self {
        UserResponse {
            id: u.id,
            email: u.email,
            name: u.name,
            role: u.role,
            status: u.status,
            last_login_at: u.last_login_at,
            created_at: u.created_at,
        }
    }
}

// ============== USER HANDLERS ==============

pub async fn create_user(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateUserRequest>,
) -> ApiResult<ApiResponse<UserResponse>> {
    let id = Uuid::new_v4();

    // Hash password if provided
    let password_hash = req.password.map(|p| hash_password(&p));

    state
        .db
        .create_user(&id, &req.email, &req.name, password_hash.as_deref(), &req.role)
        .map_err(|e| {
            if e.to_string().contains("UNIQUE constraint") {
                StatusCode::CONFLICT
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        })?;

    let user = UserResponse {
        id: id.to_string(),
        email: req.email,
        name: req.name,
        role: req.role,
        status: "active".to_string(),
        last_login_at: None,
        created_at: chrono::Utc::now().timestamp(),
    };

    Ok(Json(ApiResponse::ok(user)))
}

pub async fn list_users(
    State(state): State<Arc<AppState>>,
) -> ApiResult<ApiResponse<Vec<UserResponse>>> {
    let users = state
        .db
        .list_users()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let users: Vec<UserResponse> = users.into_iter().map(|u| u.into()).collect();

    Ok(Json(ApiResponse::ok(users)))
}

pub async fn get_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> ApiResult<ApiResponse<UserResponse>> {
    let uuid = Uuid::parse_str(&user_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    let user = state
        .db
        .get_user(&uuid)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(user.into())))
}

pub async fn update_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Json(req): Json<UpdateUserRequest>,
) -> ApiResult<ApiResponse<UserResponse>> {
    let uuid = Uuid::parse_str(&user_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Get current user
    let current = state
        .db
        .get_user(&uuid)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let name = req.name.unwrap_or(current.name);
    let role = req.role.unwrap_or(current.role);

    state
        .db
        .update_user(&uuid, &name, &role)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let updated = state
        .db
        .get_user(&uuid)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(updated.into())))
}

pub async fn delete_user(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&user_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    let deleted = state
        .db
        .delete_user(&uuid)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

pub async fn update_password(
    State(state): State<Arc<AppState>>,
    Path(user_id): Path<String>,
    Json(req): Json<UpdatePasswordRequest>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&user_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Verify old password if provided
    if let Some(old_pwd) = req.old_password {
        let user = state
            .db
            .get_user(&uuid)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;

        if let Some(stored_hash) = &user.password_hash {
            if !verify_password(&old_pwd, stored_hash) {
                return Err(StatusCode::UNAUTHORIZED);
            }
        }
    }

    let new_hash = hash_password(&req.new_password);
    state
        .db
        .update_user_password(&uuid, &new_hash)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(())))
}

// ============== PASSWORD HELPERS ==============

use sha2::{Digest, Sha256};

fn hash_password(password: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(password.as_bytes());
    // Add salt in production!
    format!("{:x}", hasher.finalize())
}

fn verify_password(password: &str, hash: &str) -> bool {
    hash_password(password) == hash
}

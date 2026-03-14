// API routes - Complete APIs from requirement.md

use crate::api::auth;
use crate::api::handlers;
use crate::api::historian;
use crate::api::jwt;
use crate::api::profiles;
use crate::api::users;
use crate::db::Database;
use crate::mqtt::MqttPublisher;
use crate::storage::{TimeSeriesStore, Wal};
use axum::{
    routing::{get, post, delete, patch, put},
    Router,
};
use std::sync::Arc;

/// Unified application state
#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Database>,
    pub timeseries: Option<Arc<TimeSeriesStore>>,
    pub wal: Option<Arc<Wal>>,
    pub mqtt: Arc<MqttPublisher>,
}

/// Create the API router with shared state
/// Create router without MQTT forwarding (for historian-centric mode)
pub fn create_router(db: Arc<Database>) -> Router {
    create_router_with_mqtt(None, None, db, MqttPublisher::new())
}

/// Create router with MQTT forwarding enabled
pub fn create_router_with_mqtt(
    wal: Option<Arc<Wal>>,
    timeseries: Option<Arc<TimeSeriesStore>>,
    db: Arc<Database>,
    mqtt: MqttPublisher,
) -> Router {
    let mqtt = Arc::new(mqtt);

    let state = Arc::new(AppState {
        db: db.clone(),
        timeseries,
        wal,
        mqtt: mqtt.clone(),
    });

    // Build the protected router (requires API key)
    let protected = Router::new()
        // Users
        .route("/v1/users", post(users::create_user))
        .route("/v1/users", get(users::list_users))
        .route("/v1/users/{user_id}", get(users::get_user))
        .route("/v1/users/{user_id}", patch(users::update_user))
        .route("/v1/users/{user_id}", delete(users::delete_user))
        .route("/v1/users/{user_id}/password", put(users::update_password))

        // Events & Stats
        .route("/api/v1/events", get(handlers::query_events))
        .route("/api/v1/stats", get(handlers::get_stats))

        // Sites (7.2)
        .route("/v1/sites", post(profiles::create_site))
        .route("/v1/sites", get(profiles::list_sites))
        .route("/v1/sites/{site_id}", get(profiles::get_site))
        .route("/v1/sites/{site_id}", patch(profiles::update_site))
        .route("/v1/sites/{site_id}", delete(profiles::delete_site))
        .route("/v1/sites/{site_id}/health", get(profiles::get_site_health))

        // Gateways (7.3)
        .route("/v1/gateways", post(profiles::create_gateway))
        .route("/v1/gateways", get(profiles::list_gateways))
        .route("/v1/gateways/{gateway_id}", get(profiles::get_gateway))
        .route("/v1/gateways/{gateway_id}", patch(profiles::update_gateway))
        .route("/v1/gateways/{gateway_id}", delete(profiles::delete_gateway))
        .route("/v1/gateways/{gateway_id}/status", get(profiles::get_gateway_status))
        .route("/v1/gateways/{gateway_id}/events", get(profiles::get_gateway_events))
        .route("/v1/gateways/{gateway_id}/devicemaps", put(profiles::update_devicemaps))
        .route("/v1/gateways/{gateway_id}/opcsubscriptions", put(profiles::update_opcsubscriptions))
        .route("/v1/gateways/{gateway_id}/discover", post(profiles::discover_opcua))
        .route("/v1/gateways/{gateway_id}/firmware", post(profiles::trigger_firmware_update))

        // Profiles (7.4)
        .route("/v1/profiles", post(profiles::create_profile))
        .route("/v1/profiles", get(profiles::list_profiles))
        .route("/v1/profiles/{profile_id}", get(profiles::get_profile))
        .route("/v1/profiles/{profile_id}", patch(profiles::update_profile))
        .route("/v1/profiles/{profile_id}", delete(profiles::delete_profile))
        .route("/v1/profiles/{profile_id}/capabilities", post(profiles::add_capability))
        .route("/v1/profiles/{profile_id}/capabilities/{capability_id}", patch(profiles::update_capability))

        // Devices (7.5)
        .route("/v1/devices", post(profiles::create_device))
        .route("/v1/devices", get(profiles::list_devices))
        .route("/v1/devices/{device_id}", get(profiles::get_device))
        .route("/v1/devices/{device_id}", patch(profiles::update_device))
        .route("/v1/devices/{device_id}", delete(profiles::delete_device))
        .route("/v1/devices/{device_id}/health", get(profiles::get_device_health))
        .route("/v1/devices/{device_id}/commands/{capability}", post(profiles::send_device_command))

        // Credentials (7.6)
        .route("/v1/devices/{device_id}/credentials", post(profiles::create_device_credential))
        .route("/v1/devices/{device_id}/credentials", get(profiles::list_device_credentials))
        .route("/v1/devices/{device_id}/credentials/{credential_id}/revoke", post(profiles::revoke_device_credential))
        .route("/v1/gateways/{gateway_id}/credentials", post(profiles::create_gateway_credential))
        .route("/v1/gateways/{gateway_id}/credentials", get(profiles::list_gateway_credentials))
        .route("/v1/gateways/{gateway_id}/credentials/{credential_id}/revoke", post(profiles::revoke_gateway_credential))

        // Telemetry Ingestion (7.7)
        .route("/v1/ingest/{device_id}", post(handlers::ingest_single))
        .route("/v1/ingest/{device_id}/batch", post(handlers::ingest_batch))

        // Data Query (7.8)
        .route("/v1/data/{device_id}/{capability}", get(handlers::query_data))
        .route("/v1/data/{device_id}/{capability}/latest", get(handlers::query_latest))
        .route("/v1/data/{device_id}/{capability}/stats", get(handlers::query_stats))
        .route("/v1/data/export", post(handlers::create_export))
        .route("/v1/data/export/{export_id}", get(handlers::get_export))

        // Rules (7.9)
        .route("/v1/rules", post(profiles::create_rule))
        .route("/v1/rules", get(profiles::list_rules))
        .route("/v1/rules/{rule_id}", get(profiles::get_rule))
        .route("/v1/rules/{rule_id}", patch(profiles::update_rule))
        .route("/v1/rules/{rule_id}", delete(profiles::delete_rule))
        .route("/v1/rules/{rule_id}/enable", post(profiles::enable_rule))
        .route("/v1/rules/{rule_id}/disable", post(profiles::disable_rule))
        .route("/v1/rules/{rule_id}/simulate", post(profiles::simulate_rule))
        .route("/v1/rules/validate", post(profiles::validate_rule))
        .route("/v1/rules/instances", get(profiles::list_rule_instances))
        .route("/v1/rules/instances/active", get(profiles::list_active_instances))
        .route("/v1/rules/instances/{instance_id}", get(profiles::get_rule_instance))
        .route("/v1/rules/instances/{instance_id}/acknowledge", post(profiles::acknowledge_instance))

        // Historian API (protected)
        .route("/api/sites", get(historian::sites_list))
        .route("/api/sites/{site_id}", get(historian::sites_detail))
        .route("/api/sites/{site_id}/buffer", get(historian::sites_buffer))
        .route("/api/sites/{site_id}/connectivity", get(historian::sites_connectivity))
        .route("/api/tags", get(historian::tags_list))
        .route("/api/tags/{tag_id}", get(historian::tags_detail))
        .route("/api/tags/search", get(historian::tags_search))
        .route("/api/tags/tree", get(historian::tags_tree))
        .route("/api/tags/latest", get(historian::tags_latest))
        .route("/api/storage/tiers", get(historian::storage_tiers))
        .route("/api/storage/archive", get(historian::storage_archive))
        .route("/api/storage/cost", get(historian::storage_cost))
        .route("/api/security/logins", get(historian::security_logins))
        .route("/api/security/certificates", get(historian::security_certificates))
        .route("/api/security/audit", get(historian::security_audit))

        // API Key management (list/revoke/delete protected)
        .route("/v1/auth/api-keys", get(auth::list_api_keys))
        .route("/v1/auth/api-keys/{key_id}/revoke", post(auth::revoke_api_key))
        .route("/v1/auth/api-keys/{key_id}", delete(auth::delete_api_key))
        .route("/v1/auth/verify", get(auth::verify_key))

        // JWT endpoints (protected)
        .route("/v1/auth/jwt", post(jwt::create_jwt))

        .layer(axum::middleware::from_fn_with_state(state.clone(), auth::auth_middleware));

    Router::new()
        // Health (public)
        .route("/health", get(handlers::health))

        // Auth endpoints - public for creation, verify
        .route("/v1/auth/api-keys", post(auth::create_api_key))
        .route("/v1/auth/verify", get(auth::verify_key))

        // JWT endpoint - public for creation
        .route("/v1/auth/jwt", post(jwt::create_jwt))

        // Historian auth endpoints (public)
        .route("/api/auth/login", get(historian::auth_login))
        .route("/api/auth/callback", get(historian::auth_callback))
        .route("/api/auth/session", get(historian::auth_session))
        .route("/api/auth/logout", post(historian::auth_logout))

        // Dashboard (public)
        .route("/api/dashboard/status", get(historian::dashboard_status))
        .route("/api/dashboard/summary", get(historian::dashboard_summary))
        .route("/api/dashboard/problems", get(historian::dashboard_problems))
        .route("/api/dashboard/charts/data-rate", get(historian::dashboard_data_rate_chart))
        .route("/api/dashboard/charts/recording-speed", get(historian::dashboard_recording_speed_chart))

        // Merge protected routes
        .merge(protected)
        .with_state(state)
}

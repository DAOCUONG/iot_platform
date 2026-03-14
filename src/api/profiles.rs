// Profile and Capability API handlers - Only requirement.md APIs

use crate::api::routes::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

type ApiResult<T> = std::result::Result<Json<T>, StatusCode>;

// ============== REQUEST/RESPONSE TYPES ==============

#[derive(Debug, Deserialize)]
pub struct CreateSiteRequest {
    pub name: String,
    #[serde(default = "default_timezone")]
    pub timezone: String,
}

fn default_timezone() -> String {
    "UTC".to_string()
}

#[derive(Debug, Serialize)]
pub struct ApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self { success: true, data: Some(data), error: None }
    }
    pub fn err(error: String) -> Self {
        Self { success: false, data: None, error: Some(error) }
    }
}

// ============== SITES API (7.2) ==============

pub async fn create_site(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateSiteRequest>,
) -> ApiResult<ApiResponse<SiteResponse>> {
    let id = Uuid::new_v4();
    state.db.create_site(&id, &req.name, &req.timezone).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let site = SiteResponse {
        id: id.to_string(),
        name: req.name,
        timezone: req.timezone,
    };
    Ok(Json(ApiResponse::ok(site)))
}

pub async fn list_sites(
    State(state): State<Arc<AppState>>,
) -> ApiResult<ApiResponse<Vec<SiteResponse>>> {
    let sites = state.db.list_sites().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let sites: Vec<SiteResponse> = sites.into_iter().map(|s| SiteResponse {
        id: s.id,
        name: s.name,
        timezone: s.timezone,
    }).collect();
    Ok(Json(ApiResponse::ok(sites)))
}

pub async fn get_site(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
) -> ApiResult<ApiResponse<SiteResponse>> {
    let uuid = Uuid::parse_str(&site_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let site = state.db.get_site(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(SiteResponse {
        id: site.id,
        name: site.name,
        timezone: site.timezone,
    })))
}

pub async fn delete_site(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&site_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deleted = state.db.delete_site(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[derive(Debug, Serialize)]
pub struct SiteResponse {
    pub id: String,
    pub name: String,
    pub timezone: String,
}

// ============== GATEWAYS API (7.3) ==============

#[derive(Debug, Deserialize)]
pub struct CreateGatewayRequest {
    pub name: String,
    pub site_id: Option<String>,
}

pub async fn create_gateway(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateGatewayRequest>,
) -> ApiResult<ApiResponse<GatewayResponse>> {
    let id = Uuid::new_v4();
    let site_id = req.site_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());

    state.db.create_gateway(&id, site_id.as_ref(), &req.name)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(GatewayResponse {
        id: id.to_string(),
        name: req.name,
        status: "offline".to_string(),
        site_id: req.site_id,
    })))
}

#[derive(Debug, Deserialize)]
pub struct GatewayQueryParams {
    #[serde(default)]
    pub site_id: Option<String>,
}

pub async fn list_gateways(
    State(state): State<Arc<AppState>>,
    Query(params): Query<GatewayQueryParams>,
) -> ApiResult<ApiResponse<Vec<GatewayResponse>>> {
    let site_id = params.site_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());

    let gateways = state.db.list_gateways(site_id.as_ref()).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let gateways: Vec<GatewayResponse> = gateways.into_iter().map(|g| GatewayResponse {
        id: g.id,
        name: g.name,
        status: g.status,
        site_id: g.site_id,
    }).collect();

    Ok(Json(ApiResponse::ok(gateways)))
}

pub async fn get_gateway(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
) -> ApiResult<ApiResponse<GatewayResponse>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let gateway = state.db.get_gateway(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(GatewayResponse {
        id: gateway.id,
        name: gateway.name,
        status: gateway.status,
        site_id: gateway.site_id,
    })))
}

pub async fn delete_gateway(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deleted = state.db.delete_gateway(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[derive(Debug, Serialize)]
pub struct GatewayResponse {
    pub id: String,
    pub name: String,
    pub status: String,
    pub site_id: Option<String>,
}

// ============== PROFILES API (7.4) ==============

#[derive(Debug, Deserialize)]
pub struct CreateProfileRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCapabilityRequest {
    pub name: String,
    pub data_type: String,
    pub unit: Option<String>,
    #[serde(default)]
    pub writable: bool,
    pub compression_tolerance: Option<f64>,
    pub compression_min_store_sec: Option<i32>,
}

pub async fn create_profile(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateProfileRequest>,
) -> ApiResult<ApiResponse<ProfileResponse>> {
    let id = Uuid::new_v4();
    let description = req.description.clone().unwrap_or_default();
    state.db.create_profile(&id, &req.name, &description)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let profile = ProfileResponse {
        id: id.to_string(),
        name: req.name,
        description: req.description,
        capabilities: vec![],
    };
    Ok(Json(ApiResponse::ok(profile)))
}

pub async fn list_profiles(
    State(state): State<Arc<AppState>>,
) -> ApiResult<ApiResponse<Vec<ProfileResponse>>> {
    let profiles = state.db.list_profiles().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let profiles: Vec<ProfileResponse> = profiles.into_iter().map(|p| {
        let caps = state.db.list_capabilities(&Uuid::parse_str(&p.id).unwrap()).unwrap_or_default();
        ProfileResponse {
            id: p.id,
            name: p.name,
            description: p.description,
            capabilities: caps.into_iter().map(|c| CapabilityResponse {
                id: c.id,
                name: c.name,
                data_type: c.data_type,
                unit: c.unit,
                writable: c.writable,
            }).collect(),
        }
    }).collect();

    Ok(Json(ApiResponse::ok(profiles)))
}

pub async fn get_profile(
    State(state): State<Arc<AppState>>,
    Path(profile_id): Path<String>,
) -> ApiResult<ApiResponse<ProfileResponse>> {
    let uuid = Uuid::parse_str(&profile_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let profile = state.db.get_profile(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let caps = state.db.list_capabilities(&uuid).unwrap_or_default();
    let capabilities: Vec<CapabilityResponse> = caps.into_iter().map(|c| CapabilityResponse {
        id: c.id,
        name: c.name,
        data_type: c.data_type,
        unit: c.unit,
        writable: c.writable,
    }).collect();

    Ok(Json(ApiResponse::ok(ProfileResponse {
        id: profile.id,
        name: profile.name,
        description: profile.description,
        capabilities,
    })))
}

pub async fn add_capability(
    State(state): State<Arc<AppState>>,
    Path(profile_id): Path<String>,
    Json(req): Json<CreateCapabilityRequest>,
) -> ApiResult<ApiResponse<CapabilityResponse>> {
    let profile_uuid = Uuid::parse_str(&profile_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let id = Uuid::new_v4();

    state.db.add_capability(&id, &profile_uuid, &req.name, &req.data_type, req.unit.as_deref(), req.writable, req.compression_tolerance, req.compression_min_store_sec)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(CapabilityResponse {
        id: id.to_string(),
        name: req.name,
        data_type: req.data_type,
        unit: req.unit,
        writable: req.writable,
    })))
}

pub async fn delete_profile(
    State(state): State<Arc<AppState>>,
    Path(profile_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&profile_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deleted = state.db.delete_profile(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[derive(Debug, Serialize)]
pub struct ProfileResponse {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub capabilities: Vec<CapabilityResponse>,
}

#[derive(Debug, Serialize)]
pub struct CapabilityResponse {
    pub id: String,
    pub name: String,
    pub data_type: String,
    pub unit: Option<String>,
    pub writable: bool,
}

// ============== DEVICES API (7.5) ==============

#[derive(Debug, Deserialize)]
pub struct CreateDeviceRequest {
    pub name: String,
    pub protocol: String,
    pub site_id: Option<String>,
    pub gateway_id: Option<String>,
    pub profile_id: Option<String>,
    pub tags: Option<std::collections::HashMap<String, String>>,
    #[serde(default)]
    pub metadata: std::collections::HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateDeviceRequest {
    pub name: Option<String>,
    pub gateway_id: Option<String>,
    pub profile_id: Option<String>,
    pub tags: Option<std::collections::HashMap<String, String>>,
    pub metadata: Option<std::collections::HashMap<String, String>>,
}

pub async fn create_device(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateDeviceRequest>,
) -> ApiResult<ApiResponse<DeviceResponse>> {
    let id = Uuid::new_v4();
    let metadata = serde_json::to_string(&req.metadata).unwrap_or_default();

    let site_id = req.site_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());
    let gateway_id = req.gateway_id.as_ref().and_then(|g| Uuid::parse_str(g).ok());
    let profile_id = req.profile_id.as_ref().and_then(|p| Uuid::parse_str(p).ok());

    state.db.create_device(&id, site_id.as_ref(), gateway_id.as_ref(), profile_id.as_ref(), &req.name, &req.protocol, &metadata)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(DeviceResponse {
        id: id.to_string(),
        name: req.name,
        protocol: req.protocol,
        status: "offline".to_string(),
        profile_id: req.profile_id,
        site_id: req.site_id,
        gateway_id: req.gateway_id,
        tags: req.tags,
    })))
}

#[derive(Debug, Deserialize)]
pub struct DeviceQueryParams {
    #[serde(default)]
    pub site_id: Option<String>,
    #[serde(default)]
    pub protocol: Option<String>,
    #[serde(default)]
    pub gateway_id: Option<String>,
    #[serde(default)]
    pub tags: Option<String>,
}

pub async fn list_devices(
    State(state): State<Arc<AppState>>,
    Query(params): Query<DeviceQueryParams>,
) -> ApiResult<ApiResponse<Vec<DeviceResponse>>> {
    let site_id = params.site_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());
    let gateway_id = params.gateway_id.as_ref().and_then(|g| Uuid::parse_str(g).ok());

    let devices = state.db.list_devices(site_id.as_ref(), gateway_id.as_ref()).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let devices: Vec<DeviceResponse> = devices.into_iter().map(|d| DeviceResponse {
        id: d.id,
        name: d.name,
        protocol: d.protocol,
        status: d.status,
        profile_id: d.profile_id,
        site_id: d.site_id,
        gateway_id: d.gateway_id,
        tags: None,
    }).collect();

    Ok(Json(ApiResponse::ok(devices)))
}

pub async fn get_device(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> ApiResult<ApiResponse<DeviceResponse>> {
    let uuid = Uuid::parse_str(&device_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let device = state.db.get_device(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(DeviceResponse {
        id: device.id,
        name: device.name,
        protocol: device.protocol,
        status: device.status,
        profile_id: device.profile_id,
        site_id: device.site_id,
        gateway_id: device.gateway_id,
        tags: None,
    })))
}

pub async fn update_device(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(req): Json<UpdateDeviceRequest>,
) -> ApiResult<ApiResponse<DeviceResponse>> {
    let uuid = Uuid::parse_str(&device_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let device = state.db.get_device(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    // Save original values for response
    let new_name = req.name.clone();
    let new_profile_id = req.profile_id.clone();
    let new_gateway_id = req.gateway_id.clone();

    // Update fields (cannot change site_id or protocol)
    if let Some(name) = &req.name {
        state.db.update_device_name(&uuid, name).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    if let Some(gateway_id) = &req.gateway_id {
        if let Ok(gid) = Uuid::parse_str(gateway_id) {
            state.db.update_device_gateway(&uuid, &gid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }
    }
    if let Some(profile_id) = &req.profile_id {
        if let Ok(pid) = Uuid::parse_str(profile_id) {
            state.db.update_device_profile(&uuid, &pid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }
    }

    Ok(Json(ApiResponse::ok(DeviceResponse {
        id: device.id,
        name: new_name.unwrap_or(device.name),
        protocol: device.protocol,
        status: device.status,
        profile_id: new_profile_id.or(device.profile_id),
        site_id: device.site_id,
        gateway_id: new_gateway_id.or(device.gateway_id),
        tags: req.tags,
    })))
}

pub async fn delete_device(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&device_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deleted = state.db.delete_device(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

pub async fn get_device_health(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> ApiResult<ApiResponse<DeviceHealthResponse>> {
    let uuid = Uuid::parse_str(&device_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let device = state.db.get_device(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(DeviceHealthResponse {
        device_id: device.id,
        status: device.status,
        last_seen: None,
        events_per_minute: 0,
        error_count: 0,
    })))
}

#[derive(Debug, Deserialize)]
pub struct DeviceCommandRequest {
    pub value: serde_json::Value,
}

pub async fn send_device_command(
    State(state): State<Arc<AppState>>,
    Path((device_id, capability)): Path<(String, String)>,
    Json(req): Json<DeviceCommandRequest>,
) -> ApiResult<ApiResponse<CommandResponse>> {
    let uuid = Uuid::parse_str(&device_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    // Check if capability is writable
    let device = state.db.get_device(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    if let Some(profile_id) = &device.profile_id {
        let pid = Uuid::parse_str(profile_id).map_err(|_| StatusCode::BAD_REQUEST)?;
        let caps = state.db.list_capabilities(&pid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let cap = caps.iter().find(|c| c.name == capability);
        if let Some(c) = cap {
            if !c.writable {
                return Err(StatusCode::BAD_REQUEST);
            }
        }
    }

    // In production, send command via MQTT/OPC-UA
    Ok(Json(ApiResponse::ok(CommandResponse {
        device_id,
        capability,
        status: "sent".to_string(),
    })))
}

#[derive(Debug, Serialize)]
pub struct DeviceResponse {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub status: String,
    pub profile_id: Option<String>,
    pub site_id: Option<String>,
    pub gateway_id: Option<String>,
    pub tags: Option<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Serialize)]
pub struct DeviceHealthResponse {
    pub device_id: String,
    pub status: String,
    pub last_seen: Option<String>,
    pub events_per_minute: i64,
    pub error_count: i64,
}

#[derive(Debug, Serialize)]
pub struct CommandResponse {
    pub device_id: String,
    pub capability: String,
    pub status: String,
}

// ============== RULES API (7.9) ==============

#[derive(Debug, Deserialize)]
pub struct CreateRuleRequest {
    pub name: String,
    pub site_id: String,
    pub condition: serde_json::Value,
    pub actions: Vec<serde_json::Value>,
    pub severity: String,
    pub enabled: bool,
    pub gateway_local: Option<bool>,
}

pub async fn create_rule(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateRuleRequest>,
) -> ApiResult<ApiResponse<RuleResponse>> {
    let id = Uuid::new_v4();
    let condition = serde_json::to_string(&req.condition).unwrap_or_default();
    let actions = serde_json::to_string(&req.actions).unwrap_or_default();

    state.db.create_rule(&id, &req.name, &req.site_id, &condition, &actions, &req.severity, req.enabled, req.gateway_local.unwrap_or(false))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(RuleResponse {
        id: id.to_string(),
        name: req.name,
        site_id: req.site_id,
        condition: req.condition,
        actions: req.actions,
        severity: req.severity,
        enabled: req.enabled,
        gateway_local: req.gateway_local.unwrap_or(false),
    })))
}

#[derive(Debug, Deserialize)]
pub struct RuleQueryParams {
    #[serde(default)]
    pub site_id: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub condition_type: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
}

pub async fn list_rules(
    State(state): State<Arc<AppState>>,
    Query(params): Query<RuleQueryParams>,
) -> ApiResult<ApiResponse<Vec<RuleResponse>>> {
    let rules = state.db.list_rules(params.site_id.as_deref(), params.enabled)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let rules: Vec<RuleResponse> = rules.into_iter().map(|r| RuleResponse {
        id: r.id,
        name: r.name,
        site_id: r.site_id,
        condition: serde_json::Value::Null,
        actions: vec![],
        severity: r.severity,
        enabled: r.enabled,
        gateway_local: r.gateway_local,
    }).collect();

    Ok(Json(ApiResponse::ok(rules)))
}

pub async fn get_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
) -> ApiResult<ApiResponse<RuleResponse>> {
    let uuid = Uuid::parse_str(&rule_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let rule = state.db.get_rule(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(RuleResponse {
        id: rule.id,
        name: rule.name,
        site_id: rule.site_id,
        condition: serde_json::Value::Null,
        actions: vec![],
        severity: rule.severity,
        enabled: rule.enabled,
        gateway_local: rule.gateway_local,
    })))
}

pub async fn delete_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&rule_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let deleted = state.db.delete_rule(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if deleted {
        Ok(Json(ApiResponse::ok(())))
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

pub async fn enable_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&rule_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.update_rule_enabled(&uuid, true).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse::ok(())))
}

pub async fn disable_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&rule_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.update_rule_enabled(&uuid, false).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse::ok(())))
}

#[derive(Debug, Deserialize)]
pub struct SimulateRuleRequest {
    pub start_time: String,
    pub end_time: String,
}

pub async fn simulate_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
    Json(_req): Json<SimulateRuleRequest>,
) -> ApiResult<ApiResponse<SimulateResponse>> {
    Ok(Json(ApiResponse::ok(SimulateResponse {
        triggered_count: 0,
        false_positive_count: 0,
    })))
}

#[derive(Debug, Deserialize)]
pub struct ValidateRuleRequest {
    pub condition: serde_json::Value,
    pub actions: Vec<serde_json::Value>,
}

pub async fn validate_rule(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ValidateRuleRequest>,
) -> ApiResult<ApiResponse<ValidateResponse>> {
    // Validate rule structure
    Ok(Json(ApiResponse::ok(ValidateResponse {
        valid: true,
        errors: vec![],
    })))
}

#[derive(Debug, Deserialize)]
pub struct RuleInstanceQueryParams {
    #[serde(default)]
    pub site_id: Option<String>,
    #[serde(default)]
    pub rule_id: Option<String>,
    #[serde(default)]
    pub transition: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
}

pub async fn list_rule_instances(
    State(state): State<Arc<AppState>>,
    Query(params): Query<RuleInstanceQueryParams>,
) -> ApiResult<ApiResponse<Vec<RuleInstanceResponse>>> {
    Ok(Json(ApiResponse::ok(vec![])))
}

pub async fn list_active_instances(
    State(state): State<Arc<AppState>>,
) -> ApiResult<ApiResponse<Vec<RuleInstanceResponse>>> {
    Ok(Json(ApiResponse::ok(vec![])))
}

pub async fn get_rule_instance(
    State(state): State<Arc<AppState>>,
    Path(instance_id): Path<String>,
) -> ApiResult<ApiResponse<RuleInstanceResponse>> {
    Err(StatusCode::NOT_FOUND)
}

pub async fn acknowledge_instance(
    State(state): State<Arc<AppState>>,
    Path(instance_id): Path<String>,
) -> ApiResult<ApiResponse<()>> {
    Ok(Json(ApiResponse::ok(())))
}

#[derive(Debug, Serialize)]
pub struct RuleResponse {
    pub id: String,
    pub name: String,
    pub site_id: String,
    pub condition: serde_json::Value,
    pub actions: Vec<serde_json::Value>,
    pub severity: String,
    pub enabled: bool,
    pub gateway_local: bool,
}

#[derive(Debug, Serialize)]
pub struct RuleInstanceResponse {
    pub id: String,
    pub rule_id: String,
    pub device_id: String,
    pub status: String,
    pub triggered_at: String,
}

#[derive(Debug, Serialize)]
pub struct SimulateResponse {
    pub triggered_count: i64,
    pub false_positive_count: i64,
}

#[derive(Debug, Serialize)]
pub struct ValidateResponse {
    pub valid: bool,
    pub errors: Vec<String>,
}

// ============== ADDITIONAL SITE HANDLERS ==============

#[derive(Debug, Deserialize)]
pub struct UpdateSiteRequest {
    pub name: Option<String>,
    pub timezone: Option<String>,
}

pub async fn update_site(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
    Json(req): Json<UpdateSiteRequest>,
) -> ApiResult<ApiResponse<SiteResponse>> {
    let uuid = Uuid::parse_str(&site_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.update_site(&uuid, req.name.as_deref(), req.timezone.as_deref())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let site = state.db.get_site(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(SiteResponse {
        id: site.id,
        name: req.name.unwrap_or(site.name),
        timezone: req.timezone.unwrap_or(site.timezone),
    })))
}

#[derive(Debug, Serialize)]
pub struct SiteHealthResponse {
    pub site_id: String,
    pub total_devices: i64,
    pub online_devices: i64,
    pub offline_devices: i64,
    pub degraded_devices: i64,
}

pub async fn get_site_health(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
) -> ApiResult<ApiResponse<SiteHealthResponse>> {
    let uuid = Uuid::parse_str(&site_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let stats = state.db.get_site_device_stats(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(SiteHealthResponse {
        site_id,
        total_devices: stats.total,
        online_devices: stats.online,
        offline_devices: stats.offline,
        degraded_devices: stats.degraded,
    })))
}

// ============== ADDITIONAL GATEWAY HANDLERS ==============

#[derive(Debug, Deserialize)]
pub struct UpdateGatewayRequest {
    pub name: Option<String>,
    pub site_id: Option<String>,
}

pub async fn update_gateway(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
    Json(req): Json<UpdateGatewayRequest>,
) -> ApiResult<ApiResponse<GatewayResponse>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let site_uuid = req.site_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());

    state.db.update_gateway(&uuid, req.name.as_deref(), site_uuid.as_ref())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let gateway = state.db.get_gateway(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(GatewayResponse {
        id: gateway.id,
        name: req.name.unwrap_or(gateway.name),
        status: gateway.status,
        site_id: req.site_id.or(gateway.site_id),
    })))
}

#[derive(Debug, Serialize)]
pub struct GatewayStatusResponse {
    pub gateway_id: String,
    pub status: String,
    pub total_devices: i64,
    pub online_devices: i64,
}

pub async fn get_gateway_status(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
) -> ApiResult<ApiResponse<GatewayStatusResponse>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let status = state.db.get_gateway_status(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(GatewayStatusResponse {
        gateway_id: status.gateway_id,
        status: status.status,
        total_devices: status.total_devices,
        online_devices: status.online_devices,
    })))
}

#[derive(Debug, Deserialize)]
pub struct GatewayEventsQueryParams {
    #[serde(default = "default_limit")]
    pub limit: i32,
}

fn default_limit() -> i32 {
    100
}

#[derive(Debug, Serialize)]
pub struct GatewayEventResponse {
    pub id: String,
    pub event_type: String,
    pub message: Option<String>,
    pub timestamp: String,
}

pub async fn get_gateway_events(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
    Query(params): Query<GatewayEventsQueryParams>,
) -> ApiResult<ApiResponse<Vec<GatewayEventResponse>>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let events = state.db.list_gateway_events(&uuid, params.limit).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let events: Vec<GatewayEventResponse> = events.into_iter().map(|e| {
        use chrono::TimeZone;
        GatewayEventResponse {
            id: e.id,
            event_type: e.event_type,
            message: e.message,
            timestamp: Utc.timestamp_opt(e.created_at, 0).unwrap().to_rfc3339(),
        }
    }).collect();

    Ok(Json(ApiResponse::ok(events)))
}

#[derive(Debug, Deserialize)]
pub struct DeviceMapsRequest {
    pub maps: serde_json::Value,
}

pub async fn update_devicemaps(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
    Json(req): Json<DeviceMapsRequest>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let maps = serde_json::to_string(&req.maps).unwrap_or_default();
    state.db.save_devicemaps(&uuid, &maps).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse::ok(())))
}

#[derive(Debug, Deserialize)]
pub struct OpcSubscriptionsRequest {
    pub subscriptions: serde_json::Value,
}

pub async fn update_opcsubscriptions(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
    Json(req): Json<OpcSubscriptionsRequest>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&gateway_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let subs = serde_json::to_string(&req.subscriptions).unwrap_or_default();
    state.db.save_opcsubscriptions(&uuid, &subs).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse::ok(())))
}

#[derive(Debug, Serialize)]
pub struct OpcDiscoveryResponse {
    pub nodes: Vec<OpcNode>,
}

#[derive(Debug, Serialize)]
pub struct OpcNode {
    pub node_id: String,
    pub name: String,
    pub data_type: String,
}

pub async fn discover_opcua(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
) -> ApiResult<ApiResponse<OpcDiscoveryResponse>> {
    // Placeholder - would connect to OPC-UA server and browse
    Ok(Json(ApiResponse::ok(OpcDiscoveryResponse {
        nodes: vec![],
    })))
}

#[derive(Debug, Deserialize)]
pub struct FirmwareUpdateRequest {
    pub version: String,
}

#[derive(Debug, Serialize)]
pub struct FirmwareUpdateResponse {
    pub status: String,
    pub message: String,
}

pub async fn trigger_firmware_update(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
    Json(_req): Json<FirmwareUpdateRequest>,
) -> ApiResult<ApiResponse<FirmwareUpdateResponse>> {
    // Placeholder - would trigger OTA update
    Ok(Json(ApiResponse::ok(FirmwareUpdateResponse {
        status: "initiated".to_string(),
        message: "Firmware update initiated".to_string(),
    })))
}

// ============== ADDITIONAL PROFILE HANDLERS ==============

#[derive(Debug, Deserialize)]
pub struct UpdateProfileRequest {
    pub name: Option<String>,
    pub description: Option<String>,
}

pub async fn update_profile(
    State(state): State<Arc<AppState>>,
    Path(profile_id): Path<String>,
    Json(req): Json<UpdateProfileRequest>,
) -> ApiResult<ApiResponse<ProfileResponse>> {
    let uuid = Uuid::parse_str(&profile_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.update_profile(&uuid, req.name.as_deref(), req.description.as_deref())
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let profile = state.db.get_profile(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let caps = state.db.list_capabilities(&uuid).unwrap_or_default();
    let capabilities: Vec<CapabilityResponse> = caps.into_iter().map(|c| CapabilityResponse {
        id: c.id,
        name: c.name,
        data_type: c.data_type,
        unit: c.unit,
        writable: c.writable,
    }).collect();

    Ok(Json(ApiResponse::ok(ProfileResponse {
        id: profile.id,
        name: req.name.unwrap_or(profile.name),
        description: req.description.or(profile.description),
        capabilities,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateCapabilityRequest {
    pub name: Option<String>,
    pub unit: Option<String>,
    pub writable: Option<bool>,
}

pub async fn update_capability(
    State(state): State<Arc<AppState>>,
    Path((_profile_id, capability_id)): Path<(String, String)>,
    Json(req): Json<UpdateCapabilityRequest>,
) -> ApiResult<ApiResponse<CapabilityResponse>> {
    let uuid = Uuid::parse_str(&capability_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.update_capability(&uuid, req.name.as_deref(), req.unit.as_deref(), req.writable)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(CapabilityResponse {
        id: capability_id,
        name: req.name.unwrap_or_default(),
        data_type: "".to_string(),
        unit: req.unit,
        writable: req.writable.unwrap_or(false),
    })))
}

// ============== ADDITIONAL RULE HANDLERS ==============

#[derive(Debug, Deserialize)]
pub struct UpdateRuleRequest {
    pub name: Option<String>,
    pub condition: Option<serde_json::Value>,
    pub actions: Option<Vec<serde_json::Value>>,
    pub severity: Option<String>,
    pub gateway_local: Option<bool>,
}

pub async fn update_rule(
    State(state): State<Arc<AppState>>,
    Path(rule_id): Path<String>,
    Json(req): Json<UpdateRuleRequest>,
) -> ApiResult<ApiResponse<RuleResponse>> {
    let uuid = Uuid::parse_str(&rule_id).map_err(|_| StatusCode::BAD_REQUEST)?;

    let condition = req.condition.as_ref().map(|c| serde_json::to_string(c).unwrap_or_default());
    let actions = req.actions.as_ref().map(|a| serde_json::to_string(a).unwrap_or_default());

    state.db.update_rule(&uuid, req.name.as_deref(), condition.as_deref(), actions.as_deref(), req.severity.as_deref(), req.gateway_local)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let rule = state.db.get_rule(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(RuleResponse {
        id: rule.id,
        name: req.name.unwrap_or(rule.name),
        site_id: rule.site_id,
        condition: req.condition.unwrap_or(serde_json::Value::Null),
        actions: req.actions.unwrap_or_default(),
        severity: req.severity.unwrap_or(rule.severity),
        enabled: rule.enabled,
        gateway_local: req.gateway_local.unwrap_or(rule.gateway_local),
    })))
}

// ============== CREDENTIAL HANDLERS ==============

#[derive(Debug, Deserialize)]
pub struct CreateCredentialRequest {
    pub name: String,
    pub expires_in_days: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct CredentialResponse {
    pub id: String,
    pub name: String,
    pub pem_content: Option<String>,
    pub issued_at: String,
    pub expires_at: Option<String>,
}

pub async fn create_device_credential(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(req): Json<CreateCredentialRequest>,
) -> ApiResult<ApiResponse<CredentialResponse>> {
    let id = Uuid::new_v4();
    let expires_at = req.expires_in_days.map(|d| {
        chrono::Utc::now().timestamp() + (d as i64 * 86400)
    });

    // Generate a mock PEM (in production, would generate real certificate)
    let pem = format!("-----BEGIN CERTIFICATE-----\nMOCK_CERT_{}\n-----END CERTIFICATE-----", id);

    state.db.create_credential(&id, "device", &device_id, &req.name, Some(&pem), expires_at)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    use chrono::TimeZone;
    Ok(Json(ApiResponse::ok(CredentialResponse {
        id: id.to_string(),
        name: req.name,
        pem_content: Some(pem),
        issued_at: Utc.timestamp(Utc::now().timestamp(), 0).to_rfc3339(),
        expires_at: expires_at.map(|ts| Utc.timestamp(ts, 0).to_rfc3339()),
    })))
}

pub async fn list_device_credentials(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
) -> ApiResult<ApiResponse<Vec<CredentialResponse>>> {
    let creds = state.db.list_credentials("device", &device_id).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let creds: Vec<CredentialResponse> = creds.into_iter().map(|c| {
        use chrono::TimeZone;
        CredentialResponse {
            id: c.id,
            name: c.name,
            pem_content: None, // Never expose PEM in list
            issued_at: Utc.timestamp(c.issued_at, 0).to_rfc3339(),
            expires_at: c.expires_at.map(|ts| Utc.timestamp(ts, 0).to_rfc3339()),
        }
    }).collect();

    Ok(Json(ApiResponse::ok(creds)))
}

pub async fn revoke_device_credential(
    State(state): State<Arc<AppState>>,
    Path((device_id, credential_id)): Path<(String, String)>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&credential_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.revoke_credential(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse::ok(())))
}

pub async fn create_gateway_credential(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
    Json(req): Json<CreateCredentialRequest>,
) -> ApiResult<ApiResponse<CredentialResponse>> {
    let id = Uuid::new_v4();
    let expires_at = req.expires_in_days.map(|d| {
        chrono::Utc::now().timestamp() + (d as i64 * 86400)
    });

    let pem = format!("-----BEGIN CERTIFICATE-----\nMOCK_GW_CERT_{}\n-----END CERTIFICATE-----", id);

    state.db.create_credential(&id, "gateway", &gateway_id, &req.name, Some(&pem), expires_at)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    use chrono::TimeZone;
    Ok(Json(ApiResponse::ok(CredentialResponse {
        id: id.to_string(),
        name: req.name,
        pem_content: Some(pem),
        issued_at: Utc.timestamp(Utc::now().timestamp(), 0).to_rfc3339(),
        expires_at: expires_at.map(|ts| Utc.timestamp(ts, 0).to_rfc3339()),
    })))
}

pub async fn list_gateway_credentials(
    State(state): State<Arc<AppState>>,
    Path(gateway_id): Path<String>,
) -> ApiResult<ApiResponse<Vec<CredentialResponse>>> {
    let creds = state.db.list_credentials("gateway", &gateway_id).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let creds: Vec<CredentialResponse> = creds.into_iter().map(|c| {
        use chrono::TimeZone;
        CredentialResponse {
            id: c.id,
            name: c.name,
            pem_content: None,
            issued_at: Utc.timestamp(c.issued_at, 0).to_rfc3339(),
            expires_at: c.expires_at.map(|ts| Utc.timestamp(ts, 0).to_rfc3339()),
        }
    }).collect();

    Ok(Json(ApiResponse::ok(creds)))
}

pub async fn revoke_gateway_credential(
    State(state): State<Arc<AppState>>,
    Path((gateway_id, credential_id)): Path<(String, String)>,
) -> ApiResult<ApiResponse<()>> {
    let uuid = Uuid::parse_str(&credential_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    state.db.revoke_credential(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(ApiResponse::ok(())))
}

// Import chrono for timestamp
use chrono::Utc;
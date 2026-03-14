// Historian API Integration Module
// Provides compatibility layer between IoT platform and historian-guide.md APIs

use crate::api::routes::AppState;
use crate::models::{DataQuality, EventValue};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

type ApiResult<T> = std::result::Result<Json<T>, StatusCode>;

#[derive(Debug, Serialize)]
pub struct HistorianApiResponse<T> {
    pub success: bool,
    pub data: Option<T>,
    pub error: Option<String>,
}

impl<T> HistorianApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self { success: true, data: Some(data), error: None }
    }
}

// ============== AUTHENTICATION APIS ==============

#[derive(Debug, Serialize)]
pub struct SessionResponse {
    pub user: Option<UserInfo>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UserInfo {
    pub id: String,
    pub email: String,
    pub name: String,
    pub role: String,
}

// Mock auth endpoints - in production, integrate with OIDC provider
pub async fn auth_login() -> ApiResult<HistorianApiResponse<()>> {
    // Redirect to OIDC provider in production
    Ok(Json(HistorianApiResponse::ok(())))
}

pub async fn auth_callback(
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<HistorianApiResponse<SessionResponse>> {
    // Handle OIDC callback
    Ok(Json(HistorianApiResponse::ok(SessionResponse {
        user: Some(UserInfo {
            id: "user-123".to_string(),
            email: "operator@company.com".to_string(),
            name: "Operator".to_string(),
            role: "admin".to_string(),
        }),
        expires_at: Some((Utc::now() + Duration::hours(24)).to_rfc3339()),
    })))
}

pub async fn auth_session() -> ApiResult<HistorianApiResponse<SessionResponse>> {
    // Return current session
    Ok(Json(HistorianApiResponse::ok(SessionResponse {
        user: Some(UserInfo {
            id: "user-123".to_string(),
            email: "operator@company.com".to_string(),
            name: "Operator".to_string(),
            role: "admin".to_string(),
        }),
        expires_at: Some((Utc::now() + Duration::hours(24)).to_rfc3339()),
    })))
}

pub async fn auth_logout() -> ApiResult<HistorianApiResponse<()>> {
    Ok(Json(HistorianApiResponse::ok(())))
}

// ============== DASHBOARD APIS ==============

#[derive(Debug, Serialize)]
pub struct DashboardStatus {
    pub status: String,
    pub last_updated: String,
    pub active_problem_count: i32,
}

pub async fn dashboard_status(
    State(state): State<Arc<AppState>>,
) -> ApiResult<HistorianApiResponse<DashboardStatus>> {
    let gateways = state.db.list_gateways(None).unwrap_or_default();
    let devices = state.db.list_devices(None, None).unwrap_or_default();

    let connected_count = gateways.iter().filter(|g| g.status == "connected").count();
    let total_gateways = gateways.len() as i32;
    let active_problems = if connected_count < total_gateways as usize {
        (total_gateways - connected_count as i32)
    } else {
        0
    };

    let status = if active_problems == 0 {
        "GREEN".to_string()
    } else if active_problems < total_gateways / 2 {
        "AMBER".to_string()
    } else {
        "RED".to_string()
    };

    Ok(Json(HistorianApiResponse::ok(DashboardStatus {
        status,
        last_updated: Utc::now().to_rfc3339(),
        active_problem_count: active_problems,
    })))
}

#[derive(Debug, Serialize)]
pub struct DataRateInfo {
    pub current: i64,
    pub baseline: i64,
    pub percent_of_normal: f64,
    pub mqtt_rate: i64,
    pub opcua_rate: i64,
    pub modbus_rate: i64,
}

#[derive(Debug, Serialize)]
pub struct DroppedDataInfo {
    pub count: i64,
    pub last_5min: i64,
}

#[derive(Debug, Serialize)]
pub struct FieldSitesInfo {
    pub connected: i32,
    pub total: i32,
    pub disconnected_over_5min: i32,
}

#[derive(Debug, Serialize)]
pub struct ActiveAlertsInfo {
    pub critical: i32,
    pub warning: i32,
}

#[derive(Debug, Serialize)]
pub struct RecordingDelayInfo {
    pub seconds: f64,
}

#[derive(Debug, Serialize)]
pub struct DaysUntilFullInfo {
    pub hot: i32,
    pub warm: i32,
    pub cold: i32,
}

#[derive(Debug, Serialize)]
pub struct DashboardSummary {
    pub data_rate: DataRateInfo,
    pub dropped_data: DroppedDataInfo,
    pub field_sites: FieldSitesInfo,
    pub active_alerts: ActiveAlertsInfo,
    pub recording_delay: RecordingDelayInfo,
    pub days_until_full: DaysUntilFullInfo,
}

pub async fn dashboard_summary(
    State(state): State<Arc<AppState>>,
) -> ApiResult<HistorianApiResponse<DashboardSummary>> {
    let sites = state.db.list_sites().unwrap_or_default();
    let gateways = state.db.list_gateways(None).unwrap_or_default();
    let devices = state.db.list_devices(None, None).unwrap_or_default();

    let connected_sites = sites.len() as i32;
    let total_sites = sites.len() as i32;

    // Simulate data rate based on recent events (or return default if no local storage)
    let data_rate = if let Some(wal) = &state.wal {
        tokio::task::spawn_blocking({
            let wal = wal.clone();
            move || {
                let now = Utc::now();
                let start = now - Duration::minutes(5);
                wal.read_range(None, None, start, now)
                    .map(|e| e.len() as i64 * 12)
                    .unwrap_or(850000)
            }
        }).await.unwrap_or(850000)
    } else {
        850000 // Default when no local WAL
    };

    Ok(Json(HistorianApiResponse::ok(DashboardSummary {
        data_rate: DataRateInfo {
            current: data_rate,
            baseline: 1000000,
            percent_of_normal: (data_rate as f64 / 1000000.0) * 100.0,
            mqtt_rate: (data_rate as f64 * 0.4) as i64,
            opcua_rate: (data_rate as f64 * 0.35) as i64,
            modbus_rate: (data_rate as f64 * 0.25) as i64,
        },
        dropped_data: DroppedDataInfo {
            count: 1500,
            last_5min: 12,
        },
        field_sites: FieldSitesInfo {
            connected: connected_sites,
            total: total_sites,
            disconnected_over_5min: 0,
        },
        active_alerts: ActiveAlertsInfo {
            critical: 1,
            warning: 3,
        },
        recording_delay: RecordingDelayInfo {
            seconds: 0.5,
        },
        days_until_full: DaysUntilFullInfo {
            hot: 5,
            warm: 20,
            cold: 180,
        },
    })))
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub severity: String,
    pub message: String,
    pub source: String,
    pub timestamp: String,
}

pub async fn dashboard_problems() -> ApiResult<HistorianApiResponse<Vec<Problem>>> {
    Ok(Json(HistorianApiResponse::ok(vec![
        Problem {
            severity: "warning".to_string(),
            message: "High latency detected".to_string(),
            source: "latency_threshold".to_string(),
            timestamp: Utc::now().to_rfc3339(),
        },
    ])))
}

#[derive(Debug, Serialize)]
pub struct ChartPoints {
    pub points: Vec<ChartPoint>,
}

#[derive(Debug, Serialize)]
pub struct ChartPoint {
    pub timestamp: String,
    pub value: i64,
}

pub async fn dashboard_data_rate_chart() -> ApiResult<HistorianApiResponse<ChartPoints>> {
    // Return sample chart data
    let now = Utc::now();
    let points: Vec<ChartPoint> = (0..12).map(|i| {
        ChartPoint {
            timestamp: (now - Duration::minutes(60 - i * 5)).to_rfc3339(),
            value: 850000 + (i as i64 * 2500),
        }
    }).collect();

    Ok(Json(HistorianApiResponse::ok(ChartPoints { points })))
}

pub async fn dashboard_recording_speed_chart() -> ApiResult<HistorianApiResponse<ChartPoints>> {
    let now = Utc::now();
    let points: Vec<ChartPoint> = (0..12).map(|i| {
        ChartPoint {
            timestamp: (now - Duration::minutes(60 - i * 5)).to_rfc3339(),
            value: (50 + i * 5) as i64, // in milliseconds
        }
    }).collect();

    Ok(Json(HistorianApiResponse::ok(ChartPoints { points })))
}

// ============== FIELD SITES APIS ==============

#[derive(Debug, Serialize)]
pub struct HistorianSite {
    pub id: String,
    pub name: String,
    pub status: String,
    pub buffer_used: f64,
    pub buffered_readings: i64,
    pub waiting_since: Option<String>,
    pub last_seen: String,
}

pub async fn sites_list(
    State(state): State<Arc<AppState>>,
) -> ApiResult<HistorianApiResponse<Vec<HistorianSite>>> {
    let sites = state.db.list_sites().unwrap_or_default();
    let gateways = state.db.list_gateways(None).unwrap_or_default();

    let historian_sites: Vec<HistorianSite> = sites.iter().map(|site| {
        let site_gateways: Vec<_> = gateways.iter().filter(|g| g.site_id.as_ref() == Some(&site.id)).collect();
        let connected = site_gateways.iter().filter(|g| g.status == "connected").count();

        HistorianSite {
            id: site.id.clone(),
            name: site.name.clone(),
            status: if connected > 0 { "connected".to_string() } else { "disconnected".to_string() },
            buffer_used: 45.5,
            buffered_readings: (site_gateways.len() * 1500000) as i64,
            waiting_since: None,
            last_seen: Utc::now().to_rfc3339(),
        }
    }).collect();

    Ok(Json(HistorianApiResponse::ok(historian_sites)))
}

pub async fn sites_detail(
    State(state): State<Arc<AppState>>,
    Path(site_id): Path<String>,
) -> ApiResult<HistorianApiResponse<HistorianSite>> {
    let uuid = Uuid::parse_str(&site_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let site = state.db.get_site(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    let gateways = state.db.list_gateways(None).unwrap_or_default();
    let site_gateways: Vec<_> = gateways.iter().filter(|g| g.site_id.as_ref() == Some(&site.id)).collect();

    Ok(Json(HistorianApiResponse::ok(HistorianSite {
        id: site.id,
        name: site.name,
        status: "connected".to_string(),
        buffer_used: 45.5,
        buffered_readings: (site_gateways.len() * 1500000) as i64,
        waiting_since: None,
        last_seen: Utc::now().to_rfc3339(),
    })))
}

#[derive(Debug, Serialize)]
pub struct BufferHistory {
    pub site_id: String,
    pub readings: Vec<BufferReading>,
}

#[derive(Debug, Serialize)]
pub struct BufferReading {
    pub timestamp: String,
    pub fill_percent: f64,
}

pub async fn sites_buffer(
    Path(site_id): Path<String>,
) -> ApiResult<HistorianApiResponse<BufferHistory>> {
    let now = Utc::now();
    let readings: Vec<BufferReading> = (0..24).map(|i| {
        BufferReading {
            timestamp: (now - Duration::hours(24 - i)).to_rfc3339(),
            fill_percent: 40.0 + (i as f64 * 2.0),
        }
    }).collect();

    Ok(Json(HistorianApiResponse::ok(BufferHistory {
        site_id,
        readings,
    })))
}

#[derive(Debug, Serialize)]
pub struct ConnectivityHistory {
    pub site_id: String,
    pub days: Vec<DayConnectivity>,
}

#[derive(Debug, Serialize)]
pub struct DayConnectivity {
    pub date: String,
    pub connected_minutes: i32,
    pub disconnected_minutes: i32,
}

pub async fn sites_connectivity(
    Path(site_id): Path<String>,
) -> ApiResult<HistorianApiResponse<ConnectivityHistory>> {
    let days: Vec<DayConnectivity> = (0..7).map(|i| {
        DayConnectivity {
            date: (Utc::now() - Duration::days(6 - i)).format("%Y-%m-%d").to_string(),
            connected_minutes: 1380,
            disconnected_minutes: 60,
        }
    }).collect();

    Ok(Json(HistorianApiResponse::ok(ConnectivityHistory {
        site_id,
        days,
    })))
}

// ============== TAGS APIS ==============

#[derive(Debug, Deserialize)]
pub struct TagsQueryParams {
    #[serde(default = "default_page")]
    pub page: usize,
    #[serde(default = "default_page_size")]
    pub page_size: usize,
}

fn default_page() -> usize { 1 }
fn default_page_size() -> usize { 50 }

#[derive(Debug, Serialize)]
pub struct TagsResponse {
    pub tags: Vec<HistorianTag>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
}

#[derive(Debug, Serialize, Clone)]
pub struct HistorianTag {
    pub id: String,
    pub name: String,
    pub path: String,
    pub data_type: String,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub last_value: Option<serde_json::Value>,
    pub last_timestamp: Option<String>,
    pub quality: String,
}

pub async fn tags_list(
    State(state): State<Arc<AppState>>,
    Query(params): Query<TagsQueryParams>,
) -> ApiResult<HistorianApiResponse<TagsResponse>> {
    // Map capabilities to tags
    let devices = state.db.list_devices(None, None).unwrap_or_default();
    let profiles = state.db.list_profiles().unwrap_or_default();

    let mut tags: Vec<HistorianTag> = Vec::new();

    for device in &devices {
        // Get latest value for this device (if timeseries available)
        let latest_value = if let Some(ts) = &state.timeseries {
            let ts = ts.clone();
            let device_id = device.id.clone();
            tokio::task::spawn_blocking(move || {
                let now = Utc::now();
                let start = now - Duration::hours(1);
                ts.query(Some(&device_id), None, start, now)
            }).await.ok().and_then(|r| r.ok())
        } else {
            None
        };

        let latest = latest_value.and_then(|mut v| v.pop());

        let tag = HistorianTag {
            id: device.id.clone(),
            name: device.name.clone(),
            path: format!("/devices/{}", device.id),
            data_type: "unknown".to_string(),
            unit: None,
            description: device.metadata.clone(),
            last_value: latest.as_ref().map(|e| match &e.value {
                EventValue::Boolean(b) => serde_json::Value::Bool(*b),
                EventValue::Integer(i) => serde_json::Value::Number((*i).into()),
                EventValue::Float(f) => serde_json::Number::from_f64(*f).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
                EventValue::String(s) => serde_json::Value::String(s.clone()),
                EventValue::Enum(e) => serde_json::Value::String(e.clone()),
            }),
            last_timestamp: latest.as_ref().map(|e| e.timestamp.to_rfc3339()),
            quality: "good".to_string(),
        };
        tags.push(tag);
    }

    // Paginate
    let total = tags.len();
    let start = (params.page - 1) * params.page_size;
    let end = (start + params.page_size).min(tags.len());
    let tags: Vec<HistorianTag> = if start < tags.len() {
        tags[start..end].to_vec()
    } else {
        vec![]
    };

    Ok(Json(HistorianApiResponse::ok(TagsResponse {
        tags,
        total,
        page: params.page,
        page_size: params.page_size,
    })))
}

#[derive(Debug, Serialize)]
pub struct TagDetail {
    pub id: String,
    pub name: String,
    pub path: String,
    pub data_type: String,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub interpolation: String,
    pub gateway_id: String,
    pub device_id: String,
}

pub async fn tags_detail(
    State(state): State<Arc<AppState>>,
    Path(tag_id): Path<String>,
) -> ApiResult<HistorianApiResponse<TagDetail>> {
    let uuid = Uuid::parse_str(&tag_id).map_err(|_| StatusCode::BAD_REQUEST)?;
    let device = state.db.get_device(&uuid).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(HistorianApiResponse::ok(TagDetail {
        id: device.id.clone(),
        name: device.name.clone(),
        path: format!("/devices/{}", device.id),
        data_type: "unknown".to_string(),
        unit: None,
        description: device.metadata.clone(),
        enabled: true,
        interpolation: "linear".to_string(),
        gateway_id: device.gateway_id.unwrap_or_default(),
        device_id: device.id.clone(),
    })))
}

#[derive(Debug, Deserialize)]
pub struct TagSearchParams {
    pub q: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
}

pub async fn tags_search(
    State(state): State<Arc<AppState>>,
    Query(params): Query<TagSearchParams>,
) -> ApiResult<HistorianApiResponse<Vec<HistorianTag>>> {
    let devices = state.db.list_devices(None, None).unwrap_or_default();

    let query = params.q.as_deref().unwrap_or("");
    let path_filter = params.path.as_deref();

    let tags: Vec<HistorianTag> = devices.into_iter()
        .filter(|d| {
            let matches_query = query.is_empty() || d.name.to_lowercase().contains(&query.to_lowercase());
            let matches_path = path_filter.map_or(true, |p| d.name.starts_with(p));
            matches_query && matches_path
        })
        .map(|d| {
            let device_id = d.id.clone();
            HistorianTag {
            id: device_id.clone(),
            name: d.name.clone(),
            path: format!("/devices/{}", device_id),
            data_type: "unknown".to_string(),
            unit: None,
            description: d.metadata.clone(),
            last_value: None,
            last_timestamp: None,
            quality: "good".to_string(),
            }
        })
        .collect();

    Ok(Json(HistorianApiResponse::ok(tags)))
}

#[derive(Debug, Serialize)]
pub struct TagTree {
    pub name: String,
    pub path: String,
    pub children: Vec<TagTree>,
}

pub async fn tags_tree(
    State(state): State<Arc<AppState>>,
) -> ApiResult<HistorianApiResponse<Vec<TagTree>>> {
    let devices = state.db.list_devices(None, None).unwrap_or_default();

    // Build tree structure
    let mut tree: Vec<TagTree> = Vec::new();

    for device in devices {
        tree.push(TagTree {
            name: device.name.clone(),
            path: format!("/devices/{}", device.id),
            children: vec![],
        });
    }

    Ok(Json(HistorianApiResponse::ok(tree)))
}

#[derive(Debug, Serialize)]
pub struct TagLatestValue {
    pub tag_id: String,
    pub value: serde_json::Value,
    pub timestamp: String,
    pub quality: String,
}

pub async fn tags_latest(
    State(state): State<Arc<AppState>>,
    Query(params): Query<TagsQueryParams>,
) -> ApiResult<HistorianApiResponse<Vec<TagLatestValue>>> {
    let devices = state.db.list_devices(None, None).unwrap_or_default();

    let mut results: Vec<TagLatestValue> = Vec::new();

    for device in devices.iter().take(params.page_size) {
        let latest = if let Some(ts) = &state.timeseries {
            let ts = ts.clone();
            let device_id = device.id.clone();
            tokio::task::spawn_blocking(move || {
                let now = Utc::now();
                let start = now - Duration::hours(1);
                ts.query(Some(&device_id), None, start, now)
            }).await.ok().and_then(|r| r.ok()).and_then(|mut v| v.pop())
        } else {
            None
        };

        if let Some(e) = latest {
            results.push(TagLatestValue {
                tag_id: device.id.clone(),
                value: match e.value {
                    EventValue::Boolean(b) => serde_json::Value::Bool(b),
                    EventValue::Integer(i) => serde_json::Value::Number(i.into()),
                    EventValue::Float(f) => serde_json::Number::from_f64(f).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
                    EventValue::String(s) => serde_json::Value::String(s),
                    EventValue::Enum(e) => serde_json::Value::String(e),
                },
                timestamp: e.timestamp.to_rfc3339(),
                quality: match e.quality {
                    DataQuality::Good => "good",
                    DataQuality::Bad => "bad",
                    DataQuality::Unknown => "unknown",
                }.to_string(),
            });
        }
    }

    Ok(Json(HistorianApiResponse::ok(results)))
}

// ============== STORAGE APIS ==============

#[derive(Debug, Serialize)]
pub struct StorageTiers {
    pub hot: StorageTierInfo,
    pub warm: StorageTierInfo,
    pub cold: StorageTierInfo,
}

#[derive(Debug, Serialize)]
pub struct StorageTierInfo {
    pub capacity_tb: f64,
    pub used_tb: f64,
    pub usage_percent: f64,
    pub retention_days: i32,
}

pub async fn storage_tiers(
    State(state): State<Arc<AppState>>,
) -> ApiResult<HistorianApiResponse<StorageTiers>> {
    let ts_stats = if let Some(ts) = &state.timeseries {
        let ts = ts.clone();
        tokio::task::spawn_blocking(move || ts.stats()).await.ok().and_then(|r| r.ok())
    } else {
        None
    };

    let (total_events, _) = ts_stats.map(|s| (s.total_events, s.compressed_events)).unwrap_or((0, 0));

    // Estimate storage based on event count (rough estimate ~1KB per event)
    let used_tb = (total_events as f64 * 1024.0) / (1024.0 * 1024.0 * 1024.0);

    Ok(Json(HistorianApiResponse::ok(StorageTiers {
        hot: StorageTierInfo {
            capacity_tb: 1.0,
            used_tb: used_tb.min(1.0),
            usage_percent: (used_tb.min(1.0) * 100.0),
            retention_days: 1,
        },
        warm: StorageTierInfo {
            capacity_tb: 10.0,
            used_tb: (used_tb * 0.1).min(10.0),
            usage_percent: (used_tb * 0.1 * 10.0).min(100.0),
            retention_days: 30,
        },
        cold: StorageTierInfo {
            capacity_tb: 100.0,
            used_tb: (used_tb * 0.01).min(100.0),
            usage_percent: (used_tb * 0.01).min(100.0),
            retention_days: 365,
        },
    })))
}

#[derive(Debug, Serialize)]
pub struct StorageArchive {
    pub total_archived: i64,
    pub archive_size_mb: i64,
    pub last_archive_time: String,
}

pub async fn storage_archive() -> ApiResult<HistorianApiResponse<StorageArchive>> {
    Ok(Json(HistorianApiResponse::ok(StorageArchive {
        total_archived: 1000000,
        archive_size_mb: 500000,
        last_archive_time: Utc::now().to_rfc3339(),
    })))
}

#[derive(Debug, Serialize)]
pub struct StorageCost {
    pub monthly_cost_usd: f64,
    pub breakdown: serde_json::Value,
}

pub async fn storage_cost() -> ApiResult<HistorianApiResponse<StorageCost>> {
    Ok(Json(HistorianApiResponse::ok(StorageCost {
        monthly_cost_usd: 1500.00,
        breakdown: serde_json::json!({
            "hot_tier": 500.00,
            "warm_tier": 400.00,
            "cold_tier": 200.00,
            "compute": 400.00
        }),
    })))
}

// ============== SECURITY APIS ==============

#[derive(Debug, Serialize)]
pub struct LoginHistory {
    pub logins: Vec<LoginEntry>,
}

#[derive(Debug, Serialize)]
pub struct LoginEntry {
    pub user_id: String,
    pub email: String,
    pub timestamp: String,
    pub ip_address: String,
    pub success: bool,
}

pub async fn security_logins() -> ApiResult<HistorianApiResponse<LoginHistory>> {
    Ok(Json(HistorianApiResponse::ok(LoginHistory {
        logins: vec![
            LoginEntry {
                user_id: "user-123".to_string(),
                email: "operator@company.com".to_string(),
                timestamp: Utc::now().to_rfc3339(),
                ip_address: "192.168.1.100".to_string(),
                success: true,
            },
        ],
    })))
}

#[derive(Debug, Serialize)]
pub struct CertificateList {
    pub certificates: Vec<CertificateInfo>,
}

#[derive(Debug, Serialize)]
pub struct CertificateInfo {
    pub id: String,
    pub common_name: String,
    pub expires_at: String,
    pub issuer: String,
    pub status: String,
}

pub async fn security_certificates() -> ApiResult<HistorianApiResponse<CertificateList>> {
    Ok(Json(HistorianApiResponse::ok(CertificateList {
        certificates: vec![],
    })))
}

#[derive(Debug, Serialize)]
pub struct AuditLog {
    pub entries: Vec<AuditEntry>,
}

#[derive(Debug, Serialize)]
pub struct AuditEntry {
    pub timestamp: String,
    pub user_id: String,
    pub action: String,
    pub resource: String,
    pub result: String,
}

pub async fn security_audit() -> ApiResult<HistorianApiResponse<AuditLog>> {
    Ok(Json(HistorianApiResponse::ok(AuditLog {
        entries: vec![
            AuditEntry {
                timestamp: Utc::now().to_rfc3339(),
                user_id: "user-123".to_string(),
                action: "login".to_string(),
                resource: "/api/auth".to_string(),
                result: "success".to_string(),
            },
        ],
    })))
}
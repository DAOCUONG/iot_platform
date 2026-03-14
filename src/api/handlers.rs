// API handlers for data query and ingestion

use crate::api::routes::AppState;
use crate::models::CanonicalEvent;
use crate::models::EventValue;
use crate::models::DataQuality;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

type ApiResult<T> = std::result::Result<Json<T>, StatusCode>;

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
}

// ============== EVENTS & STATS ==============

#[derive(Debug, Deserialize)]
pub struct EventsQueryParams {
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub capability: Option<String>,
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    1000
}

pub async fn query_events(
    State(state): State<Arc<AppState>>,
    Query(params): Query<EventsQueryParams>,
) -> ApiResult<ApiResponse<Vec<serde_json::Value>>> {
    // Check if WAL is available (historian-centric mode may not have local storage)
    let wal = match &state.wal {
        Some(w) => w.clone(),
        None => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };

    let now = Utc::now();
    let start = params.start.as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(now - Duration::hours(1));
    let end = params.end.as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(now);

    let device_uuid = params.device_id.as_ref().and_then(|s| Uuid::parse_str(s).ok());
    let capability = params.capability.clone();

    let result = tokio::task::spawn_blocking({
        move || wal.read_range(device_uuid, capability.as_deref(), start, end)
    })
    .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let events: Vec<serde_json::Value> = result.into_iter().take(params.limit).map(|e| {
        serde_json::json!({
            "id": e.id.to_string(),
            "gateway_id": e.gateway_id.to_string(),
            "device_id": e.device_id.to_string(),
            "capability": e.capability,
            "timestamp": e.timestamp.to_rfc3339(),
            "value": match e.value {
                EventValue::Boolean(b) => serde_json::Value::Bool(b),
                EventValue::Integer(i) => serde_json::Value::Number(i.into()),
                EventValue::Float(f) => serde_json::Number::from_f64(f).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
                EventValue::String(s) => serde_json::Value::String(s),
                EventValue::Enum(e) => serde_json::Value::String(e),
            },
            "quality": match e.quality {
                DataQuality::Good => "good",
                DataQuality::Bad => "bad",
                DataQuality::Unknown => "unknown",
            },
        })
    }).collect();

    Ok(Json(ApiResponse::ok(events)))
}

pub async fn get_stats(
    State(state): State<Arc<AppState>>,
) -> ApiResult<ApiResponse<serde_json::Value>> {
    // Check if storage is available
    let ts = match &state.timeseries {
        Some(t) => t.clone(),
        None => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };
    let wal = match &state.wal {
        Some(w) => w.clone(),
        None => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };

    let result = tokio::task::spawn_blocking(move || {
        let ts_stats = ts.stats()?;
        let wal_count = wal.count()?;
        Ok::<_, crate::error::Error>(serde_json::json!({
            "timeseries_total": ts_stats.total_events,
            "timeseries_compressed": ts_stats.compressed_events,
            "timeseries_uncompressed": ts_stats.uncompressed_events,
            "wal_events": wal_count,
        }))
    })
    .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(ApiResponse::ok(result)))
}

// ============== DATA QUERY API (7.8) ==============

#[derive(Debug, Deserialize)]
pub struct DataQueryParams {
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default)]
    pub interval: Option<String>,
}

pub async fn query_data(
    State(state): State<Arc<AppState>>,
    Path((device_id, capability)): Path<(String, String)>,
    Query(params): Query<DataQueryParams>,
) -> ApiResult<ApiResponse<Vec<DataPointResponse>>> {
    // Check if timeseries is available
    let ts = match &state.timeseries {
        Some(t) => t.clone(),
        None => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };

    let now = Utc::now();
    let start = params.start.as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(now - Duration::hours(1));
    let end = params.end.as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(now);

    let result = tokio::task::spawn_blocking(move || ts.query(Some(&device_id), Some(&capability), start, end))
    .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let data: Vec<DataPointResponse> = result.into_iter().take(params.limit).map(|e| {
        DataPointResponse {
            timestamp: e.timestamp.to_rfc3339(),
            value: match e.value {
                EventValue::Boolean(b) => serde_json::Value::Bool(b),
                EventValue::Integer(i) => serde_json::Value::Number(i.into()),
                EventValue::Float(f) => serde_json::Number::from_f64(f).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
                EventValue::String(s) => serde_json::Value::String(s),
                EventValue::Enum(e) => serde_json::Value::String(e),
            },
            quality: match e.quality {
                DataQuality::Good => "good",
                DataQuality::Bad => "bad",
                DataQuality::Unknown => "unknown",
            }.to_string(),
        }
    }).collect();

    Ok(Json(ApiResponse::ok(data)))
}

pub async fn query_latest(
    State(state): State<Arc<AppState>>,
    Path((device_id, capability)): Path<(String, String)>,
) -> ApiResult<ApiResponse<DataPointResponse>> {
    // Check if timeseries is available
    let ts = match &state.timeseries {
        Some(t) => t.clone(),
        None => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };

    let now = Utc::now();
    let start = now - Duration::days(1);

    let result = tokio::task::spawn_blocking(move || ts.query(Some(&device_id), Some(&capability), start, now))
    .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let latest = result.into_iter().last()
        .ok_or(StatusCode::NOT_FOUND)?;

    Ok(Json(ApiResponse::ok(DataPointResponse {
        timestamp: latest.timestamp.to_rfc3339(),
        value: match latest.value {
            EventValue::Boolean(b) => serde_json::Value::Bool(b),
            EventValue::Integer(i) => serde_json::Value::Number(i.into()),
            EventValue::Float(f) => serde_json::Number::from_f64(f).map(serde_json::Value::Number).unwrap_or(serde_json::Value::Null),
            EventValue::String(s) => serde_json::Value::String(s),
            EventValue::Enum(e) => serde_json::Value::String(e),
        },
        quality: match latest.quality {
            DataQuality::Good => "good",
            DataQuality::Bad => "bad",
            DataQuality::Unknown => "unknown",
        }.to_string(),
    })))
}

#[derive(Debug, Deserialize)]
pub struct StatsQueryParams {
    #[serde(default)]
    pub start: Option<String>,
    #[serde(default)]
    pub end: Option<String>,
}

pub async fn query_stats(
    State(state): State<Arc<AppState>>,
    Path((device_id, capability)): Path<(String, String)>,
    Query(params): Query<StatsQueryParams>,
) -> ApiResult<ApiResponse<DataStatsResponse>> {
    // Check if timeseries is available
    let ts = match &state.timeseries {
        Some(t) => t.clone(),
        None => return Err(StatusCode::SERVICE_UNAVAILABLE),
    };

    let now = Utc::now();
    let start = params.start.as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(now - Duration::hours(24));
    let end = params.end.as_ref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or(now);

    let result = tokio::task::spawn_blocking(move || ts.query(Some(&device_id), Some(&capability), start, end))
    .await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let values: Vec<f64> = result.iter()
        .filter_map(|e| e.value.as_f64())
        .collect();

    if values.is_empty() {
        return Ok(Json(ApiResponse::ok(DataStatsResponse {
            min: None,
            max: None,
            mean: None,
            stddev: None,
            count: 0,
        })));
    }

    let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let sum: f64 = values.iter().sum();
    let mean = sum / values.len() as f64;
    let variance = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
    let stddev = variance.sqrt();

    Ok(Json(ApiResponse::ok(DataStatsResponse {
        min: Some(min),
        max: Some(max),
        mean: Some(mean),
        stddev: Some(stddev),
        count: values.len() as i64,
    })))
}

#[derive(Debug, Serialize)]
pub struct DataPointResponse {
    pub timestamp: String,
    pub value: serde_json::Value,
    pub quality: String,
}

#[derive(Debug, Serialize)]
pub struct DataStatsResponse {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
    pub stddev: Option<f64>,
    pub count: i64,
}

// ============== EXPORT API ==============

#[derive(Debug, Deserialize)]
pub struct CreateExportRequest {
    pub device_ids: Vec<String>,
    pub capabilities: Vec<String>,
    pub start_time: String,
    pub end_time: String,
    pub format: Option<String>,
}

pub async fn create_export(
    State(_state): State<Arc<AppState>>,
    Json(_req): Json<CreateExportRequest>,
) -> ApiResult<ApiResponse<ExportResponse>> {
    let id = Uuid::new_v4();
    Ok(Json(ApiResponse::ok(ExportResponse {
        id: id.to_string(),
        status: "pending".to_string(),
        created_at: Utc::now().to_rfc3339(),
        download_url: None,
    })))
}

pub async fn get_export(
    State(_state): State<Arc<AppState>>,
    Path(export_id): Path<String>,
) -> ApiResult<ApiResponse<ExportResponse>> {
    Ok(Json(ApiResponse::ok(ExportResponse {
        id: export_id,
        status: "completed".to_string(),
        created_at: Utc::now().to_rfc3339(),
        download_url: Some("/exports/data.parquet".to_string()),
    })))
}

#[derive(Debug, Serialize)]
pub struct ExportResponse {
    pub id: String,
    pub status: String,
    pub created_at: String,
    pub download_url: Option<String>,
}

// ============== TELEMETRY INGESTION API (7.7) ==============

#[derive(Debug, Deserialize)]
pub struct IngestRequest {
    pub capability: String,
    pub timestamp: Option<i64>,
    pub value: serde_json::Value,
    pub quality: Option<String>,
    #[serde(default)]
    pub metadata: std::collections::HashMap<String, String>,
}

pub async fn ingest_single(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(req): Json<IngestRequest>,
) -> ApiResult<ApiResponse<IngestResponse>> {
    let timestamp = req.timestamp
        .map(|ts| DateTime::from_timestamp(ts, 0).unwrap_or_else(Utc::now))
        .unwrap_or_else(Utc::now);

    let value = match req.value {
        serde_json::Value::Bool(b) => EventValue::Boolean(b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                EventValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                EventValue::Float(f)
            } else {
                EventValue::String(n.to_string())
            }
        }
        serde_json::Value::String(s) => {
            if let Ok(i) = s.parse::<i64>() {
                EventValue::Integer(i)
            } else if let Ok(f) = s.parse::<f64>() {
                EventValue::Float(f)
            } else {
                EventValue::String(s)
            }
        }
        _ => EventValue::String(req.value.to_string()),
    };

    let quality = match req.quality.as_deref() {
        Some("good") => DataQuality::Good,
        Some("bad") => DataQuality::Bad,
        _ => DataQuality::Unknown,
    };

    let event = CanonicalEvent {
        id: Uuid::new_v4(),
        gateway_id: Uuid::nil(),
        device_id: Uuid::parse_str(&device_id).unwrap_or_else(|_| Uuid::new_v4()),
        capability: req.capability,
        timestamp,
        value,
        quality,
        metadata: req.metadata,
    };

    let event_id = event.id.to_string();

    // Forward to MQTT for Historian integration (no local storage)
    let mqtt = state.mqtt.clone();
    let event_for_mqtt = event.clone();
    tokio::spawn(async move {
        let _ = mqtt.publish(&event_for_mqtt).await;
    });

    Ok(Json(ApiResponse::ok(IngestResponse {
        event_id,
    })))
}

#[derive(Debug, Deserialize)]
pub struct BatchIngestRequest {
    pub events: Vec<IngestRequest>,
}

pub async fn ingest_batch(
    State(state): State<Arc<AppState>>,
    Path(device_id): Path<String>,
    Json(req): Json<BatchIngestRequest>,
) -> ApiResult<ApiResponse<BatchIngestResponse>> {
    let mut event_ids = Vec::new();

    for req in req.events {
        let timestamp = req.timestamp
            .map(|ts| DateTime::from_timestamp(ts, 0).unwrap_or_else(Utc::now))
            .unwrap_or_else(Utc::now);

        let value = match req.value {
            serde_json::Value::Bool(b) => EventValue::Boolean(b),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    EventValue::Integer(i)
                } else if let Some(f) = n.as_f64() {
                    EventValue::Float(f)
                } else {
                    EventValue::String(n.to_string())
                }
            }
            serde_json::Value::String(s) => {
                if let Ok(i) = s.parse::<i64>() {
                    EventValue::Integer(i)
                } else if let Ok(f) = s.parse::<f64>() {
                    EventValue::Float(f)
                } else {
                    EventValue::String(s)
                }
            }
            _ => EventValue::String(req.value.to_string()),
        };

        let quality = match req.quality.as_deref() {
            Some("good") => DataQuality::Good,
            Some("bad") => DataQuality::Bad,
            _ => DataQuality::Unknown,
        };

        let event = CanonicalEvent {
            id: Uuid::new_v4(),
            gateway_id: Uuid::nil(),
            device_id: Uuid::parse_str(&device_id).unwrap_or_else(|_| Uuid::new_v4()),
            capability: req.capability,
            timestamp,
            value,
            quality,
            metadata: req.metadata,
        };

        event_ids.push(event.id.to_string());

        // Forward to MQTT for Historian integration (no local storage)
        let mqtt = state.mqtt.clone();
        let event_for_mqtt = event;
        tokio::spawn(async move {
            let _ = mqtt.publish(&event_for_mqtt).await;
        });
    }

    Ok(Json(ApiResponse::ok(BatchIngestResponse {
        accepted: event_ids.len() as i64,
        event_ids,
    })))
}

#[derive(Debug, Serialize)]
pub struct IngestResponse {
    pub event_id: String,
}

#[derive(Debug, Serialize)]
pub struct BatchIngestResponse {
    pub accepted: i64,
    pub event_ids: Vec<String>,
}

// ============== HEALTH ==============

pub async fn health() -> ApiResult<ApiResponse<serde_json::Value>> {
    Ok(Json(ApiResponse::ok(serde_json::json!({
        "status": "healthy",
        "timestamp": Utc::now().to_rfc3339(),
    }))))
}
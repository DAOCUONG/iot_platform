// Data models for the IoT Platform

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Canonical event shape - the normalized event structure used throughout the system
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanonicalEvent {
    /// Unique event identifier
    pub id: Uuid,
    /// Gateway that produced the event
    pub gateway_id: Uuid,
    /// Device that produced the event
    pub device_id: Uuid,
    /// Capability name (e.g., "temperature", "pressure")
    pub capability: String,
    /// Event timestamp
    pub timestamp: DateTime<Utc>,
    /// Event value
    pub value: EventValue,
    /// Data quality indicator
    pub quality: DataQuality,
    /// Optional metadata
    #[serde(default)]
    pub metadata: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum EventValue {
    Boolean(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Enum(String),
}

impl EventValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            EventValue::Boolean(b) => Some(if *b { 1.0 } else { 0.0 }),
            EventValue::Integer(i) => Some(*i as f64),
            EventValue::Float(f) => Some(*f),
            EventValue::String(s) => s.parse().ok(),
            EventValue::Enum(_) => None,
        }
    }
}

/// Data quality indicator
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DataQuality {
    Good,
    Bad,
    Unknown,
}

impl Default for DataQuality {
    fn default() -> Self {
        DataQuality::Unknown
    }
}

/// Device metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Device {
    pub id: Uuid,
    pub gateway_id: Uuid,
    pub name: String,
    pub device_type: String,
    pub capabilities: Vec<Capability>,
    pub metadata: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capability {
    pub name: String,
    pub data_type: DataType,
    pub unit: Option<String>,
    pub writable: bool,
    pub compression: Option<CompressionConfig>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DataType {
    Boolean,
    Integer,
    Float,
    String,
    Enum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressionConfig {
    pub algorithm: CompressionAlgorithm,
    pub tolerance: f64,
    pub min_store_sec: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CompressionAlgorithm {
    Sdt,
    None,
}

/// Alarm structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Alarm {
    pub id: Uuid,
    pub gateway_id: Uuid,
    pub device_id: Uuid,
    pub rule_id: Uuid,
    pub rule_name: String,
    pub severity: AlarmSeverity,
    pub message: String,
    pub timestamp: DateTime<Utc>,
    pub acknowledged: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum AlarmSeverity {
    Info,
    Warning,
    Critical,
}

/// Rule condition types
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Condition {
    Threshold {
        operator: ComparisonOperator,
        value: f64,
    },
    RateOfChange {
        operator: ComparisonOperator,
        value: f64,
        window_sec: u32,
    },
    Duration {
        operator: ComparisonOperator,
        value: f64,
        duration_sec: u32,
    },
    MultiCondition {
        subconditions: Vec<Box<Condition>>,
        logic: LogicOperator,
    },
    EventCount {
        threshold_value: f64,
        operator: ComparisonOperator,
        count: u32,
        window_sec: u32,
    },
    DeviceHealth {
        target_status: DeviceStatus,
    },
    ScheduleTrigger {
        cron_expression: String,
        timezone: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum ComparisonOperator {
    GT,
    LT,
    GTE,
    LTE,
    EQ,
    NEQ,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogicOperator {
    And,
    Any,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DeviceStatus {
    Online,
    Degraded,
    Offline,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        DeviceStatus::Offline
    }
}
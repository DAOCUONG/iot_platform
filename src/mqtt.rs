// MQTT Publisher Module - forwards events to external systems like Historian

use crate::models::CanonicalEvent;
use serde::Serialize;
use tokio::sync::mpsc;

/// MQTT Message format for publishing
#[derive(Debug, Clone, Serialize)]
pub struct MqttEventMessage {
    pub id: String,
    pub gateway_id: String,
    pub device_id: String,
    pub capability: String,
    pub timestamp: i64,
    pub value: serde_json::Value,
    pub quality: String,
    pub metadata: std::collections::HashMap<String, String>,
}

/// MQTT Publisher for forwarding events
pub struct MqttPublisher {
    sender: Option<mpsc::Sender<MqttEventMessage>>,
}

impl MqttPublisher {
    pub fn new() -> Self {
        Self { sender: None }
    }

    pub fn with_sender(sender: mpsc::Sender<MqttEventMessage>) -> Self {
        Self { sender: Some(sender) }
    }

    /// Publish an event to MQTT topic
    pub async fn publish(&self, event: &CanonicalEvent) -> Result<(), MqttPublishError> {
        if let Some(sender) = &self.sender {
            let value = match &event.value {
                crate::models::EventValue::Boolean(b) => serde_json::Value::Bool(*b),
                crate::models::EventValue::Integer(i) => serde_json::Value::Number((*i).into()),
                crate::models::EventValue::Float(f) => {
                    serde_json::Number::from_f64(*f)
                        .map(serde_json::Value::Number)
                        .unwrap_or(serde_json::Value::Null)
                }
                crate::models::EventValue::String(s) => serde_json::Value::String(s.clone()),
                crate::models::EventValue::Enum(e) => serde_json::Value::String(e.clone()),
            };

            let quality = match event.quality {
                crate::models::DataQuality::Good => "good",
                crate::models::DataQuality::Bad => "bad",
                crate::models::DataQuality::Unknown => "unknown",
            };

            let message = MqttEventMessage {
                id: event.id.to_string(),
                gateway_id: event.gateway_id.to_string(),
                device_id: event.device_id.to_string(),
                capability: event.capability.clone(),
                timestamp: event.timestamp.timestamp(),
                value,
                quality: quality.to_string(),
                metadata: event.metadata.clone(),
            };

            sender.send(message).await.map_err(|_| MqttPublishError::ChannelClosed)?;
        }
        Ok(())
    }

    /// Check if publisher is configured
    pub fn is_configured(&self) -> bool {
        self.sender.is_some()
    }
}

impl Default for MqttPublisher {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub enum MqttPublishError {
    ChannelClosed,
    SerializationError,
}

/// MQTT Configuration
#[derive(Debug, Clone)]
pub struct MqttConfig {
    pub broker_url: String,
    pub topic_prefix: String,
    pub client_id: String,
}

impl MqttConfig {
    pub fn default_local() -> Self {
        Self {
            broker_url: "tcp://localhost:1883".to_string(),
            topic_prefix: "iot/events".to_string(),
            client_id: "iot_platform".to_string(),
        }
    }

    /// Build MQTT topic from device_id and capability
    pub fn build_topic(&self, device_id: &str, capability: &str) -> String {
        format!("{}/{}/{}", self.topic_prefix, device_id, capability)
    }
}

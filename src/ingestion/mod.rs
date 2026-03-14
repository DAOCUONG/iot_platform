// Ingestion module - MQTT event processing pipeline

pub mod pipeline;
pub mod mqtt;

pub use pipeline::IngestionPipeline;
pub use mqtt::MqttConsumer;
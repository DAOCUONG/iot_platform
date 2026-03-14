// Industrial IoT Gateway Platform - Historian Forwarder
//
// This is the cloud-side platform component that receives events via API,
// validates them, and forwards to historian system via MQTT.

mod api;
mod compression;
mod db;
mod error;
mod ingestion;
mod models;
mod mqtt;
mod storage;

use crate::api::create_router;
use crate::db::Database;
use std::sync::Arc;
use tracing::info;
use tracing_subscriber;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .init();

    info!("Starting IoT Platform - Historian Forwarder");

    // Configuration
    let db_path = "/tmp/iot_platform.db";
    let api_port = 8080;

    // Initialize database (for profiles, users, auth)
    let db = Arc::new(Database::new(std::path::Path::new(db_path))?);
    info!("Database initialized: {}", db_path);

    // Create API router ( historian-centric mode - no local storage)
    let app = create_router(db);

    // Start API server
    let addr = format!("0.0.0.0:{}", api_port);
    info!("Starting API server on http://{}", addr);
    info!("Events will be forwarded to historian via MQTT");

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

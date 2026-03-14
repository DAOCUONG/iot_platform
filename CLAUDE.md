# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

This is an Industrial IoT Gateway Platform - a Rust-based system for connecting industrial devices and sensors to a cloud platform. The platform includes a historian component that receives events via MQTT, validates them, stores in WAL, and writes to time-series storage with compression.

## Development Commands

```bash
# Build the project
cargo build

# Run the application
cargo run

# Run tests
cargo test

# Run a specific test
cargo test test_name

# Check code formatting
cargo fmt --check

# Format code
cargo fmt

# Lint with clippy
cargo clippy
```

## Architecture

The system is structured around these key subsystems defined in `requirement.md`:

### Platform Ingestion (Implemented)
- MQTT consumer for event ingestion (placeholder - ready for paho-mqtt integration)
- Schema validation for CanonicalEvent
- Dead-letter queue for invalid events
- Write-Ahead Log (WAL) for buffering
- 60-second deduplication window
- Quality check processing

### Storage (Implemented)
- `src/storage/wal.rs` - Write-Ahead Log using SQLite
- `src/storage/timeseries.rs` - Time-series columnar store with SDT compression
- Thread-safe Mutex wrappers for async compatibility

### Compression (Implemented)
- `src/compression/sdt.rs` - Swinging Door Trending (SDT) compression algorithm
- `src/compression/gorilla.rs` - Delta-of-delta timestamp encoding, XOR value encoding

### API Layer (Implemented)
- `GET /health` - Health check endpoint
- `GET /api/v1/events` - Query events by time range, device, capability
- `GET /api/v1/stats` - Storage statistics

### Key Source Files
- `src/main.rs` - Application entry point
- `src/models.rs` - Data structures (CanonicalEvent, Device, Alarm, Rule, etc.)
- `src/error.rs` - Error types
- `src/ingestion/pipeline.rs` - Event processing pipeline
- `src/api/handlers.rs` - HTTP handlers
- `src/api/routes.rs` - Router configuration

## Dependencies

- `tokio` - Async runtime
- `rusqlite` - SQLite database (WAL and time-series storage)
- `axum` - HTTP server
- `chrono` - Date/time handling
- `uuid` - UUID generation
- `serde` - Serialization
- `tracing` - Logging

## MQTT Contracts

Events are exchanged via MQTT with topic patterns like:
- `iot/events/{gateway_id}/{device_id}` - event ingestion
- `iot/alarms/{gateway_id}` - alarm notifications
- `iot/telemetry/{gateway_id}` - gateway health data

## Running the Application

```bash
# Start the historian platform
cargo run

# The API will be available at http://localhost:8080

# Test health endpoint
curl http://localhost:8080/health

# Query events
curl "http://localhost:8080/api/v1/events?capability=temperature&limit=100"
```

## Notes

- MQTT client integration is a placeholder - would use paho-mqtt or similar crate in production
- The WAL uses SQLite with in-memory deduplication window
- Time-series store supports SDT compression per capability
- All storage operations are blocking and wrapped with spawn_blocking for async context
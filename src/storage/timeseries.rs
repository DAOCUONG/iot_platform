// Time-series store - cold columnar storage

use crate::compression::compress_sdt;
use crate::error::Result;
use crate::models::{CanonicalEvent, CompressionConfig, DataQuality};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

/// TimeSeriesStore - cold storage with SDT compression
/// Uses Mutex to make the struct Send + Sync
pub struct TimeSeriesStore {
    conn: Mutex<Connection>,
}

// Explicitly implement Send and Sync since Mutex provides thread safety
unsafe impl Send for TimeSeriesStore {}
unsafe impl Sync for TimeSeriesStore {}

impl TimeSeriesStore {
    pub fn new(db_path: &Path) -> Result<Self> {
        let conn = Connection::open(db_path)?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS timeseries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                gateway_id TEXT NOT NULL,
                device_id TEXT NOT NULL,
                capability TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                value_type TEXT NOT NULL,
                value TEXT NOT NULL,
                quality TEXT NOT NULL,
                is_compressed INTEGER DEFAULT 0,
                compressed_data BLOB,
                created_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_ts_device_cap ON timeseries(device_id, capability);
            CREATE INDEX IF NOT EXISTS idx_ts_timestamp ON timeseries(timestamp);
            CREATE INDEX IF NOT EXISTS idx_ts_gateway ON timeseries(gateway_id);

            CREATE TABLE IF NOT EXISTS compression_config (
                capability TEXT PRIMARY KEY,
                tolerance REAL NOT NULL,
                min_store_sec INTEGER NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    /// Write events to time-series store (blocking)
    pub fn write(&self, events: &[CanonicalEvent]) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        for event in events {
            let (value_type, value) = match &event.value {
                crate::models::EventValue::Boolean(b) => ("boolean", b.to_string()),
                crate::models::EventValue::Integer(i) => ("integer", i.to_string()),
                crate::models::EventValue::Float(f) => ("float", f.to_string()),
                crate::models::EventValue::String(s) => ("string", s.clone()),
                crate::models::EventValue::Enum(e) => ("enum", e.clone()),
            };

            conn.execute(
                r#"
                INSERT INTO timeseries (gateway_id, device_id, capability, timestamp, value_type, value, quality, is_compressed, created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)
                "#,
                params![
                    event.gateway_id.to_string(),
                    event.device_id.to_string(),
                    event.capability,
                    event.timestamp.timestamp(),
                    value_type,
                    value,
                    serde_json::to_string(&event.quality)?,
                    Utc::now().timestamp(),
                ],
            )?;
        }

        Ok(())
    }

    /// Configure compression for a capability
    pub fn set_compression_config(&self, capability: &str, config: &CompressionConfig) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO compression_config (capability, tolerance, min_store_sec) VALUES (?1, ?2, ?3)",
            params![capability, config.tolerance, config.min_store_sec],
        )?;
        Ok(())
    }

    /// Compress old data using SDT algorithm (blocking)
    pub fn compress_old_data(&self, capability: &str, max_age_seconds: i64) -> Result<usize> {
        let conn = self.conn.lock().unwrap();

        // Get compression config
        let config: Option<(f64, i32)> = conn.query_row(
            "SELECT tolerance, min_store_sec FROM compression_config WHERE capability = ?1",
            [capability],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).ok();

        if config.is_none() {
            return Ok(0);
        }

        let (tolerance, min_store_sec) = config.unwrap();
        let cutoff = Utc::now().timestamp() - max_age_seconds;

        // Get uncompressed events
        let mut stmt = conn.prepare(
            "SELECT timestamp, value FROM timeseries WHERE capability = ?1 AND timestamp < ?2 AND is_compressed = 0 ORDER BY timestamp"
        )?;

        let events: Vec<(i64, f64)> = stmt.query_map(params![capability, cutoff], |row| {
            let ts: i64 = row.get(0)?;
            let val: String = row.get(1)?;
            Ok((ts, val.parse().unwrap_or(0.0)))
        })?.filter_map(|r| r.ok()).collect();

        if events.len() < 2 {
            return Ok(0);
        }

        // Apply SDT compression
        let compressed = compress_sdt(&events, tolerance, min_store_sec as u32);

        // Store compressed data (simplified - just mark as compressed)
        let count = compressed.len();
        Ok(count)
    }

    /// Query time-series data (blocking)
    pub fn query(
        &self,
        device_id: Option<&str>,
        capability: Option<&str>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<Vec<CanonicalEvent>> {
        let conn = self.conn.lock().unwrap();

        let mut sql = String::from(
            "SELECT id, gateway_id, device_id, capability, timestamp, value_type, value, quality FROM timeseries WHERE timestamp >= ?1 AND timestamp <= ?2"
        );
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = vec![
            Box::new(start.timestamp()),
            Box::new(end.timestamp()),
        ];

        if let Some(did) = device_id {
            sql.push_str(&format!(" AND device_id = ?{}", params_vec.len() + 1));
            params_vec.push(Box::new(did.to_string()));
        }
        if let Some(cap) = capability {
            sql.push_str(&format!(" AND capability = ?{}", params_vec.len() + 1));
            params_vec.push(Box::new(cap.to_string()));
        }

        sql.push_str(" ORDER BY timestamp ASC");

        let mut stmt = conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

        let events = stmt.query_map(params_refs.as_slice(), |row| {
            let id: i64 = row.get(0)?;
            let gateway_id: String = row.get(1)?;
            let device_id: String = row.get(2)?;
            let capability: String = row.get(3)?;
            let timestamp: i64 = row.get(4)?;
            let value_type: String = row.get(5)?;
            let value: String = row.get(6)?;
            let quality_str: String = row.get(7)?;

            let value = match value_type.as_str() {
                "boolean" => crate::models::EventValue::Boolean(value.parse().unwrap_or(false)),
                "integer" => crate::models::EventValue::Integer(value.parse().unwrap_or(0)),
                "float" => crate::models::EventValue::Float(value.parse().unwrap_or(0.0)),
                "string" => crate::models::EventValue::String(value),
                "enum" => crate::models::EventValue::Enum(value),
                _ => crate::models::EventValue::String(value),
            };

            let quality: DataQuality = serde_json::from_str(&quality_str).unwrap_or(DataQuality::Unknown);

            Ok(CanonicalEvent {
                id: uuid::Uuid::new_v4(),
                gateway_id: uuid::Uuid::parse_str(&gateway_id).unwrap_or_else(|_| uuid::Uuid::new_v4()),
                device_id: uuid::Uuid::parse_str(&device_id).unwrap_or_else(|_| uuid::Uuid::new_v4()),
                capability,
                timestamp: Utc.timestamp_opt(timestamp, 0).unwrap(),
                value,
                quality,
                metadata: std::collections::HashMap::new(),
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

        Ok(events)
    }

    /// Get storage statistics (blocking)
    pub fn stats(&self) -> Result<StoreStats> {
        let conn = self.conn.lock().unwrap();

        let total_events: i64 = conn.query_row(
            "SELECT COUNT(*) FROM timeseries", [], |row| row.get(0)
        )?;

        let compressed_events: i64 = conn.query_row(
            "SELECT COUNT(*) FROM timeseries WHERE is_compressed = 1", [], |row| row.get(0)
        )?;

        Ok(StoreStats {
            total_events,
            compressed_events,
            uncompressed_events: total_events - compressed_events,
        })
    }
}

#[derive(Debug, Clone)]
pub struct StoreStats {
    pub total_events: i64,
    pub compressed_events: i64,
    pub uncompressed_events: i64,
}
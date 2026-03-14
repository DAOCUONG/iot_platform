// Write-Ahead Log (WAL) implementation

use crate::error::Result;
use crate::models::{CanonicalEvent, DataQuality};
use chrono::{TimeZone, Utc};
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;

/// WAL (Write-Ahead Log) - hot storage for incoming events
/// Uses Mutex to make the struct Send + Sync
pub struct Wal {
    conn: Mutex<Connection>,
}

// Explicitly implement Send and Sync since Mutex provides thread safety
unsafe impl Send for Wal {}
unsafe impl Sync for Wal {}

impl Wal {
    /// Create a new WAL instance
    pub fn new(db_path: &Path) -> Result<Self> {
        let conn = Connection::open(db_path)?;
        Self::init_schema(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Initialize database schema
    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS events (
                id TEXT PRIMARY KEY,
                gateway_id TEXT NOT NULL,
                device_id TEXT NOT NULL,
                capability TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                value_type TEXT NOT NULL,
                value TEXT NOT NULL,
                quality TEXT NOT NULL,
                metadata TEXT,
                created_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_events_gateway ON events(gateway_id);
            CREATE INDEX IF NOT EXISTS idx_events_device ON events(device_id);
            CREATE INDEX IF NOT EXISTS idx_events_timestamp ON events(timestamp);
            CREATE INDEX IF NOT EXISTS idx_events_capability ON events(capability);

            -- Deduplication window table
            CREATE TABLE IF NOT EXISTS dedup_window (
                event_key TEXT PRIMARY KEY,
                expires_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_dedup_expires ON dedup_window(expires_at);
            "#,
        )?;
        Ok(())
    }

    /// Write an event to the WAL (blocking)
    pub fn write(&self, event: &CanonicalEvent) -> Result<()> {
        let conn = self.conn.lock().unwrap();

        // Serialize value
        let (value_type, value) = match &event.value {
            crate::models::EventValue::Boolean(b) => ("boolean", b.to_string()),
            crate::models::EventValue::Integer(i) => ("integer", i.to_string()),
            crate::models::EventValue::Float(f) => ("float", f.to_string()),
            crate::models::EventValue::String(s) => ("string", s.clone()),
            crate::models::EventValue::Enum(e) => ("enum", e.clone()),
        };

        let metadata = serde_json::to_string(&event.metadata)?;

        conn.execute(
            r#"
            INSERT INTO events (id, gateway_id, device_id, capability, timestamp, value_type, value, quality, metadata, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            "#,
            params![
                event.id.to_string(),
                event.gateway_id.to_string(),
                event.device_id.to_string(),
                event.capability,
                event.timestamp.timestamp(),
                value_type,
                value,
                serde_json::to_string(&event.quality)?,
                metadata,
                Utc::now().timestamp(),
            ],
        )?;

        Ok(())
    }

    /// Check for duplicates within the deduplication window (blocking)
    pub fn is_duplicate(&self, event: &CanonicalEvent) -> Result<bool> {
        let conn = self.conn.lock().unwrap();

        // Create deduplication key: device_id:capability:timestamp:value
        let value_str = match &event.value {
            crate::models::EventValue::Boolean(b) => b.to_string(),
            crate::models::EventValue::Integer(i) => i.to_string(),
            crate::models::EventValue::Float(f) => f.to_string(),
            crate::models::EventValue::String(s) => s.clone(),
            crate::models::EventValue::Enum(e) => e.clone(),
        };

        let dedup_key = format!(
            "{}:{}:{}:{}",
            event.device_id, event.capability, event.timestamp.timestamp(), value_str
        );

        // Check if key exists in window
        let exists: bool = conn.query_row(
            "SELECT 1 FROM dedup_window WHERE event_key = ?1",
            [&dedup_key],
            |_| Ok(true),
        ).unwrap_or(false);

        if !exists {
            // Add to dedup window (60 second TTL)
            let ttl = 60;
            let expires_at = Utc::now().timestamp() + ttl;
            conn.execute(
                "INSERT OR REPLACE INTO dedup_window (event_key, expires_at) VALUES (?1, ?2)",
                params![dedup_key, expires_at],
            )?;
        }

        Ok(exists)
    }

    /// Clean up expired dedup entries (blocking)
    pub fn cleanup_dedup(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute("DELETE FROM dedup_window WHERE expires_at < ?1", [now])?;
        Ok(())
    }

    /// Read events within a time range (blocking)
    pub fn read_range(
        &self,
        device_id: Option<Uuid>,
        capability: Option<&str>,
        start: chrono::DateTime<Utc>,
        end: chrono::DateTime<Utc>,
    ) -> Result<Vec<CanonicalEvent>> {
        let conn = self.conn.lock().unwrap();

        let mut sql = String::from(
            "SELECT id, gateway_id, device_id, capability, timestamp, value_type, value, quality, metadata FROM events WHERE timestamp >= ?1 AND timestamp <= ?2"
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
            let id: String = row.get(0)?;
            let gateway_id: String = row.get(1)?;
            let device_id: String = row.get(2)?;
            let capability: String = row.get(3)?;
            let timestamp: i64 = row.get(4)?;
            let value_type: String = row.get(5)?;
            let value: String = row.get(6)?;
            let quality: String = row.get(7)?;
            let metadata: String = row.get(8)?;

            let value = match value_type.as_str() {
                "boolean" => crate::models::EventValue::Boolean(value.parse().unwrap_or(false)),
                "integer" => crate::models::EventValue::Integer(value.parse().unwrap_or(0)),
                "float" => crate::models::EventValue::Float(value.parse().unwrap_or(0.0)),
                "string" => crate::models::EventValue::String(value),
                "enum" => crate::models::EventValue::Enum(value),
                _ => crate::models::EventValue::String(value),
            };

            let quality: DataQuality = serde_json::from_str(&quality).unwrap_or(DataQuality::Unknown);
            let metadata: std::collections::HashMap<String, String> =
                serde_json::from_str(&metadata).unwrap_or_default();

            Ok(CanonicalEvent {
                id: Uuid::parse_str(&id).unwrap_or_else(|_| Uuid::new_v4()),
                gateway_id: Uuid::parse_str(&gateway_id).unwrap_or_else(|_| Uuid::new_v4()),
                device_id: Uuid::parse_str(&device_id).unwrap_or_else(|_| Uuid::new_v4()),
                capability,
                timestamp: Utc.timestamp_opt(timestamp, 0).unwrap(),
                value,
                quality,
                metadata,
            })
        })?
        .filter_map(|r| r.ok())
        .collect();

        Ok(events)
    }

    /// Get total event count (blocking)
    pub fn count(&self) -> Result<i64> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn test_wal_write_and_read() {
        let temp_dir = TempDir::new().unwrap();
        let wal = Wal::new(&temp_dir.path().join("test.db")).unwrap();

        let event = CanonicalEvent {
            id: Uuid::new_v4(),
            gateway_id: Uuid::new_v4(),
            device_id: Uuid::new_v4(),
            capability: "temperature".to_string(),
            timestamp: Utc::now(),
            value: crate::models::EventValue::Float(25.5),
            quality: DataQuality::Good,
            metadata: std::collections::HashMap::new(),
        };

        wal.write(&event).unwrap();

        // Check count
        let count = wal.count().unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn test_dedup() {
        let temp_dir = TempDir::new().unwrap();
        let wal = Wal::new(&temp_dir.path().join("test.db")).unwrap();

        let event = CanonicalEvent {
            id: Uuid::new_v4(),
            gateway_id: Uuid::new_v4(),
            device_id: Uuid::new_v4(),
            capability: "temperature".to_string(),
            timestamp: Utc::now(),
            value: crate::models::EventValue::Float(25.5),
            quality: DataQuality::Good,
            metadata: std::collections::HashMap::new(),
        };

        // First write should succeed
        assert!(!wal.is_duplicate(&event).unwrap());
        wal.write(&event).unwrap();

        // Second write should be detected as duplicate
        let event2 = CanonicalEvent {
            id: Uuid::new_v4(),
            ..event.clone()
        };
        assert!(wal.is_duplicate(&event2).unwrap());
    }
}
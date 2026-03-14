// Database module - Full storage for all entities

use rusqlite::{params, Connection, Result};
use std::path::Path;
use std::sync::Mutex;
use uuid::Uuid;
use chrono::{Utc, TimeZone};

pub struct Database {
    conn: Mutex<Connection>,
}

unsafe impl Send for Database {}
unsafe impl Sync for Database {}

impl Database {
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
            -- Users table
            CREATE TABLE IF NOT EXISTS users (
                id TEXT PRIMARY KEY,
                email TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                role TEXT DEFAULT 'user',
                password_hash TEXT,
                status TEXT DEFAULT 'active',
                last_login_at INTEGER,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- Sites table
            CREATE TABLE IF NOT EXISTS sites (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                timezone TEXT DEFAULT 'UTC',
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- Gateways table
            CREATE TABLE IF NOT EXISTS gateways (
                id TEXT PRIMARY KEY,
                site_id TEXT,
                name TEXT NOT NULL,
                status TEXT DEFAULT 'offline',
                metadata TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                FOREIGN KEY (site_id) REFERENCES sites(id)
            );

            -- Profiles table
            CREATE TABLE IF NOT EXISTS profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- Capabilities table
            CREATE TABLE IF NOT EXISTS capabilities (
                id TEXT PRIMARY KEY,
                profile_id TEXT NOT NULL,
                name TEXT NOT NULL,
                data_type TEXT NOT NULL,
                unit TEXT,
                writable INTEGER DEFAULT 0,
                compression_tolerance REAL,
                compression_min_store_sec INTEGER,
                created_at INTEGER NOT NULL,
                FOREIGN KEY (profile_id) REFERENCES profiles(id)
            );

            -- Devices table
            CREATE TABLE IF NOT EXISTS devices (
                id TEXT PRIMARY KEY,
                site_id TEXT,
                gateway_id TEXT,
                profile_id TEXT,
                name TEXT NOT NULL,
                protocol TEXT NOT NULL,
                status TEXT DEFAULT 'offline',
                metadata TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                FOREIGN KEY (site_id) REFERENCES sites(id),
                FOREIGN KEY (gateway_id) REFERENCES gateways(id),
                FOREIGN KEY (profile_id) REFERENCES profiles(id)
            );

            -- Rules table
            CREATE TABLE IF NOT EXISTS rules (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                site_id TEXT NOT NULL,
                condition TEXT NOT NULL,
                actions TEXT NOT NULL,
                severity TEXT NOT NULL,
                enabled INTEGER DEFAULT 1,
                gateway_local INTEGER DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                FOREIGN KEY (site_id) REFERENCES sites(id)
            );

            -- Rule instances table
            CREATE TABLE IF NOT EXISTS rule_instances (
                id TEXT PRIMARY KEY,
                rule_id TEXT NOT NULL,
                device_id TEXT NOT NULL,
                status TEXT NOT NULL,
                triggered_at INTEGER NOT NULL,
                acknowledged INTEGER DEFAULT 0,
                FOREIGN KEY (rule_id) REFERENCES rules(id),
                FOREIGN KEY (device_id) REFERENCES devices(id)
            );

            -- Credentials table
            CREATE TABLE IF NOT EXISTS credentials (
                id TEXT PRIMARY KEY,
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                name TEXT NOT NULL,
                pem_content TEXT,
                issued_at INTEGER NOT NULL,
                expires_at INTEGER,
                revoked INTEGER DEFAULT 0
            );

            -- API Keys table
            CREATE TABLE IF NOT EXISTS api_keys (
                id TEXT PRIMARY KEY,
                key_hash TEXT NOT NULL UNIQUE,
                name TEXT NOT NULL,
                description TEXT,
                entity_type TEXT NOT NULL,
                entity_id TEXT,
                permissions TEXT NOT NULL,
                expires_at INTEGER,
                last_used_at INTEGER,
                created_at INTEGER NOT NULL,
                revoked INTEGER DEFAULT 0
            );

            -- Gateway events table
            CREATE TABLE IF NOT EXISTS gateway_events (
                id TEXT PRIMARY KEY,
                gateway_id TEXT NOT NULL,
                event_type TEXT NOT NULL,
                message TEXT,
                created_at INTEGER NOT NULL,
                FOREIGN KEY (gateway_id) REFERENCES gateways(id)
            );

            -- Gateway config tables
            CREATE TABLE IF NOT EXISTS gateway_devicemaps (
                gateway_id TEXT PRIMARY KEY,
                maps TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS gateway_opcsubscriptions (
                gateway_id TEXT PRIMARY KEY,
                subscriptions TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            -- Indexes
            CREATE INDEX IF NOT EXISTS idx_gateways_site ON gateways(site_id);
            CREATE INDEX IF NOT EXISTS idx_capabilities_profile ON capabilities(profile_id);
            CREATE INDEX IF NOT EXISTS idx_devices_site ON devices(site_id);
            CREATE INDEX IF NOT EXISTS idx_devices_gateway ON devices(gateway_id);
            CREATE INDEX IF NOT EXISTS idx_devices_profile ON devices(profile_id);
            CREATE INDEX IF NOT EXISTS idx_rules_site ON rules(site_id);
            CREATE INDEX IF NOT EXISTS idx_rule_instances_rule ON rule_instances(rule_id);
            CREATE INDEX IF NOT EXISTS idx_rule_instances_device ON rule_instances(device_id);
            CREATE INDEX IF NOT EXISTS idx_credentials_entity ON credentials(entity_type, entity_id);
            CREATE INDEX IF NOT EXISTS idx_gateway_events_gateway ON gateway_events(gateway_id);
            "#,
        )?;
        Ok(())
    }

    // ============== USERS ==============

    pub fn create_user(&self, id: &Uuid, email: &str, name: &str, password_hash: Option<&str>, role: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO users (id, email, name, role, password_hash, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6, ?7)",
            params![id.to_string(), email, name, role, password_hash, now, now],
        )?;
        Ok(())
    }

    pub fn get_user(&self, id: &Uuid) -> Result<Option<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, email, name, role, password_hash, status, last_login_at, created_at, updated_at FROM users WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(User {
                id: row.get(0)?,
                email: row.get(1)?,
                name: row.get(2)?,
                role: row.get(3)?,
                password_hash: row.get(4)?,
                status: row.get(5)?,
                last_login_at: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn get_user_by_email(&self, email: &str) -> Result<Option<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, email, name, role, password_hash, status, last_login_at, created_at, updated_at FROM users WHERE email = ?1")?;
        let mut rows = stmt.query(params![email])?;
        if let Some(row) = rows.next()? {
            Ok(Some(User {
                id: row.get(0)?,
                email: row.get(1)?,
                name: row.get(2)?,
                role: row.get(3)?,
                password_hash: row.get(4)?,
                status: row.get(5)?,
                last_login_at: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn list_users(&self) -> Result<Vec<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, email, name, role, password_hash, status, last_login_at, created_at, updated_at FROM users ORDER BY name")?;
        let users = stmt.query_map([], |row| {
            Ok(User {
                id: row.get(0)?,
                email: row.get(1)?,
                name: row.get(2)?,
                role: row.get(3)?,
                password_hash: row.get(4)?,
                status: row.get(5)?,
                last_login_at: row.get(6)?,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(users)
    }

    pub fn update_user(&self, id: &Uuid, name: &str, role: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        let affected = conn.execute(
            "UPDATE users SET name = ?1, role = ?2, updated_at = ?3 WHERE id = ?4",
            params![name, role, now, id.to_string()],
        )?;
        Ok(affected > 0)
    }

    pub fn update_user_password(&self, id: &Uuid, password_hash: &str) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        let affected = conn.execute(
            "UPDATE users SET password_hash = ?1, updated_at = ?2 WHERE id = ?3",
            params![password_hash, now, id.to_string()],
        )?;
        Ok(affected > 0)
    }

    pub fn update_user_last_login(&self, id: &Uuid) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
            params![now, id.to_string()],
        )?;
        Ok(())
    }

    pub fn delete_user(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM users WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    // ============== SITES ==============
    pub fn create_site(&self, id: &Uuid, name: &str, timezone: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO sites (id, name, timezone, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id.to_string(), name, timezone, now, now],
        )?;
        Ok(())
    }

    pub fn list_sites(&self) -> Result<Vec<Site>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, timezone, created_at, updated_at FROM sites ORDER BY name")?;
        let sites = stmt.query_map([], |row| {
            Ok(Site {
                id: row.get(0)?,
                name: row.get(1)?,
                timezone: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(sites)
    }

    pub fn get_site(&self, id: &Uuid) -> Result<Option<Site>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, timezone, created_at, updated_at FROM sites WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Site {
                id: row.get(0)?,
                name: row.get(1)?,
                timezone: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_site(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM sites WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    // ============== PROFILES ==============
    pub fn create_profile(&self, id: &Uuid, name: &str, description: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO profiles (id, name, description, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id.to_string(), name, description, now, now],
        )?;
        Ok(())
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, description, created_at, updated_at FROM profiles ORDER BY name")?;
        let profiles = stmt.query_map([], |row| {
            Ok(Profile {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(profiles)
    }

    pub fn get_profile(&self, id: &Uuid) -> Result<Option<Profile>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, description, created_at, updated_at FROM profiles WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Profile {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                updated_at: row.get(4)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_profile(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        // Delete capabilities first
        conn.execute("DELETE FROM capabilities WHERE profile_id = ?1", params![id.to_string()])?;
        let affected = conn.execute("DELETE FROM profiles WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    // ============== CAPABILITIES ==============
    pub fn add_capability(&self, id: &Uuid, profile_id: &Uuid, name: &str, data_type: &str, unit: Option<&str>, writable: bool, tolerance: Option<f64>, min_store_sec: Option<i32>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO capabilities (id, profile_id, name, data_type, unit, writable, compression_tolerance, compression_min_store_sec, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id.to_string(), profile_id.to_string(), name, data_type, unit, writable as i32, tolerance, min_store_sec, now],
        )?;
        Ok(())
    }

    pub fn list_capabilities(&self, profile_id: &Uuid) -> Result<Vec<Capability>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, profile_id, name, data_type, unit, writable, compression_tolerance, compression_min_store_sec, created_at FROM capabilities WHERE profile_id = ?1 ORDER BY name")?;
        let caps = stmt.query_map(params![profile_id.to_string()], |row| {
            Ok(Capability {
                id: row.get(0)?,
                profile_id: row.get(1)?,
                name: row.get(2)?,
                data_type: row.get(3)?,
                unit: row.get(4)?,
                writable: row.get::<_, i32>(5)? != 0,
                compression_tolerance: row.get(6)?,
                compression_min_store_sec: row.get(7)?,
                created_at: row.get(8)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(caps)
    }

    // ============== DEVICES ==============
    pub fn create_device(&self, id: &Uuid, site_id: Option<&Uuid>, gateway_id: Option<&Uuid>, profile_id: Option<&Uuid>, name: &str, protocol: &str, metadata: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO devices (id, site_id, gateway_id, profile_id, name, protocol, status, metadata, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'offline', ?7, ?8, ?9)",
            params![
                id.to_string(),
                site_id.map(|u| u.to_string()),
                gateway_id.map(|u| u.to_string()),
                profile_id.map(|u| u.to_string()),
                name,
                protocol,
                metadata,
                now,
                now
            ],
        )?;
        Ok(())
    }

    pub fn list_devices(&self, site_id: Option<&Uuid>, gateway_id: Option<&Uuid>) -> Result<Vec<Device>> {
        let conn = self.conn.lock().unwrap();
        let mut sql = String::from("SELECT id, site_id, gateway_id, profile_id, name, protocol, status, metadata, created_at, updated_at FROM devices WHERE 1=1");
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(sid) = site_id {
            sql.push_str(" AND site_id = ?");
            params_vec.push(Box::new(sid.to_string()));
        }
        if let Some(gid) = gateway_id {
            sql.push_str(" AND gateway_id = ?");
            params_vec.push(Box::new(gid.to_string()));
        }
        sql.push_str(" ORDER BY name");

        let mut stmt = conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

        let devices = stmt.query_map(params_refs.as_slice(), |row| {
            Ok(Device {
                id: row.get(0)?,
                site_id: row.get(1)?,
                gateway_id: row.get(2)?,
                profile_id: row.get(3)?,
                name: row.get(4)?,
                protocol: row.get(5)?,
                status: row.get(6)?,
                metadata: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(devices)
    }

    pub fn get_device(&self, id: &Uuid) -> Result<Option<Device>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, site_id, gateway_id, profile_id, name, protocol, status, metadata, created_at, updated_at FROM devices WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Device {
                id: row.get(0)?,
                site_id: row.get(1)?,
                gateway_id: row.get(2)?,
                profile_id: row.get(3)?,
                name: row.get(4)?,
                protocol: row.get(5)?,
                status: row.get(6)?,
                metadata: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_device(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM devices WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    pub fn update_device_name(&self, id: &Uuid, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute("UPDATE devices SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id.to_string()])?;
        Ok(())
    }

    pub fn update_device_gateway(&self, id: &Uuid, gateway_id: &Uuid) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute("UPDATE devices SET gateway_id = ?1, updated_at = ?2 WHERE id = ?3", params![gateway_id.to_string(), now, id.to_string()])?;
        Ok(())
    }

    pub fn update_device_profile(&self, id: &Uuid, profile_id: &Uuid) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute("UPDATE devices SET profile_id = ?1, updated_at = ?2 WHERE id = ?3", params![profile_id.to_string(), now, id.to_string()])?;
        Ok(())
    }

    // ============== GATEWAYS ==============
    pub fn create_gateway(&self, id: &Uuid, site_id: Option<&Uuid>, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO gateways (id, site_id, name, status, created_at, updated_at) VALUES (?1, ?2, ?3, 'offline', ?4, ?5)",
            params![id.to_string(), site_id.map(|u| u.to_string()), name, now, now],
        )?;
        Ok(())
    }

    pub fn list_gateways(&self, site_id: Option<&Uuid>) -> Result<Vec<Gateway>> {
        let conn = self.conn.lock().unwrap();
        let sql = if site_id.is_some() {
            "SELECT id, site_id, name, status, metadata, created_at, updated_at FROM gateways WHERE site_id = ?1 ORDER BY name"
        } else {
            "SELECT id, site_id, name, status, metadata, created_at, updated_at FROM gateways ORDER BY name"
        };

        let mut stmt = conn.prepare(sql)?;

        let gateways = if let Some(sid) = site_id {
            stmt.query_map(params![sid.to_string()], |row| {
                Ok(Gateway {
                    id: row.get(0)?,
                    site_id: row.get(1)?,
                    name: row.get(2)?,
                    status: row.get(3)?,
                    metadata: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })?.filter_map(|r| r.ok()).collect()
        } else {
            stmt.query_map([], |row| {
                Ok(Gateway {
                    id: row.get(0)?,
                    site_id: row.get(1)?,
                    name: row.get(2)?,
                    status: row.get(3)?,
                    metadata: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })?.filter_map(|r| r.ok()).collect()
        };
        Ok(gateways)
    }

    pub fn get_gateway(&self, id: &Uuid) -> Result<Option<Gateway>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, site_id, name, status, metadata, created_at, updated_at FROM gateways WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Gateway {
                id: row.get(0)?,
                site_id: row.get(1)?,
                name: row.get(2)?,
                status: row.get(3)?,
                metadata: row.get(4)?,
                created_at: row.get(5)?,
                updated_at: row.get(6)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_gateway(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM gateways WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    // ============== RULES ==============
    pub fn create_rule(&self, id: &Uuid, name: &str, site_id: &str, condition: &str, actions: &str, severity: &str, enabled: bool, gateway_local: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO rules (id, name, site_id, condition, actions, severity, enabled, gateway_local, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![id.to_string(), name, site_id, condition, actions, severity, enabled as i32, gateway_local as i32, now, now],
        )?;
        Ok(())
    }

    pub fn list_rules(&self, site_id: Option<&str>, enabled: Option<bool>) -> Result<Vec<Rule>> {
        let conn = self.conn.lock().unwrap();
        let mut sql = String::from("SELECT id, name, site_id, condition, actions, severity, enabled, gateway_local, created_at, updated_at FROM rules WHERE 1=1");
        let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();

        if let Some(sid) = site_id {
            sql.push_str(" AND site_id = ?");
            params_vec.push(Box::new(sid.to_string()));
        }
        if let Some(enabled) = enabled {
            sql.push_str(" AND enabled = ?");
            params_vec.push(Box::new(enabled as i32));
        }
        sql.push_str(" ORDER BY name");

        let mut stmt = conn.prepare(&sql)?;
        let params_refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|p| p.as_ref()).collect();

        let rules = stmt.query_map(params_refs.as_slice(), |row| {
            Ok(Rule {
                id: row.get(0)?,
                name: row.get(1)?,
                site_id: row.get(2)?,
                condition: row.get(3)?,
                actions: row.get(4)?,
                severity: row.get(5)?,
                enabled: row.get::<_, i32>(6)? != 0,
                gateway_local: row.get::<_, i32>(7)? != 0,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(rules)
    }

    pub fn get_rule(&self, id: &Uuid) -> Result<Option<Rule>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, name, site_id, condition, actions, severity, enabled, gateway_local, created_at, updated_at FROM rules WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Rule {
                id: row.get(0)?,
                name: row.get(1)?,
                site_id: row.get(2)?,
                condition: row.get(3)?,
                actions: row.get(4)?,
                severity: row.get(5)?,
                enabled: row.get::<_, i32>(6)? != 0,
                gateway_local: row.get::<_, i32>(7)? != 0,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn delete_rule(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM rule_instances WHERE rule_id = ?1", params![id.to_string()])?;
        let affected = conn.execute("DELETE FROM rules WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    pub fn update_rule_enabled(&self, id: &Uuid, enabled: bool) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute("UPDATE rules SET enabled = ?1, updated_at = ?2 WHERE id = ?3", params![enabled as i32, now, id.to_string()])?;
        Ok(())
    }

    // ============== ADDITIONAL SITE METHODS ==============
    pub fn update_site(&self, id: &Uuid, name: Option<&str>, timezone: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        if let Some(name) = name {
            conn.execute("UPDATE sites SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id.to_string()])?;
        }
        if let Some(tz) = timezone {
            conn.execute("UPDATE sites SET timezone = ?1, updated_at = ?2 WHERE id = ?3", params![tz, now, id.to_string()])?;
        }
        Ok(())
    }

    pub fn get_site_device_stats(&self, site_id: &Uuid) -> Result<SiteHealthStats> {
        let conn = self.conn.lock().unwrap();
        let total: i64 = conn.query_row(
            "SELECT COUNT(*) FROM devices WHERE site_id = ?1", [site_id.to_string()], |r| r.get(0)
        ).unwrap_or(0);
        let online: i64 = conn.query_row(
            "SELECT COUNT(*) FROM devices WHERE site_id = ?1 AND status = 'online'", [site_id.to_string()], |r| r.get(0)
        ).unwrap_or(0);
        let offline: i64 = conn.query_row(
            "SELECT COUNT(*) FROM devices WHERE site_id = ?1 AND status = 'offline'", [site_id.to_string()], |r| r.get(0)
        ).unwrap_or(0);
        Ok(SiteHealthStats { total, online, offline, degraded: total - online - offline })
    }

    // ============== ADDITIONAL GATEWAY METHODS ==============
    pub fn update_gateway(&self, id: &Uuid, name: Option<&str>, site_id: Option<&Uuid>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        if let Some(name) = name {
            conn.execute("UPDATE gateways SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id.to_string()])?;
        }
        if let Some(sid) = site_id {
            conn.execute("UPDATE gateways SET site_id = ?1, updated_at = ?2 WHERE id = ?3", params![sid.to_string(), now, id.to_string()])?;
        }
        Ok(())
    }

    pub fn get_gateway_status(&self, id: &Uuid) -> Result<GatewayStatus> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT g.id, g.status, COUNT(d.id) as device_count, SUM(CASE WHEN d.status = 'online' THEN 1 ELSE 0 END) as online_count FROM gateways g LEFT JOIN devices d ON d.gateway_id = g.id WHERE g.id = ?1 GROUP BY g.id")?;
        let result = stmt.query_row(params![id.to_string()], |row| {
            Ok(GatewayStatus {
                gateway_id: row.get(0)?,
                status: row.get(1)?,
                total_devices: row.get(2)?,
                online_devices: row.get(3)?,
            })
        }).ok();
        Ok(result.unwrap_or(GatewayStatus {
            gateway_id: id.to_string(),
            status: "offline".to_string(),
            total_devices: 0,
            online_devices: 0,
        }))
    }

    pub fn add_gateway_event(&self, id: &Uuid, event_type: &str, message: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let event_id = Uuid::new_v4();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO gateway_events (id, gateway_id, event_type, message, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![event_id.to_string(), id.to_string(), event_type, message, now],
        )?;
        Ok(())
    }

    pub fn list_gateway_events(&self, gateway_id: &Uuid, limit: i32) -> Result<Vec<GatewayEvent>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, gateway_id, event_type, message, created_at FROM gateway_events WHERE gateway_id = ?1 ORDER BY created_at DESC LIMIT ?2")?;
        let events = stmt.query_map(params![gateway_id.to_string(), limit], |row| {
            Ok(GatewayEvent {
                id: row.get(0)?,
                gateway_id: row.get(1)?,
                event_type: row.get(2)?,
                message: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(events)
    }

    pub fn save_devicemaps(&self, gateway_id: &Uuid, maps: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT OR REPLACE INTO gateway_devicemaps (gateway_id, maps, updated_at) VALUES (?1, ?2, ?3)",
            params![gateway_id.to_string(), maps, now],
        )?;
        Ok(())
    }

    pub fn save_opcsubscriptions(&self, gateway_id: &Uuid, subs: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT OR REPLACE INTO gateway_opcsubscriptions (gateway_id, subscriptions, updated_at) VALUES (?1, ?2, ?3)",
            params![gateway_id.to_string(), subs, now],
        )?;
        Ok(())
    }

    // ============== ADDITIONAL PROFILE METHODS ==============
    pub fn update_profile(&self, id: &Uuid, name: Option<&str>, description: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        if let Some(name) = name {
            conn.execute("UPDATE profiles SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id.to_string()])?;
        }
        if let Some(desc) = description {
            conn.execute("UPDATE profiles SET description = ?1, updated_at = ?2 WHERE id = ?3", params![desc, now, id.to_string()])?;
        }
        Ok(())
    }

    pub fn update_capability(&self, id: &Uuid, name: Option<&str>, unit: Option<&str>, writable: Option<bool>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        if let Some(name) = name {
            conn.execute("UPDATE capabilities SET name = ?1 WHERE id = ?2", params![name, id.to_string()])?;
        }
        if let Some(unit) = unit {
            conn.execute("UPDATE capabilities SET unit = ?1 WHERE id = ?2", params![unit, id.to_string()])?;
        }
        if let Some(writable) = writable {
            conn.execute("UPDATE capabilities SET writable = ?1 WHERE id = ?2", params![writable as i32, id.to_string()])?;
        }
        Ok(())
    }

    // ============== ADDITIONAL RULE METHODS ==============
    pub fn update_rule(&self, id: &Uuid, name: Option<&str>, condition: Option<&str>, actions: Option<&str>, severity: Option<&str>, gateway_local: Option<bool>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        if let Some(name) = name {
            conn.execute("UPDATE rules SET name = ?1, updated_at = ?2 WHERE id = ?3", params![name, now, id.to_string()])?;
        }
        if let Some(cond) = condition {
            conn.execute("UPDATE rules SET condition = ?1, updated_at = ?2 WHERE id = ?3", params![cond, now, id.to_string()])?;
        }
        if let Some(acts) = actions {
            conn.execute("UPDATE rules SET actions = ?1, updated_at = ?2 WHERE id = ?3", params![acts, now, id.to_string()])?;
        }
        if let Some(sev) = severity {
            conn.execute("UPDATE rules SET severity = ?1, updated_at = ?2 WHERE id = ?3", params![sev, now, id.to_string()])?;
        }
        if let Some(gl) = gateway_local {
            conn.execute("UPDATE rules SET gateway_local = ?1, updated_at = ?2 WHERE id = ?3", params![gl as i32, now, id.to_string()])?;
        }
        Ok(())
    }

    // ============== CREDENTIALS ==============
    pub fn create_credential(&self, id: &Uuid, entity_type: &str, entity_id: &str, name: &str, pem_content: Option<&str>, expires_at: Option<i64>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO credentials (id, entity_type, entity_id, name, pem_content, issued_at, expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id.to_string(), entity_type, entity_id, name, pem_content, now, expires_at],
        )?;
        Ok(())
    }

    pub fn list_credentials(&self, entity_type: &str, entity_id: &str) -> Result<Vec<Credential>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, entity_type, entity_id, name, issued_at, expires_at, revoked FROM credentials WHERE entity_type = ?1 AND entity_id = ?2")?;
        let creds = stmt.query_map(params![entity_type, entity_id], |row| {
            Ok(Credential {
                id: row.get(0)?,
                entity_type: row.get(1)?,
                entity_id: row.get(2)?,
                name: row.get(3)?,
                issued_at: row.get(4)?,
                expires_at: row.get(5)?,
                revoked: row.get::<_, i32>(6)? != 0,
            })
        })?.filter_map(|r| r.ok()).collect();
        Ok(creds)
    }

    pub fn revoke_credential(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("UPDATE credentials SET revoked = 1 WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    pub fn get_credential(&self, id: &Uuid) -> Result<Option<Credential>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, entity_type, entity_id, name, issued_at, expires_at, revoked FROM credentials WHERE id = ?1")?;
        let mut rows = stmt.query(params![id.to_string()])?;
        if let Some(row) = rows.next()? {
            Ok(Some(Credential {
                id: row.get(0)?,
                entity_type: row.get(1)?,
                entity_id: row.get(2)?,
                name: row.get(3)?,
                issued_at: row.get(4)?,
                expires_at: row.get(5)?,
                revoked: row.get::<_, i32>(6)? != 0,
            }))
        } else {
            Ok(None)
        }
    }

    // ============== API KEY METHODS ==============

    pub fn create_api_key(&self, id: &Uuid, key_hash: &str, name: &str, description: Option<&str>, entity_type: &str, entity_id: Option<&str>, permissions: &str, expires_at: Option<i64>) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO api_keys (id, key_hash, name, description, entity_type, entity_id, permissions, expires_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![id.to_string(), key_hash, name, description, entity_type, entity_id, permissions, expires_at, now],
        )?;
        Ok(())
    }

    pub fn get_api_key_by_hash(&self, key_hash: &str) -> Result<Option<ApiKey>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id, key_hash, name, description, entity_type, entity_id, permissions, expires_at, last_used_at, created_at, revoked FROM api_keys WHERE key_hash = ?1 AND revoked = 0")?;
        let mut rows = stmt.query(params![key_hash])?;
        if let Some(row) = rows.next()? {
            Ok(Some(ApiKey {
                id: row.get(0)?,
                key_hash: row.get(1)?,
                name: row.get(2)?,
                description: row.get(3)?,
                entity_type: row.get(4)?,
                entity_id: row.get(5)?,
                permissions: row.get(6)?,
                expires_at: row.get(7)?,
                last_used_at: row.get(8)?,
                created_at: row.get(9)?,
                revoked: row.get::<_, i32>(10)? != 0,
            }))
        } else {
            Ok(None)
        }
    }

    pub fn update_api_key_last_used(&self, id: &Uuid) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute("UPDATE api_keys SET last_used_at = ?1 WHERE id = ?2", params![now, id.to_string()])?;
        Ok(())
    }

    pub fn list_api_keys(&self, entity_type: Option<&str>, entity_id: Option<&str>) -> Result<Vec<ApiKey>> {
        let conn = self.conn.lock().unwrap();

        let keys = match (entity_type, entity_id) {
            (Some(et), Some(eid)) => {
                let mut stmt = conn.prepare(
                    "SELECT id, key_hash, name, description, entity_type, entity_id, permissions, expires_at, last_used_at, created_at, revoked FROM api_keys WHERE entity_type = ?1 AND entity_id = ?2"
                )?;
                let rows = stmt.query_map(params![et, eid], |row| {
                    Ok(ApiKey {
                        id: row.get(0)?,
                        key_hash: row.get(1)?,
                        name: row.get(2)?,
                        description: row.get(3)?,
                        entity_type: row.get(4)?,
                        entity_id: row.get(5)?,
                        permissions: row.get(6)?,
                        expires_at: row.get(7)?,
                        last_used_at: row.get(8)?,
                        created_at: row.get(9)?,
                        revoked: row.get::<_, i32>(10)? != 0,
                    })
                })?;
                rows.filter_map(|r| r.ok()).collect()
            }
            (Some(et), None) => {
                let mut stmt = conn.prepare(
                    "SELECT id, key_hash, name, description, entity_type, entity_id, permissions, expires_at, last_used_at, created_at, revoked FROM api_keys WHERE entity_type = ?1"
                )?;
                let rows = stmt.query_map(params![et], |row| {
                    Ok(ApiKey {
                        id: row.get(0)?,
                        key_hash: row.get(1)?,
                        name: row.get(2)?,
                        description: row.get(3)?,
                        entity_type: row.get(4)?,
                        entity_id: row.get(5)?,
                        permissions: row.get(6)?,
                        expires_at: row.get(7)?,
                        last_used_at: row.get(8)?,
                        created_at: row.get(9)?,
                        revoked: row.get::<_, i32>(10)? != 0,
                    })
                })?;
                rows.filter_map(|r| r.ok()).collect()
            }
            _ => {
                let mut stmt = conn.prepare(
                    "SELECT id, key_hash, name, description, entity_type, entity_id, permissions, expires_at, last_used_at, created_at, revoked FROM api_keys"
                )?;
                let rows = stmt.query_map([], |row| {
                    Ok(ApiKey {
                        id: row.get(0)?,
                        key_hash: row.get(1)?,
                        name: row.get(2)?,
                        description: row.get(3)?,
                        entity_type: row.get(4)?,
                        entity_id: row.get(5)?,
                        permissions: row.get(6)?,
                        expires_at: row.get(7)?,
                        last_used_at: row.get(8)?,
                        created_at: row.get(9)?,
                        revoked: row.get::<_, i32>(10)? != 0,
                    })
                })?;
                rows.filter_map(|r| r.ok()).collect()
            }
        };

        Ok(keys)
    }

    pub fn revoke_api_key(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("UPDATE api_keys SET revoked = 1 WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }

    pub fn delete_api_key(&self, id: &Uuid) -> Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM api_keys WHERE id = ?1", params![id.to_string()])?;
        Ok(affected > 0)
    }
}

// ============== DATA MODELS ==============

#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    pub role: String,
    pub password_hash: Option<String>,
    pub status: String,
    pub last_login_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct Site {
    pub id: String,
    pub name: String,
    pub timezone: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct Gateway {
    pub id: String,
    pub site_id: Option<String>,
    pub name: String,
    pub status: String,
    pub metadata: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct Capability {
    pub id: String,
    pub profile_id: String,
    pub name: String,
    pub data_type: String,
    pub unit: Option<String>,
    pub writable: bool,
    pub compression_tolerance: Option<f64>,
    pub compression_min_store_sec: Option<i32>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct Device {
    pub id: String,
    pub site_id: Option<String>,
    pub gateway_id: Option<String>,
    pub profile_id: Option<String>,
    pub name: String,
    pub protocol: String,
    pub status: String,
    pub metadata: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub site_id: String,
    pub condition: String,
    pub actions: String,
    pub severity: String,
    pub enabled: bool,
    pub gateway_local: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct SiteHealthStats {
    pub total: i64,
    pub online: i64,
    pub offline: i64,
    pub degraded: i64,
}

#[derive(Debug, Clone)]
pub struct GatewayStatus {
    pub gateway_id: String,
    pub status: String,
    pub total_devices: i64,
    pub online_devices: i64,
}

#[derive(Debug, Clone)]
pub struct GatewayEvent {
    pub id: String,
    pub gateway_id: String,
    pub event_type: String,
    pub message: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct Credential {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub name: String,
    pub issued_at: i64,
    pub expires_at: Option<i64>,
    pub revoked: bool,
}

#[derive(Debug, Clone)]
pub struct ApiKey {
    pub id: String,
    pub key_hash: String,
    pub name: String,
    pub description: Option<String>,
    pub entity_type: String,
    pub entity_id: Option<String>,
    pub permissions: String,
    pub expires_at: Option<i64>,
    pub last_used_at: Option<i64>,
    pub created_at: i64,
    pub revoked: bool,
}
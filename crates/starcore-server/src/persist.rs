use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use starcore_core::error::CoreError;
use starcore_core::events::LogEntry;
use starcore_engine::Workflow;
use uuid::Uuid;

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| CoreError::msg(e.to_string()))?;
        }
        let conn = Connection::open(path).map_err(|e| CoreError::msg(e.to_string()))?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS kv (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS workflows (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS execution_log (
                id TEXT PRIMARY KEY,
                ts INTEGER NOT NULL,
                workflow_id TEXT,
                workflow_name TEXT,
                event TEXT NOT NULL,
                detail TEXT NOT NULL,
                ok INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS dashboards (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL
            );
            "#,
        )
        .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn get_kv(&self, key: &str) -> Result<Option<String>, CoreError> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT value FROM kv WHERE key = ?1", params![key], |r| r.get(0))
            .optional()
            .map_err(|e| CoreError::msg(e.to_string()))
    }

    pub fn set_kv(&self, key: &str, value: &str) -> Result<(), CoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO kv(key, value) VALUES(?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(())
    }

    pub fn list_workflows(&self) -> Result<Vec<Workflow>, CoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT json FROM workflows ORDER BY updated_at DESC")
            .map_err(|e| CoreError::msg(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| CoreError::msg(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let json = row.map_err(|e| CoreError::msg(e.to_string()))?;
            let wf: Workflow = serde_json::from_str(&json).map_err(|e| CoreError::msg(e.to_string()))?;
            out.push(wf);
        }
        Ok(out)
    }

    pub fn save_workflow(&self, wf: &Workflow) -> Result<(), CoreError> {
        wf.validate().map_err(CoreError::Invalid)?;
        let json = serde_json::to_string(wf).map_err(|e| CoreError::msg(e.to_string()))?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO workflows(id, json, updated_at) VALUES(?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
            params![wf.id, json, chrono::Utc::now().timestamp_millis()],
        )
        .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(())
    }

    pub fn delete_workflow(&self, id: &str) -> Result<(), CoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workflows WHERE id = ?1", params![id])
            .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(())
    }

    pub fn append_log(&self, entry: &LogEntry) -> Result<(), CoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO execution_log(id, ts, workflow_id, workflow_name, event, detail, ok)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                entry.id,
                entry.ts,
                entry.workflow_id,
                entry.workflow_name,
                entry.event,
                entry.detail,
                if entry.ok { 1 } else { 0 }
            ],
        )
        .map_err(|e| CoreError::msg(e.to_string()))?;
        // Bound the log.
        conn.execute(
            "DELETE FROM execution_log WHERE id IN (
                SELECT id FROM execution_log ORDER BY ts DESC LIMIT -1 OFFSET 500
            )",
            [],
        )
        .ok();
        Ok(())
    }

    pub fn list_log(&self, limit: usize) -> Result<Vec<LogEntry>, CoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, ts, workflow_id, workflow_name, event, detail, ok
                 FROM execution_log ORDER BY ts DESC LIMIT ?1",
            )
            .map_err(|e| CoreError::msg(e.to_string()))?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(LogEntry {
                    id: r.get(0)?,
                    ts: r.get(1)?,
                    workflow_id: r.get(2)?,
                    workflow_name: r.get(3)?,
                    event: r.get(4)?,
                    detail: r.get(5)?,
                    ok: r.get::<_, i64>(6)? != 0,
                })
            })
            .map_err(|e| CoreError::msg(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| CoreError::msg(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn clear_log(&self) -> Result<(), CoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM execution_log", [])
            .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(())
    }

    pub fn get_dashboard(&self, id: &str) -> Result<Option<Value>, CoreError> {
        let conn = self.conn.lock().unwrap();
        let json: Option<String> = conn
            .query_row("SELECT json FROM dashboards WHERE id = ?1", params![id], |r| r.get(0))
            .optional()
            .map_err(|e| CoreError::msg(e.to_string()))?;
        json.map(|j| serde_json::from_str(&j).map_err(|e| CoreError::msg(e.to_string())))
            .transpose()
    }

    pub fn list_dashboards(&self) -> Result<Vec<Value>, CoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT json FROM dashboards ORDER BY json_extract(json, '$.name') COLLATE NOCASE, id")
            .map_err(|e| CoreError::msg(e.to_string()))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| CoreError::msg(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            let json = row.map_err(|e| CoreError::msg(e.to_string()))?;
            out.push(serde_json::from_str(&json).map_err(|e| CoreError::msg(e.to_string()))?);
        }
        Ok(out)
    }

    pub fn save_dashboard(&self, id: &str, json: &Value) -> Result<(), CoreError> {
        let conn = self.conn.lock().unwrap();
        let s = serde_json::to_string(json).map_err(|e| CoreError::msg(e.to_string()))?;
        conn.execute(
            "INSERT INTO dashboards(id, json) VALUES(?1, ?2)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![id, s],
        )
        .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(())
    }

    pub fn delete_dashboard(&self, id: &str) -> Result<bool, CoreError> {
        let conn = self.conn.lock().unwrap();
        let n = conn
            .execute("DELETE FROM dashboards WHERE id = ?1", params![id])
            .map_err(|e| CoreError::msg(e.to_string()))?;
        Ok(n > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tmp_store() -> Store {
        let path = std::env::temp_dir().join(format!("starcore-mfd-test-{}.db", uuid::Uuid::new_v4()));
        Store::open(&path).expect("open store")
    }

    #[test]
    fn dashboards_list_save_delete() {
        let store = tmp_store();
        assert!(store.list_dashboards().unwrap().is_empty());
        store
            .save_dashboard("flight", &json!({"id": "flight", "name": "Flight", "widgets": []}))
            .unwrap();
        store
            .save_dashboard("combat", &json!({"id": "combat", "name": "Combat", "widgets": []}))
            .unwrap();
        let list = store.list_dashboards().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["id"], "combat");
        assert!(store.delete_dashboard("combat").unwrap());
        assert_eq!(store.list_dashboards().unwrap().len(), 1);
        assert!(!store.delete_dashboard("missing").unwrap());
    }
}

pub fn new_id() -> String {
    Uuid::new_v4().to_string()
}

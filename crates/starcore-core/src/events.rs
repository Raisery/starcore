use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::telemetry::TelemetrySnapshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    Telemetry { snapshot: TelemetrySnapshot },
    WorkflowLog { entry: LogEntry },
    Lighting { devices: Vec<serde_json::Value> },
    Notification { notice: Notice },
    Audio { sound_id: String, label: String },
    Modules { modules: Vec<serde_json::Value> },
    WorkflowsChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: String,
    pub ts: i64,
    pub workflow_id: Option<String>,
    pub workflow_name: Option<String>,
    pub event: String,
    pub detail: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub ts: i64,
    pub level: String,
    pub title: String,
    pub body: String,
    pub source: String,
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<CoreEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(512);
        Self { tx }
    }

    pub fn publish(&self, event: CoreEvent) {
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<CoreEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

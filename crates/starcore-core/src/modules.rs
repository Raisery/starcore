use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleKind {
    Telemetry,
    Workflows,
    Lighting,
    Cockpit,
    Persistence,
    Voice,
    Input,
    Sdk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleStatus {
    Running,
    Stopped,
    Stub,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capability {
    pub id: String,
    pub kind: String,
    pub implemented: bool,
}

/// One form control for an action / trigger / condition param.
/// `control`: device | zone | effect | color | brightness | select | text | number | field | json
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ParamField {
    pub key: String,
    pub label: String,
    pub control: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub options: Vec<String>,
}

/// Schema the Workflow Studio uses to generate a form instead of a JSON textarea.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActionSchema {
    pub kind: String,
    pub label: String,
    pub module: String,
    #[serde(default)]
    pub params: Vec<ParamField>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModuleInfo {
    pub id: String,
    pub kind: ModuleKind,
    pub name: String,
    pub description: String,
    pub enabled: bool,
    pub status: ModuleStatus,
    pub implemented: bool,
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub action_schemas: Vec<ActionSchema>,
    #[serde(default)]
    pub trigger_schemas: Vec<ActionSchema>,
    #[serde(default)]
    pub condition_schemas: Vec<ActionSchema>,
}

pub trait ModuleLifecycle: Send + Sync {
    fn info(&self) -> ModuleInfo;
}

#[derive(Default)]
pub struct ModuleRegistry {
    inner: RwLock<BTreeMap<String, Arc<dyn ModuleLifecycle>>>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn register(&self, module: Arc<dyn ModuleLifecycle>) {
        let id = module.info().id;
        self.inner.write().await.insert(id, module);
    }

    pub async fn list(&self) -> Vec<ModuleInfo> {
        let guard = self.inner.read().await;
        guard.values().map(|m| m.info()).collect()
    }
}

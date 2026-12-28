use crate::error::CoreError;
use crate::telemetry::TelemetrySnapshot;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecSource {
    /// Workflow engine / telemetry — must not fire in-game actions.
    Automatic,
    /// Player pressed a button (dashboard / test / hardware later).
    PlayerIntent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionSpec {
    pub id: String,
    pub kind: String,
    pub params: Value,
}

#[derive(Debug, Clone)]
pub struct ActionContext {
    pub workflow_id: String,
    pub workflow_name: String,
    pub priority: i32,
    pub snapshot: TelemetrySnapshot,
    pub source: ExecSource,
    pub interpolated_params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionOutcome {
    pub action_id: String,
    pub ok: bool,
    pub message: String,
    pub skipped: bool,
}

#[async_trait]
pub trait ActionExecutor: Send + Sync {
    fn action_ids(&self) -> Vec<String>;
    async fn execute(&self, spec: &ActionSpec, ctx: &ActionContext) -> Result<ActionOutcome, CoreError>;
}

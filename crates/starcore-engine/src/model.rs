use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Documented, versioned workflow export format.
pub const WORKFLOW_FORMAT: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workflow {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_format")]
    pub format: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub priority: i32,
    pub execution_mode: ExecutionMode,
    #[serde(default)]
    pub cooldown_ms: u64,
    #[serde(default)]
    pub while_interval_ms: Option<u64>,
    #[serde(default)]
    pub hysteresis: Option<Hysteresis>,
    pub trigger: Trigger,
    pub conditions: ConditionNode,
    #[serde(default)]
    pub actions: Vec<Action>,
    #[serde(default)]
    pub on_exit_actions: Vec<Action>,
}

fn default_format() -> u32 {
    WORKFLOW_FORMAT
}
fn default_true() -> bool {
    true
}
fn default_category() -> String {
    "general".into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExecutionMode {
    OnEnter,
    OnExit,
    WhileTrue,
    OnEvent,
    Once,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hysteresis {
    /// Extra band applied when leaving a numeric comparison.
    pub band: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Trigger {
    TelemetryChange { #[serde(default)] field: Option<String> },
    GameStateChange,
    Threshold { field: String },
    Timer { interval_ms: u64 },
    Manual,
    VirtualButton { id: String },
    Connect,
    Disconnect,
    /// Registered stub — never fires in MVP.
    Voice,
    /// Registered stub — never fires in MVP.
    HotasButton,
    /// Registered stub — never fires in MVP.
    KeyboardShortcut,
    /// Registered stub — no invented API events.
    ApiEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConditionNode {
    Group {
        op: LogicalOp,
        children: Vec<ConditionNode>,
    },
    Not {
        child: Box<ConditionNode>,
    },
    Compare {
        field: String,
        op: CmpOp,
        value: Value,
    },
    InList {
        field: String,
        values: Vec<Value>,
    },
    Changed {
        field: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LogicalOp {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CmpOp {
    Eq,
    Neq,
    Gt,
    Lt,
    Gte,
    Lte,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Action {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub delay_ms: u64,
    #[serde(default)]
    pub params: Value,
}

impl Workflow {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("workflow name is required".into());
        }
        if self.format != WORKFLOW_FORMAT {
            return Err(format!("unsupported workflow format {}", self.format));
        }
        validate_node(&self.conditions)?;
        Ok(())
    }
}

fn validate_node(node: &ConditionNode) -> Result<(), String> {
    match node {
        ConditionNode::Group { children, .. } => {
            if children.is_empty() {
                return Err("condition group must have children".into());
            }
            for c in children {
                validate_node(c)?;
            }
            Ok(())
        }
        ConditionNode::Not { child } => validate_node(child),
        ConditionNode::Compare { field, .. } | ConditionNode::InList { field, .. } | ConditionNode::Changed { field } => {
            if field.trim().is_empty() {
                Err("condition field is required".into())
            } else {
                Ok(())
            }
        }
    }
}

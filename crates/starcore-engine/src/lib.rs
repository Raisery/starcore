//! Workflow engine. Depends only on `starcore-core` traits — never on RGB,
//! audio, voice, or device implementations.

pub mod eval;
pub mod interpolate;
pub mod model;
pub mod runtime;

pub use eval::evaluate;
pub use interpolate::interpolate_value;
pub use model::{
    Action, CmpOp, ConditionNode, ExecutionMode, Hysteresis, LogicalOp, Trigger, Workflow,
    WORKFLOW_FORMAT,
};
pub use runtime::{EngineError, WorkflowRuntime};

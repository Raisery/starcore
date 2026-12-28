//! StarCore shared contracts.
//!
//! The workflow engine depends only on these traits and types. Concrete
//! adapters (simulator, virtual RGB, official SDK) live outside.

pub mod actions;
pub mod error;
pub mod events;
pub mod modules;
pub mod telemetry;

pub use actions::{ActionContext, ActionExecutor, ActionOutcome, ExecSource};
pub use error::CoreError;
pub use events::{CoreEvent, EventBus};
pub use modules::{
    Capability, ModuleInfo, ModuleKind, ModuleLifecycle, ModuleRegistry, ModuleStatus,
};
pub use telemetry::{
    FieldDescriptor, FieldType, FieldValue, GameActionResult, TelemetryAdapter, TelemetryPatch,
    TelemetrySnapshot, TelemetrySource, TriggerableActionInfo, default_flight_settings,
    empty_flight_settings,
};

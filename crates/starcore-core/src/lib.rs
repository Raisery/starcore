//! StarCore shared contracts.
//!
//! The workflow engine depends only on these traits and types. Concrete
//! adapters (simulator, virtual RGB, official SDK) live outside.

pub mod actions;
pub mod error;
pub mod events;
pub mod mfd;
pub mod modules;
pub mod telemetry;

pub use actions::{ActionContext, ActionExecutor, ActionOutcome, ExecSource};
pub use error::CoreError;
pub use events::{CoreEvent, EventBus};
pub use modules::{
    ActionSchema, Capability, ModuleInfo, ModuleKind, ModuleLifecycle, ModuleRegistry, ModuleStatus, ParamField,
};
pub use mfd::{mfd_widget_by_id, mfd_widget_catalog, MfdWidgetDef};
pub use telemetry::{
    default_flight_settings, empty_flight_settings, FieldDescriptor, FieldType, FieldValue, GameActionResult,
    TelemetryAdapter, TelemetryPatch, TelemetrySnapshot, TelemetrySource, TriggerableActionInfo,
};

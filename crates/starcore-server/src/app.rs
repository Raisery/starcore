use std::sync::Arc;

use starcore_core::events::EventBus;
use starcore_core::modules::ModuleRegistry;
use starcore_core::telemetry::{TelemetryAdapter, TelemetrySnapshot, TelemetrySource};
use starcore_engine::WorkflowRuntime;
use starcore_sim::{OfficialSdkAdapter, Simulator};
use tokio::sync::RwLock;

use crate::lighting::VirtualRgb;
use crate::persist::Store;

pub struct AppState {
    pub bus: EventBus,
    pub store: Arc<Store>,
    pub sim: Arc<Simulator>,
    pub sdk: Arc<OfficialSdkAdapter>,
    pub active_source: RwLock<TelemetrySource>,
    pub engine: Arc<WorkflowRuntime>,
    pub lighting: Arc<VirtualRgb>,
    pub modules: Arc<ModuleRegistry>,
}

impl AppState {
    pub fn adapter(&self, source: TelemetrySource) -> Arc<dyn TelemetryAdapter> {
        match source {
            TelemetrySource::Simulator => self.sim.clone(),
            TelemetrySource::OfficialSdk => self.sdk.clone(),
        }
    }

    pub async fn current_adapter(&self) -> Arc<dyn TelemetryAdapter> {
        self.adapter(*self.active_source.read().await)
    }

    pub async fn snapshot(&self) -> TelemetrySnapshot {
        self.current_adapter().await.snapshot()
    }
}

use std::sync::Arc;

use starcore_core::events::EventBus;
use starcore_core::modules::ModuleRegistry;
use starcore_core::telemetry::{TelemetryAdapter, TelemetrySnapshot, TelemetrySource};
use starcore_engine::WorkflowRuntime;
use starcore_sdk::SdkTelemetryAdapter;
use starcore_sim::Simulator;
use tokio::sync::RwLock;

use crate::lighting::{LightingConfig, LightingEngine};
use crate::persist::Store;

pub struct AppState {
    pub bus: EventBus,
    pub store: Arc<Store>,
    pub sim: Arc<Simulator>,
    pub sdk: Arc<SdkTelemetryAdapter>,
    pub active_source: RwLock<TelemetrySource>,
    pub engine: Arc<WorkflowRuntime>,
    pub lighting: Arc<LightingEngine>,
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

    pub fn settings_endpoint(&self) -> (String, String) {
        let raw = self.store.get_kv("settings").ok().flatten();
        let v: serde_json::Value = raw
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(crate::seed::default_settings);
        let host = v
            .get("sdkHost")
            .and_then(|x| x.as_str())
            .unwrap_or("127.0.0.1:2942")
            .to_string();
        let pword = v.get("pword").and_then(|x| x.as_str()).unwrap_or("").to_string();
        (host, pword)
    }

    pub fn settings_json(&self) -> serde_json::Value {
        let raw = self.store.get_kv("settings").ok().flatten();
        raw.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(crate::seed::default_settings)
    }

    pub fn lighting_config(&self) -> LightingConfig {
        LightingConfig::from_json(&self.settings_json())
    }

    /// Exactly one live game connection: disconnect the other adapter first.
    pub async fn switch_source(
        &self,
        source: TelemetrySource,
    ) -> Result<TelemetrySnapshot, starcore_core::error::CoreError> {
        match source {
            TelemetrySource::Simulator => {
                self.sdk.disconnect().await?;
                self.sim.connect().await?;
                *self.active_source.write().await = TelemetrySource::Simulator;
                let snap = self.sim.snapshot();
                self.bus
                    .publish(starcore_core::events::CoreEvent::Telemetry { snapshot: snap.clone() });
                Ok(snap)
            }
            TelemetrySource::OfficialSdk => {
                self.sim.disconnect().await?;
                *self.active_source.write().await = TelemetrySource::OfficialSdk;
                let (host, pword) = self.settings_endpoint();
                self.sdk.configure(starcore_sdk::SdkConnectOpts { host, pword });
                // Stay on the official adapter even if the game is not listening:
                // Overview/Explorer then show LIVE + disconnected instead of a stopped simulator.
                if let Err(e) = self.sdk.connect().await {
                    tracing::warn!(error = %e, "GameTelemetryService connect failed");
                }
                let snap = self.sdk.snapshot();
                self.bus
                    .publish(starcore_core::events::CoreEvent::Telemetry { snapshot: snap.clone() });
                Ok(snap)
            }
        }
    }
}

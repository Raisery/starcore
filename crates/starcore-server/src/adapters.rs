use async_trait::async_trait;
use starcore_core::actions::{ActionContext, ActionExecutor, ActionOutcome, ActionSpec, ExecSource};
use starcore_core::telemetry::TelemetryAdapter;
use starcore_core::error::CoreError;
use starcore_core::events::{CoreEvent, EventBus, Notice};
use uuid::Uuid;

pub struct NotifyAdapter {
    bus: EventBus,
}

impl NotifyAdapter {
    pub fn new(bus: EventBus) -> Self {
        Self { bus }
    }
}

#[async_trait]
impl ActionExecutor for NotifyAdapter {
    fn action_ids(&self) -> Vec<String> {
        vec!["notify.show".into()]
    }

    async fn execute(&self, spec: &ActionSpec, ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        let title = spec
            .params
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(&ctx.workflow_name)
            .to_string();
        let body = spec
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let level = spec
            .params
            .get("level")
            .and_then(|v| v.as_str())
            .unwrap_or("warning")
            .to_string();
        self.bus.publish(CoreEvent::Notification {
            notice: Notice {
                id: Uuid::new_v4().to_string(),
                ts: chrono::Utc::now().timestamp_millis(),
                level,
                title: title.clone(),
                body: body.clone(),
                source: ctx.workflow_name.clone(),
            },
        });
        Ok(ActionOutcome {
            action_id: spec.id.clone(),
            ok: true,
            message: format!("notification: {title}"),
            skipped: false,
        })
    }
}

pub struct AudioAdapter {
    bus: EventBus,
}

impl AudioAdapter {
    pub fn new(bus: EventBus) -> Self {
        Self { bus }
    }
}

#[async_trait]
impl ActionExecutor for AudioAdapter {
    fn action_ids(&self) -> Vec<String> {
        vec!["audio.play".into()]
    }

    async fn execute(&self, spec: &ActionSpec, _ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        let sound_id = spec
            .params
            .get("sound")
            .and_then(|v| v.as_str())
            .unwrap_or("warning")
            .to_string();
        let label = spec
            .params
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("Warning tone")
            .to_string();
        self.bus.publish(CoreEvent::Audio {
            sound_id: sound_id.clone(),
            label: label.clone(),
        });
        Ok(ActionOutcome {
            action_id: spec.id.clone(),
            ok: true,
            message: format!("audio queued: {sound_id}"),
            skipped: false,
        })
    }
}

/// Speak / JARVIS — stub. Does not fake voice.
pub struct VoiceStub;

#[async_trait]
impl ActionExecutor for VoiceStub {
    fn action_ids(&self) -> Vec<String> {
        vec!["voice.speak".into()]
    }

    async fn execute(&self, spec: &ActionSpec, _ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        Ok(ActionOutcome {
            action_id: spec.id.clone(),
            ok: false,
            message: "not implemented: voice assistant (JARVIS) is disabled in MVP".into(),
            skipped: true,
        })
    }
}

/// Official `TriggerGameAction`. Automatic workflows are blocked in the backend.
pub struct GameActionExecutor {
    sdk: std::sync::Arc<starcore_sdk::SdkTelemetryAdapter>,
}

impl GameActionExecutor {
    pub fn new(sdk: std::sync::Arc<starcore_sdk::SdkTelemetryAdapter>) -> Self {
        Self { sdk }
    }
}

#[cfg(test)]
mod game_action_tests {
    use super::GameActionExecutor;
    use starcore_core::actions::{ActionContext, ActionExecutor, ActionSpec, ExecSource};
    use starcore_core::error::CoreError;
    use starcore_sdk::SdkTelemetryAdapter;
    use starcore_sim::Simulator;
    use std::sync::Arc;

    #[tokio::test]
    async fn automatic_workflows_cannot_trigger_game_actions() {
        let exec = GameActionExecutor::new(Arc::new(SdkTelemetryAdapter::new()));
        let sim = Simulator::new();
        let ctx = ActionContext {
            workflow_id: "wf".into(),
            workflow_name: "test".into(),
            priority: 0,
            snapshot: sim.snapshot(),
            source: ExecSource::Automatic,
            interpolated_params: serde_json::json!({}),
        };
        let spec = ActionSpec {
            id: "a".into(),
            kind: "sc.trigger_game_action".into(),
            params: serde_json::json!({"name": "v_deploy_landing_system"}),
        };
        let err = exec.execute(&spec, &ctx).await.unwrap_err();
        assert!(matches!(err, CoreError::PermissionDenied(_)));
    }
}

#[async_trait]
impl ActionExecutor for GameActionExecutor {
    fn action_ids(&self) -> Vec<String> {
        vec!["sc.trigger_game_action".into()]
    }

    async fn execute(&self, spec: &ActionSpec, ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        if ctx.source != ExecSource::PlayerIntent {
            return Err(CoreError::PermissionDenied(
                "automatic workflows cannot trigger in-game actions; player intent is required".into(),
            ));
        }
        let name = spec
            .params
            .get("name")
            .or_else(|| spec.params.get("action_name"))
            .and_then(|v| v.as_str())
            .ok_or_else(|| CoreError::Invalid("TriggerGameAction requires params.name".into()))?;
        let hold_ms = spec.params.get("hold_ms").and_then(|v| v.as_u64()).map(|n| n as u32);
        let result = self.sdk.trigger_game_action(name, hold_ms).await?;
        Ok(ActionOutcome {
            action_id: spec.id.clone(),
            ok: result.status == "TRIGGER_GAME_ACTION_STATUS_OK",
            message: format!("{} {}", result.status, result.message).trim().to_string(),
            skipped: false,
        })
    }
}

pub struct DashboardAdapter {
    bus: EventBus,
}

impl DashboardAdapter {
    pub fn new(bus: EventBus) -> Self {
        Self { bus }
    }
}

#[async_trait]
impl ActionExecutor for DashboardAdapter {
    fn action_ids(&self) -> Vec<String> {
        vec!["dashboard.notify".into(), "widget.update".into()]
    }

    async fn execute(&self, spec: &ActionSpec, ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        let title = spec
            .params
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Cockpit")
            .to_string();
        let body = spec
            .params
            .get("body")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        self.bus.publish(CoreEvent::Notification {
            notice: Notice {
                id: Uuid::new_v4().to_string(),
                ts: chrono::Utc::now().timestamp_millis(),
                level: "info".into(),
                title,
                body,
                source: format!("dashboard:{}", ctx.workflow_name),
            },
        });
        Ok(ActionOutcome {
            action_id: spec.id.clone(),
            ok: true,
            message: "dashboard event published".into(),
            skipped: false,
        })
    }
}

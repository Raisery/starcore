use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use starcore_core::actions::{ActionContext, ActionExecutor, ActionOutcome, ActionSpec, ExecSource};
use starcore_core::error::CoreError;
use starcore_core::events::{CoreEvent, EventBus, LogEntry};
use starcore_core::telemetry::TelemetrySnapshot;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::eval::{evaluate, EvalOpts};
use crate::interpolate::interpolate_value;
use crate::model::{Action, ExecutionMode, Trigger, Workflow};

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("{0}")]
    Message(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickResult {
    pub fired: Vec<String>,
    pub exited: Vec<String>,
}

struct WfState {
    condition_true: bool,
    last_fired: Option<Instant>,
    once_done: bool,
    last_timer: Option<Instant>,
}

impl Default for WfState {
    fn default() -> Self {
        Self {
            condition_true: false,
            last_fired: None,
            once_done: false,
            last_timer: None,
        }
    }
}

struct Inner {
    workflows: HashMap<String, Workflow>,
    state: HashMap<String, WfState>,
    previous: Option<TelemetrySnapshot>,
    last_connected: bool,
    /// Cycle guard for nested `workflow.run`.
    stack: Vec<String>,
}

pub struct WorkflowRuntime {
    inner: RwLock<Inner>,
    executors: Vec<Arc<dyn ActionExecutor>>,
    bus: EventBus,
}

impl WorkflowRuntime {
    pub fn new(bus: EventBus, executors: Vec<Arc<dyn ActionExecutor>>) -> Self {
        Self {
            inner: RwLock::new(Inner {
                workflows: HashMap::new(),
                state: HashMap::new(),
                previous: None,
                last_connected: false,
                stack: Vec::new(),
            }),
            executors,
            bus,
        }
    }

    pub async fn replace_all(&self, workflows: Vec<Workflow>) {
        let mut inner = self.inner.write().await;
        inner.workflows = workflows.into_iter().map(|w| (w.id.clone(), w)).collect();
        let keep: std::collections::HashSet<String> = inner.workflows.keys().cloned().collect();
        inner.state.retain(|id, _| keep.contains(id));
    }

    pub async fn upsert(&self, workflow: Workflow) {
        let mut inner = self.inner.write().await;
        inner.workflows.insert(workflow.id.clone(), workflow);
    }

    pub async fn remove(&self, id: &str) {
        let mut inner = self.inner.write().await;
        inner.workflows.remove(id);
        inner.state.remove(id);
    }

    pub async fn list(&self) -> Vec<Workflow> {
        let inner = self.inner.read().await;
        let mut v: Vec<_> = inner.workflows.values().cloned().collect();
        v.sort_by(|a, b| b.priority.cmp(&a.priority).then(a.name.cmp(&b.name)));
        v
    }

    pub async fn get(&self, id: &str) -> Option<Workflow> {
        self.inner.read().await.workflows.get(id).cloned()
    }

    pub fn log(&self, workflow: Option<&Workflow>, event: &str, detail: &str, ok: bool) {
        let entry = LogEntry {
            id: Uuid::new_v4().to_string(),
            ts: chrono::Utc::now().timestamp_millis(),
            workflow_id: workflow.map(|w| w.id.clone()),
            workflow_name: workflow.map(|w| w.name.clone()),
            event: event.into(),
            detail: detail.into(),
            ok,
        };
        self.bus.publish(CoreEvent::WorkflowLog { entry });
    }

    pub async fn on_telemetry(&self, snap: TelemetrySnapshot) -> TickResult {
        self.tick(snap, None).await
    }

    pub async fn on_virtual_button(&self, button_id: &str, snap: TelemetrySnapshot) -> TickResult {
        self.tick(snap, Some(button_id)).await
    }

    pub async fn run_manual(
        &self,
        id: &str,
        snap: TelemetrySnapshot,
        source: ExecSource,
    ) -> Result<Vec<ActionOutcome>, CoreError> {
        let wf = self.get(id).await.ok_or_else(|| CoreError::msg("workflow not found"))?;
        if matches!(
            wf.trigger,
            Trigger::Voice | Trigger::HotasButton | Trigger::KeyboardShortcut | Trigger::ApiEvent
        ) {
            return Err(CoreError::NotImplemented(format!(
                "trigger {:?} is not implemented",
                trigger_name(&wf.trigger)
            )));
        }
        let out = self.execute_actions(&wf, &wf.actions, &snap, source).await?;
        {
            // Test / dashboard button: mark entered so On Exit (rgb.restore) runs when
            // conditions later become false — even for Manual mode, which never "enters" on telemetry.
            let mut inner = self.inner.write().await;
            let st = inner.state.entry(id.to_string()).or_default();
            st.condition_true = true;
            st.last_fired = Some(Instant::now());
        }
        Ok(out)
    }

    async fn tick(&self, snap: TelemetrySnapshot, button: Option<&str>) -> TickResult {
        let mut fired = Vec::new();
        let mut exited = Vec::new();

        let workflows = {
            let inner = self.inner.read().await;
            let mut list: Vec<Workflow> = inner.workflows.values().cloned().collect();
            list.sort_by(|a, b| b.priority.cmp(&a.priority));
            (list, inner.previous.clone(), inner.last_connected)
        };

        let (list, previous, last_connected) = workflows;
        let connected_now = snap.meta.connected;
        let connect_edge = !last_connected && connected_now;
        let disconnect_edge = last_connected && !connected_now;

        for wf in list {
            if !wf.enabled {
                continue;
            }
            if matches!(
                wf.trigger,
                Trigger::Voice | Trigger::HotasButton | Trigger::KeyboardShortcut | Trigger::ApiEvent
            ) {
                continue;
            }

            let trigger_ok = trigger_matches(
                &wf.trigger,
                &snap,
                previous.as_ref(),
                button,
                connect_edge,
                disconnect_edge,
            );

            let (prev_true, once_done, cooldown_ok, timer_due) = {
                let inner = self.inner.read().await;
                let st = inner.state.get(&wf.id);
                let prev_true = st.map(|s| s.condition_true).unwrap_or(false);
                let once_done = st.map(|s| s.once_done).unwrap_or(false);
                let cooldown_ok = match (wf.cooldown_ms, st.and_then(|s| s.last_fired)) {
                    (0, _) => true,
                    (ms, Some(t)) => t.elapsed() >= Duration::from_millis(ms),
                    (_, None) => true,
                };
                let timer_due = match (&wf.trigger, st.and_then(|s| s.last_timer)) {
                    (Trigger::Timer { interval_ms }, Some(t)) => t.elapsed() >= Duration::from_millis(*interval_ms),
                    (Trigger::Timer { .. }, None) => true,
                    _ => false,
                };
                (prev_true, once_done, cooldown_ok, timer_due)
            };

            let opts = EvalOpts {
                hysteresis: wf.hysteresis.as_ref(),
                previously_true: prev_true,
            };
            let cond = evaluate(&wf.conditions, &snap, previous.as_ref(), opts);

            let mut should_run = false;
            let mut should_exit = false;

            match wf.execution_mode {
                ExecutionMode::OnEnter => {
                    if cond && !prev_true && trigger_ok {
                        should_run = true;
                    }
                    if !cond && prev_true {
                        should_exit = true;
                    }
                }
                ExecutionMode::OnExit => {
                    if !cond && prev_true {
                        should_run = true;
                        should_exit = true;
                    }
                }
                ExecutionMode::WhileTrue => {
                    let interval = wf.while_interval_ms.unwrap_or(1000);
                    let due = {
                        let inner = self.inner.read().await;
                        inner
                            .state
                            .get(&wf.id)
                            .and_then(|s| s.last_fired)
                            .map(|t| t.elapsed() >= Duration::from_millis(interval))
                            .unwrap_or(true)
                    };
                    if cond && trigger_ok && due {
                        should_run = true;
                    }
                    if !cond && prev_true {
                        should_exit = true;
                    }
                }
                ExecutionMode::OnEvent => {
                    let event_trig = match &wf.trigger {
                        Trigger::Timer { .. } => timer_due,
                        _ => trigger_ok,
                    };
                    if event_trig && cond {
                        should_run = true;
                    }
                    if !cond && prev_true {
                        should_exit = true;
                    }
                }
                ExecutionMode::Once => {
                    if cond && !once_done && trigger_ok {
                        should_run = true;
                    }
                    if !cond && prev_true {
                        should_exit = true;
                    }
                }
                ExecutionMode::Manual => {
                    // Actions run via Test / dashboard. Drop RGB leases when conditions leave.
                    if !cond && prev_true {
                        should_exit = true;
                    }
                }
            }

            if should_run && !cooldown_ok {
                self.log(Some(&wf), "skipped", "cooldown active", true);
                should_run = false;
            }

            if should_run {
                match self
                    .execute_actions(&wf, &wf.actions, &snap, ExecSource::Automatic)
                    .await
                {
                    Ok(_) => {
                        fired.push(wf.id.clone());
                        self.log(Some(&wf), "entered", "actions dispatched", true);
                    }
                    Err(e) => {
                        self.log(Some(&wf), "error", &e.to_string(), false);
                    }
                }
                let mut inner = self.inner.write().await;
                let st = inner.state.entry(wf.id.clone()).or_default();
                st.last_fired = Some(Instant::now());
                if wf.execution_mode == ExecutionMode::Once {
                    st.once_done = true;
                }
                if matches!(wf.trigger, Trigger::Timer { .. }) {
                    st.last_timer = Some(Instant::now());
                }
            }

            if should_exit {
                if !wf.on_exit_actions.is_empty() {
                    let _ = self
                        .execute_actions(&wf, &wf.on_exit_actions, &snap, ExecSource::Automatic)
                        .await;
                }
                exited.push(wf.id.clone());
                self.log(Some(&wf), "exited", "conditions left; on-exit actions dispatched", true);
            }

            {
                let mut inner = self.inner.write().await;
                let st = inner.state.entry(wf.id.clone()).or_default();
                st.condition_true = cond;
                if matches!(wf.trigger, Trigger::Timer { .. }) && timer_due && !should_run {
                    st.last_timer = Some(Instant::now());
                }
            }
        }

        {
            let mut inner = self.inner.write().await;
            inner.previous = Some(snap);
            inner.last_connected = connected_now;
        }

        TickResult { fired, exited }
    }

    async fn execute_actions(
        &self,
        wf: &Workflow,
        actions: &[Action],
        snap: &TelemetrySnapshot,
        source: ExecSource,
    ) -> Result<Vec<ActionOutcome>, CoreError> {
        {
            let inner = self.inner.read().await;
            if inner.stack.contains(&wf.id) {
                return Err(CoreError::msg(format!(
                    "infinite-loop prevention: workflow {} already on the stack",
                    wf.name
                )));
            }
            if inner.stack.len() >= 8 {
                return Err(CoreError::msg("infinite-loop prevention: max workflow depth 8"));
            }
        }
        {
            let mut inner = self.inner.write().await;
            inner.stack.push(wf.id.clone());
        }

        let mut outcomes = Vec::new();
        let result = async {
            for action in actions {
                if action.delay_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(action.delay_ms)).await;
                }
                if action.kind == "workflow.run" {
                    let target = action
                        .params
                        .get("workflowId")
                        .and_then(|v| v.as_str())
                        .ok_or_else(|| CoreError::msg("workflow.run requires workflowId"))?;
                    let nested = self
                        .get(target)
                        .await
                        .ok_or_else(|| CoreError::msg("nested workflow not found"))?;
                    let nested_out = Box::pin(self.execute_actions(&nested, &nested.actions, snap, source)).await?;
                    outcomes.extend(nested_out);
                    continue;
                }
                if action.kind == "wait" {
                    let ms = action.params.get("ms").and_then(|v| v.as_u64()).unwrap_or(0);
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    outcomes.push(ActionOutcome {
                        action_id: action.id.clone(),
                        ok: true,
                        message: format!("waited {ms}ms"),
                        skipped: false,
                    });
                    continue;
                }

                let params = interpolate_value(&action.params, snap);
                let spec = ActionSpec {
                    id: action.id.clone(),
                    kind: action.kind.clone(),
                    params,
                };
                let ctx = ActionContext {
                    workflow_id: wf.id.clone(),
                    workflow_name: wf.name.clone(),
                    priority: wf.priority,
                    snapshot: snap.clone(),
                    source,
                    interpolated_params: spec.params.clone(),
                };

                let executor = self
                    .executors
                    .iter()
                    .find(|e| e.action_ids().iter().any(|k| k == &action.kind));
                let outcome = match executor {
                    Some(ex) => ex.execute(&spec, &ctx).await?,
                    None => ActionOutcome {
                        action_id: action.id.clone(),
                        ok: false,
                        message: format!("no executor for action {}", action.kind),
                        skipped: true,
                    },
                };
                self.log(
                    Some(wf),
                    "action",
                    &format!("{}: {}", action.kind, outcome.message),
                    outcome.ok,
                );
                outcomes.push(outcome);
            }
            Ok(outcomes)
        }
        .await;

        {
            let mut inner = self.inner.write().await;
            inner.stack.pop();
        }
        result
    }
}

fn trigger_name(t: &Trigger) -> &'static str {
    match t {
        Trigger::TelemetryChange { .. } => "telemetryChange",
        Trigger::GameStateChange => "gameStateChange",
        Trigger::Threshold { .. } => "threshold",
        Trigger::Timer { .. } => "timer",
        Trigger::Manual => "manual",
        Trigger::VirtualButton { .. } => "virtualButton",
        Trigger::Connect => "connect",
        Trigger::Disconnect => "disconnect",
        Trigger::Voice => "voice",
        Trigger::HotasButton => "hotasButton",
        Trigger::KeyboardShortcut => "keyboardShortcut",
        Trigger::ApiEvent => "apiEvent",
    }
}

fn trigger_matches(
    trigger: &Trigger,
    snap: &TelemetrySnapshot,
    prev: Option<&TelemetrySnapshot>,
    button: Option<&str>,
    connect_edge: bool,
    disconnect_edge: bool,
) -> bool {
    match trigger {
        Trigger::TelemetryChange { field } => match (field, prev) {
            (None, Some(_)) => true,
            (Some(path), Some(p)) => snap.get_field(path) != p.get_field(path),
            _ => true,
        },
        Trigger::Threshold { field } => match prev {
            Some(p) => snap.get_field(field) != p.get_field(field),
            None => true,
        },
        Trigger::GameStateChange => match prev {
            Some(p) => snap.game.state != p.game.state || snap.game.menu_open != p.game.menu_open,
            None => true,
        },
        Trigger::Timer { .. } => true,
        Trigger::Manual => false,
        Trigger::VirtualButton { id } => button == Some(id.as_str()),
        Trigger::Connect => connect_edge,
        Trigger::Disconnect => disconnect_edge,
        Trigger::Voice | Trigger::HotasButton | Trigger::KeyboardShortcut | Trigger::ApiEvent => false,
    }
}

/// Test helper: records executed action kinds.
pub struct RecordingExecutor {
    pub kinds: Vec<String>,
    pub calls: Mutex<Vec<String>>,
}

#[async_trait]
impl ActionExecutor for RecordingExecutor {
    fn action_ids(&self) -> Vec<String> {
        self.kinds.clone()
    }

    async fn execute(&self, spec: &ActionSpec, _ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        self.calls.lock().unwrap().push(spec.kind.clone());
        Ok(ActionOutcome {
            action_id: spec.id.clone(),
            ok: true,
            message: spec.kind.clone(),
            skipped: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, CmpOp, ConditionNode, LogicalOp, Trigger, Workflow};
    use starcore_sim::Simulator;

    fn fuel_warning(mode: ExecutionMode) -> Workflow {
        Workflow {
            id: "fuel".into(),
            name: "Critical Fuel Warning".into(),
            description: "test".into(),
            format: 1,
            enabled: true,
            category: "alerts".into(),
            priority: 100,
            execution_mode: mode,
            cooldown_ms: 0,
            while_interval_ms: Some(50),
            hysteresis: None,
            trigger: Trigger::TelemetryChange { field: None },
            conditions: ConditionNode::Group {
                op: LogicalOp::And,
                children: vec![
                    ConditionNode::Compare {
                        field: "vehicle.state.flight.instruments.hydrogen_fuel".into(),
                        op: CmpOp::Lt,
                        value: serde_json::json!(0.10),
                    },
                    ConditionNode::Compare {
                        field: "vehicle.state.flight.instruments.altitude".into(),
                        op: CmpOp::Gt,
                        value: serde_json::json!(10_000.0),
                    },
                ],
            },
            actions: vec![Action {
                id: "a1".into(),
                kind: "notify.show".into(),
                delay_ms: 0,
                params: serde_json::json!({"title": "Fuel"}),
            }],
            on_exit_actions: vec![Action {
                id: "x1".into(),
                kind: "rgb.restore".into(),
                delay_ms: 0,
                params: serde_json::json!({}),
            }],
        }
    }

    fn patch(sim: &Simulator, fuel: f64, alt: f64) -> TelemetrySnapshot {
        let mut snap = sim.snapshot();
        snap.vehicle
            .as_mut()
            .unwrap()
            .state
            .flight
            .as_mut()
            .unwrap()
            .instruments
            .hydrogen_fuel = fuel;
        snap.vehicle
            .as_mut()
            .unwrap()
            .state
            .flight
            .as_mut()
            .unwrap()
            .instruments
            .altitude = Some(alt);
        snap.meta.connected = true;
        snap
    }

    #[tokio::test]
    async fn on_enter_fires_once_until_exit() {
        let rec = Arc::new(RecordingExecutor {
            kinds: vec!["notify.show".into(), "rgb.restore".into()],
            calls: Default::default(),
        });
        let rt = WorkflowRuntime::new(EventBus::new(), vec![rec.clone()]);
        rt.upsert(fuel_warning(ExecutionMode::OnEnter)).await;
        let sim = Simulator::new();

        let r1 = rt.on_telemetry(patch(&sim, 0.08, 12_000.0)).await;
        assert_eq!(r1.fired, vec!["fuel".to_string()]);
        let r2 = rt.on_telemetry(patch(&sim, 0.07, 12_000.0)).await;
        assert!(r2.fired.is_empty());
        let r3 = rt.on_telemetry(patch(&sim, 0.50, 12_000.0)).await;
        assert_eq!(r3.exited, vec!["fuel".to_string()]);
        let calls = rec.calls.lock().unwrap().clone();
        assert_eq!(calls, vec!["notify.show".to_string(), "rgb.restore".to_string()]);
    }

    #[tokio::test]
    async fn test_then_false_conditions_runs_on_exit_restore() {
        let rec = Arc::new(RecordingExecutor {
            kinds: vec!["notify.show".into(), "rgb.restore".into()],
            calls: Default::default(),
        });
        let rt = WorkflowRuntime::new(EventBus::new(), vec![rec.clone()]);
        rt.upsert(fuel_warning(ExecutionMode::Manual)).await;
        let sim = Simulator::new();
        rt.run_manual("fuel", patch(&sim, 0.5, 0.0), ExecSource::PlayerIntent)
            .await
            .unwrap();
        assert_eq!(rec.calls.lock().unwrap().clone(), vec!["notify.show".to_string()]);
        let r = rt.on_telemetry(patch(&sim, 0.5, 0.0)).await;
        assert_eq!(r.exited, vec!["fuel".to_string()]);
        assert_eq!(
            rec.calls.lock().unwrap().clone(),
            vec!["notify.show".to_string(), "rgb.restore".to_string()]
        );
    }

    #[tokio::test]
    async fn disabled_workflow_does_not_fire() {
        let rec = Arc::new(RecordingExecutor {
            kinds: vec!["notify.show".into(), "rgb.restore".into()],
            calls: Default::default(),
        });
        let rt = WorkflowRuntime::new(EventBus::new(), vec![rec.clone()]);
        let mut wf = fuel_warning(ExecutionMode::OnEnter);
        wf.enabled = false;
        rt.upsert(wf).await;
        let sim = Simulator::new();
        let r = rt.on_telemetry(patch(&sim, 0.08, 12_000.0)).await;
        assert!(r.fired.is_empty());
        assert!(rec.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn loop_guard_blocks_self_run() {
        let rec = Arc::new(RecordingExecutor {
            kinds: vec!["notify.show".into()],
            calls: Default::default(),
        });
        let rt = WorkflowRuntime::new(EventBus::new(), vec![rec]);
        let mut wf = fuel_warning(ExecutionMode::Manual);
        wf.actions = vec![Action {
            id: "loop".into(),
            kind: "workflow.run".into(),
            delay_ms: 0,
            params: serde_json::json!({"workflowId": "fuel"}),
        }];
        rt.upsert(wf).await;
        let sim = Simulator::new();
        let err = rt
            .run_manual("fuel", patch(&sim, 0.5, 0.0), ExecSource::PlayerIntent)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("infinite-loop"), "{err}");
    }

    #[tokio::test]
    async fn stub_triggers_never_match() {
        let rec = Arc::new(RecordingExecutor {
            kinds: vec!["notify.show".into(), "rgb.restore".into()],
            calls: Default::default(),
        });
        let rt = WorkflowRuntime::new(EventBus::new(), vec![rec.clone()]);
        let mut wf = fuel_warning(ExecutionMode::OnEvent);
        wf.trigger = Trigger::Voice;
        wf.conditions = ConditionNode::Compare {
            field: "meta.connected".into(),
            op: CmpOp::Eq,
            value: serde_json::json!(true),
        };
        rt.upsert(wf).await;
        let sim = Simulator::new();
        let r = rt.on_telemetry(patch(&sim, 0.08, 12_000.0)).await;
        assert!(r.fired.is_empty());
    }
}

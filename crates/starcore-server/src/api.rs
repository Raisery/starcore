use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use starcore_core::actions::ExecSource;
use starcore_core::error::CoreError;
use starcore_core::events::CoreEvent;
use starcore_core::mfd::mfd_widget_catalog;
use starcore_core::telemetry::{field_catalog, TelemetryAdapter, TelemetryPatch, TelemetrySource};
use starcore_engine::Workflow;
use uuid::Uuid;

use crate::app::AppState;
use crate::lighting::{AppliedEffect, EffectKind, LightingConfig};
use crate::persist::new_id;
use crate::seed::critical_fuel_warning;
use starcore_core::actions::ActionExecutor;

type ApiResult<T> = Result<T, ApiError>;

pub struct ApiError(CoreError, StatusCode);

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> Self {
        let code = match &e {
            CoreError::NotImplemented(_) => StatusCode::NOT_IMPLEMENTED,
            CoreError::PermissionDenied(_) => StatusCode::FORBIDDEN,
            CoreError::Invalid(_) => StatusCode::BAD_REQUEST,
            CoreError::Message(_) => StatusCode::BAD_REQUEST,
        };
        ApiError(e, code)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let body = json!({ "error": self.0.to_string(), "kind": format!("{:?}", self.0) });
        (self.1, Json(body)).into_response()
    }
}

pub async fn health() -> impl IntoResponse {
    Json(json!({
        "ok": true,
        "name": "StarCore",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

pub async fn get_modules(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.modules.list().await)
}

pub async fn get_action_schema(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let snap = state.lighting.snapshot();
    let mut devices: Vec<String> = snap
        .devices
        .iter()
        .filter(|d| d.implemented)
        .map(|d| d.id.clone())
        .collect();
    devices.sort();
    let mut actions = crate::action_schema::all_actions();
    if let Some(rgb) = actions.iter_mut().find(|s| s.kind == "rgb.set") {
        if let Some(dev) = rgb.params.iter_mut().find(|p| p.key == "deviceId") {
            dev.options = devices;
        }
        let mut zones: Vec<String> = snap
            .devices
            .iter()
            .filter(|d| d.implemented)
            .flat_map(|d| d.zones.iter().map(|z| z.id.clone()))
            .collect();
        zones.sort();
        zones.dedup();
        if let Some(zone) = rgb.params.iter_mut().find(|p| p.key == "zone") {
            zone.options = zones;
        }
    }
    Json(json!({
        "actions": actions,
        "triggers": crate::action_schema::trigger_schemas(),
        "conditions": crate::action_schema::condition_schemas(),
    }))
}

pub async fn get_telemetry(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.snapshot().await)
}

pub async fn get_catalog() -> impl IntoResponse {
    Json(field_catalog())
}

pub async fn get_mfd_catalog() -> impl IntoResponse {
    Json(json!({ "widgets": mfd_widget_catalog() }))
}

#[derive(Deserialize)]
pub struct SimPatchBody {
    pub fields: BTreeMap<String, Value>,
}

pub async fn patch_sim(State(state): State<Arc<AppState>>, Json(body): Json<SimPatchBody>) -> ApiResult<Json<Value>> {
    let source = *state.active_source.read().await;
    if source != TelemetrySource::Simulator {
        return Err(CoreError::NotImplemented("switch to the simulator to patch telemetry".into()).into());
    }
    let snap = state
        .sim
        .apply_sim_patch(TelemetryPatch { fields: body.fields })
        .await?;
    state.bus.publish(CoreEvent::Telemetry { snapshot: snap.clone() });
    let tick = state.engine.on_telemetry(snap.clone()).await;
    Ok(Json(json!({ "snapshot": snap, "tick": tick })))
}

#[derive(Deserialize)]
pub struct AdapterBody {
    pub kind: String,
}

pub async fn set_adapter(State(state): State<Arc<AppState>>, Json(body): Json<AdapterBody>) -> ApiResult<Json<Value>> {
    let source = match body.kind.as_str() {
        "simulator" => TelemetrySource::Simulator,
        "official_sdk" => TelemetrySource::OfficialSdk,
        other => return Err(CoreError::Invalid(format!("unknown adapter {other}")).into()),
    };
    persist_adapter_kind(&state, body.kind.as_str())?;
    let snap = state.switch_source(source).await?;
    Ok(Json(json!({
        "ok": true,
        "source": body.kind,
        "snapshot": snap
    })))
}

fn persist_adapter_kind(state: &AppState, kind: &str) -> Result<(), CoreError> {
    let raw = state.store.get_kv("settings")?;
    let mut v: Value = match raw {
        Some(s) => serde_json::from_str(&s).unwrap_or_else(|_| crate::seed::default_settings()),
        None => crate::seed::default_settings(),
    };
    if let Some(obj) = v.as_object_mut() {
        obj.insert("adapter".into(), json!(kind));
    }
    state.store.set_kv("settings", &v.to_string())?;
    Ok(())
}

pub async fn list_actions(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    if *state.active_source.read().await != TelemetrySource::OfficialSdk {
        return Ok(Json(json!({
            "actions": [],
            "note": "ListTriggerableActions is only available while the official SDK is connected"
        })));
    }
    match state.sdk.list_triggerable_actions().await {
        Ok(actions) => Ok(Json(json!({ "actions": actions }))),
        Err(e) => Ok(Json(json!({
            "actions": [],
            "note": e.to_string()
        }))),
    }
}

#[derive(Deserialize)]
pub struct TriggerActionBody {
    pub action_name: Option<String>,
    pub name: Option<String>,
    pub hold_ms: Option<u32>,
}

pub async fn trigger_action(
    State(state): State<Arc<AppState>>,
    Json(body): Json<TriggerActionBody>,
) -> ApiResult<Json<Value>> {
    // HTTP button / Explorer = explicit player intent. Automatic workflows never hit this route.
    if *state.active_source.read().await != TelemetrySource::OfficialSdk {
        return Err(CoreError::Message("official SDK is not the active adapter".into()).into());
    }
    let name = body
        .action_name
        .or(body.name)
        .ok_or_else(|| CoreError::Invalid("action_name required".into()))?;
    let snap = state.snapshot().await;
    let spec = starcore_core::actions::ActionSpec {
        id: "player-trigger".into(),
        kind: "sc.trigger_game_action".into(),
        params: json!({ "name": name, "hold_ms": body.hold_ms }),
    };
    let ctx = starcore_core::actions::ActionContext {
        workflow_id: String::new(),
        workflow_name: "player intent".into(),
        priority: 0,
        snapshot: snap,
        source: ExecSource::PlayerIntent,
        interpolated_params: spec.params.clone(),
    };
    let exec = crate::adapters::GameActionExecutor::new(state.sdk.clone());
    let out = exec.execute(&spec, &ctx).await?;
    Ok(Json(json!({ "outcome": out })))
}

pub async fn list_workflows(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.engine.list().await)
}

pub async fn get_workflow(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult<Json<Workflow>> {
    state
        .engine
        .get(&id)
        .await
        .map(Json)
        .ok_or_else(|| CoreError::msg("workflow not found").into())
}

pub async fn put_workflow(
    State(state): State<Arc<AppState>>,
    Json(mut wf): Json<Workflow>,
) -> ApiResult<Json<Workflow>> {
    if wf.id.is_empty() {
        wf.id = new_id();
    }
    wf.validate().map_err(CoreError::Invalid)?;
    state.store.save_workflow(&wf)?;
    state.engine.upsert(wf.clone()).await;
    state.bus.publish(CoreEvent::WorkflowsChanged);
    Ok(Json(wf))
}

pub async fn delete_workflow(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    state.store.delete_workflow(&id)?;
    state.engine.remove(&id).await;
    state.bus.publish(CoreEvent::WorkflowsChanged);
    Ok(Json(json!({ "ok": true })))
}

pub async fn duplicate_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Workflow>> {
    let mut wf = state
        .engine
        .get(&id)
        .await
        .ok_or_else(|| CoreError::msg("workflow not found"))?;
    wf.id = new_id();
    wf.name = format!("{} copy", wf.name);
    wf.enabled = false;
    state.store.save_workflow(&wf)?;
    state.engine.upsert(wf.clone()).await;
    state.bus.publish(CoreEvent::WorkflowsChanged);
    Ok(Json(wf))
}

#[derive(Deserialize)]
pub struct EnableBody {
    pub enabled: bool,
}

pub async fn enable_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<EnableBody>,
) -> ApiResult<Json<Workflow>> {
    let mut wf = state
        .engine
        .get(&id)
        .await
        .ok_or_else(|| CoreError::msg("workflow not found"))?;
    wf.enabled = body.enabled;
    state.store.save_workflow(&wf)?;
    state.engine.upsert(wf.clone()).await;
    state.bus.publish(CoreEvent::WorkflowsChanged);
    Ok(Json(wf))
}

pub async fn test_workflow(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let snap = state.snapshot().await;
    let out = state.engine.run_manual(&id, snap, ExecSource::PlayerIntent).await?;
    Ok(Json(json!({ "outcomes": out })))
}

pub async fn seed_fuel(State(state): State<Arc<AppState>>) -> ApiResult<Json<Workflow>> {
    let wf = critical_fuel_warning();
    state.store.save_workflow(&wf)?;
    state.engine.upsert(wf.clone()).await;
    state.bus.publish(CoreEvent::WorkflowsChanged);
    Ok(Json(wf))
}

pub async fn import_workflow(
    State(state): State<Arc<AppState>>,
    Json(mut wf): Json<Workflow>,
) -> ApiResult<Json<Workflow>> {
    wf.validate().map_err(CoreError::Invalid)?;
    if state.engine.get(&wf.id).await.is_some() {
        wf.id = new_id();
    }
    state.store.save_workflow(&wf)?;
    state.engine.upsert(wf.clone()).await;
    state.bus.publish(CoreEvent::WorkflowsChanged);
    Ok(Json(wf))
}

#[derive(Deserialize)]
pub struct LogQuery {
    pub limit: Option<usize>,
}

pub async fn get_log(State(state): State<Arc<AppState>>, Query(q): Query<LogQuery>) -> ApiResult<Json<Value>> {
    let entries = state.store.list_log(q.limit.unwrap_or(100))?;
    Ok(Json(json!({ "entries": entries })))
}

pub async fn clear_log(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    state.store.clear_log()?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn get_lighting(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.lighting.snapshot())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewBody {
    pub device_id: String,
    pub zone: Option<String>,
    pub color: Option<String>,
    pub effect: Option<String>,
    pub brightness: Option<f32>,
}

pub async fn preview_lighting(
    State(state): State<Arc<AppState>>,
    Json(body): Json<PreviewBody>,
) -> ApiResult<Json<Value>> {
    let kind = match body.effect.as_deref().unwrap_or("static") {
        "pulse" => EffectKind::Pulse,
        "blink" => EffectKind::Blink,
        "gradient" => EffectKind::Gradient,
        "off" => EffectKind::Off,
        _ => EffectKind::Static,
    };
    state
        .lighting
        .preview(
            &body.device_id,
            body.zone.as_deref(),
            AppliedEffect {
                kind,
                color: body.color.unwrap_or_else(|| "#22d3ee".into()),
                brightness: body.brightness.unwrap_or(1.0),
                speed_ms: 700,
            },
        )
        .await?;
    Ok(Json(json!(state.lighting.snapshot())))
}

pub async fn reset_lighting(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.lighting.restore_idle().await;
    Json(state.lighting.snapshot())
}

pub async fn discover_lighting(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.lighting.configure(&state.lighting_config());
    state.lighting.discover().await;
    Json(state.lighting.snapshot())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VirpilRawBody {
    pub device_id: Option<String>,
    pub hex: Option<String>,
}

/// Send the 38-byte VPC Feature packet (`vpc_led_native.build_report`). Returns path + hex.
pub async fn virpil_raw(State(state): State<Arc<AppState>>, Json(body): Json<VirpilRawBody>) -> impl IntoResponse {
    let trace = state
        .lighting
        .send_virpil_raw(body.device_id.as_deref(), body.hex.as_deref())
        .await;
    Json(trace)
}

pub async fn list_dashboards(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let mut items = state.store.list_dashboards()?;
    if items.is_empty() {
        for preset in crate::seed::default_presets() {
            if let Some(id) = preset.get("id").and_then(|v| v.as_str()) {
                state.store.save_dashboard(id, &preset)?;
            }
        }
        items = state.store.list_dashboards()?;
    }
    Ok(Json(json!({ "items": items })))
}

pub async fn get_dashboard(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    if let Some(dash) = state.store.get_dashboard(&id)? {
        return Ok(Json(dash));
    }
    if id == "main" {
        let dash = crate::seed::default_dashboard();
        state.store.save_dashboard("main", &dash)?;
        return Ok(Json(dash));
    }
    Err(CoreError::msg("preset not found").into())
}

#[derive(Deserialize)]
pub struct CreateDashboardBody {
    pub name: Option<String>,
    pub id: Option<String>,
}

pub async fn create_dashboard(
    State(state): State<Arc<AppState>>,
    Json(body): Json<CreateDashboardBody>,
) -> ApiResult<Json<Value>> {
    let id = body.id.filter(|s| !s.is_empty()).unwrap_or_else(new_id);
    if state.store.get_dashboard(&id)?.is_some() {
        return Err(CoreError::Invalid(format!("preset `{id}` already exists")).into());
    }
    let name = body
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "New MFD".into());
    let dash = json!({
        "id": id,
        "name": name,
        "cols": 12,
        "rowHeight": 88,
        "widgets": []
    });
    state.store.save_dashboard(&id, &dash)?;
    Ok(Json(dash))
}

pub async fn put_dashboard(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(mut body): Json<Value>,
) -> ApiResult<Json<Value>> {
    if let Some(obj) = body.as_object_mut() {
        obj.insert("id".into(), json!(id));
    }
    state.store.save_dashboard(&id, &body)?;
    Ok(Json(body))
}

pub async fn delete_dashboard(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let remaining = state.store.list_dashboards()?.len();
    if remaining <= 1 {
        return Err(CoreError::Invalid("keep at least one MFD preset".into()).into());
    }
    if !state.store.delete_dashboard(&id)? {
        return Err(CoreError::msg("preset not found").into());
    }
    Ok(Json(json!({ "ok": true })))
}

pub async fn get_settings(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let raw = state.store.get_kv("settings")?;
    let mut v = match raw {
        Some(s) => serde_json::from_str(&s).unwrap_or_else(|_| crate::seed::default_settings()),
        None => crate::seed::default_settings(),
    };
    if let Some(obj) = v.as_object_mut() {
        obj.insert(
            "adapter".into(),
            json!(match *state.active_source.read().await {
                TelemetrySource::Simulator => "simulator",
                TelemetrySource::OfficialSdk => "official_sdk",
            }),
        );
    }
    Ok(Json(v))
}

pub async fn put_settings(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    // pword is stored as-is (Game Telemetry Passphrase). Never logged.
    let mut merged = state.settings_json();
    if let Some(obj) = body.as_object() {
        if let Some(dst) = merged.as_object_mut() {
            for (k, v) in obj {
                dst.insert(k.clone(), v.clone());
            }
        }
    } else {
        merged = body.clone();
    }
    let lighting_changed = body.get("openRgbHost").is_some()
        || body.get("openRgbEnabled").is_some()
        || body.get("wledHosts").is_some()
        || body.get("wledEnabled").is_some();
    state.store.set_kv("settings", &merged.to_string())?;
    if lighting_changed {
        state.lighting.configure(&LightingConfig::from_json(&merged));
        state.lighting.discover().await;
    }
    if let Some(kind) = body.get("adapter").and_then(|v| v.as_str()) {
        let source = match kind {
            "simulator" => TelemetrySource::Simulator,
            "official_sdk" => TelemetrySource::OfficialSdk,
            _ => return Ok(Json(merged)),
        };
        if *state.active_source.read().await != source {
            state.switch_source(source).await?;
        } else if source == TelemetrySource::OfficialSdk {
            // Apply a new host/pword to the single live connection.
            let (host, pword) = state.settings_endpoint();
            state.sdk.configure(starcore_sdk::SdkConnectOpts { host, pword });
            state.sdk.connect().await?;
        }
    }
    Ok(Json(merged))
}

pub async fn get_devices(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let snap = state.lighting.snapshot();
    Json(json!({
        "rgb": snap.devices,
        "bridges": snap.bridges,
        "input": [
            {"id": "hotas", "name": "HOTAS / HOSAS", "implemented": false, "reason": "Input Studio hardware is not implemented"},
            {"id": "keyboard", "name": "Keyboard shortcuts", "implemented": false, "reason": "Input Studio hardware is not implemented"}
        ],
        "voice": {"implemented": false, "reason": "JARVIS is not implemented"}
    }))
}

pub async fn get_profiles(State(state): State<Arc<AppState>>) -> ApiResult<Json<Value>> {
    let raw = state.store.get_kv("profiles")?;
    let v = match raw {
        Some(s) => serde_json::from_str(&s).unwrap_or_else(|_| default_profiles()),
        None => default_profiles(),
    };
    Ok(Json(v))
}

pub async fn put_profiles(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    state.store.set_kv("profiles", &body.to_string())?;
    Ok(Json(body))
}

fn default_profiles() -> Value {
    json!({
        "activeId": "default",
        "items": [
            {"id": "default", "name": "Default cockpit", "description": "Simulator + fuel warning"}
        ]
    })
}

pub async fn dashboard_button(State(state): State<Arc<AppState>>, Json(body): Json<Value>) -> ApiResult<Json<Value>> {
    let id = body
        .get("workflowId")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::Invalid("workflowId required".into()))?;
    let snap = state.snapshot().await;
    let out = state.engine.run_manual(id, snap, ExecSource::PlayerIntent).await?;
    Ok(Json(json!({ "outcomes": out })))
}

#[allow(dead_code)]
pub fn _keep_uuid() {
    let _ = Uuid::new_v4();
}

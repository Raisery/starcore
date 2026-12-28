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
use starcore_core::telemetry::{field_catalog, TelemetryAdapter, TelemetryPatch, TelemetrySource};
use starcore_engine::Workflow;
use uuid::Uuid;

use crate::app::AppState;
use crate::lighting::{AppliedEffect, EffectKind};
use crate::persist::new_id;
use crate::seed::critical_fuel_warning;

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

pub async fn get_telemetry(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.snapshot().await)
}

pub async fn get_catalog() -> impl IntoResponse {
    Json(field_catalog())
}

#[derive(Deserialize)]
pub struct SimPatchBody {
    pub fields: BTreeMap<String, Value>,
}

pub async fn patch_sim(
    State(state): State<Arc<AppState>>,
    Json(body): Json<SimPatchBody>,
) -> ApiResult<Json<Value>> {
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

pub async fn set_adapter(
    State(state): State<Arc<AppState>>,
    Json(body): Json<AdapterBody>,
) -> ApiResult<Json<Value>> {
    match body.kind.as_str() {
        "simulator" => {
            *state.active_source.write().await = TelemetrySource::Simulator;
            state.sim.connect().await?;
            let snap = state.sim.snapshot();
            state.bus.publish(CoreEvent::Telemetry { snapshot: snap.clone() });
            Ok(Json(json!({ "ok": true, "source": "simulator", "snapshot": snap })))
        }
        "official_sdk" => {
            let err = state.sdk.connect().await.unwrap_err();
            Err(err.into())
        }
        other => Err(CoreError::Invalid(format!("unknown adapter {other}")).into()),
    }
}

pub async fn list_workflows(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.engine.list().await)
}

pub async fn get_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Workflow>> {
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

pub async fn delete_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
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

pub async fn test_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let snap = state.snapshot().await;
    let out = state
        .engine
        .run_manual(&id, snap, ExecSource::PlayerIntent)
        .await?;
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

pub async fn get_log(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LogQuery>,
) -> ApiResult<Json<Value>> {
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
        "off" => EffectKind::Off,
        _ => EffectKind::Static,
    };
    state.lighting.preview(
        &body.device_id,
        AppliedEffect {
            kind,
            color: body.color.unwrap_or_else(|| "#22d3ee".into()),
            brightness: body.brightness.unwrap_or(1.0),
            speed_ms: 700,
        },
    )?;
    Ok(Json(json!({ "devices": state.lighting.snapshot() })))
}

pub async fn reset_lighting(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    state.lighting.restore_idle();
    Json(state.lighting.snapshot())
}

pub async fn get_dashboard(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let dash = state
        .store
        .get_dashboard(&id)?
        .unwrap_or_else(crate::seed::default_dashboard);
    Ok(Json(dash))
}

pub async fn put_dashboard(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    state.store.save_dashboard(&id, &body)?;
    Ok(Json(body))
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

pub async fn put_settings(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    // pword is stored as-is (Game Telemetry Passphrase). Never logged.
    state.store.set_kv("settings", &body.to_string())?;
    Ok(Json(body))
}

pub async fn get_devices(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(json!({
        "rgb": state.lighting.snapshot(),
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

pub async fn put_profiles(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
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

pub async fn dashboard_button(
    State(state): State<Arc<AppState>>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let id = body
        .get("workflowId")
        .and_then(|v| v.as_str())
        .ok_or_else(|| CoreError::Invalid("workflowId required".into()))?;
    let snap = state.snapshot().await;
    let out = state
        .engine
        .run_manual(id, snap, ExecSource::PlayerIntent)
        .await?;
    Ok(Json(json!({ "outcomes": out })))
}

#[allow(dead_code)]
pub fn _keep_uuid() {
    let _ = Uuid::new_v4();
}

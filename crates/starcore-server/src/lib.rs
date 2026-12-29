mod action_schema;
mod adapters;
mod api;
mod app;
mod lighting;
mod modules;
mod persist;
mod seed;
mod ws;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::routing::{get, post};
use axum::Router;
use starcore_core::events::CoreEvent;
use starcore_core::modules::ModuleLifecycle;
use starcore_core::telemetry::TelemetrySource;
use starcore_engine::WorkflowRuntime;
use starcore_sdk::SdkTelemetryAdapter;
use starcore_sim::Simulator;
use tokio::net::TcpListener;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::adapters::{AudioAdapter, DashboardAdapter, GameActionExecutor, NotifyAdapter, VoiceStub};
use crate::app::AppState;
use crate::lighting::LightingEngine;
use crate::persist::Store;

/// Listen address and data directory for the local HTTP + WebSocket core.
#[derive(Clone, Debug)]
pub struct ServeOptions {
    pub bind: SocketAddr,
    pub data_dir: PathBuf,
    pub web_dist: Option<PathBuf>,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8787".parse().expect("static bind"),
            data_dir: PathBuf::from("data"),
            web_dist: Some(PathBuf::from("apps/web/dist")),
        }
    }
}

impl ServeOptions {
    /// Read `STARCORE_BIND`, `STARCORE_DATA_DIR`, and `STARCORE_WEB_DIST`.
    pub fn from_env() -> Result<Self, ServeError> {
        let mut opts = Self::default();
        if let Ok(raw) = std::env::var("STARCORE_BIND") {
            opts.bind = raw.parse().map_err(|_| ServeError::InvalidBind(raw))?;
        }
        if let Ok(dir) = std::env::var("STARCORE_DATA_DIR") {
            opts.data_dir = PathBuf::from(dir);
        }
        if let Ok(dist) = std::env::var("STARCORE_WEB_DIST") {
            opts.web_dist = Some(PathBuf::from(dist));
        }
        Ok(opts)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("invalid STARCORE_BIND {0}")]
    InvalidBind(String),
    #[error("failed to open sqlite: {0}")]
    Store(String),
    #[error("failed to bind {addr}: {source}")]
    Listen {
        addr: SocketAddr,
        #[source]
        source: std::io::Error,
    },
    #[error("server error: {0}")]
    Server(#[from] std::io::Error),
}

/// Run the StarCore HTTP + WebSocket core until the future is dropped or the listener fails.
///
/// Safe to spawn from a Tauri process: the workflow engine keeps running independently of any window.
pub async fn serve(opts: ServeOptions) -> Result<(), ServeError> {
    serve_notifying(opts, None).await
}

/// Same as [`serve`], and sends the bound address on `ready` after listen succeeds
/// (before the accept loop). The desktop shell waits on this so the WebView does not
/// fetch `:8787` before the core is up.
pub async fn serve_notifying(
    opts: ServeOptions,
    ready: Option<tokio::sync::oneshot::Sender<SocketAddr>>,
) -> Result<(), ServeError> {
    let db_path = opts.data_dir.join("starcore.db");
    let store = Arc::new(Store::open(&db_path).map_err(|e| ServeError::Store(e.to_string()))?);

    let bus = starcore_core::events::EventBus::new();
    let sim = Arc::new(Simulator::new());
    let sdk = Arc::new(SdkTelemetryAdapter::new());
    let lighting = Arc::new(LightingEngine::new(bus.clone()));

    let executors: Vec<Arc<dyn starcore_core::actions::ActionExecutor>> = vec![
        lighting.clone(),
        Arc::new(NotifyAdapter::new(bus.clone())),
        Arc::new(AudioAdapter::new(bus.clone())),
        Arc::new(VoiceStub),
        Arc::new(GameActionExecutor::new(sdk.clone())),
        Arc::new(DashboardAdapter::new(bus.clone())),
    ];
    let engine = Arc::new(WorkflowRuntime::new(bus.clone(), executors));

    let mut workflows = store.list_workflows().unwrap_or_default();
    if workflows.is_empty() {
        let seed = seed::critical_fuel_warning();
        let _ = store.save_workflow(&seed);
        workflows.push(seed);
    }
    engine.replace_all(workflows).await;

    for preset in seed::default_presets() {
        if let Some(id) = preset.get("id").and_then(|v| v.as_str()) {
            if store.get_dashboard(id).ok().flatten().is_none() {
                let _ = store.save_dashboard(id, &preset);
            }
        }
    }
    if store.get_kv("settings").ok().flatten().is_none() {
        let _ = store.set_kv("settings", &seed::default_settings().to_string());
    }
    let lighting_cfg = store
        .get_kv("settings")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .map(|v| crate::lighting::LightingConfig::from_json(&v))
        .unwrap_or_default();
    lighting.configure(&lighting_cfg);
    // Discover OpenRGB/WLED in the background. Awaiting here delays :8787 bind
    // (OpenRGB connect timeout) and makes Vite's /api proxy fail during `pnpm desktop`.
    {
        let lighting = lighting.clone();
        tokio::spawn(async move {
            lighting.discover().await;
        });
    }

    let registry = Arc::new(starcore_core::modules::ModuleRegistry::new());
    for m in modules::builtin_modules() {
        registry.register(Arc::new(m) as Arc<dyn ModuleLifecycle>).await;
    }

    let state = Arc::new(AppState {
        bus: bus.clone(),
        store: store.clone(),
        sim: sim.clone(),
        sdk,
        active_source: tokio::sync::RwLock::new(TelemetrySource::Simulator),
        engine: engine.clone(),
        lighting: lighting.clone(),
        modules: registry,
    });

    {
        let store = store.clone();
        let mut rx = bus.subscribe();
        tokio::spawn(async move {
            while let Ok(ev) = rx.recv().await {
                if let CoreEvent::WorkflowLog { entry } = ev {
                    let _ = store.append_log(&entry);
                }
            }
        });
    }

    {
        let state = state.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(500));
            loop {
                interval.tick().await;
                if *state.active_source.read().await != TelemetrySource::Simulator {
                    continue;
                }
                let mut snap = state.sim.snapshot();
                if !snap.meta.connected {
                    continue;
                }
                snap.header.sequence = snap.header.sequence.saturating_add(1);
                snap.header.game_time_unix_ms = chrono::Utc::now().timestamp_millis();
                state.sim.replace(snap.clone());
                state.bus.publish(CoreEvent::Telemetry { snapshot: snap });
            }
        });
    }

    {
        let lighting = lighting.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(80));
            loop {
                interval.tick().await;
                lighting.tick_effects().await;
            }
        });
    }

    {
        let state = state.clone();
        let mut rx = state.sdk.subscribe();
        tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(snap) => {
                        if *state.active_source.read().await != TelemetrySource::OfficialSdk {
                            continue;
                        }
                        state.bus.publish(CoreEvent::Telemetry { snapshot: snap.clone() });
                        let _ = state.engine.on_telemetry(snap).await;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    let api = Router::new()
        .route("/api/health", get(api::health))
        .route("/api/modules", get(api::get_modules))
        .route("/api/action-schema", get(api::get_action_schema))
        .route("/api/telemetry", get(api::get_telemetry))
        .route("/api/telemetry/catalog", get(api::get_catalog))
        .route("/api/telemetry/sim", axum::routing::patch(api::patch_sim))
        .route("/api/telemetry/adapter", post(api::set_adapter))
        .route(
            "/api/telemetry/actions",
            get(api::list_actions).post(api::trigger_action),
        )
        .route(
            "/api/workflows",
            get(api::list_workflows).put(api::put_workflow).post(api::put_workflow),
        )
        .route("/api/workflows/import", post(api::import_workflow))
        .route("/api/workflows/seed-fuel", post(api::seed_fuel))
        .route(
            "/api/workflows/:id",
            get(api::get_workflow).delete(api::delete_workflow),
        )
        .route("/api/workflows/:id/duplicate", post(api::duplicate_workflow))
        .route("/api/workflows/:id/enable", post(api::enable_workflow))
        .route("/api/workflows/:id/test", post(api::test_workflow))
        .route("/api/log", get(api::get_log).delete(api::clear_log))
        .route("/api/lighting", get(api::get_lighting))
        .route("/api/lighting/preview", post(api::preview_lighting))
        .route("/api/lighting/reset", post(api::reset_lighting))
        .route("/api/lighting/discover", post(api::discover_lighting))
        .route("/api/lighting/virpil/raw", post(api::virpil_raw))
        .route("/api/mfd/catalog", get(api::get_mfd_catalog))
        .route("/api/dashboards", get(api::list_dashboards).post(api::create_dashboard))
        .route(
            "/api/dashboards/:id",
            get(api::get_dashboard)
                .put(api::put_dashboard)
                .delete(api::delete_dashboard),
        )
        .route("/api/settings", get(api::get_settings).put(api::put_settings))
        .route("/api/devices", get(api::get_devices))
        .route("/api/profiles", get(api::get_profiles).put(api::put_profiles))
        .route("/api/dashboard/button", post(api::dashboard_button))
        .route("/ws", get(ws::ws_handler));

    let mut app = Router::new()
        .merge(api)
        .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let dist = opts.web_dist.as_deref().unwrap_or_else(|| Path::new("apps/web/dist"));
    if dist.join("index.html").exists() {
        let index = dist.join("index.html");
        let static_service = ServeDir::new(dist)
            .append_index_html_on_directories(true)
            .not_found_service(ServeFile::new(index));
        app = app.fallback_service(static_service);
        tracing::info!("serving UI from {}", dist.display());
    } else {
        app = app.fallback(|| async {
            axum::response::Html(
                "<html><body style='background:#070b12;color:#e8f4ff;font-family:sans-serif;padding:2rem'>
                <h1>StarCore core is running</h1>
                <p>Web UI is not built yet. From the repo root:</p>
                <pre>pnpm install\npnpm --filter @starcore/web dev</pre>
                <p>API health: <a href='/api/health'>/api/health</a></p>
                </body></html>",
            )
        });
        tracing::info!("web dist not found; API-only mode");
    }

    let listener = TcpListener::bind(opts.bind)
        .await
        .map_err(|source| ServeError::Listen {
            addr: opts.bind,
            source,
        })?;
    let addr = listener.local_addr().map_err(|source| ServeError::Listen {
        addr: opts.bind,
        source,
    })?;
    tracing::info!("StarCore listening on http://{addr}");
    if let Some(tx) = ready {
        let _ = tx.send(addr);
    }
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bind_is_loopback_8787() {
        let opts = ServeOptions::default();
        assert_eq!(opts.bind, "127.0.0.1:8787".parse().unwrap());
        assert_eq!(opts.data_dir, PathBuf::from("data"));
    }
}

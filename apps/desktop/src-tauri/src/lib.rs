use std::path::PathBuf;
use std::time::Duration;

use starcore_server::{serve_notifying, ServeOptions};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, WindowEvent};
use tracing_subscriber::EnvFilter;

const CORE_URL: &str = "http://127.0.0.1:8787/";

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn web_dist(app: &tauri::AppHandle) -> Option<PathBuf> {
    if let Ok(dir) = app.path().resource_dir() {
        let bundled = dir.join("web");
        if bundled.join("index.html").exists() {
            return Some(bundled);
        }
    }
    let from_repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../apps/web/dist");
    if from_repo.join("index.html").exists() {
        return Some(from_repo);
    }
    None
}

fn data_dir(app: &tauri::AppHandle) -> PathBuf {
    match app.path().app_data_dir() {
        Ok(dir) => dir,
        Err(_) => PathBuf::from("data"),
    }
}

fn attach_ui_to_core(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    // Production: do not stay on the custom protocol (https://tauri.localhost on
    // Windows). Fetch from that origin to http://127.0.0.1:8787 is mixed content
    // + Private Network Access in WebView2. Same-origin on the in-process core
    // avoids both. Dev keeps Vite on :5173 for HMR; the UI then targets :8787.
    if !cfg!(debug_assertions) {
        match CORE_URL.parse::<url::Url>() {
            Ok(url) => {
                if let Err(e) = window.navigate(url) {
                    tracing::error!("navigate to core UI: {e}");
                }
            }
            Err(e) => tracing::error!("core URL: {e}"),
        }
    }
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    tauri::Builder::default()
        .setup(|app| {
            let handle = app.handle().clone();
            let data_dir = data_dir(&handle);
            std::fs::create_dir_all(&data_dir)?;
            let web_dist = web_dist(&handle);
            tracing::info!(
                data_dir = %data_dir.display(),
                web_dist = ?web_dist.as_ref().map(|p| p.display().to_string()),
                "starting in-process StarCore core"
            );

            let opts = ServeOptions {
                bind: "127.0.0.1:8787".parse().expect("static bind"),
                data_dir,
                web_dist,
            };
            let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
            tauri::async_runtime::spawn(async move {
                if let Err(e) = serve_notifying(opts, Some(ready_tx)).await {
                    tracing::error!("StarCore core stopped: {e}");
                }
            });

            let attach = handle.clone();
            tauri::async_runtime::spawn(async move {
                match tokio::time::timeout(Duration::from_secs(15), ready_rx).await {
                    Ok(Ok(addr)) => tracing::info!("core ready at http://{addr}"),
                    Ok(Err(_)) => tracing::warn!("core dropped before bind; UI will still try {CORE_URL}"),
                    Err(_) => tracing::warn!("core bind timed out; UI will still try {CORE_URL}"),
                }
                attach_ui_to_core(&attach);
            });

            let show = MenuItem::with_id(app, "show", "Show StarCore", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;

            let mut tray = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("StarCore — engine running")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Keep the process (and therefore the workflow engine) alive in the tray.
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running StarCore desktop");
}

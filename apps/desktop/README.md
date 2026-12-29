# StarCore desktop (Tauri 2)

Windows-first shell around the existing React UI (`apps/web`) and the Rust core (`starcore-server`). The core runs **in-process** in the Tauri app: you do not need a separate `cargo run -p starcore-server` for normal use.

Closing the main window **hides** it. The workflow engine keeps running in the system tray. **Show StarCore** restores the window; **Quit** stops the core.

The desktop crate is **not** a Cargo workspace member so `cargo test --workspace` still runs on Linux images that lack WebKit.

## Windows (PowerShell)

### Prerequisites

| Need | Notes |
| --- | --- |
| Rust **MSVC**, current stable | `rustup default stable-msvc` then `rustup update stable`. Visual Studio Build Tools with the “Desktop development with C++” workload. The core still builds on 1.83; the Tauri graph includes edition 2024 crates (1.85+). |
| Node 22+ and [pnpm](https://pnpm.io) | `npm install -g pnpm` |
| **WebView2 Runtime** | Ships with Windows 11 and most Windows 10 systems that have Edge. If missing, install the [Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/). The NSIS installer can also download the bootstrapper (`webviewInstallMode: downloadBootstrapper`). |
| **No `protoc`** | Telemetry API 5.0.4 Rust is vendored. Do not set `PROTOC`. |
| **No WebKit** | WebView2 replaces webkit2gtk on Windows. |

### Dev (hot reload)

From the repo root:

```powershell
git clone https://github.com/Raisery/starcore.git
cd starcore
pnpm install
pnpm desktop
```

That starts Vite on **`http://127.0.0.1:5173`** (IPv4, matching `devUrl`), then the in-process core on `http://127.0.0.1:8787`, then the Tauri window with that Vite URL as its **initial** load (no `Webview::navigate`). SQLite lives under the app data dir (`%APPDATA%\com.starcore.app`).

Tauri 2.11.6 does **not** export `core:webview:allow-set-webview-url`. Do not add it to `capabilities/default.json` — `tauri-build` 2.6.3 rejects unknown ACL identifiers and `pnpm desktop` dies with `Permission core:webview:allow-set-webview-url not found`.

Do **not** open `:5173` in Chrome (or any browser) while `pnpm desktop` is starting. Vite prints that URL for the WebView / HMR. Opening it before the core binds used to spam `ECONNREFUSED 127.0.0.1:8787` and, if the proxy error was unhandled, kill Vite so Tauri waited 180s and exited.

**Browser-only** still needs a separate core: `cargo run -p starcore-server`, then `pnpm --filter @starcore/web dev`, then `http://127.0.0.1:5173` (not `localhost`).

The packaged app loads the UI from `http://127.0.0.1:8787` (same origin as the API). Do not keep a separate `cargo run -p starcore-server` on that port.

### Verify core + official SDK (Windows)

1. `pnpm desktop` or run the installed `StarCore.exe`.
2. Overview should show the simulator **connected** without a separate core terminal. Sidebar is not stuck on “Failed to reach StarCore core”.
3. Settings → paste Game Telemetry **pword**, host `127.0.0.1:2942` (or `localhost:2942` — StarCore rewrites it to IPv4), switch to official SDK.
4. With Star Citizen running and Game Telemetry enabled, Overview shows **LIVE** and a moving `header.sequence`. Simulator sliders still work after you switch back.

### Release installer

```powershell
pnpm install
pnpm desktop:build
```

Artifacts:

- `apps/desktop/src-tauri/target/release/starcore-desktop.exe`
- `apps/desktop/src-tauri/target/release/bundle/nsis\`
- `apps/desktop/src-tauri/target/release/bundle/msi\`

### If 8787 is already in use

Stop the extra `cargo run -p starcore-server` (or anything else bound to `127.0.0.1:8787`). The desktop app and the standalone server share that port on purpose so the remote dashboard URL stays `http://127.0.0.1:8787`.

## Linux

This cloud image **cannot compile** Tauri: `webkit2gtk-4.1` is missing. On a Linux machine that should build the app:

```bash
# Debian/Ubuntu
sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
  libayatana-appindicator3-dev patchelf pkg-config
pnpm install
pnpm desktop
```

## Architecture

```
[Tauri process]
  ├── WebView2  ← http://127.0.0.1:8787 (release; same origin as API)
  │                 Vite http://127.0.0.1:5173 in `tauri dev`
  ├── tray      ← hide window, keep engine
  └── starcore_server::serve()  in-process on 127.0.0.1:8787
         ├── workflow engine
         ├── SQLite
         ├── GameTelemetryService client → 127.0.0.1:2942 (not ::1)
         └── static UI for the WebView + a second-screen browser
```

The shell never talks to Star Citizen. Game telemetry still goes through the official `GameTelemetryService` adapter inside the core (simulator by default).

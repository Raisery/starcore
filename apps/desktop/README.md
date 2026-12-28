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

That starts the in-process core on `http://127.0.0.1:8787`, Vite on `http://127.0.0.1:5173`, and the StarCore window. SQLite lives under the app data dir (`%APPDATA%\com.starcore.app`).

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
  ├── WebView2  ← apps/web (frontendDist / Vite in dev)
  ├── tray      ← hide window, keep engine
  └── starcore_server::serve()  in-process on 127.0.0.1:8787
         ├── workflow engine
         ├── SQLite
         └── optional static UI for a second-screen browser
```

The shell never talks to Star Citizen. Game telemetry still goes through the official `GameTelemetryService` adapter inside the core (simulator by default).

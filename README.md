# StarCore

Local-first cockpit manager for Star Citizen. Design workflows, virtual lighting, and a remote dashboard from **simulated** or **official GameTelemetryService** telemetry — without inventing game fields.

This MVP is a **real interactive app**: a Rust event core (`Tokio` + `Axum` + `SQLite`) plus a React desktop UI. It is not a static mock.

## What this environment ships

| Layer | Status |
| --- | --- |
| Rust core, workflow engine, simulator, SQLite, HTTP + WebSocket | **Implemented** |
| React UI (Vite, Tailwind, shadcn-style components, Zustand, FR/EN) | **Implemented** |
| Tauri 2 desktop wrapper | **Scaffold only** — this Linux image has no `webkit2gtk-4.1`, so Tauri cannot be compiled here. Run the web UI against the core instead. |

## Requirements

- Rust 1.83+ (Cargo). On Windows, the **MSVC** toolchain (`rustup default stable-msvc`).
- Node 22+ and [pnpm](https://pnpm.io)
- A browser (Chrome, Firefox, or Edge)

**No system `protoc` (protobuf compiler).** The official Telemetry API 5.0.4 `.proto` files live in `crates/starcore-sdk/proto`; StarCore vendors the generated Rust in `crates/starcore-sdk/src/generated`. `cargo run -p starcore-server` compiles that code as-is.

## Install and run

```bash
git clone https://github.com/Raisery/starcore.git
cd starcore

# Core (SQLite file: ./data/starcore.db)
cargo run -p starcore-server

# UI (another terminal)
pnpm install
pnpm --filter @starcore/web dev
```

Open [http://127.0.0.1:5173](http://127.0.0.1:5173). Vite proxies `/api` and `/ws` to the core on `127.0.0.1:8787`.

Optional: build the UI and let the core serve it:

```bash
pnpm --filter @starcore/web build
STARCORE_WEB_DIST=apps/web/dist cargo run -p starcore-server
# then open http://127.0.0.1:8787
```

Environment variables:

| Name | Default | Purpose |
| --- | --- | --- |
| `STARCORE_BIND` | `127.0.0.1:8787` | Core listen address |
| `STARCORE_DATA_DIR` | `data` | SQLite directory |
| `STARCORE_WEB_DIST` | `apps/web/dist` | Built UI folder |

Do not put secrets in `.env` files for this project. The Game Telemetry passphrase is stored in SQLite as **`pword`**.

### Windows

Same commands in PowerShell or `cmd`. You do **not** need to install the protobuf compiler, set `PROTOC`, or use MSYS/Cygwin for the core.

```powershell
git clone https://github.com/Raisery/starcore.git
cd starcore
cargo run -p starcore-server
```

If you previously set a `PROTOC` environment variable pointing at a missing binary, you can leave it: the default build does not run `protoc`. Only regenerating bindings after replacing the 5.0.4 `.proto` files needs a compiler, and that path bundles one:

```powershell
cargo build -p starcore-sdk --features gen-proto
```

## Demo: Critical Fuel Warning

1. Start core + UI.
2. Overview already includes **Critical Fuel Warning** (hydrogen **&lt; 0.10** AND altitude **&gt; 10 000 m**). Official field paths:
   - `vehicle.state.flight.instruments.hydrogen_fuel` (0.0–1.0)
   - `vehicle.state.flight.instruments.altitude` (metres)
3. In the simulator panel, click **Demo trip** or drag hydrogen below 10% and altitude above 10 000 m.
4. You should hear a warning tone, see keyboard pulse red + HOTAS orange, a notification, and an execution-log entry.
5. Raise fuel (or drop altitude). On-exit restores idle lighting.

Create/edit the same rule in **Workflow Studio**. Conditions support nested AND/OR.

## Architecture

```
[TelemetryAdapter]  simulator or official SDK (one live connection)
        |
        v
[Core event bus] --> [Workflow engine] --> [Action adapters]
        |                 |                    +-- virtual RGB
        +--> UI / WS  [execution log]          +-- audio / notify
                                               +-- dashboard widgets
```

The engine never depends on RGB, audio, or device crates. Modules register capabilities and lifecycle. Workflows are versioned JSON (`format: 1`).

Telemetry field paths follow **Star Citizen SDK 5.0.0 / Telemetry API 5.0.4** (`sc.game.telemetry.v1`). See [docs/telemetry.md](docs/telemetry.md). Settings switch the simulator and the official adapter (`127.0.0.1:2942`). Only one live game connection.

## Implemented vs stubbed

**Implemented**

- Modular registry (enable/status/capabilities)
- Navigable UI: Overview, Workflows, Cockpit Studio, Lighting Studio, Voice, Input, Telemetry Explorer, Profiles, Devices, Settings
- Telemetry simulator and official SDK client (same `TelemetryAdapter` trait)
- Workflow engine: nested AND/OR/NOT, comparators, hysteresis, cooldown, OnEnter / OnExit / WhileTrue / OnEvent / Once / Manual, loop guard, interpolation `{{field.path}}`
- Workflow Studio: create, edit, enable, duplicate, delete, import/export, test
- Virtual RGB + interactive preview, priority stack, restore on exit, duplicate-command suppression
- Audio (browser Web Audio) + in-app notifications
- Customizable dashboard (`/dashboard`) over the local HTTP + WebSocket server
- SQLite persistence (workflows, settings, dashboard, execution log)
- Workflow engine unit tests (`cargo test -p starcore-engine`)

**Visible stubs (not faked)**

- Automatic workflows **cannot** fire `TriggerGameAction` (backend `PermissionDenied`; player intent required)
- Vehicle annunciators / weapons settings are mapped from the proto but not shown as first-class Explorer rows
- `GameDebugInfo.vram` / `network` / `server` (optional debug subgroups)
- Voice Assistant (JARVIS)
- Input Studio hardware (HOTAS / keyboard capture)
- OpenRGB, WLED, VIRPIL vendor lighting
- Remote device pairing / LAN auth
- Tauri 2 packaging (see `apps/desktop`)

## Tests

```bash
cargo test --workspace
```

## License

MIT. Star Citizen and related marks belong to Cloud Imperium Games. This project is unofficial and talks only to documented local APIs (simulator and official Telemetry API).

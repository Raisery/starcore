# StarCore

Local-first cockpit manager for Star Citizen. Design workflows, virtual lighting, and a remote dashboard from **simulated** or **official GameTelemetryService** telemetry — without inventing game fields.

This MVP is a **real interactive app**: a Rust event core (`Tokio` + `Axum` + `SQLite`) plus a React desktop UI. It is not a static mock.

## What this environment ships

| Layer | Status |
| --- | --- |
| Rust core, workflow engine, simulator, SQLite, HTTP + WebSocket | **Implemented** |
| React UI (Vite, Tailwind, shadcn-style components, Zustand, FR/EN) | **Implemented** |
| Tauri 2 desktop wrapper | **Wired** — in-process core, tray, embedded React UI. Compile on Windows (WebView2). This Linux image has no `webkit2gtk-4.1`, so the Tauri crate is not built here. |

## Requirements

- Rust **1.83+** (Cargo) for the core. The Tauri desktop crate needs **current stable** (edition 2024 in some transitive crates; 1.85+). On Windows, the **MSVC** toolchain (`rustup default stable-msvc`).
- Node 22+ and [pnpm](https://pnpm.io)
- A browser (Chrome, Firefox, or Edge) **or** the Tauri desktop app (Windows: WebView2)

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

Open [http://127.0.0.1:5173](http://127.0.0.1:5173) (**not** `http://localhost:5173` — Vite binds IPv4 `127.0.0.1` so it matches Tauri). Vite proxies `/api` and `/ws` to the core on `127.0.0.1:8787`. The core must already be running (`cargo run -p starcore-server`).

### Desktop app (Windows, recommended)

Use **`pnpm desktop` only**. Do **not** open `:5173` in Chrome while Tauri is starting — Vite’s URL is for the WebView (HMR), not a second browser. The in-process core binds `127.0.0.1:8787` after Vite; a browser hitting Vite first only produces `/api` proxy 503s until the window appears.

Normal use does **not** need a separate `cargo run` of the server. The Tauri process starts the core in-process and keeps it alive in the tray when you close the window.

**Browser-only** (no Tauri): `cargo run -p starcore-server` in one terminal, then `pnpm --filter @starcore/web dev`, then open `http://127.0.0.1:5173`.

```powershell
pnpm install
pnpm desktop
```

Release installer:

```powershell
pnpm desktop:build
```

Requires the [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) (included on Windows 11). **No system `protoc`.** See [apps/desktop/README.md](apps/desktop/README.md).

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

Same commands in PowerShell or `cmd`. You do **not** need to install the protobuf compiler, set `PROTOC`, or use MSYS/Cygwin for the core. The desktop app uses **WebView2** (not WebKit).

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
        |                 |                    +-- virtual RGB (simulator)
        +--> UI / WS  [execution log]          +-- OpenRGB SDK / WLED HTTP
                                               +-- audio / notify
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
- Lighting: virtual RGB (simulator) + OpenRGB SDK + WLED HTTP/JSON + VIRPIL HID (VPC LED protocol), device/zone discovery, priority stack, restore previous effect, skip identical RGB frames
- Audio (browser Web Audio) + in-app notifications
- Cockpit Studio MFD presets: pick widgets from the documented Telemetry API 5.0.4 catalog, persist layouts, remote `/dashboard`
- SQLite persistence (workflows, settings, dashboards / MFD presets, execution log)
- Workflow engine unit tests (`cargo test -p starcore-engine`)

**Visible stubs (not faked)**

- Automatic workflows **cannot** fire `TriggerGameAction` (backend `PermissionDenied`; player intent required), including power-changing game actions
- MFD stubs with no documented telemetry (power triangle, radar contacts, target info, signatures, cargo, mining, scanning, nav map, comms, missile lock)
- Vehicle `weapons.settings` mapped from the proto but not a first-class Explorer row
- `GameDebugInfo.vram` / `network` / `server` (optional debug subgroups)
- Voice Assistant (JARVIS)
- Input Studio hardware (HOTAS / keyboard capture)
- Windows Dynamic Lighting
- OpenRGB/WLED stay disconnected until you point them at StarCore (see below)
- Remote device pairing / LAN auth
- Linux Tauri builds need `webkit2gtk-4.1` (not available in this cloud image)

## Point OpenRGB and WLED at StarCore

StarCore is the **client**. It does not embed OpenRGB or flash WLED firmware.

### OpenRGB

1. Install and run [OpenRGB](https://openrgb.org/).
2. Enable **SDK Server** (Settings → SDK Server). Default listen address is `127.0.0.1:6742` (`ORGB` on a phone keypad).
3. In StarCore **Lighting Studio**, set **OpenRGB SDK host** to `127.0.0.1:6742` (or `host:6742` if OpenRGB runs on another machine on the LAN).
4. Click **Save & discover**. Controllers and zones appear as `openrgb:{index}` devices. Workflow `rgb.set` uses that `deviceId` (optional `zone`).

If OpenRGB is not running, the adapter stays implemented but disconnected — virtual devices still work.

### WLED

1. Note the HTTP address of each strip (typically `http://192.168.x.x/`, port 80). HTTPS is not used.
2. In **Lighting Studio**, put one host per line under **WLED hosts**, e.g. `192.168.1.50` or `http://wled-cockpit.local`.
3. **Save & discover**. Each box becomes `wled:{host:port}` with segments as zones. StarCore `POST`s `/json/state` (solid / blink / breathe).

Stored in SQLite settings as `openRgbHost` and `wledHosts` (not in `.env`). No password field for these adapters.

### VIRPIL (Constellation Alpha / Alpha Prime)

There is **no public VIRPIL LED SDK**. StarCore talks USB HID Feature reports on **interface MI_01** (VID `0x3344`, 38-byte packet). The packing matches a Wireshark capture of `VPC_LED_Control.exe 3344 83E8 103 FF 00 00` on Alpha Prime (WarBRD-D): report ID `0x02`, board `0x67` (103 decimal), command `0`, color bytes **5–36**, tail `0xF0`. It does **not** launch the exe and does **not** use the older 20210102 add-board `0x65` / extra-board `0x68` maps. The live HID scan is **Windows-only** (`hidapi` `windows-native`); Linux CI packs reports but does not open USB (no libudev).

**Install**

1. [VPC Software Suite](https://virpil.com/) so Windows loads the stick (drivers / firmware). Default Alpha Prime PIDs: left `0x83E8`, right `0x43E8`. StarCore still enumerates every VID `0x3344` device.
2. Plug the stick. USB names like `L-VPC Stick` are enough — PIDs `83E8` / `43E8` are classified as Alpha Prime even when the product string has no “Prime”.
3. Close **VPC Configuration** and **Joystick Gremlin** if they hold an exclusive HID handle. If HidHide is installed, allow **StarCore.exe** on interface **MI_01** (the joystick collection **MI_00** can list the stick without lighting LEDs).
4. OpenRGB: keep it for the **keyboard**. Stock OpenRGB has **no VIRPIL plugin** — do not expect one. If a future plugin exposes a VPC controller, Lighting Studio labels it `VIRPIL via OpenRGB · …` (`openrgb:{n}`, still the OpenRGB adapter). Logitech G502 is out of scope.

**Test**

1. `cargo test -p starcore-server` — captured red packet `02 67 00 … 83 … F0`, MI_01 path filter, fake HID (no stick required).
2. With the stick: Lighting Studio → **Save & discover**. A connected device `virpil:3344:83e8` (left) / `virpil:3344:43e8` (right) should appear. Preview zone **All grip LEDs**.
3. Workflow action `rgb.set` — Workflow Studio builds a **form** from the lighting module schema (`GET /api/action-schema`): device and zone dropdowns (same ids as Lighting Studio), effect, color picker, brightness. JSON is **Advanced JSON** / export only. Pick `virpil:3344:83e8` (left) or `virpil:3344:43e8` (right). `effect` **static** for a solid color. **Save**, then **Test** — Test is player intent and drops the Lighting Studio `__preview__` lease so the stick actually receives the workflow packet (preview used priority 10 000 and used to swallow workflow priority 0). If `deviceId` is omitted, `rgb.set` targets every discovered VIRPIL stick, not the virtual keyboard.

   Put **`rgb.restore`** in **On-exit actions**. When conditions leave (or after Test, on the next telemetry tick if the condition is already false), the engine drops the workflow lease **and** any `__preview__` overlay, then HID-sends the previous stack (or idle `#16324a` at 0.35 — same packet path as Lighting Studio **Restore idle**). Restore idle still clears every lease immediately.
4. Lighting Studio defaults to the VIRPIL stick when one is discovered (not the virtual keyboard). **Send raw VPC packet** logs the HID **MI_01** path and the 38-byte hex. It must match Python `build_report("FF","00","00")`:

```
02 67 00 00 00 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 83 F0
```

StarCore now calls `HidD_SetFeature` with **exactly 38 bytes** (same as `vpc_led_native.py`), not hidapi’s padded FeatureReportByteLength. If the stick is listed but dark: MI_01 missing / HidHide, or the Studio device is still **keyboard**.

## Tests

```bash
cargo test --workspace
```

## License

MIT. Star Citizen and related marks belong to Cloud Imperium Games. This project is unofficial and talks only to documented local APIs (simulator and official Telemetry API).

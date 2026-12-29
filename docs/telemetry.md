# Telemetry field paths (official)

StarCore does **not** invent Star Citizen SDK fields. Simulator-writable values and live SDK mapping use the protobuf paths of [Telemetry API 5.0.4](https://developers.robertsspaceindustries.com/sc/sdk/5.0.0/api/) (`sc.game.telemetry.v1`), starting at `TelemetryStreamResponse`.

Official adapter: `GameTelemetryService` on `127.0.0.1:2942` (plaintext gRPC). Auth: gRPC metadata `authorization: Bearer <passphrase>` stored here as `pword`.

There is no separate “Game Face” API in the 5.0.4 docs; Game Telemetry is enabled in Options → Comms, FOIP, VR & Head Tracking.

## Documented RPCs used

| RPC | Kind | StarCore use |
| --- | --- | --- |
| `TelemetryStream` | server streaming | Live frames (~20 Hz default). Sequence not increasing ⇒ stale. |
| `ListTriggerableActions` | unary | Explorer action list (`action_name`, `category`, `holdable`). |
| `TriggerGameAction` | unary | `action_name` + optional `hold_ms`. **Player intent only** (backend `ExecSource::PlayerIntent`). Automatic workflows are `PermissionDenied`. |

Request messages `TelemetryStreamRequest` and `ListTriggerableActionsRequest` have no fields.

## Mapped frame groups

Present when the official docs say they are filled (vehicle while seated, actor while a local player exists, weapons while weapon controls are available, etc.). Missing optional groups are **unavailable**, not invented.

Simulator still writes only the original documented subset (fuel, speed, altitude, shields, gear, IFCS coupled, vitals, …). Extra IFCS / weapons / turret / quantum / actor.state fields are live-only.

`force_feedback` is mapped when present (`gunfire`, `stick_shaker`, `angular`, `linear`). Official docs: this group is **not filled yet** by the game.

Vehicle `annunciators` and `weapons.settings` are mapped from the proto. Annunciators are an MFD widget. `weapons.settings` is not a first-class Explorer row.

## MFD widgets (Cockpit Studio)

`GET /api/mfd/catalog` lists every indicator the user can drop onto a preset. Implemented widgets bind only documented `TelemetryStreamResponse` paths.

| Widget | Telemetry API 5.0.4 source |
| --- | --- |
| Shields (circle around a minimal ship mark) | `vehicle.state.shields.level` + `faces` (1 bubble, 2 front/back, 4 quadrant) |
| Power systems (on/off gauges) | `vehicle.state.power.*` booleans (`VehiclePowerState`) |
| Power triangle (Weapons/Shields/Engines pip) | **Unimplemented** — no analog allocation / wattage in 5.0.4 |
| Radar / target / signatures / cargo / mining / scan / map / comms | **Unimplemented** — not in the official schema |

`TriggerGameAction` (including any power-toggle actions the game lists) is player-intent only. Automatic workflows receive `PermissionDenied`.

Not mapped (documented optional subgroups, left unimplemented in the snapshot): `GameDebugInfo.vram`, `GameDebugInfo.network`, `GameDebugInfo.server`.

Tracked contract: `details` is sent once per revision; StarCore latches the last details until the revision changes (documented API behaviour).

Template example in actions: `Hydrogen {{vehicle.state.flight.instruments.hydrogen_fuel}}`.

# Telemetry field paths (official)

StarCore does **not** invent Star Citizen SDK fields. Simulator-writable values use the protobuf paths of [Telemetry API 5.0.4](https://developers.robertsspaceindustries.com/sc/sdk/5.0.0/api/) (`sc.game.telemetry.v1`), starting at `TelemetryStreamResponse`.

The official adapter is **not implemented**. Connection target when it exists: `127.0.0.1:2942` (`GameTelemetryService`). Auth: gRPC metadata `authorization: Bearer <passphrase>` stored here as `pword`.

## Simulator subset

| Path | Meaning |
| --- | --- |
| `header.sequence` | Frame sequence (read-only in sim ticks) |
| `header.game_time_unix_ms` | Unix ms |
| `game.state` | `GAME_STATE_*` enum name |
| `game.menu_open` | Pause menu |
| `game.game_mode` | e.g. `SC_Default` |
| `vehicle.state.name` | Display name (docs example: RSI Aurora Mk I MR) |
| `vehicle.state.class_name` | e.g. `RSI_Aurora_MR` |
| `vehicle.state.manufacturer` | e.g. Roberts Space Industries |
| `vehicle.state.type` | `VEHICLE_TYPE_*` |
| `vehicle.state.health` | 0.0–1.0 |
| `vehicle.state.shields.level` | 0.0–1.0 |
| `vehicle.state.shields.faces.*` | Front, Back, Left, Right |
| `vehicle.state.flight.state.is_landed` | bool |
| `vehicle.state.flight.state.gear` | `VEHICLE_COMPONENT_DEPLOYMENT_STATE_*` |
| `vehicle.state.flight.settings.ifcs_coupled.active` | Coupled vs decoupled |
| `vehicle.state.flight.instruments.hydrogen_fuel` | 0.0–1.0 |
| `vehicle.state.flight.instruments.quantum_fuel` | 0.0–1.0 |
| `vehicle.state.flight.instruments.altitude` | metres ASL (optional in the live API) |
| `vehicle.state.flight.instruments.speed` | m/s |
| `vehicle.state.flight.instruments.radar_altitude` | metres |
| `actor.vitals.oxygen.current` / `.max` | Gauge |
| `actor.vitals.health.*` | Gauge |

Groups present on the live API but **not populated by the simulator** (weapons, turret, events, force_feedback, remaining IFCS settings) are omitted rather than invented.

Template example in actions: `Hydrogen {{vehicle.state.flight.instruments.hydrogen_fuel}}`.

# Official Telemetry API 5.0.4 protobuf schemas

Copied from the [Star Citizen SDK sc-5.0.4](https://github.com/cig-oss/starcitizen-sdk/tree/sc-5.0.4/crates/sc-telemetry-proto/proto) (`sc.game.telemetry.v1`).

Do not add fields, RPCs, or enum values here. When CIG publishes a new game-release SDK, replace these files and regenerate.

- `GameTelemetryService` listens on `127.0.0.1:2942` (plaintext gRPC / HTTP/2).
- Auth: metadata `authorization: Bearer <passphrase>` (`Bearer` is case-sensitive). StarCore stores the passphrase as `pword`.
- RPCs: `TelemetryStream`, `ListTriggerableActions`, `TriggerGameAction`.

# Generated Telemetry API 5.0.4 bindings

`sc.game.telemetry.v1.rs` is produced by `tonic-build` from `../../proto`
(CIG Telemetry API 5.0.4 / `sc.game.telemetry.v1`). Do not edit it, and do not
add fields, RPCs, or enum values.

The file is committed so `cargo run -p starcore-server` works on Windows (and
any other host) **without** a system `protoc` install.

After replacing the official `.proto` files, regenerate with the bundled
compiler (`protoc-bin-vendored` — still no system protobuf compiler):

```bash
cargo build -p starcore-sdk --features gen-proto
```

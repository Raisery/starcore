//! Generated `sc.game.telemetry.v1` types from the official 5.0.4 protos.
//!
//! Default builds include committed generated code so `cargo run -p starcore-server`
//! works without a system `protoc` (Windows, Linux, macOS). After replacing the
//! vendored `.proto` files, regenerate with:
//! `cargo build -p starcore-sdk --features gen-proto`

#[allow(dead_code, unused_imports, clippy::all)]
#[rustfmt::skip]
pub mod v1 {
    include!("generated/sc.game.telemetry.v1.rs");
}

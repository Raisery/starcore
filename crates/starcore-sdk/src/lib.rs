//! Official Star Citizen Telemetry API 5.0.4 client.
//!
//! Implements `TelemetryAdapter` against `GameTelemetryService` (`sc.game.telemetry.v1`).
//! Proto files are the 5.0.4 SDK schemas — no invented RPCs or fields.

pub mod adapter;
pub mod map;
pub mod proto;

#[cfg(test)]
mod mock;

pub use adapter::{SdkConnectOpts, SdkTelemetryAdapter};
pub use map::{empty_sdk_snapshot, map_frame};

#[cfg(test)]
mod tests {
    use super::*;
    use starcore_core::telemetry::{TelemetryAdapter, TelemetryPatch};
    use std::collections::BTreeMap;
    use std::time::Duration;

    #[tokio::test]
    async fn maps_live_hydrogen_from_fake_socket() {
        let game = mock::FakeGame::new("test-pword");
        let addr = mock::serve_fake(game).await;
        let sdk = SdkTelemetryAdapter::new();
        sdk.configure(SdkConnectOpts {
            host: addr.to_string(),
            pword: "test-pword".into(),
        });
        sdk.connect().await.expect("connect");
        let snap = wait_for_seq(&sdk, 1).await;
        assert!(!snap.meta.simulated);
        assert_eq!(snap.meta.source, starcore_core::telemetry::TelemetrySource::OfficialSdk);
        let fuel = snap
            .vehicle
            .as_ref()
            .unwrap()
            .state
            .flight
            .as_ref()
            .unwrap()
            .instruments
            .hydrogen_fuel;
        assert!((fuel - 0.42).abs() < 1e-5, "hydrogen_fuel={fuel}");
        sdk.disconnect().await.unwrap();
    }

    #[tokio::test]
    async fn wrong_pword_is_unauthenticated() {
        let game = mock::FakeGame::new("right");
        let addr = mock::serve_fake(game).await;
        let sdk = SdkTelemetryAdapter::new();
        sdk.configure(SdkConnectOpts {
            host: addr.to_string(),
            pword: "wrong".into(),
        });
        sdk.connect().await.expect("tcp connects; auth fails on RPC");
        tokio::time::sleep(Duration::from_millis(200)).await;
        let snap = sdk.snapshot();
        assert!(!snap.meta.connected);
        assert!(
            snap.meta.adapter_status.contains("UNAUTHENTICATED"),
            "{}",
            snap.meta.adapter_status
        );
    }

    #[tokio::test]
    async fn frozen_sequence_marks_stale() {
        let game = mock::FakeGame::new("p").freeze();
        let addr = mock::serve_fake(game).await;
        let sdk = SdkTelemetryAdapter::new();
        sdk.configure(SdkConnectOpts {
            host: addr.to_string(),
            pword: "p".into(),
        });
        sdk.connect().await.unwrap();
        wait_for_seq(&sdk, 1).await;
        tokio::time::sleep(Duration::from_millis(2300)).await;
        let snap = sdk.snapshot();
        assert!(snap.meta.stale, "expected stale, status={}", snap.meta.adapter_status);
        sdk.disconnect().await.unwrap();
    }

    #[tokio::test]
    async fn missing_vehicle_is_unavailable() {
        let game = mock::FakeGame::new("p").with_frames(vec![mock::menu_frame(3)]);
        let addr = mock::serve_fake(game).await;
        let sdk = SdkTelemetryAdapter::new();
        sdk.configure(SdkConnectOpts {
            host: addr.to_string(),
            pword: "p".into(),
        });
        sdk.connect().await.unwrap();
        let snap = wait_for_seq(&sdk, 3).await;
        assert!(snap.vehicle.is_none());
        assert!(snap.field_unavailable("vehicle.state.name"));
        assert_eq!(snap.game.state, "GAME_STATE_FRONT_END");
        sdk.disconnect().await.unwrap();
    }

    #[tokio::test]
    async fn cannot_patch_live_telemetry() {
        let sdk = SdkTelemetryAdapter::new();
        let err = sdk
            .apply_sim_patch(TelemetryPatch {
                fields: BTreeMap::new(),
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("cannot patch"));
    }

    #[tokio::test]
    async fn lists_and_triggers_documented_actions() {
        let game = mock::FakeGame::new("p");
        let triggered = game.triggered.clone();
        let addr = mock::serve_fake(game).await;
        let sdk = SdkTelemetryAdapter::new();
        sdk.configure(SdkConnectOpts {
            host: addr.to_string(),
            pword: "p".into(),
        });
        sdk.connect().await.unwrap();
        wait_for_seq(&sdk, 1).await;
        let actions = sdk.list_triggerable_actions().await.unwrap();
        assert_eq!(actions[0].action_name, "v_deploy_landing_system");
        let out = sdk
            .trigger_game_action("v_deploy_landing_system", None)
            .await
            .unwrap();
        assert_eq!(out.status, "TRIGGER_GAME_ACTION_STATUS_OK");
        assert_eq!(
            triggered.lock().unwrap().as_slice(),
            &[("v_deploy_landing_system".into(), None)]
        );
        sdk.disconnect().await.unwrap();
    }

    #[tokio::test]
    async fn reconnect_replaces_the_only_stream() {
        let game = mock::FakeGame::new("p");
        let connections = game.connections.clone();
        let addr = mock::serve_fake(game).await;
        let sdk = SdkTelemetryAdapter::new();
        sdk.configure(SdkConnectOpts {
            host: addr.to_string(),
            pword: "p".into(),
        });
        sdk.connect().await.unwrap();
        wait_for_seq(&sdk, 1).await;
        sdk.connect().await.unwrap();
        wait_for_seq(&sdk, 1).await;
        let n = connections.load(std::sync::atomic::Ordering::SeqCst);
        assert!(n >= 2, "expected a second stream after reconnect, got {n}");
        sdk.disconnect().await.unwrap();
        assert!(!sdk.snapshot().meta.connected);
    }

    async fn wait_for_seq(sdk: &SdkTelemetryAdapter, seq: u64) -> starcore_core::telemetry::TelemetrySnapshot {
        for _ in 0..50 {
            let snap = sdk.snapshot();
            if snap.header.sequence == seq && snap.meta.connected {
                return snap;
            }
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
        panic!("timed out waiting for sequence {seq}: {:?}", sdk.snapshot().meta);
    }

    #[test]
    fn localhost_sdk_host_uses_ipv4_loopback() {
        assert_eq!(adapter::canonicalize_sdk_host("localhost:2942"), "127.0.0.1:2942");
        assert_eq!(adapter::canonicalize_sdk_host("http://localhost:2942"), "127.0.0.1:2942");
        assert_eq!(adapter::canonicalize_sdk_host("127.0.0.1:2942"), "127.0.0.1:2942");
        assert_eq!(adapter::canonicalize_sdk_host("[::1]:2942"), "127.0.0.1:2942");
    }
}

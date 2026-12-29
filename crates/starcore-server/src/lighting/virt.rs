use async_trait::async_trait;
use starcore_core::error::CoreError;

use super::backend::{BridgeStatus, DeviceHandle, DiscoverOutcome, DiscoveredDevice, LightingBackend};
use super::{AppliedEffect, ZoneInfo};

pub struct VirtualBackend;

const VIRTUAL: &[(&str, &str, &str, u32)] = &[
    ("keyboard", "Virtual Keyboard", "keyboard", 36),
    ("mouse", "Virtual Mouse", "mouse", 1),
    ("hotas", "Virtual HOTAS", "hotas", 2),
    ("led-strip", "Virtual LED Strip", "led_strip", 18),
];

#[async_trait]
impl LightingBackend for VirtualBackend {
    fn adapter_id(&self) -> &'static str {
        "virtual"
    }

    async fn discover(&self) -> DiscoverOutcome {
        let devices = VIRTUAL
            .iter()
            .map(|(id, name, kind, leds)| DiscoveredDevice {
                id: (*id).into(),
                name: (*name).into(),
                kind: (*kind).into(),
                adapter: "virtual".into(),
                implemented: true,
                connected: true,
                stub_reason: None,
                software_animation: false,
                zones: vec![ZoneInfo {
                    id: "main".into(),
                    name: "Main".into(),
                    led_count: *leds,
                }],
                handle: DeviceHandle::Virtual { id: (*id).into() },
            })
            .collect::<Vec<_>>();
        DiscoverOutcome {
            bridges: vec![BridgeStatus {
                id: "virtual".into(),
                name: "Virtual RGB".into(),
                adapter: "virtual".into(),
                host: "simulator".into(),
                connected: true,
                implemented: true,
                error: None,
                device_count: devices.len(),
            }],
            devices,
        }
    }

    async fn apply(
        &self,
        _handle: &DeviceHandle,
        _zone: Option<&str>,
        _effect: &AppliedEffect,
        _frame_rgb: [u8; 3],
    ) -> Result<(), CoreError> {
        Ok(())
    }
}

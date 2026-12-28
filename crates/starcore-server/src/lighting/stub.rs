use async_trait::async_trait;
use starcore_core::error::CoreError;

use super::backend::{BridgeStatus, DeviceHandle, DiscoverOutcome, DiscoveredDevice, LightingBackend};
use super::AppliedEffect;

pub struct StubBackend {
    pub adapter: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub reason: &'static str,
}

impl StubBackend {
    pub fn virpil() -> Self {
        Self {
            adapter: "virpil",
            id: "virpil",
            name: "VIRPIL (Constellation Alpha Prime)",
            kind: "hotas",
            reason: "VIRPIL vendor SDK adapter is not implemented",
        }
    }

    pub fn windows_dynamic_lighting() -> Self {
        Self {
            adapter: "windows_dynamic_lighting",
            id: "windows-dynamic-lighting",
            name: "Windows Dynamic Lighting",
            kind: "bridge",
            reason: "Windows Dynamic Lighting adapter is not implemented",
        }
    }
}

#[async_trait]
impl LightingBackend for StubBackend {
    fn adapter_id(&self) -> &'static str {
        self.adapter
    }

    async fn discover(&self) -> DiscoverOutcome {
        DiscoverOutcome {
            devices: vec![DiscoveredDevice {
                id: self.id.into(),
                name: self.name.into(),
                kind: self.kind.into(),
                adapter: self.adapter.into(),
                implemented: false,
                connected: false,
                stub_reason: Some(self.reason.into()),
                software_animation: false,
                zones: vec![],
                handle: DeviceHandle::Stub,
            }],
            bridges: vec![BridgeStatus {
                id: self.id.into(),
                name: self.name.into(),
                adapter: self.adapter.into(),
                host: String::new(),
                connected: false,
                implemented: false,
                error: Some(self.reason.into()),
                device_count: 0,
            }],
        }
    }

    async fn apply(
        &self,
        _handle: &DeviceHandle,
        _zone: Option<&str>,
        _effect: &AppliedEffect,
        _frame_rgb: [u8; 3],
    ) -> Result<(), CoreError> {
        Err(CoreError::NotImplemented(self.reason.into()))
    }
}

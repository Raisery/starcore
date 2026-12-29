use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use starcore_core::error::CoreError;

use super::{AppliedEffect, EffectKind, ZoneInfo};

/// Common hardware (or virtual) lighting adapter.
#[async_trait]
pub trait LightingBackend: Send + Sync {
    fn adapter_id(&self) -> &'static str;
    fn configure(&self, _cfg: &LightingConfig) {}
    async fn discover(&self) -> DiscoverOutcome;
    async fn apply(
        &self,
        handle: &DeviceHandle,
        zone: Option<&str>,
        effect: &AppliedEffect,
        frame_rgb: [u8; 3],
    ) -> Result<(), CoreError>;

    /// Last VIRPIL HID send (path + 38-byte hex). Other adapters leave this empty.
    fn last_hid_trace(&self) -> Option<VirpilSendTrace> {
        None
    }

    /// Send a raw 38-byte Feature report (Lighting Studio debug). Default: unsupported.
    async fn send_hid_report(&self, _handle: &DeviceHandle, _report: &[u8]) -> Result<(), CoreError> {
        Err(CoreError::msg(
            "raw HID report is only implemented for the VIRPIL adapter",
        ))
    }
}

/// One HidD_SetFeature attempt, for Lighting Studio debug.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VirpilSendTrace {
    pub ok: bool,
    pub device_id: String,
    pub path: String,
    pub hex: String,
    pub bytes: usize,
    pub python_red_hex: String,
    pub matches_python_red: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LightingConfig {
    pub openrgb_host: String,
    pub openrgb_enabled: bool,
    pub wled_hosts: Vec<String>,
    pub wled_enabled: bool,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self {
            openrgb_host: "127.0.0.1:6742".into(),
            openrgb_enabled: true,
            wled_hosts: Vec::new(),
            wled_enabled: true,
        }
    }
}

impl LightingConfig {
    pub fn from_json(v: &serde_json::Value) -> Self {
        let mut cfg = Self::default();
        if let Some(h) = v.get("openRgbHost").and_then(|x| x.as_str()) {
            if !h.trim().is_empty() {
                cfg.openrgb_host = h.trim().to_string();
            }
        }
        if let Some(b) = v.get("openRgbEnabled").and_then(|x| x.as_bool()) {
            cfg.openrgb_enabled = b;
        }
        cfg.wled_hosts = parse_wled_hosts(v.get("wledHosts"));
        if let Some(b) = v.get("wledEnabled").and_then(|x| x.as_bool()) {
            cfg.wled_enabled = b;
        }
        cfg
    }
}

fn parse_wled_hosts(v: Option<&serde_json::Value>) -> Vec<String> {
    match v {
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|x| x.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(serde_json::Value::String(s)) => s
            .split(|c| c == '\n' || c == ',' || c == ';')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

#[derive(Debug, Clone)]
pub struct DiscoveredDevice {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub adapter: String,
    pub implemented: bool,
    pub connected: bool,
    pub stub_reason: Option<String>,
    pub software_animation: bool,
    pub zones: Vec<ZoneInfo>,
    pub handle: DeviceHandle,
}

#[derive(Debug, Clone, Default)]
pub struct DiscoverOutcome {
    pub devices: Vec<DiscoveredDevice>,
    pub bridges: Vec<BridgeStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatus {
    pub id: String,
    pub name: String,
    pub adapter: String,
    pub host: String,
    pub connected: bool,
    pub implemented: bool,
    pub error: Option<String>,
    pub device_count: usize,
}

#[derive(Debug, Clone, Default)]
pub enum DeviceHandle {
    Virtual {
        #[allow(dead_code)]
        id: String,
    },
    OpenRgb {
        dev_id: u32,
        led_count: u16,
        zones: Vec<OpenRgbZoneHandle>,
    },
    Wled {
        endpoint: String,
        segments: Vec<u8>,
    },
    Virpil {
        #[allow(dead_code)]
        vid: u16,
        #[allow(dead_code)]
        pid: u16,
        #[allow(dead_code)]
        serial: Option<String>,
        paths: Vec<String>,
        #[allow(dead_code)]
        profile: VirpilProfile,
    },
    #[default]
    Stub,
}

/// USB naming family. LED packing is the captured Alpha Prime slave-board
/// protocol (`0x67` / VPC cmd 103) for every VPC stick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirpilProfile {
    ConstellationAlpha,
    ConstellationAlphaPrime,
    GenericVpc,
}

#[derive(Debug, Clone)]
pub struct OpenRgbZoneHandle {
    pub id: String,
    pub index: u32,
    pub led_count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbFrame {
    pub color: [u8; 3],
    pub brightness: u8,
    pub kind: EffectKind,
    pub speed_ms: u32,
    pub zone: Option<String>,
}

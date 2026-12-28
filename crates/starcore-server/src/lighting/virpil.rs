//! VIRPIL / VPC LED adapter (HID Feature reports).
//!
//! There is **no public VIRPIL LED SDK**. StarCore speaks the same 38-byte HID
//! Feature protocol documented by the VPC LED tool / community (firmware
//! **20210102**): [`Virpil-Communicator`](https://github.com/charliefoxtwo/Virpil-Communicator)
//! and charliefoxtwo's gist. `VPC_LED_Control.exe` (VPC Software Suite) uses
//! that protocol; StarCore does **not** shell out to it.
//!
//! USB VID `0x3344` (Leaguer / VIRPIL). Product IDs are user-flashable, so we
//! enumerate by VID, not a hard-coded PID list.
//!
//! Constellation **Alpha** (user: ALPHA) grip LEDs: add-board `0x65`, LED 1.
//! Constellation **Alpha Prime**: extra-board `0x68`. LED maps are documented,
//! not verified on this machine without a stick.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use starcore_core::error::CoreError;

use super::backend::{BridgeStatus, DeviceHandle, DiscoverOutcome, DiscoveredDevice, LightingBackend, VirpilProfile};
use super::{AppliedEffect, EffectKind, ZoneInfo};

/// VIRPIL / Leaguer Microelectronics USB vendor ID.
pub const VIRPIL_VID: u16 = 0x3344;

const REPORT_LEN: usize = 38;
const REPORT_ID: u8 = 0x02;
const REPORT_TAIL: u8 = 0xf0;
const COLOR_HIGH_BIT: u8 = 0b1000_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BoardType {
    #[allow(dead_code)]
    Default = 0x64,
    /// Grip LEDs on Constellation Alpha (and similar).
    AddBoard = 0x65,
    OnBoard = 0x66,
    #[allow(dead_code)]
    SlaveBoard = 0x67,
    /// Constellation Alpha Prime.
    ExtraBoard = 0x68,
}

#[derive(Debug, Clone)]
pub struct VirpilHidInfo {
    pub vid: u16,
    pub pid: u16,
    pub serial: Option<String>,
    pub product: String,
    pub manufacturer: String,
    pub path: String,
}

pub trait VirpilHid: Send + Sync {
    fn enumerate(&self) -> Result<Vec<VirpilHidInfo>, String>;
    fn send_feature(&self, path: &str, report: &[u8]) -> Result<(), String>;
}

/// Live HID via `hidapi` (`windows-native`). Other OSes compile the protocol
/// and tests; they do not scan USB (Linux hidapi needs libudev).
pub struct HidApiBus;

impl VirpilHid for HidApiBus {
    fn enumerate(&self) -> Result<Vec<VirpilHidInfo>, String> {
        enumerate_hid()
    }

    fn send_feature(&self, path: &str, report: &[u8]) -> Result<(), String> {
        send_feature_hid(path, report)
    }
}

#[cfg(windows)]
fn enumerate_hid() -> Result<Vec<VirpilHidInfo>, String> {
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for d in api.device_list() {
        if d.vendor_id() != VIRPIL_VID {
            continue;
        }
        out.push(VirpilHidInfo {
            vid: d.vendor_id(),
            pid: d.product_id(),
            serial: d.serial_number().map(|s| s.to_string()),
            product: d.product_string().unwrap_or("").to_string(),
            manufacturer: d.manufacturer_string().unwrap_or("").to_string(),
            path: d.path().to_string_lossy().into_owned(),
        });
    }
    Ok(out)
}

#[cfg(not(windows))]
fn enumerate_hid() -> Result<Vec<VirpilHidInfo>, String> {
    Err(
        "VIRPIL USB HID scan is Windows-only in this build (hidapi windows-native). Protocol packing still works; plug the stick into Windows."
            .into(),
    )
}

#[cfg(windows)]
fn send_feature_hid(path: &str, report: &[u8]) -> Result<(), String> {
    use std::ffi::CString;
    let api = hidapi::HidApi::new().map_err(|e| e.to_string())?;
    let cpath = CString::new(path).map_err(|e| e.to_string())?;
    let dev = api.open_path(&cpath).map_err(|e| e.to_string())?;
    dev.send_feature_report(report).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn send_feature_hid(_path: &str, _report: &[u8]) -> Result<(), String> {
    Err("VIRPIL HID SetFeature is Windows-only in this build".into())
}

pub struct VirpilBackend {
    hid: Arc<dyn VirpilHid>,
}

impl VirpilBackend {
    pub fn new() -> Self {
        Self {
            hid: Arc::new(HidApiBus),
        }
    }

    #[cfg(test)]
    pub fn with_hid(hid: Arc<dyn VirpilHid>) -> Self {
        Self { hid }
    }
}

impl Default for VirpilBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LightingBackend for VirpilBackend {
    fn adapter_id(&self) -> &'static str {
        "virpil"
    }

    async fn discover(&self) -> DiscoverOutcome {
        let hid = self.hid.clone();
        match tokio::task::spawn_blocking(move || hid.enumerate()).await {
            Ok(Ok(list)) => discover_from_hid(list),
            Ok(Err(e)) => empty_bridge(Some(&format!("VIRPIL HID enumerate: {e}"))),
            Err(e) => empty_bridge(Some(&format!("VIRPIL HID enumerate join: {e}"))),
        }
    }

    async fn apply(
        &self,
        handle: &DeviceHandle,
        zone: Option<&str>,
        effect: &AppliedEffect,
        frame_rgb: [u8; 3],
    ) -> Result<(), CoreError> {
        let DeviceHandle::Virpil { paths, profile, .. } = handle else {
            return Err(CoreError::msg("VIRPIL apply on non-VIRPIL handle"));
        };
        let color = if matches!(effect.kind, EffectKind::Off) {
            [0, 0, 0]
        } else {
            frame_rgb
        };
        let leds = leds_for_zone(*profile, zone)?;
        let reports: Vec<Vec<u8>> = leds
            .iter()
            .map(|led| pack_led_report(led.board, led.led, color))
            .collect();
        let hid = self.hid.clone();
        let paths = paths.clone();
        tokio::task::spawn_blocking(move || send_reports(&*hid, &paths, &reports))
            .await
            .map_err(|e| CoreError::msg(format!("VIRPIL HID join: {e}")))?
    }
}

fn empty_bridge(error: Option<&str>) -> DiscoverOutcome {
    DiscoverOutcome {
        devices: vec![],
        bridges: vec![bridge(false, error, 0)],
    }
}

fn discover_from_hid(list: Vec<VirpilHidInfo>) -> DiscoverOutcome {
    if list.is_empty() {
        return empty_bridge(Some(
            "no HID device with VID 0x3344 (VIRPIL). Install VPC Software Suite / USB drivers, plug the stick, close VPC_LED_Control if it holds the device",
        ));
    }
    let mut grouped: BTreeMap<(u16, u16, String), Vec<VirpilHidInfo>> = BTreeMap::new();
    for info in list {
        let key = (info.vid, info.pid, info.serial.clone().unwrap_or_default());
        grouped.entry(key).or_default().push(info);
    }
    let mut devices = Vec::new();
    for ((vid, pid, serial), ifaces) in grouped {
        let product = ifaces
            .iter()
            .map(|i| i.product.as_str())
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .to_string();
        let manufacturer = ifaces
            .iter()
            .map(|i| i.manufacturer.as_str())
            .find(|s| !s.is_empty())
            .unwrap_or("")
            .to_string();
        let profile = classify_profile(&product, &manufacturer);
        let paths: Vec<String> = ifaces.iter().map(|i| i.path.clone()).collect();
        let id = device_id(vid, pid, if serial.is_empty() { None } else { Some(serial.as_str()) });
        let name = device_name(&product, pid, profile);
        devices.push(DiscoveredDevice {
            id,
            name,
            kind: "hotas".into(),
            adapter: "virpil".into(),
            implemented: true,
            connected: true,
            stub_reason: None,
            software_animation: true,
            zones: zones_for(profile),
            handle: DeviceHandle::Virpil {
                vid,
                pid,
                serial: if serial.is_empty() { None } else { Some(serial) },
                paths,
                profile,
            },
        });
    }
    let n = devices.len();
    DiscoverOutcome {
        devices,
        bridges: vec![bridge(true, None, n)],
    }
}

fn bridge(connected: bool, error: Option<&str>, n: usize) -> BridgeStatus {
    BridgeStatus {
        id: "virpil".into(),
        name: "VIRPIL HID (VPC LED protocol)".into(),
        adapter: "virpil".into(),
        host: format!("USB VID {VIRPIL_VID:#06x}"),
        connected,
        implemented: true,
        error: error.map(|s| s.to_string()),
        device_count: n,
    }
}

fn device_id(vid: u16, pid: u16, serial: Option<&str>) -> String {
    match serial {
        Some(s) if !s.is_empty() => format!("virpil:{vid:04x}:{pid:04x}:{s}"),
        _ => format!("virpil:{vid:04x}:{pid:04x}"),
    }
}

fn device_name(product: &str, pid: u16, profile: VirpilProfile) -> String {
    let label = match profile {
        VirpilProfile::ConstellationAlpha => "Constellation Alpha",
        VirpilProfile::ConstellationAlphaPrime => "Constellation Alpha Prime",
        VirpilProfile::GenericVpc => "VPC HID",
    };
    if product.is_empty() {
        format!("VIRPIL {label} ({pid:04X})")
    } else {
        format!("VIRPIL {label} · {product}")
    }
}

pub fn classify_profile(product: &str, manufacturer: &str) -> VirpilProfile {
    let blob = format!("{product} {manufacturer}").to_ascii_lowercase();
    if blob.contains("prime") {
        return VirpilProfile::ConstellationAlphaPrime;
    }
    if blob.contains("constellation") || blob.contains("alpha") {
        return VirpilProfile::ConstellationAlpha;
    }
    VirpilProfile::GenericVpc
}

#[derive(Debug, Clone, Copy)]
struct LedAddr {
    board: BoardType,
    led: u8,
}

fn zones_for(profile: VirpilProfile) -> Vec<ZoneInfo> {
    match profile {
        VirpilProfile::ConstellationAlpha => vec![
            ZoneInfo {
                id: "grip".into(),
                name: "Grip LED 1 (Constellation Alpha, documented)".into(),
                led_count: 1,
            },
            ZoneInfo {
                id: "add-board".into(),
                name: "Add-board LEDs 1–4".into(),
                led_count: 4,
            },
        ],
        VirpilProfile::ConstellationAlphaPrime => vec![
            ZoneInfo {
                id: "grip".into(),
                name: "Extra-board LED 1 (Alpha Prime, documented)".into(),
                led_count: 1,
            },
            ZoneInfo {
                id: "extra-board".into(),
                name: "Extra-board LEDs 1–10 (Alpha Prime)".into(),
                led_count: 10,
            },
        ],
        VirpilProfile::GenericVpc => vec![
            ZoneInfo {
                id: "grip".into(),
                name: "Add-board LED 1 (Alpha grip if this is a Constellation)".into(),
                led_count: 1,
            },
            ZoneInfo {
                id: "add-board".into(),
                name: "Add-board LEDs 1–4".into(),
                led_count: 4,
            },
            ZoneInfo {
                id: "on-board".into(),
                name: "On-board LEDs 1–20".into(),
                led_count: 20,
            },
            ZoneInfo {
                id: "extra-board".into(),
                name: "Extra-board LEDs 1–10 (Alpha Prime)".into(),
                led_count: 10,
            },
        ],
    }
}

fn leds_for_zone(profile: VirpilProfile, zone: Option<&str>) -> Result<Vec<LedAddr>, CoreError> {
    let all = match profile {
        VirpilProfile::ConstellationAlpha => add_board_range(1, 4),
        VirpilProfile::ConstellationAlphaPrime => extra_board_range(1, 10),
        VirpilProfile::GenericVpc => {
            let mut v = add_board_range(1, 4);
            v.extend(on_board_range(1, 20));
            v.extend(extra_board_range(1, 10));
            v
        }
    };
    let Some(z) = zone.filter(|s| !s.is_empty()) else {
        return Ok(unique_leds(all));
    };
    let selected = match z {
        "grip" => match profile {
            VirpilProfile::ConstellationAlphaPrime => extra_board_range(1, 1),
            _ => add_board_range(1, 1),
        },
        "add-board" => add_board_range(1, 4),
        "on-board" => on_board_range(1, 20),
        "extra-board" => extra_board_range(1, 10),
        _ => {
            return Err(CoreError::msg(format!("unknown VIRPIL zone {z}")));
        }
    };
    Ok(selected)
}

fn add_board_range(from: u8, to: u8) -> Vec<LedAddr> {
    (from..=to)
        .map(|led| LedAddr {
            board: BoardType::AddBoard,
            led,
        })
        .collect()
}

fn on_board_range(from: u8, to: u8) -> Vec<LedAddr> {
    (from..=to)
        .map(|led| LedAddr {
            board: BoardType::OnBoard,
            led,
        })
        .collect()
}

fn extra_board_range(from: u8, to: u8) -> Vec<LedAddr> {
    (from..=to)
        .map(|led| LedAddr {
            board: BoardType::ExtraBoard,
            led,
        })
        .collect()
}

fn unique_leds(leds: Vec<LedAddr>) -> Vec<LedAddr> {
    let mut seen = Vec::new();
    for led in leds {
        if !seen.iter().any(|s: &LedAddr| s.board == led.board && s.led == led.led) {
            seen.push(led);
        }
    }
    seen
}

fn send_reports(hid: &dyn VirpilHid, paths: &[String], reports: &[Vec<u8>]) -> Result<(), CoreError> {
    if paths.is_empty() {
        return Err(CoreError::msg("VIRPIL HID has no device path"));
    }
    let mut last = String::from("no HID path tried");
    for report in reports {
        let mut ok = false;
        for path in paths {
            match hid.send_feature(path, report) {
                Ok(()) => {
                    ok = true;
                    break;
                }
                Err(e) => last = format!("{path}: {e}"),
            }
        }
        if !ok {
            return Err(CoreError::msg(format!("VIRPIL SetFeature failed ({last})")));
        }
    }
    Ok(())
}

fn command_id(board: BoardType, led: u8) -> u8 {
    match board {
        BoardType::Default => 0,
        BoardType::AddBoard => led,
        BoardType::OnBoard => 4 + led,
        BoardType::SlaveBoard => 24 + led,
        BoardType::ExtraBoard => 44 + led,
    }
}

/// Quantize 8-bit channel to VIRPIL 2-bit (off / ~30% / ~60% / 100%).
pub fn quantize_channel(v: u8) -> u8 {
    match v {
        0..=31 => 0,
        32..=95 => 1,
        96..=191 => 2,
        _ => 3,
    }
}

pub fn color_byte(rgb: [u8; 3]) -> u8 {
    let r = quantize_channel(rgb[0]);
    let g = quantize_channel(rgb[1]);
    let b = quantize_channel(rgb[2]);
    COLOR_HIGH_BIT | r | (g << 2) | (b << 4)
}

/// 38-byte HID Feature report. Byte 0 is report id `0x02` (same buffer HidSharp sends).
pub fn pack_led_report(board: BoardType, led: u8, rgb: [u8; 3]) -> Vec<u8> {
    let mut data = vec![0u8; REPORT_LEN];
    data[0] = REPORT_ID;
    data[1] = board as u8;
    data[2] = command_id(board, led);
    let idx = led as usize + 4;
    if idx < REPORT_LEN - 1 {
        data[idx] = color_byte(rgb);
    }
    data[REPORT_LEN - 1] = REPORT_TAIL;
    data
}

/// OpenRGB has no stock VIRPIL detector. If a plugin (or future build) exposes
/// a controller whose name/vendor mentions VIRPIL / VPC / Constellation, map it.
pub fn looks_like_openrgb_virpil(name: &str, vendor: &str) -> bool {
    let blob = format!("{name} {vendor}").to_ascii_lowercase();
    ["virpil", "vpc", "constellation alpha", "warbrd", "mongoost"]
        .iter()
        .any(|k| blob.contains(k))
}

#[cfg(test)]
use std::sync::Mutex;

#[cfg(test)]
pub struct FakeVirpilHid {
    pub devices: Mutex<Vec<VirpilHidInfo>>,
    pub sent: Mutex<Vec<(String, Vec<u8>)>>,
    pub fail_enumerate: Mutex<Option<String>>,
}

#[cfg(test)]
impl FakeVirpilHid {
    pub fn alpha_stick() -> Arc<Self> {
        Arc::new(Self {
            devices: Mutex::new(vec![VirpilHidInfo {
                vid: VIRPIL_VID,
                pid: 0x412F,
                serial: None,
                product: "Constellation ALPHA-R".into(),
                manufacturer: "VIRPIL".into(),
                path: "/fake/hid/alpha".into(),
            }]),
            sent: Mutex::new(Vec::new()),
            fail_enumerate: Mutex::new(None),
        })
    }
}

#[cfg(test)]
impl VirpilHid for FakeVirpilHid {
    fn enumerate(&self) -> Result<Vec<VirpilHidInfo>, String> {
        if let Some(e) = self.fail_enumerate.lock().unwrap().clone() {
            return Err(e);
        }
        Ok(self.devices.lock().unwrap().clone())
    }
    fn send_feature(&self, path: &str, report: &[u8]) -> Result<(), String> {
        self.sent.lock().unwrap().push((path.into(), report.to_vec()));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_onboard_led1_off_matches_docs() {
        // Community sample: onboard LED 1, color 0x80 (all channels off + high bit).
        let p = pack_led_report(BoardType::OnBoard, 1, [0, 0, 0]);
        assert_eq!(p.len(), 38);
        assert_eq!(p[0], 0x02);
        assert_eq!(p[1], 0x66);
        assert_eq!(p[2], 0x05);
        assert_eq!(p[5], 0x80);
        assert_eq!(p[37], 0xf0);
        assert!(p[3..5].iter().all(|&b| b == 0));
        assert!(p[6..37].iter().all(|&b| b == 0));
    }

    #[test]
    fn alpha_grip_is_add_board_led1() {
        let p = pack_led_report(BoardType::AddBoard, 1, [255, 0, 0]);
        assert_eq!(p[1], 0x65);
        assert_eq!(p[2], 0x01);
        assert_eq!(p[5], color_byte([255, 0, 0]));
        assert_eq!(p[5], 0b1000_0011); // full red
    }

    #[test]
    fn alpha_prime_extra_board_command_ids() {
        let p = pack_led_report(BoardType::ExtraBoard, 1, [0, 255, 0]);
        assert_eq!(p[1], 0x68);
        assert_eq!(p[2], 45); // 44 + 1
        assert_eq!(p[5], 0b1000_1100); // full green
    }

    #[test]
    fn quantize_four_steps() {
        assert_eq!(quantize_channel(0), 0);
        assert_eq!(quantize_channel(40), 1);
        assert_eq!(quantize_channel(128), 2);
        assert_eq!(quantize_channel(255), 3);
    }

    #[test]
    fn classify_alpha_vs_prime_vs_generic() {
        assert_eq!(
            classify_profile("Constellation ALPHA-R", "VIRPIL"),
            VirpilProfile::ConstellationAlpha
        );
        assert_eq!(
            classify_profile("Constellation Alpha Prime", ""),
            VirpilProfile::ConstellationAlphaPrime
        );
        assert_eq!(classify_profile("VPC Stick MT-50CM2", "LME"), VirpilProfile::GenericVpc);
    }

    #[test]
    fn openrgb_name_map() {
        assert!(looks_like_openrgb_virpil("VPC Stick", "VIRPIL"));
        assert!(looks_like_openrgb_virpil("Constellation Alpha", ""));
        assert!(!looks_like_openrgb_virpil("Corsair K70", "Corsair"));
        assert!(!looks_like_openrgb_virpil("Logitech G502", "Logitech"));
    }

    #[tokio::test]
    async fn discover_alpha_without_faking_when_empty() {
        let hid = Arc::new(FakeVirpilHid {
            devices: Mutex::new(vec![]),
            sent: Mutex::new(vec![]),
            fail_enumerate: Mutex::new(None),
        });
        let backend = VirpilBackend::with_hid(hid);
        let out = backend.discover().await;
        assert!(out.devices.is_empty());
        assert!(out.bridges[0].implemented);
        assert!(!out.bridges[0].connected);
        assert!(out.bridges[0].error.as_ref().unwrap().contains("0x3344"));
    }

    #[tokio::test]
    async fn discover_and_apply_alpha_grip() {
        let hid = FakeVirpilHid::alpha_stick();
        let backend = VirpilBackend::with_hid(hid.clone());
        let out = backend.discover().await;
        assert_eq!(out.devices.len(), 1);
        assert_eq!(out.devices[0].id, "virpil:3344:412f");
        assert!(out.devices[0].implemented);
        assert_eq!(out.devices[0].kind, "hotas");
        assert!(out.devices[0].zones.iter().any(|z| z.id == "grip"));
        let handle = out.devices[0].handle.clone();
        backend
            .apply(
                &handle,
                Some("grip"),
                &AppliedEffect {
                    kind: EffectKind::Static,
                    color: "#ff0000".into(),
                    brightness: 1.0,
                    speed_ms: 700,
                },
                [255, 0, 0],
            )
            .await
            .unwrap();
        let sent = hid.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1, pack_led_report(BoardType::AddBoard, 1, [255, 0, 0]));
    }
}

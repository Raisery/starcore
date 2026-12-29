//! VIRPIL / VPC LED adapter (HID Feature reports).
//!
//! There is **no public VIRPIL LED SDK**. StarCore matches the user's working
//! Gremlin scripts (`vpc_led_native.py`): USB SET_REPORT Feature, report ID 2,
//! interface **MI_01** (not joystick MI_00), 38-byte payload captured from
//! `VPC_LED_Control.exe 3344 83E8 103 FF 00 00`.
//!
//! Packet (Wireshark / Alpha Prime WarBRD-D):
//! `[0]=0x02` report id, `[1]=0x67` (103 decimal, slave board), `[2]=0x00`,
//! bytes **5..=36** same color byte for all-grip, `[37]=0xF0`.
//! Per-LED: same header, color at byte `4+n` (LED 1 → 5).
//! Color: `0x80 | R | (G<<2) | (B<<4)` with 4 steps (00/40/80/FF → 0–3).
//!
//! Writes use `HidD_SetFeature` via hidapi `send_feature_report`. StarCore does
//! **not** launch `VPC_LED_Control.exe`. Live HID is **Windows-only**.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use starcore_core::error::CoreError;

use super::backend::{
    BridgeStatus, DeviceHandle, DiscoverOutcome, DiscoveredDevice, LightingBackend, VirpilProfile, VirpilSendTrace,
};
use super::{AppliedEffect, EffectKind, ZoneInfo};

/// VIRPIL / Leaguer Microelectronics USB vendor ID.
pub const VIRPIL_VID: u16 = 0x3344;
/// Constellation Alpha Prime (WarBRD-D) left stick — user `virpil_hid_paths.json`.
pub const ALPHA_PRIME_LEFT_PID: u16 = 0x83E8;
/// Constellation Alpha Prime (WarBRD-D) right stick.
pub const ALPHA_PRIME_RIGHT_PID: u16 = 0x43E8;

const REPORT_LEN: usize = 38;
const REPORT_ID: u8 = 0x02;
/// Slave board / VPC_LED_Control command 103.
const BOARD_SLAVE: u8 = 0x67;
const REPORT_TAIL: u8 = 0xf0;
const COLOR_HIGH_BIT: u8 = 0b1000_0000;
const COLOR_FIRST: usize = 5;
const COLOR_LAST: usize = 36;
const GRIP_LED_COUNT: u8 = 10;

#[derive(Debug, Clone)]
pub struct VirpilHidInfo {
    pub vid: u16,
    pub pid: u16,
    pub serial: Option<String>,
    pub product: String,
    pub manufacturer: String,
    pub path: String,
    /// USB interface number (`1` = MI_01 LED). `-1` if the bus did not report it.
    pub interface: i32,
}

pub trait VirpilHid: Send + Sync {
    fn enumerate(&self) -> Result<Vec<VirpilHidInfo>, String>;
    fn send_feature(&self, path: &str, report: &[u8]) -> Result<(), String>;
}

/// Space-separated uppercase hex, same dump as `vpc_led_native.py` / Wireshark.
pub fn report_hex(report: &[u8]) -> String {
    report.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

/// `build_report("FF","00","00")` — 38 bytes, board 0x67, fill 5..=36 with 0x83.
pub fn python_red_hex() -> String {
    report_hex(&pack_grip_all([255, 0, 0]))
}

pub fn parse_report_hex(hex: &str) -> Result<Vec<u8>, CoreError> {
    let mut raw: Vec<u8> = hex
        .split(|c: char| c.is_ascii_whitespace() || c == ',' || c == '-')
        .filter(|p| !p.is_empty())
        .map(|p| u8::from_str_radix(p.trim_start_matches("0x").trim_start_matches("0X"), 16))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| CoreError::msg(format!("invalid HID hex: {e}")))?;
    if raw.len() == 39 && raw[0] == 0 {
        raw.remove(0);
    }
    if raw.len() != REPORT_LEN {
        return Err(CoreError::msg(format!(
            "VIRPIL Feature report must be {REPORT_LEN} bytes, got {}",
            raw.len()
        )));
    }
    Ok(raw)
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
            interface: d.interface_number(),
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

/// Match `vpc_led_native._send_report`: CreateFileW (no OVERLAPPED) + HidD_SetFeature(38).
/// hidapi pads to FeatureReportByteLength and opens overlapped — that is not the working Python path.
#[cfg(windows)]
fn send_feature_native(path: &str, report: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Devices::HumanInterfaceDevice::HidD_SetFeature;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;

    if report.len() != REPORT_LEN {
        return Err(format!("report is {} bytes, Python sends {REPORT_LEN}", report.len()));
    }
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // windows-sys 0.48: HANDLE is isize (not *mut c_void). hTemplateFile is HANDLE, so 0 not null_mut().
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            0,
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle == 0 {
        let err = unsafe { GetLastError() };
        return Err(format!(
            "CreateFileW MI_01 failed ({path}) winerr {err}. Close VPC Configuration / Gremlin; allow StarCore.exe on MI_01 in HidHide."
        ));
    }
    let ok = unsafe { HidD_SetFeature(handle, report.as_ptr() as *const core::ffi::c_void, REPORT_LEN as u32) };
    let err = unsafe { GetLastError() };
    unsafe { CloseHandle(handle) };
    if ok == 0 {
        return Err(format!(
            "HidD_SetFeature({REPORT_LEN} bytes) failed on {path} winerr {err}"
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn send_feature_hid(path: &str, report: &[u8]) -> Result<(), String> {
    match send_feature_native(path, report) {
        Ok(()) => Ok(()),
        Err(native) => {
            use std::ffi::CString;
            let api = hidapi::HidApi::new().map_err(|e| format!("{native}; hidapi init: {e}"))?;
            let cpath = CString::new(path).map_err(|e| format!("{native}; HID path: {e}"))?;
            let dev = api
                .open_path(&cpath)
                .map_err(|e| format!("{native}; hidapi open_path failed: {e}"))?;
            dev.send_feature_report(report).map_err(|e| {
                format!("{native}; hidapi send_feature_report (padded FeatureReportByteLength) failed: {e}")
            })
        }
    }
}

#[cfg(not(windows))]
fn send_feature_hid(_path: &str, _report: &[u8]) -> Result<(), String> {
    Err("VIRPIL HID SetFeature is Windows-only in this build".into())
}

pub struct VirpilBackend {
    hid: Arc<dyn VirpilHid>,
    last: Mutex<Option<VirpilSendTrace>>,
}

impl VirpilBackend {
    pub fn new() -> Self {
        Self {
            hid: Arc::new(HidApiBus),
            last: Mutex::new(None),
        }
    }

    #[cfg(test)]
    pub fn with_hid(hid: Arc<dyn VirpilHid>) -> Self {
        Self {
            hid,
            last: Mutex::new(None),
        }
    }

    fn record(&self, path: &str, report: &[u8], error: Option<String>) {
        let hex = report_hex(report);
        let python = python_red_hex();
        *self.last.lock().unwrap() = Some(VirpilSendTrace {
            ok: error.is_none(),
            device_id: String::new(),
            path: path.to_string(),
            hex: hex.clone(),
            bytes: report.len(),
            python_red_hex: python.clone(),
            matches_python_red: hex.eq_ignore_ascii_case(&python),
            error,
        });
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
        let DeviceHandle::Virpil { paths, .. } = handle else {
            return Err(CoreError::msg("VIRPIL apply on non-VIRPIL handle"));
        };
        let color = if matches!(effect.kind, EffectKind::Off) {
            [0, 0, 0]
        } else {
            frame_rgb
        };
        let report = pack_for_zone(zone, color)?;
        self.send_report(paths, report).await
    }

    fn last_hid_trace(&self) -> Option<VirpilSendTrace> {
        self.last.lock().unwrap().clone()
    }

    async fn send_hid_report(&self, handle: &DeviceHandle, report: &[u8]) -> Result<(), CoreError> {
        let DeviceHandle::Virpil { paths, .. } = handle else {
            return Err(CoreError::msg("VIRPIL send_hid_report on non-VIRPIL handle"));
        };
        self.send_report(paths, report.to_vec()).await
    }
}

impl VirpilBackend {
    async fn send_report(&self, paths: &[String], report: Vec<u8>) -> Result<(), CoreError> {
        let hid = self.hid.clone();
        let paths = paths.to_vec();
        let hex = report_hex(&report);
        let log_report = report.clone();
        tracing::info!(path_count = paths.len(), hex = %hex, "VIRPIL HID Feature report");
        let sent = tokio::task::spawn_blocking(move || send_reports(&*hid, &paths, &report))
            .await
            .map_err(|e| CoreError::msg(format!("VIRPIL HID join: {e}")))?;
        match sent {
            Ok(path) => {
                tracing::info!(%path, %hex, "VIRPIL HidD_SetFeature ok");
                self.record(&path, &log_report, None);
                Ok(())
            }
            Err((path, failed, e)) => {
                tracing::warn!(%path, hex = %report_hex(&failed), error = %e, "VIRPIL HidD_SetFeature failed");
                self.record(&path, &failed, Some(e.clone()));
                Err(CoreError::msg(format!(
                    "VIRPIL SetFeature failed ({e}) path={path} bytes={} hex={hex}",
                    failed.len()
                )))
            }
        }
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
            "no HID device with VID 0x3344 (VIRPIL). Install VPC Software Suite / USB drivers, plug the stick, close VPC Configuration if it holds the device",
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
        let profile = classify_profile(&product, &manufacturer, pid);
        let led_paths: Vec<String> = ifaces
            .iter()
            .filter(|i| is_led_control_interface(&i.path, i.interface))
            .map(|i| i.path.clone())
            .collect();
        let stub_reason = if led_paths.is_empty() {
            Some(
                "HID lists the stick but LED interface MI_01 is missing (HidHide / exclusive VPC Configuration). Allow StarCore.exe on MI_01; joystick MI_00 cannot light LEDs."
                    .into(),
            )
        } else {
            None
        };
        let id = device_id(vid, pid, if serial.is_empty() { None } else { Some(serial.as_str()) });
        let name = device_name(&product, pid, profile);
        devices.push(DiscoveredDevice {
            id,
            name,
            kind: "hotas".into(),
            adapter: "virpil".into(),
            implemented: true,
            connected: true,
            stub_reason,
            software_animation: false,
            zones: zones_for(),
            handle: DeviceHandle::Virpil {
                vid,
                pid,
                serial: if serial.is_empty() { None } else { Some(serial) },
                paths: led_paths,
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

/// LED writes go to USB interface 1 (`MI_01`). MI_00 is the joystick collection;
/// SetFeature can succeed there without lighting anything (the old Gremlin bug).
pub fn is_led_control_interface(path: &str, interface: i32) -> bool {
    let p = path.to_ascii_uppercase();
    if p.contains("MI_00") && !p.contains("MI_01") {
        return false;
    }
    p.contains("MI_01") || interface == 1
}

pub fn classify_profile(product: &str, manufacturer: &str, pid: u16) -> VirpilProfile {
    if pid == ALPHA_PRIME_LEFT_PID || pid == ALPHA_PRIME_RIGHT_PID {
        return VirpilProfile::ConstellationAlphaPrime;
    }
    let blob = format!("{product} {manufacturer}").to_ascii_lowercase();
    if blob.contains("prime") {
        return VirpilProfile::ConstellationAlphaPrime;
    }
    if blob.contains("constellation") || blob.contains("alpha") {
        return VirpilProfile::ConstellationAlpha;
    }
    VirpilProfile::GenericVpc
}

fn zones_for() -> Vec<ZoneInfo> {
    let mut zones = vec![ZoneInfo {
        id: "grip".into(),
        name: "All grip LEDs (VPC cmd 103 / board 0x67)".into(),
        led_count: u32::from(GRIP_LED_COUNT),
    }];
    for n in 1..=GRIP_LED_COUNT {
        zones.push(ZoneInfo {
            id: format!("led-{n}"),
            name: format!("Grip LED {n}"),
            led_count: 1,
        });
    }
    zones
}

fn pack_for_zone(zone: Option<&str>, rgb: [u8; 3]) -> Result<Vec<u8>, CoreError> {
    match zone {
        None | Some("") | Some("grip") | Some("all") | Some("add-board") | Some("on-board") | Some("extra-board") => {
            Ok(pack_grip_all(rgb))
        }
        Some(z) => {
            if let Some(rest) = z.strip_prefix("led-") {
                let n: u8 = rest
                    .parse()
                    .map_err(|_| CoreError::msg(format!("unknown VIRPIL zone {z}")))?;
                if !(1..=32).contains(&n) {
                    return Err(CoreError::msg(format!("VIRPIL LED index {n} out of 1..=32")));
                }
                return Ok(pack_grip_led(n, rgb));
            }
            Err(CoreError::msg(format!("unknown VIRPIL zone {z}")))
        }
    }
}

fn send_reports(hid: &dyn VirpilHid, paths: &[String], report: &[u8]) -> Result<String, (String, Vec<u8>, String)> {
    let led_paths: Vec<&String> = paths.iter().filter(|p| !is_joystick_path(p)).collect();
    if led_paths.is_empty() {
        return Err((
            String::new(),
            report.to_vec(),
            "VIRPIL LED interface MI_01 missing. HID lists the stick but writes must go to MI_01 (not joystick MI_00). Close VPC Configuration / Gremlin exclusive lock, and allow StarCore.exe in HidHide.".into(),
        ));
    }
    let mut last = String::from("no HID path tried");
    let mut last_path = led_paths[0].clone();
    for path in &led_paths {
        match hid.send_feature(path, report) {
            Ok(()) => return Ok((*path).clone()),
            Err(e) => {
                last_path = (*path).clone();
                last = format!("{path}: {e}");
            }
        }
    }
    Err((last_path, report.to_vec(), last))
}

fn is_joystick_path(path: &str) -> bool {
    let p = path.to_ascii_uppercase();
    p.contains("MI_00") && !p.contains("MI_01")
}

/// Quantize 8-bit channel to VIRPIL 2-bit (00/40/80/FF → 0–3).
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

fn empty_report() -> Vec<u8> {
    let mut data = vec![0u8; REPORT_LEN];
    data[0] = REPORT_ID;
    data[1] = BOARD_SLAVE;
    data[2] = 0x00;
    data[REPORT_LEN - 1] = REPORT_TAIL;
    data
}

/// All grip LEDs, same color — `vpc_led_native.build_report` / VPC cmd 103.
pub fn pack_grip_all(rgb: [u8; 3]) -> Vec<u8> {
    let mut data = empty_report();
    let c = color_byte(rgb);
    for slot in data.iter_mut().take(COLOR_LAST + 1).skip(COLOR_FIRST) {
        *slot = c;
    }
    data
}

/// One grip LED — `vpc_led_native.build_report_grip_led` (LED n → byte 4+n).
pub fn pack_grip_led(led: u8, rgb: [u8; 3]) -> Vec<u8> {
    let mut data = empty_report();
    let idx = 4usize + led as usize;
    if idx <= COLOR_LAST {
        data[idx] = color_byte(rgb);
    }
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
pub struct FakeVirpilHid {
    pub devices: Mutex<Vec<VirpilHidInfo>>,
    pub sent: Mutex<Vec<(String, Vec<u8>)>>,
    pub fail_enumerate: Mutex<Option<String>>,
}

#[cfg(test)]
impl FakeVirpilHid {
    /// Left Alpha Prime as on the user's PC: joystick MI_00 + LED MI_01.
    pub fn alpha_stick() -> Arc<Self> {
        Arc::new(Self {
            devices: Mutex::new(vec![
                VirpilHidInfo {
                    vid: VIRPIL_VID,
                    pid: ALPHA_PRIME_LEFT_PID,
                    serial: None,
                    product: "L-VPC Stick".into(),
                    manufacturer: "VIRPIL".into(),
                    path: r"\\?\HID#VID_3344&PID_83E8&MI_00#8&deadbeef&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
                        .into(),
                    interface: 0,
                },
                VirpilHidInfo {
                    vid: VIRPIL_VID,
                    pid: ALPHA_PRIME_LEFT_PID,
                    serial: None,
                    product: "L-VPC Stick".into(),
                    manufacturer: "VIRPIL".into(),
                    path: r"\\?\HID#VID_3344&PID_83E8&MI_01#8&2e1d7688&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}"
                        .into(),
                    interface: 1,
                },
            ]),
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

    /// Captured red packet: `02 67 00 00 00 00 83 … 83 F0` (bytes 5..=36 = 0x83).
    #[test]
    fn grip_all_red_matches_wireshark_cmd_103() {
        let p = pack_grip_all([255, 0, 0]);
        assert_eq!(p.len(), 38);
        assert_eq!(p[0], 0x02);
        assert_eq!(p[1], 0x67);
        assert_eq!(p[2], 0x00);
        assert_eq!(&p[3..5], &[0x00, 0x00]);
        assert_eq!(p[5], 0x83);
        assert_eq!(p[36], 0x83);
        assert!(p[5..=36].iter().all(|&b| b == 0x83));
        assert_eq!(p[37], 0xf0);
        assert_eq!(p[5], color_byte([255, 0, 0]));
        let expected = {
            let mut s = String::from("02 67 00 00 00");
            for _ in 0..32 {
                s.push_str(" 83");
            }
            s.push_str(" F0");
            s
        };
        assert_eq!(python_red_hex(), expected);
        assert_eq!(report_hex(&p), expected);
    }

    #[test]
    fn grip_led1_red_only_byte_5() {
        let p = pack_grip_led(1, [255, 0, 0]);
        assert_eq!(p[0], 0x02);
        assert_eq!(p[1], 0x67);
        assert_eq!(p[2], 0x00);
        assert_eq!(p[5], 0x83);
        assert!(p[6..37].iter().all(|&b| b == 0));
        assert_eq!(p[37], 0xf0);
    }

    #[test]
    fn grip_led2_uses_byte_6() {
        let p = pack_grip_led(2, [0, 0, 255]);
        assert_eq!(p[5], 0);
        assert_eq!(p[6], color_byte([0, 0, 255]));
        assert_eq!(p[6], 0xb0);
    }

    #[test]
    fn quantize_four_steps() {
        assert_eq!(quantize_channel(0), 0);
        assert_eq!(quantize_channel(40), 1);
        assert_eq!(quantize_channel(128), 2);
        assert_eq!(quantize_channel(255), 3);
    }

    #[test]
    fn classify_by_pid_even_without_prime_in_usb_name() {
        assert_eq!(
            classify_profile("L-VPC Stick", "VIRPIL", ALPHA_PRIME_LEFT_PID),
            VirpilProfile::ConstellationAlphaPrime
        );
        assert_eq!(
            classify_profile("L-VPC Stick", "VIRPIL", ALPHA_PRIME_RIGHT_PID),
            VirpilProfile::ConstellationAlphaPrime
        );
        assert_eq!(
            classify_profile("Constellation ALPHA-R", "VIRPIL", 0x412F),
            VirpilProfile::ConstellationAlpha
        );
        assert_eq!(
            classify_profile("Constellation Alpha Prime", "", 0x0001),
            VirpilProfile::ConstellationAlphaPrime
        );
        assert_eq!(
            classify_profile("VPC Stick MT-50CM2", "LME", 0x0001),
            VirpilProfile::GenericVpc
        );
    }

    #[test]
    fn mi01_is_led_mi00_is_joystick() {
        let mi01 = r"\\?\HID#VID_3344&PID_83E8&MI_01#8&2e1d7688&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let mi00 = r"\\?\HID#VID_3344&PID_83E8&MI_00#8&deadbeef&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert!(is_led_control_interface(mi01, 1));
        assert!(!is_led_control_interface(mi00, 0));
        assert!(is_led_control_interface("/dev/hidraw1", 1));
        assert!(!is_led_control_interface("/dev/hidraw0", 0));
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
    async fn discover_keeps_only_mi01_and_apply_fills_grip() {
        let hid = FakeVirpilHid::alpha_stick();
        let backend = VirpilBackend::with_hid(hid.clone());
        let out = backend.discover().await;
        assert_eq!(out.devices.len(), 1);
        assert_eq!(out.devices[0].id, "virpil:3344:83e8");
        assert!(out.devices[0].implemented);
        assert_eq!(out.devices[0].kind, "hotas");
        assert!(out.devices[0].zones.iter().any(|z| z.id == "grip"));
        assert!(out.devices[0].zones.iter().any(|z| z.id == "led-1"));
        let DeviceHandle::Virpil { paths, .. } = &out.devices[0].handle else {
            panic!("expected VIRPIL handle");
        };
        assert_eq!(paths.len(), 1);
        assert!(paths[0].to_ascii_uppercase().contains("MI_01"));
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
        assert!(sent[0].0.to_ascii_uppercase().contains("MI_01"));
        assert!(!sent[0].0.to_ascii_uppercase().contains("MI_00"));
        assert_eq!(sent[0].1, pack_grip_all([255, 0, 0]));
    }

    #[tokio::test]
    async fn apply_led1_sends_one_byte_not_ten_reports() {
        let hid = FakeVirpilHid::alpha_stick();
        let backend = VirpilBackend::with_hid(hid.clone());
        let out = backend.discover().await;
        backend
            .apply(
                &out.devices[0].handle,
                Some("led-1"),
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
        assert_eq!(sent[0].1, pack_grip_led(1, [255, 0, 0]));
    }

    #[tokio::test]
    async fn apply_without_mi01_errors() {
        let hid = Arc::new(FakeVirpilHid {
            devices: Mutex::new(vec![VirpilHidInfo {
                vid: VIRPIL_VID,
                pid: ALPHA_PRIME_LEFT_PID,
                serial: None,
                product: "L-VPC Stick".into(),
                manufacturer: "VIRPIL".into(),
                path: r"\\?\HID#VID_3344&PID_83E8&MI_00#only-joystick".into(),
                interface: 0,
            }]),
            sent: Mutex::new(Vec::new()),
            fail_enumerate: Mutex::new(None),
        });
        let backend = VirpilBackend::with_hid(hid.clone());
        let out = backend.discover().await;
        assert_eq!(out.devices.len(), 1);
        assert!(out.devices[0].stub_reason.as_ref().unwrap().contains("MI_01"));
        let err = backend
            .apply(
                &out.devices[0].handle,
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
            .unwrap_err();
        assert!(err.to_string().contains("MI_01"));
        assert!(hid.sent.lock().unwrap().is_empty());
    }
}

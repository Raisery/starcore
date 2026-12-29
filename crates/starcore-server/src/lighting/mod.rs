//! Lighting engine: virtual RGB plus OpenRGB / WLED / VIRPIL HID adapters.
//!
//! Priority stack + restore previous + skip identical hardware frames.
//! The workflow engine only sees [`ActionExecutor`].

mod backend;
mod color;
mod openrgb;
mod stub;
mod virpil;
mod virt;
mod wled;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use starcore_core::actions::{ActionContext, ActionExecutor, ActionOutcome, ActionSpec, ExecSource};
use starcore_core::error::CoreError;
use starcore_core::events::{CoreEvent, EventBus};

pub use backend::{BridgeStatus, LightingConfig, VirpilSendTrace};
use backend::{DeviceHandle, DiscoveredDevice, LightingBackend, RgbFrame};
use color::{brightness_u8, frame_rgb};
use openrgb::OpenRgbBackend;
use stub::StubBackend;
use virpil::VirpilBackend;
pub use virpil::{pack_grip_all, parse_report_hex, python_red_hex, report_hex};
use virt::VirtualBackend;
use wled::WledBackend;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    Static,
    Pulse,
    Blink,
    Gradient,
    Off,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppliedEffect {
    pub kind: EffectKind,
    pub color: String,
    pub brightness: f32,
    pub speed_ms: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RgbLease {
    pub workflow_id: Option<String>,
    pub priority: i32,
    pub effect: AppliedEffect,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ZoneInfo {
    pub id: String,
    pub name: String,
    pub led_count: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LightingDevice {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub adapter: String,
    pub implemented: bool,
    pub connected: bool,
    pub stub_reason: Option<String>,
    pub zones: Vec<ZoneInfo>,
    pub stack: Vec<RgbLease>,
    pub current: AppliedEffect,
    #[serde(default)]
    pub hid_paths: Vec<String>,
    #[serde(skip)]
    handle: DeviceHandle,
    #[serde(skip)]
    software_animation: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LightingSnapshot {
    pub devices: Vec<LightingDevice>,
    pub bridges: Vec<BridgeStatus>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_virpil_send: Option<VirpilSendTrace>,
}

pub struct LightingEngine {
    inner: Mutex<EngineState>,
    backends: Vec<Arc<dyn LightingBackend>>,
    bus: EventBus,
    origin: Instant,
}

struct EngineState {
    devices: HashMap<String, LightingDevice>,
    last_sent: HashMap<String, RgbFrame>,
    bridges: Vec<BridgeStatus>,
    last_virpil_send: Option<VirpilSendTrace>,
}

impl LightingEngine {
    pub fn new(bus: EventBus) -> Self {
        Self::with_backends(
            bus,
            vec![
                Arc::new(VirtualBackend) as Arc<dyn LightingBackend>,
                Arc::new(OpenRgbBackend::new()),
                Arc::new(WledBackend::new()),
                Arc::new(VirpilBackend::new()),
                Arc::new(StubBackend::windows_dynamic_lighting()),
            ],
        )
    }

    pub fn with_backends(bus: EventBus, backends: Vec<Arc<dyn LightingBackend>>) -> Self {
        Self {
            inner: Mutex::new(EngineState {
                devices: HashMap::new(),
                last_sent: HashMap::new(),
                bridges: Vec::new(),
                last_virpil_send: None,
            }),
            backends,
            bus,
            origin: Instant::now(),
        }
    }

    pub fn configure(&self, cfg: &LightingConfig) {
        for b in &self.backends {
            b.configure(cfg);
        }
    }

    pub async fn discover(&self) {
        let mut devices = Vec::new();
        let mut bridges = Vec::new();
        for b in &self.backends {
            let out = b.discover().await;
            devices.extend(out.devices);
            bridges.extend(out.bridges);
        }
        {
            let mut g = self.inner.lock().unwrap();
            let mut next = HashMap::new();
            for d in devices {
                let prev = g.devices.get(&d.id);
                next.insert(d.id.clone(), merge_discovered(d, prev));
            }
            g.devices = next;
            g.bridges = bridges;
            let keep: HashMap<String, ()> = g.devices.keys().cloned().map(|k| (k, ())).collect();
            g.last_sent.retain(|k, _| {
                let id = k.split('#').next().unwrap_or(k);
                keep.contains_key(id)
            });
        }
        self.publish();
    }

    pub fn snapshot(&self) -> LightingSnapshot {
        let g = self.inner.lock().unwrap();
        let mut devices: Vec<_> = g.devices.values().cloned().collect();
        devices.sort_by(|a, b| {
            adapter_order(&a.adapter)
                .cmp(&adapter_order(&b.adapter))
                .then(a.id.cmp(&b.id))
        });
        LightingSnapshot {
            devices,
            bridges: g.bridges.clone(),
            last_virpil_send: g.last_virpil_send.clone(),
        }
    }

    pub fn devices(&self) -> Vec<LightingDevice> {
        self.snapshot().devices
    }

    pub async fn apply(
        &self,
        device_id: &str,
        zone: Option<&str>,
        lease: RgbLease,
    ) -> Result<ActionOutcome, CoreError> {
        self.apply_lease(device_id, zone, lease, false).await
    }

    async fn apply_lease(
        &self,
        device_id: &str,
        zone: Option<&str>,
        lease: RgbLease,
        force: bool,
    ) -> Result<ActionOutcome, CoreError> {
        let plan = {
            let mut g = self.inner.lock().unwrap();
            let device_id = resolve_device_id(&g.devices, device_id).ok_or_else(|| {
                CoreError::msg(format!(
                    "unknown RGB device {device_id}. Known: {}",
                    known_device_ids(&g.devices)
                ))
            })?;
            // Lighting Studio preview holds a 10_000-priority `__preview__` lease.
            // A real workflow (priority 0) must drop it or HID never leaves the stick.
            if lease.workflow_id.as_deref() != Some("__preview__") {
                drop_preview_leases(&mut g);
            }
            {
                let dev = g
                    .devices
                    .get_mut(&device_id)
                    .ok_or_else(|| CoreError::msg(format!("unknown RGB device {device_id}")))?;
                if !dev.implemented {
                    return Ok(ActionOutcome {
                        action_id: "rgb.set".into(),
                        ok: false,
                        message: dev
                            .stub_reason
                            .clone()
                            .unwrap_or_else(|| "adapter not implemented".into()),
                        skipped: true,
                    });
                }
                insert_lease(&mut dev.stack, lease);
                recompute(dev);
            }
            if force {
                forget_last_sent(&mut g, &device_id, zone);
            }
            hardware_plan(&g, &device_id, zone, self.origin)
        };
        self.dispatch(plan, "rgb.set", &format!("RGB applied on {device_id}"))
            .await
    }

    pub async fn restore_workflow(&self, workflow_id: &str) -> Result<ActionOutcome, CoreError> {
        let plans = {
            let mut g = self.inner.lock().unwrap();
            // Studio preview (priority 10_000) must not sit on top of the restored stack.
            drop_preview_leases(&mut g);
            let ids: Vec<String> = g.devices.keys().cloned().collect();
            for id in &ids {
                if let Some(dev) = g.devices.get_mut(id) {
                    if !dev.implemented {
                        continue;
                    }
                    dev.stack.retain(|l| l.workflow_id.as_deref() != Some(workflow_id));
                    recompute(dev);
                }
            }
            // Same HID path as Lighting Studio "Restore idle": do not skip-identical on the old zone key.
            for id in &ids {
                forget_device_sends(&mut g, id);
            }
            ids.iter()
                .filter_map(|id| hardware_plan(&g, id, None, self.origin))
                .collect::<Vec<_>>()
        };
        let mut sent = 0usize;
        let mut last_err: Option<String> = None;
        for plan in plans {
            match self.dispatch(Some(plan), "rgb.restore", "restored").await {
                Ok(out) if out.ok && !out.skipped => sent += 1,
                Ok(out) if !out.ok => last_err = Some(out.message),
                Err(e) => last_err = Some(e.to_string()),
                _ => {}
            }
        }
        self.publish();
        let ok = last_err.is_none();
        let skipped = sent == 0 && ok;
        Ok(ActionOutcome {
            action_id: "rgb.restore".into(),
            ok,
            message: last_err
                .unwrap_or_else(|| format!("restored lighting after workflow {workflow_id} ({sent} devices)")),
            skipped,
        })
    }

    pub async fn preview(&self, device_id: &str, zone: Option<&str>, effect: AppliedEffect) -> Result<(), CoreError> {
        self.apply(
            device_id,
            zone,
            RgbLease {
                workflow_id: Some("__preview__".into()),
                priority: 10_000,
                effect,
            },
        )
        .await?;
        Ok(())
    }

    /// Lighting Studio debug: send a 38-byte VPC Feature report (default: Python red fill).
    pub async fn send_virpil_raw(&self, device_id: Option<&str>, hex: Option<&str>) -> VirpilSendTrace {
        let python = python_red_hex();
        let report = match hex.map(str::trim).filter(|s| !s.is_empty()) {
            Some(h) => match parse_report_hex(h) {
                Ok(r) => r,
                Err(e) => {
                    return VirpilSendTrace {
                        ok: false,
                        device_id: device_id.unwrap_or("").into(),
                        path: String::new(),
                        hex: h.to_string(),
                        bytes: 0,
                        python_red_hex: python,
                        matches_python_red: false,
                        error: Some(e.to_string()),
                    };
                }
            },
            None => pack_grip_all([255, 0, 0]),
        };
        let picked = {
            let g = self.inner.lock().unwrap();
            let chosen = if let Some(req) = device_id.map(str::trim).filter(|s| !s.is_empty()) {
                resolve_device_id(&g.devices, req)
            } else {
                g.devices.values().find(|d| d.adapter == "virpil").map(|d| d.id.clone())
            };
            match chosen {
                Some(id) => {
                    let dev = g.devices.get(&id);
                    match dev {
                        Some(d) if d.adapter == "virpil" => Ok((id, d.handle.clone())),
                        Some(d) => Err(format!(
                            "{} is adapter {} — pick virpil:3344:83e8, not the virtual keyboard",
                            d.id, d.adapter
                        )),
                        None => Err(format!("unknown RGB device {id}")),
                    }
                }
                None => Err(format!(
                    "no VIRPIL device. Lighting Studio → Save & discover. Known: {}",
                    known_device_ids(&g.devices)
                )),
            }
        };
        let (id, handle) = match picked {
            Ok(v) => v,
            Err(error) => {
                return VirpilSendTrace {
                    ok: false,
                    device_id: device_id.unwrap_or("").into(),
                    path: String::new(),
                    hex: report_hex(&report),
                    bytes: report.len(),
                    python_red_hex: python.clone(),
                    matches_python_red: report_hex(&report).eq_ignore_ascii_case(&python),
                    error: Some(error),
                };
            }
        };
        let Some(backend) = self.backends.iter().find(|b| b.adapter_id() == "virpil").cloned() else {
            return VirpilSendTrace {
                ok: false,
                device_id: id,
                path: String::new(),
                hex: report_hex(&report),
                bytes: report.len(),
                python_red_hex: python.clone(),
                matches_python_red: report_hex(&report).eq_ignore_ascii_case(&python),
                error: Some("VIRPIL adapter missing".into()),
            };
        };
        let send_res = backend.send_hid_report(&handle, &report).await;
        let mut trace = backend.last_hid_trace().unwrap_or_else(|| VirpilSendTrace {
            ok: send_res.is_ok(),
            device_id: id.clone(),
            path: String::new(),
            hex: report_hex(&report),
            bytes: report.len(),
            python_red_hex: python.clone(),
            matches_python_red: report_hex(&report).eq_ignore_ascii_case(&python),
            error: send_res.as_ref().err().map(|e| e.to_string()),
        });
        trace.device_id = id;
        if let Err(e) = send_res {
            trace.ok = false;
            if trace.error.is_none() {
                trace.error = Some(e.to_string());
            }
        }
        {
            let mut g = self.inner.lock().unwrap();
            g.last_virpil_send = Some(trace.clone());
        }
        self.publish();
        trace
    }

    pub async fn restore_idle(&self) {
        let plans = {
            let mut g = self.inner.lock().unwrap();
            for dev in g.devices.values_mut() {
                if !dev.implemented {
                    continue;
                }
                dev.stack.clear();
                recompute(dev);
            }
            let ids: Vec<String> = g.devices.keys().cloned().collect();
            ids.iter()
                .filter_map(|id| hardware_plan(&g, id, None, self.origin))
                .collect::<Vec<_>>()
        };
        for plan in plans {
            let _ = self.dispatch(Some(plan), "rgb.clear", "idle").await;
        }
        self.publish();
    }

    /// Software pulse/blink for adapters that only accept static LED colors (OpenRGB).
    pub async fn tick_effects(&self) {
        let plans = {
            let g = self.inner.lock().unwrap();
            let ids: Vec<String> = g
                .devices
                .values()
                .filter(|d| d.implemented && d.software_animation)
                .filter(|d| matches!(d.current.kind, EffectKind::Pulse | EffectKind::Blink))
                .map(|d| d.id.clone())
                .collect();
            ids.iter()
                .filter_map(|id| hardware_plan(&g, id, None, self.origin))
                .collect::<Vec<_>>()
        };
        for plan in plans {
            let _ = self.dispatch(Some(plan), "rgb.tick", "tick").await;
        }
    }

    async fn dispatch(
        &self,
        plan: Option<SendPlan>,
        action_id: &str,
        ok_message: &str,
    ) -> Result<ActionOutcome, CoreError> {
        let Some(plan) = plan else {
            self.publish();
            return Ok(ActionOutcome {
                action_id: action_id.into(),
                ok: true,
                message: format!("suppressed duplicate RGB command"),
                skipped: true,
            });
        };
        if plan.skip {
            self.publish();
            return Ok(ActionOutcome {
                action_id: action_id.into(),
                ok: true,
                message: format!("suppressed duplicate RGB command on {}", plan.device_id),
                skipped: true,
            });
        }
        let backend = self.backends.iter().find(|b| b.adapter_id() == plan.adapter).cloned();
        let Some(backend) = backend else {
            return Ok(ActionOutcome {
                action_id: action_id.into(),
                ok: false,
                message: format!("no lighting backend {}", plan.adapter),
                skipped: true,
            });
        };
        match backend
            .apply(&plan.handle, plan.zone.as_deref(), &plan.effect, plan.frame.color)
            .await
        {
            Ok(()) => {
                let mut g = self.inner.lock().unwrap();
                g.last_sent.insert(plan.key, plan.frame);
                if let Some(dev) = g.devices.get_mut(&plan.device_id) {
                    dev.connected = true;
                }
                let hid = capture_virpil_trace(&*backend, &plan.device_id);
                if let Some(t) = hid.clone() {
                    g.last_virpil_send = Some(t);
                }
                let extra = hid
                    .map(|t| format!(" | {} bytes {} via {}", t.bytes, t.hex, t.path))
                    .unwrap_or_default();
                drop(g);
                self.publish();
                Ok(ActionOutcome {
                    action_id: action_id.into(),
                    ok: true,
                    message: format!("{ok_message}{extra}"),
                    skipped: false,
                })
            }
            Err(e) => {
                let mut g = self.inner.lock().unwrap();
                if let Some(dev) = g.devices.get_mut(&plan.device_id) {
                    dev.connected = false;
                }
                if let Some(t) = capture_virpil_trace(&*backend, &plan.device_id) {
                    g.last_virpil_send = Some(t);
                }
                drop(g);
                self.publish();
                Ok(ActionOutcome {
                    action_id: action_id.into(),
                    ok: false,
                    message: e.to_string(),
                    skipped: false,
                })
            }
        }
    }

    fn publish(&self) {
        let devices = self
            .devices()
            .into_iter()
            .map(|d| serde_json::to_value(d).unwrap_or(serde_json::Value::Null))
            .collect();
        self.bus.publish(CoreEvent::Lighting { devices });
    }
}

struct SendPlan {
    skip: bool,
    key: String,
    device_id: String,
    adapter: String,
    handle: DeviceHandle,
    zone: Option<String>,
    effect: AppliedEffect,
    frame: RgbFrame,
}

fn hardware_plan(g: &EngineState, device_id: &str, zone: Option<&str>, origin: Instant) -> Option<SendPlan> {
    let dev = g.devices.get(device_id)?;
    if !dev.implemented || matches!(dev.handle, DeviceHandle::Stub) {
        return None;
    }
    if matches!(dev.handle, DeviceHandle::Virtual { .. }) {
        // Virtual devices have no hardware bus; still record last_sent so tests and
        // duplicate suppression share the same path. apply() on VirtualBackend is a no-op.
    }
    let t_ms = origin.elapsed().as_millis() as u64;
    let rgb = frame_rgb(&dev.current, t_ms, dev.software_animation);
    let frame = RgbFrame {
        color: rgb,
        brightness: brightness_u8(dev.current.brightness),
        kind: if dev.software_animation && matches!(dev.current.kind, EffectKind::Pulse | EffectKind::Blink) {
            EffectKind::Static
        } else {
            dev.current.kind
        },
        speed_ms: dev.current.speed_ms,
        zone: zone.map(|s| s.to_string()),
    };
    let key = match zone {
        Some(z) => format!("{device_id}#{z}"),
        None => device_id.to_string(),
    };
    let skip = g.last_sent.get(&key) == Some(&frame);
    Some(SendPlan {
        skip,
        key,
        device_id: device_id.into(),
        adapter: dev.adapter.clone(),
        handle: dev.handle.clone(),
        zone: zone.map(|s| s.to_string()),
        effect: dev.current.clone(),
        frame,
    })
}

fn merge_discovered(d: DiscoveredDevice, prev: Option<&LightingDevice>) -> LightingDevice {
    let (stack, current) = match prev {
        Some(p) => (p.stack.clone(), p.current.clone()),
        None => (Vec::new(), default_idle()),
    };
    LightingDevice {
        id: d.id,
        name: d.name,
        kind: d.kind,
        adapter: d.adapter,
        implemented: d.implemented,
        connected: d.connected,
        stub_reason: d.stub_reason,
        zones: d.zones,
        stack,
        current,
        hid_paths: match &d.handle {
            DeviceHandle::Virpil { paths, .. } => paths.clone(),
            _ => Vec::new(),
        },
        handle: d.handle,
        software_animation: d.software_animation,
    }
}

fn capture_virpil_trace(backend: &dyn LightingBackend, device_id: &str) -> Option<VirpilSendTrace> {
    let mut t = backend.last_hid_trace()?;
    t.device_id = device_id.to_string();
    Some(t)
}

fn adapter_order(adapter: &str) -> u8 {
    match adapter {
        "virtual" => 0,
        "openrgb" => 1,
        "wled" => 2,
        "virpil" => 3,
        _ => 9,
    }
}

fn default_idle() -> AppliedEffect {
    AppliedEffect {
        kind: EffectKind::Static,
        color: "#16324a".into(),
        brightness: 0.35,
        speed_ms: 900,
    }
}

fn insert_lease(stack: &mut Vec<RgbLease>, lease: RgbLease) {
    stack.retain(|l| l.workflow_id != lease.workflow_id || l.workflow_id.is_none());
    stack.push(lease);
    stack.sort_by_key(|l| l.priority);
}

fn drop_preview_leases(g: &mut EngineState) {
    for dev in g.devices.values_mut() {
        let n = dev.stack.len();
        dev.stack.retain(|l| l.workflow_id.as_deref() != Some("__preview__"));
        if dev.stack.len() != n {
            recompute(dev);
        }
    }
}

fn forget_last_sent(g: &mut EngineState, device_id: &str, zone: Option<&str>) {
    g.last_sent.remove(device_id);
    if let Some(z) = zone {
        g.last_sent.remove(&format!("{device_id}#{z}"));
    }
}

fn forget_device_sends(g: &mut EngineState, device_id: &str) {
    let prefix = format!("{device_id}#");
    g.last_sent.retain(|k, _| k != device_id && !k.starts_with(&prefix));
}

fn recompute(dev: &mut LightingDevice) {
    if let Some(top) = dev.stack.last() {
        dev.current = top.effect.clone();
    } else {
        dev.current = default_idle();
    }
}

fn parse_effect(name: &str) -> EffectKind {
    match name.trim().to_ascii_lowercase().as_str() {
        "static" | "solid" | "on" => EffectKind::Static,
        "blink" => EffectKind::Blink,
        "gradient" => EffectKind::Gradient,
        "off" => EffectKind::Off,
        "pulse" | "breathe" => EffectKind::Pulse,
        _ => EffectKind::Static,
    }
}

fn param_str<'a>(params: &'a serde_json::Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| {
        params
            .get(*k)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    })
}

fn param_f64(params: &serde_json::Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| {
        params.get(*k).and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_i64().map(|n| n as f64))
                .or_else(|| v.as_u64().map(|n| n as f64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        })
    })
}

fn channel_u8(v: &serde_json::Value) -> Option<u8> {
    if let Some(n) = v.as_u64() {
        return Some(n.min(255) as u8);
    }
    if let Some(n) = v.as_i64() {
        return Some(n.clamp(0, 255) as u8);
    }
    if let Some(n) = v.as_f64() {
        return Some(n.clamp(0.0, 255.0).round() as u8);
    }
    let s = v.as_str()?.trim().trim_start_matches('#');
    if s.len() == 2 {
        return u8::from_str_radix(s, 16).ok();
    }
    if s.len() == 1 {
        return u8::from_str_radix(s, 16).ok().map(|n| n * 17);
    }
    s.parse::<u16>().ok().map(|n| n.min(255) as u8)
}

/// Workflow `rgb.set` params (`deviceId` / `zone` / `color` / `effect`). Empty `deviceId` is resolved later.
#[derive(Debug, Clone, PartialEq)]
struct RgbSetParams {
    device_ids: Vec<String>,
    zone: Option<String>,
    color: String,
    kind: EffectKind,
    brightness: f32,
    speed_ms: u32,
}

fn parse_rgb_set_params(params: &serde_json::Value) -> RgbSetParams {
    let mut device_ids = Vec::new();
    for key in ["deviceId", "device_id", "device"] {
        match params.get(key) {
            Some(serde_json::Value::String(s)) if !s.trim().is_empty() => {
                device_ids.push(s.trim().to_string());
                break;
            }
            Some(serde_json::Value::Array(arr)) => {
                device_ids.extend(
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned),
                );
                break;
            }
            _ => {}
        }
    }
    let zone = param_str(params, &["zone", "zoneId", "zone_id"]).and_then(|z| {
        let z = z.trim();
        if z.is_empty() || z.eq_ignore_ascii_case("all") {
            None
        } else {
            Some(z.to_string())
        }
    });
    let zone = zone.or_else(|| {
        params.get("led").and_then(|v| {
            if let Some(n) = v.as_u64() {
                return Some(format!("led-{n}"));
            }
            let s = v.as_str()?.trim();
            if s.is_empty() {
                return None;
            }
            if s.chars().all(|c| c.is_ascii_digit()) {
                Some(format!("led-{s}"))
            } else {
                Some(s.to_string())
            }
        })
    });

    let color = param_str(params, &["color", "hex"])
        .map(|c| {
            if c.starts_with('#') {
                c.to_string()
            } else {
                format!("#{c}")
            }
        })
        .or_else(|| {
            let r = params.get("r").or_else(|| params.get("R")).and_then(channel_u8)?;
            let g = params.get("g").or_else(|| params.get("G")).and_then(channel_u8)?;
            let b = params.get("b").or_else(|| params.get("B")).and_then(channel_u8)?;
            Some(format!("#{r:02x}{g:02x}{b:02x}"))
        })
        .unwrap_or_else(|| "#ff2a2a".into());

    let kind = parse_effect(param_str(params, &["effect", "mode"]).unwrap_or("static"));
    let brightness = param_f64(params, &["brightness"]).unwrap_or(1.0) as f32;
    let speed_ms = param_f64(params, &["speedMs", "speed_ms"]).unwrap_or(700.0) as u32;
    RgbSetParams {
        device_ids,
        zone,
        color,
        kind,
        brightness,
        speed_ms,
    }
}

fn resolve_device_id(devices: &HashMap<String, LightingDevice>, requested: &str) -> Option<String> {
    if devices.contains_key(requested) {
        return Some(requested.to_string());
    }
    let lower = requested.to_ascii_lowercase();
    devices.keys().find(|k| k.to_ascii_lowercase() == lower).cloned()
}

fn fallback_device_ids(devices: &HashMap<String, LightingDevice>) -> Vec<String> {
    let mut virpil: Vec<String> = devices
        .values()
        .filter(|d| d.implemented && d.adapter == "virpil")
        .map(|d| d.id.clone())
        .collect();
    virpil.sort();
    if !virpil.is_empty() {
        return virpil;
    }
    let mut hw: Vec<String> = devices
        .values()
        .filter(|d| d.implemented && d.adapter != "virtual")
        .map(|d| d.id.clone())
        .collect();
    hw.sort();
    if !hw.is_empty() {
        return hw;
    }
    if devices.contains_key("keyboard") {
        vec!["keyboard".into()]
    } else {
        Vec::new()
    }
}

fn known_device_ids(devices: &HashMap<String, LightingDevice>) -> String {
    let mut ids: Vec<_> = devices.keys().cloned().collect();
    ids.sort();
    if ids.is_empty() {
        "(none — Lighting Studio → Save & discover)".into()
    } else {
        ids.join(", ")
    }
}

#[async_trait]
impl ActionExecutor for LightingEngine {
    fn action_ids(&self) -> Vec<String> {
        vec!["rgb.set".into(), "rgb.restore".into(), "rgb.clear".into()]
    }

    async fn execute(&self, spec: &ActionSpec, ctx: &ActionContext) -> Result<ActionOutcome, CoreError> {
        match spec.kind.as_str() {
            "rgb.set" => {
                let raw = if ctx.interpolated_params.is_object() {
                    &ctx.interpolated_params
                } else {
                    &spec.params
                };
                let mut parsed = parse_rgb_set_params(raw);
                if parsed.device_ids.is_empty() {
                    let g = self.inner.lock().unwrap();
                    parsed.device_ids = fallback_device_ids(&g.devices);
                }
                let mut last = ActionOutcome {
                    action_id: spec.id.clone(),
                    ok: false,
                    message: "rgb.set: no deviceId — pick a VIRPIL / OpenRGB / WLED device (not the virtual keyboard)"
                        .into(),
                    skipped: true,
                };
                let force = ctx.source == ExecSource::PlayerIntent;
                for requested in &parsed.device_ids {
                    let resolved = {
                        let g = self.inner.lock().unwrap();
                        resolve_device_id(&g.devices, requested).ok_or_else(|| {
                            format!(
                                "unknown RGB device {requested}. Known: {}. Lighting Studio → Save & discover, then pick that device in the form (hex is lowercase).",
                                known_device_ids(&g.devices)
                            )
                        })
                    };
                    let device_id = match resolved {
                        Ok(id) => id,
                        Err(message) => {
                            last = ActionOutcome {
                                action_id: spec.id.clone(),
                                ok: false,
                                message,
                                skipped: true,
                            };
                            continue;
                        }
                    };
                    last = match self
                        .apply_lease(
                            &device_id,
                            parsed.zone.as_deref(),
                            RgbLease {
                                workflow_id: Some(ctx.workflow_id.clone()),
                                priority: ctx.priority,
                                effect: AppliedEffect {
                                    kind: parsed.kind,
                                    color: parsed.color.clone(),
                                    brightness: parsed.brightness,
                                    speed_ms: parsed.speed_ms,
                                },
                            },
                            force,
                        )
                        .await
                    {
                        Ok(out) => out,
                        Err(e) => ActionOutcome {
                            action_id: spec.id.clone(),
                            ok: false,
                            message: e.to_string(),
                            skipped: false,
                        },
                    };
                }
                Ok(last)
            }
            "rgb.restore" | "rgb.clear" => self.restore_workflow(&ctx.workflow_id).await,
            _ => Ok(ActionOutcome {
                action_id: spec.id.clone(),
                ok: false,
                message: "unknown rgb action".into(),
                skipped: true,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::backend::{DiscoverOutcome, LightingConfig};
    use super::*;
    use starcore_core::actions::ExecSource;
    use starcore_sim::Simulator;

    struct FakeBackend {
        id: &'static str,
        devices: Mutex<Vec<DiscoveredDevice>>,
        sent: Mutex<Vec<([u8; 3], String)>>,
    }

    impl FakeBackend {
        fn openrgb_like() -> Arc<Self> {
            Arc::new(Self {
                id: "openrgb",
                devices: Mutex::new(vec![DiscoveredDevice {
                    id: "openrgb:0".into(),
                    name: "Fake Keyboard".into(),
                    kind: "keyboard".into(),
                    adapter: "openrgb".into(),
                    implemented: true,
                    connected: true,
                    stub_reason: None,
                    software_animation: true,
                    zones: vec![
                        ZoneInfo {
                            id: "keys".into(),
                            name: "Keys".into(),
                            led_count: 12,
                        },
                        ZoneInfo {
                            id: "logo".into(),
                            name: "Logo".into(),
                            led_count: 1,
                        },
                    ],
                    handle: DeviceHandle::OpenRgb {
                        dev_id: 0,
                        led_count: 13,
                        zones: vec![],
                    },
                }]),
                sent: Mutex::new(Vec::new()),
            })
        }

        fn wled_like() -> Arc<Self> {
            Arc::new(Self {
                id: "wled",
                devices: Mutex::new(vec![DiscoveredDevice {
                    id: "wled:127.0.0.1:80".into(),
                    name: "Fake Strip".into(),
                    kind: "led_strip".into(),
                    adapter: "wled".into(),
                    implemented: true,
                    connected: true,
                    stub_reason: None,
                    software_animation: false,
                    zones: vec![ZoneInfo {
                        id: "seg-0".into(),
                        name: "Segment 0".into(),
                        led_count: 30,
                    }],
                    handle: DeviceHandle::Wled {
                        endpoint: "127.0.0.1:80".into(),
                        segments: vec![0],
                    },
                }]),
                sent: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl LightingBackend for FakeBackend {
        fn adapter_id(&self) -> &'static str {
            self.id
        }
        async fn discover(&self) -> DiscoverOutcome {
            let devices = self.devices.lock().unwrap().clone();
            DiscoverOutcome {
                bridges: vec![BridgeStatus {
                    id: self.id.into(),
                    name: self.id.into(),
                    adapter: self.id.into(),
                    host: "fake".into(),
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
            frame_rgb: [u8; 3],
        ) -> Result<(), CoreError> {
            self.sent.lock().unwrap().push((frame_rgb, self.id.into()));
            Ok(())
        }
    }

    async fn harness() -> (LightingEngine, Arc<FakeBackend>, Arc<FakeBackend>) {
        let openrgb = FakeBackend::openrgb_like();
        let wled = FakeBackend::wled_like();
        let virpil = super::virpil::VirpilBackend::with_hid(super::virpil::FakeVirpilHid::alpha_stick());
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![
                Arc::new(VirtualBackend) as Arc<dyn LightingBackend>,
                openrgb.clone(),
                wled.clone(),
                Arc::new(virpil) as Arc<dyn LightingBackend>,
                Arc::new(StubBackend::windows_dynamic_lighting()),
            ],
        );
        engine.discover().await;
        (engine, openrgb, wled)
    }

    fn lease(wf: &str, prio: i32, color: &str) -> RgbLease {
        RgbLease {
            workflow_id: Some(wf.into()),
            priority: prio,
            effect: AppliedEffect {
                kind: EffectKind::Static,
                color: color.into(),
                brightness: 1.0,
                speed_ms: 700,
            },
        }
    }

    #[tokio::test]
    async fn virtual_devices_remain_after_discover() {
        let (engine, _, _) = harness().await;
        let snap = engine.snapshot();
        let ids: Vec<_> = snap.devices.iter().map(|d| d.id.as_str()).collect();
        assert!(ids.contains(&"keyboard"));
        assert!(ids.contains(&"openrgb:0"));
        assert!(ids.contains(&"wled:127.0.0.1:80"));
        assert!(ids.contains(&"virpil:3344:83e8"));
        assert!(ids.contains(&"windows-dynamic-lighting"));
        let virpil = snap.devices.iter().find(|d| d.id == "virpil:3344:83e8").unwrap();
        assert!(virpil.implemented);
        assert_eq!(virpil.kind, "hotas");
        let wdl = snap
            .devices
            .iter()
            .find(|d| d.id == "windows-dynamic-lighting")
            .unwrap();
        assert!(!wdl.implemented);
        let kb = snap.devices.iter().find(|d| d.id == "openrgb:0").unwrap();
        assert_eq!(kb.zones.len(), 2);
        assert_eq!(kb.zones[1].id, "logo");
    }

    #[tokio::test]
    async fn priority_then_restore_previous() {
        let (engine, openrgb, _) = harness().await;
        engine
            .apply("openrgb:0", None, lease("low", 10, "#00ff00"))
            .await
            .unwrap();
        engine
            .apply("openrgb:0", None, lease("high", 90, "#ff0000"))
            .await
            .unwrap();
        let cur = engine
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == "openrgb:0")
            .unwrap()
            .current;
        assert_eq!(cur.color, "#ff0000");
        engine.restore_workflow("high").await.unwrap();
        let cur = engine
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == "openrgb:0")
            .unwrap()
            .current;
        assert_eq!(cur.color, "#00ff00");
        let colors: Vec<_> = openrgb.sent.lock().unwrap().iter().map(|c| c.0).collect();
        assert_eq!(colors, vec![[0, 255, 0], [255, 0, 0], [0, 255, 0]]);
    }

    #[tokio::test]
    async fn skips_identical_rgb_commands() {
        let (engine, openrgb, _) = harness().await;
        let a = engine
            .apply("openrgb:0", None, lease("wf", 50, "#112233"))
            .await
            .unwrap();
        let b = engine
            .apply("openrgb:0", None, lease("wf", 50, "#112233"))
            .await
            .unwrap();
        assert!(!a.skipped);
        assert!(b.skipped);
        assert_eq!(openrgb.sent.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn stub_devices_do_not_send() {
        let (engine, openrgb, wled) = harness().await;
        let out = engine
            .apply("windows-dynamic-lighting", None, lease("wf", 1, "#ff0000"))
            .await
            .unwrap();
        assert!(out.skipped);
        assert!(!out.ok);
        assert!(openrgb.sent.lock().unwrap().is_empty());
        assert!(wled.sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn virpil_alpha_is_implemented_and_sends() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![
                Arc::new(VirtualBackend) as Arc<dyn LightingBackend>,
                Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>,
            ],
        );
        engine.discover().await;
        let out = engine
            .apply("virpil:3344:83e8", Some("grip"), lease("wf", 40, "#ff0000"))
            .await
            .unwrap();
        assert!(out.ok);
        assert!(!out.skipped);
        let sent = hid.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].0.to_ascii_uppercase().contains("MI_01"));
        assert_eq!(sent[0].1[1], 0x67);
        assert_eq!(sent[0].1[2], 0x00);
        assert!(sent[0].1[5..=36].iter().all(|&b| b == 0x83));
    }

    #[tokio::test]
    async fn workflow_action_targets_device() {
        let (engine, _, wled) = harness().await;
        let sim = Simulator::new();
        let spec = ActionSpec {
            id: "a".into(),
            kind: "rgb.set".into(),
            params: serde_json::json!({
                "deviceId": "wled:127.0.0.1:80",
                "effect": "static",
                "color": "#00ff88",
                "brightness": 1.0
            }),
        };
        let ctx = ActionContext {
            workflow_id: "fuel".into(),
            workflow_name: "fuel".into(),
            priority: 40,
            snapshot: sim.snapshot(),
            source: ExecSource::Automatic,
            interpolated_params: spec.params.clone(),
        };
        engine.execute(&spec, &ctx).await.unwrap();
        let sent = wled.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].0, [0, 255, 136]);
    }

    #[test]
    fn rgb_set_params_accept_ui_aliases() {
        let p = parse_rgb_set_params(&serde_json::json!({
            "deviceId": "virpil:3344:83e8",
            "zone": "grip",
            "color": "#FF0000",
            "effect": "static"
        }));
        assert_eq!(p.device_ids, vec!["virpil:3344:83e8"]);
        assert_eq!(p.zone.as_deref(), Some("grip"));
        assert_eq!(p.color, "#FF0000");
        assert_eq!(p.kind, EffectKind::Static);

        let aliased = parse_rgb_set_params(&serde_json::json!({
            "device": "virpil:3344:83E8",
            "led": 1,
            "r": "FF",
            "g": 0,
            "b": 0
        }));
        assert_eq!(aliased.device_ids, vec!["virpil:3344:83E8"]);
        assert_eq!(aliased.zone.as_deref(), Some("led-1"));
        assert_eq!(aliased.color, "#ff0000");
        assert_eq!(aliased.kind, EffectKind::Static);

        let omitted_effect = parse_rgb_set_params(&serde_json::json!({
            "deviceId": "virpil:3344:83e8",
            "color": "#ff0000"
        }));
        assert_eq!(omitted_effect.kind, EffectKind::Static);
        assert_eq!(omitted_effect.zone, None);

        let empty = parse_rgb_set_params(&serde_json::json!({ "color": "#ff0000" }));
        assert!(empty.device_ids.is_empty());
    }

    #[tokio::test]
    async fn rgb_set_device_alias_and_case_hits_virpil() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>],
        );
        engine.discover().await;
        let spec = ActionSpec {
            id: "a".into(),
            kind: "rgb.set".into(),
            params: serde_json::json!({
                "device": "virpil:3344:83E8",
                "zone": "grip",
                "color": "#FF0000"
            }),
        };
        let ctx = ActionContext {
            workflow_id: "red".into(),
            workflow_name: "red".into(),
            priority: 50,
            snapshot: Simulator::new().snapshot(),
            source: ExecSource::PlayerIntent,
            interpolated_params: spec.params.clone(),
        };
        let out = engine.execute(&spec, &ctx).await.unwrap();
        assert!(out.ok, "{}", out.message);
        let sent = hid.sent.lock().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].1[1], 0x67);
        assert!(sent[0].1[5..=36].iter().all(|&b| b == 0x83));
    }

    fn rgb_ctx(wf: &str, spec: &ActionSpec, prio: i32, source: ExecSource) -> ActionContext {
        ActionContext {
            workflow_id: wf.into(),
            workflow_name: wf.into(),
            priority: prio,
            snapshot: Simulator::new().snapshot(),
            source,
            interpolated_params: spec.params.clone(),
        }
    }

    #[tokio::test]
    async fn empty_device_id_targets_virpil_not_keyboard() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![
                Arc::new(VirtualBackend) as Arc<dyn LightingBackend>,
                Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>,
            ],
        );
        engine.discover().await;
        let spec = ActionSpec {
            id: "a".into(),
            kind: "rgb.set".into(),
            params: serde_json::json!({
                "color": "#ff0000",
                "effect": "static",
                "brightness": 1
            }),
        };
        let out = engine
            .execute(&spec, &rgb_ctx("red", &spec, 0, ExecSource::PlayerIntent))
            .await
            .unwrap();
        assert!(out.ok, "{}", out.message);
        assert!(out.message.contains("virpil:3344:83e8") || !out.skipped);
        let sent = hid.sent.lock().unwrap();
        assert_eq!(sent.len(), 1, "must HID-send VIRPIL, not the virtual keyboard");
        assert!(sent[0].1[5..=36].iter().all(|&b| b == 0x83));
        let kb = engine
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == "keyboard")
            .unwrap();
        assert_ne!(kb.current.color.to_ascii_lowercase(), "#ff0000");
    }

    #[tokio::test]
    async fn workflow_rgb_set_overrides_preview_lease() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>],
        );
        engine.discover().await;
        engine
            .preview(
                "virpil:3344:83e8",
                Some("grip"),
                AppliedEffect {
                    kind: EffectKind::Static,
                    color: "#00ffff".into(),
                    brightness: 1.0,
                    speed_ms: 700,
                },
            )
            .await
            .unwrap();
        assert_eq!(hid.sent.lock().unwrap().len(), 1);
        let spec = ActionSpec {
            id: "a".into(),
            kind: "rgb.set".into(),
            params: serde_json::json!({
                "deviceId": "virpil:3344:83e8",
                "zone": "grip",
                "color": "#ff0000",
                "effect": "static",
                "brightness": 1
            }),
        };
        let out = engine
            .execute(&spec, &rgb_ctx("wf", &spec, 0, ExecSource::PlayerIntent))
            .await
            .unwrap();
        assert!(out.ok, "{}", out.message);
        assert!(!out.skipped, "{}", out.message);
        let sent = hid.sent.lock().unwrap();
        assert!(sent.len() >= 2, "preview then workflow must both send");
        let last = &sent[sent.len() - 1].1;
        assert_eq!(last[1], 0x67);
        assert!(
            last[5..=36].iter().all(|&b| b == 0x83),
            "workflow red after preview cyan"
        );
        let stack = engine
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == "virpil:3344:83e8")
            .unwrap()
            .stack;
        assert!(stack.iter().all(|l| l.workflow_id.as_deref() != Some("__preview__")));
        assert_eq!(stack.last().unwrap().workflow_id.as_deref(), Some("wf"));
    }

    #[tokio::test]
    async fn restore_drops_preview_and_sends_previous() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>],
        );
        engine.discover().await;
        engine
            .apply("virpil:3344:83e8", Some("grip"), lease("low", 10, "#00ff00"))
            .await
            .unwrap();
        engine
            .apply("virpil:3344:83e8", Some("grip"), lease("high", 90, "#ff0000"))
            .await
            .unwrap();
        engine
            .preview(
                "virpil:3344:83e8",
                Some("grip"),
                AppliedEffect {
                    kind: EffectKind::Static,
                    color: "#00ffff".into(),
                    brightness: 1.0,
                    speed_ms: 700,
                },
            )
            .await
            .unwrap();
        let before = hid.sent.lock().unwrap().len();
        let out = engine.restore_workflow("high").await.unwrap();
        assert!(out.ok, "{}", out.message);
        let snap = engine
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == "virpil:3344:83e8")
            .unwrap();
        assert_eq!(snap.current.color, "#00ff00");
        assert!(snap
            .stack
            .iter()
            .all(|l| l.workflow_id.as_deref() != Some("__preview__")));
        assert!(snap.stack.iter().all(|l| l.workflow_id.as_deref() != Some("high")));
        let sent = hid.sent.lock().unwrap();
        assert!(sent.len() > before, "restore must HID-send even if preview was on top");
        let last = &sent[sent.len() - 1].1;
        assert!(
            !last[5..=36].iter().all(|&b| b == 0x83),
            "must not leave workflow/preview red on the stick"
        );
    }

    #[tokio::test]
    async fn restore_after_rgb_set_sends_idle_like_studio() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>],
        );
        engine.discover().await;
        let spec = ActionSpec {
            id: "a".into(),
            kind: "rgb.set".into(),
            params: serde_json::json!({
                "deviceId": "virpil:3344:83e8",
                "zone": "grip",
                "color": "#ff0000",
                "effect": "static",
                "brightness": 1
            }),
        };
        engine
            .execute(&spec, &rgb_ctx("wf", &spec, 0, ExecSource::PlayerIntent))
            .await
            .unwrap();
        engine.restore_workflow("wf").await.unwrap();
        let snap = engine
            .snapshot()
            .devices
            .into_iter()
            .find(|d| d.id == "virpil:3344:83e8")
            .unwrap();
        assert_eq!(snap.current.color, "#16324a");
        assert!(snap.stack.is_empty());
        let last = hid.sent.lock().unwrap().last().cloned().unwrap();
        assert!(
            !last.1[5..=36].iter().all(|&b| b == 0x83),
            "idle after restore, not workflow red"
        );
    }

    #[tokio::test]
    async fn rgb_set_unknown_device_lists_known_ids() {
        let (engine, _, _) = harness().await;
        let spec = ActionSpec {
            id: "a".into(),
            kind: "rgb.set".into(),
            params: serde_json::json!({
                "deviceId": "virpil:3344:dead",
                "zone": "grip",
                "color": "#ff0000",
                "effect": "static"
            }),
        };
        let ctx = ActionContext {
            workflow_id: "red".into(),
            workflow_name: "red".into(),
            priority: 50,
            snapshot: Simulator::new().snapshot(),
            source: ExecSource::Automatic,
            interpolated_params: spec.params.clone(),
        };
        let out = engine.execute(&spec, &ctx).await.unwrap();
        assert!(!out.ok);
        assert!(out.message.contains("unknown RGB device"));
        assert!(out.message.contains("virpil:3344:83e8") || out.message.contains("Known"));
    }

    #[tokio::test]
    async fn virpil_raw_defaults_to_python_red_on_mi01() {
        let hid = super::virpil::FakeVirpilHid::alpha_stick();
        let engine = LightingEngine::with_backends(
            EventBus::new(),
            vec![Arc::new(super::virpil::VirpilBackend::with_hid(hid.clone())) as Arc<dyn LightingBackend>],
        );
        engine.discover().await;
        let trace = engine.send_virpil_raw(None, None).await;
        assert!(trace.ok, "{}", trace.error.unwrap_or_default());
        assert!(trace.path.to_ascii_uppercase().contains("MI_01"));
        assert_eq!(trace.hex, python_red_hex());
        assert!(trace.matches_python_red);
        assert_eq!(trace.bytes, 38);
        let snap = engine.snapshot();
        assert_eq!(
            snap.last_virpil_send.as_ref().map(|t| t.hex.clone()),
            Some(python_red_hex())
        );
        assert!(!snap.devices[0].hid_paths.is_empty());
    }

    #[tokio::test]
    async fn virpil_raw_rejects_virtual_keyboard() {
        let (engine, _, _) = harness().await;
        let trace = engine.send_virpil_raw(Some("keyboard"), None).await;
        assert!(!trace.ok);
        assert!(trace.error.as_ref().unwrap().contains("virtual keyboard"));
    }

    #[test]
    fn lighting_config_parses_hosts() {
        let v = serde_json::json!({
            "openRgbHost": "10.0.0.5:6742",
            "wledHosts": "192.168.1.10\nhttp://192.168.1.11:80"
        });
        let cfg = LightingConfig::from_json(&v);
        assert_eq!(cfg.openrgb_host, "10.0.0.5:6742");
        assert_eq!(cfg.wled_hosts.len(), 2);
    }
}

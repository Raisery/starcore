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
use starcore_core::actions::{ActionContext, ActionExecutor, ActionOutcome, ActionSpec};
use starcore_core::error::CoreError;
use starcore_core::events::{CoreEvent, EventBus};

pub use backend::{BridgeStatus, LightingConfig};
use backend::{DeviceHandle, DiscoveredDevice, LightingBackend, RgbFrame};
use color::{brightness_u8, frame_rgb};
use openrgb::OpenRgbBackend;
use stub::StubBackend;
use virpil::VirpilBackend;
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
        let plan = {
            let mut g = self.inner.lock().unwrap();
            {
                let dev = g
                    .devices
                    .get_mut(device_id)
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
            hardware_plan(&g, device_id, zone, self.origin)
        };
        self.dispatch(plan, "rgb.set", &format!("RGB applied on {device_id}"))
            .await
    }

    pub async fn restore_workflow(&self, workflow_id: &str) -> Result<ActionOutcome, CoreError> {
        let plans = {
            let mut g = self.inner.lock().unwrap();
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
            ids.iter()
                .filter_map(|id| hardware_plan(&g, id, None, self.origin))
                .collect::<Vec<_>>()
        };
        for plan in plans {
            let _ = self.dispatch(Some(plan), "rgb.restore", "restored").await;
        }
        self.publish();
        Ok(ActionOutcome {
            action_id: "rgb.restore".into(),
            ok: true,
            message: format!("restored lighting after workflow {workflow_id}"),
            skipped: false,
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
                drop(g);
                self.publish();
                Ok(ActionOutcome {
                    action_id: action_id.into(),
                    ok: true,
                    message: ok_message.into(),
                    skipped: false,
                })
            }
            Err(e) => {
                let mut g = self.inner.lock().unwrap();
                if let Some(dev) = g.devices.get_mut(&plan.device_id) {
                    dev.connected = false;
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
        handle: d.handle,
        software_animation: d.software_animation,
    }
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

fn recompute(dev: &mut LightingDevice) {
    if let Some(top) = dev.stack.last() {
        dev.current = top.effect.clone();
    } else {
        dev.current = default_idle();
    }
}

fn parse_effect(name: &str) -> EffectKind {
    match name {
        "static" => EffectKind::Static,
        "blink" => EffectKind::Blink,
        "gradient" => EffectKind::Gradient,
        "off" => EffectKind::Off,
        _ => EffectKind::Pulse,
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
                let device_id = spec
                    .params
                    .get("deviceId")
                    .and_then(|v| v.as_str())
                    .unwrap_or("keyboard");
                let zone = spec.params.get("zone").and_then(|v| v.as_str());
                let color = spec
                    .params
                    .get("color")
                    .and_then(|v| v.as_str())
                    .unwrap_or("#ff2a2a")
                    .to_string();
                let kind = parse_effect(spec.params.get("effect").and_then(|v| v.as_str()).unwrap_or("pulse"));
                let brightness = spec.params.get("brightness").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let speed_ms = spec.params.get("speedMs").and_then(|v| v.as_u64()).unwrap_or(700) as u32;
                self.apply(
                    device_id,
                    zone,
                    RgbLease {
                        workflow_id: Some(ctx.workflow_id.clone()),
                        priority: ctx.priority,
                        effect: AppliedEffect {
                            kind,
                            color,
                            brightness,
                            speed_ms,
                        },
                    },
                )
                .await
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

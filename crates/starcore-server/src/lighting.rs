use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use starcore_core::actions::{ActionContext, ActionExecutor, ActionOutcome, ActionSpec};
use starcore_core::error::CoreError;
use starcore_core::events::{CoreEvent, EventBus};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualDevice {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub implemented: bool,
    pub stub_reason: Option<String>,
    pub zones: Vec<String>,
    pub stack: Vec<RgbLease>,
    pub current: AppliedEffect,
}

pub struct VirtualRgb {
    devices: Mutex<HashMap<String, VirtualDevice>>,
    bus: EventBus,
}

impl VirtualRgb {
    pub fn new(bus: EventBus) -> Self {
        let mut devices = HashMap::new();
        for (id, name, kind) in [
            ("keyboard", "Virtual Keyboard", "keyboard"),
            ("mouse", "Virtual Mouse", "mouse"),
            ("hotas", "Virtual HOTAS", "hotas"),
            ("led-strip", "Virtual LED Strip", "led_strip"),
        ] {
            devices.insert(
                id.into(),
                VirtualDevice {
                    id: id.into(),
                    name: name.into(),
                    kind: kind.into(),
                    implemented: true,
                    stub_reason: None,
                    zones: vec!["main".into()],
                    stack: Vec::new(),
                    current: default_idle(),
                },
            );
        }
        // Hardware integrations: visible stubs, not faked.
        for (id, name, kind, reason) in [
            (
                "openrgb",
                "OpenRGB",
                "bridge",
                "OpenRGB adapter is not implemented",
            ),
            (
                "wled",
                "WLED",
                "led_strip",
                "WLED adapter is not implemented",
            ),
            (
                "virpil",
                "VIRPIL (Constellation Alpha Prime)",
                "hotas",
                "VIRPIL vendor SDK adapter is not implemented",
            ),
        ] {
            devices.insert(
                id.into(),
                VirtualDevice {
                    id: id.into(),
                    name: name.into(),
                    kind: kind.into(),
                    implemented: false,
                    stub_reason: Some(reason.into()),
                    zones: vec![],
                    stack: Vec::new(),
                    current: default_idle(),
                },
            );
        }
        Self {
            devices: Mutex::new(devices),
            bus,
        }
    }

    pub fn snapshot(&self) -> Vec<VirtualDevice> {
        let mut list: Vec<_> = self.devices.lock().unwrap().values().cloned().collect();
        list.sort_by(|a, b| a.id.cmp(&b.id));
        list
    }

    pub fn apply(
        &self,
        device_id: &str,
        lease: RgbLease,
    ) -> Result<ActionOutcome, CoreError> {
        let mut map = self.devices.lock().unwrap();
        let dev = map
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
        if let Some(pos) = lease
            .workflow_id
            .as_ref()
            .and_then(|id| dev.stack.iter().position(|l| l.workflow_id.as_deref() == Some(id)))
        {
            dev.stack.remove(pos);
        }
        let duplicate = dev.current == lease.effect
            && dev
                .stack
                .last()
                .map(|l| l.priority >= lease.priority)
                .unwrap_or(false);
        if duplicate {
            return Ok(ActionOutcome {
                action_id: "rgb.set".into(),
                ok: true,
                message: format!("suppressed duplicate RGB command on {device_id}"),
                skipped: true,
            });
        }
        insert_lease(&mut dev.stack, lease);
        recompute(dev);
        drop(map);
        self.publish();
        Ok(ActionOutcome {
            action_id: "rgb.set".into(),
            ok: true,
            message: format!("RGB applied on {device_id}"),
            skipped: false,
        })
    }

    pub fn restore_workflow(&self, workflow_id: &str) -> Result<ActionOutcome, CoreError> {
        let mut map = self.devices.lock().unwrap();
        for dev in map.values_mut() {
            if !dev.implemented {
                continue;
            }
            let before = dev.current.clone();
            dev.stack.retain(|l| l.workflow_id.as_deref() != Some(workflow_id));
            recompute(dev);
            let _ = before;
        }
        drop(map);
        self.publish();
        Ok(ActionOutcome {
            action_id: "rgb.restore".into(),
            ok: true,
            message: format!("restored lighting after workflow {workflow_id}"),
            skipped: false,
        })
    }

    pub fn preview(&self, device_id: &str, effect: AppliedEffect) -> Result<(), CoreError> {
        self.apply(
            device_id,
            RgbLease {
                workflow_id: Some("__preview__".into()),
                priority: 10_000,
                effect,
            },
        )?;
        Ok(())
    }

    pub fn clear_preview(&self) {
        let _ = self.restore_workflow("__preview__");
    }

    /// Drop every lease (preview and workflow) and return to idle colors.
    pub fn restore_idle(&self) {
        let mut map = self.devices.lock().unwrap();
        for dev in map.values_mut() {
            if !dev.implemented {
                continue;
            }
            dev.stack.clear();
            recompute(dev);
        }
        drop(map);
        self.publish();
    }

    fn publish(&self) {
        let devices = self
            .snapshot()
            .into_iter()
            .map(|d| serde_json::to_value(d).unwrap_or(serde_json::Value::Null))
            .collect();
        self.bus.publish(CoreEvent::Lighting { devices });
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

fn recompute(dev: &mut VirtualDevice) {
    if let Some(top) = dev.stack.last() {
        dev.current = top.effect.clone();
    } else {
        dev.current = default_idle();
    }
}

#[async_trait]
impl ActionExecutor for VirtualRgb {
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
                let color = spec
                    .params
                    .get("color")
                    .and_then(|v| v.as_str())
                    .unwrap_or("#ff2a2a")
                    .to_string();
                let kind = match spec.params.get("effect").and_then(|v| v.as_str()).unwrap_or("pulse") {
                    "static" => EffectKind::Static,
                    "blink" => EffectKind::Blink,
                    "gradient" => EffectKind::Gradient,
                    _ => EffectKind::Pulse,
                };
                let brightness = spec
                    .params
                    .get("brightness")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32;
                let speed_ms = spec
                    .params
                    .get("speedMs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(700) as u32;
                self.apply(
                    device_id,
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
            }
            "rgb.restore" | "rgb.clear" => self.restore_workflow(&ctx.workflow_id),
            _ => Ok(ActionOutcome {
                action_id: spec.id.clone(),
                ok: false,
                message: "unknown rgb action".into(),
                skipped: true,
            }),
        }
    }
}

//! Normalized telemetry model.
//!
//! Field paths follow the official Star Citizen Telemetry API 5.0.4
//! (`sc.game.telemetry.v1`) message tree starting at `TelemetryStreamResponse`.
//! The simulator fills a documented subset. The official SDK adapter is not
//! implemented — do not invent additional game fields.

use crate::error::CoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TelemetrySource {
    Simulator,
    OfficialSdk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    Number(f64),
    Bool(bool),
    String(String),
    Null,
}

impl FieldValue {
    pub fn as_number(&self) -> Option<f64> {
        match self {
            FieldValue::Number(n) => Some(*n),
            FieldValue::Bool(true) => Some(1.0),
            FieldValue::Bool(false) => Some(0.0),
            FieldValue::String(s) => s.parse().ok(),
            FieldValue::Null => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            FieldValue::Bool(b) => Some(*b),
            FieldValue::Number(n) => Some(*n != 0.0),
            FieldValue::String(s) if s.eq_ignore_ascii_case("true") => Some(true),
            FieldValue::String(s) if s.eq_ignore_ascii_case("false") => Some(false),
            _ => None,
        }
    }

    pub fn display(&self) -> String {
        match self {
            FieldValue::Number(n) => {
                if n.fract() == 0.0 && n.abs() < 1e12 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n:.4}").trim_end_matches('0').trim_end_matches('.').to_string()
                }
            }
            FieldValue::Bool(b) => b.to_string(),
            FieldValue::String(s) => s.clone(),
            FieldValue::Null => "null".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    Number,
    Bool,
    String,
    Enum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FieldDescriptor {
    /// Official protobuf field path from `TelemetryStreamResponse`.
    pub path: String,
    pub ty: FieldType,
    pub unit: Option<String>,
    pub description: String,
    /// True when the simulator can write this field.
    pub simulated: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryMeta {
    pub source: TelemetrySource,
    pub connected: bool,
    pub simulated: bool,
    pub stale: bool,
    pub adapter_status: String,
}

/// Official-shaped telemetry frame plus StarCore metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub meta: TelemetryMeta,
    pub header: FrameHeader,
    pub game: GameFrame,
    pub vehicle: Option<VehicleFrame>,
    pub actor: Option<ActorFrame>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameHeader {
    pub sequence: u64,
    pub game_time_unix_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameFrame {
    /// Official `GameState` enum name, e.g. `GAME_STATE_IN_GAME`.
    pub state: String,
    pub menu_open: bool,
    pub game_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFrame {
    pub state: VehicleState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleState {
    pub name: String,
    pub class_name: String,
    pub manufacturer: String,
    /// Official `VehicleType` enum name.
    #[serde(rename = "type")]
    pub vehicle_type: String,
    pub lights_enabled: bool,
    pub health: Option<f64>,
    pub shields: Option<VehicleShields>,
    pub flight: Option<VehicleFlight>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleShields {
    pub level: f64,
    pub faces: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFlight {
    pub state: VehicleFlightState,
    pub settings: VehicleFlightSettings,
    pub instruments: VehicleFlightInstruments,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFlightState {
    pub is_landed: bool,
    /// Official `VehicleComponentDeploymentState` enum name.
    pub gear: Option<String>,
    pub vtol: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFlightSettings {
    pub ifcs_coupled: Availability,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Availability {
    pub enabled: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFlightInstruments {
    pub speed: f64,
    pub hydrogen_fuel: f64,
    pub quantum_fuel: Option<f64>,
    pub altitude: Option<f64>,
    pub radar_altitude: f64,
    pub vertical_speed_indicator: f64,
    pub atmospheric_density: f64,
    pub heading: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorFrame {
    pub vitals: ActorVitals,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorVitals {
    pub health: Gauge,
    pub oxygen: Gauge,
    pub hunger: Gauge,
    pub thirst: Gauge,
    pub body_temperature: Gauge,
    pub heart_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gauge {
    pub current: f64,
    pub max: f64,
}

/// Patch keys are official field paths. Unknown paths are rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TelemetryPatch {
    pub fields: BTreeMap<String, Value>,
}

#[async_trait]
pub trait TelemetryAdapter: Send + Sync {
    fn source(&self) -> TelemetrySource;
    fn status(&self) -> String;
    async fn connect(&self) -> Result<(), CoreError>;
    async fn disconnect(&self) -> Result<(), CoreError>;
    fn snapshot(&self) -> TelemetrySnapshot;
    /// Simulator-only. Official SDK adapter must return `NotImplemented`.
    async fn apply_sim_patch(&self, patch: TelemetryPatch) -> Result<TelemetrySnapshot, CoreError>;
}

impl TelemetrySnapshot {
    pub fn get_field(&self, path: &str) -> Option<FieldValue> {
        let root = serde_json::to_value(self).ok()?;
        let mut cur = &root;
        for part in path.split('.') {
            cur = match cur {
                Value::Object(map) => map.get(part)?,
                Value::Array(arr) => {
                    let idx: usize = part.parse().ok()?;
                    arr.get(idx)?
                }
                _ => return None,
            };
        }
        json_to_field(cur)
    }

    pub fn flattened(&self) -> BTreeMap<String, FieldValue> {
        let mut out = BTreeMap::new();
        if let Ok(Value::Object(map)) = serde_json::to_value(self) {
            flatten_json("", &Value::Object(map), &mut out);
        }
        // Metadata is StarCore, not SDK — keep it out of workflow field paths
        // except the documented `meta.*` keys for connection state.
        out
    }
}

fn json_to_field(v: &Value) -> Option<FieldValue> {
    match v {
        Value::Null => Some(FieldValue::Null),
        Value::Bool(b) => Some(FieldValue::Bool(*b)),
        Value::Number(n) => n.as_f64().map(FieldValue::Number),
        Value::String(s) => Some(FieldValue::String(s.clone())),
        Value::Array(_) | Value::Object(_) => Some(FieldValue::String(v.to_string())),
    }
}

fn flatten_json(prefix: &str, value: &Value, out: &mut BTreeMap<String, FieldValue>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten_json(&path, v, out);
            }
        }
        Value::Array(arr) => {
            for (i, v) in arr.iter().enumerate() {
                let path = format!("{prefix}.{i}");
                flatten_json(&path, v, out);
            }
        }
        other => {
            if let Some(fv) = json_to_field(other) {
                out.insert(prefix.to_string(), fv);
            }
        }
    }
}

/// Catalog of official fields the MVP understands.
/// Paths match Telemetry API 5.0.4. Simulator-writable fields are marked.
pub fn field_catalog() -> Vec<FieldDescriptor> {
    vec![
        desc("header.sequence", FieldType::Number, None, "Frame sequence number", false),
        desc("header.game_time_unix_ms", FieldType::Number, Some("ms"), "Server-synced game clock (Unix ms)", false),
        desc("game.state", FieldType::Enum, None, "Official GameState enum name", true),
        desc("game.menu_open", FieldType::Bool, None, "Pause menu open", true),
        desc("game.game_mode", FieldType::String, None, "Active game mode id (e.g. SC_Default)", true),
        desc("vehicle.state.name", FieldType::String, None, "Localized vehicle display name", true),
        desc("vehicle.state.class_name", FieldType::String, None, "Internal vehicle class name", true),
        desc("vehicle.state.manufacturer", FieldType::String, None, "Localized manufacturer", true),
        desc("vehicle.state.type", FieldType::Enum, None, "Official VehicleType enum name", true),
        desc("vehicle.state.lights_enabled", FieldType::Bool, None, "External lights", true),
        desc("vehicle.state.health", FieldType::Number, Some("ratio"), "Overall vehicle health 0.0–1.0", true),
        desc("vehicle.state.shields.level", FieldType::Number, Some("ratio"), "Overall shield level 0.0–1.0", true),
        desc("vehicle.state.shields.faces.0", FieldType::Number, Some("ratio"), "Shield face Front", true),
        desc("vehicle.state.shields.faces.1", FieldType::Number, Some("ratio"), "Shield face Back", true),
        desc("vehicle.state.shields.faces.2", FieldType::Number, Some("ratio"), "Shield face Left", true),
        desc("vehicle.state.shields.faces.3", FieldType::Number, Some("ratio"), "Shield face Right", true),
        desc("vehicle.state.flight.state.is_landed", FieldType::Bool, None, "Vehicle resting on a surface", true),
        desc("vehicle.state.flight.state.gear", FieldType::Enum, None, "Landing gear VehicleComponentDeploymentState", true),
        desc("vehicle.state.flight.state.vtol", FieldType::Enum, None, "VTOL VehicleComponentDeploymentState", true),
        desc("vehicle.state.flight.settings.ifcs_coupled.enabled", FieldType::Bool, None, "IFCS coupled setting available", true),
        desc("vehicle.state.flight.settings.ifcs_coupled.active", FieldType::Bool, None, "IFCS coupled (active) vs decoupled", true),
        desc("vehicle.state.flight.instruments.speed", FieldType::Number, Some("m/s"), "Current speed", true),
        desc("vehicle.state.flight.instruments.hydrogen_fuel", FieldType::Number, Some("ratio"), "Hydrogen fuel 0.0–1.0", true),
        desc("vehicle.state.flight.instruments.quantum_fuel", FieldType::Number, Some("ratio"), "Quantum fuel 0.0–1.0", true),
        desc("vehicle.state.flight.instruments.altitude", FieldType::Number, Some("m"), "Altitude above sea level (near a planet)", true),
        desc("vehicle.state.flight.instruments.radar_altitude", FieldType::Number, Some("m"), "Altitude above terrain", true),
        desc("vehicle.state.flight.instruments.vertical_speed_indicator", FieldType::Number, Some("m/s"), "Climb/descent rate", true),
        desc("vehicle.state.flight.instruments.atmospheric_density", FieldType::Number, Some("kg/m³"), "Atmospheric density", true),
        desc("vehicle.state.flight.instruments.heading", FieldType::Number, Some("deg"), "Compass heading 0–360", true),
        desc("actor.vitals.health.current", FieldType::Number, None, "Actor health current", true),
        desc("actor.vitals.health.max", FieldType::Number, None, "Actor health max", true),
        desc("actor.vitals.oxygen.current", FieldType::Number, None, "Blood oxygen current", true),
        desc("actor.vitals.oxygen.max", FieldType::Number, None, "Blood oxygen max", true),
        desc("actor.vitals.hunger.current", FieldType::Number, None, "Hunger current", true),
        desc("actor.vitals.thirst.current", FieldType::Number, None, "Thirst current", true),
        desc("actor.vitals.body_temperature.current", FieldType::Number, Some("°C"), "Core body temperature", true),
        desc("actor.vitals.heart_rate", FieldType::Number, Some("bpm"), "Heart rate", true),
        desc("meta.source", FieldType::Enum, None, "StarCore adapter in use (not an SDK field)", false),
        desc("meta.connected", FieldType::Bool, None, "Adapter connection flag (not an SDK field)", false),
        desc("meta.simulated", FieldType::Bool, None, "True when values come from the simulator", false),
        desc("meta.stale", FieldType::Bool, None, "True when the stream is frozen", false),
    ]
}

fn desc(path: &str, ty: FieldType, unit: Option<&str>, description: &str, simulated: bool) -> FieldDescriptor {
    FieldDescriptor {
        path: path.into(),
        ty,
        unit: unit.map(|u| u.into()),
        description: description.into(),
        simulated,
    }
}

pub fn is_known_sim_path(path: &str) -> bool {
    field_catalog().iter().any(|f| f.path == path && f.simulated)
}

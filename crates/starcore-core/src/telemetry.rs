//! Normalized telemetry model.
//!
//! Field paths follow the official Star Citizen Telemetry API 5.0.4
//! (`sc.game.telemetry.v1`) message tree starting at `TelemetryStreamResponse`.
//! The simulator fills a documented subset. The official SDK adapter maps
//! documented live fields; groups the game does not fill stay absent.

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
    pub weapons: Option<WeaponsFrame>,
    pub events: Option<EventsFrame>,
    pub force_feedback: Option<ForceFeedbackFrame>,
    pub turret: Option<TurretFrame>,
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
    pub debug: Option<GameDebugInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameDebugInfo {
    pub fps: f64,
    pub frame_time_ms: f64,
    pub main_thread_ms: f64,
    pub render_thread_ms: f64,
    pub gpu_ms: Option<f64>,
    pub universe_time_unix_ms: i64,
    pub shard_id: Option<String>,
    pub shard_name: Option<String>,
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
    /// Warning panel — present when the vehicle has an annunciator group.
    pub annunciators: Option<VehicleAnnunciator>,
    pub flight: Option<VehicleFlight>,
    pub doors: Option<VehicleDoorState>,
    pub power: Option<VehiclePowerState>,
    pub master_mode: Option<VehicleMasterModeState>,
    pub quantum_travel: Option<VehicleQuantumTravel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleDoorState {
    pub open_state: String,
    pub lock_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehiclePowerState {
    pub powerplants: bool,
    pub engines: bool,
    pub weapons: bool,
    pub coolers: bool,
    pub life_support: bool,
    pub gravity_generators: bool,
    pub sensors: bool,
    pub shield_generators: bool,
    pub shield_emitters: bool,
}

impl VehiclePowerState {
    /// Documented on/off groups, all powered — simulator preview default.
    pub fn all_on() -> Self {
        Self {
            powerplants: true,
            engines: true,
            weapons: true,
            coolers: true,
            life_support: true,
            gravity_generators: true,
            sensors: true,
            shield_generators: true,
            shield_emitters: true,
        }
    }

    pub fn groups(&self) -> [(&'static str, bool); 9] {
        [
            ("powerplants", self.powerplants),
            ("engines", self.engines),
            ("weapons", self.weapons),
            ("coolers", self.coolers),
            ("life_support", self.life_support),
            ("gravity_generators", self.gravity_generators),
            ("sensors", self.sensors),
            ("shield_generators", self.shield_generators),
            ("shield_emitters", self.shield_emitters),
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleMasterModeState {
    pub mode: String,
    pub spooled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationName {
    pub id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleQuantumTravel {
    pub state: String,
    pub spool_ratio: f64,
    pub calibration_ratio: f64,
    pub destination: Option<LocationName>,
    pub eta_seconds: Option<f64>,
    pub remaining_distance_m: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleShields {
    pub level: f64,
    pub faces: Vec<f64>,
}

/// Official `VehicleAnnunciator` warning-panel states (enum names).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleAnnunciator {
    pub pwr: String,
    pub wpn: String,
    pub thr: String,
    pub shld: String,
    pub cool: String,
    pub qdrv: String,
    pub radr: String,
    pub prox: String,
    pub hit: String,
    pub misl: String,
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
    pub transformation: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFlightSettings {
    pub ifcs_coupled: Availability,
    pub ifcs_esp: Availability,
    pub ifcs_gravity_compensation: Availability,
    pub ifcs_g_safe: Availability,
    pub ifcs_cruise_mode: Availability,
    pub ifcs_spacebreak_enables_boost: bool,
    pub ifcs_speed_limiter: Availability,
    pub ifcs_proximity_assist: Availability,
    pub ifcs_proximity_assist_landing: Availability,
    pub ifcs_stability: Availability,
    pub ifcs_core: Availability,
    pub advanced_hud_enabled_scm: bool,
    pub advanced_hud_enabled_nav: bool,
    pub advanced_hud_labels: bool,
    pub course_prediction: bool,
    pub ifcs_wind_compensation: Availability,
    pub ifcs_g_safe_disabled_by_boost: bool,
    pub ifcs_command_behaviour: Availability,
    pub flight_light_amplification: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Availability {
    pub enabled: bool,
    pub active: bool,
}

impl Availability {
    pub fn off() -> Self {
        Self {
            enabled: false,
            active: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleThrusterBoost {
    pub engaged: bool,
    pub output: f64,
    pub reserves: f64,
    pub critical: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleFlightInstruments {
    pub speed: f64,
    pub hydrogen_fuel: f64,
    pub quantum_fuel: Option<f64>,
    pub g_meter: Option<Gauge>,
    pub boost: Option<VehicleThrusterBoost>,
    pub altitude: Option<f64>,
    pub radar_altitude: f64,
    pub vertical_speed_indicator: f64,
    pub atmospheric_density: f64,
    pub heading: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorFrame {
    pub vitals: ActorVitals,
    pub state: Option<ActorSituation>,
    pub environment: Option<ActorEnvironment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorVitals {
    pub health: Gauge,
    pub oxygen: Gauge,
    pub hunger: Gauge,
    pub thirst: Gauge,
    pub body_temperature: Gauge,
    pub heart_rate: f64,
    pub gravity: f64,
    pub pressure: f64,
    pub intoxication_level: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorSituation {
    pub locomotion: String,
    pub crew_role: String,
    pub seat_name: String,
    pub uec_balance: i64,
    pub operator_mode: Option<String>,
    pub crime_stat: u32,
    pub player_name: String,
    pub location: Option<ActorLocation>,
    pub tracked_contract: Option<TrackedContract>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorLocation {
    pub hierarchy: Vec<LocationName>,
    pub jurisdiction: Option<LocationName>,
    pub armistice_zone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedContract {
    pub revision: u32,
    pub details: Option<ContractDetails>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractDetails {
    pub contract_id: String,
    pub title: String,
    pub giver_name: String,
    pub current_objective: Option<String>,
    pub objectives_completed: u32,
    pub objectives_total: u32,
    pub ends_at_unix_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorEnvironment {
    pub external_temperature: f64,
    pub ambient_radiation_rate: f64,
    pub breathable_atmosphere: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gauge {
    pub current: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponsFrame {
    pub settings: Option<WeaponsSettings>,
    pub preset_index: u32,
    pub preset_name: String,
    pub weapons: Vec<WeaponState>,
    pub countermeasures: Vec<CountermeasureState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponsSettings {
    pub fallback_convergence_distance: bool,
    pub magnified_ui: bool,
    pub precision_lines: bool,
    pub staggered_fire: bool,
    pub use_lag_pips: bool,
    pub use_single_pips: bool,
    pub use_fading_pips: bool,
    pub gimbals_locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeaponState {
    pub name: String,
    pub is_powered: bool,
    pub ready_to_fire: bool,
    pub contained_in_preset: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountermeasureState {
    #[serde(rename = "type")]
    pub cm_type: String,
    pub amount: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventsFrame {
    pub events: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForceFeedbackFrame {
    pub angular: Option<FeedbackAxes>,
    pub linear: Option<FeedbackAxes>,
    pub gunfire: f64,
    pub stick_shaker: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackAxes {
    pub x: AxisFeedback,
    pub y: AxisFeedback,
    pub z: AxisFeedback,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AxisFeedback {
    pub resistance: f64,
    pub damping: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurretFrame {
    pub light_amplification: bool,
}

/// Patch keys are official field paths. Unknown paths are rejected.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TelemetryPatch {
    pub fields: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerableActionInfo {
    pub action_name: String,
    pub category: String,
    pub holdable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameActionResult {
    pub status: String,
    pub message: String,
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

    async fn list_triggerable_actions(&self) -> Result<Vec<TriggerableActionInfo>, CoreError> {
        Err(CoreError::NotImplemented(
            "ListTriggerableActions is only implemented on the official SDK adapter".into(),
        ))
    }

    async fn trigger_game_action(
        &self,
        _action_name: &str,
        _hold_ms: Option<u32>,
    ) -> Result<GameActionResult, CoreError> {
        Err(CoreError::NotImplemented(
            "TriggerGameAction is only implemented on the official SDK adapter".into(),
        ))
    }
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

    /// Official field is missing from this frame (optional message not present).
    pub fn field_unavailable(&self, path: &str) -> bool {
        if path.starts_with("meta.") || path.starts_with("header.") || path.starts_with("game.") {
            return self.get_field(path).is_none() || matches!(self.get_field(path), Some(FieldValue::Null));
        }
        self.get_field(path).is_none() || matches!(self.get_field(path), Some(FieldValue::Null))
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

/// Catalog of official fields StarCore maps.
/// Paths match Telemetry API 5.0.4. Simulator-writable fields are marked.
pub fn field_catalog() -> Vec<FieldDescriptor> {
    vec![
        desc("header.sequence", FieldType::Number, None, "Frame sequence number", false),
        desc("header.game_time_unix_ms", FieldType::Number, Some("ms"), "Server-synced game clock (Unix ms)", false),
        desc("game.state", FieldType::Enum, None, "Official GameState enum name", true),
        desc("game.menu_open", FieldType::Bool, None, "Pause menu open", true),
        desc("game.game_mode", FieldType::String, None, "Active game mode id (e.g. SC_Default)", true),
        desc("game.debug.fps", FieldType::Number, None, "Client FPS (only while Game Telemetry Debug Info is on)", false),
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
        desc("vehicle.state.flight.state.transformation", FieldType::Enum, None, "Vehicle transformation VehicleComponentDeploymentState", false),
        desc("vehicle.state.flight.settings.ifcs_coupled.enabled", FieldType::Bool, None, "IFCS coupled setting available", true),
        desc("vehicle.state.flight.settings.ifcs_coupled.active", FieldType::Bool, None, "IFCS coupled (active) vs decoupled", true),
        desc("vehicle.state.flight.settings.ifcs_esp.active", FieldType::Bool, None, "Enhanced Stick Precision", false),
        desc("vehicle.state.flight.settings.ifcs_g_safe.active", FieldType::Bool, None, "G-Safe", false),
        desc("vehicle.state.flight.settings.ifcs_cruise_mode.active", FieldType::Bool, None, "Cruise control", false),
        desc("vehicle.state.flight.settings.ifcs_speed_limiter.active", FieldType::Bool, None, "Speed limiter", false),
        desc("vehicle.state.flight.settings.ifcs_core.active", FieldType::Bool, None, "IFCS core", false),
        desc("vehicle.state.flight.settings.ifcs_gravity_compensation.active", FieldType::Bool, None, "Gravity compensation", false),
        desc("vehicle.state.flight.instruments.speed", FieldType::Number, Some("m/s"), "Current speed", true),
        desc("vehicle.state.flight.instruments.hydrogen_fuel", FieldType::Number, Some("ratio"), "Hydrogen fuel 0.0–1.0", true),
        desc("vehicle.state.flight.instruments.quantum_fuel", FieldType::Number, Some("ratio"), "Quantum fuel 0.0–1.0", true),
        desc("vehicle.state.flight.instruments.altitude", FieldType::Number, Some("m"), "Altitude above sea level (near a planet)", true),
        desc("vehicle.state.flight.instruments.radar_altitude", FieldType::Number, Some("m"), "Altitude above terrain", true),
        desc("vehicle.state.flight.instruments.vertical_speed_indicator", FieldType::Number, Some("m/s"), "Climb/descent rate", true),
        desc("vehicle.state.flight.instruments.atmospheric_density", FieldType::Number, Some("kg/m³"), "Atmospheric density", true),
        desc("vehicle.state.flight.instruments.heading", FieldType::Number, Some("deg"), "Compass heading 0–360", true),
        desc("vehicle.state.flight.instruments.boost.engaged", FieldType::Bool, None, "Afterburner engaged", false),
        desc("vehicle.state.flight.instruments.boost.output", FieldType::Number, Some("ratio"), "Afterburner thrust output 0.0–1.0", false),
        desc("vehicle.state.flight.instruments.boost.reserves", FieldType::Number, Some("ratio"), "Afterburner reserves 0.0–1.0", false),
        desc("vehicle.state.flight.instruments.boost.critical", FieldType::Bool, None, "Afterburner reserves below critical threshold", false),
        desc("vehicle.state.flight.instruments.g_meter.current", FieldType::Number, Some("G"), "Current G-force", false),
        desc("vehicle.state.flight.instruments.g_meter.max", FieldType::Number, Some("G"), "Peak G-force (resets with v_ifcs_reset_gmeter_max)", false),
        desc("vehicle.state.power.powerplants", FieldType::Bool, None, "Powerplant reactors powered", true),
        desc("vehicle.state.power.engines", FieldType::Bool, None, "Main engines powered", true),
        desc("vehicle.state.power.weapons", FieldType::Bool, None, "Weapon systems powered", true),
        desc("vehicle.state.power.coolers", FieldType::Bool, None, "Cooling systems powered", true),
        desc("vehicle.state.power.life_support", FieldType::Bool, None, "Life support powered", true),
        desc("vehicle.state.power.gravity_generators", FieldType::Bool, None, "Gravity generators powered", true),
        desc("vehicle.state.power.sensors", FieldType::Bool, None, "Radar and sensor arrays powered", true),
        desc("vehicle.state.power.shield_generators", FieldType::Bool, None, "Shield generators powered", true),
        desc("vehicle.state.power.shield_emitters", FieldType::Bool, None, "Shield emitters powered", true),
        desc("vehicle.state.doors.open_state", FieldType::Enum, None, "VehicleDoorState DoorOpenState", false),
        desc("vehicle.state.doors.lock_state", FieldType::Enum, None, "VehicleDoorState DoorLockState", false),
        desc("vehicle.state.annunciators.pwr", FieldType::Enum, None, "Warning panel power system", false),
        desc("vehicle.state.annunciators.wpn", FieldType::Enum, None, "Warning panel weapon system", false),
        desc("vehicle.state.annunciators.thr", FieldType::Enum, None, "Warning panel thruster system", false),
        desc("vehicle.state.annunciators.shld", FieldType::Enum, None, "Warning panel shield system", false),
        desc("vehicle.state.annunciators.cool", FieldType::Enum, None, "Warning panel cooling system", false),
        desc("vehicle.state.annunciators.qdrv", FieldType::Enum, None, "Warning panel quantum drive", false),
        desc("vehicle.state.annunciators.radr", FieldType::Enum, None, "Warning panel radar / sensors", false),
        desc("vehicle.state.annunciators.prox", FieldType::Enum, None, "Warning panel proximity alert", false),
        desc("vehicle.state.annunciators.hit", FieldType::Enum, None, "Warning panel incoming projectile hit", false),
        desc("vehicle.state.annunciators.misl", FieldType::Enum, None, "Warning panel incoming missile", false),
        desc("vehicle.state.master_mode.mode", FieldType::Enum, None, "VehicleMasterMode enum name", false),
        desc("vehicle.state.master_mode.spooled", FieldType::Bool, None, "Master mode finished spooling", false),
        desc("vehicle.state.quantum_travel.state", FieldType::Enum, None, "QuantumTravelState enum name", false),
        desc("vehicle.state.quantum_travel.spool_ratio", FieldType::Number, Some("ratio"), "Quantum drive spool 0.0–1.0", false),
        desc("vehicle.state.quantum_travel.calibration_ratio", FieldType::Number, Some("ratio"), "Quantum calibration 0.0–1.0", false),
        desc("vehicle.state.quantum_travel.eta_seconds", FieldType::Number, Some("s"), "Quantum travel ETA", false),
        desc("vehicle.state.quantum_travel.remaining_distance_m", FieldType::Number, Some("m"), "Remaining quantum travel distance", false),
        desc("vehicle.state.quantum_travel.destination.display_name", FieldType::String, None, "Quantum destination display name", false),
        desc("actor.vitals.health.current", FieldType::Number, None, "Actor health current", true),
        desc("actor.vitals.health.max", FieldType::Number, None, "Actor health max", true),
        desc("actor.vitals.oxygen.current", FieldType::Number, None, "Blood oxygen current", true),
        desc("actor.vitals.oxygen.max", FieldType::Number, None, "Blood oxygen max", true),
        desc("actor.vitals.hunger.current", FieldType::Number, None, "Hunger current", true),
        desc("actor.vitals.thirst.current", FieldType::Number, None, "Thirst current", true),
        desc("actor.vitals.body_temperature.current", FieldType::Number, Some("°C"), "Core body temperature", true),
        desc("actor.vitals.heart_rate", FieldType::Number, Some("bpm"), "Heart rate", true),
        desc("actor.vitals.gravity", FieldType::Number, Some("G"), "Local gravity in G", false),
        desc("actor.vitals.pressure", FieldType::Number, Some("atm"), "Atmospheric pressure", false),
        desc("actor.state.locomotion", FieldType::Enum, None, "ActorLocomotionState enum name", false),
        desc("actor.state.crew_role", FieldType::Enum, None, "ActorCrewRole enum name", false),
        desc("actor.state.seat_name", FieldType::String, None, "Seat name while seated", false),
        desc("actor.state.player_name", FieldType::String, None, "Player handle", false),
        desc("actor.state.uec_balance", FieldType::Number, Some("aUEC"), "United Earth Credits balance", false),
        desc("weapons.preset_index", FieldType::Number, None, "Active weapon preset group index (0-based)", false),
        desc("weapons.preset_name", FieldType::String, None, "Active weapon preset group name", false),
        desc("actor.environment.external_temperature", FieldType::Number, Some("°C"), "External temperature at the player", false),
        desc("actor.environment.ambient_radiation_rate", FieldType::Number, None, "Ambient radiation rate", false),
        desc("actor.environment.breathable_atmosphere", FieldType::Bool, None, "Breathable atmosphere at the player", false),
        desc("actor.state.operator_mode", FieldType::Enum, None, "ActorOperatorMode enum name while seated", false),
        desc("actor.state.tracked_contract.details.title", FieldType::String, None, "Tracked contract title (latched per revision)", false),
        desc("actor.state.location.armistice_zone", FieldType::Bool, None, "Player is inside an armistice zone", false),
        desc("turret.light_amplification", FieldType::Bool, None, "Turret night vision (present when operating a manned turret)", false),
        desc("force_feedback.gunfire", FieldType::Number, None, "Weapon fire recoil intensity (official docs: force_feedback is not filled yet)", false),
        desc("force_feedback.stick_shaker", FieldType::Number, None, "Stick shaker intensity (official docs: force_feedback is not filled yet)", false),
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

pub fn empty_flight_settings() -> VehicleFlightSettings {
    VehicleFlightSettings {
        ifcs_coupled: Availability::off(),
        ifcs_esp: Availability::off(),
        ifcs_gravity_compensation: Availability::off(),
        ifcs_g_safe: Availability::off(),
        ifcs_cruise_mode: Availability::off(),
        ifcs_spacebreak_enables_boost: false,
        ifcs_speed_limiter: Availability::off(),
        ifcs_proximity_assist: Availability::off(),
        ifcs_proximity_assist_landing: Availability::off(),
        ifcs_stability: Availability::off(),
        ifcs_core: Availability::off(),
        advanced_hud_enabled_scm: false,
        advanced_hud_enabled_nav: false,
        advanced_hud_labels: false,
        course_prediction: false,
        ifcs_wind_compensation: Availability::off(),
        ifcs_g_safe_disabled_by_boost: false,
        ifcs_command_behaviour: Availability::off(),
        flight_light_amplification: false,
    }
}

pub fn default_flight_settings() -> VehicleFlightSettings {
    let mut s = empty_flight_settings();
    s.ifcs_coupled = Availability {
        enabled: true,
        active: true,
    };
    s
}

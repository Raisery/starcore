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
                    format!("{n:.4}")
                        .trim_end_matches('0')
                        .trim_end_matches('.')
                        .to_string()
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
    pub vram: Option<VideoMemory>,
    pub network: Option<NetworkStats>,
    pub server: Option<ServerPerformance>,
    pub universe_time_unix_ms: i64,
    pub shard_id: Option<String>,
    pub shard_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoMemory {
    pub used_mb: u32,
    pub budget_mb: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkStats {
    pub ping_ms: f64,
    pub packet_loss_percent: f64,
    pub bits_per_second_in: u32,
    pub bits_per_second_out: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerPerformance {
    pub fps: f64,
    pub min_frame_time_ms: f64,
    pub max_frame_time_ms: f64,
    pub hitch_count: u32,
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
    pub current_objective: Option<ContractObjective>,
    pub objectives_completed: u32,
    pub objectives_total: u32,
    pub ends_at_unix_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractObjective {
    pub text: String,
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
    pub events: Vec<GameEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameEvent {
    /// Official `GameEventType` enum name.
    #[serde(rename = "type")]
    pub event_type: String,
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

mod catalog;
pub use catalog::{field_catalog, field_catalog_for, is_known_sim_path};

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

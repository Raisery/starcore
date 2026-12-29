//! Telemetry simulator. Same `TelemetryAdapter` trait as the future official SDK client.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;
use starcore_core::error::CoreError;
use starcore_core::telemetry::{
    ActorFrame, ActorVitals, FrameHeader, GameFrame, Gauge, TelemetryAdapter, TelemetryMeta,
    TelemetryPatch, TelemetrySnapshot, TelemetrySource, VehicleFlight, VehicleFlightInstruments,
    VehicleFlightState, VehicleFrame, VehiclePowerState, VehicleShields, VehicleState,
    default_flight_settings, is_known_sim_path,
};

#[derive(Clone)]
pub struct Simulator {
    inner: Arc<Mutex<TelemetrySnapshot>>,
}

impl Simulator {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(default_snapshot())),
        }
    }

    pub fn replace(&self, snap: TelemetrySnapshot) {
        *self.inner.lock().expect("simulator lock") = snap;
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        self.inner.lock().expect("simulator lock").clone()
    }
}

impl Default for Simulator {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TelemetryAdapter for Simulator {
    fn source(&self) -> TelemetrySource {
        TelemetrySource::Simulator
    }

    fn status(&self) -> String {
        "simulator running".into()
    }

    async fn connect(&self) -> Result<(), CoreError> {
        let mut snap = self.inner.lock().expect("simulator lock");
        snap.meta.connected = true;
        snap.meta.stale = false;
        snap.meta.adapter_status = "simulator running".into();
        Ok(())
    }

    async fn disconnect(&self) -> Result<(), CoreError> {
        let mut snap = self.inner.lock().expect("simulator lock");
        snap.meta.connected = false;
        snap.meta.adapter_status = "simulator stopped".into();
        Ok(())
    }

    fn snapshot(&self) -> TelemetrySnapshot {
        self.inner.lock().expect("simulator lock").clone()
    }

    async fn apply_sim_patch(&self, patch: TelemetryPatch) -> Result<TelemetrySnapshot, CoreError> {
        let mut snap = self.inner.lock().expect("simulator lock");
        for (path, value) in patch.fields {
            if !is_known_sim_path(&path) {
                return Err(CoreError::Invalid(format!(
                    "unknown or non-simulated field `{path}`. StarCore does not invent SDK fields."
                )));
            }
            apply_path(&mut snap, &path, &value)?;
        }
        snap.header.sequence += 1;
        snap.header.game_time_unix_ms = Utc::now().timestamp_millis();
        snap.meta.stale = false;
        Ok(snap.clone())
    }
}

pub fn default_snapshot() -> TelemetrySnapshot {
    TelemetrySnapshot {
        meta: TelemetryMeta {
            source: TelemetrySource::Simulator,
            connected: true,
            simulated: true,
            stale: false,
            adapter_status: "simulator running".into(),
        },
        header: FrameHeader {
            sequence: 1,
            game_time_unix_ms: Utc::now().timestamp_millis(),
        },
        game: GameFrame {
            state: "GAME_STATE_IN_GAME".into(),
            menu_open: false,
            game_mode: "SC_Default".into(),
            debug: None,
        },
        // Identity strings are the official SDK documentation examples.
        vehicle: Some(VehicleFrame {
            state: VehicleState {
                name: "RSI Aurora Mk I MR".into(),
                class_name: "RSI_Aurora_MR".into(),
                manufacturer: "Roberts Space Industries".into(),
                vehicle_type: "VEHICLE_TYPE_SPACESHIP".into(),
                lights_enabled: true,
                health: Some(1.0),
                shields: Some(VehicleShields {
                    level: 1.0,
                    faces: vec![1.0, 1.0, 1.0, 1.0],
                }),
                annunciators: None,
                flight: Some(VehicleFlight {
                    state: VehicleFlightState {
                        is_landed: false,
                        gear: Some("VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED".into()),
                        vtol: Some("VEHICLE_COMPONENT_DEPLOYMENT_STATE_RETRACTED".into()),
                        transformation: None,
                    },
                    settings: default_flight_settings(),
                    instruments: VehicleFlightInstruments {
                        speed: 85.0,
                        hydrogen_fuel: 0.72,
                        quantum_fuel: Some(0.64),
                        g_meter: None,
                        boost: None,
                        altitude: Some(850.0),
                        radar_altitude: 820.0,
                        vertical_speed_indicator: 0.0,
                        atmospheric_density: 1.2,
                        heading: 42.0,
                    },
                }),
                doors: None,
                power: Some(VehiclePowerState::all_on()),
                master_mode: None,
                quantum_travel: None,
            },
        }),
        actor: Some(ActorFrame {
            vitals: ActorVitals {
                health: Gauge { current: 100.0, max: 100.0 },
                oxygen: Gauge { current: 100.0, max: 100.0 },
                hunger: Gauge { current: 80.0, max: 100.0 },
                thirst: Gauge { current: 80.0, max: 100.0 },
                body_temperature: Gauge { current: 37.0, max: 42.0 },
                heart_rate: 72.0,
                gravity: 1.0,
                pressure: 1.0,
                intoxication_level: 0,
            },
            state: None,
            environment: None,
        }),
        weapons: None,
        events: None,
        force_feedback: None,
        turret: None,
    }
}

fn vehicle_state(snap: &mut TelemetrySnapshot) -> Option<&mut VehicleState> {
    snap.vehicle.as_mut().map(|vf| &mut vf.state)
}

fn flight_mut(snap: &mut TelemetrySnapshot) -> Option<&mut VehicleFlight> {
    vehicle_state(snap).and_then(|s| s.flight.as_mut())
}

fn apply_path(snap: &mut TelemetrySnapshot, path: &str, value: &Value) -> Result<(), CoreError> {
    match path {
        "game.state" => snap.game.state = json_string(value)?,
        "game.menu_open" => snap.game.menu_open = json_bool(value)?,
        "game.game_mode" => snap.game.game_mode = json_string(value)?,
        "vehicle.state.name" => {
            if let Some(s) = vehicle_state(snap) {
                s.name = json_string(value)?;
            }
        }
        "vehicle.state.class_name" => {
            if let Some(s) = vehicle_state(snap) {
                s.class_name = json_string(value)?;
            }
        }
        "vehicle.state.manufacturer" => {
            if let Some(s) = vehicle_state(snap) {
                s.manufacturer = json_string(value)?;
            }
        }
        "vehicle.state.type" => {
            if let Some(s) = vehicle_state(snap) {
                s.vehicle_type = json_string(value)?;
            }
        }
        "vehicle.state.lights_enabled" => {
            if let Some(s) = vehicle_state(snap) {
                s.lights_enabled = json_bool(value)?;
            }
        }
        "vehicle.state.health" => {
            if let Some(s) = vehicle_state(snap) {
                s.health = Some(json_f64(value)?);
            }
        }
        "vehicle.state.shields.level" => {
            if let Some(s) = vehicle_state(snap) {
                if let Some(sh) = s.shields.as_mut() {
                    sh.level = json_f64(value)?.clamp(0.0, 1.0);
                }
            }
        }
        "vehicle.state.shields.faces.0"
        | "vehicle.state.shields.faces.1"
        | "vehicle.state.shields.faces.2"
        | "vehicle.state.shields.faces.3" => {
            let idx: usize = path.rsplit('.').next().unwrap().parse().unwrap();
            if let Some(s) = vehicle_state(snap) {
                if let Some(sh) = s.shields.as_mut() {
                    if sh.faces.len() <= idx {
                        sh.faces.resize(idx + 1, 1.0);
                    }
                    sh.faces[idx] = json_f64(value)?.clamp(0.0, 1.0);
                }
            }
        }
        "vehicle.state.power.powerplants"
        | "vehicle.state.power.engines"
        | "vehicle.state.power.weapons"
        | "vehicle.state.power.coolers"
        | "vehicle.state.power.life_support"
        | "vehicle.state.power.gravity_generators"
        | "vehicle.state.power.sensors"
        | "vehicle.state.power.shield_generators"
        | "vehicle.state.power.shield_emitters" => {
            let flag = json_bool(value)?;
            if let Some(s) = vehicle_state(snap) {
                let p = s.power.get_or_insert_with(VehiclePowerState::all_on);
                match path {
                    "vehicle.state.power.powerplants" => p.powerplants = flag,
                    "vehicle.state.power.engines" => p.engines = flag,
                    "vehicle.state.power.weapons" => p.weapons = flag,
                    "vehicle.state.power.coolers" => p.coolers = flag,
                    "vehicle.state.power.life_support" => p.life_support = flag,
                    "vehicle.state.power.gravity_generators" => p.gravity_generators = flag,
                    "vehicle.state.power.sensors" => p.sensors = flag,
                    "vehicle.state.power.shield_generators" => p.shield_generators = flag,
                    "vehicle.state.power.shield_emitters" => p.shield_emitters = flag,
                    _ => {}
                }
            }
        }
        "vehicle.state.flight.state.is_landed" => {
            if let Some(f) = flight_mut(snap) {
                f.state.is_landed = json_bool(value)?;
            }
        }
        "vehicle.state.flight.state.gear" => {
            if let Some(f) = flight_mut(snap) {
                f.state.gear = Some(json_string(value)?);
            }
        }
        "vehicle.state.flight.state.vtol" => {
            if let Some(f) = flight_mut(snap) {
                f.state.vtol = Some(json_string(value)?);
            }
        }
        "vehicle.state.flight.settings.ifcs_coupled.enabled" => {
            if let Some(f) = flight_mut(snap) {
                f.settings.ifcs_coupled.enabled = json_bool(value)?;
            }
        }
        "vehicle.state.flight.settings.ifcs_coupled.active" => {
            if let Some(f) = flight_mut(snap) {
                f.settings.ifcs_coupled.active = json_bool(value)?;
            }
        }
        "vehicle.state.flight.instruments.speed" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.speed = json_f64(value)?;
            }
        }
        "vehicle.state.flight.instruments.hydrogen_fuel" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.hydrogen_fuel = json_f64(value)?.clamp(0.0, 1.0);
            }
        }
        "vehicle.state.flight.instruments.quantum_fuel" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.quantum_fuel = Some(json_f64(value)?.clamp(0.0, 1.0));
            }
        }
        "vehicle.state.flight.instruments.altitude" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.altitude = Some(json_f64(value)?);
            }
        }
        "vehicle.state.flight.instruments.radar_altitude" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.radar_altitude = json_f64(value)?;
            }
        }
        "vehicle.state.flight.instruments.vertical_speed_indicator" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.vertical_speed_indicator = json_f64(value)?;
            }
        }
        "vehicle.state.flight.instruments.atmospheric_density" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.atmospheric_density = json_f64(value)?;
            }
        }
        "vehicle.state.flight.instruments.heading" => {
            if let Some(f) = flight_mut(snap) {
                f.instruments.heading = json_f64(value)?;
            }
        }
        "actor.vitals.health.current" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.health.current = n)?;
        }
        "actor.vitals.health.max" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.health.max = n)?;
        }
        "actor.vitals.oxygen.current" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.oxygen.current = n)?;
        }
        "actor.vitals.oxygen.max" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.oxygen.max = n)?;
        }
        "actor.vitals.hunger.current" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.hunger.current = n)?;
        }
        "actor.vitals.thirst.current" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.thirst.current = n)?;
        }
        "actor.vitals.body_temperature.current" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.body_temperature.current = n)?;
        }
        "actor.vitals.heart_rate" => {
            let n = json_f64(value)?;
            set_actor(snap, |a| a.vitals.heart_rate = n)?;
        }
        other => {
            return Err(CoreError::Invalid(format!("unhandled sim path `{other}`")));
        }
    }
    Ok(())
}

fn set_actor<F: FnOnce(&mut ActorFrame)>(snap: &mut TelemetrySnapshot, f: F) -> Result<(), CoreError> {
    match snap.actor.as_mut() {
        Some(a) => {
            f(a);
            Ok(())
        }
        None => Err(CoreError::msg("no actor in snapshot")),
    }
}

fn json_f64(v: &Value) -> Result<f64, CoreError> {
    v.as_f64()
        .or_else(|| v.as_i64().map(|i| i as f64))
        .or_else(|| v.as_u64().map(|i| i as f64))
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| CoreError::Invalid("expected number".into()))
}

fn json_bool(v: &Value) -> Result<bool, CoreError> {
    v.as_bool()
        .or_else(|| v.as_str().and_then(|s| match s {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        }))
        .ok_or_else(|| CoreError::Invalid("expected bool".into()))
}

fn json_string(v: &Value) -> Result<String, CoreError> {
    match v {
        Value::String(s) => Ok(s.clone()),
        other => Ok(other.to_string().trim_matches('"').to_string()),
    }
}


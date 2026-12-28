//! Map official `TelemetryStreamResponse` fields onto StarCore's snapshot.
//! Only documented 5.0.4 paths are copied. Optional groups stay `None` when absent.

use starcore_core::telemetry::{
    ActorEnvironment, ActorFrame, ActorLocation, ActorSituation, ActorVitals, AxisFeedback,
    Availability, ContractDetails, CountermeasureState, EventsFrame, FeedbackAxes, ForceFeedbackFrame,
    FrameHeader, GameDebugInfo, GameFrame, Gauge, LocationName, TelemetryMeta, TelemetrySnapshot,
    TelemetrySource, TrackedContract, TurretFrame, VehicleAnnunciator, VehicleDoorState, VehicleFlight,
    VehicleFlightInstruments, VehicleFlightSettings, VehicleFlightState, VehicleFrame,
    VehicleMasterModeState, VehiclePowerState, VehicleQuantumTravel, VehicleShields, VehicleState,
    VehicleThrusterBoost, WeaponState, WeaponsFrame, WeaponsSettings, empty_flight_settings,
};

use crate::proto::v1 as pb;

pub fn empty_sdk_snapshot(status: impl Into<String>) -> TelemetrySnapshot {
    TelemetrySnapshot {
        meta: TelemetryMeta {
            source: TelemetrySource::OfficialSdk,
            connected: false,
            simulated: false,
            stale: false,
            adapter_status: status.into(),
        },
        header: FrameHeader {
            sequence: 0,
            game_time_unix_ms: 0,
        },
        game: GameFrame {
            state: "GAME_STATE_UNSPECIFIED".into(),
            menu_open: false,
            game_mode: String::new(),
            debug: None,
        },
        vehicle: None,
        actor: None,
        weapons: None,
        events: None,
        force_feedback: None,
        turret: None,
    }
}

/// `latched_contract` is the last `ContractDetails` received for the current revision.
pub fn map_frame(
    frame: &pb::TelemetryStreamResponse,
    latched_contract: Option<ContractDetails>,
) -> (TelemetrySnapshot, Option<ContractDetails>) {
    let header = frame.header.clone().unwrap_or(pb::FrameHeader {
        sequence: 0,
        game_time_unix_ms: 0,
    });
    let game = frame.game.as_ref().map(map_game).unwrap_or(GameFrame {
        state: "GAME_STATE_UNSPECIFIED".into(),
        menu_open: false,
        game_mode: String::new(),
        debug: None,
    });

    let (actor, next_latch) = match frame.actor.as_ref() {
        Some(a) => map_actor(a, latched_contract),
        None => (None, latched_contract),
    };

    let snap = TelemetrySnapshot {
        meta: TelemetryMeta {
            source: TelemetrySource::OfficialSdk,
            connected: true,
            simulated: false,
            stale: false,
            adapter_status: "live GameTelemetryService".into(),
        },
        header: FrameHeader {
            sequence: header.sequence,
            game_time_unix_ms: header.game_time_unix_ms,
        },
        game,
        vehicle: frame.vehicle.as_ref().and_then(map_vehicle),
        actor,
        weapons: frame.weapons.as_ref().map(map_weapons),
        events: frame.events.as_ref().map(map_events),
        force_feedback: frame.force_feedback.as_ref().map(map_ff),
        turret: frame.turret.as_ref().map(|t| TurretFrame {
            light_amplification: t.light_amplification,
        }),
    };
    (snap, next_latch)
}

fn map_game(g: &pb::GameFrame) -> GameFrame {
    GameFrame {
        state: enum_name::<pb::GameState>(g.state),
        menu_open: g.menu_open,
        game_mode: g.game_mode.clone(),
        debug: g.debug.as_ref().map(|d| GameDebugInfo {
            fps: d.fps as f64,
            frame_time_ms: d.frame_time_ms as f64,
            main_thread_ms: d.main_thread_ms as f64,
            render_thread_ms: d.render_thread_ms as f64,
            gpu_ms: d.gpu_ms.map(|v| v as f64),
            universe_time_unix_ms: d.universe_time_unix_ms,
            shard_id: d.shard_id.clone(),
            shard_name: d.shard_name.clone(),
        }),
    }
}

fn map_vehicle(vf: &pb::VehicleFrame) -> Option<VehicleFrame> {
    let s = vf.state.as_ref()?;
    Some(VehicleFrame {
        state: VehicleState {
            name: s.name.clone(),
            class_name: s.class_name.clone(),
            manufacturer: s.manufacturer.clone(),
            vehicle_type: enum_name::<pb::VehicleType>(s.r#type),
            lights_enabled: s.lights_enabled,
            health: s.health.map(|v| v as f64),
            shields: s.shields.as_ref().map(|sh| VehicleShields {
                level: sh.level as f64,
                faces: sh.faces.iter().map(|f| *f as f64).collect(),
            }),
            annunciators: s.annunciators.as_ref().map(map_annunciators),
            flight: s.flight.as_ref().map(map_flight),
            doors: s.doors.as_ref().map(|d| VehicleDoorState {
                open_state: enum_name::<pb::vehicle_door_state::DoorOpenState>(d.open_state),
                lock_state: enum_name::<pb::vehicle_door_state::DoorLockState>(d.lock_state),
            }),
            power: s.power.as_ref().map(|p| VehiclePowerState {
                powerplants: p.powerplants,
                engines: p.engines,
                weapons: p.weapons,
                coolers: p.coolers,
                life_support: p.life_support,
                gravity_generators: p.gravity_generators,
                sensors: p.sensors,
                shield_generators: p.shield_generators,
                shield_emitters: p.shield_emitters,
            }),
            master_mode: s.master_mode.as_ref().map(|m| VehicleMasterModeState {
                mode: enum_name::<pb::VehicleMasterMode>(m.mode),
                spooled: m.spooled,
            }),
            quantum_travel: s.quantum_travel.as_ref().map(map_qt),
        },
    })
}

fn map_flight(f: &pb::VehicleFlight) -> VehicleFlight {
    let state = f.state.as_ref().map(map_flight_state).unwrap_or(VehicleFlightState {
        is_landed: false,
        gear: None,
        vtol: None,
        transformation: None,
    });
    let settings = f
        .settings
        .as_ref()
        .map(map_flight_settings)
        .unwrap_or_else(empty_flight_settings);
    let instruments = f.instruments.as_ref().map(map_instruments).unwrap_or(VehicleFlightInstruments {
        speed: 0.0,
        hydrogen_fuel: 0.0,
        quantum_fuel: None,
        g_meter: None,
        boost: None,
        altitude: None,
        radar_altitude: 0.0,
        vertical_speed_indicator: 0.0,
        atmospheric_density: 0.0,
        heading: 0.0,
    });
    VehicleFlight {
        state,
        settings,
        instruments,
    }
}

fn map_flight_state(s: &pb::VehicleFlightState) -> VehicleFlightState {
    VehicleFlightState {
        is_landed: s.is_landed,
        gear: s.gear.map(enum_name::<pb::VehicleComponentDeploymentState>),
        vtol: s.vtol.map(enum_name::<pb::VehicleComponentDeploymentState>),
        transformation: s
            .transformation
            .map(enum_name::<pb::VehicleComponentDeploymentState>),
    }
}

fn map_flight_settings(s: &pb::VehicleFlightSettings) -> VehicleFlightSettings {
    VehicleFlightSettings {
        ifcs_coupled: avail(s.ifcs_coupled.as_ref()),
        ifcs_esp: avail(s.ifcs_esp.as_ref()),
        ifcs_gravity_compensation: avail(s.ifcs_gravity_compensation.as_ref()),
        ifcs_g_safe: avail(s.ifcs_g_safe.as_ref()),
        ifcs_cruise_mode: avail(s.ifcs_cruise_mode.as_ref()),
        ifcs_spacebreak_enables_boost: s.ifcs_spacebreak_enables_boost,
        ifcs_speed_limiter: avail(s.ifcs_speed_limiter.as_ref()),
        ifcs_proximity_assist: avail(s.ifcs_proximity_assist.as_ref()),
        ifcs_proximity_assist_landing: avail(s.ifcs_proximity_assist_landing.as_ref()),
        ifcs_stability: avail(s.ifcs_stability.as_ref()),
        ifcs_core: avail(s.ifcs_core.as_ref()),
        advanced_hud_enabled_scm: s.advanced_hud_enabled_scm,
        advanced_hud_enabled_nav: s.advanced_hud_enabled_nav,
        advanced_hud_labels: s.advanced_hud_labels,
        course_prediction: s.course_prediction,
        ifcs_wind_compensation: avail(s.ifcs_wind_compensation.as_ref()),
        ifcs_g_safe_disabled_by_boost: s.ifcs_g_safe_disabled_by_boost,
        ifcs_command_behaviour: avail(s.ifcs_command_behaviour.as_ref()),
        flight_light_amplification: s.flight_light_amplification,
    }
}

fn map_instruments(i: &pb::VehicleFlightInstruments) -> VehicleFlightInstruments {
    VehicleFlightInstruments {
        speed: i.speed as f64,
        hydrogen_fuel: i.hydrogen_fuel as f64,
        quantum_fuel: i.quantum_fuel.map(|v| v as f64),
        g_meter: i.g_meter.as_ref().map(map_gauge),
        boost: i.boost.as_ref().map(|b| VehicleThrusterBoost {
            engaged: b.engaged,
            output: b.output as f64,
            reserves: b.reserves as f64,
            critical: b.critical,
        }),
        altitude: i.altitude.map(|v| v as f64),
        radar_altitude: i.radar_altitude as f64,
        vertical_speed_indicator: i.vertical_speed_indicator as f64,
        atmospheric_density: i.atmospheric_density as f64,
        heading: i.heading as f64,
    }
}

fn map_qt(q: &pb::VehicleQuantumTravel) -> VehicleQuantumTravel {
    VehicleQuantumTravel {
        state: enum_name::<pb::QuantumTravelState>(q.state),
        spool_ratio: q.spool_ratio as f64,
        calibration_ratio: q.calibration_ratio as f64,
        destination: q.destination.as_ref().map(map_loc),
        eta_seconds: q.eta_seconds.map(|v| v as f64),
        remaining_distance_m: q.remaining_distance_m,
    }
}

fn map_actor(
    a: &pb::ActorFrame,
    latched: Option<ContractDetails>,
) -> (Option<ActorFrame>, Option<ContractDetails>) {
    let vitals = a.vitals.as_ref().map(map_vitals).unwrap_or(ActorVitals {
        health: Gauge { current: 0.0, max: 0.0 },
        oxygen: Gauge { current: 0.0, max: 0.0 },
        hunger: Gauge { current: 0.0, max: 0.0 },
        thirst: Gauge { current: 0.0, max: 0.0 },
        body_temperature: Gauge { current: 0.0, max: 0.0 },
        heart_rate: 0.0,
        gravity: 0.0,
        pressure: 0.0,
        intoxication_level: 0,
    });
    let (state, next) = match a.state.as_ref() {
        Some(s) => {
            let (sit, latch) = map_actor_state(s, latched);
            (Some(sit), latch)
        }
        None => (None, latched),
    };
    (
        Some(ActorFrame {
            vitals,
            state,
            environment: a.environment.as_ref().map(|e| ActorEnvironment {
                external_temperature: e.external_temperature as f64,
                ambient_radiation_rate: e.ambient_radiation_rate as f64,
                breathable_atmosphere: e.breathable_atmosphere,
            }),
        }),
        next,
    )
}

fn map_vitals(v: &pb::ActorVitals) -> ActorVitals {
    ActorVitals {
        health: v.health.as_ref().map(map_gauge).unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        oxygen: v.oxygen.as_ref().map(map_gauge).unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        hunger: v.hunger.as_ref().map(map_gauge).unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        thirst: v.thirst.as_ref().map(map_gauge).unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        body_temperature: v
            .body_temperature
            .as_ref()
            .map(map_gauge)
            .unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        heart_rate: v.heart_rate as f64,
        gravity: v.gravity as f64,
        pressure: v.pressure as f64,
        intoxication_level: v.intoxication_level,
    }
}

fn map_actor_state(
    s: &pb::ActorState,
    latched: Option<ContractDetails>,
) -> (ActorSituation, Option<ContractDetails>) {
    let (tracked, next) = match s.tracked_contract.as_ref() {
        Some(c) => {
            let details = c.details.as_ref().map(map_contract).or(latched.clone());
            (
                Some(TrackedContract {
                    revision: c.revision,
                    details: details.clone(),
                }),
                details,
            )
        }
        None => (None, None),
    };
    (
        ActorSituation {
            locomotion: enum_name::<pb::ActorLocomotionState>(s.locomotion),
            crew_role: enum_name::<pb::ActorCrewRole>(s.crew_role),
            seat_name: s.seat_name.clone(),
            uec_balance: s.uec_balance,
            operator_mode: s.operator_mode.map(enum_name::<pb::ActorOperatorMode>),
            crime_stat: s.crime_stat,
            player_name: s.player_name.clone(),
            location: s.location.as_ref().map(|l| ActorLocation {
                hierarchy: l.hierarchy.iter().map(map_loc).collect(),
                jurisdiction: l.jurisdiction.as_ref().map(map_loc),
                armistice_zone: l.armistice_zone,
            }),
            tracked_contract: tracked,
        },
        next,
    )
}

fn map_contract(d: &pb::ContractDetails) -> ContractDetails {
    ContractDetails {
        contract_id: d.contract_id.clone(),
        title: d.title.clone(),
        giver_name: d.giver_name.clone(),
        current_objective: d.current_objective.as_ref().map(|o| o.text.clone()),
        objectives_completed: d.objectives_completed,
        objectives_total: d.objectives_total,
        ends_at_unix_ms: d.ends_at_unix_ms,
    }
}

fn map_weapons(w: &pb::WeaponsFrame) -> WeaponsFrame {
    WeaponsFrame {
        settings: w.settings.as_ref().map(|s| WeaponsSettings {
            fallback_convergence_distance: s.fallback_convergence_distance,
            magnified_ui: s.magnified_ui,
            precision_lines: s.precision_lines,
            staggered_fire: s.staggered_fire,
            use_lag_pips: s.use_lag_pips,
            use_single_pips: s.use_single_pips,
            use_fading_pips: s.use_fading_pips,
            gimbals_locked: s.gimbals_locked,
        }),
        preset_index: w.preset_index,
        preset_name: w.preset_name.clone(),
        weapons: w
            .weapons
            .iter()
            .map(|x| WeaponState {
                name: x.name.clone(),
                is_powered: x.is_powered,
                ready_to_fire: x.ready_to_fire,
                contained_in_preset: x.contained_in_preset,
            })
            .collect(),
        countermeasures: w
            .countermeasures
            .iter()
            .map(|c| CountermeasureState {
                cm_type: enum_name::<pb::countermeasures::CountermeasureType>(c.r#type),
                amount: c.amount,
            })
            .collect(),
    }
}

fn map_events(e: &pb::EventsFrame) -> EventsFrame {
    EventsFrame {
        events: e
            .events
            .iter()
            .map(|ev| enum_name::<pb::game_event::GameEventType>(ev.r#type))
            .collect(),
    }
}

fn map_ff(f: &pb::ForceFeedbackFrame) -> ForceFeedbackFrame {
    ForceFeedbackFrame {
        angular: f.angular.as_ref().map(map_axes),
        linear: f.linear.as_ref().map(map_axes),
        gunfire: f.gunfire as f64,
        stick_shaker: f.stick_shaker as f64,
    }
}

fn map_axes(a: &pb::FeedbackAxes) -> FeedbackAxes {
    FeedbackAxes {
        x: map_axis(a.x.as_ref()),
        y: map_axis(a.y.as_ref()),
        z: map_axis(a.z.as_ref()),
    }
}

fn map_axis(a: Option<&pb::AxisFeedback>) -> AxisFeedback {
    a.map(|x| AxisFeedback {
        resistance: x.resistance as f64,
        damping: x.damping as f64,
    })
    .unwrap_or(AxisFeedback {
        resistance: 0.0,
        damping: 0.0,
    })
}

fn map_annunciators(a: &pb::VehicleAnnunciator) -> VehicleAnnunciator {
    VehicleAnnunciator {
        pwr: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.pwr),
        wpn: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.wpn),
        thr: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.thr),
        shld: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.shld),
        cool: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.cool),
        qdrv: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.qdrv),
        radr: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.radr),
        prox: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.prox),
        hit: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.hit),
        misl: enum_name::<pb::vehicle_annunciator::AnnunciatorState>(a.misl),
    }
}

fn map_loc(l: &pb::LocationName) -> LocationName {
    LocationName {
        id: l.id.clone(),
        display_name: l.display_name.clone(),
    }
}

fn map_gauge(g: &pb::Gauge) -> Gauge {
    Gauge {
        current: g.current as f64,
        max: g.max as f64,
    }
}

fn avail(a: Option<&pb::Availability>) -> Availability {
    a.map(|x| Availability {
        enabled: x.enabled,
        active: x.active,
    })
    .unwrap_or_else(Availability::off)
}

fn enum_name<E>(v: i32) -> String
where
    E: TryFrom<i32> + NamedEnum,
{
    E::try_from(v)
        .map(|e| e.str_name().to_string())
        .unwrap_or_else(|_| format!("UNKNOWN({v})"))
}

trait NamedEnum {
    fn str_name(&self) -> &'static str;
}

macro_rules! named {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl NamedEnum for $ty {
                fn str_name(&self) -> &'static str {
                    Self::as_str_name(self)
                }
            }
        )+
    };
}

named!(
    pb::GameState,
    pb::VehicleType,
    pb::VehicleComponentDeploymentState,
    pb::VehicleMasterMode,
    pb::QuantumTravelState,
    pb::ActorLocomotionState,
    pb::ActorCrewRole,
    pb::ActorOperatorMode,
    pb::TriggerGameActionStatus,
    pb::vehicle_door_state::DoorOpenState,
    pb::vehicle_door_state::DoorLockState,
    pb::vehicle_annunciator::AnnunciatorState,
    pb::countermeasures::CountermeasureType,
    pb::game_event::GameEventType,
);

pub fn trigger_status_name(v: i32) -> String {
    enum_name::<pb::TriggerGameActionStatus>(v)
}

//! Map official `TelemetryStreamResponse` fields onto StarCore's snapshot.
//! Only documented 5.0.4 paths are copied. Optional groups stay `None` when absent.

use starcore_core::telemetry::{
    empty_flight_settings, ActorEnvironment, ActorFrame, ActorLocation, ActorSituation, ActorVitals, Availability,
    AxisFeedback, ContractDetails, ContractObjective, CountermeasureState, EventsFrame, FeedbackAxes,
    ForceFeedbackFrame, FrameHeader, GameDebugInfo, GameEvent, GameFrame, Gauge, LocationName, NetworkStats,
    ServerPerformance, TelemetryMeta, TelemetrySnapshot, TelemetrySource, TrackedContract, TurretFrame,
    VehicleAnnunciator, VehicleDoorState, VehicleFlight, VehicleFlightInstruments, VehicleFlightSettings,
    VehicleFlightState, VehicleFrame, VehicleMasterModeState, VehiclePowerState, VehicleQuantumTravel, VehicleShields,
    VehicleState, VehicleThrusterBoost, VideoMemory, WeaponState, WeaponsFrame, WeaponsSettings,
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
        debug: g.debug.as_ref().map(map_debug),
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
    let instruments = f
        .instruments
        .as_ref()
        .map(map_instruments)
        .unwrap_or(VehicleFlightInstruments {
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
        transformation: s.transformation.map(enum_name::<pb::VehicleComponentDeploymentState>),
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

fn map_actor(a: &pb::ActorFrame, latched: Option<ContractDetails>) -> (Option<ActorFrame>, Option<ContractDetails>) {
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
        health: v
            .health
            .as_ref()
            .map(map_gauge)
            .unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        oxygen: v
            .oxygen
            .as_ref()
            .map(map_gauge)
            .unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        hunger: v
            .hunger
            .as_ref()
            .map(map_gauge)
            .unwrap_or(Gauge { current: 0.0, max: 0.0 }),
        thirst: v
            .thirst
            .as_ref()
            .map(map_gauge)
            .unwrap_or(Gauge { current: 0.0, max: 0.0 }),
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

fn map_actor_state(s: &pb::ActorState, latched: Option<ContractDetails>) -> (ActorSituation, Option<ContractDetails>) {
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
        current_objective: d
            .current_objective
            .as_ref()
            .map(|o| ContractObjective { text: o.text.clone() }),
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

fn map_debug(d: &pb::GameDebugInfo) -> GameDebugInfo {
    GameDebugInfo {
        fps: d.fps as f64,
        frame_time_ms: d.frame_time_ms as f64,
        main_thread_ms: d.main_thread_ms as f64,
        render_thread_ms: d.render_thread_ms as f64,
        gpu_ms: d.gpu_ms.map(|v| v as f64),
        vram: d.vram.as_ref().map(|v| VideoMemory {
            used_mb: v.used_mb,
            budget_mb: v.budget_mb,
        }),
        network: d.network.as_ref().map(|n| NetworkStats {
            ping_ms: n.ping_ms as f64,
            packet_loss_percent: n.packet_loss_percent as f64,
            bits_per_second_in: n.bits_per_second_in,
            bits_per_second_out: n.bits_per_second_out,
        }),
        server: d.server.as_ref().map(|s| ServerPerformance {
            fps: s.fps as f64,
            min_frame_time_ms: s.min_frame_time_ms as f64,
            max_frame_time_ms: s.max_frame_time_ms as f64,
            hitch_count: s.hitch_count,
        }),
        universe_time_unix_ms: d.universe_time_unix_ms,
        shard_id: d.shard_id.clone(),
        shard_name: d.shard_name.clone(),
    }
}

fn map_events(e: &pb::EventsFrame) -> EventsFrame {
    EventsFrame {
        events: e
            .events
            .iter()
            .map(|ev| GameEvent {
                event_type: enum_name::<pb::game_event::GameEventType>(ev.r#type),
            })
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

#[cfg(test)]
mod coverage_tests {
    use super::*;
    use starcore_core::telemetry::FieldValue;

    fn avail(enabled: bool, active: bool) -> pb::Availability {
        pb::Availability { enabled, active }
    }

    fn loc(id: &str, name: &str) -> pb::LocationName {
        pb::LocationName {
            id: id.into(),
            display_name: name.into(),
        }
    }

    fn axis(resistance: f32, damping: f32) -> pb::AxisFeedback {
        pb::AxisFeedback { resistance, damping }
    }

    fn rich_frame() -> pb::TelemetryStreamResponse {
        pb::TelemetryStreamResponse {
            header: Some(pb::FrameHeader {
                sequence: 9,
                game_time_unix_ms: 1_700_000_000_000,
            }),
            game: Some(pb::GameFrame {
                state: pb::GameState::InGame as i32,
                menu_open: false,
                game_mode: "SC_Default".into(),
                debug: Some(pb::GameDebugInfo {
                    fps: 60.0,
                    frame_time_ms: 16.6,
                    main_thread_ms: 8.0,
                    render_thread_ms: 7.0,
                    gpu_ms: Some(5.5),
                    vram: Some(pb::VideoMemory {
                        used_mb: 2048,
                        budget_mb: 8192,
                    }),
                    network: Some(pb::NetworkStats {
                        ping_ms: 32.0,
                        packet_loss_percent: 0.5,
                        bits_per_second_in: 1000,
                        bits_per_second_out: 2000,
                    }),
                    server: Some(pb::ServerPerformance {
                        fps: 30.0,
                        min_frame_time_ms: 10.0,
                        max_frame_time_ms: 40.0,
                        hitch_count: 2,
                    }),
                    universe_time_unix_ms: 99,
                    shard_id: Some("shard-a".into()),
                    shard_name: Some("Pyro".into()),
                }),
            }),
            vehicle: Some(pb::VehicleFrame {
                state: Some(pb::VehicleState {
                    name: "RSI Aurora Mk I MR".into(),
                    class_name: "RSI_Aurora_MR".into(),
                    manufacturer: "Roberts Space Industries".into(),
                    r#type: pb::VehicleType::Spaceship as i32,
                    lights_enabled: true,
                    health: Some(0.9),
                    flight: Some(pb::VehicleFlight {
                        state: Some(pb::VehicleFlightState {
                            is_landed: false,
                            gear: None,
                            vtol: None,
                            transformation: None,
                        }),
                        settings: Some(pb::VehicleFlightSettings {
                            ifcs_coupled: Some(avail(true, true)),
                            ifcs_esp: Some(avail(true, false)),
                            ifcs_gravity_compensation: Some(avail(true, true)),
                            ifcs_g_safe: Some(avail(true, true)),
                            ifcs_cruise_mode: Some(avail(true, false)),
                            ifcs_spacebreak_enables_boost: true,
                            ifcs_speed_limiter: Some(avail(true, false)),
                            ifcs_proximity_assist: Some(avail(true, false)),
                            ifcs_proximity_assist_landing: Some(avail(true, true)),
                            ifcs_stability: Some(avail(true, true)),
                            ifcs_core: Some(avail(true, true)),
                            advanced_hud_enabled_scm: true,
                            advanced_hud_enabled_nav: false,
                            advanced_hud_labels: true,
                            course_prediction: false,
                            ifcs_wind_compensation: Some(avail(true, false)),
                            ifcs_g_safe_disabled_by_boost: true,
                            ifcs_command_behaviour: Some(avail(false, false)),
                            flight_light_amplification: true,
                        }),
                        instruments: Some(pb::VehicleFlightInstruments {
                            speed: 80.0,
                            hydrogen_fuel: 0.5,
                            quantum_fuel: Some(0.4),
                            g_meter: Some(pb::Gauge { current: 1.2, max: 4.0 }),
                            boost: Some(pb::VehicleThrusterBoost {
                                engaged: true,
                                output: 0.8,
                                reserves: 0.3,
                                critical: false,
                            }),
                            altitude: Some(100.0),
                            radar_altitude: 90.0,
                            vertical_speed_indicator: 1.0,
                            atmospheric_density: 1.1,
                            heading: 12.0,
                        }),
                    }),
                    doors: None,
                    annunciators: None,
                    power: Some(pb::VehiclePowerState {
                        powerplants: true,
                        engines: true,
                        weapons: true,
                        coolers: true,
                        life_support: true,
                        gravity_generators: false,
                        sensors: true,
                        shield_generators: true,
                        shield_emitters: true,
                    }),
                    shields: Some(pb::VehicleShields {
                        level: 0.8,
                        faces: vec![0.9, 0.8, 0.7, 0.6],
                    }),
                    master_mode: None,
                    quantum_travel: Some(pb::VehicleQuantumTravel {
                        state: pb::QuantumTravelState::Aligning as i32,
                        spool_ratio: 0.4,
                        calibration_ratio: 0.2,
                        destination: Some(loc("hurston", "Hurston")),
                        eta_seconds: Some(12.0),
                        remaining_distance_m: Some(1_000.0),
                    }),
                }),
            }),
            actor: Some(pb::ActorFrame {
                vitals: Some(pb::ActorVitals {
                    health: Some(pb::Gauge {
                        current: 100.0,
                        max: 100.0,
                    }),
                    oxygen: Some(pb::Gauge {
                        current: 90.0,
                        max: 100.0,
                    }),
                    hunger: Some(pb::Gauge {
                        current: 80.0,
                        max: 100.0,
                    }),
                    thirst: Some(pb::Gauge {
                        current: 70.0,
                        max: 100.0,
                    }),
                    body_temperature: Some(pb::Gauge {
                        current: 37.0,
                        max: 42.0,
                    }),
                    heart_rate: 72.0,
                    gravity: 1.0,
                    pressure: 1.0,
                    intoxication_level: 1,
                }),
                state: Some(pb::ActorState {
                    locomotion: pb::ActorLocomotionState::Seated as i32,
                    crew_role: pb::ActorCrewRole::Pilot as i32,
                    seat_name: "Pilot".into(),
                    uec_balance: 12_345,
                    operator_mode: Some(pb::ActorOperatorMode::Flight as i32),
                    location: Some(pb::ActorLocation {
                        hierarchy: vec![loc("stanton", "Stanton"), loc("hurston", "Hurston")],
                        jurisdiction: Some(loc("uee", "UEE")),
                        armistice_zone: true,
                    }),
                    tracked_contract: Some(pb::ActorContract {
                        revision: 3,
                        details: Some(pb::ContractDetails {
                            contract_id: "cid".into(),
                            title: "Deliver boxes".into(),
                            giver_name: "Covalex".into(),
                            current_objective: Some(pb::ContractObjective {
                                text: "Deliver 3/5 boxes to Area18".into(),
                            }),
                            objectives_completed: 1,
                            objectives_total: 3,
                            ends_at_unix_ms: Some(1_800_000_000_000),
                        }),
                    }),
                    crime_stat: 2,
                    player_name: "GERARD".into(),
                }),
                environment: Some(pb::ActorEnvironment {
                    external_temperature: 21.0,
                    ambient_radiation_rate: 0.1,
                    breathable_atmosphere: true,
                }),
            }),
            weapons: Some(pb::WeaponsFrame {
                settings: Some(pb::WeaponsSettings {
                    fallback_convergence_distance: true,
                    magnified_ui: false,
                    precision_lines: true,
                    staggered_fire: false,
                    use_lag_pips: true,
                    use_single_pips: false,
                    use_fading_pips: true,
                    gimbals_locked: false,
                }),
                preset_index: 1,
                preset_name: "All Weapons".into(),
                weapons: vec![
                    pb::WeaponState {
                        name: "CF-227".into(),
                        is_powered: true,
                        ready_to_fire: true,
                        contained_in_preset: true,
                    },
                    pb::WeaponState {
                        name: "S3".into(),
                        is_powered: false,
                        ready_to_fire: false,
                        contained_in_preset: false,
                    },
                ],
                countermeasures: vec![pb::Countermeasures {
                    r#type: pb::countermeasures::CountermeasureType::Decoy as i32,
                    amount: 12,
                }],
            }),
            events: Some(pb::EventsFrame {
                events: vec![pb::GameEvent {
                    r#type: pb::game_event::GameEventType::ActorSpawn as i32,
                }],
            }),
            force_feedback: Some(pb::ForceFeedbackFrame {
                angular: Some(pb::FeedbackAxes {
                    x: Some(axis(0.1, 0.2)),
                    y: Some(axis(0.3, 0.4)),
                    z: Some(axis(0.5, 0.6)),
                }),
                linear: Some(pb::FeedbackAxes {
                    x: Some(axis(0.01, 0.02)),
                    y: Some(axis(0.03, 0.04)),
                    z: Some(axis(0.05, 0.06)),
                }),
                gunfire: 0.7,
                stick_shaker: 0.2,
            }),
            turret: Some(pb::TurretFrame {
                light_amplification: true,
            }),
        }
    }

    fn num(snap: &TelemetrySnapshot, path: &str) -> f64 {
        match snap.get_field(path) {
            Some(FieldValue::Number(n)) => n,
            other => panic!("{path}: expected number, got {other:?}"),
        }
    }

    fn bool(snap: &TelemetrySnapshot, path: &str) -> bool {
        match snap.get_field(path) {
            Some(FieldValue::Bool(b)) => b,
            other => panic!("{path}: expected bool, got {other:?}"),
        }
    }

    fn text(snap: &TelemetrySnapshot, path: &str) -> String {
        match snap.get_field(path) {
            Some(FieldValue::String(s)) => s,
            other => panic!("{path}: expected string, got {other:?}"),
        }
    }

    #[test]
    fn maps_debug_vram_network_server() {
        let (snap, _) = map_frame(&rich_frame(), None);
        let d = snap.game.debug.as_ref().expect("debug");
        assert_eq!(d.vram.as_ref().unwrap().used_mb, 2048);
        assert_eq!(d.vram.as_ref().unwrap().budget_mb, 8192);
        assert!((d.network.as_ref().unwrap().ping_ms - 32.0).abs() < 1e-6);
        assert_eq!(d.network.as_ref().unwrap().bits_per_second_out, 2000);
        assert_eq!(d.server.as_ref().unwrap().hitch_count, 2);
        assert_eq!(d.shard_name.as_deref(), Some("Pyro"));
        assert_eq!(num(&snap, "game.debug.vram.used_mb"), 2048.0);
        assert!((num(&snap, "game.debug.network.ping_ms") - 32.0).abs() < 1e-5);
        assert_eq!(num(&snap, "game.debug.server.hitch_count"), 2.0);
    }

    #[test]
    fn maps_ifcs_enabled_flags_and_hud_settings() {
        let (snap, _) = map_frame(&rich_frame(), None);
        let s = snap
            .vehicle
            .as_ref()
            .unwrap()
            .state
            .flight
            .as_ref()
            .unwrap()
            .settings
            .clone();
        assert!(s.ifcs_esp.enabled && !s.ifcs_esp.active);
        assert!(s.ifcs_spacebreak_enables_boost);
        assert!(s.advanced_hud_enabled_scm);
        assert!(!s.advanced_hud_enabled_nav);
        assert!(s.flight_light_amplification);
        assert!(!s.ifcs_command_behaviour.enabled);
        assert!(bool(&snap, "vehicle.state.flight.settings.ifcs_esp.enabled"));
        assert!(!bool(&snap, "vehicle.state.flight.settings.ifcs_esp.active"));
        assert!(bool(
            &snap,
            "vehicle.state.flight.settings.ifcs_g_safe_disabled_by_boost"
        ));
    }

    #[test]
    fn maps_weapons_settings_lists_events_and_ff_axes() {
        let (snap, _) = map_frame(&rich_frame(), None);
        let w = snap.weapons.as_ref().unwrap();
        assert!(w.settings.as_ref().unwrap().precision_lines);
        assert_eq!(w.preset_index, 1);
        assert_eq!(w.weapons.len(), 2);
        assert_eq!(w.weapons[0].name, "CF-227");
        assert_eq!(w.countermeasures[0].amount, 12);
        assert_eq!(w.countermeasures[0].cm_type, "COUNTERMEASURE_TYPE_DECOY");
        assert_eq!(
            snap.events.as_ref().unwrap().events[0].event_type,
            "GAME_EVENT_TYPE_ACTOR_SPAWN"
        );
        let ff = snap.force_feedback.as_ref().unwrap();
        assert!((ff.angular.as_ref().unwrap().x.resistance - 0.1).abs() < 1e-6);
        assert!((ff.linear.as_ref().unwrap().z.damping - 0.06).abs() < 1e-6);
        assert_eq!(text(&snap, "weapons.weapons.0.name"), "CF-227");
        assert!(bool(&snap, "weapons.weapons.0.ready_to_fire"));
        assert_eq!(
            text(&snap, "weapons.countermeasures.0.type"),
            "COUNTERMEASURE_TYPE_DECOY"
        );
        assert_eq!(text(&snap, "events.events.0.type"), "GAME_EVENT_TYPE_ACTOR_SPAWN");
        assert!((num(&snap, "force_feedback.angular.y.damping") - 0.4).abs() < 1e-5);
        assert!(bool(&snap, "turret.light_amplification"));
    }

    #[test]
    fn maps_contract_and_location_detail() {
        let (snap, latch) = map_frame(&rich_frame(), None);
        let sit = snap.actor.as_ref().unwrap().state.as_ref().unwrap();
        let loc = sit.location.as_ref().unwrap();
        assert_eq!(loc.hierarchy.len(), 2);
        assert_eq!(loc.hierarchy[1].display_name, "Hurston");
        assert!(loc.armistice_zone);
        let details = sit.tracked_contract.as_ref().unwrap().details.as_ref().unwrap();
        assert_eq!(
            details.current_objective.as_ref().unwrap().text,
            "Deliver 3/5 boxes to Area18"
        );
        assert_eq!(latch.as_ref().unwrap().title, "Deliver boxes");
        assert_eq!(text(&snap, "actor.state.location.hierarchy.0.id"), "stanton");
        assert_eq!(
            text(&snap, "actor.state.tracked_contract.details.current_objective.text"),
            "Deliver 3/5 boxes to Area18"
        );
        assert_eq!(text(&snap, "actor.state.location.jurisdiction.display_name"), "UEE");
        assert_eq!(text(&snap, "vehicle.state.quantum_travel.destination.id"), "hurston");
        assert!((num(&snap, "vehicle.state.flight.instruments.g_meter.current") - 1.2).abs() < 1e-5);
        assert!(bool(&snap, "vehicle.state.power.powerplants"));
    }
}

//! Official Telemetry API 5.0.4 field catalog.
//!
//! Paths match protobuf leaves under `TelemetryStreamResponse`. Nested messages
//! (`Gauge`, `Availability`, `LocationName`, `AxisFeedback`) are expanded to
//! scalars. Repeated `vehicle.state.shields.faces` uses documented indices 0–3
//! (Front, Back, Left, Right). Other repeated groups are expanded from live
//! snapshot length. Optional groups missing in a frame stay unavailable.

use super::{FieldDescriptor, FieldType, TelemetrySnapshot};

/// Static catalog: every documented scalar/enum/bool plus shield faces 0–3.
/// StarCore `meta.*` keys are included for Explorer connection state.
pub fn field_catalog() -> Vec<FieldDescriptor> {
    let mut c = Vec::with_capacity(200);
    push_header(&mut c);
    push_game(&mut c);
    push_vehicle(&mut c);
    push_weapons_static(&mut c);
    push_actor(&mut c);
    push_force_feedback(&mut c);
    c.push(desc(
        "turret.light_amplification",
        FieldType::Bool,
        None,
        "Turret night vision (present when operating a manned turret)",
        false,
    ));
    push_meta(&mut c);
    c
}

/// `field_catalog()` plus indexed rows for live list length.
pub fn field_catalog_for(snap: Option<&TelemetrySnapshot>) -> Vec<FieldDescriptor> {
    let mut rows = field_catalog();
    if let Some(snap) = snap {
        expand_live_lists(&mut rows, snap);
    }
    rows
}

pub fn is_known_sim_path(path: &str) -> bool {
    field_catalog().iter().any(|f| f.path == path && f.simulated)
}

/// True when `path` is a live-indexed repeated leaf (not the static shield faces).
pub fn is_live_indexed_path(path: &str) -> bool {
    live_indexed_kind(path).is_some()
}

fn live_indexed_kind(path: &str) -> Option<&'static str> {
    let parts: Vec<&str> = path.split('.').collect();
    match parts.as_slice() {
        ["weapons", "weapons", idx, _] if is_index(idx) => Some("weapon"),
        ["weapons", "countermeasures", idx, _] if is_index(idx) => Some("countermeasure"),
        ["events", "events", idx, "type"] if is_index(idx) => Some("event"),
        ["actor", "state", "location", "hierarchy", idx, _] if is_index(idx) => Some("hierarchy"),
        _ => None,
    }
}

fn is_index(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn expand_live_lists(rows: &mut Vec<FieldDescriptor>, snap: &TelemetrySnapshot) {
    rows.retain(|f| !is_live_indexed_path(&f.path));
    if let Some(w) = &snap.weapons {
        for i in 0..w.weapons.len() {
            push_weapon_row(rows, i);
        }
        for i in 0..w.countermeasures.len() {
            push_countermeasure_row(rows, i);
        }
    }
    if let Some(e) = &snap.events {
        for i in 0..e.events.len() {
            rows.push(desc(
                &format!("events.events.{i}.type"),
                FieldType::Enum,
                None,
                &format!("GameEventType at index {i} (since last frame)"),
                false,
            ));
        }
    }
    if let Some(hier) = snap
        .actor
        .as_ref()
        .and_then(|a| a.state.as_ref())
        .and_then(|s| s.location.as_ref())
    {
        for i in 0..hier.hierarchy.len() {
            push_location(
                rows,
                &format!("actor.state.location.hierarchy.{i}"),
                &format!("Star map hierarchy[{i}]"),
            );
        }
    }
}

fn push_header(c: &mut Vec<FieldDescriptor>) {
    c.push(desc(
        "header.sequence",
        FieldType::Number,
        None,
        "Frame sequence number",
        false,
    ));
    c.push(desc(
        "header.game_time_unix_ms",
        FieldType::Number,
        Some("ms"),
        "Server-synced game clock (Unix ms)",
        false,
    ));
}

fn push_game(c: &mut Vec<FieldDescriptor>) {
    c.push(desc(
        "game.state",
        FieldType::Enum,
        None,
        "Official GameState enum name",
        true,
    ));
    c.push(desc("game.menu_open", FieldType::Bool, None, "Pause menu open", true));
    c.push(desc(
        "game.game_mode",
        FieldType::String,
        None,
        "Active game mode id (e.g. SC_Default)",
        true,
    ));
    c.push(desc(
        "game.debug.fps",
        FieldType::Number,
        None,
        "Client FPS (only while Game Telemetry Debug Info is on)",
        false,
    ));
    c.push(desc(
        "game.debug.frame_time_ms",
        FieldType::Number,
        Some("ms"),
        "Real frame time, averaged over recent frames",
        false,
    ));
    c.push(desc(
        "game.debug.main_thread_ms",
        FieldType::Number,
        Some("ms"),
        "Main thread time without GPU wait",
        false,
    ));
    c.push(desc(
        "game.debug.render_thread_ms",
        FieldType::Number,
        Some("ms"),
        "Render thread time",
        false,
    ));
    c.push(desc(
        "game.debug.gpu_ms",
        FieldType::Number,
        Some("ms"),
        "GPU frame time (unset when the renderer reports none)",
        false,
    ));
    c.push(desc(
        "game.debug.vram.used_mb",
        FieldType::Number,
        Some("MiB"),
        "Dedicated video memory in use",
        false,
    ));
    c.push(desc(
        "game.debug.vram.budget_mb",
        FieldType::Number,
        Some("MiB"),
        "Video memory budget reported by the driver",
        false,
    ));
    c.push(desc(
        "game.debug.network.ping_ms",
        FieldType::Number,
        Some("ms"),
        "Round-trip time of the last ping",
        false,
    ));
    c.push(desc(
        "game.debug.network.packet_loss_percent",
        FieldType::Number,
        Some("%"),
        "Lost sent packets over the recent window",
        false,
    ));
    c.push(desc(
        "game.debug.network.bits_per_second_in",
        FieldType::Number,
        Some("bit/s"),
        "Received data rate",
        false,
    ));
    c.push(desc(
        "game.debug.network.bits_per_second_out",
        FieldType::Number,
        Some("bit/s"),
        "Sent data rate",
        false,
    ));
    c.push(desc(
        "game.debug.server.fps",
        FieldType::Number,
        None,
        "Mean server frames per second",
        false,
    ));
    c.push(desc(
        "game.debug.server.min_frame_time_ms",
        FieldType::Number,
        Some("ms"),
        "Shortest server frame time",
        false,
    ));
    c.push(desc(
        "game.debug.server.max_frame_time_ms",
        FieldType::Number,
        Some("ms"),
        "Longest server frame time",
        false,
    ));
    c.push(desc(
        "game.debug.server.hitch_count",
        FieldType::Number,
        None,
        "Server frames that took longer than the maximum time step",
        false,
    ));
    c.push(desc(
        "game.debug.universe_time_unix_ms",
        FieldType::Number,
        Some("ms"),
        "In-game universe clock (Unix ms)",
        false,
    ));
    c.push(desc(
        "game.debug.shard_id",
        FieldType::String,
        None,
        "Shard id the client is connected to",
        false,
    ));
    c.push(desc(
        "game.debug.shard_name",
        FieldType::String,
        None,
        "Display name of the connected shard",
        false,
    ));
}

fn push_vehicle(c: &mut Vec<FieldDescriptor>) {
    c.push(desc(
        "vehicle.state.name",
        FieldType::String,
        None,
        "Localized vehicle display name",
        true,
    ));
    c.push(desc(
        "vehicle.state.class_name",
        FieldType::String,
        None,
        "Internal vehicle class name",
        true,
    ));
    c.push(desc(
        "vehicle.state.manufacturer",
        FieldType::String,
        None,
        "Localized manufacturer",
        true,
    ));
    c.push(desc(
        "vehicle.state.type",
        FieldType::Enum,
        None,
        "Official VehicleType enum name",
        true,
    ));
    c.push(desc(
        "vehicle.state.lights_enabled",
        FieldType::Bool,
        None,
        "External lights",
        true,
    ));
    c.push(desc(
        "vehicle.state.health",
        FieldType::Number,
        Some("ratio"),
        "Overall vehicle health 0.0–1.0",
        true,
    ));
    c.push(desc(
        "vehicle.state.doors.open_state",
        FieldType::Enum,
        None,
        "VehicleDoorState.DoorOpenState",
        false,
    ));
    c.push(desc(
        "vehicle.state.doors.lock_state",
        FieldType::Enum,
        None,
        "VehicleDoorState.DoorLockState",
        false,
    ));
    for (field, label) in [
        ("pwr", "Power"),
        ("wpn", "Weapon"),
        ("thr", "Thruster"),
        ("shld", "Shield"),
        ("cool", "Cooling"),
        ("qdrv", "Quantum drive"),
        ("radr", "Radar / sensors"),
        ("prox", "Proximity alert"),
        ("hit", "Incoming projectile hit"),
        ("misl", "Incoming missile warning"),
    ] {
        c.push(desc(
            &format!("vehicle.state.annunciators.{field}"),
            FieldType::Enum,
            None,
            &format!("{label} warning-panel AnnunciatorState"),
            false,
        ));
    }
    c.push(desc(
        "vehicle.state.flight.state.is_landed",
        FieldType::Bool,
        None,
        "Vehicle resting on a surface",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.state.gear",
        FieldType::Enum,
        None,
        "Landing gear VehicleComponentDeploymentState",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.state.vtol",
        FieldType::Enum,
        None,
        "VTOL VehicleComponentDeploymentState",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.state.transformation",
        FieldType::Enum,
        None,
        "Vehicle transformation VehicleComponentDeploymentState",
        false,
    ));
    push_flight_settings(c);
    push_instruments(c);
    for (field, label) in [
        ("powerplants", "Powerplant reactors"),
        ("engines", "Main engines"),
        ("weapons", "Weapon systems"),
        ("coolers", "Cooling systems"),
        ("life_support", "Life support"),
        ("gravity_generators", "Gravity generators"),
        ("sensors", "Radar and sensor arrays"),
        ("shield_generators", "Shield generators"),
        ("shield_emitters", "Shield emitters"),
    ] {
        c.push(desc(
            &format!("vehicle.state.power.{field}"),
            FieldType::Bool,
            None,
            &format!("{label} power toggle"),
            false,
        ));
    }
    c.push(desc(
        "vehicle.state.shields.level",
        FieldType::Number,
        Some("ratio"),
        "Overall shield level 0.0–1.0",
        true,
    ));
    for (i, face) in ["Front", "Back", "Left", "Right"].iter().enumerate() {
        c.push(desc(
            &format!("vehicle.state.shields.faces.{i}"),
            FieldType::Number,
            Some("ratio"),
            &format!("Shield face {face}"),
            true,
        ));
    }
    c.push(desc(
        "vehicle.state.master_mode.mode",
        FieldType::Enum,
        None,
        "VehicleMasterMode enum name",
        false,
    ));
    c.push(desc(
        "vehicle.state.master_mode.spooled",
        FieldType::Bool,
        None,
        "False while spooling into the current master mode",
        false,
    ));
    c.push(desc(
        "vehicle.state.quantum_travel.state",
        FieldType::Enum,
        None,
        "QuantumTravelState enum name",
        false,
    ));
    c.push(desc(
        "vehicle.state.quantum_travel.spool_ratio",
        FieldType::Number,
        Some("ratio"),
        "Quantum drive spool progress 0.0–1.0",
        false,
    ));
    c.push(desc(
        "vehicle.state.quantum_travel.calibration_ratio",
        FieldType::Number,
        Some("ratio"),
        "Calibration progress toward the target 0.0–1.0",
        false,
    ));
    push_location(
        c,
        "vehicle.state.quantum_travel.destination",
        "Quantum travel destination",
    );
    c.push(desc(
        "vehicle.state.quantum_travel.eta_seconds",
        FieldType::Number,
        Some("s"),
        "Seconds until planned arrival (while traveling)",
        false,
    ));
    c.push(desc(
        "vehicle.state.quantum_travel.remaining_distance_m",
        FieldType::Number,
        Some("m"),
        "Distance left along the travel path",
        false,
    ));
}

fn push_flight_settings(c: &mut Vec<FieldDescriptor>) {
    // (path suffix, description, simulated enabled, simulated active)
    let avail = [
        ("ifcs_coupled", "IFCS coupled", true, true),
        ("ifcs_esp", "Enhanced Stick Precision", false, false),
        ("ifcs_gravity_compensation", "Gravity compensation", false, false),
        ("ifcs_g_safe", "G-Safe", false, false),
        ("ifcs_cruise_mode", "Cruise control", false, false),
        ("ifcs_speed_limiter", "Speed limiter", false, false),
        ("ifcs_proximity_assist", "Proximity assist", false, false),
        (
            "ifcs_proximity_assist_landing",
            "Proximity assist (landing gear extended)",
            false,
            false,
        ),
        ("ifcs_stability", "Stability assist", false, false),
        ("ifcs_core", "IFCS core", false, false),
        ("ifcs_wind_compensation", "Wind compensation", false, false),
        (
            "ifcs_command_behaviour",
            "Command behaviour (control-surface stability)",
            false,
            false,
        ),
    ];
    for (name, label, sim_en, sim_act) in avail {
        let prefix = format!("vehicle.state.flight.settings.{name}");
        c.push(desc(
            &format!("{prefix}.enabled"),
            FieldType::Bool,
            None,
            &format!("{label} setting available"),
            sim_en,
        ));
        c.push(desc(
            &format!("{prefix}.active"),
            FieldType::Bool,
            None,
            &format!("{label} currently in effect"),
            sim_act,
        ));
    }
    c.push(desc(
        "vehicle.state.flight.settings.ifcs_spacebreak_enables_boost",
        FieldType::Bool,
        None,
        "Holding spacebrake also engages afterburner",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.settings.advanced_hud_enabled_scm",
        FieldType::Bool,
        None,
        "Advanced HUD elements in SCM mode",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.settings.advanced_hud_enabled_nav",
        FieldType::Bool,
        None,
        "Advanced HUD elements in NAV mode",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.settings.advanced_hud_labels",
        FieldType::Bool,
        None,
        "Additional target and waypoint labels on the HUD",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.settings.course_prediction",
        FieldType::Bool,
        None,
        "Predicted flight path indicator (larger ships)",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.settings.ifcs_g_safe_disabled_by_boost",
        FieldType::Bool,
        None,
        "G-Safe automatically disabled while afterburner is engaged",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.settings.flight_light_amplification",
        FieldType::Bool,
        None,
        "Night vision / light amplification on canopy and cockpit windows",
        false,
    ));
}

fn push_instruments(c: &mut Vec<FieldDescriptor>) {
    c.push(desc(
        "vehicle.state.flight.instruments.speed",
        FieldType::Number,
        Some("m/s"),
        "Current speed",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.hydrogen_fuel",
        FieldType::Number,
        Some("ratio"),
        "Hydrogen fuel 0.0–1.0",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.quantum_fuel",
        FieldType::Number,
        Some("ratio"),
        "Quantum fuel 0.0–1.0",
        true,
    ));
    push_gauge(
        c,
        "vehicle.state.flight.instruments.g_meter",
        "G-force (current / peak)",
        None,
        false,
        false,
    );
    c.push(desc(
        "vehicle.state.flight.instruments.boost.engaged",
        FieldType::Bool,
        None,
        "Afterburner engaged",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.boost.output",
        FieldType::Number,
        Some("ratio"),
        "Afterburner thrust output 0.0–1.0",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.boost.reserves",
        FieldType::Number,
        Some("ratio"),
        "Afterburner reserves 0.0–1.0",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.boost.critical",
        FieldType::Bool,
        None,
        "Boost reserves below critical threshold",
        false,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.altitude",
        FieldType::Number,
        Some("m"),
        "Altitude above sea level (near a planet)",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.radar_altitude",
        FieldType::Number,
        Some("m"),
        "Altitude above terrain",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.vertical_speed_indicator",
        FieldType::Number,
        Some("m/s"),
        "Climb/descent rate",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.atmospheric_density",
        FieldType::Number,
        Some("kg/m³"),
        "Atmospheric density",
        true,
    ));
    c.push(desc(
        "vehicle.state.flight.instruments.heading",
        FieldType::Number,
        Some("deg"),
        "Compass heading 0–360",
        true,
    ));
}

fn push_weapons_static(c: &mut Vec<FieldDescriptor>) {
    for (field, label) in [
        (
            "fallback_convergence_distance",
            "Fallback convergence distance when no target is locked",
        ),
        ("magnified_ui", "Magnified weapon UI overlay"),
        ("precision_lines", "Precision aiming indicator lines on the HUD"),
        ("staggered_fire", "Staggered fire — group weapons fire sequentially"),
        ("use_lag_pips", "Lag compensation pips"),
        ("use_single_pips", "Single pip — all weapons share one lead indicator"),
        ("use_fading_pips", "Fading pips based on hit probability"),
        ("gimbals_locked", "Gimbals locked forward"),
    ] {
        c.push(desc(
            &format!("weapons.settings.{field}"),
            FieldType::Bool,
            None,
            label,
            false,
        ));
    }
    c.push(desc(
        "weapons.preset_index",
        FieldType::Number,
        None,
        "Index of the active weapon preset group (0-based)",
        false,
    ));
    c.push(desc(
        "weapons.preset_name",
        FieldType::String,
        None,
        "Active weapon preset group name",
        false,
    ));
}

fn push_weapon_row(c: &mut Vec<FieldDescriptor>, i: usize) {
    let p = format!("weapons.weapons.{i}");
    c.push(desc(
        &format!("{p}.name"),
        FieldType::String,
        None,
        &format!("Weapon[{i}] display name"),
        false,
    ));
    c.push(desc(
        &format!("{p}.is_powered"),
        FieldType::Bool,
        None,
        &format!("Weapon[{i}] has power"),
        false,
    ));
    c.push(desc(
        &format!("{p}.ready_to_fire"),
        FieldType::Bool,
        None,
        &format!("Weapon[{i}] ready to fire"),
        false,
    ));
    c.push(desc(
        &format!("{p}.contained_in_preset"),
        FieldType::Bool,
        None,
        &format!("Weapon[{i}] included in the active preset group"),
        false,
    ));
}

fn push_countermeasure_row(c: &mut Vec<FieldDescriptor>, i: usize) {
    let p = format!("weapons.countermeasures.{i}");
    c.push(desc(
        &format!("{p}.type"),
        FieldType::Enum,
        None,
        &format!("Countermeasure[{i}] CountermeasureType"),
        false,
    ));
    c.push(desc(
        &format!("{p}.amount"),
        FieldType::Number,
        None,
        &format!("Countermeasure[{i}] charges remaining"),
        false,
    ));
}

fn push_actor(c: &mut Vec<FieldDescriptor>) {
    push_gauge(c, "actor.vitals.health", "Actor health", None, true, true);
    push_gauge(c, "actor.vitals.oxygen", "Blood oxygen", None, true, true);
    push_gauge(c, "actor.vitals.hunger", "Hunger", None, true, false);
    push_gauge(c, "actor.vitals.thirst", "Thirst", None, true, false);
    push_gauge(
        c,
        "actor.vitals.body_temperature",
        "Core body temperature",
        Some("°C"),
        true,
        false,
    );
    c.push(desc(
        "actor.vitals.heart_rate",
        FieldType::Number,
        Some("bpm"),
        "Heart rate",
        true,
    ));
    c.push(desc(
        "actor.vitals.gravity",
        FieldType::Number,
        Some("G"),
        "Local gravity in G",
        false,
    ));
    c.push(desc(
        "actor.vitals.pressure",
        FieldType::Number,
        Some("atm"),
        "Atmospheric pressure",
        false,
    ));
    c.push(desc(
        "actor.vitals.intoxication_level",
        FieldType::Number,
        None,
        "Drug intoxication level (0 sober … 3 overdosed)",
        false,
    ));
    c.push(desc(
        "actor.state.locomotion",
        FieldType::Enum,
        None,
        "ActorLocomotionState enum name",
        false,
    ));
    c.push(desc(
        "actor.state.crew_role",
        FieldType::Enum,
        None,
        "ActorCrewRole enum name",
        false,
    ));
    c.push(desc(
        "actor.state.seat_name",
        FieldType::String,
        None,
        "Seat name while seated",
        false,
    ));
    c.push(desc(
        "actor.state.uec_balance",
        FieldType::Number,
        Some("aUEC"),
        "United Earth Credits balance",
        false,
    ));
    c.push(desc(
        "actor.state.operator_mode",
        FieldType::Enum,
        None,
        "ActorOperatorMode enum name (while seated)",
        false,
    ));
    c.push(desc(
        "actor.state.crime_stat",
        FieldType::Number,
        None,
        "CrimeStat rating in the current jurisdiction",
        false,
    ));
    c.push(desc(
        "actor.state.player_name",
        FieldType::String,
        None,
        "Player handle",
        false,
    ));
    push_location(c, "actor.state.location.jurisdiction", "Law jurisdiction");
    c.push(desc(
        "actor.state.location.armistice_zone",
        FieldType::Bool,
        None,
        "True while inside an armistice zone",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.revision",
        FieldType::Number,
        None,
        "Tracked contract revision (changes when details change)",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.contract_id",
        FieldType::String,
        None,
        "Contract definition id",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.title",
        FieldType::String,
        None,
        "Localized contract title",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.giver_name",
        FieldType::String,
        None,
        "Localized contract giver name",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.current_objective.text",
        FieldType::String,
        None,
        "Top HUD objective text",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.objectives_completed",
        FieldType::Number,
        None,
        "Visible objectives that are completed",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.objectives_total",
        FieldType::Number,
        None,
        "Visible objectives that are active or completed",
        false,
    ));
    c.push(desc(
        "actor.state.tracked_contract.details.ends_at_unix_ms",
        FieldType::Number,
        Some("ms"),
        "Contract timeout (UTC Unix ms)",
        false,
    ));
    c.push(desc(
        "actor.environment.external_temperature",
        FieldType::Number,
        Some("°C"),
        "Apparent temperature outside the suit",
        false,
    ));
    c.push(desc(
        "actor.environment.ambient_radiation_rate",
        FieldType::Number,
        None,
        "Environmental radiation exposure rate",
        false,
    ));
    c.push(desc(
        "actor.environment.breathable_atmosphere",
        FieldType::Bool,
        None,
        "Surrounding atmosphere is safe to breathe without a helmet",
        false,
    ));
}

fn push_force_feedback(c: &mut Vec<FieldDescriptor>) {
    for (group, meaning) in [
        ("angular", "Rotational (x=pitch, y=roll, z=yaw)"),
        ("linear", "Translational (x=lateral, y=longitudinal, z=vertical)"),
    ] {
        for axis in ["x", "y", "z"] {
            c.push(desc(
                &format!("force_feedback.{group}.{axis}.resistance"),
                FieldType::Number,
                None,
                &format!("{meaning} {axis} resistance (official docs: force_feedback is not filled yet)"),
                false,
            ));
            c.push(desc(
                &format!("force_feedback.{group}.{axis}.damping"),
                FieldType::Number,
                None,
                &format!("{meaning} {axis} damping (official docs: force_feedback is not filled yet)"),
                false,
            ));
        }
    }
    c.push(desc(
        "force_feedback.gunfire",
        FieldType::Number,
        None,
        "Weapon fire recoil intensity (official docs: force_feedback is not filled yet)",
        false,
    ));
    c.push(desc(
        "force_feedback.stick_shaker",
        FieldType::Number,
        None,
        "Stick shaker intensity (official docs: force_feedback is not filled yet)",
        false,
    ));
}

fn push_meta(c: &mut Vec<FieldDescriptor>) {
    c.push(desc(
        "meta.source",
        FieldType::Enum,
        None,
        "StarCore adapter in use (not an SDK field)",
        false,
    ));
    c.push(desc(
        "meta.connected",
        FieldType::Bool,
        None,
        "Adapter connection flag (not an SDK field)",
        false,
    ));
    c.push(desc(
        "meta.simulated",
        FieldType::Bool,
        None,
        "True when values come from the simulator",
        false,
    ));
    c.push(desc(
        "meta.stale",
        FieldType::Bool,
        None,
        "True when the stream is frozen",
        false,
    ));
}

fn push_gauge(
    c: &mut Vec<FieldDescriptor>,
    path: &str,
    label: &str,
    unit: Option<&str>,
    sim_current: bool,
    sim_max: bool,
) {
    c.push(desc(
        &format!("{path}.current"),
        FieldType::Number,
        unit,
        &format!("{label} current"),
        sim_current,
    ));
    c.push(desc(
        &format!("{path}.max"),
        FieldType::Number,
        unit,
        &format!("{label} max"),
        sim_max,
    ));
}

fn push_location(c: &mut Vec<FieldDescriptor>, path: &str, label: &str) {
    c.push(desc(
        &format!("{path}.id"),
        FieldType::String,
        None,
        &format!("{label} id"),
        false,
    ));
    c.push(desc(
        &format!("{path}.display_name"),
        FieldType::String,
        None,
        &format!("{label} display name"),
        false,
    ));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{
        ActorFrame, ActorLocation, ActorSituation, ActorVitals, CountermeasureState, EventsFrame, FrameHeader,
        GameEvent, GameFrame, Gauge, LocationName, TelemetryMeta, TelemetrySource, WeaponState, WeaponsFrame,
        WeaponsSettings,
    };

    #[test]
    fn catalog_paths_are_unique_and_non_empty() {
        let cat = field_catalog();
        let mut seen = std::collections::BTreeSet::new();
        for f in &cat {
            assert!(!f.path.is_empty(), "empty path");
            assert!(seen.insert(&f.path), "duplicate catalog path {}", f.path);
        }
        assert!(cat.len() > 150, "expected a full 5.0.4 leaf catalog, got {}", cat.len());
    }

    #[test]
    fn static_catalog_has_documented_shield_faces_not_live_lists() {
        let paths: Vec<_> = field_catalog().into_iter().map(|f| f.path).collect();
        for i in 0..4 {
            assert!(paths.contains(&format!("vehicle.state.shields.faces.{i}")));
        }
        assert!(!paths.iter().any(|p| is_live_indexed_path(p)));
        assert!(paths.contains(&"game.debug.vram.used_mb".to_string()));
        assert!(paths.contains(&"weapons.settings.gimbals_locked".to_string()));
        assert!(paths.contains(&"actor.state.tracked_contract.details.current_objective.text".to_string()));
        assert!(paths.contains(&"force_feedback.angular.x.resistance".to_string()));
        assert!(paths.iter().any(|p| p.ends_with("ifcs_esp.enabled")));
    }

    #[test]
    fn live_lists_expand_to_indexed_rows() {
        let snap = TelemetrySnapshot {
            meta: TelemetryMeta {
                source: TelemetrySource::Simulator,
                connected: true,
                simulated: true,
                stale: false,
                adapter_status: "test".into(),
            },
            header: FrameHeader {
                sequence: 1,
                game_time_unix_ms: 0,
            },
            game: GameFrame {
                state: "GAME_STATE_IN_GAME".into(),
                menu_open: false,
                game_mode: "SC_Default".into(),
                debug: None,
            },
            vehicle: None,
            actor: Some(ActorFrame {
                vitals: ActorVitals {
                    health: Gauge { current: 1.0, max: 1.0 },
                    oxygen: Gauge { current: 1.0, max: 1.0 },
                    hunger: Gauge { current: 1.0, max: 1.0 },
                    thirst: Gauge { current: 1.0, max: 1.0 },
                    body_temperature: Gauge {
                        current: 37.0,
                        max: 42.0,
                    },
                    heart_rate: 70.0,
                    gravity: 1.0,
                    pressure: 1.0,
                    intoxication_level: 0,
                },
                state: Some(ActorSituation {
                    locomotion: "ACTOR_LOCOMOTION_STATE_ON_FOOT".into(),
                    crew_role: "ACTOR_CREW_ROLE_UNSPECIFIED".into(),
                    seat_name: String::new(),
                    uec_balance: 0,
                    operator_mode: None,
                    crime_stat: 0,
                    player_name: "pilot".into(),
                    location: Some(ActorLocation {
                        hierarchy: vec![
                            LocationName {
                                id: "stanton".into(),
                                display_name: "Stanton".into(),
                            },
                            LocationName {
                                id: "hurston".into(),
                                display_name: "Hurston".into(),
                            },
                        ],
                        jurisdiction: None,
                        armistice_zone: false,
                    }),
                    tracked_contract: None,
                }),
                environment: None,
            }),
            weapons: Some(WeaponsFrame {
                settings: Some(WeaponsSettings {
                    fallback_convergence_distance: false,
                    magnified_ui: false,
                    precision_lines: false,
                    staggered_fire: false,
                    use_lag_pips: false,
                    use_single_pips: false,
                    use_fading_pips: false,
                    gimbals_locked: false,
                }),
                preset_index: 0,
                preset_name: "All Weapons".into(),
                weapons: vec![
                    WeaponState {
                        name: "CF-227".into(),
                        is_powered: true,
                        ready_to_fire: true,
                        contained_in_preset: true,
                    },
                    WeaponState {
                        name: "S3".into(),
                        is_powered: false,
                        ready_to_fire: false,
                        contained_in_preset: false,
                    },
                ],
                countermeasures: vec![CountermeasureState {
                    cm_type: "COUNTERMEASURE_TYPE_DECOY".into(),
                    amount: 12,
                }],
            }),
            events: Some(EventsFrame {
                events: vec![GameEvent {
                    event_type: "GAME_EVENT_TYPE_ACTOR_SPAWN".into(),
                }],
            }),
            force_feedback: None,
            turret: None,
        };
        let paths: Vec<_> = field_catalog_for(Some(&snap)).into_iter().map(|f| f.path).collect();
        assert!(paths.contains(&"weapons.weapons.0.name".to_string()));
        assert!(paths.contains(&"weapons.weapons.1.ready_to_fire".to_string()));
        assert!(!paths.iter().any(|p| p.starts_with("weapons.weapons.2.")));
        assert!(paths.contains(&"weapons.countermeasures.0.type".to_string()));
        assert!(paths.contains(&"events.events.0.type".to_string()));
        assert!(paths.contains(&"actor.state.location.hierarchy.0.id".to_string()));
        assert!(paths.contains(&"actor.state.location.hierarchy.1.display_name".to_string()));
        assert!(!paths.iter().any(|p| p.starts_with("actor.state.location.hierarchy.2.")));
    }
}

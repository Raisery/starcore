//! MFD widget catalog for Cockpit Studio.
//!
//! Implemented widgets bind only Telemetry API 5.0.4 field paths (or StarCore-only
//! chrome such as notifications). Indicators with no documented telemetry stay
//! `implemented: false` and must not invent SDK fields.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MfdWidgetDef {
    pub id: String,
    pub title: String,
    pub category: String,
    pub description: String,
    pub implemented: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stub_reason: Option<String>,
    /// Official `TelemetryStreamResponse` paths. Empty for StarCore chrome or stubs.
    pub fields: Vec<String>,
    pub default_w: u32,
    pub default_h: u32,
}

fn w(
    id: &str,
    title: &str,
    category: &str,
    description: &str,
    fields: &[&str],
    default_w: u32,
    default_h: u32,
) -> MfdWidgetDef {
    MfdWidgetDef {
        id: id.into(),
        title: title.into(),
        category: category.into(),
        description: description.into(),
        implemented: true,
        stub_reason: None,
        fields: fields.iter().map(|s| (*s).to_string()).collect(),
        default_w,
        default_h,
    }
}

fn stub(id: &str, title: &str, category: &str, description: &str, reason: &str, default_w: u32, default_h: u32) -> MfdWidgetDef {
    MfdWidgetDef {
        id: id.into(),
        title: title.into(),
        category: category.into(),
        description: description.into(),
        implemented: false,
        stub_reason: Some(reason.into()),
        fields: vec![],
        default_w,
        default_h,
    }
}

/// Full list of MFD indicators the user can pick in Cockpit Studio.
pub fn mfd_widget_catalog() -> Vec<MfdWidgetDef> {
    vec![
        // Flight instruments
        w(
            "fuel",
            "Hydrogen fuel",
            "flight",
            "Hydrogen fuel ratio (0.0–1.0).",
            &["vehicle.state.flight.instruments.hydrogen_fuel"],
            4,
            2,
        ),
        w(
            "quantumFuel",
            "Quantum fuel",
            "flight",
            "Quantum fuel ratio when the vehicle has QT capacity.",
            &["vehicle.state.flight.instruments.quantum_fuel"],
            4,
            2,
        ),
        w(
            "altimeter",
            "Altitude",
            "flight",
            "Altitude above sea level, only set near a planet.",
            &["vehicle.state.flight.instruments.altitude"],
            4,
            2,
        ),
        w(
            "radarAltitude",
            "Radar altitude",
            "flight",
            "Altitude above terrain directly below.",
            &["vehicle.state.flight.instruments.radar_altitude"],
            4,
            2,
        ),
        w(
            "vsi",
            "Vertical speed",
            "flight",
            "Climb / descent rate.",
            &["vehicle.state.flight.instruments.vertical_speed_indicator"],
            3,
            2,
        ),
        w(
            "speed",
            "Speed",
            "flight",
            "Current speed in m/s.",
            &["vehicle.state.flight.instruments.speed"],
            4,
            2,
        ),
        w(
            "heading",
            "Heading",
            "flight",
            "Compass heading 0–360°.",
            &["vehicle.state.flight.instruments.heading"],
            3,
            2,
        ),
        w(
            "atmosphericDensity",
            "Atmosphere",
            "flight",
            "Atmospheric density at current position.",
            &["vehicle.state.flight.instruments.atmospheric_density"],
            3,
            2,
        ),
        w(
            "boost",
            "Afterburner",
            "flight",
            "Afterburner engaged, output, reserves, and critical flag.",
            &[
                "vehicle.state.flight.instruments.boost.engaged",
                "vehicle.state.flight.instruments.boost.output",
                "vehicle.state.flight.instruments.boost.reserves",
                "vehicle.state.flight.instruments.boost.critical",
            ],
            4,
            2,
        ),
        w(
            "gMeter",
            "G-meter",
            "flight",
            "Current and peak G-force (peak resets with v_ifcs_reset_gmeter_max).",
            &[
                "vehicle.state.flight.instruments.g_meter.current",
                "vehicle.state.flight.instruments.g_meter.max",
            ],
            3,
            2,
        ),
        w(
            "gear",
            "Landing gear",
            "flight",
            "Landing gear VehicleComponentDeploymentState.",
            &["vehicle.state.flight.state.gear"],
            2,
            2,
        ),
        w(
            "vtol",
            "VTOL",
            "flight",
            "VTOL thruster rotation VehicleComponentDeploymentState.",
            &["vehicle.state.flight.state.vtol"],
            2,
            2,
        ),
        w(
            "landed",
            "Landed",
            "flight",
            "Vehicle resting on a surface.",
            &["vehicle.state.flight.state.is_landed"],
            2,
            2,
        ),
        w(
            "flightMode",
            "IFCS coupled",
            "flight",
            "Coupled (active) vs decoupled flight.",
            &["vehicle.state.flight.settings.ifcs_coupled.active"],
            2,
            2,
        ),
        w(
            "ifcsPanel",
            "IFCS panel",
            "flight",
            "Documented IFCS availability flags (coupled, ESP, G-Safe, cruise, limiter, core, gravity compensation).",
            &[
                "vehicle.state.flight.settings.ifcs_coupled.active",
                "vehicle.state.flight.settings.ifcs_esp.active",
                "vehicle.state.flight.settings.ifcs_g_safe.active",
                "vehicle.state.flight.settings.ifcs_cruise_mode.active",
                "vehicle.state.flight.settings.ifcs_speed_limiter.active",
                "vehicle.state.flight.settings.ifcs_core.active",
                "vehicle.state.flight.settings.ifcs_gravity_compensation.active",
            ],
            6,
            3,
        ),
        w(
            "quantumTravel",
            "Quantum travel",
            "flight",
            "Quantum drive state, spool, calibration, destination, ETA.",
            &[
                "vehicle.state.quantum_travel.state",
                "vehicle.state.quantum_travel.spool_ratio",
                "vehicle.state.quantum_travel.calibration_ratio",
                "vehicle.state.quantum_travel.eta_seconds",
                "vehicle.state.quantum_travel.remaining_distance_m",
                "vehicle.state.quantum_travel.destination.display_name",
            ],
            6,
            3,
        ),
        w(
            "masterMode",
            "Master mode",
            "flight",
            "Vehicle master mode and spool flag.",
            &["vehicle.state.master_mode.mode", "vehicle.state.master_mode.spooled"],
            3,
            2,
        ),
        // Vehicle systems
        w(
            "shipIdentity",
            "Ship identity",
            "vehicle",
            "Localized name, class, manufacturer, type.",
            &[
                "vehicle.state.name",
                "vehicle.state.class_name",
                "vehicle.state.manufacturer",
                "vehicle.state.type",
            ],
            4,
            2,
        ),
        w(
            "vehicleHealth",
            "Hull health",
            "vehicle",
            "Overall vehicle health ratio (Maelstrom + items).",
            &["vehicle.state.health"],
            4,
            2,
        ),
        w(
            "lights",
            "External lights",
            "vehicle",
            "External lights on/off.",
            &["vehicle.state.lights_enabled"],
            2,
            2,
        ),
        w(
            "doors",
            "Doors",
            "vehicle",
            "Door open/lock state when the vehicle has doors.",
            &["vehicle.state.doors.open_state", "vehicle.state.doors.lock_state"],
            3,
            2,
        ),
        w(
            "power",
            "Power systems",
            "vehicle",
            "On/off power toggles for each documented system group (not analog triangle allocation).",
            &[
                "vehicle.state.power.powerplants",
                "vehicle.state.power.engines",
                "vehicle.state.power.weapons",
                "vehicle.state.power.coolers",
                "vehicle.state.power.life_support",
                "vehicle.state.power.gravity_generators",
                "vehicle.state.power.sensors",
                "vehicle.state.power.shield_generators",
                "vehicle.state.power.shield_emitters",
            ],
            6,
            4,
        ),
        w(
            "annunciators",
            "Warning panel",
            "vehicle",
            "VehicleAnnunciator warning-panel states.",
            &[
                "vehicle.state.annunciators.pwr",
                "vehicle.state.annunciators.wpn",
                "vehicle.state.annunciators.thr",
                "vehicle.state.annunciators.shld",
                "vehicle.state.annunciators.cool",
                "vehicle.state.annunciators.qdrv",
                "vehicle.state.annunciators.radr",
                "vehicle.state.annunciators.prox",
                "vehicle.state.annunciators.hit",
                "vehicle.state.annunciators.misl",
            ],
            6,
            3,
        ),
        w(
            "shields",
            "Shields",
            "combat",
            "Circle around a minimal ship mark; overall shield level and per-face health (1 bubble, 2 front/back, or 4 quadrant).",
            &[
                "vehicle.state.shields.level",
                "vehicle.state.shields.faces.0",
                "vehicle.state.shields.faces.1",
                "vehicle.state.shields.faces.2",
                "vehicle.state.shields.faces.3",
            ],
            6,
            4,
        ),
        w(
            "weapons",
            "Weapons",
            "combat",
            "Active weapon preset and per-weapon powered / ready flags.",
            &["weapons.preset_name", "weapons.preset_index"],
            6,
            3,
        ),
        w(
            "countermeasures",
            "Countermeasures",
            "combat",
            "Countermeasure pods from WeaponsFrame (type + remaining charges).",
            &["weapons.preset_name"],
            4,
            2,
        ),
        // Actor
        w(
            "actorHealth",
            "Pilot health",
            "actor",
            "Actor health pool.",
            &["actor.vitals.health.current", "actor.vitals.health.max"],
            4,
            2,
        ),
        w(
            "oxygen",
            "Oxygen",
            "actor",
            "Blood oxygen saturation.",
            &["actor.vitals.oxygen.current", "actor.vitals.oxygen.max"],
            4,
            2,
        ),
        w(
            "hunger",
            "Hunger",
            "actor",
            "Hunger level.",
            &["actor.vitals.hunger.current"],
            3,
            2,
        ),
        w(
            "thirst",
            "Thirst",
            "actor",
            "Hydration level.",
            &["actor.vitals.thirst.current"],
            3,
            2,
        ),
        w(
            "bodyTemp",
            "Body temperature",
            "actor",
            "Core body temperature.",
            &["actor.vitals.body_temperature.current"],
            3,
            2,
        ),
        w(
            "heartRate",
            "Heart rate",
            "actor",
            "Heart rate.",
            &["actor.vitals.heart_rate"],
            3,
            2,
        ),
        w(
            "environment",
            "Environment",
            "actor",
            "External temperature, radiation, breathable atmosphere, gravity, pressure.",
            &[
                "actor.environment.external_temperature",
                "actor.environment.ambient_radiation_rate",
                "actor.environment.breathable_atmosphere",
                "actor.vitals.gravity",
                "actor.vitals.pressure",
            ],
            5,
            3,
        ),
        w(
            "player",
            "Pilot",
            "actor",
            "Player handle, seat, crew role, operator mode, aUEC.",
            &[
                "actor.state.player_name",
                "actor.state.seat_name",
                "actor.state.crew_role",
                "actor.state.operator_mode",
                "actor.state.locomotion",
                "actor.state.uec_balance",
                "actor.state.location.armistice_zone",
            ],
            5,
            3,
        ),
        w(
            "contract",
            "Tracked contract",
            "actor",
            "Latched tracked-contract title (details sent once per revision).",
            &["actor.state.tracked_contract.details.title"],
            5,
            2,
        ),
        w(
            "fps",
            "Client FPS",
            "vehicle",
            "Client FPS while Game Telemetry Debug Info is on.",
            &["game.debug.fps"],
            2,
            2,
        ),
        // StarCore chrome (not SDK fields)
        w(
            "text",
            "Text / template",
            "starcore",
            "Free text with {{official.path}} interpolation.",
            &[],
            4,
            2,
        ),
        w(
            "notifications",
            "Alerts",
            "starcore",
            "In-app workflow notifications.",
            &[],
            4,
            2,
        ),
        w(
            "workflowButton",
            "Workflow button",
            "starcore",
            "Run a workflow with player intent (does not fire TriggerGameAction from automatic workflows).",
            &[],
            4,
            1,
        ),
        w(
            "gameAction",
            "Game action",
            "starcore",
            "TriggerGameAction from a player click only. Power-changing actions are never fired automatically.",
            &[],
            4,
            2,
        ),
        // Documented-as-missing / not in Telemetry API 5.0.4
        stub(
            "powerTriangle",
            "Power triangle",
            "unimplemented",
            "In-game Weapons / Shields / Engines analog allocation pip.",
            "Telemetry API 5.0.4 exposes VehiclePowerState as on/off toggles per system group only — no analog triangle, pips, or per-component wattage.",
            6,
            4,
        ),
        stub(
            "radarContacts",
            "Radar contacts",
            "unimplemented",
            "Contact list / radar picture.",
            "No radar contacts, signatures, or target lock messages in Telemetry API 5.0.4.",
            6,
            4,
        ),
        stub(
            "targetInfo",
            "Target info",
            "unimplemented",
            "Locked target name, range, and shields.",
            "No target / hostile identity fields in Telemetry API 5.0.4.",
            4,
            3,
        ),
        stub(
            "signatures",
            "Signatures",
            "unimplemented",
            "IR / EM / CS signature bars.",
            "No IR/EM/CS signature fields in Telemetry API 5.0.4.",
            4,
            3,
        ),
        stub(
            "cargo",
            "Cargo",
            "unimplemented",
            "Cargo hold contents and SCU.",
            "No cargo inventory fields in Telemetry API 5.0.4.",
            4,
            3,
        ),
        stub(
            "mining",
            "Mining",
            "unimplemented",
            "Mining laser / rock composition MFD.",
            "No mining telemetry in Telemetry API 5.0.4 (ActorOperatorMode may be MINING while seated).",
            4,
            3,
        ),
        stub(
            "scanning",
            "Scanning",
            "unimplemented",
            "Ping / scan results MFD.",
            "No scan-result messages in Telemetry API 5.0.4.",
            4,
            3,
        ),
        stub(
            "navMap",
            "Navigation map",
            "unimplemented",
            "Starmap / quantum route overlay.",
            "No map geometry in Telemetry API 5.0.4; quantum destination is a LocationName only while aligning or traveling.",
            6,
            4,
        ),
        stub(
            "comms",
            "Comms",
            "unimplemented",
            "Comm channels and incoming calls.",
            "No comms messages in Telemetry API 5.0.4.",
            4,
            3,
        ),
        stub(
            "missileLock",
            "Missile lock",
            "unimplemented",
            "Missile lock-on / incoming track (beyond the warning-panel enum).",
            "Only VehicleAnnunciator.misl (enum) is documented — no lock source, range, or count.",
            4,
            2,
        ),
    ]
}

pub fn mfd_widget_by_id(id: &str) -> Option<MfdWidgetDef> {
    mfd_widget_catalog().into_iter().find(|w| w.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::field_catalog;
    use std::collections::HashSet;

    fn catalog_paths() -> HashSet<String> {
        field_catalog().into_iter().map(|f| f.path).collect()
    }

    #[test]
    fn widget_ids_are_unique() {
        let mut seen = HashSet::new();
        for w in mfd_widget_catalog() {
            assert!(seen.insert(w.id.clone()), "duplicate widget id {}", w.id);
        }
    }

    #[test]
    fn implemented_widget_fields_are_in_field_catalog() {
        let paths = catalog_paths();
        for w in mfd_widget_catalog() {
            if !w.implemented {
                continue;
            }
            for f in &w.fields {
                assert!(
                    paths.contains(f),
                    "widget {} uses undocumented path `{f}`",
                    w.id
                );
            }
        }
    }

    #[test]
    fn unimplemented_widgets_do_not_invent_fields() {
        for w in mfd_widget_catalog() {
            if w.implemented {
                continue;
            }
            assert!(w.fields.is_empty(), "stub {} must not list invented fields", w.id);
            assert!(
                w.stub_reason.as_ref().map(|s| !s.is_empty()).unwrap_or(false),
                "stub {} needs a reason",
                w.id
            );
        }
    }

    #[test]
    fn power_triangle_is_unimplemented_booleans_are_live() {
        let triangle = mfd_widget_by_id("powerTriangle").expect("powerTriangle");
        assert!(!triangle.implemented);
        let power = mfd_widget_by_id("power").expect("power");
        assert!(power.implemented);
        assert!(power.fields.iter().all(|f| f.starts_with("vehicle.state.power.")));
    }

    #[test]
    fn shields_widget_uses_documented_level_and_faces() {
        let sh = mfd_widget_by_id("shields").expect("shields");
        assert!(sh.implemented);
        assert!(sh.fields.contains(&"vehicle.state.shields.level".into()));
        assert!(sh.fields.contains(&"vehicle.state.shields.faces.0".into()));
    }

    #[test]
    fn catalog_covers_legacy_dashboard_types() {
        for id in [
            "fuel",
            "quantumFuel",
            "altimeter",
            "speed",
            "shields",
            "gear",
            "flightMode",
            "oxygen",
            "text",
            "notifications",
            "workflowButton",
        ] {
            assert!(mfd_widget_by_id(id).is_some(), "missing legacy type {id}");
        }
    }
}

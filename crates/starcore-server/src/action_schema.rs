//! Workflow Studio form schemas (actions, triggers, conditions).
//! Live device/zone options come from the lighting snapshot; these list the controls.

use starcore_core::modules::{ActionSchema, ParamField};

fn field(key: &str, label: &str, control: &str, required: bool, options: &[&str]) -> ParamField {
    ParamField {
        key: key.into(),
        label: label.into(),
        control: control.into(),
        required,
        options: options.iter().map(|s| (*s).to_string()).collect(),
    }
}

pub fn lighting_actions() -> Vec<ActionSchema> {
    vec![
        ActionSchema {
            kind: "rgb.set".into(),
            label: "Set RGB".into(),
            module: "lighting".into(),
            params: vec![
                field("deviceId", "Device", "device", true, &[]),
                field("zone", "Zone", "zone", false, &[]),
                field(
                    "effect",
                    "Effect",
                    "effect",
                    true,
                    &["static", "pulse", "blink", "gradient", "off"],
                ),
                field("color", "Color", "color", true, &[]),
                field("brightness", "Brightness", "brightness", false, &[]),
                field("speedMs", "Speed (ms)", "number", false, &[]),
            ],
        },
        ActionSchema {
            kind: "rgb.restore".into(),
            label: "Restore previous RGB".into(),
            module: "lighting".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "rgb.clear".into(),
            label: "Clear RGB lease".into(),
            module: "lighting".into(),
            params: vec![],
        },
    ]
}

pub fn workflow_actions() -> Vec<ActionSchema> {
    vec![
        ActionSchema {
            kind: "notify.show".into(),
            label: "Notification".into(),
            module: "workflows".into(),
            params: vec![
                field("title", "Title", "text", true, &[]),
                field("body", "Body", "text", false, &[]),
                field("level", "Level", "select", false, &["info", "warning", "critical"]),
            ],
        },
        ActionSchema {
            kind: "audio.play".into(),
            label: "Play audio".into(),
            module: "workflows".into(),
            params: vec![
                field("sound", "Sound", "select", true, &["warning", "info", "critical"]),
                field("label", "Label", "text", false, &[]),
            ],
        },
        ActionSchema {
            kind: "dashboard.notify".into(),
            label: "Cockpit notice".into(),
            module: "cockpit".into(),
            params: vec![
                field("title", "Title", "text", true, &[]),
                field("body", "Body", "text", false, &[]),
            ],
        },
        ActionSchema {
            kind: "wait".into(),
            label: "Wait".into(),
            module: "workflows".into(),
            params: vec![field("ms", "Milliseconds", "number", true, &[])],
        },
        ActionSchema {
            kind: "workflow.run".into(),
            label: "Run workflow".into(),
            module: "workflows".into(),
            params: vec![field("workflowId", "Workflow id", "text", true, &[])],
        },
        ActionSchema {
            kind: "voice.speak".into(),
            label: "Speak (stub)".into(),
            module: "voice".into(),
            params: vec![field("text", "Text", "text", false, &[])],
        },
        ActionSchema {
            kind: "sc.trigger_game_action".into(),
            label: "TriggerGameAction (player intent)".into(),
            module: "sdk".into(),
            params: vec![
                field("name", "Action name", "text", true, &[]),
                field("hold_ms", "Hold (ms)", "number", false, &[]),
            ],
        },
    ]
}

pub fn trigger_schemas() -> Vec<ActionSchema> {
    vec![
        ActionSchema {
            kind: "telemetryChange".into(),
            label: "Telemetry change".into(),
            module: "workflows".into(),
            params: vec![field("field", "Field (optional)", "field", false, &[])],
        },
        ActionSchema {
            kind: "threshold".into(),
            label: "Threshold".into(),
            module: "workflows".into(),
            params: vec![field("field", "Field", "field", true, &[])],
        },
        ActionSchema {
            kind: "timer".into(),
            label: "Timer".into(),
            module: "workflows".into(),
            params: vec![field("interval_ms", "Interval (ms)", "number", true, &[])],
        },
        ActionSchema {
            kind: "virtualButton".into(),
            label: "Virtual button".into(),
            module: "workflows".into(),
            params: vec![field("id", "Button id", "text", true, &[])],
        },
        ActionSchema {
            kind: "gameStateChange".into(),
            label: "Game state change".into(),
            module: "workflows".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "manual".into(),
            label: "Manual".into(),
            module: "workflows".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "connect".into(),
            label: "Connect".into(),
            module: "workflows".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "disconnect".into(),
            label: "Disconnect".into(),
            module: "workflows".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "voice".into(),
            label: "Voice (stub)".into(),
            module: "voice".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "hotasButton".into(),
            label: "HOTAS button (stub)".into(),
            module: "input".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "keyboardShortcut".into(),
            label: "Keyboard shortcut (stub)".into(),
            module: "input".into(),
            params: vec![],
        },
        ActionSchema {
            kind: "apiEvent".into(),
            label: "API event (stub)".into(),
            module: "workflows".into(),
            params: vec![],
        },
    ]
}

pub fn condition_schemas() -> Vec<ActionSchema> {
    vec![
        ActionSchema {
            kind: "compare".into(),
            label: "Compare".into(),
            module: "workflows".into(),
            params: vec![
                field("field", "Field", "field", true, &[]),
                field(
                    "op",
                    "Operator",
                    "select",
                    true,
                    &["lt", "lte", "gt", "gte", "eq", "neq"],
                ),
                field("value", "Value", "text", true, &[]),
            ],
        },
        ActionSchema {
            kind: "inList".into(),
            label: "In list".into(),
            module: "workflows".into(),
            params: vec![
                field("field", "Field", "field", true, &[]),
                field("values", "Values (comma-separated)", "text", true, &[]),
            ],
        },
        ActionSchema {
            kind: "changed".into(),
            label: "Field changed".into(),
            module: "workflows".into(),
            params: vec![field("field", "Field", "field", true, &[])],
        },
    ]
}

pub fn all_actions() -> Vec<ActionSchema> {
    let mut out = lighting_actions();
    out.extend(workflow_actions());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgb_set_schema_has_studio_controls() {
        let rgb = lighting_actions().into_iter().find(|s| s.kind == "rgb.set").unwrap();
        let keys: Vec<_> = rgb.params.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["deviceId", "zone", "effect", "color", "brightness", "speedMs"]);
        assert_eq!(rgb.params[0].control, "device");
        assert_eq!(rgb.params[2].control, "effect");
        assert_eq!(rgb.params[3].control, "color");
        assert_eq!(rgb.params[4].control, "brightness");
    }
}

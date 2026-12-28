use starcore_engine::{Action, CmpOp, ConditionNode, ExecutionMode, LogicalOp, Trigger, Workflow};

pub fn critical_fuel_warning() -> Workflow {
    Workflow {
        id: "wf-critical-fuel".into(),
        name: "Critical Fuel Warning".into(),
        description: "Hydrogen fuel below 10% while altitude is above 10 000 m. Simulated demo workflow.".into(),
        format: 1,
        enabled: true,
        category: "alerts".into(),
        priority: 100,
        execution_mode: ExecutionMode::OnEnter,
        cooldown_ms: 0,
        while_interval_ms: None,
        hysteresis: Some(starcore_engine::Hysteresis { band: 0.02 }),
        trigger: Trigger::TelemetryChange { field: None },
        conditions: ConditionNode::Group {
            op: LogicalOp::And,
            children: vec![
                ConditionNode::Compare {
                    field: "vehicle.state.flight.instruments.hydrogen_fuel".into(),
                    op: CmpOp::Lt,
                    value: serde_json::json!(0.10),
                },
                ConditionNode::Compare {
                    field: "vehicle.state.flight.instruments.altitude".into(),
                    op: CmpOp::Gt,
                    value: serde_json::json!(10_000.0),
                },
            ],
        },
        actions: vec![
            Action {
                id: "act-audio".into(),
                kind: "audio.play".into(),
                delay_ms: 0,
                params: serde_json::json!({
                    "sound": "warning",
                    "label": "Critical fuel"
                }),
            },
            Action {
                id: "act-kb".into(),
                kind: "rgb.set".into(),
                delay_ms: 0,
                params: serde_json::json!({
                    "deviceId": "keyboard",
                    "effect": "pulse",
                    "color": "#ff2a2a",
                    "brightness": 1.0,
                    "speedMs": 500
                }),
            },
            Action {
                id: "act-hotas".into(),
                kind: "rgb.set".into(),
                delay_ms: 0,
                params: serde_json::json!({
                    "deviceId": "hotas",
                    "effect": "static",
                    "color": "#ff8800",
                    "brightness": 1.0
                }),
            },
            Action {
                id: "act-notify".into(),
                kind: "notify.show".into(),
                delay_ms: 0,
                params: serde_json::json!({
                    "level": "critical",
                    "title": "Critical fuel",
                    "body": "Hydrogen {{vehicle.state.flight.instruments.hydrogen_fuel}} at altitude {{vehicle.state.flight.instruments.altitude}} m"
                }),
            },
            Action {
                id: "act-dash".into(),
                kind: "dashboard.notify".into(),
                delay_ms: 0,
                params: serde_json::json!({
                    "title": "Fuel warning",
                    "body": "Return to a station or refuel."
                }),
            },
        ],
        on_exit_actions: vec![Action {
            id: "act-restore".into(),
            kind: "rgb.restore".into(),
            delay_ms: 0,
            params: serde_json::json!({}),
        }],
    }
}

pub fn default_dashboard() -> serde_json::Value {
    serde_json::json!({
        "id": "main",
        "name": "Cockpit",
        "cols": 12,
        "rowHeight": 88,
        "widgets": [
            {"id": "w-fuel", "type": "fuel", "x": 0, "y": 0, "w": 4, "h": 2, "title": "Hydrogen"},
            {"id": "w-qfuel", "type": "quantumFuel", "x": 4, "y": 0, "w": 4, "h": 2, "title": "Quantum"},
            {"id": "w-alt", "type": "altimeter", "x": 8, "y": 0, "w": 4, "h": 2, "title": "Altitude"},
            {"id": "w-spd", "type": "speed", "x": 0, "y": 2, "w": 4, "h": 2, "title": "Speed"},
            {"id": "w-sh", "type": "shields", "x": 4, "y": 2, "w": 4, "h": 2, "title": "Shields"},
            {"id": "w-gear", "type": "gear", "x": 8, "y": 2, "w": 2, "h": 2, "title": "Gear"},
            {"id": "w-mode", "type": "flightMode", "x": 10, "y": 2, "w": 2, "h": 2, "title": "IFCS"},
            {"id": "w-oxy", "type": "oxygen", "x": 0, "y": 4, "w": 4, "h": 2, "title": "Oxygen"},
            {"id": "w-txt", "type": "text", "x": 4, "y": 4, "w": 4, "h": 2, "title": "Ship",
             "text": "{{vehicle.state.name}}"},
            {"id": "w-n", "type": "notifications", "x": 8, "y": 4, "w": 4, "h": 2, "title": "Alerts"},
            {"id": "w-btn", "type": "workflowButton", "x": 0, "y": 6, "w": 4, "h": 1,
             "title": "Test fuel warning", "workflowId": "wf-critical-fuel"}
        ]
    })
}

pub fn default_settings() -> serde_json::Value {
    serde_json::json!({
        "locale": "en",
        "adapter": "simulator",
        "sdkHost": "127.0.0.1:2942",
        "pword": "",
        "theme": "night",
        "openRgbHost": "127.0.0.1:6742",
        "openRgbEnabled": true,
        "wledHosts": [],
        "wledEnabled": true
    })
}

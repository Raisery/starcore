use serde_json::Value;
use starcore_core::telemetry::{FieldValue, TelemetrySnapshot};

use crate::model::{CmpOp, ConditionNode, Hysteresis, LogicalOp};

#[derive(Debug, Clone, Copy)]
pub struct EvalOpts<'a> {
    pub hysteresis: Option<&'a Hysteresis>,
    pub previously_true: bool,
}

pub fn evaluate(
    node: &ConditionNode,
    current: &TelemetrySnapshot,
    previous: Option<&TelemetrySnapshot>,
    opts: EvalOpts<'_>,
) -> bool {
    match node {
        ConditionNode::Group { op, children } => match op {
            LogicalOp::And => children.iter().all(|c| evaluate(c, current, previous, opts)),
            LogicalOp::Or => children.iter().any(|c| evaluate(c, current, previous, opts)),
        },
        ConditionNode::Not { child } => !evaluate(child, current, previous, opts),
        ConditionNode::Compare { field, op, value } => {
            compare_field(field, *op, value, current, opts)
        }
        ConditionNode::InList { field, values } => {
            let Some(fv) = current.get_field(field) else {
                return false;
            };
            values.iter().any(|v| values_equal(&fv, v))
        }
        ConditionNode::Changed { field } => match previous {
            Some(prev) => current.get_field(field) != prev.get_field(field),
            None => false,
        },
    }
}

fn compare_field(
    field: &str,
    op: CmpOp,
    expected: &Value,
    current: &TelemetrySnapshot,
    opts: EvalOpts<'_>,
) -> bool {
    let Some(actual) = current.get_field(field) else {
        return false;
    };
    match op {
        CmpOp::Eq => values_equal(&actual, expected),
        CmpOp::Neq => !values_equal(&actual, expected),
        CmpOp::Gt | CmpOp::Lt | CmpOp::Gte | CmpOp::Lte => {
            let Some(a) = actual.as_number() else {
                return false;
            };
            let Some(b) = json_number(expected) else {
                return false;
            };
            let (lo, hi) = if opts.previously_true {
                if let Some(h) = opts.hysteresis {
                    match op {
                        CmpOp::Lt | CmpOp::Lte => (b + h.band, b + h.band),
                        CmpOp::Gt | CmpOp::Gte => (b - h.band, b - h.band),
                        _ => (b, b),
                    }
                } else {
                    (b, b)
                }
            } else {
                (b, b)
            };
            match op {
                CmpOp::Gt => a > lo,
                CmpOp::Gte => a >= lo,
                CmpOp::Lt => a < hi,
                CmpOp::Lte => a <= hi,
                _ => false,
            }
        }
    }
}

fn json_number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(true) => Some(1.0),
        Value::Bool(false) => Some(0.0),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn values_equal(actual: &FieldValue, expected: &Value) -> bool {
    match (actual, expected) {
        (FieldValue::Null, Value::Null) => true,
        (FieldValue::Bool(a), Value::Bool(b)) => a == b,
        (FieldValue::Number(a), Value::Number(b)) => b.as_f64().map(|x| (*a - x).abs() < 1e-9).unwrap_or(false),
        (FieldValue::String(a), Value::String(b)) => a == b,
        (FieldValue::String(a), other) => a == &other.to_string().trim_matches('"').to_string() || {
            let s = match other {
                Value::String(s) => s.clone(),
                _ => other.to_string(),
            };
            a == &s
        },
        (FieldValue::Number(a), Value::String(s)) => s.parse::<f64>().ok().map(|x| (*a - x).abs() < 1e-9).unwrap_or(false),
        (FieldValue::Bool(a), Value::String(s)) => match s.to_ascii_lowercase().as_str() {
            "true" => *a,
            "false" => !*a,
            _ => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LogicalOp;
    use starcore_sim::Simulator;

    fn snap_fuel_alt(fuel: f64, alt: f64) -> TelemetrySnapshot {
        let sim = Simulator::new();
        let mut snap = sim.snapshot();
        snap.vehicle.as_mut().unwrap().state.flight.as_mut().unwrap().instruments.hydrogen_fuel = fuel;
        snap.vehicle.as_mut().unwrap().state.flight.as_mut().unwrap().instruments.altitude = Some(alt);
        snap
    }

    fn fuel_alt_rule() -> ConditionNode {
        ConditionNode::Group {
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
        }
    }

    #[test]
    fn and_requires_both() {
        let node = fuel_alt_rule();
        let opts = EvalOpts { hysteresis: None, previously_true: false };
        assert!(!evaluate(&node, &snap_fuel_alt(0.08, 500.0), None, opts));
        assert!(!evaluate(&node, &snap_fuel_alt(0.50, 12_000.0), None, opts));
        assert!(evaluate(&node, &snap_fuel_alt(0.08, 12_000.0), None, opts));
    }

    #[test]
    fn nested_or_inside_and() {
        let node = ConditionNode::Group {
            op: LogicalOp::And,
            children: vec![
                ConditionNode::Compare {
                    field: "vehicle.state.flight.instruments.hydrogen_fuel".into(),
                    op: CmpOp::Lt,
                    value: serde_json::json!(0.10),
                },
                ConditionNode::Group {
                    op: LogicalOp::Or,
                    children: vec![
                        ConditionNode::Compare {
                            field: "vehicle.state.flight.instruments.altitude".into(),
                            op: CmpOp::Gt,
                            value: serde_json::json!(10_000.0),
                        },
                        ConditionNode::Compare {
                            field: "vehicle.state.flight.state.is_landed".into(),
                            op: CmpOp::Eq,
                            value: serde_json::json!(true),
                        },
                    ],
                },
            ],
        };
        let opts = EvalOpts { hysteresis: None, previously_true: false };
        let mut landed = snap_fuel_alt(0.05, 100.0);
        landed.vehicle.as_mut().unwrap().state.flight.as_mut().unwrap().state.is_landed = true;
        assert!(evaluate(&node, &landed, None, opts));
        assert!(evaluate(&node, &snap_fuel_alt(0.05, 11_000.0), None, opts));
        assert!(!evaluate(&node, &snap_fuel_alt(0.05, 100.0), None, opts));
    }

    #[test]
    fn not_inverts() {
        let node = ConditionNode::Not {
            child: Box::new(ConditionNode::Compare {
                field: "game.menu_open".into(),
                op: CmpOp::Eq,
                value: serde_json::json!(true),
            }),
        };
        let opts = EvalOpts { hysteresis: None, previously_true: false };
        let snap = snap_fuel_alt(0.5, 100.0);
        assert!(evaluate(&node, &snap, None, opts));
    }

    #[test]
    fn hysteresis_holds_until_band_cleared() {
        let node = ConditionNode::Compare {
            field: "vehicle.state.flight.instruments.hydrogen_fuel".into(),
            op: CmpOp::Lt,
            value: serde_json::json!(0.10),
        };
        let h = Hysteresis { band: 0.02 };
        let enter = EvalOpts { hysteresis: Some(&h), previously_true: false };
        let hold = EvalOpts { hysteresis: Some(&h), previously_true: true };
        assert!(evaluate(&node, &snap_fuel_alt(0.09, 0.0), None, enter));
        assert!(evaluate(&node, &snap_fuel_alt(0.11, 0.0), None, hold));
        assert!(!evaluate(&node, &snap_fuel_alt(0.13, 0.0), None, hold));
    }

    #[test]
    fn changed_detects_diff() {
        let node = ConditionNode::Changed {
            field: "vehicle.state.flight.instruments.hydrogen_fuel".into(),
        };
        let opts = EvalOpts { hysteresis: None, previously_true: false };
        let a = snap_fuel_alt(0.5, 0.0);
        let b = snap_fuel_alt(0.4, 0.0);
        assert!(!evaluate(&node, &a, Some(&a), opts));
        assert!(evaluate(&node, &b, Some(&a), opts));
    }
}

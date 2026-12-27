use serde_json::Value;
use starcore_core::telemetry::TelemetrySnapshot;

/// Replace `{{field.path}}` tokens with live telemetry values.
pub fn interpolate_string(template: &str, snap: &TelemetrySnapshot) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        rest = &rest[start + 2..];
        if let Some(end) = rest.find("}}") {
            let path = rest[..end].trim();
            match snap.get_field(path) {
                Some(v) => out.push_str(&v.display()),
                None => out.push_str(&format!("{{{{{path}}}}}")),
            }
            rest = &rest[end + 2..];
        } else {
            out.push_str("{{");
            break;
        }
    }
    out.push_str(rest);
    out
}

pub fn interpolate_value(value: &Value, snap: &TelemetrySnapshot) -> Value {
    match value {
        Value::String(s) => Value::String(interpolate_string(s, snap)),
        Value::Array(arr) => Value::Array(arr.iter().map(|v| interpolate_value(v, snap)).collect()),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                out.insert(k.clone(), interpolate_value(v, snap));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use starcore_sim::Simulator;

    #[test]
    fn interpolates_official_fuel_path() {
        let sim = Simulator::new();
        let mut snap = sim.snapshot();
        snap.vehicle.as_mut().unwrap().state.flight.as_mut().unwrap().instruments.hydrogen_fuel = 0.08;
        let s = interpolate_string(
            "Fuel {{vehicle.state.flight.instruments.hydrogen_fuel}}",
            &snap,
        );
        assert!(s.contains("0.08"), "{s}");
    }
}

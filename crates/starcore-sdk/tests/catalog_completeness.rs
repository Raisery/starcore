//! Catalog completeness vs vendored Telemetry API 5.0.4 proto leaves.
//!
//! Walks `TelemetryStreamResponse` in the committed `.proto` files and asserts
//! every scalar/enum/bool leaf (plus nested Gauge / Availability / LocationName /
//! AxisFeedback) is listed in `field_catalog()`. Repeated message groups are
//! live-indexed and checked against `field_catalog_for`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use starcore_core::telemetry::{field_catalog, field_catalog_for};
use starcore_sdk::map::map_frame;

fn proto_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("proto/sc/game/telemetry/v1")
}

#[derive(Clone, Debug)]
struct Field {
    repeated: bool,
    ty: String,
    name: String,
}

#[derive(Default)]
struct Schema {
    messages: HashMap<String, Vec<Field>>,
    enums: HashSet<String>,
}

const SCALARS: &[&str] = &[
    "bool", "float", "double", "int32", "int64", "uint32", "uint64", "string", "bytes", "sint32", "sint64", "fixed32",
    "fixed64", "sfixed32", "sfixed64",
];

fn parse_proto(src: &str, schema: &mut Schema) {
    let stripped = strip_comments(src);
    let tokens = tokenize(&stripped);
    let mut i = 0;
    let mut stack: Vec<String> = Vec::new();
    while i < tokens.len() {
        match tokens[i].as_str() {
            "message" if i + 2 < tokens.len() && tokens[i + 2] == "{" => {
                let name = qualify(&stack, &tokens[i + 1]);
                stack.push(tokens[i + 1].clone());
                schema.messages.entry(name).or_default();
                i += 3;
            }
            "enum" if i + 2 < tokens.len() && tokens[i + 2] == "{" => {
                let simple = tokens[i + 1].clone();
                schema.enums.insert(simple.clone());
                schema.enums.insert(qualify(&stack, &simple));
                i += 3;
                let mut depth = 1;
                while i < tokens.len() && depth > 0 {
                    if tokens[i] == "{" {
                        depth += 1;
                    } else if tokens[i] == "}" {
                        depth -= 1;
                    }
                    i += 1;
                }
            }
            "reserved" => {
                while i < tokens.len() && tokens[i] != ";" {
                    i += 1;
                }
                i += 1;
            }
            "}" => {
                stack.pop();
                i += 1;
            }
            "syntax" | "package" | "import" | "option" | "service" | "rpc" | "returns" => {
                while i < tokens.len() && tokens[i] != ";" && tokens[i] != "{" {
                    i += 1;
                }
                if i < tokens.len() && tokens[i] == "{" {
                    let mut depth = 1;
                    i += 1;
                    while i < tokens.len() && depth > 0 {
                        if tokens[i] == "{" {
                            depth += 1;
                        } else if tokens[i] == "}" {
                            depth -= 1;
                        }
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            _ => {
                // field: [optional|repeated] Type name = N;
                let mut j = i;
                let mut repeated = false;
                if tokens[j] == "optional" || tokens[j] == "repeated" {
                    repeated = tokens[j] == "repeated";
                    j += 1;
                }
                if j + 4 < tokens.len()
                    && tokens[j + 2] == "="
                    && is_ident(&tokens[j])
                    && is_ident(&tokens[j + 1])
                    && tokens[j + 3].chars().all(|c| c.is_ascii_digit())
                {
                    if let Some(msg) = stack.last() {
                        let ty = bare_type(&tokens[j]);
                        let name = tokens[j + 1].clone();
                        let key = qualify(&stack[..stack.len() - 1], msg);
                        schema
                            .messages
                            .entry(key)
                            .or_default()
                            .push(Field { repeated, ty, name });
                    }
                    while j < tokens.len() && tokens[j] != ";" {
                        j += 1;
                    }
                    i = j + 1;
                } else {
                    i += 1;
                }
            }
        }
    }
}

fn strip_comments(src: &str) -> String {
    let mut out = String::new();
    for line in src.lines() {
        let cut = line.find("//").map(|i| &line[..i]).unwrap_or(line);
        out.push_str(cut);
        out.push('\n');
    }
    out
}

fn tokenize(src: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    for ch in src.chars() {
        if in_str {
            cur.push(ch);
            if ch == '"' {
                tokens.push(std::mem::take(&mut cur));
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                flush(&mut cur, &mut tokens);
                cur.push(ch);
                in_str = true;
            }
            '{' | '}' | ';' | '=' => {
                flush(&mut cur, &mut tokens);
                tokens.push(ch.to_string());
            }
            c if c.is_whitespace() => flush(&mut cur, &mut tokens),
            _ => cur.push(ch),
        }
    }
    flush(&mut cur, &mut tokens);
    tokens
}

fn flush(cur: &mut String, tokens: &mut Vec<String>) {
    if !cur.is_empty() {
        tokens.push(std::mem::take(cur));
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

fn qualify(stack: &[String], name: &str) -> String {
    if stack.is_empty() {
        name.to_string()
    } else {
        format!("{}.{name}", stack.join("."))
    }
}

fn bare_type(ty: &str) -> String {
    ty.rsplit('.').next().unwrap_or(ty).to_string()
}

fn is_enum(schema: &Schema, ty: &str, current_msg: &str) -> bool {
    schema.enums.contains(ty) || schema.enums.contains(&format!("{current_msg}.{ty}"))
}

fn is_message(schema: &Schema, ty: &str, current_msg: &str) -> bool {
    schema.messages.contains_key(ty) || schema.messages.contains_key(&format!("{current_msg}.{ty}"))
}

fn resolve_message<'a>(schema: &'a Schema, ty: &str, current_msg: &str) -> &'a str {
    if schema.messages.contains_key(ty) {
        schema.messages.get_key_value(ty).unwrap().0
    } else {
        let nested = format!("{current_msg}.{ty}");
        schema
            .messages
            .get_key_value(&nested)
            .unwrap_or_else(|| panic!("unknown message type {ty} in {current_msg}"))
            .0
    }
}

fn walk_leaves(schema: &Schema, msg: &str, prefix: &str, out: &mut BTreeSet<String>, repeats: &mut BTreeSet<String>) {
    let fields = schema
        .messages
        .get(msg)
        .unwrap_or_else(|| panic!("missing message {msg}"));
    for f in fields {
        let path = if prefix.is_empty() {
            f.name.clone()
        } else {
            format!("{}.{}", prefix, f.name)
        };
        let scalar = SCALARS.contains(&f.ty.as_str()) || is_enum(schema, &f.ty, msg);
        if scalar {
            if f.repeated {
                if f.name == "faces" {
                    for i in 0..4 {
                        out.insert(format!("{path}.{i}"));
                    }
                } else {
                    repeats.insert(path);
                }
            } else {
                out.insert(path);
            }
        } else if is_message(schema, &f.ty, msg) {
            let nested = resolve_message(schema, &f.ty, msg).to_string();
            if f.repeated {
                repeats.insert(path);
            } else {
                walk_leaves(schema, &nested, &path, out, repeats);
            }
        } else {
            panic!("unresolved proto type {} at {path} (message {msg})", f.ty);
        }
    }
}

fn load_schema() -> Schema {
    let mut schema = Schema::default();
    for name in ["types.proto", "api.proto"] {
        let src = std::fs::read_to_string(proto_dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        parse_proto(&src, &mut schema);
    }
    schema
}

#[test]
fn field_catalog_covers_every_proto_leaf() {
    let schema = load_schema();
    assert!(schema.messages.contains_key("TelemetryStreamResponse"));
    let mut leaves = BTreeSet::new();
    let mut repeats = BTreeSet::new();
    walk_leaves(&schema, "TelemetryStreamResponse", "", &mut leaves, &mut repeats);

    let catalog: BTreeSet<String> = field_catalog().into_iter().map(|f| f.path).collect();
    let proto_in_catalog: BTreeSet<_> = catalog.iter().filter(|p| !p.starts_with("meta.")).cloned().collect();

    let missing: Vec<_> = leaves.difference(&proto_in_catalog).cloned().collect();
    assert!(
        missing.is_empty(),
        "field_catalog() missing {} proto leaves:\n{}",
        missing.len(),
        missing.join("\n")
    );

    let extra: Vec<_> = proto_in_catalog.difference(&leaves).cloned().collect();
    assert!(
        extra.is_empty(),
        "field_catalog() has {} paths that are not proto leaves:\n{}",
        extra.len(),
        extra.join("\n")
    );

    assert_eq!(
        repeats,
        BTreeSet::from([
            "weapons.weapons".into(),
            "weapons.countermeasures".into(),
            "events.events".into(),
            "actor.state.location.hierarchy".into(),
        ])
    );
}

#[test]
fn live_catalog_covers_repeated_groups_from_mapped_frame() {
    use starcore_sdk::proto::v1 as pb;

    let frame = pb::TelemetryStreamResponse {
        header: Some(pb::FrameHeader {
            sequence: 1,
            game_time_unix_ms: 0,
        }),
        game: Some(pb::GameFrame {
            state: pb::GameState::InGame as i32,
            menu_open: false,
            game_mode: "SC_Default".into(),
            debug: None,
        }),
        weapons: Some(pb::WeaponsFrame {
            settings: Some(pb::WeaponsSettings::default()),
            preset_index: 0,
            preset_name: "All".into(),
            weapons: vec![pb::WeaponState {
                name: "gun".into(),
                is_powered: true,
                ready_to_fire: true,
                contained_in_preset: true,
            }],
            countermeasures: vec![pb::Countermeasures {
                r#type: pb::countermeasures::CountermeasureType::Noise as i32,
                amount: 4,
            }],
        }),
        events: Some(pb::EventsFrame {
            events: vec![pb::GameEvent {
                r#type: pb::game_event::GameEventType::ActorEnterSeat as i32,
            }],
        }),
        actor: Some(pb::ActorFrame {
            vitals: None,
            state: Some(pb::ActorState {
                location: Some(pb::ActorLocation {
                    hierarchy: vec![pb::LocationName {
                        id: "stanton".into(),
                        display_name: "Stanton".into(),
                    }],
                    jurisdiction: None,
                    armistice_zone: false,
                }),
                ..Default::default()
            }),
            environment: None,
        }),
        ..Default::default()
    };
    let (snap, _) = map_frame(&frame, None);
    let paths: BTreeSet<_> = field_catalog_for(Some(&snap)).into_iter().map(|f| f.path).collect();
    for expected in [
        "weapons.weapons.0.name",
        "weapons.weapons.0.is_powered",
        "weapons.weapons.0.ready_to_fire",
        "weapons.weapons.0.contained_in_preset",
        "weapons.countermeasures.0.type",
        "weapons.countermeasures.0.amount",
        "events.events.0.type",
        "actor.state.location.hierarchy.0.id",
        "actor.state.location.hierarchy.0.display_name",
    ] {
        assert!(paths.contains(expected), "missing live path {expected}");
    }
}

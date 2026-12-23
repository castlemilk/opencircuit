//! Checks OpenCircuit files inside a page: the same compiler, rule checks and solver as the engine, without the renderer.
//! Every function takes text and returns JSON, and every answer comes from `opencircuit-core` or `opencircuit-sim`.
use opencircuit_core as core;
use opencircuit_core::{AnalysisMode, SimulationConfig, YamlCompileError};
use opencircuit_sim::run_simulation;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

/// Which engine is answering.
#[wasm_bindgen]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn failure(err: &YamlCompileError) -> Value {
    let mut out = json!({ "message": err.to_string() });
    match err {
        YamlCompileError::Parse(e) => {
            out["kind"] = json!("syntax");
            out["message"] = json!(e.to_string());
            if let Some(at) = e.location() {
                out["line"] = json!(at.line());
                out["column"] = json!(at.column());
            }
        }
        YamlCompileError::InvalidComponent { id, message } => {
            out["kind"] = json!("component");
            out["component"] = json!(id);
            out["message"] = json!(message);
        }
        YamlCompileError::InvalidNet { net, message } => {
            out["kind"] = json!("net");
            out["net"] = json!(net);
            out["message"] = json!(message);
        }
    }
    out
}

/// Reads an `opencircuit: v1` file, routes it, checks every rule, runs it for `seconds` in `steps`, and tests its own assertions.
/// Rules and assertions are judged on the last moment of the run, as the studio does. `record` is the same as
/// `design_record` gives, without building the board twice.
#[wasm_bindgen]
pub fn check_board(source: &str, seconds: f64, steps: u32) -> String {
    check_board_value(source, seconds, steps).to_string()
}

pub fn check_board_value(source: &str, seconds: f64, steps: u32) -> Value {
    let (circuit, notes) = match core::compile_yaml(source) {
        Ok(done) => done,
        Err(err) => return json!({ "ok": false, "error": failure(&err) }),
    };
    let duration_s = if seconds.is_finite() {
        seconds.clamp(0.01, 2.0)
    } else {
        0.4
    };
    let config = SimulationConfig {
        mode: AnalysisMode::Transient,
        time_step_s: duration_s / f64::from(steps.clamp(1, 1000)),
        duration_s,
        ..SimulationConfig::default()
    };
    let run = run_simulation(&circuit, &config);
    let last = run.frames.last();
    let rules = core::run_drc_erc(&circuit, last);
    let promises = core::evaluate_circuit_assertions(&circuit, last, &rules);
    let snapshot = core::build_canonical_snapshot(&circuit);
    let copper = core::audit_copper(&circuit);

    let round = |v: f64| (v * 1e4).round() / 1e4;
    let pads: Vec<Value> = core::board_pads(&circuit)
        .iter()
        .map(|p| {
            json!([
                p.label, p.net, round(p.position_mm.x), round(p.position_mm.y), round(p.size_mm.x),
                round(p.size_mm.y), round(p.corner_mm), round(p.rotation_deg), p.drill_mm.map(round).unwrap_or(0.0)
            ])
        })
        .collect();
    let mut nodes: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut lamps: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    for frame in &run.frames {
        for (name, v) in &frame.node_voltages_v {
            nodes.entry(name).or_default().push(round(*v));
        }
        for (id, state) in &frame.component_states {
            if circuit
                .component(id)
                .is_some_and(|c| c.kind == core::ComponentKind::Led)
            {
                lamps.entry(id).or_default().push(round(state.luminance));
            }
        }
    }
    json!({
        "ok": true,
        "circuit": circuit,
        "notes": notes,
        "rules": rules,
        "pads": pads,
        "order": {
            "ok": !copper.blocks_fabrication(),
            "say": copper.summary(),
            "faults": copper.findings.iter().take(40).collect::<Vec<_>>(),
        },
        "assertions": promises,
        "hash": { "source": snapshot.source_sha256, "circuit": snapshot.sim_semantic_sha256 },
        "record": core::to_canonical_json(&serde_json::to_value(&snapshot).unwrap_or(Value::Null)),
        "run": {
            "seconds": duration_s,
            "converged": run.frames.iter().filter(|f| f.converged).count(),
            "steps": run.frames.len(),
            "nodes": nodes,
            "lamps": lamps,
            "last": last,
        },
    })
}

/// The design record (`opencircuit.design/v2`) for a file, in its one canonical spelling.
#[wasm_bindgen]
pub fn design_record(source: &str) -> String {
    match core::compile_yaml(source) {
        Ok((circuit, _)) => {
            let record = serde_json::to_value(core::build_canonical_snapshot(&circuit))
                .unwrap_or(Value::Null);
            json!({ "ok": true, "record": core::to_canonical_json(&record) }).to_string()
        }
        Err(err) => json!({ "ok": false, "error": failure(&err) }).to_string(),
    }
}

/// Reads an `ocspec` part and runs the engine's checks on it.
#[wasm_bindgen]
pub fn check_part(source: &str) -> String {
    match core::parse_component_spec(source) {
        Ok(spec) => {
            json!({ "ok": true, "part": spec, "report": core::validate_component_spec(&spec) })
        }
        Err(message) => json!({ "ok": false, "error": { "message": message } }),
    }
    .to_string()
}

/// A short line for every part in the library.
#[wasm_bindgen]
pub fn list_parts() -> String {
    let parts: Vec<Value> = core::component_catalog()
        .iter()
        .map(|p| {
            json!({
                "part_id": p.part_id, "mpn": p.mpn, "maker": p.manufacturer, "name": p.name, "category": p.category,
                "kind": p.kind, "pins": p.pins.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!(parts).to_string()
}

/// One library part as an `ocspec` file.
#[wasm_bindgen]
pub fn part_source(part_id: &str) -> Option<String> {
    let part = core::find_catalog_part(part_id)?;
    core::ComponentSpec::from_catalog_part(&part).to_yaml().ok()
}

/// The pads of a library part, as its data sheet has them: package, pads with their pin names, and the body where it is wider.
/// `null` when the library doesn't know its pads.
#[wasm_bindgen]
pub fn part_pads(part_id: &str) -> String {
    pads_value(part_id).to_string()
}

pub fn pads_value(part_id: &str) -> Value {
    let Some(part) = core::find_catalog_part(part_id) else {
        return Value::Null;
    };
    let file = format!("opencircuit: v1\nname: one\ncomponents:\n  U1: {{ part_id: {part_id} }}\n");
    let Ok((circuit, _)) = core::compile_yaml(&file) else {
        return Value::Null;
    };
    let Some(chip) = circuit.components.first() else {
        return Value::Null;
    };
    let Ok(land) = core::land_pattern(chip) else {
        return Value::Null;
    };
    let sheet: BTreeMap<_, _> = core::data_sheet_pins(chip).into_iter().collect();
    let mut names = vec![Vec::new(); land.lands.len()];
    for (name, i) in &land.pins {
        names[*i].push(name.clone());
    }
    let round = |v: f64| (v * 1e4).round() / 1e4;
    let pads: Vec<Value> = land
        .lands
        .iter()
        .zip(names)
        .map(|(l, n)| {
            json!([
                l.number, sheet.get(&l.number).map_or_else(|| n.join("/"), |all| all.join("/")), round(l.at_mm.x), round(l.at_mm.y), round(l.size_mm.x), round(l.size_mm.y),
                round(l.corner_mm), round(l.drill_mm.unwrap_or(0.0))
            ])
        })
        .collect();
    json!({ "part_id": part_id, "mpn": part.mpn, "name": part.name, "maker": part.manufacturer, "package": land.package, "body": land.body_mm, "pads": pads })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAMP: &str = "opencircuit: v1\nname: Lamp\ncomponents:\n  V1: { type: voltage_source, value: 5 }\n  R1: { type: resistor, value: 330R }\n  D1: { type: led, color: red }\nnets:\n  VCC: [V1.+, R1.1]\n  LAMP: [R1.2, D1.A]\n  GND: [V1.-, D1.K]\nassertions:\n  - { id: lit, kind: led_active, component: D1 }\n";

    #[test]
    fn a_good_file_lights_its_lamp() {
        let out = check_board_value(LAMP, 0.1, 160);
        assert_eq!(out["ok"], true, "{out}");
        assert_eq!(out["assertions"]["all_passed"], true);
        assert_eq!(
            out["run"]["lamps"]["D1"].as_array().unwrap().len(),
            out["run"]["steps"].as_u64().unwrap() as usize
        );
        assert_eq!(out["hash"]["source"].as_str().unwrap().len(), 64);
    }

    #[test]
    fn a_bad_file_says_where() {
        let out = check_board_value(&LAMP.replace("type: led", "type: lamp"), 0.1, 160);
        assert_eq!(out["ok"], false);
        assert_eq!(out["error"]["kind"], "syntax");
        assert_eq!(out["error"]["line"], 6);
    }

    #[test]
    fn a_good_file_can_be_ordered_and_shows_its_pads() {
        let out = check_board_value(LAMP, 0.1, 160);
        assert_eq!(out["order"]["ok"], true, "{}", out["order"]);
        assert_eq!(out["pads"].as_array().unwrap().len(), 6);
        let missed = "routing:\n  explicit_traces:\n    - { net: LAMP, layer: top, width_mm: 0.3, points: [[0, 10], [3, 10]] }\n";
        let cut = check_board_value(&format!("{LAMP}{missed}"), 0.1, 160);
        assert_eq!(cut["order"]["ok"], false, "{}", cut["order"]);
    }

    #[test]
    fn a_chip_has_the_pads_of_its_data_sheet() {
        let out = pads_value("mcp6002");
        assert_eq!(out["package"], "SOIC-8");
        assert_eq!(out["pads"].as_array().unwrap().len(), 8);
        let radio = pads_value("esp32_s3_wroom_1").to_string();
        assert!(radio.contains("IO18") && radio.contains("IO48"), "{radio}");
        assert!(pads_value("not_a_part").is_null());
    }

    #[test]
    fn a_library_part_passes_its_own_checks() {
        let src = part_source("mcp6002").expect("in the library");
        let out: Value = serde_json::from_str(&check_part(&src)).unwrap();
        assert_eq!(out["report"]["valid"], true, "{}", out["report"]);
    }
}

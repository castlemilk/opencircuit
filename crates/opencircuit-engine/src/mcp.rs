//! OpenCircuit Native Model Context Protocol (MCP) Server (`opencircuit-engine mcp`).
//!
//! Speaks JSON-RPC 2.0 over newline-delimited stdio (MCP 2025-03-26 / 2024-11-05)
//! so AI agents (Claude Desktop, Cursor, Antigravity, Codex, custom orchestrators)
//! can build circuits, ingest datasheets to `ocspec/v1`, drop & move localized EMI /
//! thermal noise emitters, run MNA / AC Bode / Monte Carlo / Thermal-PDN FEM / SI /
//! DRC analysis, optimize PCB placement, and export fabrication artifacts directly.

use anyhow::Result;
use opencircuit_core as core;
use opencircuit_sim as sim;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

const PROTOCOL_VERSION: &str = "2025-03-26";
const SERVER_NAME: &str = "opencircuit-mcp";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Stateful in-memory workspace shared across MCP tool & resource calls in a session.
pub struct McpServer {
    circuits: BTreeMap<String, core::Circuit>,
    active_circuit_id: String,
    sim_config: core::SimulationConfig,
}

impl McpServer {
    pub fn new() -> Self {
        Self {
            circuits: BTreeMap::new(),
            active_circuit_id: "mosfet_led_driver".to_string(),
            sim_config: core::SimulationConfig::default(),
        }
    }

    /// Runs the stdio newline-delimited JSON-RPC 2.0 MCP server loop until EOF.
    pub fn run_stdio(&mut self) -> Result<()> {
        let stdin = io::stdin();
        let stdout = io::stdout();
        let mut out = io::BufWriter::new(stdout.lock());

        for line in stdin.lock().lines() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(req) => {
                    if let Some(resp) = self.handle_jsonrpc(&req) {
                        serde_json::to_writer(&mut out, &resp)?;
                        out.write_all(b"\n")?;
                        out.flush()?;
                    }
                }
                Err(e) => {
                    let err_resp = json!({
                        "jsonrpc": "2.0",
                        "id": Value::Null,
                        "error": { "code": -32700, "message": format!("Parse error: {e}") }
                    });
                    serde_json::to_writer(&mut out, &err_resp)?;
                    out.write_all(b"\n")?;
                    out.flush()?;
                }
            }
        }
        Ok(())
    }

    /// Handles a single JSON-RPC 2.0 request or notification; returns `None` for notifications.
    pub fn handle_jsonrpc(&mut self, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // Notifications have no `id` and expect no reply
        if id.is_none() || method.starts_with("notifications/") {
            return None;
        }
        let id_val = id.unwrap_or(Value::Null);

        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": {
                    "name": SERVER_NAME,
                    "version": SERVER_VERSION
                },
                "instructions": "OpenCircuit EDA MCP server: design, simulate, stress-test with localized EMI/thermal noise components, optimize PCB placement, ingest datasheets to ocspec/v1, and export Gerber/IPC-2581/STEP manufacturing outputs."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tool_definitions() })),
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                match self.call_tool(name, &args) {
                    Ok(payload) => Ok(json!({
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
                        }],
                        "structuredContent": payload,
                        "isError": false
                    })),
                    Err(msg) => Ok(json!({
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    })),
                }
            }
            "resources/list" => Ok(json!({ "resources": self.list_resources() })),
            "resources/read" => {
                let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
                self.read_resource(uri)
            }
            "prompts/list" => Ok(json!({ "prompts": prompt_definitions() })),
            "prompts/get" => {
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                get_prompt(name, &args)
            }
            other => Err((-32601, format!("Method not found: {other}"))),
        };

        Some(match result {
            Ok(res) => json!({ "jsonrpc": "2.0", "id": id_val, "result": res }),
            Err((code, message)) => json!({
                "jsonrpc": "2.0",
                "id": id_val,
                "error": { "code": code, "message": message }
            }),
        })
    }

    fn resolve_circuit_id(&mut self, args: &Value) -> Result<String, String> {
        let id = args
            .get("circuit_id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.active_circuit_id)
            .to_string();
        if self.circuits.contains_key(&id) {
            return Ok(id);
        }
        let norm = id.replace('-', "_");
        if self.circuits.contains_key(&norm) {
            return Ok(norm);
        }
        let hyphen = id.replace('_', "-");
        if self.circuits.contains_key(&hyphen) {
            return Ok(hyphen);
        }
        for candidate in [&id, &norm] {
            if let Some(mut c) = core::load_preset(candidate) {
                c.id = candidate.clone();
                self.circuits.insert(c.id.clone(), c);
                return Ok(candidate.clone());
            }
        }
        let mut available: Vec<String> = self.circuits.keys().cloned().collect();
        for p in core::list_presets() {
            if !self.circuits.contains_key(p.id) {
                available.push(p.id.to_string());
            }
        }
        Err(format!(
            "Circuit '{id}' not found in MCP workspace. Available: {:?}",
            available
        ))
    }

    fn call_tool(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        match name {
            "list_presets" => {
                let presets: Vec<Value> = core::list_presets()
                    .into_iter()
                    .map(|p| {
                        json!({
                            "id": p.id,
                            "name": p.name,
                            "category": p.category,
                            "description": p.description
                        })
                    })
                    .collect();
                Ok(json!({
                    "count": presets.len(),
                    "active_circuit_id": self.active_circuit_id,
                    "presets": presets
                }))
            }
            "load_preset" => {
                let preset_id = args
                    .get("preset_id")
                    .and_then(Value::as_str)
                    .ok_or("Missing required argument 'preset_id'")?;
                let mut c = core::load_preset(preset_id)
                    .ok_or_else(|| format!("Unknown preset '{preset_id}'"))?;
                c.id = preset_id.to_string();
                let summary = json!({
                    "circuit_id": c.id,
                    "name": c.name,
                    "components": c.components.len(),
                    "nets": c.nets.len(),
                    "board_mm": [c.board.width_mm, c.board.height_mm],
                    "board_style": c.board.style
                });
                self.active_circuit_id = c.id.clone();
                self.circuits.insert(c.id.clone(), c);
                Ok(summary)
            }
            "list_workspace_circuits" => {
                let items: Vec<Value> = self
                    .circuits
                    .values()
                    .map(|c| {
                        json!({
                            "id": c.id,
                            "name": c.name,
                            "components": c.components.len(),
                            "nets": c.nets.len(),
                            "noise_emitters": c.spatial_noise_probes.len(),
                            "active": c.id == self.active_circuit_id
                        })
                    })
                    .collect();
                Ok(json!({ "active_circuit_id": self.active_circuit_id, "circuits": items }))
            }
            "compile_yaml_circuit" => {
                let yaml = args
                    .get("yaml_source")
                    .and_then(Value::as_str)
                    .ok_or("Missing required argument 'yaml_source'")?;
                let (mut circuit, diagnostics) =
                    core::compile_yaml(yaml).map_err(|e| format!("YAML compile error: {e}"))?;
                if circuit.traces.is_empty() {
                    core::autoroute_board(&mut circuit);
                }
                let id = circuit.id.clone();
                let resp = json!({
                    "circuit_id": id,
                    "name": circuit.name,
                    "components": circuit.components.len(),
                    "nets": circuit.nets.len(),
                    "traces": circuit.traces.len(),
                    "open_connections": core::open_connections(&circuit),
                    "diagnostics": diagnostics
                });
                self.active_circuit_id = circuit.id.clone();
                self.circuits.insert(circuit.id.clone(), circuit);
                Ok(resp)
            }
            "export_circuit_yaml" => {
                let id = self.resolve_circuit_id(args)?;
                let c = &self.circuits[&id];
                let yaml = core::export_yaml(c).map_err(|e| format!("YAML export error: {e}"))?;
                Ok(json!({ "circuit_id": id, "yaml": yaml }))
            }
            "search_component_catalog" => {
                let q = args
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let cat_filter = args
                    .get("category")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(15)
                    .clamp(1, 100) as usize;
                let catalog = core::component_catalog();
                let matches: Vec<Value> = catalog
                    .iter()
                    .filter(|p| {
                        let cat_ok = cat_filter.is_empty()
                            || p.category.to_ascii_lowercase().contains(&cat_filter);
                        let hay = format!(
                            "{} {} {} {} {} {} {}",
                            p.part_id,
                            p.mpn,
                            p.manufacturer,
                            p.name,
                            p.category,
                            p.package,
                            p.summary
                        )
                        .to_ascii_lowercase();
                        cat_ok && (q.is_empty() || hay.contains(&q))
                    })
                    .take(limit)
                    .map(|p| {
                        json!({
                            "part_id": p.part_id,
                            "mpn": p.mpn,
                            "manufacturer": p.manufacturer,
                            "name": p.name,
                            "category": p.category,
                            "package": p.package,
                            "summary": p.summary,
                            "pins": p.pins.iter().map(|pin| pin.name.as_str()).collect::<Vec<_>>(),
                            "unit_price_usd": p.unit_price_usd,
                            "datasheet_specs": p.specs
                        })
                    })
                    .collect();
                Ok(json!({ "total_catalog_size": catalog.len(), "returned": matches.len(), "parts": matches }))
            }
            "ingest_datasheet_to_spec" => {
                let raw = if let Some(sample_id) = args.get("sample_id").and_then(Value::as_str) {
                    core::sample_datasheet_presets()
                        .into_iter()
                        .find(|s| s.id.eq_ignore_ascii_case(sample_id))
                        .map(|s| s.raw_content)
                        .ok_or_else(|| format!("Unknown sample_id '{sample_id}'"))?
                } else {
                    args.get("raw_content")
                        .and_then(Value::as_str)
                        .ok_or("Provide either 'raw_content' or 'sample_id'")?
                        .to_string()
                };
                let ingest = core::auto_process_datasheet_to_spec(&raw);
                let mut placed_id = None;
                if args
                    .get("place_on_circuit")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    let cid = self.resolve_circuit_id(args)?;
                    let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                    let refdes = next_refdes(c, ingest.spec.simulation.kind.designator_prefix());
                    let x = args.get("x_mm").and_then(Value::as_f64).unwrap_or(0.0);
                    let y = args.get("y_mm").and_then(Value::as_f64).unwrap_or(0.0);
                    let comp = ingest.spec.to_opencircuit_component(&refdes, core::Vec2::new(x, y));
                    c.components.push(comp);
                    c.rebuild_nets_from_pins();
                    placed_id = Some(refdes);
                }
                Ok(json!({
                    "source_format": ingest.source_format,
                    "mpn": ingest.spec.mpn,
                    "validation": ingest.validation,
                    "extracted_fields": ingest.extracted_fields.len(),
                    "placed_component_id": placed_id,
                    "yaml": ingest.yaml,
                    "spec": ingest.spec
                }))
            }
            "add_or_move_component" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let x = args.get("x_mm").and_then(Value::as_f64);
                let y = args.get("y_mm").and_then(Value::as_f64);

                if let Some(comp_id) = args.get("component_id").and_then(Value::as_str) {
                    if let Some(comp) = c.components.iter_mut().find(|k| k.id == comp_id) {
                        if let Some(nx) = x {
                            comp.position_mm.x = nx;
                        }
                        if let Some(ny) = y {
                            comp.position_mm.y = ny;
                        }
                        if let Some(rot) = args.get("rotation_deg").and_then(Value::as_f64) {
                            comp.rotation_deg = rot;
                        }
                        if let Some(val) = args.get("primary_value").and_then(Value::as_f64) {
                            comp.params.primary_value = val;
                        }
                        if let Some(pins_obj) = args.get("pin_nets").and_then(Value::as_object) {
                            for (pname, net_val) in pins_obj {
                                if let Some(net_s) = net_val.as_str() {
                                    if let Some(pin) = comp.pins.iter_mut().find(|p| p.name == *pname) {
                                        pin.net_name = net_s.to_string();
                                    }
                                }
                            }
                        }
                        let updated = comp.clone();
                        c.rebuild_nets_from_pins();
                        let routing = core::autoroute_board(c);
                        return Ok(json!({ "action": "updated", "circuit_id": cid, "component": updated, "routing": routing }));
                    }
                }

                // Otherwise add a new component (catalog part_id OR primitive kind)
                let pos = core::Vec2::new(x.unwrap_or(0.0), y.unwrap_or(0.0));
                let mut new_comp = if let Some(part_id) = args.get("part_id").and_then(Value::as_str) {
                    let part = core::find_catalog_part(part_id)
                        .ok_or_else(|| format!("Catalog part '{part_id}' not found"))?;
                    let spec = core::ComponentSpec::from_catalog_part(&part);
                    let refdes = next_refdes(c, spec.simulation.kind.designator_prefix());
                    spec.to_opencircuit_component(&refdes, pos)
                } else {
                    let kind_str = args
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("resistor");
                    let kind = parse_component_kind(kind_str);
                    let prefix = prefix_for_kind(kind);
                    let refdes = next_refdes(c, prefix);
                    let val = args.get("primary_value").and_then(Value::as_f64).unwrap_or(1000.0);
                    let mut comp = core::make_component(&refdes, kind, pos);
                    comp.params.primary_value = val;
                    if let Some(lbl) = args.get("label").and_then(Value::as_str) {
                        comp.label = lbl.to_string();
                    }
                    comp
                };

                if let Some(pins_obj) = args.get("pin_nets").and_then(Value::as_object) {
                    for (pname, net_val) in pins_obj {
                        if let Some(net_s) = net_val.as_str() {
                            if let Some(pin) = new_comp.pins.iter_mut().find(|p| p.name == *pname) {
                                pin.net_name = net_s.to_string();
                            }
                        }
                    }
                }
                let created = new_comp.clone();
                c.components.push(new_comp);
                c.rebuild_nets_from_pins();
                let routing = core::autoroute_board(c);
                Ok(json!({ "action": "added", "circuit_id": cid, "component": created, "routing": routing }))
            }
            "add_noise_emitter" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let kind_str = args
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("emi_radiator");
                let kind = parse_noise_kind(kind_str);

                if let Some(probe_id) = args.get("probe_id").and_then(Value::as_str) {
                    if let Some(p) = c.spatial_noise_probes.iter_mut().find(|p| p.id == probe_id) {
                        if let Some(nx) = args.get("x_mm").and_then(Value::as_f64) {
                            p.position_mm.x = nx;
                        }
                        if let Some(ny) = args.get("y_mm").and_then(Value::as_f64) {
                            p.position_mm.y = ny;
                        }
                        if let Some(r) = args.get("radius_mm").and_then(Value::as_f64) {
                            p.radius_mm = r.clamp(2.0, 60.0);
                        }
                        if let Some(a) = args.get("amplitude_v").and_then(Value::as_f64) {
                            p.amplitude_v = a.clamp(0.0, 20.0);
                        }
                        if let Some(f) = args.get("frequency_hz").and_then(Value::as_f64) {
                            p.frequency_hz = f.clamp(0.5, 50_000.0);
                        }
                        if let Some(en) = args.get("enabled").and_then(Value::as_bool) {
                            p.enabled = en;
                        }
                        return Ok(json!({ "action": "updated", "circuit_id": cid, "probe": p.clone() }));
                    }
                }

                let prefix = match kind {
                    core::NoiseSourceKind::EmiRadiator => "EMI",
                    core::NoiseSourceKind::ThermalHotspot => "THM",
                    core::NoiseSourceKind::GroundBounce => "GBN",
                    core::NoiseSourceKind::EsdZap => "ESD",
                };
                let mut idx = 1usize;
                let probe_id = loop {
                    let cand = format!("{prefix}{idx}");
                    if !c.spatial_noise_probes.iter().any(|p| p.id == cand) {
                        break cand;
                    }
                    idx += 1;
                };
                let probe = core::SpatialNoiseSource {
                    id: probe_id,
                    label: args
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("Board Noise Emitter")
                        .to_string(),
                    kind,
                    position_mm: core::Vec2::new(
                        args.get("x_mm").and_then(Value::as_f64).unwrap_or(10.0),
                        args.get("y_mm").and_then(Value::as_f64).unwrap_or(4.0),
                    ),
                    radius_mm: args.get("radius_mm").and_then(Value::as_f64).unwrap_or(16.0),
                    amplitude_v: args.get("amplitude_v").and_then(Value::as_f64).unwrap_or(2.2),
                    frequency_hz: args.get("frequency_hz").and_then(Value::as_f64).unwrap_or(60.0),
                    enabled: args.get("enabled").and_then(Value::as_bool).unwrap_or(true),
                };
                c.spatial_noise_probes.push(probe.clone());
                Ok(json!({
                    "action": "added",
                    "circuit_id": cid,
                    "probe": probe,
                    "active_emitters": c.spatial_noise_probes.iter().filter(|p| p.enabled).count()
                }))
            }
            "analyze_circuit_performance" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = &self.circuits[&cid];
                let target_net = args.get("bode_net").and_then(Value::as_str);
                let report = sim::analyze_circuit_performance(c, &self.sim_config, target_net);
                serde_json::to_value(report).map_err(|e| e.to_string())
            }
            "calculate_trace_impedance" => {
                let inp = core::ImpedanceCalcInput {
                    topology: args
                        .get("topology")
                        .and_then(Value::as_str)
                        .unwrap_or("microstrip")
                        .to_string(),
                    width_mm: args.get("width_mm").and_then(Value::as_f64).unwrap_or(0.35),
                    spacing_mm: args.get("spacing_mm").and_then(Value::as_f64).unwrap_or(0.20),
                    dielectric_h_mm: args
                        .get("dielectric_h_mm")
                        .and_then(Value::as_f64)
                        .unwrap_or(0.20),
                    copper_oz: args.get("copper_oz").and_then(Value::as_f64).unwrap_or(1.0),
                    epsilon_r: args.get("epsilon_r").and_then(Value::as_f64).unwrap_or(4.2),
                };
                let res = core::calculate_ipc2141_impedance(&inp);
                serde_json::to_value(res).map_err(|e| e.to_string())
            }
            "run_monte_carlo" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = &self.circuits[&cid];
                let trials = args.get("trials").and_then(Value::as_u64).unwrap_or(25).clamp(5, 100) as usize;
                let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(42);
                let res = sim::run_monte_carlo(c, trials, seed);
                serde_json::to_value(res).map_err(|e| e.to_string())
            }
            "analyze_si_and_thermal_fem" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = &self.circuits[&cid];
                let mut live = sim::LiveSimulator::new(c.clone(), self.sim_config.clone());
                let frame = live.solve_dc_operating_point();
                let fem = sim::solve_board_thermal_pdn_fem(c, &frame);
                let net_name = args
                    .get("net_name")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| c.nets.iter().find(|n| !n.is_ground).map(|n| n.name.clone()))
                    .unwrap_or_else(|| "VCC".into());
                let sparam = sim::run_sparameter_sweep(c, &net_name, 50.0);
                let tdr = sim::run_tdr_analysis(c, &net_name);
                let eye = sim::simulate_eye_diagram(c, &net_name, 1.0);
                Ok(json!({
                    "circuit_id": cid,
                    "net_name": net_name,
                    "thermal_fem": {
                        "peak_temp_c": fem.max_temp_c,
                        "min_temp_c": fem.min_temp_c,
                        "max_ir_drop_mv": fem.max_ir_drop_mv,
                        "grid_dims": [fem.nx, fem.ny]
                    },
                    "sparam_summary": {
                        "z0_ohms": sparam.z0_ohms,
                        "bandwidth_3db_ghz": sparam.bandwidth_3db_ghz,
                        "worst_s11_db": sparam.worst_s11_db,
                        "insertion_loss_1ghz_db": sparam.insertion_loss_1ghz_db
                    },
                    "tdr_summary": {
                        "nominal_z0_ohms": tdr.nominal_z0_ohms,
                        "max_z_ohms": tdr.max_z_ohms,
                        "min_z_ohms": tdr.min_z_ohms,
                        "via_count": tdr.via_count
                    },
                    "eye_diagram": {
                        "eye_height_mv": eye.eye_height_mv,
                        "eye_width_ui": eye.eye_width_ui,
                        "rise_time_ps": eye.rise_time_ps,
                        "mask_passed": eye.mask_passed
                    }
                }))
            }
            "optimize_layout_and_drc" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let strat = match args.get("strategy").and_then(Value::as_str).unwrap_or("signal_flow") {
                    "min_wirelength" => core::PlacementStrategy::MinWirelength,
                    "thermal_spread" => core::PlacementStrategy::ThermalSpread,
                    "compact_grid" => core::PlacementStrategy::CompactGrid,
                    _ => core::PlacementStrategy::SignalFlow,
                };
                let mut live = sim::LiveSimulator::new(c.clone(), self.sim_config.clone());
                let pre_frame = live.solve_dc_operating_point();
                let metrics = core::optimize_placement(c, strat, Some(&pre_frame));
                let mut post_sim = sim::LiveSimulator::new(c.clone(), self.sim_config.clone());
                let frame = post_sim.solve_dc_operating_point();
                let drc = core::run_drc_erc(c, Some(&frame));
                Ok(json!({
                    "circuit_id": cid,
                    "layout_metrics": metrics,
                    "open_connections": core::open_connections(c),
                    "drc": drc
                }))
            }
            "export_fabrication" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = &self.circuits[&cid];
                let fmt = args
                    .get("format")
                    .and_then(Value::as_str)
                    .unwrap_or("cam_manifest");
                match fmt {
                    "bom_csv" => Ok(json!({ "format": "bom_csv", "content": core::export_bom_csv(c) })),
                    "spice" => Ok(json!({ "format": "spice", "content": core::export_spice_netlist(c) })),
                    "spice_subckt" => Ok(json!({
                        "format": "spice_subckt",
                        "ports": core::collect_subckt_ports(c),
                        "content": core::export_spice_subckt(c)
                    })),
                    "assembly_svg" => {
                        let svg = core::export_assembly_drawing_svg(c);
                        Ok(json!({
                            "format": "assembly_svg",
                            "bytes": svg.len(),
                            "content": svg
                        }))
                    }
                    "schematic_svg" => {
                        let svg = core::export_schematic_drawing_svg(c);
                        Ok(json!({
                            "format": "schematic_svg",
                            "bytes": svg.len(),
                            "content": svg
                        }))
                    }
                    "printpack_pdf" => {
                        let pdf = core::export_print_pack_pdf(c);
                        let sha256 = core::sha256_hex(&pdf);
                        Ok(json!({
                            "format": "printpack_pdf",
                            "pages": 3,
                            "bytes": pdf.len(),
                            "sha256": sha256,
                            "header": String::from_utf8_lossy(&pdf[..8.min(pdf.len())])
                        }))
                    }
                    "kicad_sch" => {
                        let content = core::export_kicad_sch(c);
                        Ok(json!({
                            "format": "kicad_sch",
                            "bytes": content.len(),
                            "content": content
                        }))
                    }
                    "kicad_pcb" => {
                        let content = core::export_kicad_pcb(c);
                        Ok(json!({
                            "format": "kicad_pcb",
                            "bytes": content.len(),
                            "content": content
                        }))
                    }
                    "ibom_html" => {
                        let content = core::export_interactive_bom_html(c);
                        Ok(json!({
                            "format": "ibom_html",
                            "bytes": content.len(),
                            "sha256": core::sha256_hex(content.as_bytes()),
                            "content": content
                        }))
                    }
                    "ipc2581" => Ok(json!({
                        "format": "ipc2581",
                        "bytes": core::export_ipc2581_xml(c).len(),
                        "preview": core::export_ipc2581_xml(c).chars().take(1200).collect::<String>()
                    })),
                    "step" => {
                        let step = core::export_board_step_ap214(c);
                        Ok(json!({
                            "format": "step_ap214",
                            "bytes": step.len(),
                            "preview": step.chars().take(1000).collect::<String>()
                        }))
                    }
                    "canonical_v2" => {
                        let snap = core::build_canonical_snapshot(c);
                        let snap_val = serde_json::to_value(&snap).unwrap_or(Value::Null);
                        let canonical_json = core::to_canonical_json(&snap_val);
                        Ok(json!({
                            "format": "canonical_v2",
                            "schema": snap.schema,
                            "source_sha256": snap.source_sha256,
                            "sim_semantic_sha256": snap.sim_semantic_sha256,
                            "bytes": canonical_json.len(),
                            "snapshot": snap,
                            "canonical_json": canonical_json
                        }))
                    }
                    _ => {
                        let pkg = core::generate_cam_package(c);
                        let files: Vec<Value> = pkg
                            .files
                            .iter()
                            .map(|f| {
                                json!({
                                    "filename": f.filename,
                                    "layer_role": f.layer_role,
                                    "format": f.format,
                                    "bytes": f.content.len()
                                })
                            })
                            .collect();
                        let copper = core::audit_copper(c);
                        Ok(json!({
                            "format": "cam_manifest",
                            "safe_to_fabricate": !copper.blocks_fabrication(),
                            "copper_check": copper,
                            "circuit_id": cid,
                            "file_count": files.len(),
                            "files": files
                        }))
                    }
                }
            }
            "auto_fix_drc" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let mut live = sim::LiveSimulator::new(c.clone(), self.sim_config.clone());
                let frame = live.solve_dc_operating_point();
                let fix = core::auto_fix_drc_with_rules(c, Some(&frame), &core::DesignRules::default());
                serde_json::to_value(fix).map_err(|e| e.to_string())
            }
            "inject_component_fault" => {
                let cid = self.resolve_circuit_id(args)?;
                let comp_id = args
                    .get("component_id")
                    .and_then(Value::as_str)
                    .ok_or("Missing required argument 'component_id'")?;
                let fault = args
                    .get("fault_mode")
                    .and_then(Value::as_str)
                    .unwrap_or("normal")
                    .to_ascii_lowercase();
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let comp = c
                    .components
                    .iter_mut()
                    .find(|x| x.id == comp_id)
                    .ok_or_else(|| format!("Component '{comp_id}' not found in '{cid}'"))?;
                if fault == "open" || fault == "open_circuit" {
                    comp.metadata.insert("fault".into(), "open".into());
                } else if fault == "short" || fault == "short_circuit" {
                    comp.metadata.insert("fault".into(), "short".into());
                } else {
                    comp.metadata.remove("fault");
                }
                let applied = comp
                    .metadata
                    .get("fault")
                    .cloned()
                    .unwrap_or_else(|| "normal".into());
                let mut live = sim::LiveSimulator::new(c.clone(), self.sim_config.clone());
                let frame = live.solve_dc_operating_point();
                Ok(json!({
                    "circuit_id": cid,
                    "component_id": comp_id,
                    "fault_mode": applied,
                    "total_power_w": frame.total_power_w,
                    "peak_temperature_c": frame.peak_temperature_c,
                    "component_state": frame.component_states.get(comp_id),
                    "node_voltages_v": frame.node_voltages_v
                }))
            }
            "generate_design_review" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = &self.circuits[&cid];
                let dossier = sim::generate_design_review_report(c, &self.sim_config, &core::DesignRules::default());
                serde_json::to_value(dossier).map_err(|e| e.to_string())
            }
            "add_keepout_zone" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                if args.get("clear_all").and_then(Value::as_bool).unwrap_or(false) {
                    c.board.keepouts.clear();
                    let drc = core::run_drc_erc(c, None);
                    return Ok(json!({
                        "action": "cleared",
                        "circuit_id": cid,
                        "total_keepouts": 0,
                        "drc_errors": drc.error_count
                    }));
                }
                let kind_str = args
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("rf_antenna");
                let kind = core::KeepoutKind::parse_str(kind_str);
                let mut idx = 1usize;
                let ko_id = loop {
                    let cand = format!("KO{idx}");
                    if !c.board.keepouts.iter().any(|k| k.id == cand) {
                        break cand;
                    }
                    idx += 1;
                };
                let label = args
                    .get("label")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| kind.display_name().to_string());
                let x = args
                    .get("x_mm")
                    .and_then(Value::as_f64)
                    .unwrap_or(c.board.width_mm * 0.5 - 10.0);
                let y = args
                    .get("y_mm")
                    .and_then(Value::as_f64)
                    .unwrap_or(-c.board.height_mm * 0.5 + 8.0);
                let w = args.get("width_mm").and_then(Value::as_f64).unwrap_or(16.0).clamp(3.0, 80.0);
                let h = args.get("height_mm").and_then(Value::as_f64).unwrap_or(11.0).clamp(3.0, 80.0);
                let zone = core::KeepoutZone {
                    id: ko_id,
                    label,
                    kind,
                    center_mm: core::Vec2::new(x, y),
                    width_mm: w,
                    height_mm: h,
                };
                c.board.keepouts.push(zone.clone());
                let drc = core::run_drc_erc(c, None);
                let ko_violations: Vec<_> = drc
                    .violations
                    .iter()
                    .filter(|v| v.code == "DRC-301")
                    .cloned()
                    .collect();
                Ok(json!({
                    "action": "added",
                    "circuit_id": cid,
                    "keepout": zone,
                    "total_keepouts": c.board.keepouts.len(),
                    "drc_301_count": ko_violations.len(),
                    "violations": ko_violations
                }))
            }
            "add_mounting_holes" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                        .circuits
                        .get_mut(&cid)
                        .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                if args.get("clear_all").and_then(Value::as_bool).unwrap_or(false) {
                    c.board.mounting_holes.clear();
                    return Ok(json!({
                        "action": "cleared",
                        "circuit_id": cid,
                        "total_holes": 0
                    }));
                }
                if let Some(preset) = args.get("preset").and_then(Value::as_str) {
                    let metric = match preset.to_ascii_lowercase().as_str() {
                        "corners_m2" | "m2" => "M2",
                        "corners_m2_5" | "corners_m2.5" | "m2.5" | "m2_5" => "M2.5",
                        _ => "M3",
                    };
                    c.board.add_corner_mounting_holes(metric);
                } else if args.get("x_mm").is_some() || args.get("y_mm").is_some() {
                    let mut idx = 1usize;
                    let mh_id = loop {
                        let cand = format!("MH{idx}");
                        if !c.board.mounting_holes.iter().any(|h| h.id == cand) {
                            break cand;
                        }
                        idx += 1;
                    };
                    let drill_mm = args.get("drill_mm").and_then(Value::as_f64).unwrap_or(3.2).clamp(1.0, 10.0);
                    let pad_mm = args.get("pad_mm").and_then(Value::as_f64).unwrap_or(drill_mm + 3.0).max(drill_mm + 1.0);
                    c.board.mounting_holes.push(core::MountingHole {
                        id: mh_id,
                        position_mm: core::Vec2::new(
                            args.get("x_mm").and_then(Value::as_f64).unwrap_or(0.0),
                            args.get("y_mm").and_then(Value::as_f64).unwrap_or(0.0),
                        ),
                        drill_mm,
                        pad_mm,
                        plated: args.get("plated").and_then(Value::as_bool).unwrap_or(true),
                    });
                } else {
                    c.board.add_corner_mounting_holes("M3");
                }
                let drc = core::run_drc_erc(c, None);
                let dfm_302: Vec<_> = drc
                    .violations
                    .iter()
                    .filter(|v| v.code == "DFM-302")
                    .cloned()
                    .collect();
                Ok(json!({
                    "action": "updated",
                    "circuit_id": cid,
                    "total_holes": c.board.mounting_holes.len(),
                    "mounting_holes": c.board.mounting_holes,
                    "dfm_302_count": dfm_302.len(),
                    "violations": dfm_302
                }))
            }
            "get_opencircuit_spec" => Ok(opencircuit_spec_payload()),
            "build_and_verify_circuit" => {
                let yaml_source = args
                    .get("yaml_source")
                    .and_then(Value::as_str)
                    .ok_or("Missing required argument 'yaml_source'")?;
                let variant = args.get("variant").and_then(Value::as_str);
                let auto_fix = args
                    .get("auto_fix_drc")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let run_sim = args
                    .get("run_simulation")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let sim_steps = args
                    .get("sim_steps")
                    .and_then(Value::as_u64)
                    .unwrap_or(40)
                    .clamp(5, 200) as usize;

                let (mut circuit, diagnostics) = core::compile_yaml_with_variant(yaml_source, variant).map_err(|e| {
                    format!(
                        "OpenCircuit YAML compile error: {e}. Call `get_opencircuit_spec` for exact schema, valid component types, pin names, sources, layers, routing rules, constraints, variants, and assertions."
                    )
                })?;

                let rules = core::resolve_design_rules_for_circuit(&circuit);
                let drc_before = core::run_drc_erc_with_rules(&circuit, None, &rules);
                let mut autofix_report = None;
                let drc_final = if auto_fix && drc_before.error_count > 0 {
                    let rep = core::auto_fix_drc_with_rules(&mut circuit, None, &rules);
                    autofix_report = Some(rep);
                    core::run_drc_erc_with_rules(&circuit, None, &rules)
                } else {
                    drc_before.clone()
                };

                // Summarize routed copper by layer
                let mut traces_by_layer: BTreeMap<String, usize> = BTreeMap::new();
                let mut total_trace_mm = 0.0f64;
                for tr in &circuit.traces {
                    let lname = format!("{:?}", tr.layer).to_ascii_lowercase();
                    *traces_by_layer.entry(lname).or_insert(0) += 1;
                    for seg in tr.points_mm.windows(2) {
                        total_trace_mm += seg[0].dist(seg[1]);
                    }
                }

                // Run transient MNA verification
                let mut final_frame_opt: Option<core::SimulationFrame> = None;
                let sim_summary = if run_sim {
                    let mut live = sim::LiveSimulator::new(circuit.clone(), self.sim_config.clone());
                    let dt = self.sim_config.time_step_s;
                    let mut last_frame = Some(live.solve_dc_operating_point());
                    for _ in 0..sim_steps {
                        last_frame = Some(live.step(dt));
                    }
                    final_frame_opt = last_frame.clone();
                    if let Some(frame) = last_frame {
                        let hottest = frame
                            .component_states
                            .values()
                            .max_by(|a, b| {
                                a.temperature_c
                                    .partial_cmp(&b.temperature_c)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .map(|cs| {
                                json!({
                                    "id": cs.component_id,
                                    "temp_c": (cs.temperature_c * 10.0).round() / 10.0,
                                    "power_w": (cs.power_w * 10000.0).round() / 10000.0,
                                    "current_a": (cs.current_a * 10000.0).round() / 10000.0,
                                })
                            });
                        let voltages: BTreeMap<String, f64> = frame
                            .node_voltages_v
                            .into_iter()
                            .map(|(k, v)| (k, (v * 1000.0).round() / 1000.0))
                            .collect();
                        json!({
                            "converged": frame.converged,
                            "steps": sim_steps,
                            "total_power_w": (frame.total_power_w * 10000.0).round() / 10000.0,
                            "node_voltages_v": voltages,
                            "hottest_component": hottest,
                            "active_leds": frame.component_states.values().filter(|c| c.luminance > 0.05).count()
                        })
                    } else {
                        json!({ "converged": false })
                    }
                } else {
                    json!({ "skipped": true })
                };

                // Evaluate declarative `assertions:` contracts (Hardware TDD)
                let assertions_report = core::evaluate_circuit_assertions(
                    &circuit,
                    final_frame_opt.as_ref(),
                    &drc_final,
                );
                let bom_summary = core::generate_bom(&circuit);

                // Detect floating / single-pin nets as helpful LLM warnings
                let mut warnings: Vec<String> = Vec::new();
                if !circuit.nets.iter().any(|n| n.is_ground) {
                    warnings.push("No GND / 0 reference net detected — add a GND net connected to source negative return.".into());
                }
                for n in &circuit.nets {
                    if n.connections.len() < 2 {
                        warnings.push(format!("Net '{}' has only {} pin connection (floating stub).", n.name, n.connections.len()));
                    }
                }

                let open = core::open_connections(&circuit);
                for o in &open {
                    warnings.push(format!("Not routed, left open: {o}."));
                }

                let mut next_steps: Vec<String> = Vec::new();
                if !open.is_empty() {
                    next_steps.push("Move the parts named in `routing.open_connections` apart (or relax the rule that blocks them), then build again: the board isn't complete until that list is empty.".into());
                }
                if drc_final.error_count > 0 {
                    next_steps.push("Call `auto_fix_drc` (or pass `auto_fix_drc: true`) to automatically detour traces around keepouts and resolve clearances.".into());
                }
                if circuit.board.mounting_holes.is_empty() {
                    next_steps.push("Optionally call `add_mounting_holes(preset=\"corners_m3\")` before fabrication sign-off.".into());
                }
                next_steps.push("Call `generate_design_review` for the 6-gate sign-off dossier or `export_fabrication` for Gerbers/STEP/BOM.".into());

                let cid = circuit.id.clone();
                let exported_yaml = core::export_yaml(&circuit).unwrap_or_default();
                let canonical_snap = core::build_canonical_snapshot(&circuit);
                let summary = json!({
                    "ok": true,
                    "circuit_id": cid,
                    "name": circuit.name,
                    "active_variant": circuit.active_variant,
                    "canonical": {
                        "schema": canonical_snap.schema,
                        "source_sha256": canonical_snap.source_sha256,
                        "sim_semantic_sha256": canonical_snap.sim_semantic_sha256,
                        "locked_nets": canonical_snap.locked_nets,
                    },
                    "board": {
                        "style": circuit.board.style,
                        "width_mm": circuit.board.width_mm,
                        "height_mm": circuit.board.height_mm,
                        "layers": circuit.board.layer_count,
                        "layer_stackup_count": circuit.board.layer_stackup.len(),
                        "outline_vertices": circuit.board.outline.len(),
                        "keepouts": circuit.board.keepouts.len(),
                        "cutouts": circuit.board.cutouts.len(),
                        "zones": circuit.board.zones.len(),
                        "testpoints": circuit.board.testpoints.len(),
                        "mounting_holes": circuit.board.mounting_holes.len(),
                    },
                    "counts": {
                        "components": circuit.components.len(),
                        "fitted_bom_components": bom_summary.total_components,
                        "nets": circuit.nets.len(),
                        "traces": circuit.traces.len(),
                        "vias": circuit.vias.len(),
                        "net_rules": circuit.routing.net_rules.len(),
                        "diff_pairs": circuit.routing.diff_pairs.len(),
                        "explicit_traces": circuit.routing.explicit_traces.len(),
                        "domains": circuit.net_domains.len(),
                        "bridges": circuit.bridges.len(),
                        "assertions": circuit.assertions.len(),
                        "spatial_noise_probes": circuit.spatial_noise_probes.len(),
                    },
                    "routing": {
                        "strategy": circuit.routing.strategy,
                        "traces_by_layer": traces_by_layer,
                        "total_copper_length_mm": (total_trace_mm * 10.0).round() / 10.0,
                        "open_connections": open,
                    },
                    "diagnostics": diagnostics,
                    "warnings": warnings,
                    "drc_before_errors": drc_before.error_count,
                    "drc_errors": drc_final.error_count,
                    "drc_warnings": drc_final.warning_count,
                    "drc_violations": drc_final.violations,
                    "assertions": assertions_report,
                    "autofix": autofix_report,
                    "simulation": sim_summary,
                    "next_steps": next_steps,
                    "yaml": exported_yaml,
                });

                self.circuits.insert(cid.clone(), circuit);
                self.active_circuit_id = cid;
                Ok(summary)
            }
            "run_declared_analyses" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                    .circuits
                    .get(&cid)
                    .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let report = sim::run_declared_analyses(c);
                Ok(json!({
                    "circuit_id": cid,
                    "has_analyses": report.has_analyses,
                    "all_passed": report.all_passed,
                    "passed_checks": report.passed_checks,
                    "total_checks": report.total_checks,
                    "wall_time_ms": (report.wall_time_ms * 100.0).round() / 100.0,
                    "corners": report.corners,
                    "monte_carlo": report.monte_carlo,
                    "ac_sweep": report.ac_sweep,
                    "parametric": report.parametric,
                }))
            }
            "inspect_harness_wirelist" => {
                let cid = self.resolve_circuit_id(args)?;
                let c = self
                    .circuits
                    .get(&cid)
                    .ok_or_else(|| format!("Circuit '{cid}' not found"))?;
                let drc = opencircuit_core::run_drc_erc(c, None);
                let harness_issues: Vec<_> = drc
                    .violations
                    .iter()
                    .filter(|v| v.code == "ERC-408" || v.code == "DRC-306")
                    .collect();
                let mut wire_metrics = Vec::new();
                for h in &c.harnesses {
                    for w in &h.wires {
                        let r_ohms = opencircuit_core::model::HarnessSpec::wire_resistance_ohms(
                            w.awg,
                            h.length_mm,
                        );
                        let amp = opencircuit_core::model::HarnessSpec::wire_ampacity_a(w.awg);
                        wire_metrics.push(json!({
                            "harness_id": h.id,
                            "wire_id": w.id,
                            "from": format!("{}.{}", w.from_connector, w.from_pin),
                            "to": format!("{}.{}", w.to_connector, w.to_pin),
                            "net": w.net,
                            "awg": w.awg,
                            "color": w.color,
                            "length_mm": h.length_mm,
                            "resistance_mohm": (r_ohms * 1000.0 * 100.0).round() / 100.0,
                            "ampacity_a": amp,
                            "v_drop_at_1a_mv": (r_ohms * 1000.0 * 100.0).round() / 100.0,
                            "shielded": h.shielded,
                            "twisted_pair": w.twisted_pair_group,
                        }));
                    }
                }
                let wirelist_csv = opencircuit_core::export_harness_wirelist_csv(c);
                Ok(json!({
                    "circuit_id": cid,
                    "connector_count": c.connectors.len(),
                    "harness_count": c.harnesses.len(),
                    "total_wires": wire_metrics.len(),
                    "erc_drc_clean": harness_issues.is_empty(),
                    "issues": harness_issues,
                    "wires": wire_metrics,
                    "wirelist_csv": wirelist_csv,
                }))
            }
            "verify_system_assembly" => {
                let yaml_src: &str = args
                    .get("system_yaml")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| opencircuit_core::sample_dual_board_system_yaml());
                let include_step = args
                    .get("include_step")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let include_dossier = args
                    .get("include_dossier")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let include_release_bundle = args
                    .get("include_release_bundle")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let include_spice = args
                    .get("include_spice")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let manifest = opencircuit_core::parse_system_manifest(yaml_src)?;
                let compiled_boards = opencircuit_core::compile_system_boards(&manifest)?;
                let mut sim_thermal = std::collections::HashMap::with_capacity(compiled_boards.len());
                let sim_cfg = opencircuit_core::SimulationConfig {
                    include_thermal: true,
                    ..Default::default()
                };
                for (node, circuit) in &compiled_boards {
                    let amb = circuit.board.ambient_temp_c;
                    let mut sim = sim::LiveSimulator::new(circuit.clone(), sim_cfg.clone());
                    let fr = sim.solve_dc_operating_point();
                    sim_thermal.insert(
                        node.id.clone(),
                        (fr.total_power_w, (fr.peak_temperature_c - amb).max(0.0)),
                    );
                }
                let report = opencircuit_core::verify_compiled_system(
                    &manifest,
                    &compiled_boards,
                    Some(&sim_thermal),
                )?;
                let dossier_md = if include_dossier {
                    Some(opencircuit_core::export_system_signoff_markdown(&report))
                } else {
                    None
                };
                let bundle_summary = if include_release_bundle {
                    let (_zip, summary) = opencircuit_core::build_system_release_zip_bytes(
                        &manifest,
                        Some(yaml_src),
                        Some(&sim_thermal),
                    )?;
                    Some(summary)
                } else {
                    None
                };
                let mut val = serde_json::to_value(report)
                    .map_err(|e| format!("Serialize error: {e}"))?;
                if include_step {
                    let step = opencircuit_core::export_compiled_system_step_ap214(
                        &manifest,
                        &compiled_boards,
                    );
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("step_bytes".into(), json!(step.len()));
                        obj.insert("system_step_ap214".into(), json!(step));
                    }
                }
                if let Some(md) = dossier_md {
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("system_signoff_md".into(), json!(md));
                    }
                }
                if let Some(bs) = bundle_summary {
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("release_bundle".into(), serde_json::to_value(bs).unwrap_or(Value::Null));
                    }
                }
                if include_spice {
                    let cir = opencircuit_core::export_compiled_system_spice_netlist(
                        &manifest,
                        &compiled_boards,
                    );
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("system_spice_cir".into(), json!(cir));
                    }
                }
                Ok(val)
            }
            "diff_circuits" => {
                let mut resolve_rev = |yaml_key: &str, preset_key: &str, cid_key: &str, allow_active: bool| -> Result<core::Circuit, String> {
                    if let Some(src) = args.get(yaml_key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        let c = if src.starts_with("(kicad_sch") {
                            core::import_kicad_sch(src)?
                        } else if src.starts_with("(kicad_pcb") {
                            core::import_kicad_pcb(src)?
                        } else if src.contains("|RECORD=") {
                            core::import_altium_ascii(src)?
                        } else if src.to_ascii_uppercase().contains(".SUBCKT") {
                            core::import_spice_subckt_to_circuit(src)?.circuit
                        } else {
                            core::compile_yaml(src).map(|(c, _)| c).map_err(|e| e.to_string())?
                        };
                        return Ok(c);
                    }
                    if let Some(pid) = args.get(preset_key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        return core::load_preset(pid)
                            .ok_or_else(|| format!("Unknown preset '{pid}'"));
                    }
                    if let Some(cid) = args.get(cid_key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        if let Some(c) = self.circuits.get(cid) {
                            return Ok(c.clone());
                        }
                        if let Some(c) = core::load_preset(cid) {
                            return Ok(c);
                        }
                        return Err(format!("Circuit '{cid}' not found"));
                    }
                    if allow_active {
                        let cid = self.resolve_circuit_id(args)?;
                        if let Some(c) = self.circuits.get(&cid) {
                            return Ok(c.clone());
                        }
                    }
                    Err(format!("Provide {yaml_key}, {preset_key}, or {cid_key}"))
                };

                let base = resolve_rev("base_yaml", "base_preset", "base_circuit_id", false)?;
                let head = resolve_rev("head_yaml", "head_preset", "head_circuit_id", true)?;
                let include_md = args
                    .get("include_markdown")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let full = core::compute_full_eco_diff(&base, &head);
                let mut val = serde_json::to_value(&full)
                    .map_err(|e| format!("Serialize error: {e}"))?;
                if include_md {
                    let md = core::format_eco_diff_markdown(&full);
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("markdown".into(), json!(md));
                    }
                }
                Ok(val)
            }
            other => Err(format!("Unknown OpenCircuit MCP tool '{other}'")),
        }
    }

    fn list_resources(&self) -> Vec<Value> {
        let mut res = vec![
            json!({
                "uri": "opencircuit://presets",
                "name": "Built-in Circuit Presets",
                "description": "Catalog of 10 reference hardware circuits ready to simulate.",
                "mimeType": "application/json"
            }),
            json!({
                "uri": "opencircuit://catalog",
                "name": "100-Part Normalized Hardware Vault",
                "description": "Normalized component library with datasheets and process tolerances.",
                "mimeType": "application/json"
            }),
            json!({
                "uri": "opencircuit://spec/samples",
                "name": "Datasheet Auto-Ingest Samples (ocspec/v1)",
                "description": "Sample vendor datasheets & dataspecs (ESP32-C6, INA219, TPS62130, Si2302, BME280).",
                "mimeType": "application/json"
            }),
            json!({
                "uri": "opencircuit://spec/v1",
                "name": "OpenCircuit Declarative Circuit Spec (opencircuit: v1)",
                "description": "Complete LLM authoring schema covering board, layers, sources, catalog part_ids, pin names, nets, routing rules, diff pairs, explicit traces, keepouts & noise probes.",
                "mimeType": "application/json"
            }),
        ];
        for c in self.circuits.values() {
            res.push(json!({
                "uri": format!("opencircuit://workspace/{}/yaml", c.id),
                "name": format!("{} (YAML)", c.name),
                "description": format!("Declarative OpenCircuit YAML for '{}'", c.id),
                "mimeType": "text/yaml"
            }));
        }
        for p in core::list_presets() {
            if !self.circuits.contains_key(p.id) {
                res.push(json!({
                    "uri": format!("opencircuit://workspace/{}/yaml", p.id),
                    "name": format!("{} (YAML)", p.name),
                    "description": format!("Declarative OpenCircuit YAML for '{}'", p.id),
                    "mimeType": "text/yaml"
                }));
            }
        }
        res
    }

    fn read_resource(&self, uri: &str) -> Result<Value, (i32, String)> {
        if uri == "opencircuit://presets" {
            let presets: Vec<Value> = core::list_presets()
                .into_iter()
                .map(|p| {
                    json!({
                        "id": p.id,
                        "name": p.name,
                        "category": p.category,
                        "description": p.description
                    })
                })
                .collect();
            let body = serde_json::to_string_pretty(&presets).unwrap_or_default();
            return Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "application/json", "text": body }]
            }));
        }
        if uri == "opencircuit://catalog" {
            let body = serde_json::to_string_pretty(&core::component_catalog()).unwrap_or_default();
            return Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "application/json", "text": body }]
            }));
        }
        if uri == "opencircuit://spec/samples" {
            let body =
                serde_json::to_string_pretty(&core::sample_datasheet_presets()).unwrap_or_default();
            return Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "application/json", "text": body }]
            }));
        }
        if uri == "opencircuit://spec/v1" {
            let body = serde_json::to_string_pretty(&opencircuit_spec_payload()).unwrap_or_default();
            return Ok(json!({
                "contents": [{ "uri": uri, "mimeType": "application/json", "text": body }]
            }));
        }
        if let Some(rest) = uri.strip_prefix("opencircuit://workspace/") {
            if let Some(cid) = rest.strip_suffix("/yaml") {
                if let Some(c) = self.circuits.get(cid) {
                    let yaml = core::export_yaml(c).map_err(|e| (-32603, e.to_string()))?;
                    return Ok(json!({
                        "contents": [{ "uri": uri, "mimeType": "text/yaml", "text": yaml }]
                    }));
                }
                if let Some(c) = core::load_preset(cid) {
                    let yaml = core::export_yaml(&c).map_err(|e| (-32603, e.to_string()))?;
                    return Ok(json!({
                        "contents": [{ "uri": uri, "mimeType": "text/yaml", "text": yaml }]
                    }));
                }
            }
        }
        Err((-32002, format!("Resource not found: {uri}")))
    }
}

fn next_refdes(circuit: &core::Circuit, prefix: &str) -> String {
    let p = if prefix.is_empty() { "U" } else { prefix };
    let mut i = 1usize;
    loop {
        let cand = format!("{p}{i}");
        if !circuit.components.iter().any(|c| c.id == cand) {
            return cand;
        }
        i += 1;
    }
}

fn parse_component_kind(s: &str) -> core::ComponentKind {
    match s.to_ascii_lowercase().as_str() {
        "capacitor" | "cap" => core::ComponentKind::Capacitor,
        "inductor" | "ind" => core::ComponentKind::Inductor,
        "diode" => core::ComponentKind::Diode,
        "led" => core::ComponentKind::Led,
        "mosfet_n" | "nmos" => core::ComponentKind::MosfetN,
        "mosfet_p" | "pmos" => core::ComponentKind::MosfetP,
        "bjt_npn" | "npn" => core::ComponentKind::BjtNpn,
        "op_amp" | "opamp" => core::ComponentKind::OpAmp,
        "voltage_source" | "vsrc" => core::ComponentKind::VoltageSource,
        "clock" | "clk" => core::ComponentKind::Clock,
        "switch" | "sw" => core::ComponentKind::Switch,
        "logic_xor" | "xor" => core::ComponentKind::LogicXor,
        _ => core::ComponentKind::Resistor,
    }
}

fn prefix_for_kind(kind: core::ComponentKind) -> &'static str {
    match kind {
        core::ComponentKind::Resistor => "R",
        core::ComponentKind::Capacitor => "C",
        core::ComponentKind::Inductor => "L",
        core::ComponentKind::Diode => "D",
        core::ComponentKind::Led => "LED",
        core::ComponentKind::MosfetN | core::ComponentKind::MosfetP | core::ComponentKind::BjtNpn => "Q",
        core::ComponentKind::OpAmp | core::ComponentKind::LogicXor => "U",
        core::ComponentKind::VoltageSource => "V",
        core::ComponentKind::Clock => "CLK",
        core::ComponentKind::Switch => "SW",
        _ => "U",
    }
}

fn parse_noise_kind(s: &str) -> core::NoiseSourceKind {
    match s.to_ascii_lowercase().as_str() {
        "thermal_hotspot" | "thermal" => core::NoiseSourceKind::ThermalHotspot,
        "ground_bounce" | "bounce" => core::NoiseSourceKind::GroundBounce,
        "esd_zap" | "esd" => core::NoiseSourceKind::EsdZap,
        _ => core::NoiseSourceKind::EmiRadiator,
    }
}

fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_presets",
            "description": "List all built-in OpenCircuit reference circuits (PWM drivers, buck converters, op-amp filters, breadboards, H-bridges).",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "load_preset",
            "description": "Load a built-in preset circuit into the active MCP workspace.",
            "inputSchema": {
                "type": "object",
                "properties": { "preset_id": { "type": "string", "description": "Preset id (e.g. mosfet_led_driver, buck_converter_stage)" } },
                "required": ["preset_id"]
            }
        }),
        json!({
            "name": "list_workspace_circuits",
            "description": "List all circuits currently loaded or compiled in the MCP session.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "compile_yaml_circuit",
            "description": "Compile a declarative OpenCircuit YAML circuit, autoroute its PCB traces, and make it active.",
            "inputSchema": {
                "type": "object",
                "properties": { "yaml_source": { "type": "string" } },
                "required": ["yaml_source"]
            }
        }),
        json!({
            "name": "export_circuit_yaml",
            "description": "Export a workspace circuit as clean declarative OpenCircuit YAML.",
            "inputSchema": {
                "type": "object",
                "properties": { "circuit_id": { "type": "string" } }
            }
        }),
        json!({
            "name": "search_component_catalog",
            "description": "Search the 100-component normalized hardware vault with datasheets, ratings, and process tolerances.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search term (e.g. ESP32, STM32, MOSFET, LDO, 0603)" },
                    "category": { "type": "string" },
                    "limit": { "type": "integer", "default": 15 }
                }
            }
        }),
        json!({
            "name": "ingest_datasheet_to_spec",
            "description": "Auto-process raw datasheet text or vendor JSON/YAML into a validated ocspec/v1 component spec, optionally placing it on the active PCB.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "raw_content": { "type": "string", "description": "Raw datasheet text or vendor JSON/YAML" },
                    "sample_id": { "type": "string", "description": "Built-in sample id (e.g. esp32_c6_wroom_1, ina219_aidcnr)" },
                    "place_on_circuit": { "type": "boolean", "default": false },
                    "circuit_id": { "type": "string" },
                    "x_mm": { "type": "number" },
                    "y_mm": { "type": "number" }
                }
            }
        }),
        json!({
            "name": "add_or_move_component",
            "description": "Add a catalog/primitive part to a circuit or move, rotate, tune value, or wire pins on an existing component.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "component_id": { "type": "string", "description": "Existing refdes to modify (omit to add a new component)" },
                    "part_id": { "type": "string", "description": "Catalog part_id to insert (e.g. esp32_wroom_32e)" },
                    "kind": { "type": "string", "description": "Primitive kind (resistor, capacitor, led, mosfet_n, switch, ...)" },
                    "primary_value": { "type": "number" },
                    "x_mm": { "type": "number" },
                    "y_mm": { "type": "number" },
                    "rotation_deg": { "type": "number" },
                    "pin_nets": { "type": "object", "additionalProperties": { "type": "string" } }
                }
            }
        }),
        json!({
            "name": "add_noise_emitter",
            "description": "Add, move, mute, or configure a localized board Noise Component (emi_radiator, thermal_hotspot, ground_bounce, esd_zap).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "probe_id": { "type": "string", "description": "Existing noise emitter ID (e.g. EMI1) to update" },
                    "kind": { "type": "string", "enum": ["emi_radiator", "thermal_hotspot", "ground_bounce", "esd_zap"] },
                    "x_mm": { "type": "number" },
                    "y_mm": { "type": "number" },
                    "radius_mm": { "type": "number" },
                    "amplitude_v": { "type": "number" },
                    "frequency_hz": { "type": "number" },
                    "enabled": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "analyze_circuit_performance",
            "description": "Compute holistic circuit performance: efficiency, component power/thermal budget, per-net SNR/ripple, AC Bode response (-3dB BW & phase margin), EMC/DFM health scorecards, and actionable insights.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "bode_net": { "type": "string", "description": "Optional output net name for AC Bode transfer plot" }
                }
            }
        }),
        json!({
            "name": "calculate_trace_impedance",
            "description": "Altium-grade IPC-2141 Microstrip/Stripline controlled impedance (Z0, Zdiff, 50-ohm width solver, prop delay) and IPC-2221 ampacity calculator.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "topology": { "type": "string", "enum": ["microstrip", "stripline"], "default": "microstrip" },
                    "width_mm": { "type": "number", "default": 0.35 },
                    "spacing_mm": { "type": "number", "default": 0.20 },
                    "dielectric_h_mm": { "type": "number", "default": 0.20 },
                    "copper_oz": { "type": "number", "default": 1.0 },
                    "epsilon_r": { "type": "number", "default": 4.2 }
                }
            }
        }),
        json!({
            "name": "run_monte_carlo",
            "description": "Run component tolerance Monte Carlo sensitivity analysis across N randomized trials.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "trials": { "type": "integer", "default": 25 },
                    "seed": { "type": "integer", "default": 42 }
                }
            }
        }),
        json!({
            "name": "analyze_si_and_thermal_fem",
            "description": "Run 2D Thermal/PDN IR-drop FEM, VNA S11/S21 parameters, TDR impedance profile, and Eye Diagram signal integrity analysis.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "net_name": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "optimize_layout_and_drc",
            "description": "Run Altium-style placement optimization, PCB autorouting, and full DRC/ERC/DFM rule verification.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "strategy": { "type": "string", "enum": ["signal_flow", "min_wirelength", "thermal_spread", "compact_grid"], "default": "signal_flow" }
                }
            }
        }),
        json!({
            "name": "export_fabrication",
            "description": "Generate manufacturing & canonical deliverables: Gerber/Drill/CPL manifest, BOM CSV, SPICE .cir netlist, IPC-2581 XML, STEP AP214, or RFC-8785 canonical_v2 snapshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "format": { "type": "string", "enum": ["cam_manifest", "bom_csv", "spice", "spice_subckt", "assembly_svg", "schematic_svg", "printpack_pdf", "ibom_html", "kicad_sch", "kicad_pcb", "ipc2581", "step", "canonical_v2"], "default": "cam_manifest" }
                }
            }
        }),
        json!({
            "name": "auto_fix_drc",
            "description": "Altium-style Smart DRC Auto-Fixer: automatically resolves courtyard collisions, board-edge keepouts, undersized power/signal trace widths, and via DFM violations.",
            "inputSchema": {
                "type": "object",
                "properties": { "circuit_id": { "type": "string" } }
            }
        }),
        json!({
            "name": "inject_component_fault",
            "description": "FMEA hardware failure mode injector: set a component to normal, open (1 GOhm disconnect), or short (0.05 Ohm bridge) and inspect the live electrical/thermal cascade.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "component_id": { "type": "string", "description": "Refdes of target component (e.g. R4, Q1, LED1)" },
                    "fault_mode": { "type": "string", "enum": ["normal", "open", "short"], "default": "open" }
                },
                "required": ["component_id", "fault_mode"]
            }
        }),
        json!({
            "name": "generate_design_review",
            "description": "Generate an Altium 365-style Engineering Design Sign-Off Dossier (6 pass/fail release gates, BOM cost, CAM readiness & publication-grade Markdown review report).",
            "inputSchema": {
                "type": "object",
                "properties": { "circuit_id": { "type": "string" } }
            }
        }),
        json!({
            "name": "add_keepout_zone",
            "description": "Add an Altium-style RF Antenna, Copper, or Courtyard Keepout Zone onto the PCB and immediately verify DRC-301 intrusion rules.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "kind": { "type": "string", "enum": ["rf_antenna", "copper_keepout", "courtyard_keepout"], "default": "rf_antenna" },
                    "label": { "type": "string" },
                    "x_mm": { "type": "number" },
                    "y_mm": { "type": "number" },
                    "width_mm": { "type": "number", "default": 16.0 },
                    "height_mm": { "type": "number", "default": 11.0 },
                    "clear_all": { "type": "boolean", "default": false }
                }
            }
        }),
        json!({
            "name": "add_mounting_holes",
            "description": "Add 4 symmetric M2 / M2.5 / M3 plated corner mounting holes or a custom plated/NPTH mounting hole and verify DFM-302 mechanical clearances.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string" },
                    "preset": { "type": "string", "enum": ["corners_m3", "corners_m2_5", "corners_m2"] },
                    "x_mm": { "type": "number" },
                    "y_mm": { "type": "number" },
                    "drill_mm": { "type": "number", "default": 3.2 },
                    "pad_mm": { "type": "number", "default": 6.2 },
                    "plated": { "type": "boolean", "default": true },
                    "clear_all": { "type": "boolean", "default": false }
                }
            }
        }),
        json!({
            "name": "get_opencircuit_spec",
            "description": "Return the complete LLM authoring schema for `opencircuit: v1` (board, layers stackup, sources, components + 100-part catalog part_id lookup, exact pin names for all 20 component kinds, nets, routing net_rules/diff_pairs/explicit_traces/explicit_vias, keepouts, noise probes, and a canonical working YAML example). Call this BEFORE authoring a circuit from scratch.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "build_and_verify_circuit",
            "description": "Single-call intelligent LLM circuit builder: compiles `opencircuit: v1` YAML (supporting `sources`, `layers`, `part_id` catalog resolution, `routing` rules/explicit traces, and smart pin-alias normalization), runs transient MNA simulation + full DRC/ERC, optionally runs Smart Auto-Fix DRC, and returns structured diagnostics, layer trace summary, voltages, and next steps.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "yaml_source": { "type": "string", "description": "Complete opencircuit: v1 YAML document" },
                    "variant": { "type": "string", "description": "Optional assembly variant name declared under `variants:` (applies DNP exclusions and overrides)" },
                    "auto_fix_drc": { "type": "boolean", "default": false, "description": "Automatically detour traces around keepouts and fix DRC violations if any occur" },
                    "run_simulation": { "type": "boolean", "default": true, "description": "Run transient MNA verification and return node voltages, hottest component, and assertion outcomes" },
                    "sim_steps": { "type": "integer", "default": 40 }
                },
                "required": ["yaml_source"]
            }
        }),
        json!({
            "name": "run_declared_analyses",
            "description": "Execute the circuit's declarative `analyses:` verification plan (PVT operating corners, Monte Carlo yield/Cpk + 12-bin histogram, AC Bode -3dB bandwidth/peaking, and parametric sweeps) and return structured pass/fail outcomes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string", "description": "Target circuit ID (defaults to active circuit)" }
                }
            }
        }),
        json!({
            "name": "inspect_harness_wirelist",
            "description": "Validate multi-board connectors (`connectors:`) and cable harnesses (`harnesses:`) against ERC-408 & DRC-306, compute ASTM B258 copper wire resistance (mΩ) & ampacity, and emit production From-To `wirelist.csv`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "circuit_id": { "type": "string", "description": "Target circuit ID (defaults to active circuit)" }
                }
            }
        }),
        json!({
            "name": "verify_system_assembly",
            "description": "Compile and verify a multi-board `opencircuit_system: v1` assembly manifest linking multiple OpenCircuit PCBs via cable harnesses: runs SYS-501 continuity/polarity checks, SYS-502 temperature-adjusted ASTM B258 cable IR drop & ampacity checks, computes deterministic `system_sha256`, and emits unified `system_bom_csv`, `system_wirelist_csv`, and optional combined ISO-10303-21 AP214 `.step` mechanical assembly.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "system_yaml": { "type": "string", "description": "Multi-board `opencircuit_system: v1` YAML or JSON manifest (omit to verify the built-in 2-board Industrial Controller + Remote Sensor showcase)" },
                    "include_step": { "type": "boolean", "default": false, "description": "When true, include combined ISO-10303-21 STEP AP214 multi-board mechanical assembly (`system_step_ap214`) with all PCBs, components, connectors, and brass standoffs" },
                    "include_dossier": { "type": "boolean", "default": false, "description": "When true, include an executive Markdown 5-gate Hardware System Sign-Off Dossier (`system_signoff_md`) covering Board DRC + SYS-501..504, receipts, IR drop table, and System BOM" },
                    "include_release_bundle": { "type": "boolean", "default": false, "description": "When true, build the deterministic multi-board Release `.zip` archive (per-board CAM packs + STEP + dossier + BOM + wirelist + SHA256SUMS.txt) and return its audit manifest (`release_bundle`)" }
                }
            }
        }),
        json!({
            "name": "diff_circuits",
            "description": "Compute a Structural Hardware ECO Diff & Dual RFC-8785 Hash Impact Report (`IDENTICAL` | `LAYOUT_OR_METADATA_ONLY` | `ELECTRICAL_CHANGE`) between two circuit revisions (preset IDs, active workspace circuit IDs, or inline YAML/KiCad/SPICE), returning SI-formatted component/net/copper/BOM/DRC deltas and PR-ready Markdown.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "base_preset": { "type": "string", "description": "Baseline built-in preset ID (e.g. `mosfet_led_driver`)" },
                    "base_yaml": { "type": "string", "description": "Baseline inline YAML, KiCad (.kicad_sch/.kicad_pcb), or SPICE .SUBCKT source" },
                    "base_circuit_id": { "type": "string", "description": "Baseline active circuit ID in MCP session" },
                    "head_preset": { "type": "string", "description": "Head/candidate built-in preset ID (defaults to active workspace circuit if omitted)" },
                    "head_yaml": { "type": "string", "description": "Head/candidate inline YAML, KiCad, or SPICE source" },
                    "head_circuit_id": { "type": "string", "description": "Head/candidate active circuit ID in MCP session" },
                    "include_markdown": { "type": "boolean", "default": true, "description": "Include PR-ready Markdown diff table in `markdown` field" }
                }
            }
        }),
    ]
}

fn opencircuit_spec_payload() -> Value {
    json!({
        "spec": "opencircuit: v1",
        "recommended_llm_workflow": [
            "1. Read this spec (`get_opencircuit_spec`) to check valid component types, pin names, sources, layers, and routing keys.",
            "2. Optionally call `search_component_catalog` to pick real `part_id` values (e.g. `esp32_c3_mini_1`, `ao3400a`, `bme280`, `tps54302`).",
            "3. Author an `opencircuit: v1` YAML document declaring `board`, `layers`, `sources`, `components`, `nets`, `routing`, and optional `spatial_noise_probes`.",
            "4. Call `build_and_verify_circuit(yaml_source, auto_fix_drc=true)` to compile, route, simulate, verify DRC, and stream live to 3D Studio.",
            "5. Call `generate_design_review` for the 6-gate fabrication sign-off dossier or `export_fabrication` for Gerbers/STEP/BOM."
        ],
        "top_level_sections": {
            "opencircuit": "v1",
            "id": "optional_slug",
            "name": "Required board title",
            "board": {
                "width_mm": "number (default 92)",
                "height_mm": "number (default 64)",
                "thickness_mm": "number (default 1.6)",
                "layers": "integer (1, 2, 4, 6)",
                "style": ["pcb", "breadboard", "perfboard", "flex_fpc"],
                "solder_mask": ["matte_obsidian", "emerald", "cobalt", "crimson", "arctic_white", "amber_polyimide"],
                "gnd_copper_pour": "boolean",
                "outline": "optional [[x, y], ...] custom non-rectangular board perimeter polygon (>= 3 vertices)",
                "keepouts": "[{ id, label, kind: rf_antenna|copper_keepout|courtyard_keepout, center_mm: {x, y}, width_mm, height_mm }]",
                "cutouts": "[{ id, label, center_mm: {x, y}, width_mm, height_mm, plated }]",
                "mounting_holes": "[{ id, position_mm: {x, y}, drill_mm, pad_mm, plated }]"
            },
            "layers": "[{ name: top|inner1|inner2|bottom, role: signal|ground_plane|power_plane|mixed, copper_oz, dielectric_mm, net }]",
            "zones": "[{ id, net, layer: top|inner1|inner2|bottom, outline: [[x, y], ...], clearance_mm, thermal_spokes, priority }]",
            "testpoints": "[{ id, net, pos: [x, y], diameter_mm, side: top|bottom, kind: ict_nail|dso_probe|pogo_pin|gnd_clip, label }] (verified by ERC-407 & DRC-305 2.0mm ICT pitch; exported to CAM testpoints.csv)",
            "analyses": "{ corners: [{ name, ambient_temp_c, supply_scale, tolerance_sigma }], monte_carlo: { trials, seed, target_net, min_v?, max_v?, max_temp_c? }, ac_sweep: { start_hz, stop_hz, target_net, min_bw_hz?, max_peaking_db? }, parametric: { component, start_value, stop_value, steps, target_net? } }",
            "connectors": "[{ id, label, family: jst_xh|molex_micro_fit|pin_header|usb_c|xt60|terminal_block|sma_rf|custom, mpn, pos: [x, y], rotation_deg, side: top|bottom|edge, pins: [{ pin, name, net, max_current_a }] }] (verified by ERC-408 & DRC-306)",
            "harnesses": "[{ id, name, length_mm, shielded, shield_net?, jacket, wires: [{ id, from_connector, from_pin, to_connector, to_pin, net, awg, color, twisted_pair_group? }] }] (ASTM B258 resistance + ampacity + CAM wirelist.csv)",
            "opencircuit_system": "Multi-board system manifest (`opencircuit_system: v1`, verified via `verify_system_assembly`): `{ id, name, ambient_temp_c, boards: [{ id, preset_id?|circuit_yaml?, position_3d_mm, quantity }], interconnects: [{ id, from_board, from_connector, to_board, to_connector, length_mm, shielded, wires: [{ id, from_pin, to_pin, net, awg, color, estimated_current_a, max_vdrop_mv? }] }], system_assertions }` (enforces SYS-501 polarity/mating + SYS-502 thermal IR drop & ampacity + unified system BOM CSV)",
            "domains": "Map<NetName, { kind: analog|digital|power|rf|mixed, voltage_nom_v?, width_bits?, clock_domain?, target_z0_ohms? }>",
            "bridges": "[{ id, kind: adc_threshold|dac_driver|schmitt_comparator|level_shifter|opto_isolator, from_net, to_net, v_ref_v?, v_ih_v?, v_il_v?, hysteresis_v?, sample_period_ns?, isolation_kv? }]",
            "modules": "Map<ModuleName, { description, ports: [NetName], components: Map<RefDes, Comp>, nets: Map<Net, PinRef[]> }>",
            "uses": "Map<InstId, { module, offset_mm: [dx, dy], ports: Map<PortNet, ParentNet>, overrides: Map<RefDes, { value, color, label, part_id, closed }> }>",
            "sources": "Map<RefDes, { kind: dc|pwm|sine|square|pulse|triangle|clock|current, voltage|amplitude|current, frequency, duty_cycle, offset, position: [x, y], pins }>",
            "components": "Map<RefDes, { type (optional if part_id set), part_id (from 100-part catalog), value, frequency, duty_cycle, waveform, gain, color, footprint, position: [x, y], rotation, closed, tolerance, pins }>",
            "nets": "Map<NetName, [\"RefDes.Pin\", ...]>",
            "routing": {
                "strategy": ["octilinear", "manhattan"],
                "auto_route": "boolean (default true)",
                "avoid_keepouts": "boolean (default true)",
                "default_signal_width_mm": "number (default 0.45)",
                "default_power_width_mm": "number (default 0.85)",
                "net_rules": "Map<NetName, { layer: top|inner1|inner2|bottom, width_mm, clearance_mm, impedance_ohms, max_length_mm, class, via_stitch }>",
                "diff_pairs": "[{ name, pos, neg, target_zdiff_ohms, spacing_mm, width_mm, layer }]",
                "explicit_traces": "[{ net, layer, width_mm, points: [[x, y], ...] }]",
                "explicit_vias": "[{ net_name, position_mm: {x, y}, outer_diameter_mm, drill_diameter_mm }]",
                "locked_nets": "[NetName] — nets whose manual copper traces are preserved verbatim across autorouting"
            },
            "canonical_v2": "Every compiled circuit emits an RFC-8785 `opencircuit.design/v2` snapshot (`export_fabrication(format='canonical_v2')`) with nanometer quantization, durable entity_ids, and dual `source_sha256` / `sim_semantic_sha256` receipts.",
            "ocspec_v2": "Component specs (`ingest_datasheet_to_spec`) support `ocspec: v2` with multi-unit `symbol_units[]`, explicit `pin_to_pad` maps, and `padstacks[]` (including `thermal_exposed` EP pads).",
            "constraints": "{ fab_profile: jlcpcb_4l_standard|oshpark_2l|pcbway_hdi, min_trace_width_mm, min_clearance_mm, min_edge_clearance_mm, power_net_min_width_mm, min_via_drill_mm, min_annular_ring_mm, waivers: [{ code, target, reason, reviewer }] }",
            "variants": "Map<VariantName, { description, dnp: [RefDes], overrides: Map<RefDes, { value, color, label, part_id, closed }> }>",
            "assertions": "[{ id, kind: net_voltage|max_temp_c|component_current_ma|led_active|total_power_w|drc_clean, net?, component?, target_v?, tolerance_pct?, min_v?, max_v?, max_c?, min_ma?, max_ma?, min_luminance?, max_w?, max_errors? }]",
            "spatial_noise_probes": "[{ id, label, kind: emi_radiator|thermal_hotspot|ground_bounce|esd_zap, position_mm: {x, y}, radius_mm, amplitude_v, frequency_hz, enabled }]"
        },
        "component_pins": {
            "resistor": ["1", "2"],
            "capacitor": ["+", "-"],
            "inductor": ["1", "2"],
            "voltage_source": ["+", "-"],
            "current_source": ["+", "-"],
            "clock": ["+", "-"],
            "diode": ["A", "K"],
            "led": ["A", "K"],
            "mosfet_n": ["G", "D", "S"],
            "mosfet_p": ["G", "D", "S"],
            "bjt_npn": ["B", "C", "E"],
            "op_amp": ["IN+", "IN-", "OUT"],
            "switch": ["1", "2"],
            "logic_and": ["A", "B", "Y"],
            "logic_or": ["A", "B", "Y"],
            "logic_nand": ["A", "B", "Y"],
            "logic_xor": ["A", "B", "Y"],
            "logic_not": ["A", "Y"],
            "ground": ["GND"],
            "probe": ["IN"]
        },
        "pin_alias_support": "Common aliases (anode->A, cathode->K, gate->G, drain->D, source->S, pos->+, neg->-, base->B, collector->C, emitter->E) are automatically normalized with diagnostics.",
        "catalog_chip_pins": "Chips from the catalog (microcontrollers, regulators, drivers, sensors) take the pin names in their data sheet, such as U1.IO18, U1.EN or U1.3V3. `search_component_catalog` lists them. A pin with several pads, such as GND, is named once. Sign-off refuses a chip whose supply, ground or must-have pins are not connected.",
        "canonical_example_yaml": "opencircuit: v1\nid: esp32_pwm_node\nname: \"ESP32-C3 4L PWM Driver\"\nboard:\n  width_mm: 96\n  height_mm: 64\n  layers: 4\n  style: pcb\n  solder_mask: matte_obsidian\n  gnd_copper_pour: true\n  keepouts:\n    - { id: KO1, label: \"2.4GHz BLE Antenna\", kind: rf_antenna, center_mm: { x: 36, y: -20 }, width_mm: 14, height_mm: 10 }\nlayers:\n  - { name: top, role: signal, copper_oz: 1.0 }\n  - { name: inner1, role: ground_plane, net: GND, copper_oz: 1.0 }\n  - { name: inner2, role: power_plane, net: V12, copper_oz: 1.0 }\n  - { name: bottom, role: signal, copper_oz: 1.0 }\nsources:\n  V1: { kind: dc, voltage: 12V, position: [-34, 14] }\n  PWM1: { kind: pwm, amplitude: 3.3V, frequency: 12kHz, duty_cycle: 0.5, position: [-34, -14] }\ncomponents:\n  R1: { type: resistor, value: 220ohm, position: [-6, -10] }\n  Q1: { part_id: ao3400a, position: [10, 0] }\n  R2: { type: resistor, value: 180ohm, position: [10, 16] }\n  LED1: { type: led, value: 2.1V, color: cyan, position: [24, 16] }\nnets:\n  V12: [V1.+, R2.1]\n  GATE_DRV: [PWM1.+, R1.1]\n  MOS_GATE: [R1.2, Q1.G]\n  LED_A: [R2.2, LED1.A]\n  MOS_DRAIN: [LED1.K, Q1.D]\n  GND: [V1.-, PWM1.-, Q1.S]\nrouting:\n  strategy: octilinear\n  avoid_keepouts: true\n  net_rules:\n    V12: { layer: inner2, width_mm: 1.1, class: power, via_stitch: true }\n    MOS_GATE: { layer: top, width_mm: 0.35, impedance_ohms: 50 }\n"
    })
}

fn prompt_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "circuit-performance-audit",
            "description": "Comprehensive electrical, thermal, Bode frequency, and DFM audit for an OpenCircuit board.",
            "arguments": [{ "name": "circuit_id", "description": "Target circuit id", "required": false }]
        }),
        json!({
            "name": "emi-hardening-review",
            "description": "Place localized EMI & thermal noise emitters on sensitive nets and recommend layout/filtering mitigations.",
            "arguments": [{ "name": "circuit_id", "description": "Target circuit id", "required": false }]
        }),
        json!({
            "name": "datasheet-to-pcb-design",
            "description": "Auto-ingest a component datasheet into ocspec/v1, place it onto a board, wire power/signal rails, and verify DRC.",
            "arguments": [{ "name": "mpn", "description": "Manufacturer part number or sample id", "required": true }]
        }),
        json!({
            "name": "design-circuit-from-requirements",
            "description": "End-to-end LLM hardware synthesis workflow: fetch opencircuit: v1 spec, pick catalog parts, author multi-layer sources/routing YAML, compile+simulate+auto-fix DRC, and produce 6-gate sign-off.",
            "arguments": [{ "name": "requirements", "description": "Natural-language circuit goal (e.g. 4-layer ESP32-C3 LED driver with 12V rail & RF keepout)", "required": true }]
        }),
    ]
}

fn get_prompt(name: &str, args: &Value) -> Result<Value, (i32, String)> {
    let cid = args
        .get("circuit_id")
        .and_then(Value::as_str)
        .unwrap_or("mosfet_led_driver");
    let text = match name {
        "circuit-performance-audit" => format!(
            "Audit circuit '{cid}' using OpenCircuit MCP tools: 1) Call analyze_circuit_performance, 2) Call analyze_si_and_thermal_fem and run_monte_carlo, 3) Summarize efficiency, hottest components, -3dB bandwidth, worst-case SNR, and concrete recommendations."
        ),
        "emi-hardening-review" => format!(
            "Run an EMI & thermal immunity stress test on '{cid}': 1) Call analyze_circuit_performance for a clean baseline, 2) Place an emi_radiator and thermal_hotspot via add_noise_emitter over sensitive signal nets, 3) Re-run analyze_circuit_performance and quantify SNR degradation + concrete layout/decoupling fixes."
        ),
        "datasheet-to-pcb-design" => {
            let mpn = args
                .get("mpn")
                .and_then(Value::as_str)
                .unwrap_or("esp32_c6_wroom_1");
            format!(
                "Ingest '{mpn}' via ingest_datasheet_to_spec (place_on_circuit=true), verify 100% ocspec/v1 validation, wire decoupling/power pins with add_or_move_component, run optimize_layout_and_drc, and verify analyze_circuit_performance."
            )
        }
        "design-circuit-from-requirements" => {
            let req = args
                .get("requirements")
                .and_then(Value::as_str)
                .unwrap_or("4-layer ESP32-C3 PWM driver with 12V rail, RF antenna keepout, and M3 mounting holes");
            format!(
                "Design and verify a complete OpenCircuit board for: '{req}'. 1) Call `get_opencircuit_spec` to inspect the exact `opencircuit: v1` grammar (layers, sources, components/part_id, nets, routing). 2) Call `search_component_catalog` to select real normalized `part_id`s. 3) Author the complete YAML including `layers:`, `sources:`, `components:`, `nets:`, `routing:` (net_rules & explicit_traces where appropriate), and `board.keepouts`. 4) Call `build_and_verify_circuit(yaml_source, auto_fix_drc=true)` and inspect diagnostics, layer trace distribution, node voltages, and DRC errors. 5) Finish with `generate_design_review`."
            )
        }
        other => return Err((-32602, format!("Unknown prompt '{other}'"))),
    };
    Ok(json!({
        "description": format!("OpenCircuit workflow prompt: {name}"),
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": text }
        }]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_end_to_end_handshake_tools_resources_and_prompts() {
        let mut srv = McpServer::new();

        // 1. Initialize handshake
        let init = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": { "protocolVersion": PROTOCOL_VERSION, "capabilities": {}, "clientInfo": { "name": "test", "version": "1.0" } }
            }))
            .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "opencircuit-mcp");

        // 2. Tools list exposes all 26 engineering tools
        let tools = srv
            .handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }))
            .unwrap();
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 26);

        // 3. Drop an EMI noise component & analyze circuit performance
        let add_emi = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {
                    "name": "add_noise_emitter",
                    "arguments": { "circuit_id": "mosfet_led_driver", "kind": "emi_radiator", "x_mm": 13.0, "y_mm": 5.0, "amplitude_v": 3.5, "radius_mm": 18.0 }
                }
            }))
            .unwrap();
        assert_eq!(add_emi["result"]["isError"], false);
        assert_eq!(add_emi["result"]["structuredContent"]["probe"]["id"], "EMI1");

        let perf = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": { "name": "analyze_circuit_performance", "arguments": { "circuit_id": "mosfet_led_driver" } }
            }))
            .unwrap();
        assert_eq!(perf["result"]["isError"], false);
        assert_eq!(perf["result"]["structuredContent"]["active_noise_emitters"], 1);
        assert!(perf["result"]["structuredContent"]["bode"].is_object());

        // 4. Ingest ESP32-C6 datasheet into ocspec/v1 + IPC-2141 impedance calc
        let ing = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": { "name": "ingest_datasheet_to_spec", "arguments": { "sample_id": "esp32_c6_wroom_1" } }
            }))
            .unwrap();
        assert_eq!(ing["result"]["structuredContent"]["validation"]["valid"], true);

        let imp = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 6, "method": "tools/call",
                "params": { "name": "calculate_trace_impedance", "arguments": { "width_mm": 0.35, "dielectric_h_mm": 0.2 } }
            }))
            .unwrap();
        assert!(imp["result"]["structuredContent"]["z0_ohms"].as_f64().unwrap() > 30.0);

        // 5. Resources & Prompts
        let res = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 7, "method": "resources/read",
                "params": { "uri": "opencircuit://workspace/mosfet_led_driver/yaml" }
            }))
            .unwrap();
        assert!(res["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("opencircuit: v1"));

        let prompt = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 8, "method": "prompts/get",
                "params": { "name": "emi-hardening-review", "arguments": { "circuit_id": "mosfet_led_driver" } }
            }))
            .unwrap();
        assert!(prompt["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap()
            .contains("add_noise_emitter"));

        // 6. Test new Altium auto_fix_drc & FMEA inject_component_fault tools
        let fix = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 9, "method": "tools/call",
                "params": { "name": "auto_fix_drc", "arguments": { "circuit_id": "mosfet_led_driver" } }
            }))
            .unwrap();
        assert_eq!(fix["result"]["isError"], false);

        let fmea = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 10, "method": "tools/call",
                "params": { "name": "inject_component_fault", "arguments": { "circuit_id": "mosfet_led_driver", "component_id": "R4", "fault_mode": "open" } }
            }))
            .unwrap();
        assert_eq!(fmea["result"]["isError"], false);
        assert_eq!(fmea["result"]["structuredContent"]["fault_mode"], "open");

        let rev = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 11, "method": "tools/call",
                "params": { "name": "generate_design_review", "arguments": { "circuit_id": "mosfet_led_driver" } }
            }))
            .unwrap();
        assert_eq!(rev["result"]["isError"], false);
        assert_eq!(rev["result"]["structuredContent"]["gates"].as_array().unwrap().len(), 6);

        // 7. Test Board Mechanical Tools (#19 add_keepout_zone, #20 add_mounting_holes)
        let ko = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 12, "method": "tools/call",
                "params": { "name": "add_keepout_zone", "arguments": { "circuit_id": "mosfet_led_driver", "kind": "rf_antenna", "label": "2.4GHz BLE Antenna", "x_mm": 34.0, "y_mm": -20.0, "width_mm": 14.0, "height_mm": 10.0 } }
            }))
            .unwrap();
        assert_eq!(ko["result"]["isError"], false);
        assert_eq!(ko["result"]["structuredContent"]["total_keepouts"], 1);

        let mh = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 13, "method": "tools/call",
                "params": { "name": "add_mounting_holes", "arguments": { "circuit_id": "mosfet_led_driver", "preset": "corners_m3" } }
            }))
            .unwrap();
        assert_eq!(mh["result"]["isError"], false);
        assert_eq!(mh["result"]["structuredContent"]["total_holes"], 4);

        // 8. Test intelligent LLM authoring tools (#21 get_opencircuit_spec, #22 build_and_verify_circuit)
        let spec_resp = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 14, "method": "tools/call",
                "params": { "name": "get_opencircuit_spec", "arguments": {} }
            }))
            .unwrap();
        assert_eq!(spec_resp["result"]["isError"], false);
        let example_yaml = spec_resp["result"]["structuredContent"]["canonical_example_yaml"]
            .as_str()
            .expect("canonical_example_yaml");
        assert!(example_yaml.contains("layers:") && example_yaml.contains("sources:") && example_yaml.contains("routing:"));

        let built = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 15, "method": "tools/call",
                "params": {
                    "name": "build_and_verify_circuit",
                    "arguments": { "yaml_source": example_yaml, "auto_fix_drc": true, "run_simulation": true }
                }
            }))
            .unwrap();
        assert_eq!(built["result"]["isError"], false);
        assert_eq!(built["result"]["structuredContent"]["drc_errors"], 0);
        assert_eq!(built["result"]["structuredContent"]["simulation"]["converged"], true);
        assert!(built["result"]["structuredContent"]["routing"]["traces_by_layer"]["inner2"].as_u64().unwrap_or(0) >= 1);

        // 9. Test Tool #26 diff_circuits (Hardware ECO Diff & Dual RFC-8785 Impact Report)
        let diff_resp = srv
            .handle_jsonrpc(&json!({
                "jsonrpc": "2.0", "id": 16, "method": "tools/call",
                "params": {
                    "name": "diff_circuits",
                    "arguments": {
                        "base_preset": "mosfet_led_driver",
                        "head_preset": "mixed_signal_pvt_dft",
                        "include_markdown": true
                    }
                }
            }))
            .unwrap();
        assert_eq!(diff_resp["result"]["isError"], false);
        assert_eq!(diff_resp["result"]["structuredContent"]["impact_class"], "ELECTRICAL_CHANGE");
        assert!(diff_resp["result"]["structuredContent"]["markdown"].as_str().unwrap_or("").contains("OpenCircuit Hardware ECO Diff"));
    }
}

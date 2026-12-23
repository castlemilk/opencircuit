//! SPICE `.MODEL` / `.SUBCKT` Manufacturer Device Importer.
//! Parses industry-standard SPICE device cards (NMOS, PMOS, NPN, D, LED) and maps
//! silicon parameters (`VTO`, `BF`, `IS`, `N`, `RS`, `RD`, `KP`, `CJO`) directly onto
//! OpenCircuit MNA components.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedSpiceModel {
    pub name: String,
    pub device_type: String,
    pub mapped_kind: ComponentKind,
    pub primary_value: f64,
    pub esr_ohms: f64,
    pub raw_params: BTreeMap<String, f64>,
    pub summary: String,
}

fn parse_spice_number(raw: &str) -> Option<f64> {
    let s = raw.trim().trim_end_matches([',', ')']).to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Ok(v) = s.parse::<f64>() {
        return Some(v);
    }
    let (num_part, mult) = if let Some(p) = s.strip_suffix("meg") {
        (p, 1e6)
    } else if let Some(p) = s.strip_suffix("mil") {
        (p, 25.4e-6)
    } else if let Some(p) = s.strip_suffix('t') {
        (p, 1e12)
    } else if let Some(p) = s.strip_suffix('g') {
        (p, 1e9)
    } else if let Some(p) = s.strip_suffix('k') {
        (p, 1e3)
    } else if let Some(p) = s.strip_suffix('m') {
        (p, 1e-3)
    } else if let Some(p) = s.strip_suffix('u') {
        (p, 1e-6)
    } else if let Some(p) = s.strip_suffix('n') {
        (p, 1e-9)
    } else if let Some(p) = s.strip_suffix('p') {
        (p, 1e-12)
    } else if let Some(p) = s.strip_suffix('f') {
        (p, 1e-15)
    } else {
        (s.as_str(), 1.0)
    };
    num_part.trim().parse::<f64>().ok().map(|v| v * mult)
}

/// Parses a SPICE `.MODEL` or `.SUBCKT` definition string into an OpenCircuit device parameter model.
pub fn parse_spice_model(src: &str) -> Result<ParsedSpiceModel, String> {
    // Join continuation lines starting with '+' and strip '*' comments
    let mut joined = String::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let code = trimmed.split(';').next().unwrap_or(trimmed).trim();
        if let Some(rest) = code.strip_prefix('+') {
            joined.push(' ');
            joined.push_str(rest.trim());
        } else {
            if !joined.is_empty() {
                joined.push('\n');
            }
            joined.push_str(code);
        }
    }

    // Find the first `.MODEL` statement (or fallback to `.SUBCKT` wrapper)
    let model_line = joined
        .lines()
        .find(|l| l.to_ascii_uppercase().starts_with(".MODEL"))
        .or_else(|| joined.lines().find(|l| l.to_ascii_uppercase().starts_with(".SUBCKT")))
        .ok_or_else(|| "No '.MODEL' or '.SUBCKT' directive found in SPICE input".to_string())?;

    let upper = model_line.to_ascii_uppercase();
    if upper.starts_with(".SUBCKT") {
        let parts: Vec<&str> = model_line.split_whitespace().collect();
        let name = parts.get(1).copied().unwrap_or("SUBCKT_DEV").to_string();
        let kind = if name.to_ascii_uppercase().contains("LM") || name.to_ascii_uppercase().contains("OP") {
            ComponentKind::OpAmp
        } else {
            ComponentKind::MosfetN
        };
        let primary = if kind == ComponentKind::OpAmp { 100_000.0 } else { 2.0 };
        return Ok(ParsedSpiceModel {
            name: name.clone(),
            device_type: "SUBCKT".into(),
            mapped_kind: kind,
            primary_value: primary,
            esr_ohms: 0.05,
            raw_params: BTreeMap::new(),
            summary: format!("Imported .SUBCKT {name} as {kind:?}"),
        });
    }

    // Parse `.MODEL <NAME> <TYPE> (KEY=VAL ...)`
    let normalized = model_line.replace(['(', ')'], " ");
    let mut toks = normalized.split_whitespace();
    let _dot_model = toks.next();
    let name = toks
        .next()
        .ok_or_else(|| "Missing model name after .MODEL".to_string())?
        .to_string();
    let dtype = toks
        .next()
        .ok_or_else(|| "Missing SPICE device type (NMOS/PMOS/NPN/D)".to_string())?
        .to_ascii_uppercase();

    let mut raw_params = BTreeMap::new();
    for tok in toks {
        if let Some((k, v)) = tok.split_once('=') {
            if let Some(num) = parse_spice_number(v) {
                raw_params.insert(k.trim().to_ascii_uppercase(), num);
            }
        }
    }

    let (mapped_kind, primary_value, esr_ohms, summary) = match dtype.as_str() {
        "NMOS" | "VDMOS" => {
            let vto = raw_params.get("VTO").copied().unwrap_or(2.0).abs().clamp(0.4, 8.0);
            let rd = raw_params.get("RD").copied().unwrap_or(0.04) + raw_params.get("RS").copied().unwrap_or(0.01);
            (
                ComponentKind::MosfetN,
                vto,
                rd,
                format!("NMOS {name}: Vth={vto:.2}V, Rds_on≈{:.0}mΩ", rd * 1000.0),
            )
        }
        "PMOS" => {
            let vto = raw_params.get("VTO").copied().unwrap_or(-2.0).abs().clamp(0.4, 8.0);
            let rd = raw_params.get("RD").copied().unwrap_or(0.06);
            (
                ComponentKind::MosfetP,
                vto,
                rd,
                format!("PMOS {name}: |Vth|={vto:.2}V, Rds_on≈{:.0}mΩ", rd * 1000.0),
            )
        }
        "NPN" | "PNP" => {
            let bf = raw_params.get("BF").copied().unwrap_or(180.0).clamp(15.0, 1000.0);
            let rc = raw_params.get("RC").copied().unwrap_or(0.5);
            (
                ComponentKind::BjtNpn,
                bf,
                rc,
                format!("BJT {name}: β(BF)={bf:.0}, Rc={rc:.2}Ω"),
            )
        }
        "D" => {
            let is_a = raw_params.get("IS").copied().unwrap_or(1e-12).max(1e-22);
            let n = raw_params.get("N").copied().unwrap_or(1.7).clamp(0.8, 6.0);
            let rs = raw_params.get("RS").copied().unwrap_or(0.25);
            // Analytical forward voltage at 20mA: Vf = N * Vt * ln(0.02 / IS)
            let vf = (n * 0.02585 * (0.02 / is_a).ln()).clamp(0.22, 3.8);
            let is_led = vf > 1.35 || name.to_ascii_uppercase().contains("LED");
            let kind = if is_led { ComponentKind::Led } else { ComponentKind::Diode };
            (
                kind,
                vf,
                rs,
                format!("{kind:?} {name}: Vf≈{vf:.2}V (@20mA), N={n:.2}, Rs={rs:.2}Ω"),
            )
        }
        _ => {
            return Err(format!("Unsupported SPICE device type '{dtype}' (expected NMOS, PMOS, NPN, D)"));
        }
    };

    Ok(ParsedSpiceModel {
        name,
        device_type: dtype,
        mapped_kind,
        primary_value,
        esr_ohms,
        raw_params,
        summary,
    })
}

/// Applies a parsed manufacturer SPICE `.MODEL` directly onto `target_comp_id` in `circuit`
/// (or automatically targets the first matching device kind if `target_comp_id` is None).
pub fn apply_spice_model_to_circuit(
    circuit: &mut Circuit,
    spice_src: &str,
    target_comp_id: Option<&str>,
) -> Result<(String, ParsedSpiceModel), String> {
    let parsed = parse_spice_model(spice_src)?;
    let comp = if let Some(id) = target_comp_id.filter(|s| !s.is_empty()) {
        circuit
            .component_mut(id)
            .ok_or_else(|| format!("Component '{id}' not found"))?
    } else {
        circuit
            .components
            .iter_mut()
            .find(|c| c.kind == parsed.mapped_kind)
            .ok_or_else(|| {
                format!(
                    "No {:?} component in active circuit to apply model '{}'",
                    parsed.mapped_kind, parsed.name
                )
            })?
    };

    comp.part_number = parsed.name.clone();
    comp.label = parsed.name.clone();
    comp.params.primary_value = parsed.primary_value;
    comp.params.parasitics.esr_ohms = parsed.esr_ohms;
    let applied_id = comp.id.clone();
    Ok((applied_id, parsed))
}

/// Authentic vendor SPICE `.MODEL` preset library for instant silicon substitution.
pub fn builtin_spice_model_presets() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            "IRF540N",
            "Power N-MOSFET (100V, 33A, Vth=3.6V)",
            ".MODEL IRF540N NMOS(VTO=3.6 KP=14.2 RD=0.044 RS=0.008 CGS=1.4n CGD=0.6n)",
        ),
        (
            "2N7000",
            "Small-Signal N-MOSFET (60V, Vth=2.1V)",
            ".MODEL 2N7000 NMOS(VTO=2.1 KP=0.32 RD=1.2 RS=0.3)",
        ),
        (
            "1N5819",
            "Schottky Barrier Diode (40V, Vf≈0.34V)",
            ".MODEL 1N5819 D(IS=2.8e-5 N=1.08 RS=0.09 BV=40 CJO=110p)",
        ),
        (
            "OSRAM_BLUE_LED",
            "High-Flux Blue InGaN LED (Vf≈3.15V)",
            ".MODEL OSRAM_BLUE_LED D(IS=1.5e-18 N=3.28 RS=2.4)",
        ),
        (
            "2N3904",
            "General-Purpose NPN BJT (β=300)",
            ".MODEL 2N3904 NPN(BF=300 IS=6.7e-15 VAF=74 RC=1.0)",
        ),
    ]
}

/// Result of parsing a full SPICE `.SUBCKT` (or flat `.cir` netlist) into an OpenCircuit `Circuit`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedSpiceSubckt {
    pub name: String,
    pub ports: Vec<String>,
    pub component_count: usize,
    pub net_count: usize,
    pub warnings: Vec<String>,
    pub circuit: Circuit,
}

fn normalize_spice_net(raw: &str) -> String {
    if raw == "0" || raw.eq_ignore_ascii_case("GND") || raw.eq_ignore_ascii_case("VSS") {
        "GND".to_string()
    } else {
        raw.to_string()
    }
}

fn join_spice_lines(src: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in src.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let code = trimmed.split(';').next().unwrap_or(trimmed).trim();
        if code.is_empty() {
            continue;
        }
        if let Some(rest) = code.strip_prefix('+') {
            if let Some(last) = lines.last_mut() {
                last.push(' ');
                last.push_str(rest.trim());
            }
        } else {
            lines.push(code.to_string());
        }
    }
    lines
}

/// Parses a full SPICE `.SUBCKT <NAME> <PORTS...> ... .ENDS` block (or flat `.cir` netlist)
/// into a simulatable, autorouted OpenCircuit `Circuit` with an interface connector `J_PORT`
/// exposing the subcircuit ports.
pub fn import_spice_subckt_to_circuit(src: &str) -> Result<ParsedSpiceSubckt, String> {
    let lines = join_spice_lines(src);
    if lines.is_empty() {
        return Err("Empty SPICE input".to_string());
    }

    // First harvest any `.MODEL` cards so device instances inherit silicon parameters.
    let mut models: BTreeMap<String, ParsedSpiceModel> = BTreeMap::new();
    for line in &lines {
        if line.to_ascii_uppercase().starts_with(".MODEL") {
            if let Ok(m) = parse_spice_model(line) {
                models.insert(m.name.to_ascii_uppercase(), m);
            }
        }
    }

    // Locate `.SUBCKT` header if present, else parse as a flat `.cir` netlist.
    let mut name = "SPICE_IMPORT".to_string();
    let mut ports: Vec<String> = Vec::new();
    let mut body_lines: Vec<&str> = Vec::new();
    let mut in_subckt = false;
    let has_subckt = lines
        .iter()
        .any(|l| l.to_ascii_uppercase().starts_with(".SUBCKT"));

    for line in &lines {
        let upper = line.to_ascii_uppercase();
        if upper.starts_with(".SUBCKT") {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if let Some(n) = toks.get(1) {
                name = (*n).to_string();
            }
            for tok in toks.iter().skip(2) {
                if tok.contains('=') {
                    break;
                }
                ports.push(normalize_spice_net(tok));
            }
            in_subckt = true;
            continue;
        }
        if upper.starts_with(".ENDS") {
            if in_subckt {
                break;
            }
            continue;
        }
        if upper.starts_with('.') {
            continue;
        }
        if !has_subckt || in_subckt {
            body_lines.push(line.as_str());
        }
    }

    let mut components: Vec<Component> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    let build_comp = |designator: &str,
                      kind: ComponentKind,
                      primary_val: f64,
                      pos: Vec2,
                      pin_nets: &[(&str, String)]|
     -> Component {
        let mut c = crate::library::make_component(designator, kind, pos);
        c.params.primary_value = primary_val;
        for (pname, net) in pin_nets {
            if let Some(p) = c
                .pins
                .iter_mut()
                .find(|p| p.name.eq_ignore_ascii_case(pname))
            {
                p.net_name = net.clone();
            }
        }
        c
    };

    for line in body_lines {
        let toks: Vec<&str> = line.split_whitespace().collect();
        if toks.len() < 3 {
            continue;
        }
        let designator = toks[0];
        let first = designator
            .chars()
            .next()
            .unwrap_or(' ')
            .to_ascii_uppercase();

        let idx = components.len();
        let col = (idx % 5) as f64;
        let row = (idx / 5) as f64;
        let pos = Vec2::new(-32.0 + col * 16.0, -18.0 + row * 14.0);

        match first {
            'R' if toks.len() >= 4 => {
                let val = parse_spice_number(toks[3]).unwrap_or(1000.0).max(1e-4);
                let mut c = build_comp(
                    designator,
                    ComponentKind::Resistor,
                    val,
                    pos,
                    &[
                        ("1", normalize_spice_net(toks[1])),
                        ("2", normalize_spice_net(toks[2])),
                    ],
                );
                c.label = crate::library::format_si(val, "Ω");
                components.push(c);
            }
            'C' if toks.len() >= 4 => {
                let val = parse_spice_number(toks[3]).unwrap_or(100e-9).max(1e-15);
                let mut c = build_comp(
                    designator,
                    ComponentKind::Capacitor,
                    val,
                    pos,
                    &[
                        ("+", normalize_spice_net(toks[1])),
                        ("-", normalize_spice_net(toks[2])),
                    ],
                );
                c.label = crate::library::format_si(val, "F");
                components.push(c);
            }
            'L' if toks.len() >= 4 => {
                let val = parse_spice_number(toks[3]).unwrap_or(10e-6).max(1e-12);
                let mut c = build_comp(
                    designator,
                    ComponentKind::Inductor,
                    val,
                    pos,
                    &[
                        ("1", normalize_spice_net(toks[1])),
                        ("2", normalize_spice_net(toks[2])),
                    ],
                );
                c.label = crate::library::format_si(val, "H");
                components.push(c);
            }
            'V' if toks.len() >= 4 => {
                let rest = toks[3..].join(" ");
                let upper_rest = rest.to_ascii_uppercase();
                let primary;
                let mut secondary = 0.0;
                let mut offset = 0.0;
                let mut duty = 0.5;
                let mut waveform = WaveformKind::Dc;

                if let Some(inner) = upper_rest
                    .find("SIN(")
                    .and_then(|i| rest[i + 4..].split(')').next())
                {
                    let nums: Vec<f64> = inner
                        .split(|ch: char| ch.is_whitespace() || ch == ',')
                        .filter_map(parse_spice_number)
                        .collect();
                    offset = nums.first().copied().unwrap_or(0.0);
                    primary = nums.get(1).copied().unwrap_or(5.0);
                    secondary = nums.get(2).copied().unwrap_or(1000.0);
                    waveform = WaveformKind::Sine;
                } else if let Some(inner) = upper_rest
                    .find("PULSE(")
                    .and_then(|i| rest[i + 6..].split(')').next())
                {
                    let nums: Vec<f64> = inner
                        .split(|ch: char| ch.is_whitespace() || ch == ',')
                        .filter_map(parse_spice_number)
                        .collect();
                    let v1 = nums.first().copied().unwrap_or(0.0);
                    let v2 = nums.get(1).copied().unwrap_or(5.0);
                    let pw = nums.get(5).copied().unwrap_or(0.5e-3);
                    let per = nums.get(6).copied().unwrap_or(1e-3).max(1e-9);
                    offset = v1;
                    primary = (v2 - v1).abs().max(0.1);
                    secondary = 1.0 / per;
                    duty = (pw / per).clamp(0.05, 0.95);
                    waveform = WaveformKind::Pulse;
                } else if toks[3].eq_ignore_ascii_case("DC") && toks.len() >= 5 {
                    primary = parse_spice_number(toks[4]).unwrap_or(5.0);
                } else {
                    primary = parse_spice_number(toks[3]).unwrap_or(5.0);
                }

                let mut c = build_comp(
                    designator,
                    ComponentKind::VoltageSource,
                    primary,
                    pos,
                    &[
                        ("+", normalize_spice_net(toks[1])),
                        ("-", normalize_spice_net(toks[2])),
                    ],
                );
                c.params.waveform = waveform;
                c.params.offset_value = offset;
                c.params.secondary_value = secondary;
                c.params.duty_cycle = duty;
                c.label = format!("{primary:.2}V");
                components.push(c);
            }
            'I' if toks.len() >= 4 => {
                let val = if toks[3].eq_ignore_ascii_case("DC") && toks.len() >= 5 {
                    parse_spice_number(toks[4]).unwrap_or(0.01)
                } else {
                    parse_spice_number(toks[3]).unwrap_or(0.01)
                };
                let c = build_comp(
                    designator,
                    ComponentKind::CurrentSource,
                    val,
                    pos,
                    &[
                        ("+", normalize_spice_net(toks[1])),
                        ("-", normalize_spice_net(toks[2])),
                    ],
                );
                components.push(c);
            }
            'D' if toks.len() >= 4 => {
                let mname = toks[3].to_ascii_uppercase();
                let model = models.get(&mname);
                let is_led = model
                    .map(|m| m.mapped_kind == ComponentKind::Led)
                    .unwrap_or_else(|| mname.contains("LED"));
                let kind = if is_led {
                    ComponentKind::Led
                } else {
                    ComponentKind::Diode
                };
                let vf = model
                    .map(|m| m.primary_value)
                    .unwrap_or(if is_led { 2.1 } else { 0.7 });
                let mut c = build_comp(
                    designator,
                    kind,
                    vf,
                    pos,
                    &[
                        ("A", normalize_spice_net(toks[1])),
                        ("K", normalize_spice_net(toks[2])),
                    ],
                );
                c.part_number = toks[3].to_string();
                if let Some(m) = model {
                    c.params.parasitics.esr_ohms = m.esr_ohms;
                }
                components.push(c);
            }
            'Q' if toks.len() >= 5 => {
                let mname = toks[4].to_ascii_uppercase();
                let model = models.get(&mname);
                let bf = model.map(|m| m.primary_value).unwrap_or(150.0);
                let mut c = build_comp(
                    designator,
                    ComponentKind::BjtNpn,
                    bf,
                    pos,
                    &[
                        ("C", normalize_spice_net(toks[1])),
                        ("B", normalize_spice_net(toks[2])),
                        ("E", normalize_spice_net(toks[3])),
                    ],
                );
                c.part_number = toks[4].to_string();
                components.push(c);
            }
            'M' if toks.len() >= 6 => {
                let mname = toks[5].to_ascii_uppercase();
                let model = models.get(&mname);
                let is_pmos = model
                    .map(|m| m.mapped_kind == ComponentKind::MosfetP)
                    .unwrap_or_else(|| mname.contains("PMOS"));
                let kind = if is_pmos {
                    ComponentKind::MosfetP
                } else {
                    ComponentKind::MosfetN
                };
                let vth = model.map(|m| m.primary_value).unwrap_or(2.0);
                let mut c = build_comp(
                    designator,
                    kind,
                    vth,
                    pos,
                    &[
                        ("D", normalize_spice_net(toks[1])),
                        ("G", normalize_spice_net(toks[2])),
                        ("S", normalize_spice_net(toks[3])),
                    ],
                );
                c.part_number = toks[5].to_string();
                if let Some(m) = model {
                    c.params.parasitics.esr_ohms = m.esr_ohms;
                }
                components.push(c);
            }
            'X' if toks.len() >= 5 => {
                let sub_ref = toks.last().copied().unwrap_or("OPAMP");
                let mut c = build_comp(
                    designator,
                    ComponentKind::OpAmp,
                    100_000.0,
                    pos,
                    &[
                        ("IN+", normalize_spice_net(toks[1])),
                        ("IN-", normalize_spice_net(toks[2])),
                        ("OUT", normalize_spice_net(toks[3])),
                    ],
                );
                c.part_number = sub_ref.to_string();
                c.label = sub_ref.to_string();
                components.push(c);
            }
            _ => {
                warnings.push(format!("Skipped unsupported SPICE card: '{line}'"));
            }
        }
    }

    if components.is_empty() {
        return Err("No supported SPICE circuit elements (R/C/L/V/I/D/Q/M/X) found".to_string());
    }

    let rows = (components.len() as f64 / 5.0).ceil().max(1.0);
    let board_w = 96.0_f64.max(36.0 + components.len().min(5) as f64 * 16.0);
    let board_h = 64.0_f64.max(28.0 + rows * 16.0);

    let mut circuit = Circuit::new(
        name.to_ascii_lowercase().replace(' ', "_"),
        format!("SPICE Subcircuit · {name}"),
    );
    circuit.description = format!(
        "Imported from SPICE .SUBCKT {name} ({} ports, {} elements)",
        ports.len(),
        components.len()
    );
    circuit.board.width_mm = board_w;
    circuit.board.height_mm = board_h;
    circuit.board.silkscreen_title = format!("SUBCKT {name}");
    circuit.components = components;

    if !ports.is_empty() {
        let mut conn_pins = Vec::with_capacity(ports.len());
        for (i, pnet) in ports.iter().enumerate() {
            conn_pins.push(ConnectorPinSpec {
                pin: (i + 1) as u32,
                name: format!("P{}", i + 1),
                net: pnet.clone(),
                max_current_a: 3.0,
            });
            if pnet != "GND" {
                circuit.board.testpoints.push(TestpointSpec {
                    id: format!("TP{}", i + 1),
                    net: pnet.clone(),
                    position_mm: Vec2::new(-board_w * 0.5 + 8.0 + i as f64 * 6.0, board_h * 0.5 - 6.0),
                    diameter_mm: 1.5,
                    side: TestpointSide::Top,
                    kind: TestpointKind::DsoProbe,
                    label: pnet.clone(),
                });
            }
        }
        circuit.connectors.push(ConnectorSpec {
            id: "J_PORT".to_string(),
            label: format!("{name} I/O"),
            family: ConnectorFamily::PinHeader,
            mpn: format!("HDR_1X{}", ports.len()),
            position_mm: Vec2::new(-board_w * 0.5 + 6.0, 0.0),
            rotation_deg: 90.0,
            side: ConnectorSide::Top,
            pins: conn_pins,
        });
    }

    circuit.rebuild_nets_from_pins();
    crate::autorouter::autoroute_board(&mut circuit);

    let component_count = circuit.components.len();
    let net_count = circuit.nets.len();
    Ok(ParsedSpiceSubckt {
        name,
        ports,
        component_count,
        net_count,
        warnings,
        circuit,
    })
}

/// Ready-to-import hierarchical SPICE `.SUBCKT` sample (Sallen-Key RC Low-Pass Filter + LED buffer).
pub fn sample_spice_subckt() -> &'static str {
    "* Sallen-Key 2nd-Order RC Filter Subcircuit\n\
.SUBCKT RC_LPF_STAGE VIN VOUT 0\n\
V1 VIN 0 DC 5.0\n\
R1 VIN N1 1k\n\
C1 N1 0 100n\n\
R2 N1 VOUT 2.2k\n\
C2 VOUT 0 47n\n\
R3 VOUT LED_A 330\n\
D1 LED_A 0 LED_GRN\n\
.MODEL LED_GRN D(IS=1.5e-18 N=2.6 RS=2.0)\n\
.ENDS RC_LPF_STAGE\n"
}

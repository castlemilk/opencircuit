use crate::library::format_si;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomLine {
    pub part_number: String,
    pub kind: String,
    pub value: String,
    pub footprint: String,
    pub quantity: usize,
    pub designators: Vec<String>,
    pub unit_cost_usd: f64,
    pub extended_cost_usd: f64,
    pub unit_cost_100_usd: f64,
    pub lcsc_part: String,
    pub digikey_part: String,
    pub stock_qty: u32,
    pub lifecycle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomSummary {
    pub circuit_name: String,
    pub total_components: usize,
    pub unique_lines: usize,
    pub estimated_bom_cost_usd: f64,
    pub estimated_10pc_unit_usd: f64,
    pub estimated_100pc_unit_usd: f64,
    pub pcb_fab_5pc_usd: f64,
    pub lines: Vec<BomLine>,
}

fn distributor_catalog_info(
    kind: ComponentKind,
    part_number: &str,
) -> (&'static str, &'static str, u32, &'static str) {
    let pn = part_number.to_ascii_uppercase();
    if pn.contains("IRLZ44") {
        ("C2556", "IRLZ44NPBF-ND", 18_420, "Active")
    } else if pn.contains("IRF540") {
        ("C2451", "IRF540NPBF-ND", 24_900, "Active")
    } else if pn.contains("LM358") {
        ("C7950", "296-1395-5-ND", 142_000, "Active")
    } else if pn.contains("2N2222") {
        ("C8512", "2N2222ATACT-ND", 86_300, "Active")
    } else if pn.contains("74HC86") {
        ("C5604", "296-1607-1-ND", 31_400, "Active")
    } else if pn.contains("74HC00") {
        ("C5590", "296-1565-1-ND", 54_200, "Active")
    } else if pn.contains("74HC08") {
        ("C5594", "296-1570-1-ND", 48_900, "Active")
    } else if pn.contains("1N5819") {
        ("C8598", "1N5819-TPMSCT-ND", 215_000, "Active")
    } else if pn.contains("1N4148") {
        ("C2128", "1N4148W-FDICT-ND", 490_000, "Active")
    } else {
        match kind {
            ComponentKind::Resistor => ("C17414", "311-1.0KCRCT-ND", 820_000, "Active"),
            ComponentKind::Capacitor => ("C49678", "490-1532-1-ND", 410_000, "Active"),
            ComponentKind::Inductor => ("C167220", "SRN6045-100MCT-ND", 29_500, "Active"),
            ComponentKind::Led => ("C72043", "475-1410-1-ND", 164_000, "Active"),
            ComponentKind::Diode => ("C8598", "1N4148W-FDICT-ND", 312_000, "Active"),
            ComponentKind::MosfetN | ComponentKind::MosfetP => ("C20917", "AO3400A-ND", 92_000, "Active"),
            ComponentKind::BjtNpn => ("C2149", "MMBT3904FSCT-ND", 198_000, "Active"),
            ComponentKind::OpAmp => ("C7950", "296-1395-5-ND", 142_000, "Active"),
            ComponentKind::Switch => ("C318884", "450-1650-ND", 63_000, "Active"),
            _ => ("C8465", "ED2609-ND", 44_200, "Active"),
        }
    }
}

fn estimated_unit_cost(kind: ComponentKind, footprint: PackageFootprint) -> f64 {
    match kind {
        ComponentKind::Resistor => match footprint {
            PackageFootprint::AxialTht => 0.14,
            _ => 0.02,
        },
        ComponentKind::Capacitor => 0.24,
        ComponentKind::Inductor => 0.85,
        ComponentKind::Diode => 0.12,
        ComponentKind::Led => 0.18,
        ComponentKind::MosfetN | ComponentKind::MosfetP => 0.92,
        ComponentKind::BjtNpn => 0.15,
        ComponentKind::OpAmp => 0.68,
        ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNot
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => 0.44,
        ComponentKind::VoltageSource | ComponentKind::CurrentSource | ComponentKind::Clock => 0.55,
        ComponentKind::Switch => 0.32,
        ComponentKind::Ground | ComponentKind::Probe => 0.05,
    }
}

/// Generates a grouped engineering Bill of Materials (BOM).
/// Excludes declared Do-Not-Populate (`metadata.dnp == "true"`) variant parts from fitted quantities & cost.
pub fn generate_bom(circuit: &Circuit) -> BomSummary {
    let mut grouped: BTreeMap<(String, String, String), BomLine> = BTreeMap::new();
    let mut fitted_count = 0usize;

    for comp in &circuit.components {
        if comp.metadata.get("dnp").map(|v| v == "true").unwrap_or(false) {
            continue;
        }
        fitted_count += 1;
        let val_str = if comp.kind.primary_unit().is_empty() {
            comp.label.clone()
        } else {
            format_si(comp.params.primary_value, comp.kind.primary_unit())
        };
        let fp_str = crate::footprints::package_name(comp);
        let key = (comp.part_number.clone(), val_str.clone(), fp_str.clone());
        let unit = estimated_unit_cost(comp.kind, comp.footprint);
        let (lcsc, digikey, stock, lifecycle) = distributor_catalog_info(comp.kind, &comp.part_number);

        let entry = grouped.entry(key).or_insert_with(|| BomLine {
            part_number: comp.part_number.clone(),
            kind: comp.kind.display_name().to_string(),
            value: val_str,
            footprint: fp_str,
            quantity: 0,
            designators: Vec::new(),
            unit_cost_usd: unit,
            extended_cost_usd: 0.0,
            unit_cost_100_usd: (unit * 0.58 * 1000.0).round() / 1000.0,
            lcsc_part: lcsc.to_string(),
            digikey_part: digikey.to_string(),
            stock_qty: stock,
            lifecycle: lifecycle.to_string(),
        });
        entry.quantity += 1;
        entry.designators.push(comp.id.clone());
        entry.extended_cost_usd = entry.quantity as f64 * entry.unit_cost_usd;
    }

    let lines: Vec<BomLine> = grouped.into_values().collect();
    let estimated_bom_cost_usd: f64 = lines.iter().map(|l| l.extended_cost_usd).sum();
    let estimated_10pc_unit_usd = estimated_bom_cost_usd * 0.82;
    let estimated_100pc_unit_usd: f64 = lines
        .iter()
        .map(|l| l.quantity as f64 * l.unit_cost_100_usd)
        .sum();
    let pcb_fab_5pc_usd = if circuit.board.layer_count >= 4 { 7.00 } else { 2.00 };

    BomSummary {
        circuit_name: circuit.name.clone(),
        total_components: fitted_count,
        unique_lines: lines.len(),
        estimated_bom_cost_usd,
        estimated_10pc_unit_usd,
        estimated_100pc_unit_usd,
        pcb_fab_5pc_usd,
        lines,
    }
}

/// Exports the circuit's Bill of Materials as standard RFC-4180 CSV with distributor SKUs.
pub fn export_bom_csv(circuit: &Circuit) -> String {
    let bom = generate_bom(circuit);
    let mut out = String::from(
        "Qty,Designators,PartNumber,Type,Value,Footprint,LCSC,DigiKey,Stock,Lifecycle,Unit1xUSD,Unit100xUSD,ExtUSD\n",
    );
    for line in bom.lines {
        out.push_str(&format!(
            "{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{},\"{}\",{:.3},{:.3},{:.2}\n",
            line.quantity,
            line.designators.join(" "),
            line.part_number,
            line.kind,
            line.value,
            line.footprint,
            line.lcsc_part,
            line.digikey_part,
            line.stock_qty,
            line.lifecycle,
            line.unit_cost_usd,
            line.unit_cost_100_usd,
            line.extended_cost_usd,
        ));
    }
    out
}

// SPICE dispatches on the first character of an element name. The PCB
// clock designator (CLK…) would otherwise be parsed as a capacitor.
fn spice_clock_name(id: &str, names: &mut BTreeSet<String>) -> String {
    let token: String = id
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' { ch } else { '_' })
        .collect();
    let base = if token.len() > 1 && matches!(token.as_bytes()[0], b'V' | b'v') {
        token
    } else {
        format!("V_{token}")
    };
    let mut name = base.clone();
    let mut suffix = 2;
    while !names.insert(name.to_ascii_uppercase()) {
        name = format!("{base}_{suffix}");
        suffix += 1;
    }
    name
}

fn spice_ident(raw: &str) -> String {
    let s: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "OC_NODE".to_string()
    } else {
        s
    }
}

fn spice_net_token(net: &str) -> String {
    if net.eq_ignore_ascii_case("GND") || net == "0" || net.eq_ignore_ascii_case("VSS") {
        "0".to_string()
    } else {
        spice_ident(net)
    }
}

fn is_dnp_component(comp: &Component) -> bool {
    comp.metadata
        .get("dnp")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

fn emit_spice_components(circuit: &Circuit, out: &mut String, prefix_spice_models: bool) {
    let net_or_gnd = |comp: &Component, pin: &str| -> String {
        match comp.pin_net(pin) {
            Some(n) => spice_net_token(n),
            None => format!("NC_{}_{}", spice_ident(&comp.id), spice_ident(pin)),
        }
    };

    let mut spice_names: BTreeSet<_> = circuit
        .components
        .iter()
        .filter(|comp| comp.kind != ComponentKind::Clock)
        .map(|comp| comp.id.to_ascii_uppercase())
        .collect();

    for comp in &circuit.components {
        if is_dnp_component(comp) {
            out.push_str(&format!("* [DNP] {} ({:?})\n", comp.id, comp.kind));
            continue;
        }
        let cid = spice_ident(&comp.id);
        let ensure_prefix = |pfx: char| -> String {
            if cid.as_bytes().first().copied().map(|b| b.to_ascii_uppercase()) == Some(pfx as u8) {
                cid.clone()
            } else {
                format!("{pfx}_{cid}")
            }
        };
        let line = match comp.kind {
            ComponentKind::Resistor => format!(
                "{} {} {} {:e}",
                ensure_prefix('R'),
                net_or_gnd(comp, "1"),
                net_or_gnd(comp, "2"),
                comp.params.primary_value
            ),
            ComponentKind::Capacitor => format!(
                "{} {} {} {:e}",
                ensure_prefix('C'),
                net_or_gnd(comp, "+"),
                net_or_gnd(comp, "-"),
                comp.params.primary_value
            ),
            ComponentKind::Inductor => format!(
                "{} {} {} {:e}",
                ensure_prefix('L'),
                net_or_gnd(comp, "1"),
                net_or_gnd(comp, "2"),
                comp.params.primary_value
            ),
            ComponentKind::VoltageSource | ComponentKind::Clock => {
                let clock_name;
                let name = if comp.kind == ComponentKind::Clock {
                    clock_name = spice_clock_name(&comp.id, &mut spice_names);
                    clock_name.as_str()
                } else {
                    clock_name = ensure_prefix('V');
                    clock_name.as_str()
                };
                let np = net_or_gnd(comp, "+");
                let nn = net_or_gnd(comp, "-");
                match comp.params.waveform {
                    WaveformKind::Sine => format!(
                        "{} {} {} SIN({} {} {})",
                        name,
                        np,
                        nn,
                        comp.params.offset_value,
                        comp.params.primary_value,
                        comp.params.secondary_value
                    ),
                    WaveformKind::Pwm | WaveformKind::Square | WaveformKind::Pulse => {
                        let period = 1.0 / comp.params.secondary_value.max(1.0);
                        let pw = period * comp.params.duty_cycle.clamp(0.05, 0.95);
                        format!(
                            "{} {} {} PULSE({} {} 0 1u 1u {:e} {:e})",
                            name,
                            np,
                            nn,
                            comp.params.offset_value,
                            comp.params.offset_value + comp.params.primary_value,
                            pw,
                            period
                        )
                    }
                    _ => format!("{} {} {} DC {}", name, np, nn, comp.params.primary_value),
                }
            }
            ComponentKind::CurrentSource => format!(
                "{} {} {} DC {}",
                ensure_prefix('I'),
                net_or_gnd(comp, "+"),
                net_or_gnd(comp, "-"),
                comp.params.primary_value
            ),
            ComponentKind::Diode => format!(
                "{} {} {} {}",
                ensure_prefix('D'),
                net_or_gnd(comp, "A"),
                net_or_gnd(comp, "K"),
                if prefix_spice_models {
                    "D_OC".to_string()
                } else {
                    format!("DMOD_{}", cid)
                }
            ),
            ComponentKind::Led => format!(
                "D_{} {} {} LED_OC",
                cid,
                net_or_gnd(comp, "A"),
                net_or_gnd(comp, "K"),
            ),
            ComponentKind::MosfetN => format!(
                "M_{} {} {} {} {} NMOS_OC",
                cid,
                net_or_gnd(comp, "D"),
                net_or_gnd(comp, "G"),
                net_or_gnd(comp, "S"),
                net_or_gnd(comp, "S")
            ),
            ComponentKind::MosfetP => format!(
                "M_{} {} {} {} {} PMOS_OC",
                cid,
                net_or_gnd(comp, "D"),
                net_or_gnd(comp, "G"),
                net_or_gnd(comp, "S"),
                net_or_gnd(comp, "S")
            ),
            ComponentKind::BjtNpn => format!(
                "{} {} {} {} NPN_OC",
                ensure_prefix('Q'),
                net_or_gnd(comp, "C"),
                net_or_gnd(comp, "B"),
                net_or_gnd(comp, "E")
            ),
            ComponentKind::OpAmp => format!(
                "X_{} {} {} {} LM358_OC",
                cid,
                net_or_gnd(comp, "IN+"),
                net_or_gnd(comp, "IN-"),
                net_or_gnd(comp, "OUT")
            ),
            ComponentKind::Switch => {
                let r_sw = if comp.params.state_active {
                    comp.params.primary_value.max(0.05)
                } else {
                    1e9
                };
                format!(
                    "R_SW_{} {} {} {:e}",
                    cid,
                    net_or_gnd(comp, "1"),
                    net_or_gnd(comp, "2"),
                    r_sw
                )
            }
            _ => format!("* {} ({:?})", comp.id, comp.kind),
        };
        out.push_str(&line);
        out.push('\n');
    }
}

/// Collects deterministic external interface ports for a circuit `.SUBCKT`.
/// Prefers explicit `connectors:` pin nets when present, otherwise exposes testpoint & top signal/power nets.
pub fn collect_subckt_ports(circuit: &Circuit) -> Vec<String> {
    let mut ports = BTreeSet::new();
    let mut has_gnd = false;
    if !circuit.connectors.is_empty() {
        for conn in &circuit.connectors {
            for pin in &conn.pins {
                if pin.net.trim().is_empty() {
                    continue;
                }
                let tok = spice_net_token(&pin.net);
                if tok == "0" {
                    has_gnd = true;
                } else {
                    ports.insert(tok);
                }
            }
        }
    }
    if ports.is_empty() {
        for tp in &circuit.board.testpoints {
            let tok = spice_net_token(&tp.net);
            if tok == "0" {
                has_gnd = true;
            } else {
                ports.insert(tok);
            }
        }
        for net in &circuit.nets {
            let tok = spice_net_token(&net.name);
            if tok == "0" {
                has_gnd = true;
            } else if ports.len() < 12 {
                ports.insert(tok);
            }
        }
    }
    let mut out: Vec<String> = ports.into_iter().collect();
    if has_gnd || circuit.nets.iter().any(|n| n.is_ground) {
        out.push("0".to_string());
    }
    if out.is_empty() {
        out.push("0".to_string());
    }
    out
}

/// Exports the circuit as a standard SPICE `.cir` netlist compatible with ngspice / LTspice.
pub fn export_spice_netlist(circuit: &Circuit) -> String {
    let mut out = format!(
        "* OpenCircuit SPICE Netlist — {}\n* Board: {:.1}mm x {:.1}mm ({} layers)\n\n",
        circuit.name, circuit.board.width_mm, circuit.board.height_mm, circuit.board.layer_count
    );

    emit_spice_components(circuit, &mut out, false);

    out.push_str("\n.model NMOS_OC NMOS (VTO=2.0 KP=1.0)\n");
    out.push_str(".model PMOS_OC PMOS (VTO=-2.2 KP=0.65)\n");
    out.push_str(".model NPN_OC NPN (BF=150)\n");
    out.push_str(".model D_OC D (IS=1e-12 N=1.7 RS=0.25)\n");
    out.push_str(".model LED_OC D (IS=1e-18 N=2.6 RS=2.0)\n");
    out.push_str(".tran 1m 200m\n.end\n");
    out
}

/// Exports a circuit as a reusable hierarchical SPICE `.SUBCKT ... .ENDS` module
/// compatible with LTspice, ngspice, and Xyce.
pub fn export_spice_subckt(circuit: &Circuit) -> String {
    let subckt_name = format!(
        "OC_{}",
        spice_ident(if circuit.id.is_empty() {
            &circuit.name
        } else {
            &circuit.id
        })
        .to_ascii_uppercase()
    );
    let ports = collect_subckt_ports(circuit);
    let mut out = format!(
        "* OpenCircuit Hierarchical SPICE Subcircuit — {}\n* Board: {:.1}mm x {:.1}mm ({} layers) · Parts: {}\n",
        circuit.name,
        circuit.board.width_mm,
        circuit.board.height_mm,
        circuit.board.layer_count,
        circuit.components.len()
    );
    out.push_str(&format!(".SUBCKT {} {}\n", subckt_name, ports.join(" ")));
    emit_spice_components(circuit, &mut out, true);
    out.push_str(&format!(".ENDS {}\n\n", subckt_name));
    out.push_str(".model NMOS_OC NMOS (VTO=2.0 KP=1.0)\n");
    out.push_str(".model PMOS_OC PMOS (VTO=-2.2 KP=0.65)\n");
    out.push_str(".model NPN_OC NPN (BF=150)\n");
    out.push_str(".model D_OC D (IS=1e-12 N=1.7 RS=0.25)\n");
    out.push_str(".model LED_OC D (IS=1e-18 N=2.6 RS=2.0)\n");
    out
}

/// Exports an entire multi-board `opencircuit_system: v1` assembly as a single hierarchical
/// SPICE `.cir` netlist: each board is emitted as a `.SUBCKT`, instantiated via `X_<board_id>`,
/// and cross-board cable harnesses are modeled as temperature-compensated ASTM B258 series resistors.
pub fn export_compiled_system_spice_netlist(
    manifest: &crate::system::SystemManifest,
    boards: &[(crate::system::SystemBoardNode, Circuit)],
) -> String {
    let mut out = format!(
        "* OpenCircuit Multi-Board System SPICE Netlist — {} ({})\n* Ambient: {:.1} C · Boards: {} · Interconnects: {}\n\n",
        manifest.name,
        manifest.id,
        manifest.ambient_temp_c,
        boards.len(),
        manifest.interconnects.len()
    );

    let mut board_subckt_info: Vec<(String, String, Vec<String>)> = Vec::new();
    for (node, circuit) in boards {
        let sub_name = format!("OC_BRD_{}", spice_ident(&node.id).to_ascii_uppercase());
        let ports = collect_subckt_ports(circuit);
        out.push_str(&format!(
            "* --- Board Subcircuit: {} ({}) ---\n",
            node.id, circuit.name
        ));
        out.push_str(&format!(".SUBCKT {} {}\n", sub_name, ports.join(" ")));
        emit_spice_components(circuit, &mut out, true);
        out.push_str(&format!(".ENDS {}\n\n", sub_name));
        board_subckt_info.push((node.id.clone(), sub_name, ports));
    }

    out.push_str("* --- Top-Level Board Instantiations ---\n");
    for (board_id, sub_name, ports) in &board_subckt_info {
        let b_tok = spice_ident(board_id);
        let mapped_ports: Vec<String> = ports
            .iter()
            .map(|p| {
                if p == "0" {
                    "0".to_string()
                } else {
                    format!("{b_tok}__{p}")
                }
            })
            .collect();
        out.push_str(&format!(
            "X_{} {} {}\n",
            b_tok,
            mapped_ports.join(" "),
            sub_name
        ));
    }
    out.push('\n');

    // Cross-board cable harness wires modeled as ASTM B258 temperature-compensated series resistors
    let temp_factor = 1.0 + 0.00393 * (manifest.ambient_temp_c - 20.0);
    out.push_str("* --- Cross-Board Cable Harness Interconnects (ASTM B258 Cu @ T_amb) ---\n");
    let resolve_pin_node = |bid: &str, cid: &str, pin_num: u32, fallback_net: &str| -> String {
        if let Some((_, circuit)) = boards.iter().find(|(n, _)| n.id == bid) {
            if let Some(conn) = circuit.connectors.iter().find(|c| c.id == cid) {
                if let Some(pin) = conn.pins.iter().find(|p| p.pin == pin_num) {
                    let tok = spice_net_token(&pin.net);
                    if tok == "0" {
                        return "0".to_string();
                    }
                    return format!("{}__{}", spice_ident(bid), tok);
                }
            }
        }
        let tok = spice_net_token(fallback_net);
        if tok == "0" {
            "0".to_string()
        } else {
            format!("{}__{}", spice_ident(bid), tok)
        }
    };

    for ic in &manifest.interconnects {
        out.push_str(&format!(
            "* Harness {} ({}.{} -> {}.{}, L={:.1}mm, shielded={})\n",
            ic.id, ic.from_board, ic.from_connector, ic.to_board, ic.to_connector, ic.length_mm, ic.shielded
        ));
        for w in &ic.wires {
            let n_from = resolve_pin_node(&ic.from_board, &ic.from_connector, w.from_pin, &w.net);
            let n_to = resolve_pin_node(&ic.to_board, &ic.to_connector, w.to_pin, &w.net);
            let from_ep = format!("{}.{}.{}", ic.from_board, ic.from_connector, w.from_pin);
            let to_ep = format!("{}.{}.{}", ic.to_board, ic.to_connector, w.to_pin);
            let r_ohm = (HarnessSpec::wire_resistance_ohms(w.awg, ic.length_mm) * temp_factor).max(1e-4);
            let r_name = format!("R_H_{}_{}", spice_ident(&ic.id), spice_ident(&w.id));
            if n_from == "0" && n_to == "0" {
                out.push_str(&format!(
                    "* {} common GND return ({} -> {}, AWG{}, {:.4} Ohm)\n",
                    r_name, from_ep, to_ep, w.awg, r_ohm
                ));
            } else {
                out.push_str(&format!(
                    "{} {} {} {:.5} ; {} -> {} AWG{} ({})\n",
                    r_name, n_from, n_to, r_ohm, from_ep, to_ep, w.awg, w.color
                ));
            }
        }
    }

    out.push_str("\n.model NMOS_OC NMOS (VTO=2.0 KP=1.0)\n");
    out.push_str(".model PMOS_OC PMOS (VTO=-2.2 KP=0.65)\n");
    out.push_str(".model NPN_OC NPN (BF=150)\n");
    out.push_str(".model D_OC D (IS=1e-12 N=1.7 RS=0.25)\n");
    out.push_str(".model LED_OC D (IS=1e-18 N=2.6 RS=2.0)\n");
    out.push_str(".op\n.tran 1m 100m\n.end\n");
    out
}

/// Compiles a `SystemManifest` and exports its complete hierarchical multi-board SPICE `.cir` netlist.
pub fn export_system_spice_netlist(
    manifest: &crate::system::SystemManifest,
) -> Result<String, String> {
    let boards = crate::system::compile_system_boards(manifest)?;
    Ok(export_compiled_system_spice_netlist(manifest, &boards))
}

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
        let fp_str = format!("{:?}", comp.footprint);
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

/// Exports the circuit as a standard SPICE `.cir` netlist compatible with ngspice / LTspice.
pub fn export_spice_netlist(circuit: &Circuit) -> String {
    let mut out = format!(
        "* OpenCircuit SPICE Netlist — {}\n* Board: {:.1}mm x {:.1}mm ({} layers)\n\n",
        circuit.name, circuit.board.width_mm, circuit.board.height_mm, circuit.board.layer_count
    );

    let net_or_gnd = |comp: &Component, pin: &str| -> String {
        match comp.pin_net(pin) {
            Some(n) if n.eq_ignore_ascii_case("GND") || n == "0" || n.eq_ignore_ascii_case("VSS") => {
                "0".to_string()
            }
            Some(n) => n.to_string(),
            None => format!("NC_{}_{}", comp.id, pin),
        }
    };

    let mut spice_names: BTreeSet<_> = circuit
        .components
        .iter()
        .filter(|comp| comp.kind != ComponentKind::Clock)
        .map(|comp| comp.id.to_ascii_uppercase())
        .collect();
    for comp in &circuit.components {
        let line = match comp.kind {
            ComponentKind::Resistor => format!(
                "{} {} {} {:e}",
                comp.id,
                net_or_gnd(comp, "1"),
                net_or_gnd(comp, "2"),
                comp.params.primary_value
            ),
            ComponentKind::Capacitor => format!(
                "{} {} {} {:e}",
                comp.id,
                net_or_gnd(comp, "+"),
                net_or_gnd(comp, "-"),
                comp.params.primary_value
            ),
            ComponentKind::Inductor => format!(
                "{} {} {} {:e}",
                comp.id,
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
                    comp.id.as_str()
                };
                let np = net_or_gnd(comp, "+");
                let nn = net_or_gnd(comp, "-");
                match comp.params.waveform {
                    WaveformKind::Sine => format!(
                        "{} {} {} SIN({} {} {})",
                        name, np, nn, comp.params.offset_value, comp.params.primary_value, comp.params.secondary_value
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
                    _ => format!(
                        "{} {} {} DC {}",
                        name, np, nn, comp.params.primary_value
                    ),
                }
            }
            ComponentKind::CurrentSource => format!(
                "{} {} {} DC {}",
                comp.id,
                net_or_gnd(comp, "+"),
                net_or_gnd(comp, "-"),
                comp.params.primary_value
            ),
            ComponentKind::Diode => format!(
                "{} {} {} DMOD_{}",
                comp.id,
                net_or_gnd(comp, "A"),
                net_or_gnd(comp, "K"),
                comp.id
            ),
            ComponentKind::Led => format!(
                "D_{} {} {} LED_VF{:.1}",
                comp.id,
                net_or_gnd(comp, "A"),
                net_or_gnd(comp, "K"),
                comp.params.primary_value
            ),
            ComponentKind::MosfetN => format!(
                "M_{} {} {} {} {} NMOS_OC",
                comp.id,
                net_or_gnd(comp, "D"),
                net_or_gnd(comp, "G"),
                net_or_gnd(comp, "S"),
                net_or_gnd(comp, "S")
            ),
            ComponentKind::MosfetP => format!(
                "M_{} {} {} {} {} PMOS_OC",
                comp.id,
                net_or_gnd(comp, "D"),
                net_or_gnd(comp, "G"),
                net_or_gnd(comp, "S"),
                net_or_gnd(comp, "S")
            ),
            ComponentKind::BjtNpn => format!(
                "{} {} {} {} NPN_OC",
                comp.id,
                net_or_gnd(comp, "C"),
                net_or_gnd(comp, "B"),
                net_or_gnd(comp, "E")
            ),
            ComponentKind::OpAmp => format!(
                "X_{} {} {} {} LM358_OC",
                comp.id,
                net_or_gnd(comp, "IN+"),
                net_or_gnd(comp, "IN-"),
                net_or_gnd(comp, "OUT")
            ),
            _ => format!("* {} ({:?})", comp.id, comp.kind),
        };
        out.push_str(&line);
        out.push('\n');
    }

    out.push_str("\n.model NMOS_OC NMOS (VTO=2.0 KP=1.0)\n");
    out.push_str(".model PMOS_OC PMOS (VTO=-2.2 KP=0.65)\n");
    out.push_str(".model NPN_OC NPN (BF=150)\n");
    out.push_str(".tran 1m 200m\n.end\n");
    out
}

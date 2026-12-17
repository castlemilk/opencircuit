use crate::library::format_si;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BomSummary {
    pub circuit_name: String,
    pub total_components: usize,
    pub unique_lines: usize,
    pub estimated_bom_cost_usd: f64,
    pub lines: Vec<BomLine>,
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
pub fn generate_bom(circuit: &Circuit) -> BomSummary {
    let mut grouped: BTreeMap<(String, String, String), BomLine> = BTreeMap::new();

    for comp in &circuit.components {
        let val_str = if comp.kind.primary_unit().is_empty() {
            comp.label.clone()
        } else {
            format_si(comp.params.primary_value, comp.kind.primary_unit())
        };
        let fp_str = format!("{:?}", comp.footprint);
        let key = (comp.part_number.clone(), val_str.clone(), fp_str.clone());
        let unit = estimated_unit_cost(comp.kind, comp.footprint);

        let entry = grouped.entry(key).or_insert_with(|| BomLine {
            part_number: comp.part_number.clone(),
            kind: comp.kind.display_name().to_string(),
            value: val_str,
            footprint: fp_str,
            quantity: 0,
            designators: Vec::new(),
            unit_cost_usd: unit,
            extended_cost_usd: 0.0,
        });
        entry.quantity += 1;
        entry.designators.push(comp.id.clone());
        entry.extended_cost_usd = entry.quantity as f64 * entry.unit_cost_usd;
    }

    let lines: Vec<BomLine> = grouped.into_values().collect();
    let estimated_bom_cost_usd = lines.iter().map(|l| l.extended_cost_usd).sum();

    BomSummary {
        circuit_name: circuit.name.clone(),
        total_components: circuit.components.len(),
        unique_lines: lines.len(),
        estimated_bom_cost_usd,
        lines,
    }
}

/// Exports the circuit's Bill of Materials as standard RFC-4180 CSV.
pub fn export_bom_csv(circuit: &Circuit) -> String {
    let bom = generate_bom(circuit);
    let mut out = String::from("Qty,Designators,PartNumber,Type,Value,Footprint,UnitUSD,ExtUSD\n");
    for line in bom.lines {
        out.push_str(&format!(
            "{},\"{}\",\"{}\",\"{}\",\"{}\",\"{}\",{:.2},{:.2}\n",
            line.quantity,
            line.designators.join(" "),
            line.part_number,
            line.kind,
            line.value,
            line.footprint,
            line.unit_cost_usd,
            line.extended_cost_usd,
        ));
    }
    out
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
                let np = net_or_gnd(comp, "+");
                let nn = net_or_gnd(comp, "-");
                match comp.params.waveform {
                    WaveformKind::Sine => format!(
                        "{} {} {} SIN({} {} {})",
                        comp.id, np, nn, comp.params.offset_value, comp.params.primary_value, comp.params.secondary_value
                    ),
                    WaveformKind::Pwm | WaveformKind::Square | WaveformKind::Pulse => {
                        let period = 1.0 / comp.params.secondary_value.max(1.0);
                        let pw = period * comp.params.duty_cycle.clamp(0.05, 0.95);
                        format!(
                            "{} {} {} PULSE({} {} 0 1u 1u {:e} {:e})",
                            comp.id,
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
                        comp.id, np, nn, comp.params.primary_value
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

//! Hierarchical Reusable Sub-Circuit Blocks (Multi-Sheet Schematic Instancing).
//! Allows stamping parameterized, port-bound reusable circuit sheets (RC Low-Pass Filter,
//! Status LED Driver, Low-Side MOSFET Switch, LM358 Buffer Stage, Power Decoupling Bank)
//! cleanly onto an active circuit with scoped refdes/net prefixes and automatic PCB layout.

use crate::autorouter::autoroute_board;
use crate::library::make_component;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubCircuitBlockMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub ports: Vec<&'static str>,
    pub component_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstantiateBlockReport {
    pub block_id: String,
    pub instance_prefix: String,
    pub added_components: Vec<String>,
    pub internal_nets: Vec<String>,
}

pub fn list_subcircuit_blocks() -> Vec<SubCircuitBlockMeta> {
    vec![
        SubCircuitBlockMeta {
            id: "rc_lowpass",
            name: "1st-Order RC Low-Pass Filter",
            description: "1kΩ + 10µF analog smoothing filter block (fc ≈ 15.9Hz).",
            ports: vec!["IN", "OUT", "GND"],
            component_count: 2,
        },
        SubCircuitBlockMeta {
            id: "led_indicator",
            name: "Status LED Indicator Block",
            description: "330Ω current-limiting resistor + emerald status LED indicator.",
            ports: vec!["SIG", "GND"],
            component_count: 2,
        },
        SubCircuitBlockMeta {
            id: "mosfet_switch",
            name: "Low-Side MOSFET Power Switch",
            description: "10kΩ gate pulldown + 100Ω gate resistor + IRLZ44N power switch.",
            ports: vec!["GATE", "LOAD", "GND"],
            component_count: 3,
        },
        SubCircuitBlockMeta {
            id: "opamp_buffer",
            name: "LM358 Non-Inverting Gain Block (2×)",
            description: "Unity/2× LM358 active conditioning stage with 10kΩ feedback divider.",
            ports: vec!["IN", "OUT", "GND"],
            component_count: 3,
        },
        SubCircuitBlockMeta {
            id: "decoupling_bank",
            name: "Power Rail Decoupling Bank",
            description: "100µF electrolytic bulk + 100nF ceramic bypass capacitor pair.",
            ports: vec!["VCC", "GND"],
            component_count: 2,
        },
    ]
}

fn next_block_prefix(circuit: &Circuit, base: &str) -> String {
    let mut n = 1usize;
    loop {
        let p = format!("{base}{n}");
        let clash = circuit
            .components
            .iter()
            .any(|c| c.id.starts_with(&format!("{p}_")));
        if !clash {
            return p;
        }
        n += 1;
    }
}

/// Instantiates a reusable hierarchical sub-circuit sheet onto `circuit` with scoped designators,
/// external port net bindings, automatic non-overlapping placement, and octilinear autorouting.
pub fn instantiate_subcircuit_block(
    circuit: &mut Circuit,
    block_id: &str,
    port_bindings: &BTreeMap<String, String>,
) -> Result<InstantiateBlockReport, String> {
    let prefix = match block_id {
        "rc_lowpass" => next_block_prefix(circuit, "LPF"),
        "led_indicator" => next_block_prefix(circuit, "IND"),
        "mosfet_switch" => next_block_prefix(circuit, "SWM"),
        "opamp_buffer" => next_block_prefix(circuit, "AMP"),
        "decoupling_bank" => next_block_prefix(circuit, "DEC"),
        _ => return Err(format!("Unknown hierarchical block '{block_id}'")),
    };

    // Pick a clean anchor offset inside the board footprint
    let slot = (circuit.components.len() % 6) as f64;
    let ox = -22.0 + (slot % 3.0) * 20.0;
    let oy = -14.0 + (slot / 3.0).floor() * 24.0;

    let bind = |port: &str, fallback: &str| -> String {
        port_bindings
            .get(port)
            .filter(|s| !s.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| fallback.to_string())
    };

    let mut added_comps: Vec<Component> = Vec::new();
    let mut internal_nets: Vec<String> = Vec::new();

    match block_id {
        "rc_lowpass" => {
            let n_in = bind("IN", "GATE");
            let n_out = bind("OUT", &format!("{prefix}_OUT"));
            let n_gnd = bind("GND", "GND");
            let mut r = make_component(&format!("{prefix}_R1"), ComponentKind::Resistor, Vec2::new(ox, oy));
            r.label = "1kΩ".into();
            r.params.primary_value = 1000.0;
            r.pins[0].net_name = n_in;
            r.pins[1].net_name = n_out.clone();

            let mut c = make_component(&format!("{prefix}_C1"), ComponentKind::Capacitor, Vec2::new(ox + 10.0, oy));
            c.label = "10µF".into();
            c.params.primary_value = 10e-6;
            c.pins[0].net_name = n_out.clone();
            c.pins[1].net_name = n_gnd;
            internal_nets.push(n_out);
            added_comps.extend([r, c]);
        }
        "led_indicator" => {
            let n_sig = bind("SIG", "VCC_12V");
            let n_gnd = bind("GND", "GND");
            let n_mid = format!("{prefix}_ANODE");
            let mut r = make_component(&format!("{prefix}_R1"), ComponentKind::Resistor, Vec2::new(ox, oy));
            r.label = "330Ω".into();
            r.params.primary_value = 330.0;
            r.pins[0].net_name = n_sig;
            r.pins[1].net_name = n_mid.clone();

            let mut led = make_component(&format!("{prefix}_LED"), ComponentKind::Led, Vec2::new(ox + 10.0, oy));
            led.label = "STATUS".into();
            led.params.primary_value = 2.1;
            led.params.emission_color = ColorRgba::rgb(0.18, 0.96, 0.45);
            led.pins[0].net_name = n_mid.clone();
            led.pins[1].net_name = n_gnd;
            internal_nets.push(n_mid);
            added_comps.extend([r, led]);
        }
        "mosfet_switch" => {
            let n_gate = bind("GATE", "GATE");
            let n_load = bind("LOAD", &format!("{prefix}_DRAIN"));
            let n_gnd = bind("GND", "GND");
            let n_gint = format!("{prefix}_GINT");

            let mut rg = make_component(&format!("{prefix}_RG"), ComponentKind::Resistor, Vec2::new(ox - 8.0, oy));
            rg.label = "100Ω".into();
            rg.params.primary_value = 100.0;
            rg.pins[0].net_name = n_gate;
            rg.pins[1].net_name = n_gint.clone();

            let mut rpd = make_component(&format!("{prefix}_RPD"), ComponentKind::Resistor, Vec2::new(ox - 8.0, oy + 7.0));
            rpd.label = "10kΩ".into();
            rpd.params.primary_value = 10_000.0;
            rpd.pins[0].net_name = n_gint.clone();
            rpd.pins[1].net_name = n_gnd.clone();

            let mut q = make_component(&format!("{prefix}_Q1"), ComponentKind::MosfetN, Vec2::new(ox + 6.0, oy + 3.0));
            q.label = "IRLZ44N".into();
            q.pins[0].net_name = n_gint.clone();
            q.pins[1].net_name = n_load;
            q.pins[2].net_name = n_gnd;
            internal_nets.push(n_gint);
            added_comps.extend([rg, rpd, q]);
        }
        "opamp_buffer" => {
            let n_in = bind("IN", "GATE");
            let n_out = bind("OUT", &format!("{prefix}_OUT"));
            let n_gnd = bind("GND", "GND");
            let n_fb = format!("{prefix}_FB");

            let mut u = make_component(&format!("{prefix}_U1"), ComponentKind::OpAmp, Vec2::new(ox, oy));
            u.label = "LM358".into();
            u.pins[0].net_name = n_in;
            u.pins[1].net_name = n_fb.clone();
            u.pins[2].net_name = n_out.clone();

            let mut rf = make_component(&format!("{prefix}_RF"), ComponentKind::Resistor, Vec2::new(ox + 10.0, oy - 5.0));
            rf.label = "10kΩ".into();
            rf.params.primary_value = 10_000.0;
            rf.pins[0].net_name = n_out.clone();
            rf.pins[1].net_name = n_fb.clone();

            let mut rg = make_component(&format!("{prefix}_RG"), ComponentKind::Resistor, Vec2::new(ox + 10.0, oy + 5.0));
            rg.label = "10kΩ".into();
            rg.params.primary_value = 10_000.0;
            rg.pins[0].net_name = n_fb.clone();
            rg.pins[1].net_name = n_gnd;
            internal_nets.extend([n_fb, n_out]);
            added_comps.extend([u, rf, rg]);
        }
        "decoupling_bank" => {
            let n_vcc = bind("VCC", "VCC_12V");
            let n_gnd = bind("GND", "GND");
            let mut c1 = make_component(&format!("{prefix}_CBULK"), ComponentKind::Capacitor, Vec2::new(ox, oy));
            c1.label = "100µF".into();
            c1.footprint = PackageFootprint::ElectrolyticRadial;
            c1.params.primary_value = 100e-6;
            c1.pins[0].net_name = n_vcc.clone();
            c1.pins[1].net_name = n_gnd.clone();

            let mut c2 = make_component(&format!("{prefix}_CHF"), ComponentKind::Capacitor, Vec2::new(ox + 10.0, oy));
            c2.label = "100nF".into();
            c2.footprint = PackageFootprint::Smd0603;
            c2.params.primary_value = 100e-9;
            c2.pins[0].net_name = n_vcc;
            c2.pins[1].net_name = n_gnd;
            added_comps.extend([c1, c2]);
        }
        _ => unreachable!(),
    }

    let added_ids: Vec<String> = added_comps.iter().map(|c| c.id.clone()).collect();
    circuit.components.extend(added_comps);
    circuit.rebuild_nets_from_pins();
    autoroute_board(circuit);

    Ok(InstantiateBlockReport {
        block_id: block_id.to_string(),
        instance_prefix: prefix,
        added_components: added_ids,
        internal_nets,
    })
}

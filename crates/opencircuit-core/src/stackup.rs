//! PCB Multi-Layer Stackup Model + IPC-2221 Ampacity & Microstrip Signal Integrity Analyzer.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StackupLayer {
    pub index: u32,
    pub name: String,
    pub role: String,
    pub material: String,
    pub thickness_mm: f64,
    pub copper_oz: f64,
    pub epsilon_r: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetIntegrityReport {
    pub net_name: String,
    pub pin_count: usize,
    pub trace_segments: usize,
    pub total_length_mm: f64,
    pub min_width_mm: f64,
    pub dc_resistance_ohms: f64,
    pub live_voltage_v: f64,
    pub peak_current_a: f64,
    pub ir_drop_mv: f64,
    pub microstrip_z0_ohms: f64,
    pub prop_delay_ps: f64,
    pub ipc2221_ampacity_a: f64,
    pub ampacity_ok: bool,
    pub layer_summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StackupAnalysis {
    pub layer_count: u32,
    pub total_thickness_mm: f64,
    pub dielectric_h_mm: f64,
    pub epsilon_r: f64,
    pub copper_oz: f64,
    pub layers: Vec<StackupLayer>,
    pub nets: Vec<NetIntegrityReport>,
    pub undersized_net_count: usize,
    pub total_copper_mm: f64,
}

/// Computes standard 2-layer or 4-layer FR4 stackup matching the board configuration.
pub fn build_default_stackup(board: &BoardConfig) -> Vec<StackupLayer> {
    if board.layer_count >= 4 {
        vec![
            StackupLayer {
                index: 1,
                name: "L1 · Top Signal".into(),
                role: "Signal".into(),
                material: "ED Copper (1oz)".into(),
                thickness_mm: 0.035,
                copper_oz: 1.0,
                epsilon_r: 1.0,
            },
            StackupLayer {
                index: 2,
                name: "Prepreg 2116".into(),
                role: "Dielectric".into(),
                material: "FR4 Tg170".into(),
                thickness_mm: 0.200,
                copper_oz: 0.0,
                epsilon_r: 4.2,
            },
            StackupLayer {
                index: 3,
                name: "L2 · Inner GND".into(),
                role: "Plane".into(),
                material: "ED Copper (1oz)".into(),
                thickness_mm: 0.035,
                copper_oz: 1.0,
                epsilon_r: 1.0,
            },
            StackupLayer {
                index: 4,
                name: "Core FR4".into(),
                role: "Dielectric".into(),
                material: "FR4 Core".into(),
                thickness_mm: (board.thickness_mm - 0.54).max(0.60),
                copper_oz: 0.0,
                epsilon_r: 4.3,
            },
            StackupLayer {
                index: 5,
                name: "L3 · Inner PWR".into(),
                role: "Plane".into(),
                material: "ED Copper (1oz)".into(),
                thickness_mm: 0.035,
                copper_oz: 1.0,
                epsilon_r: 1.0,
            },
            StackupLayer {
                index: 6,
                name: "Prepreg 2116".into(),
                role: "Dielectric".into(),
                material: "FR4 Tg170".into(),
                thickness_mm: 0.200,
                copper_oz: 0.0,
                epsilon_r: 4.2,
            },
            StackupLayer {
                index: 7,
                name: "L4 · Bottom Signal".into(),
                role: "Signal".into(),
                material: "ED Copper (1oz)".into(),
                thickness_mm: 0.035,
                copper_oz: 1.0,
                epsilon_r: 1.0,
            },
        ]
    } else {
        vec![
            StackupLayer {
                index: 1,
                name: "L1 · Top Copper".into(),
                role: "Signal".into(),
                material: "ED Copper (1oz)".into(),
                thickness_mm: 0.035,
                copper_oz: 1.0,
                epsilon_r: 1.0,
            },
            StackupLayer {
                index: 2,
                name: "Core FR4".into(),
                role: "Dielectric".into(),
                material: "FR4 Standard".into(),
                thickness_mm: (board.thickness_mm - 0.07).max(0.80),
                copper_oz: 0.0,
                epsilon_r: 4.4,
            },
            StackupLayer {
                index: 3,
                name: "L2 · Bottom Copper".into(),
                role: "Signal".into(),
                material: "ED Copper (1oz)".into(),
                thickness_mm: 0.035,
                copper_oz: 1.0,
                epsilon_r: 1.0,
            },
        ]
    }
}

/// Hammerstad-Jensen analytical microstrip characteristic impedance Z0 (ohms) and effective Er.
pub fn microstrip_impedance(width_mm: f64, height_mm: f64, copper_t_mm: f64, er: f64) -> (f64, f64) {
    let w = width_mm.max(0.08);
    let h = height_mm.max(0.05);
    let t = copper_t_mm.max(0.017);
    // Effective width accounting for finite copper thickness t
    let u_raw = w / h;
    let w_eff = w + (t / std::f64::consts::PI) * (1.0 + (2.0 * h / t).ln());
    let u = (w_eff / h).max(0.05);
    let e_eff = if u_raw < 1.0 {
        0.5 * (er + 1.0) + 0.5 * (er - 1.0) * (1.0 / (1.0 + 12.0 / u_raw).sqrt() + 0.04 * (1.0 - u_raw).powi(2))
    } else {
        0.5 * (er + 1.0) + 0.5 * (er - 1.0) / (1.0 + 12.0 / u_raw).sqrt()
    };
    let z0 = if u < 1.0 {
        (60.0 / e_eff.sqrt()) * (8.0 / u + 0.25 * u).ln()
    } else {
        (120.0 * std::f64::consts::PI / e_eff.sqrt()) / (u + 1.393 + 0.667 * (u + 1.444).ln())
    };
    (z0.clamp(12.0, 180.0), e_eff)
}

/// IPC-2221 external copper trace ampacity (A) for a given temperature rise delta_t_c (default 10°C).
pub fn ipc2221_ampacity(width_mm: f64, copper_t_mm: f64, delta_t_c: f64) -> f64 {
    let area_mm2 = (width_mm.max(0.05)) * (copper_t_mm.max(0.017));
    // 1 mm^2 = 1550.0031 mil^2
    let area_mil2 = area_mm2 * 1550.0031;
    0.048 * delta_t_c.max(1.0).powf(0.44) * area_mil2.powf(0.725)
}

/// Runs full net-by-net Signal Integrity, DC IR drop, Microstrip Z0, and IPC-2221 Ampacity analysis.
pub fn analyze_stackup_and_nets(
    circuit: &Circuit,
    sim_frame: Option<&SimulationFrame>,
) -> StackupAnalysis {
    let layers = build_default_stackup(&circuit.board);
    let copper_t_mm = 0.035; // 1oz copper
    let dielectric_h_mm = if circuit.board.layer_count >= 4 {
        0.200
    } else {
        (circuit.board.thickness_mm - 0.07).max(0.80)
    };
    let er = 4.2;

    let mut flow_map: HashMap<&str, (f64, f64)> = HashMap::new();
    if let Some(frame) = sim_frame {
        for tf in &frame.trace_flows {
            flow_map.insert(tf.net_name.as_str(), (tf.current_a.abs(), tf.voltage_v));
        }
        for (net_name, &v) in &frame.node_voltages_v {
            flow_map
                .entry(net_name.as_str())
                .and_modify(|e| e.1 = v)
                .or_insert((0.0, v));
        }
    }

    let mut pin_counts: HashMap<&str, usize> = HashMap::new();
    for comp in &circuit.components {
        for pin in &comp.pins {
            if !pin.net_name.is_empty() {
                *pin_counts.entry(pin.net_name.as_str()).or_insert(0) += 1;
            }
        }
    }

    let mut total_copper_mm = 0.0;
    let mut nets = Vec::with_capacity(circuit.nets.len());
    let mut undersized = 0usize;

    // Copper resistivity at 25°C = 1.724e-8 ohm*m = 1.724e-5 ohm*mm
    const RHO_CU_OHM_MM: f64 = 1.724e-5;
    // Speed of light = 299.792458 mm/ns = 0.299792458 mm/ps
    const C_MM_PER_PS: f64 = 0.299_792_458;

    for net in &circuit.nets {
        let mut len_mm = 0.0;
        let mut min_w = f64::INFINITY;
        let mut seg_count = 0usize;
        let mut has_top = false;
        let mut has_bot = false;

        for tr in &circuit.traces {
            if tr.net_name != net.name {
                continue;
            }
            if tr.layer == CopperLayer::Bottom {
                has_bot = true;
            } else {
                has_top = true;
            }
            min_w = min_w.min(tr.width_mm);
            for w in tr.points_mm.windows(2) {
                len_mm += w[0].dist(w[1]);
                seg_count += 1;
            }
        }

        if !min_w.is_finite() {
            min_w = 0.50;
        }
        total_copper_mm += len_mm;

        let (peak_i, live_v) = flow_map.get(net.name.as_str()).copied().unwrap_or((0.0, 0.0));
        let dc_r = if len_mm > 0.0 {
            RHO_CU_OHM_MM * len_mm / (min_w.max(0.1) * copper_t_mm)
        } else {
            0.0
        };
        let ir_drop_mv = peak_i * dc_r * 1000.0;
        let (z0, e_eff) = microstrip_impedance(min_w, dielectric_h_mm, copper_t_mm, er);
        let prop_delay_ps = len_mm * e_eff.sqrt() / C_MM_PER_PS;
        let ampacity = ipc2221_ampacity(min_w, copper_t_mm, 10.0);
        let ampacity_ok = peak_i <= ampacity;
        if !ampacity_ok {
            undersized += 1;
        }

        let layer_summary = match (has_top, has_bot) {
            (true, true) => "L1+L4".to_string(),
            (true, false) => "L1 Top".to_string(),
            (false, true) => "L4 Bot".to_string(),
            (false, false) => "Unrouted".to_string(),
        };

        nets.push(NetIntegrityReport {
            net_name: net.name.clone(),
            pin_count: *pin_counts.get(net.name.as_str()).unwrap_or(&0),
            trace_segments: seg_count,
            total_length_mm: len_mm,
            min_width_mm: min_w,
            dc_resistance_ohms: dc_r,
            live_voltage_v: live_v,
            peak_current_a: peak_i,
            ir_drop_mv,
            microstrip_z0_ohms: z0,
            prop_delay_ps,
            ipc2221_ampacity_a: ampacity,
            ampacity_ok,
            layer_summary,
        });
    }

    nets.sort_by(|a, b| {
        b.peak_current_a
            .total_cmp(&a.peak_current_a)
            .then_with(|| a.net_name.cmp(&b.net_name))
    });

    StackupAnalysis {
        layer_count: circuit.board.layer_count,
        total_thickness_mm: circuit.board.thickness_mm,
        dielectric_h_mm,
        epsilon_r: er,
        copper_oz: 1.0,
        layers,
        nets,
        undersized_net_count: undersized,
        total_copper_mm,
    }
}

/// Interactive Altium-grade IPC-2141 / Wadell Controlled Impedance & IPC-2221 Ampacity Calculator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpedanceCalcInput {
    /// "microstrip" or "stripline"
    #[serde(default = "default_topology")]
    pub topology: String,
    pub width_mm: f64,
    pub spacing_mm: f64,
    pub dielectric_h_mm: f64,
    pub copper_oz: f64,
    pub epsilon_r: f64,
}

fn default_topology() -> String {
    "microstrip".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpedanceCalcResult {
    pub topology: String,
    pub width_mm: f64,
    pub spacing_mm: f64,
    pub dielectric_h_mm: f64,
    pub copper_t_mm: f64,
    pub epsilon_r: f64,
    pub z0_ohms: f64,
    pub z_diff_ohms: f64,
    pub epsilon_eff: f64,
    pub prop_delay_ps_per_mm: f64,
    pub dc_ohm_per_meter: f64,
    pub ampacity_10c_a: f64,
    pub ampacity_20c_a: f64,
    pub width_for_50ohm_mm: f64,
}

pub fn calculate_ipc2141_impedance(inp: &ImpedanceCalcInput) -> ImpedanceCalcResult {
    let w = inp.width_mm.clamp(0.05, 10.0);
    let s = inp.spacing_mm.clamp(0.05, 10.0);
    let h = inp.dielectric_h_mm.clamp(0.04, 5.0);
    let oz = inp.copper_oz.clamp(0.25, 6.0);
    let t = oz * 0.035;
    let er = inp.epsilon_r.clamp(1.2, 12.0);
    let is_stripline = inp.topology.eq_ignore_ascii_case("stripline");

    let (z0, e_eff) = if is_stripline {
        // IPC-2141 symmetric stripline Z0 = (60 / sqrt(er)) * ln(4*(2h + t) / (0.67*pi*(0.8*w + t)))
        let b = (2.0 * h + t).max(0.1);
        let denom = (0.67 * std::f64::consts::PI * (0.8 * w + t)).max(1e-4);
        let z = (60.0 / er.sqrt()) * (4.0 * b / denom).max(1.05).ln();
        (z.clamp(12.0, 180.0), er)
    } else {
        microstrip_impedance(w, h, t, er)
    };

    // Coupled differential pair impedance Z_diff ≈ 2 * Z0 * (1 - 0.48 * exp(-0.96 * s / h))
    let coupling = if is_stripline {
        0.347 * (-2.9 * (s / (2.0 * h)).max(0.05)).exp()
    } else {
        0.48 * (-0.96 * (s / h).max(0.05)).exp()
    };
    let z_diff = (2.0 * z0 * (1.0 - coupling)).clamp(20.0, 260.0);

    // Binary search for 50 Ohm single-ended width on the same stackup
    let mut lo = 0.05f64;
    let mut hi = 6.0f64;
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        let z_mid = if is_stripline {
            let b = (2.0 * h + t).max(0.1);
            let denom = (0.67 * std::f64::consts::PI * (0.8 * mid + t)).max(1e-4);
            (60.0 / er.sqrt()) * (4.0 * b / denom).max(1.05).ln()
        } else {
            microstrip_impedance(mid, h, t, er).0
        };
        if z_mid > 50.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    let prop_delay_ps_per_mm = e_eff.sqrt() / 0.299_792_458;
    let dc_ohm_per_meter = (1.68e-5 * 1000.0) / (w * t).max(1e-6);
    let ampacity_10c_a = ipc2221_ampacity(w, t, 10.0) * if is_stripline { 0.52 } else { 1.0 };
    let ampacity_20c_a = ipc2221_ampacity(w, t, 20.0) * if is_stripline { 0.52 } else { 1.0 };

    ImpedanceCalcResult {
        topology: if is_stripline {
            "stripline".into()
        } else {
            "microstrip".into()
        },
        width_mm: w,
        spacing_mm: s,
        dielectric_h_mm: h,
        copper_t_mm: t,
        epsilon_r: er,
        z0_ohms: (z0 * 10.0).round() / 10.0,
        z_diff_ohms: (z_diff * 10.0).round() / 10.0,
        epsilon_eff: (e_eff * 100.0).round() / 100.0,
        prop_delay_ps_per_mm: (prop_delay_ps_per_mm * 100.0).round() / 100.0,
        dc_ohm_per_meter: (dc_ohm_per_meter * 100.0).round() / 100.0,
        ampacity_10c_a: (ampacity_10c_a * 100.0).round() / 100.0,
        ampacity_20c_a: (ampacity_20c_a * 100.0).round() / 100.0,
        width_for_50ohm_mm: (0.5 * (lo + hi) * 1000.0).round() / 1000.0,
    }
}

#[cfg(test)]
mod impedance_tests {
    use super::*;

    #[test]
    fn ipc2141_microstrip_and_stripline_produce_physical_impedance() {
        let ms = calculate_ipc2141_impedance(&ImpedanceCalcInput {
            topology: "microstrip".into(),
            width_mm: 0.35,
            spacing_mm: 0.20,
            dielectric_h_mm: 0.20,
            copper_oz: 1.0,
            epsilon_r: 4.2,
        });
        assert!(ms.z0_ohms > 35.0 && ms.z0_ohms < 75.0, "got z0={}", ms.z0_ohms);
        assert!(ms.z_diff_ohms > 60.0 && ms.z_diff_ohms < 140.0);
        assert!(ms.width_for_50ohm_mm > 0.15 && ms.width_for_50ohm_mm < 0.70);
        assert!(ms.prop_delay_ps_per_mm > 4.5 && ms.prop_delay_ps_per_mm < 7.5);

        let sl = calculate_ipc2141_impedance(&ImpedanceCalcInput {
            topology: "stripline".into(),
            width_mm: 0.20,
            spacing_mm: 0.20,
            dielectric_h_mm: 0.20,
            copper_oz: 1.0,
            epsilon_r: 4.2,
        });
        assert!(sl.z0_ohms > 25.0 && sl.z0_ohms < 90.0);
        assert!(sl.ampacity_10c_a < ms.ampacity_10c_a);
    }
}

use nalgebra::{Complex, DMatrix, DVector};
use opencircuit_core::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// Runs a small-signal AC frequency sweep (Bode magnitude in dB & phase in degrees)
/// across logarithmic decades from `ac_start_hz` to `ac_stop_hz`.
pub fn run_ac_sweep(circuit: &Circuit, config: &SimulationConfig) -> Vec<AcFrequencyPoint> {
    let mut c = circuit.clone();
    c.rebuild_nets_from_pins();

    let mut node_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut next_idx = 1usize;
    for net in &c.nets {
        if net.is_ground {
            continue;
        }
        node_index.insert(net.name.clone(), next_idx);
        next_idx += 1;
    }
    let n_nodes = next_idx - 1;
    if n_nodes == 0 {
        return Vec::new();
    }

    let vsrc_ids: Vec<String> = c
        .components
        .iter()
        .filter(|comp| matches!(comp.kind, ComponentKind::VoltageSource | ComponentKind::Clock))
        .map(|comp| comp.id.clone())
        .collect();
    let n_vsrc = vsrc_ids.len();
    let dim = n_nodes + n_vsrc;

    let f_start = config.ac_start_hz.max(1.0);
    let f_stop = config.ac_stop_hz.max(f_start * 10.0);
    let ppd = config.ac_points_per_decade.clamp(4, 60) as f64;
    let decades = (f_stop / f_start).log10();
    let total_pts = ((decades * ppd).ceil() as usize).clamp(8, 250);

    let net_node = |net_name: &str| -> usize {
        if net_name.is_empty() {
            return 0;
        }
        let upper = net_name.to_ascii_uppercase();
        if upper == "GND" || upper == "0" || upper == "VSS" {
            return 0;
        }
        *node_index.get(net_name).unwrap_or(&0)
    };

    let mut results = Vec::with_capacity(total_pts + 1);

    for step_i in 0..=total_pts {
        let frac = step_i as f64 / total_pts as f64;
        let freq = f_start * (f_stop / f_start).powf(frac);
        let omega = 2.0 * PI * freq;

        let mut y = DMatrix::<Complex<f64>>::zeros(dim, dim);
        let mut rhs = DVector::<Complex<f64>>::zeros(dim);

        for i in 0..n_nodes {
            y[(i, i)] += Complex::new(1e-10, 0.0);
        }

        for comp in &c.components {
            let pnode = |pin: &str| -> usize {
                comp.pin_net(pin).map(&net_node).unwrap_or(0)
            };

            match comp.kind {
                ComponentKind::Resistor => {
                    let r = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value.clamp(1e-3, 1e12)
                    } else {
                        1_000.0
                    };
                    let g = Complex::new(1.0 / r, 0.0);
                    stamp_c(&mut y, pnode("1"), pnode("2"), g);
                }
                ComponentKind::Capacitor => {
                    let c_val = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value.clamp(1e-12, 10.0)
                    } else {
                        1e-6
                    };
                    let esr = if comp.params.parasitics.esr_ohms.is_finite() {
                        comp.params.parasitics.esr_ohms.clamp(1e-3, 1e6)
                    } else {
                        1e-3
                    };
                    let z = Complex::new(esr, -1.0 / (omega * c_val));
                    stamp_c(&mut y, pnode("+"), pnode("-"), Complex::new(1.0, 0.0) / z);
                }
                ComponentKind::Inductor => {
                    let l_val = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value.clamp(1e-9, 1e3)
                    } else {
                        1e-3
                    };
                    let dcr = if comp.params.parasitics.esr_ohms.is_finite() {
                        comp.params.parasitics.esr_ohms.clamp(0.05, 1e6)
                    } else {
                        0.05
                    };
                    let z = Complex::new(dcr, omega * l_val);
                    stamp_c(&mut y, pnode("1"), pnode("2"), Complex::new(1.0, 0.0) / z);
                }
                ComponentKind::VoltageSource | ComponentKind::Clock => {
                    if let Some(pos) = vsrc_ids.iter().position(|id| id == &comp.id) {
                        let row = n_nodes + pos;
                        let np = pnode("+");
                        let nn = pnode("-");
                        if np == nn {
                            // Unwired or shorted voltage source: keep matrix non-singular with zero excitation
                            y[(row, row)] -= Complex::new(1.0, 0.0);
                            rhs[row] = Complex::new(0.0, 0.0);
                        } else {
                            if np > 0 {
                                y[(np - 1, row)] += Complex::new(1.0, 0.0);
                                y[(row, np - 1)] += Complex::new(1.0, 0.0);
                            }
                            if nn > 0 {
                                y[(nn - 1, row)] -= Complex::new(1.0, 0.0);
                                y[(row, nn - 1)] -= Complex::new(1.0, 0.0);
                            }
                            y[(row, row)] -= Complex::new(1e-3, 0.0);
                            // Excite the first AC/non-DC source (or V1 if all DC) with 1V AC stimulus
                            let is_ac = comp.params.waveform != WaveformKind::Dc || pos == 0;
                            rhs[row] = if is_ac {
                                Complex::new(1.0, 0.0)
                            } else {
                                Complex::new(0.0, 0.0)
                            };
                        }
                    }
                }
                ComponentKind::OpAmp => {
                    let np = pnode("IN+");
                    let nn = pnode("IN-");
                    let nout = pnode("OUT");
                    // Single-pole rolloff around 1 MHz GBW for realistic op-amp Bode response
                    let av_dc = comp.params.primary_value.clamp(100.0, 100_000.0);
                    let f_pole = 1_000_000.0 / av_dc;
                    let av = Complex::new(av_dc, 0.0) / Complex::new(1.0, freq / f_pole);
                    let g_out = Complex::new(1.0 / 25.0, 0.0);
                    stamp_c(&mut y, nout, 0, g_out);
                    if nout > 0 && np > 0 {
                        y[(nout - 1, np - 1)] -= g_out * av;
                    }
                    if nout > 0 && nn > 0 {
                        y[(nout - 1, nn - 1)] += g_out * av;
                    }
                }
                ComponentKind::Diode | ComponentKind::Led => {
                    // Small-signal dynamic resistance (~15 Ohm when forward biased)
                    stamp_c(&mut y, pnode("A"), pnode("K"), Complex::new(1.0 / 25.0, 0.0));
                }
                ComponentKind::Switch => {
                    let g = if comp.params.state_active {
                        1.0 / comp.params.primary_value.max(1e-3)
                    } else {
                        1e-9
                    };
                    stamp_c(&mut y, pnode("1"), pnode("2"), Complex::new(g, 0.0));
                }
                _ => {}
            }
        }

        if let Some(sol) = y.lu().solve(&rhs) {
            let mut magnitude_db = BTreeMap::new();
            let mut phase_deg = BTreeMap::new();
            for (name, &idx) in &node_index {
                let v = sol[idx - 1];
                if !v.re.is_finite() || !v.im.is_finite() {
                    magnitude_db.insert(name.clone(), -240.0);
                    phase_deg.insert(name.clone(), 0.0);
                } else {
                    let mag = v.norm().max(1e-12);
                    magnitude_db.insert(name.clone(), 20.0 * mag.log10());
                    phase_deg.insert(name.clone(), v.arg().to_degrees());
                }
            }
            results.push(AcFrequencyPoint {
                frequency_hz: freq,
                magnitude_db,
                phase_deg,
            });
        }
    }

    results
}

fn stamp_c(m: &mut DMatrix<Complex<f64>>, n1: usize, n2: usize, y: Complex<f64>) {
    if n1 > 0 {
        m[(n1 - 1, n1 - 1)] += y;
    }
    if n2 > 0 {
        m[(n2 - 1, n2 - 1)] += y;
    }
    if n1 > 0 && n2 > 0 {
        m[(n1 - 1, n2 - 1)] -= y;
        m[(n2 - 1, n1 - 1)] -= y;
    }
}

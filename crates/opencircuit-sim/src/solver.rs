use nalgebra::{DMatrix, DVector};
use opencircuit_core::*;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;

const GMIN: f64 = 1e-10;
const VT_25C: f64 = 0.02585;

/// Persistent per-component dynamic state across transient timesteps.
#[derive(Debug, Clone)]
struct DeviceMemory {
    cap_voltage: f64,
    ind_current: f64,
    temperature_c: f64,
    logic_high: bool,
}

impl DeviceMemory {
    fn new(ambient: f64) -> Self {
        Self {
            cap_voltage: 0.0,
            ind_current: 0.0,
            temperature_c: ambient,
            logic_high: false,
        }
    }
}

/// Real-time stateful mixed-signal + thermal MNA circuit simulator.
#[derive(Debug, Clone)]
pub struct LiveSimulator {
    circuit: Circuit,
    config: SimulationConfig,
    time_s: f64,
    node_index: BTreeMap<String, usize>, // non-ground nets -> 1..=num_nodes
    num_nodes: usize,
    vsrc_indices: HashMap<String, usize>, // component id -> extra MNA row offset
    memory: HashMap<String, DeviceMemory>,
    last_solution: Vec<f64>,
    last_frame: SimulationFrame,
}

impl LiveSimulator {
    pub fn new(circuit: Circuit, config: SimulationConfig) -> Self {
        let mut sim = Self {
            circuit,
            config,
            time_s: 0.0,
            node_index: BTreeMap::new(),
            num_nodes: 0,
            vsrc_indices: HashMap::new(),
            memory: HashMap::new(),
            last_solution: Vec::new(),
            last_frame: SimulationFrame::default(),
        };
        sim.rebuild_topology();
        sim
    }

    pub fn circuit(&self) -> &Circuit {
        &self.circuit
    }

    pub fn config(&self) -> &SimulationConfig {
        &self.config
    }

    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    pub fn last_frame(&self) -> &SimulationFrame {
        &self.last_frame
    }

    pub fn update_circuit(&mut self, circuit: Circuit) {
        let prev_mem = self.memory.clone();
        self.circuit = circuit;
        self.rebuild_topology();
        for (id, mem) in prev_mem {
            if let Some(slot) = self.memory.get_mut(&id) {
                *slot = mem;
            }
        }
    }

    pub fn reset(&mut self) {
        self.time_s = 0.0;
        let ambient = self.effective_ambient();
        for mem in self.memory.values_mut() {
            *mem = DeviceMemory::new(ambient);
        }
        self.last_solution.fill(0.0);
        self.last_frame = SimulationFrame::default();
    }

    fn effective_ambient(&self) -> f64 {
        if self.config.ambient_temp_c > -50.0 {
            self.config.ambient_temp_c
        } else {
            self.circuit.board.ambient_temp_c
        }
    }

    fn rebuild_topology(&mut self) {
        self.circuit.rebuild_nets_from_pins();
        self.node_index.clear();
        self.vsrc_indices.clear();

        let mut next_idx = 1usize;
        for net in &self.circuit.nets {
            if net.is_ground {
                continue;
            }
            self.node_index.insert(net.name.clone(), next_idx);
            next_idx += 1;
        }
        self.num_nodes = next_idx - 1;

        let mut vsrc_idx = 0usize;
        let ambient = self.effective_ambient();
        for comp in &self.circuit.components {
            self.memory
                .entry(comp.id.clone())
                .or_insert_with(|| DeviceMemory::new(ambient));
            if matches!(
                comp.kind,
                ComponentKind::VoltageSource | ComponentKind::Clock
            ) {
                self.vsrc_indices.insert(comp.id.clone(), vsrc_idx);
                vsrc_idx += 1;
            }
        }

        let total_vars = self.num_nodes + self.vsrc_indices.len();
        self.last_solution = vec![0.0; total_vars];
    }

    fn net_node(&self, net_name: &str) -> usize {
        if net_name.is_empty() {
            return 0;
        }
        let upper = net_name.to_ascii_uppercase();
        if upper == "GND" || upper == "0" || upper == "VSS" {
            return 0;
        }
        *self.node_index.get(net_name).unwrap_or(&0)
    }

    fn pin_node(&self, comp: &Component, pin_name: &str) -> usize {
        comp.pin_net(pin_name)
            .map(|n| self.net_node(n))
            .unwrap_or(0)
    }

    fn eval_source_voltage(comp: &Component, t: f64, is_dc_op: bool) -> f64 {
        let amp = comp.params.primary_value;
        let freq = comp.params.secondary_value.max(0.0);
        let offset = comp.params.offset_value;
        let duty = comp.params.duty_cycle.clamp(0.02, 0.98);

        if is_dc_op || freq <= 1e-9 || comp.params.waveform == WaveformKind::Dc {
            return match comp.params.waveform {
                WaveformKind::Dc => amp + offset,
                WaveformKind::Sine => offset,
                WaveformKind::Square | WaveformKind::Pwm | WaveformKind::Pulse => {
                    if comp.kind == ComponentKind::Clock {
                        amp + offset
                    } else {
                        offset + amp * duty
                    }
                }
                WaveformKind::Triangle => offset + amp * 0.5,
            };
        }

        let phase = (t * freq).fract();
        let phase = if phase < 0.0 { phase + 1.0 } else { phase };

        match comp.params.waveform {
            WaveformKind::Dc => amp + offset,
            WaveformKind::Sine => offset + amp * (2.0 * PI * freq * t).sin(),
            WaveformKind::Square => {
                // Smooth 1.5% edge ramp for physical realism & stability
                let edge = 0.015;
                let s = if phase < edge {
                    phase / edge
                } else if phase < 0.5 - edge {
                    1.0
                } else if phase < 0.5 {
                    (0.5 - phase) / edge
                } else {
                    0.0
                };
                offset + amp * s
            }
            WaveformKind::Pwm | WaveformKind::Pulse => {
                let edge = 0.02;
                let s = if phase < edge {
                    phase / edge
                } else if phase < duty {
                    1.0
                } else if phase < (duty + edge).min(1.0) {
                    1.0 - (phase - duty) / edge
                } else {
                    0.0
                };
                offset + amp * s
            }
            WaveformKind::Triangle => {
                let s = if phase < 0.5 {
                    phase * 2.0
                } else {
                    (1.0 - phase) * 2.0
                };
                offset + amp * s
            }
        }
    }

    /// Evaluates the DC operating point (steady state: caps open, inductors shorted to DCR),
    /// settling multi-stage combinational CMOS logic chains cleanly.
    pub fn solve_dc_operating_point(&mut self) -> SimulationFrame {
        let mut frame = self.solve_step_internal(0.0, true);
        let has_logic = self.circuit.components.iter().any(|c| {
            matches!(
                c.kind,
                ComponentKind::LogicAnd
                    | ComponentKind::LogicOr
                    | ComponentKind::LogicNot
                    | ComponentKind::LogicNand
                    | ComponentKind::LogicXor
            )
        });
        if has_logic {
            for _ in 0..3 {
                frame = self.solve_step_internal(0.0, true);
            }
        }
        frame
    }

    /// Advances the mixed-signal + thermal transient simulation by `dt` seconds.
    pub fn step(&mut self, dt: f64) -> SimulationFrame {
        let dt = dt.clamp(1e-7, 0.1);
        self.time_s += dt;
        self.solve_step_internal(dt, false)
    }

    fn solve_step_internal(&mut self, dt: f64, is_dc_op: bool) -> SimulationFrame {
        let n_nodes = self.num_nodes;
        let n_vsrc = self.vsrc_indices.len();
        let dim = n_nodes + n_vsrc;
        if dim == 0 {
            return SimulationFrame {
                time_s: self.time_s,
                converged: true,
                ..Default::default()
            };
        }

        let mut x = if self.last_solution.len() == dim {
            DVector::from_vec(self.last_solution.clone())
        } else {
            DVector::zeros(dim)
        };

        let max_iter = self.config.max_iterations.max(80).min(160);
        let ambient = self.effective_ambient();
        let mut converged = false;
        let mut iterations = 0u32;

        // Evaluate digital logic outputs once from previous node voltages (event-driven mixed-signal coupling)
        let prev_x = x.clone();
        let mut logic_outputs: HashMap<String, (bool, f64)> = HashMap::new();
        for comp in &self.circuit.components {
            if matches!(
                comp.kind,
                ComponentKind::LogicAnd
                    | ComponentKind::LogicOr
                    | ComponentKind::LogicNot
                    | ComponentKind::LogicNand
                    | ComponentKind::LogicXor
            ) {
                let vdd = if comp.params.primary_value > 0.5 {
                    comp.params.primary_value
                } else {
                    5.0
                };
                let thresh = if comp.params.secondary_value > 0.1 {
                    comp.params.secondary_value
                } else {
                    vdd * 0.5
                };
                let va = node_v(&prev_x, self.pin_node(comp, "A"));
                let vb = node_v(&prev_x, self.pin_node(comp, "B"));
                let a_hi = va >= thresh;
                let b_hi = vb >= thresh;
                let out_hi = match comp.kind {
                    ComponentKind::LogicAnd => a_hi && b_hi,
                    ComponentKind::LogicOr => a_hi || b_hi,
                    ComponentKind::LogicNot => !a_hi,
                    ComponentKind::LogicNand => !(a_hi && b_hi),
                    ComponentKind::LogicXor => a_hi ^ b_hi,
                    _ => false,
                };
                logic_outputs.insert(comp.id.clone(), (out_hi, if out_hi { vdd } else { 0.0 }));
            }
        }

        // Newton-Raphson nonlinear loop
        for iter in 0..max_iter {
            iterations = iter + 1;
            let mut a = DMatrix::<f64>::zeros(dim, dim);
            let mut rhs = DVector::<f64>::zeros(dim);

            // Gmin stabilization on all circuit voltage nodes
            for i in 0..n_nodes {
                a[(i, i)] += GMIN;
            }

            for comp in &self.circuit.components {
                let mem = self
                    .memory
                    .get(&comp.id)
                    .cloned()
                    .unwrap_or_else(|| DeviceMemory::new(ambient));

                match comp.kind {
                    ComponentKind::Resistor => {
                        let n1 = self.pin_node(comp, "1");
                        let n2 = self.pin_node(comp, "2");
                        let tempco = if self.config.include_parasitics {
                            comp.params.parasitics.tempco_ppm * 1e-6
                        } else {
                            0.0
                        };
                        let r_eff = (comp.params.primary_value
                            * (1.0 + tempco * (mem.temperature_c - 25.0)))
                            .max(1e-3);
                        stamp_conductance(&mut a, n1, n2, 1.0 / r_eff);
                    }
                    ComponentKind::Switch => {
                        let n1 = self.pin_node(comp, "1");
                        let n2 = self.pin_node(comp, "2");
                        let g = if comp.params.state_active {
                            1.0 / comp.params.primary_value.max(1e-3)
                        } else {
                            1e-9
                        };
                        stamp_conductance(&mut a, n1, n2, g);
                    }
                    ComponentKind::Capacitor => {
                        let np = self.pin_node(comp, "+");
                        let nn = self.pin_node(comp, "-");
                        let c_val = comp.params.primary_value.max(1e-12);
                        if is_dc_op {
                            // Tiny leakage conductance in DC operating point
                            stamp_conductance(&mut a, np, nn, 1e-9);
                        } else {
                            let esr = if self.config.include_parasitics {
                                comp.params.parasitics.esr_ohms.max(0.01)
                            } else {
                                0.01
                            };
                            // Backward Euler with series ESR:
                            // i = (v - v_cap_prev) / (esr + dt / C)
                            let r_eq = esr + dt / c_val;
                            let g_eq = 1.0 / r_eq;
                            let i_eq = g_eq * mem.cap_voltage;
                            stamp_conductance(&mut a, np, nn, g_eq);
                            stamp_current(&mut rhs, np, nn, -i_eq);
                        }
                    }
                    ComponentKind::Inductor => {
                        let n1 = self.pin_node(comp, "1");
                        let n2 = self.pin_node(comp, "2");
                        let l_val = comp.params.primary_value.max(1e-9);
                        let dcr = if self.config.include_parasitics {
                            comp.params.parasitics.esr_ohms.max(0.05)
                        } else {
                            0.05
                        };
                        if is_dc_op {
                            stamp_conductance(&mut a, n1, n2, 1.0 / dcr);
                        } else {
                            // Backward Euler: v = dcr*i + (L/dt)*(i - i_prev)
                            // => i = v / (dcr + L/dt) + ((L/dt)/(dcr + L/dt)) * i_prev
                            let z_eq = dcr + l_val / dt;
                            let g_eq = 1.0 / z_eq;
                            let i_eq = (l_val / dt) * g_eq * mem.ind_current;
                            stamp_conductance(&mut a, n1, n2, g_eq);
                            stamp_current(&mut rhs, n1, n2, i_eq);
                        }
                    }
                    ComponentKind::VoltageSource | ComponentKind::Clock => {
                        let np = self.pin_node(comp, "+");
                        let nn = self.pin_node(comp, "-");
                        let row = n_nodes + self.vsrc_indices[&comp.id];
                        let v_src = Self::eval_source_voltage(comp, self.time_s, is_dc_op);
                        if np > 0 {
                            a[(np - 1, row)] += 1.0;
                            a[(row, np - 1)] += 1.0;
                        }
                        if nn > 0 {
                            a[(nn - 1, row)] -= 1.0;
                            a[(row, nn - 1)] -= 1.0;
                        }
                        // Tiny internal resistance (1 mOhm) prevents singular loops with parallel sources
                        a[(row, row)] -= 1e-3;
                        rhs[row] = v_src;
                    }
                    ComponentKind::CurrentSource => {
                        let np = self.pin_node(comp, "+");
                        let nn = self.pin_node(comp, "-");
                        let i_src = Self::eval_source_voltage(comp, self.time_s, is_dc_op);
                        stamp_current(&mut rhs, np, nn, -i_src);
                    }
                    ComponentKind::Diode | ComponentKind::Led => {
                        let na = self.pin_node(comp, "A");
                        let nk = self.pin_node(comp, "K");
                        let vd = node_v(&x, na) - node_v(&x, nk);
                        let vf = comp.params.primary_value.clamp(0.25, 4.5);
                        let (i_d, g_d) = diode_iv(vd, vf, mem.temperature_c);
                        let i_eq = i_d - g_d * vd;
                        stamp_conductance(&mut a, na, nk, g_d);
                        stamp_current(&mut rhs, na, nk, i_eq);
                    }
                    ComponentKind::MosfetN => {
                        let ng = self.pin_node(comp, "G");
                        let nd = self.pin_node(comp, "D");
                        let ns = self.pin_node(comp, "S");
                        let vgs = node_v(&x, ng) - node_v(&x, ns);
                        let vds = node_v(&x, nd) - node_v(&x, ns);
                        let vth = comp.params.primary_value.clamp(0.4, 6.0);
                        let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                        let kn = comp.params.gain.clamp(0.05, 10.0);

                        let (ids, gm, gds) = mosfet_n_iv(vgs, vds, vth, kn, rds_on);
                        let i_eq = ids - gm * vgs - gds * vds;

                        // Gate leakage (10 MOhm)
                        stamp_conductance(&mut a, ng, ns, 1e-7);
                        // Drain-source output conductance gds
                        stamp_conductance(&mut a, nd, ns, gds);
                        // Transconductance gm: I_ds depends on V_g - V_s
                        stamp_vccs(&mut a, nd, ns, ng, ns, gm);
                        // Linearized offset current from D to S
                        stamp_current(&mut rhs, nd, ns, i_eq);
                    }
                    ComponentKind::MosfetP => {
                        let ng = self.pin_node(comp, "G");
                        let nd = self.pin_node(comp, "D");
                        let ns = self.pin_node(comp, "S");
                        let vsg = node_v(&x, ns) - node_v(&x, ng);
                        let vsd = node_v(&x, ns) - node_v(&x, nd);
                        let vth = comp.params.primary_value.clamp(0.4, 6.0);
                        let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                        let kp = comp.params.gain.clamp(0.05, 10.0);

                        let (isd, gm, gds) = mosfet_n_iv(vsg, vsd, vth, kp, rds_on);
                        let i_eq = isd - gm * vsg - gds * vsd;

                        stamp_conductance(&mut a, ng, ns, 1e-7);
                        stamp_conductance(&mut a, ns, nd, gds);
                        stamp_vccs(&mut a, ns, nd, ns, ng, gm);
                        stamp_current(&mut rhs, ns, nd, i_eq);
                    }
                    ComponentKind::BjtNpn => {
                        let nb = self.pin_node(comp, "B");
                        let nc = self.pin_node(comp, "C");
                        let ne = self.pin_node(comp, "E");
                        let vbe = node_v(&x, nb) - node_v(&x, ne);
                        let vce = node_v(&x, nc) - node_v(&x, ne);
                        let beta = comp.params.gain.clamp(10.0, 500.0);
                        let vbe_on = comp.params.secondary_value.clamp(0.5, 0.9);

                        let (ib, gbe) = diode_iv(vbe, vbe_on, mem.temperature_c);
                        let i_be_eq = ib - gbe * vbe;
                        stamp_conductance(&mut a, nb, ne, gbe);
                        stamp_current(&mut rhs, nb, ne, i_be_eq);

                        // Collector current modulated by smooth saturation tanh(vce / 0.2)
                        let sat = (vce / 0.2).tanh();
                        let dsat_dvce = (1.0 - sat * sat) / 0.2;
                        let ic = (beta * ib * sat).clamp(-5.0, 5.0);
                        let gm = (beta * gbe * sat).clamp(-100.0, 100.0);
                        let gce = (beta * ib * dsat_dvce).abs() + 1e-6;
                        let i_ce_eq = ic - gm * vbe - gce * vce;

                        stamp_conductance(&mut a, nc, ne, gce);
                        stamp_vccs(&mut a, nc, ne, nb, ne, gm);
                        stamp_current(&mut rhs, nc, ne, i_ce_eq);
                    }
                    ComponentKind::OpAmp => {
                        let np = self.pin_node(comp, "IN+");
                        let nn = self.pin_node(comp, "IN-");
                        let nout = self.pin_node(comp, "OUT");
                        let av = comp.params.primary_value.clamp(100.0, 100_000.0);
                        let v_hi = if comp.params.secondary_value > 1.0 {
                            comp.params.secondary_value
                        } else {
                            12.0
                        };
                        let v_lo = comp.params.offset_value;
                        let v_mid = 0.5 * (v_hi + v_lo);
                        let v_half = (0.5 * (v_hi - v_lo)).max(1.0);

                        let vdiff = node_v(&x, np) - node_v(&x, nn);
                        let arg = (av * vdiff / v_half).clamp(-20.0, 20.0);
                        let th = arg.tanh();
                        let v_target = v_mid + v_half * th;
                        let dv_dvdiff = av * (1.0 - th * th);

                        // High input impedance (10 MOhm)
                        stamp_conductance(&mut a, np, nn, 1e-7);
                        // Output Norton stage with R_out = 25 Ohm:
                        // I_out_to_gnd = g_out * (V_out - V_target)
                        // Linearized: g_out * V_out - g_out * dv * (V_p - V_n) = g_out * (v_target - dv * vdiff)
                        let g_out = 1.0 / 25.0;
                        stamp_conductance(&mut a, nout, 0, g_out);
                        stamp_vccs(&mut a, nout, 0, np, nn, -g_out * dv_dvdiff);
                        let rhs_i = g_out * (v_target - dv_dvdiff * vdiff);
                        stamp_current(&mut rhs, nout, 0, -rhs_i);
                    }
                    ComponentKind::LogicAnd
                    | ComponentKind::LogicOr
                    | ComponentKind::LogicNot
                    | ComponentKind::LogicNand
                    | ComponentKind::LogicXor => {
                        let na = self.pin_node(comp, "A");
                        let nb = self.pin_node(comp, "B");
                        let ny = self.pin_node(comp, "Y");
                        // CMOS high-Z inputs (1 MOhm to GND)
                        stamp_conductance(&mut a, na, 0, 1e-6);
                        if comp.kind != ComponentKind::LogicNot {
                            stamp_conductance(&mut a, nb, 0, 1e-6);
                        }
                        let (_, v_out) = logic_outputs
                            .get(&comp.id)
                            .copied()
                            .unwrap_or((false, 0.0));
                        // Output totem-pole stage with R_out = 35 Ohm
                        let g_out = 1.0 / 35.0;
                        stamp_conductance(&mut a, ny, 0, g_out);
                        stamp_current(&mut rhs, ny, 0, -g_out * v_out);
                    }
                    ComponentKind::Ground | ComponentKind::Probe => {}
                }
            }

            let Some(x_next) = a.lu().solve(&rhs) else {
                break;
            };

            // Uniform Newton step-scaling preserves exact Jacobian branch-voltage ratios
            // while preventing exponential diode/MOSFET overshoot, and snaps to full quadratic
            // Newton (scale = 1.0) once close to the solution!
            let mut max_v_delta = 0.0f64;
            let mut max_delta = 0.0f64;
            for i in 0..dim {
                let d = (x_next[i] - x[i]).abs();
                max_delta = max_delta.max(d);
                if i < n_nodes {
                    max_v_delta = max_v_delta.max(d);
                }
            }

            let step_cap = if iter < 25 { 2.5 } else { 1.2 };
            let mut scale = if max_v_delta > step_cap {
                step_cap / max_v_delta
            } else {
                1.0
            };
            if iter > 30 && max_v_delta > 0.05 {
                scale *= 0.65;
            }

            for i in 0..dim {
                x[i] += (x_next[i] - x[i]) * scale;
            }

            if max_delta < 1e-5 {
                converged = true;
                break;
            }
        }

        // Persist solution & update reactive memory (caps, inductors) and coupled thermal network
        self.last_solution = x.iter().copied().collect();

        let mut node_voltages_v = BTreeMap::new();
        node_voltages_v.insert("GND".into(), 0.0);
        for (name, &idx) in &self.node_index {
            node_voltages_v.insert(name.clone(), x[idx - 1]);
        }

        let mut component_states = BTreeMap::new();
        let mut net_currents: BTreeMap<String, f64> = BTreeMap::new();
        let mut total_power_w = 0.0;
        let mut peak_temp = ambient;

        for comp in &self.circuit.components {
            let mut mem = self
                .memory
                .get(&comp.id)
                .cloned()
                .unwrap_or_else(|| DeviceMemory::new(ambient));

            let (v_drop, current_a, power_w, luminance, logic_out) = match comp.kind {
                ComponentKind::Resistor => {
                    let v = node_v(&x, self.pin_node(comp, "1"))
                        - node_v(&x, self.pin_node(comp, "2"));
                    let tempco = if self.config.include_parasitics {
                        comp.params.parasitics.tempco_ppm * 1e-6
                    } else {
                        0.0
                    };
                    let r = (comp.params.primary_value
                        * (1.0 + tempco * (mem.temperature_c - 25.0)))
                        .max(1e-3);
                    let i = v / r;
                    (v, i, (v * i).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Switch => {
                    let v = node_v(&x, self.pin_node(comp, "1"))
                        - node_v(&x, self.pin_node(comp, "2"));
                    let g = if comp.params.state_active {
                        1.0 / comp.params.primary_value.max(1e-3)
                    } else {
                        1e-9
                    };
                    let i = v * g;
                    (v, i, (v * i).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Capacitor => {
                    let v = node_v(&x, self.pin_node(comp, "+"))
                        - node_v(&x, self.pin_node(comp, "-"));
                    let c_val = comp.params.primary_value.max(1e-12);
                    let i = if is_dc_op {
                        mem.cap_voltage = v;
                        0.0
                    } else {
                        let esr = if self.config.include_parasitics {
                            comp.params.parasitics.esr_ohms.max(0.01)
                        } else {
                            0.01
                        };
                        let i_cap = (v - mem.cap_voltage) / (esr + dt / c_val);
                        mem.cap_voltage += (dt / c_val) * i_cap;
                        i_cap
                    };
                    let p_esr = i * i * comp.params.parasitics.esr_ohms.max(0.01);
                    (v, i, p_esr, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Inductor => {
                    let v = node_v(&x, self.pin_node(comp, "1"))
                        - node_v(&x, self.pin_node(comp, "2"));
                    let l_val = comp.params.primary_value.max(1e-9);
                    let dcr = if self.config.include_parasitics {
                        comp.params.parasitics.esr_ohms.max(0.05)
                    } else {
                        0.05
                    };
                    let i = if is_dc_op {
                        let i_dc = v / dcr;
                        mem.ind_current = i_dc;
                        i_dc
                    } else {
                        let z_eq = dcr + l_val / dt;
                        let i_next = (v + (l_val / dt) * mem.ind_current) / z_eq;
                        mem.ind_current = i_next;
                        i_next
                    };
                    (v, i, i * i * dcr, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::VoltageSource | ComponentKind::Clock => {
                    let v = node_v(&x, self.pin_node(comp, "+"))
                        - node_v(&x, self.pin_node(comp, "-"));
                    let row = n_nodes + self.vsrc_indices[&comp.id];
                    let i = -x[row]; // Current delivered out of '+' terminal
                    let p_int = i * i * 0.02;
                    let logic = if comp.kind == ComponentKind::Clock {
                        if v >= comp.params.primary_value * 0.5 {
                            LogicLevel::High
                        } else {
                            LogicLevel::Low
                        }
                    } else {
                        LogicLevel::Undefined
                    };
                    (v, i, p_int, 0.0, logic)
                }
                ComponentKind::CurrentSource => {
                    let v = node_v(&x, self.pin_node(comp, "+"))
                        - node_v(&x, self.pin_node(comp, "-"));
                    let i = Self::eval_source_voltage(comp, self.time_s, is_dc_op);
                    (v, i, 0.0, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Diode | ComponentKind::Led => {
                    let vd = node_v(&x, self.pin_node(comp, "A"))
                        - node_v(&x, self.pin_node(comp, "K"));
                    let vf = comp.params.primary_value.clamp(0.25, 4.5);
                    let (i_d, _) = diode_iv(vd, vf, mem.temperature_c);
                    let lum = if comp.kind == ComponentKind::Led {
                        let i_nom = if comp.params.secondary_value > 1e-4 {
                            comp.params.secondary_value
                        } else {
                            0.02
                        };
                        (i_d.max(0.0) / i_nom).powf(0.75).clamp(0.0, 2.2)
                    } else {
                        0.0
                    };
                    (vd, i_d, (vd * i_d).abs(), lum, LogicLevel::Undefined)
                }
                ComponentKind::MosfetN => {
                    let vgs = node_v(&x, self.pin_node(comp, "G"))
                        - node_v(&x, self.pin_node(comp, "S"));
                    let vds = node_v(&x, self.pin_node(comp, "D"))
                        - node_v(&x, self.pin_node(comp, "S"));
                    let vth = comp.params.primary_value.clamp(0.4, 6.0);
                    let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                    let kn = comp.params.gain.clamp(0.05, 10.0);
                    let (ids, _, _) = mosfet_n_iv(vgs, vds, vth, kn, rds_on);
                    (vds, ids, (vds * ids).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::MosfetP => {
                    let vsg = node_v(&x, self.pin_node(comp, "S"))
                        - node_v(&x, self.pin_node(comp, "G"));
                    let vsd = node_v(&x, self.pin_node(comp, "S"))
                        - node_v(&x, self.pin_node(comp, "D"));
                    let vth = comp.params.primary_value.clamp(0.4, 6.0);
                    let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                    let kp = comp.params.gain.clamp(0.05, 10.0);
                    let (isd, _, _) = mosfet_n_iv(vsg, vsd, vth, kp, rds_on);
                    (vsd, isd, (vsd * isd).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::BjtNpn => {
                    let vbe = node_v(&x, self.pin_node(comp, "B"))
                        - node_v(&x, self.pin_node(comp, "E"));
                    let vce = node_v(&x, self.pin_node(comp, "C"))
                        - node_v(&x, self.pin_node(comp, "E"));
                    let beta = comp.params.gain.clamp(10.0, 500.0);
                    let vbe_on = comp.params.secondary_value.clamp(0.5, 0.9);
                    let (ib, _) = diode_iv(vbe, vbe_on, mem.temperature_c);
                    let ic = (beta * ib * (vce / 0.2).tanh()).clamp(-5.0, 5.0);
                    (
                        vce,
                        ic,
                        (vce * ic).abs() + (vbe * ib).abs(),
                        0.0,
                        LogicLevel::Undefined,
                    )
                }
                ComponentKind::OpAmp => {
                    let vout = node_v(&x, self.pin_node(comp, "OUT"));
                    let vdiff = node_v(&x, self.pin_node(comp, "IN+"))
                        - node_v(&x, self.pin_node(comp, "IN-"));
                    let av = comp.params.primary_value.clamp(100.0, 100_000.0);
                    let v_hi = if comp.params.secondary_value > 1.0 {
                        comp.params.secondary_value
                    } else {
                        12.0
                    };
                    let v_lo = comp.params.offset_value;
                    let v_mid = 0.5 * (v_hi + v_lo);
                    let v_half = (0.5 * (v_hi - v_lo)).max(1.0);
                    let v_target = v_mid + v_half * (av * vdiff / v_half).clamp(-20.0, 20.0).tanh();
                    let i_out = (v_target - vout) / 25.0;
                    let p = (i_out.abs() * (v_hi - vout).abs() * 0.35) + 0.015; // quiescent + drive
                    (vout, i_out, p, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::LogicAnd
                | ComponentKind::LogicOr
                | ComponentKind::LogicNot
                | ComponentKind::LogicNand
                | ComponentKind::LogicXor => {
                    let (hi, v_target) = logic_outputs
                        .get(&comp.id)
                        .copied()
                        .unwrap_or((false, 0.0));
                    mem.logic_high = hi;
                    let vy = node_v(&x, self.pin_node(comp, "Y"));
                    let i_out = (v_target - vy) / 35.0;
                    let p = i_out * i_out * 35.0 + 0.004;
                    (
                        vy,
                        i_out,
                        p,
                        0.0,
                        if hi { LogicLevel::High } else { LogicLevel::Low },
                    )
                }
                ComponentKind::Ground | ComponentKind::Probe => {
                    let v = node_v(&x, self.pin_node(comp, "1"));
                    (v, 0.0, 0.0, 0.0, LogicLevel::Undefined)
                }
            };

            // Coupled thermal RC integration
            if self.config.include_thermal {
                let r_th = comp.params.thermal.r_theta_ja.max(5.0);
                let c_th = comp.params.thermal.thermal_capacitance.max(0.01);
                if is_dc_op {
                    mem.temperature_c = ambient + power_w * r_th;
                } else {
                    // Use slightly accelerated thermal integration scale so bench thermal response is observable in real time
                    let alpha = dt * 6.0 / c_th;
                    mem.temperature_c = (mem.temperature_c
                        + alpha * (power_w + ambient / r_th))
                        / (1.0 + alpha / r_th);
                }
            } else {
                mem.temperature_c = ambient;
            }

            let temp_c = mem.temperature_c.clamp(ambient - 10.0, 400.0);
            self.memory.insert(comp.id.clone(), mem);
            let thermal_warning = temp_c >= comp.params.thermal.max_temp_c * 0.82
                || power_w >= comp.params.thermal.rated_power_w * 1.15;

            total_power_w += power_w;
            peak_temp = peak_temp.max(temp_c);

            // Accumulate trace currents per net
            for pin in &comp.pins {
                if !pin.net_name.is_empty() {
                    let entry = net_currents.entry(pin.net_name.clone()).or_insert(0.0);
                    if current_a.abs() > entry.abs() {
                        *entry = current_a;
                    }
                }
            }

            component_states.insert(
                comp.id.clone(),
                ComponentState {
                    component_id: comp.id.clone(),
                    voltage_drop_v: v_drop,
                    current_a,
                    power_w,
                    temperature_c: temp_c,
                    luminance,
                    thermal_warning,
                    logic_output: logic_out,
                },
            );
        }

        let trace_flows = self
            .circuit
            .nets
            .iter()
            .map(|net| TraceFlow {
                net_name: net.name.clone(),
                current_a: *net_currents.get(&net.name).unwrap_or(&0.0),
                voltage_v: *node_voltages_v.get(&net.name).unwrap_or(&0.0),
            })
            .collect();

        let frame = SimulationFrame {
            time_s: self.time_s,
            node_voltages_v,
            component_states,
            trace_flows,
            total_power_w,
            peak_temperature_c: peak_temp,
            solver_iterations: iterations,
            converged,
        };

        self.last_frame = frame.clone();
        frame
    }
}

#[inline]
fn node_v(x: &DVector<f64>, node: usize) -> f64 {
    if node == 0 {
        0.0
    } else {
        x[node - 1]
    }
}

#[inline]
fn stamp_conductance(a: &mut DMatrix<f64>, n1: usize, n2: usize, g: f64) {
    if n1 > 0 {
        a[(n1 - 1, n1 - 1)] += g;
    }
    if n2 > 0 {
        a[(n2 - 1, n2 - 1)] += g;
    }
    if n1 > 0 && n2 > 0 {
        a[(n1 - 1, n2 - 1)] -= g;
        a[(n2 - 1, n1 - 1)] -= g;
    }
}

/// Stamps current `i` flowing FROM `n_from` TO `n_to`.
#[inline]
fn stamp_current(rhs: &mut DVector<f64>, n_from: usize, n_to: usize, i: f64) {
    if n_from > 0 {
        rhs[n_from - 1] -= i;
    }
    if n_to > 0 {
        rhs[n_to - 1] += i;
    }
}

/// Stamps VCCS: current `gm * (V(ctrl_p) - V(ctrl_n))` flowing FROM `n_from` TO `n_to`.
#[inline]
fn stamp_vccs(
    a: &mut DMatrix<f64>,
    n_from: usize,
    n_to: usize,
    ctrl_p: usize,
    ctrl_n: usize,
    gm: f64,
) {
    if n_from > 0 && ctrl_p > 0 {
        a[(n_from - 1, ctrl_p - 1)] += gm;
    }
    if n_from > 0 && ctrl_n > 0 {
        a[(n_from - 1, ctrl_n - 1)] -= gm;
    }
    if n_to > 0 && ctrl_p > 0 {
        a[(n_to - 1, ctrl_p - 1)] -= gm;
    }
    if n_to > 0 && ctrl_n > 0 {
        a[(n_to - 1, ctrl_n - 1)] += gm;
    }
}

/// Smooth Shockley diode/LED I-V characteristic calibrated so I(Vf) ≈ 20mA.
/// Includes smooth linear extension above Vf + 0.35V for rock-solid Newton convergence.
pub(crate) fn diode_iv(vd: f64, vf: f64, temp_c: f64) -> (f64, f64) {
    let vt = VT_25C * ((temp_c + 273.15) / 298.15).clamp(0.7, 1.8);
    // Effective ideality scaling so LED/diode turns on smoothly around Vf
    let n_vt = (vt * (vf / 0.36).clamp(1.2, 6.5)).max(0.032);
    let i_nom = 0.020; // 20 mA at V = Vf
    let i_s = i_nom / (vf / n_vt).exp();

    let v_lin = vf + 0.35;
    if vd <= -5.0 {
        let g = 1e-9;
        (g * vd - i_s, g)
    } else if vd <= v_lin {
        let e = (vd / n_vt).exp();
        let i = i_s * (e - 1.0) + vd * 1e-9;
        let g = (i_s / n_vt) * e + 1e-9;
        (i, g)
    } else {
        let e = (v_lin / n_vt).exp();
        let i_base = i_s * (e - 1.0) + v_lin * 1e-9;
        let g_base = ((i_s / n_vt) * e + 1e-9).min(2.5);
        let i = i_base + g_base * (vd - v_lin);
        (i, g_base)
    }
}

/// Smooth C¹-continuous Shichman-Hodges Level-1 N-MOSFET model (no derivative kinks!).
pub(crate) fn mosfet_n_iv(
    vgs: f64,
    vds: f64,
    vth: f64,
    kn: f64,
    rds_on: f64,
) -> (f64, f64, f64) {
    let g_off = 1e-7;
    // Scale kn conservatively against Rds_on so on-resistance stays smooth without a piecewise kink
    let g_on_cap = 1.0 / rds_on.max(0.05);
    let kn_eff = kn.min(g_on_cap * 0.35);

    // Smooth overdrive v_ov = softplus(vgs - vth)
    let eps = 0.08;
    let diff = vgs - vth;
    let exp_arg = (diff / eps).clamp(-40.0, 40.0);
    let v_ov = if exp_arg > 20.0 {
        diff
    } else {
        eps * (1.0 + exp_arg.exp()).ln()
    };
    let dv_ov_dvgs = 1.0 / (1.0 + (-exp_arg).exp());

    if vds < 0.0 {
        let (i_rev, g_rev) = diode_iv(-vds, 0.7, 25.0);
        return (-i_rev, 0.0, g_rev + g_off);
    }

    let lambda = 0.02;
    let (ids, gm, gds) = if vds < v_ov {
        // Linear / triode region (C¹-continuous at vds == v_ov)
        let i = kn_eff * (v_ov * vds - 0.5 * vds * vds) * (1.0 + lambda * vds);
        let gm_raw = kn_eff * vds * (1.0 + lambda * vds) * dv_ov_dvgs;
        let gds_raw = kn_eff * (v_ov - vds) * (1.0 + lambda * vds)
            + kn_eff * (v_ov * vds - 0.5 * vds * vds) * lambda;
        (i, gm_raw, gds_raw)
    } else {
        // Saturation region
        let i = 0.5 * kn_eff * v_ov * v_ov * (1.0 + lambda * vds);
        let gm_raw = kn_eff * v_ov * (1.0 + lambda * vds) * dv_ov_dvgs;
        let gds_raw = 0.5 * kn_eff * v_ov * v_ov * lambda;
        (i, gm_raw, gds_raw)
    };

    (ids + vds * g_off, gm, gds.max(g_off))
}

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

/// Pre-compiled flat integer topology entry for zero-allocation MNA stamping.
#[derive(Debug, Clone)]
struct CompiledComp {
    p0: usize,
    p1: usize,
    p2: usize,
    vsrc_row: usize,
    is_logic: bool,
    /// FMEA failure mode: 0 = normal, 1 = open circuit, 2 = short circuit
    fault_mode: u8,
    net_indices: Vec<usize>,
}

/// Pre-compiled mixed-signal / cross-domain interface bridge for active MNA co-simulation.
#[derive(Debug, Clone)]
struct CompiledBridge {
    id: String,
    kind: BridgeKind,
    from_node: usize,
    to_node: usize,
    v_in_nom: f64,
    v_hi_out: f64,
    v_ih: f64,
    v_il: f64,
    sample_period_s: f64,
    high_state: bool,
    last_sample_t: f64,
    latched_v_out: f64,
}

/// Active IEC 61000-4-2 damped oscillatory ESD / EFT impulse transient injected on a net.
#[derive(Debug, Clone, Copy)]
struct EsdPulseState {
    node_idx: usize, // 1..=num_nodes
    amplitude_v: f64,
    start_t: f64,
    tau_s: f64,
}

/// Real-time stateful mixed-signal + thermal MNA circuit simulator.
#[derive(Debug, Clone)]
pub struct LiveSimulator {
    circuit: Circuit,
    config: SimulationConfig,
    time_s: f64,
    node_index: BTreeMap<String, usize>, // non-ground nets -> 1..=num_nodes
    node_names: Vec<String>,             // index 0..num_nodes -> net name
    net_to_node: Vec<usize>,             // parallel to circuit.nets -> 0 for GND or 1..=num_nodes
    num_nodes: usize,
    num_vsrc: usize,
    compiled: Vec<CompiledComp>,
    bridges: Vec<CompiledBridge>,
    memory: Vec<DeviceMemory>,
    has_logic: bool,
    // Pre-allocated reusable scratch buffers (zero heap allocation inside Newton loop!)
    a_buf: Vec<f64>, // row-major dim x dim
    rhs_buf: Vec<f64>,
    x_buf: Vec<f64>,
    x_next_buf: Vec<f64>,
    nz_cols: Vec<usize>,
    logic_buf: Vec<(bool, f64)>,
    net_curr_buf: Vec<f64>,
    comp_noise_buf: Vec<f64>, // Per-component thermal Johnson–Nyquist noise sample (V) for current step
    node_emi_buf: Vec<f64>,   // Per-node radiated EMI / RFI coupled voltage (V) for current step
    node_points_mm: Vec<Vec<Vec2>>, // Physical pin & trace coordinates (mm) per non-ground net for spatial near-field coupling
    node_spatial_g: Vec<f64>, // Per-node spatial noise probe Norton coupling conductance (S)
    node_spatial_i: Vec<f64>, // Per-node spatial noise probe Norton coupling current (A)
    rng_state: u64,
    esd_pulse: Option<EsdPulseState>,
    last_solution: Vec<f64>,
    last_frame: SimulationFrame,
}

impl LiveSimulator {
    pub fn new(circuit: Circuit, config: SimulationConfig) -> Self {
        let seed = if config.noise.seed == 0 {
            0x51A7_E9C1_B204_0017
        } else {
            config.noise.seed
        };
        let mut sim = Self {
            circuit,
            config,
            time_s: 0.0,
            node_index: BTreeMap::new(),
            node_names: Vec::new(),
            net_to_node: Vec::new(),
            num_nodes: 0,
            num_vsrc: 0,
            compiled: Vec::new(),
            bridges: Vec::new(),
            memory: Vec::new(),
            has_logic: false,
            a_buf: Vec::new(),
            rhs_buf: Vec::new(),
            x_buf: Vec::new(),
            x_next_buf: Vec::new(),
            nz_cols: Vec::new(),
            logic_buf: Vec::new(),
            net_curr_buf: Vec::new(),
            comp_noise_buf: Vec::new(),
            node_emi_buf: Vec::new(),
            node_points_mm: Vec::new(),
            node_spatial_g: Vec::new(),
            node_spatial_i: Vec::new(),
            rng_state: seed,
            esd_pulse: None,
            last_solution: Vec::new(),
            last_frame: SimulationFrame::default(),
        };
        sim.rebuild_topology();
        sim
    }

    /// Updates live physical noise / EMI / rail-ripple / brownout-sag parameters without resetting state.
    pub fn set_noise_config(&mut self, noise: NoiseInjectionConfig) {
        if noise.seed != self.config.noise.seed && noise.seed != 0 {
            self.rng_state = noise.seed;
        }
        self.config.noise = noise;
    }

    pub fn noise_config(&self) -> &NoiseInjectionConfig {
        &self.config.noise
    }

    /// Injects an IEC 61000-4-2 damped oscillatory ESD / EFT transient glitch onto a net
    /// (if `target_net` is None or not found, targets the most sensitive non-ground signal net).
    /// Returns the actual net name hit.
    pub fn inject_esd_pulse(
        &mut self,
        target_net: Option<&str>,
        amplitude_v: f64,
        duration_ms: f64,
    ) -> Option<String> {
        let node_idx = target_net
            .and_then(|n| self.node_index.get(n).copied())
            .or_else(|| {
                // Prefer high-impedance signal / gate / anode / logic nets over primary VCC rail
                self.node_names
                    .iter()
                    .enumerate()
                    .find(|(_, name)| {
                        let up = name.to_uppercase();
                        !up.starts_with("VCC") && !up.starts_with("VDD") && !up.starts_with("VBUS") && !up.contains("12V") && !up.contains("24V")
                    })
                    .map(|(i, _)| i + 1)
            })
            .or_else(|| if self.num_nodes > 0 { Some(1) } else { None })?;

        let tau_s = (duration_ms.clamp(4.0, 250.0) * 1e-3) * 0.55;
        self.esd_pulse = Some(EsdPulseState {
            node_idx,
            amplitude_v: amplitude_v.clamp(-24.0, 24.0),
            start_t: self.time_s,
            tau_s,
        });
        self.node_names.get(node_idx - 1).cloned()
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
        let mut prev_mem: HashMap<String, DeviceMemory> = HashMap::with_capacity(self.memory.len());
        for (comp, mem) in self.circuit.components.iter().zip(self.memory.iter()) {
            prev_mem.insert(comp.id.clone(), mem.clone());
        }
        let mut prev_bridges: HashMap<String, (bool, f64, f64)> =
            HashMap::with_capacity(self.bridges.len());
        for br in &self.bridges {
            prev_bridges.insert(
                br.id.clone(),
                (br.high_state, br.last_sample_t, br.latched_v_out),
            );
        }
        let mut prev_node_v: HashMap<String, f64> = HashMap::with_capacity(self.node_names.len());
        for (i, name) in self.node_names.iter().enumerate() {
            if let Some(&v) = self.last_solution.get(i) {
                prev_node_v.insert(name.clone(), v);
            }
        }
        self.circuit = circuit;
        self.rebuild_topology();
        for (idx, comp) in self.circuit.components.iter().enumerate() {
            if let Some(old) = prev_mem.get(&comp.id) {
                self.memory[idx] = old.clone();
            }
        }
        for br in &mut self.bridges {
            if let Some(&(hi, last_t, v_out)) = prev_bridges.get(&br.id) {
                br.high_state = hi;
                br.last_sample_t = last_t;
                br.latched_v_out = v_out;
            }
        }
        for (i, name) in self.node_names.iter().enumerate() {
            if let Some(&v) = prev_node_v.get(name) {
                if i < self.last_solution.len() {
                    self.last_solution[i] = v;
                }
            }
        }
    }

    pub fn reset(&mut self) {
        self.time_s = 0.0;
        let ambient = self.effective_ambient();
        for mem in &mut self.memory {
            *mem = DeviceMemory::new(ambient);
        }
        for br in &mut self.bridges {
            br.high_state = false;
            br.last_sample_t = f64::NEG_INFINITY;
            br.latched_v_out = 0.0;
        }
        self.last_solution.fill(0.0);
        self.last_frame = SimulationFrame::default();
    }

    /// Mutates a component's primary value in-place without rebuilding net topology or
    /// reallocating MNA matrices — used by Monte Carlo, parametric sweeps, and PVT corner runs.
    #[inline]
    pub fn set_component_primary_value_in_place(&mut self, comp_idx: usize, value: f64) {
        if let Some(comp) = self.circuit.components.get_mut(comp_idx) {
            comp.params.primary_value = value;
        }
    }

    /// Updates ambient temperature in-place for fast PVT corner sweeps without rebuilding topology.
    #[inline]
    pub fn set_ambient_temp_c(&mut self, ambient_temp_c: f64) {
        self.config.ambient_temp_c = ambient_temp_c;
    }

    /// Resets dynamic device memory & bridge latches for a fresh DC operating point trial
    /// while optionally retaining a warm Newton-Raphson seed vector for 3-5x faster convergence.
    pub fn reset_for_dc_trial(&mut self, warm_seed: Option<&[f64]>) {
        self.time_s = 0.0;
        let ambient = self.effective_ambient();
        for mem in &mut self.memory {
            *mem = DeviceMemory::new(ambient);
        }
        for br in &mut self.bridges {
            br.high_state = false;
            br.last_sample_t = f64::NEG_INFINITY;
            br.latched_v_out = 0.0;
        }
        match warm_seed {
            Some(seed) if seed.len() == self.last_solution.len() => {
                self.last_solution.copy_from_slice(seed);
            }
            _ => self.last_solution.fill(0.0),
        }
    }

    /// Returns a reference to the latest internal MNA solution vector for warm-start seeding.
    #[inline]
    pub fn solution_vector(&self) -> &[f64] {
        &self.last_solution
    }

    /// Returns the number of compiled non-ground MNA nodes and their ordered net names.
    #[inline]
    pub fn node_names(&self) -> &[String] {
        &self.node_names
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
        self.node_names.clear();
        self.net_to_node.clear();

        let mut net_idx_by_name: HashMap<String, usize> =
            HashMap::with_capacity(self.circuit.nets.len());
        let mut next_idx = 1usize;
        for (ni, net) in self.circuit.nets.iter().enumerate() {
            net_idx_by_name.insert(net.name.clone(), ni);
            if net.is_ground {
                self.net_to_node.push(0);
                continue;
            }
            self.node_index.insert(net.name.clone(), next_idx);
            self.node_names.push(net.name.clone());
            self.net_to_node.push(next_idx);
            next_idx += 1;
        }
        self.num_nodes = next_idx - 1;

        let ambient = self.effective_ambient();
        let n_comp = self.circuit.components.len();
        self.compiled.clear();
        self.compiled.reserve(n_comp);
        self.memory.clear();
        self.memory.reserve(n_comp);
        self.has_logic = false;

        let mut vsrc_idx = 0usize;
        for comp in &self.circuit.components {
            self.memory.push(DeviceMemory::new(ambient));
            let is_logic = matches!(
                comp.kind,
                ComponentKind::LogicAnd
                    | ComponentKind::LogicOr
                    | ComponentKind::LogicNot
                    | ComponentKind::LogicNand
                    | ComponentKind::LogicXor
            );
            if is_logic {
                self.has_logic = true;
            }
            let vsrc_row = if matches!(
                comp.kind,
                ComponentKind::VoltageSource | ComponentKind::Clock
            ) {
                let row = self.num_nodes + vsrc_idx;
                vsrc_idx += 1;
                row
            } else {
                usize::MAX
            };

            let (p0, p1, p2) = match comp.kind {
                ComponentKind::Resistor | ComponentKind::Switch | ComponentKind::Inductor => (
                    self.pin_node(comp, "1"),
                    self.pin_node(comp, "2"),
                    0,
                ),
                ComponentKind::Capacitor
                | ComponentKind::VoltageSource
                | ComponentKind::Clock
                | ComponentKind::CurrentSource => (
                    self.pin_node(comp, "+"),
                    self.pin_node(comp, "-"),
                    0,
                ),
                ComponentKind::Diode | ComponentKind::Led => (
                    self.pin_node(comp, "A"),
                    self.pin_node(comp, "K"),
                    0,
                ),
                ComponentKind::MosfetN | ComponentKind::MosfetP => (
                    self.pin_node(comp, "G"),
                    self.pin_node(comp, "D"),
                    self.pin_node(comp, "S"),
                ),
                ComponentKind::BjtNpn => (
                    self.pin_node(comp, "B"),
                    self.pin_node(comp, "C"),
                    self.pin_node(comp, "E"),
                ),
                ComponentKind::OpAmp => (
                    self.pin_node(comp, "IN+"),
                    self.pin_node(comp, "IN-"),
                    self.pin_node(comp, "OUT"),
                ),
                ComponentKind::LogicAnd
                | ComponentKind::LogicOr
                | ComponentKind::LogicNot
                | ComponentKind::LogicNand
                | ComponentKind::LogicXor => (
                    self.pin_node(comp, "A"),
                    self.pin_node(comp, "B"),
                    self.pin_node(comp, "Y"),
                ),
                ComponentKind::Ground | ComponentKind::Probe => (self.pin_node(comp, "1"), 0, 0),
            };

            let net_indices: Vec<usize> = comp
                .pins
                .iter()
                .filter_map(|p| {
                    if p.net_name.is_empty() {
                        None
                    } else {
                        net_idx_by_name.get(&p.net_name).copied()
                    }
                })
                .collect();

            let fault_mode = match comp.metadata.get("fault").map(String::as_str) {
                Some("open") | Some("open_circuit") => 1,
                Some("short") | Some("short_circuit") => 2,
                _ => 0,
            };

            self.compiled.push(CompiledComp {
                p0,
                p1,
                p2,
                vsrc_row,
                is_logic,
                fault_mode,
                net_indices,
            });
        }
        self.num_vsrc = vsrc_idx;

        // Pre-compile active mixed-signal / cross-domain interface bridges (`bridges:`)
        self.bridges.clear();
        self.bridges.reserve(self.circuit.bridges.len());
        for br in &self.circuit.bridges {
            let from_node = self.net_node(&br.from_net);
            let to_node = self.net_node(&br.to_net);
            if from_node == 0 || to_node == 0 || from_node == to_node {
                continue;
            }
            let v_in_nom = self
                .circuit
                .net_domains
                .get(&br.from_net)
                .and_then(|d| d.voltage_nom_v)
                .filter(|&v| v > 0.1)
                .unwrap_or(3.3);
            let v_to_nom = self
                .circuit
                .net_domains
                .get(&br.to_net)
                .and_then(|d| d.voltage_nom_v)
                .filter(|&v| v > 0.1);
            let v_hi_out = v_to_nom
                .or_else(|| br.v_ref_v.filter(|&v| v > 0.1))
                .unwrap_or(3.3);
            let mid = br
                .v_ref_v
                .filter(|&v| v > 0.05 && v < v_in_nom * 1.25)
                .unwrap_or(v_in_nom * 0.5);
            let hyst = br.hysteresis_v.filter(|&h| h >= 0.0).unwrap_or_else(|| {
                match br.kind {
                    BridgeKind::SchmittComparator => (v_in_nom * 0.24).max(0.30),
                    _ => (v_in_nom * 0.10).max(0.10),
                }
            });
            let (mut v_il, mut v_ih) = match (br.v_il_v, br.v_ih_v) {
                (Some(il), Some(ih)) => (il, ih),
                (None, Some(ih)) => ((ih - hyst).max(0.0), ih),
                (Some(il), None) => (il, il + hyst),
                (None, None) => ((mid - 0.5 * hyst).max(0.0), mid + 0.5 * hyst),
            };
            if v_ih < v_il {
                std::mem::swap(&mut v_il, &mut v_ih);
            }
            let sample_period_s = br
                .sample_period_ns
                .filter(|&ns| ns > 0.0)
                .map(|ns| ns * 1e-9)
                .unwrap_or(0.0);
            self.bridges.push(CompiledBridge {
                id: br.id.clone(),
                kind: br.kind,
                from_node,
                to_node,
                v_in_nom,
                v_hi_out,
                v_ih,
                v_il,
                sample_period_s,
                high_state: false,
                last_sample_t: f64::NEG_INFINITY,
                latched_v_out: 0.0,
            });
        }

        let total_vars = self.num_nodes + self.num_vsrc;
        self.a_buf = vec![0.0; total_vars * total_vars];
        self.rhs_buf = vec![0.0; total_vars];
        self.x_buf = vec![0.0; total_vars];
        self.x_next_buf = vec![0.0; total_vars];
        self.nz_cols = Vec::with_capacity(total_vars);
        self.logic_buf = vec![(false, 0.0); n_comp];
        self.net_curr_buf = vec![0.0; self.circuit.nets.len()];
        self.comp_noise_buf = vec![0.0; n_comp];
        self.node_emi_buf = vec![0.0; self.num_nodes];
        self.node_spatial_g = vec![0.0; self.num_nodes];
        self.node_spatial_i = vec![0.0; self.num_nodes];
        // Precompute physical (x, y) coordinates along every non-ground net (pins + trace vertices)
        // for accurate inverse-square near-field coupling from arbitrary board spatial noise probes.
        let mut pts = vec![Vec::<Vec2>::new(); self.num_nodes];
        for comp in &self.circuit.components {
            for pin in &comp.pins {
                let n = self.net_node(&pin.net_name);
                if n > 0 && n <= self.num_nodes {
                    let wp = pin
                        .local_position_mm
                        .rotate_deg(comp.rotation_deg)
                        .add(comp.position_mm);
                    pts[n - 1].push(wp);
                }
            }
        }
        for trace in &self.circuit.traces {
            let n = self.net_node(&trace.net_name);
            if n > 0 && n <= self.num_nodes {
                for &pt in &trace.points_mm {
                    pts[n - 1].push(pt);
                }
            }
        }
        self.node_points_mm = pts;
        self.esd_pulse = None;
        self.last_solution = vec![0.0; total_vars];
    }

    #[inline]
    fn net_node(&self, net_name: &str) -> usize {
        if net_name.is_empty()
            || net_name.eq_ignore_ascii_case("GND")
            || net_name == "0"
            || net_name.eq_ignore_ascii_case("VSS")
        {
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
        let amp = if comp.params.primary_value.is_finite() {
            comp.params.primary_value.clamp(-1e6, 1e6)
        } else {
            0.0
        };
        let freq = if comp.params.secondary_value.is_finite() {
            comp.params.secondary_value.clamp(0.0, 1e9)
        } else {
            0.0
        };
        let offset = if comp.params.offset_value.is_finite() {
            comp.params.offset_value.clamp(-1e6, 1e6)
        } else {
            0.0
        };
        let duty = if comp.params.duty_cycle.is_finite() {
            comp.params.duty_cycle.clamp(0.02, 0.98)
        } else {
            0.5
        };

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

    /// Evaluates active mixed-signal `bridges[]` states (Schmitt hysteresis, sampling period,
    /// level shifting, opto-isolation, and DAC analog driving) from current node voltages `x_buf`.
    fn eval_bridges(&mut self, time_s: f64, is_dc_op: bool) {
        for br in &mut self.bridges {
            if !is_dc_op
                && br.sample_period_s > 0.0
                && (time_s - br.last_sample_t) < br.sample_period_s * 0.999
            {
                continue;
            }
            let v_in = node_v(&self.x_buf, br.from_node);
            match br.kind {
                BridgeKind::DacDriver => {
                    let norm = (v_in / br.v_in_nom.max(0.1)).clamp(0.0, 1.0);
                    br.latched_v_out = norm * br.v_hi_out;
                    br.high_state = norm >= 0.5;
                }
                BridgeKind::SchmittComparator
                | BridgeKind::AdcThreshold
                | BridgeKind::LevelShifter
                | BridgeKind::OptoIsolator => {
                    if br.high_state {
                        if v_in <= br.v_il {
                            br.high_state = false;
                        }
                    } else if v_in >= br.v_ih {
                        br.high_state = true;
                    }
                    br.latched_v_out = if br.high_state { br.v_hi_out } else { 0.0 };
                }
            }
            br.last_sample_t = if is_dc_op { 0.0 } else { time_s };
        }
    }

    /// Evaluates the DC operating point (steady state: caps open, inductors shorted to DCR),
    /// settling multi-stage combinational CMOS logic chains and mixed-signal bridges cleanly.
    pub fn solve_dc_operating_point(&mut self) -> SimulationFrame {
        let mut frame = self.solve_step_internal(0.0, true);
        if self.has_logic || self.bridges.len() > 1 {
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
        let dim = n_nodes + self.num_vsrc;
        if dim == 0 {
            return SimulationFrame {
                time_s: self.time_s,
                converged: true,
                ..Default::default()
            };
        }

        if self.last_solution.len() == dim {
            self.x_buf.copy_from_slice(&self.last_solution);
        } else {
            self.x_buf.fill(0.0);
        }

        let max_iter = self.config.max_iterations.max(80).min(160);
        let ambient = self.effective_ambient();
        let include_parasitics = self.config.include_parasitics;
        let include_thermal = self.config.include_thermal;
        let time_s = self.time_s;
        let mut converged = false;
        let mut iterations = 0u32;

        // Precompute step-constant physical noise, radiated EMI/RFI & ESD transient samples ONCE per step
        // (zero overhead when clean, and keeps Newton-Raphson Jacobian 100% deterministic & smooth!)
        let noise_cfg = self.config.noise.clone();
        let noise_active = !is_dc_op && noise_cfg.is_active();
        let thermal_mv = if noise_active { noise_cfg.thermal_noise_mv_rms.clamp(0.0, 500.0) } else { 0.0 };
        let emi_amp = if noise_active { noise_cfg.emi_amplitude_v.clamp(0.0, 8.0) } else { 0.0 };
        let emi_freq = noise_cfg.emi_freq_hz.clamp(1.0, 20_000.0);
        let rail_ripple_vpp = if noise_active { noise_cfg.rail_ripple_vpp.clamp(0.0, 6.0) } else { 0.0 };
        let sag_factor = if noise_active {
            1.0 - noise_cfg.supply_sag_pct.clamp(0.0, 60.0) * 0.01
        } else {
            1.0
        };

        if thermal_mv > 1e-6 {
            let base_v = thermal_mv * 1e-3;
            for (idx, comp) in self.circuit.components.iter().enumerate() {
                if comp.kind == ComponentKind::Resistor {
                    let g = next_gaussian(&mut self.rng_state);
                    let temp_scale = ((self.memory[idx].temperature_c + 273.15) / 298.15).clamp(0.8, 2.2).sqrt();
                    let r_scale = (comp.params.primary_value / 1000.0).clamp(0.25, 4.0).sqrt();
                    self.comp_noise_buf[idx] = g * base_v * temp_scale * r_scale;
                } else {
                    self.comp_noise_buf[idx] = 0.0;
                }
            }
        }

        if emi_amp > 1e-6 {
            let w_emi = 2.0 * PI * emi_freq * time_s;
            for ni in 0..n_nodes {
                let phase = (ni as f64) * 0.73;
                // Fundamental + 3rd harmonic + subtle burst modulation (authentic SMPS/mains EMC signature)
                let carrier = (w_emi + phase).sin()
                    + 0.28 * (3.0 * w_emi + phase * 1.4).sin()
                    + 0.14 * next_gaussian(&mut self.rng_state);
                self.node_emi_buf[ni] = emi_amp * carrier;
            }
        }

        // Evaluate active IEC 61000-4-2 damped ringing ESD/EFT transient pulse (if armed/fired)
        let mut active_esd: Option<(usize, f64)> = None;
        if let Some(p) = self.esd_pulse {
            if !is_dc_op {
                let elapsed = (time_s - p.start_t).max(0.0);
                if elapsed > p.tau_s * 5.2 {
                    self.esd_pulse = None;
                } else {
                    let env = (-elapsed / p.tau_s).exp();
                    let ring = (2.0 * PI * (0.42 / p.tau_s) * elapsed).cos();
                    // Sharp high-amplitude leading spike + authentic damped oscillatory ringing tail
                    let v_esd = p.amplitude_v * env * (0.35 + 0.65 * ring);
                    active_esd = Some((p.node_idx, v_esd));
                }
            }
        }

        // Evaluate localized board-space EMI / thermal / ground-bounce / ESD spatial probes!
        // Zero-cost when no spatial probes exist on the board.
        let has_spatial_noise = !is_dc_op
            && self
                .circuit
                .spatial_noise_probes
                .iter()
                .any(|p| p.enabled && p.amplitude_v.abs() > 1e-6);
        if has_spatial_noise {
            self.node_spatial_g.fill(0.0);
            self.node_spatial_i.fill(0.0);
            for (pi, probe) in self.circuit.spatial_noise_probes.iter().enumerate() {
                if !probe.enabled || probe.amplitude_v.abs() <= 1e-6 {
                    continue;
                }
                let f = probe.frequency_hz.clamp(0.5, 20_000.0);
                let ph = (pi as f64) * 0.91;
                let v_probe = match probe.kind {
                    NoiseSourceKind::EmiRadiator => {
                        let w = 2.0 * PI * f * time_s;
                        probe.amplitude_v
                            * ((w + ph).sin()
                                + 0.32 * (3.0 * w + ph * 1.5).sin()
                                + 0.14 * next_gaussian(&mut self.rng_state))
                    }
                    NoiseSourceKind::ThermalHotspot => {
                        probe.amplitude_v * 0.65 * next_gaussian(&mut self.rng_state)
                    }
                    NoiseSourceKind::GroundBounce => {
                        let w = 2.0 * PI * f * time_s;
                        probe.amplitude_v
                            * ((w + ph).sin()
                                + 0.45 * (2.0 * w + ph).sin()
                                + 0.12 * next_gaussian(&mut self.rng_state))
                    }
                    NoiseSourceKind::EsdZap => {
                        let period = 1.0 / f.clamp(0.5, 20.0);
                        let phase_t = (time_s + (pi as f64) * 0.13) % period;
                        let tau = (period * 0.14).clamp(0.004, 0.032);
                        probe.amplitude_v
                            * (-phase_t / tau).exp()
                            * (0.35 + 0.65 * (2.0 * PI * (0.45 / tau) * phase_t).cos())
                    }
                };
                let r = probe.radius_mm.clamp(2.0, 80.0);
                let r_cut2 = (r * 1.75) * (r * 1.75);
                let r_half2 = (r * 0.45) * (r * 0.45);
                let g_base = match probe.kind {
                    NoiseSourceKind::EsdZap => 1.0 / 60.0,
                    NoiseSourceKind::GroundBounce => 1.0 / 120.0,
                    NoiseSourceKind::EmiRadiator | NoiseSourceKind::ThermalHotspot => 1.0 / 210.0,
                };
                for ni in 0..n_nodes {
                    let mut min_d2 = f64::INFINITY;
                    for pt in &self.node_points_mm[ni] {
                        let dx = pt.x - probe.position_mm.x;
                        let dy = pt.y - probe.position_mm.y;
                        let d2 = dx * dx + dy * dy;
                        if d2 < min_d2 {
                            min_d2 = d2;
                        }
                    }
                    if min_d2 <= r_cut2 {
                        let k = 1.0 / (1.0 + min_d2 / r_half2);
                        let g = g_base * k;
                        self.node_spatial_g[ni] += g;
                        self.node_spatial_i[ni] += v_probe * g;
                    }
                }
            }
        }

        // Evaluate digital logic outputs once from previous node voltages (zero-alloc flat buffer)
        if self.has_logic {
            for (idx, (comp, cc)) in self.circuit.components.iter().zip(self.compiled.iter()).enumerate() {
                if !cc.is_logic {
                    continue;
                }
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
                let va = node_v(&self.x_buf, cc.p0);
                let vb = node_v(&self.x_buf, cc.p1);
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
                self.logic_buf[idx] = (out_hi, if out_hi { vdd } else { 0.0 });
            }
        }

        // Active mixed-signal `bridges[]` co-simulation scheduling:
        // - On transient steps (or warm-started DC op solves), evaluate immediately from `x_buf`.
        // - On cold-start DC op (x_buf == 0), let iter 0 solve the passive operating point first
        //   before evaluating & stamping bridge drivers at iter == 1 so passive dividers aren't
        //   prematurely clamped to 0V before their steady-state input voltage is known!
        let mut bridges_active = false;
        if !self.bridges.is_empty() {
            let warm_solution = self.x_buf.iter().take(n_nodes).any(|&v| v.abs() > 1e-6);
            if !is_dc_op || warm_solution {
                self.eval_bridges(time_s, is_dc_op);
                bridges_active = true;
            }
        }

        let mut prev_max_delta = f64::INFINITY;
        let mut adaptive_damp = 1.0f64;

        // Newton-Raphson nonlinear loop (ZERO heap allocation: in-place stamping + in-place LU solve!)
        for iter in 0..max_iter {
            iterations = iter + 1;
            if !self.bridges.is_empty() && !bridges_active && iter >= 1 {
                self.eval_bridges(time_s, is_dc_op);
                bridges_active = true;
            }
            self.a_buf.fill(0.0);
            self.rhs_buf.fill(0.0);

            for i in 0..n_nodes {
                self.a_buf[i * dim + i] += GMIN;
            }
            // Stamp radiated EMI / RFI coupling via 470Ω Norton mutual-coupling impedance
            // (naturally couples strongly onto high-Z gates/inputs while stiff power rails reject it!)
            if emi_amp > 1e-6 {
                let g_emi = 1.0 / 470.0;
                for i in 0..n_nodes {
                    self.a_buf[i * dim + i] += g_emi;
                    self.rhs_buf[i] += self.node_emi_buf[i] * g_emi;
                }
            }
            // Stamp active ESD / EFT transient glitch via low-impedance 35Ω discharge channel
            if let Some((esd_node, v_esd)) = active_esd {
                if esd_node > 0 && esd_node <= n_nodes {
                    let g_esd = 1.0 / 35.0;
                    self.a_buf[(esd_node - 1) * dim + (esd_node - 1)] += g_esd;
                    self.rhs_buf[esd_node - 1] += v_esd * g_esd;
                }
            }
            // Stamp localized board-space spatial noise probes onto nearby nets
            if has_spatial_noise {
                for i in 0..n_nodes {
                    let g = self.node_spatial_g[i];
                    if g > 0.0 {
                        self.a_buf[i * dim + i] += g;
                        self.rhs_buf[i] += self.node_spatial_i[i];
                    }
                }
            }

            let a = &mut self.a_buf;
            let rhs = &mut self.rhs_buf;
            let x = &self.x_buf;

            for (idx, (comp, cc)) in self.circuit.components.iter().zip(self.compiled.iter()).enumerate() {
                let mem = &self.memory[idx];

                // FMEA Fault Mode override (1 = Open Circuit, 2 = Short Circuit)
                if cc.fault_mode != 0 {
                    if cc.vsrc_row != usize::MAX && cc.vsrc_row < dim {
                        // Keep MNA voltage-source auxiliary row non-singular when source is faulted
                        // (`cc.vsrc_row` is already offset by `n_nodes` during `rebuild_topology`).
                        let row = cc.vsrc_row;
                        a[row * dim + row] += 1.0;
                        rhs[row] = 0.0;
                    }
                    let (t0, t1) = match comp.kind {
                        ComponentKind::MosfetN | ComponentKind::MosfetP | ComponentKind::BjtNpn => (cc.p1, cc.p2),
                        ComponentKind::OpAmp => (cc.p2, 0),
                        _ => (cc.p0, cc.p1),
                    };
                    if cc.fault_mode == 1 {
                        // Open circuit: high-Z leakage (1 GOhm)
                        stamp_conductance(a, dim, t0, t1, 1e-9);
                    } else {
                        // Short circuit: 0.05 Ohm fault bridge
                        stamp_conductance(a, dim, t0, t1, 1.0 / 0.05);
                    }
                    continue;
                }

                match comp.kind {
                    ComponentKind::Resistor => {
                        let tempco = if include_parasitics && comp.params.parasitics.tempco_ppm.is_finite() {
                            comp.params.parasitics.tempco_ppm * 1e-6
                        } else {
                            0.0
                        };
                        let r_base = if comp.params.primary_value.is_finite() {
                            comp.params.primary_value
                        } else {
                            1_000.0
                        };
                        let r_eff = (r_base
                            * (1.0 + tempco * (mem.temperature_c - 25.0)))
                            .clamp(1e-3, 1e12);
                        let g = 1.0 / r_eff;
                        stamp_conductance(a, dim, cc.p0, cc.p1, g);
                        if thermal_mv > 1e-6 {
                            let i_noise = self.comp_noise_buf[idx] * g;
                            stamp_current(rhs, cc.p0, cc.p1, i_noise);
                        }
                    }
                    ComponentKind::Switch => {
                        let r_on = if comp.params.primary_value.is_finite() {
                            comp.params.primary_value.clamp(1e-3, 1e9)
                        } else {
                            0.05
                        };
                        let g = if comp.params.state_active {
                            1.0 / r_on
                        } else {
                            1e-9
                        };
                        stamp_conductance(a, dim, cc.p0, cc.p1, g);
                    }
                    ComponentKind::Capacitor => {
                        let c_val = if comp.params.primary_value.is_finite() {
                            comp.params.primary_value.clamp(1e-12, 10.0)
                        } else {
                            1e-6
                        };
                        if is_dc_op {
                            stamp_conductance(a, dim, cc.p0, cc.p1, 1e-9);
                        } else {
                            let esr = if include_parasitics && comp.params.parasitics.esr_ohms.is_finite() {
                                comp.params.parasitics.esr_ohms.clamp(0.01, 1e6)
                            } else {
                                0.01
                            };
                            let r_eq = esr + dt / c_val;
                            let g_eq = 1.0 / r_eq;
                            let i_eq = g_eq * mem.cap_voltage;
                            stamp_conductance(a, dim, cc.p0, cc.p1, g_eq);
                            stamp_current(rhs, cc.p0, cc.p1, -i_eq);
                        }
                    }
                    ComponentKind::Inductor => {
                        let l_val = if comp.params.primary_value.is_finite() {
                            comp.params.primary_value.clamp(1e-9, 1e3)
                        } else {
                            1e-3
                        };
                        let dcr = if include_parasitics && comp.params.parasitics.esr_ohms.is_finite() {
                            comp.params.parasitics.esr_ohms.clamp(0.05, 1e6)
                        } else {
                            0.05
                        };
                        if is_dc_op {
                            stamp_conductance(a, dim, cc.p0, cc.p1, 1.0 / dcr);
                        } else {
                            let z_eq = dcr + l_val / dt;
                            let g_eq = 1.0 / z_eq;
                            let i_eq = (l_val / dt) * g_eq * mem.ind_current;
                            stamp_conductance(a, dim, cc.p0, cc.p1, g_eq);
                            stamp_current(rhs, cc.p0, cc.p1, i_eq);
                        }
                    }
                    ComponentKind::VoltageSource | ComponentKind::Clock => {
                        let np = cc.p0;
                        let nn = cc.p1;
                        let row = cc.vsrc_row;
                        let mut v_src = Self::eval_source_voltage(comp, time_s, is_dc_op);
                        if noise_active {
                            if comp.kind == ComponentKind::VoltageSource && comp.params.waveform == WaveformKind::Dc {
                                v_src *= sag_factor;
                                if rail_ripple_vpp > 1e-6 {
                                    // Sawtooth-flavored switching PSU ripple at ~18Hz visual or EMI harmonic
                                    let f_rip = (emi_freq * 0.5).clamp(12.0, 240.0);
                                    let rip = (2.0 * PI * f_rip * time_s).sin()
                                        + 0.35 * (4.0 * PI * f_rip * time_s).sin();
                                    v_src += 0.38 * rail_ripple_vpp * rip;
                                }
                            } else if thermal_mv > 1e-6 {
                                // Subtle oscillator jitter / phase noise on dynamic clock & signal sources
                                v_src += next_hash_jitter(time_s, idx) * (thermal_mv * 0.25e-3);
                            }
                        }
                        if np == nn {
                            // Unwired/floating voltage source (both pins unconnected or same node): zero short-circuit current!
                            a[row * dim + row] -= 1.0;
                            rhs[row] = 0.0;
                        } else {
                            if np > 0 {
                                a[(np - 1) * dim + row] += 1.0;
                                a[row * dim + (np - 1)] += 1.0;
                            }
                            if nn > 0 {
                                a[(nn - 1) * dim + row] -= 1.0;
                                a[row * dim + (nn - 1)] -= 1.0;
                            }
                            a[row * dim + row] -= 1e-3;
                            rhs[row] = v_src;
                        }
                    }
                    ComponentKind::CurrentSource => {
                        let i_src = Self::eval_source_voltage(comp, time_s, is_dc_op);
                        stamp_current(rhs, cc.p0, cc.p1, -i_src);
                    }
                    ComponentKind::Diode | ComponentKind::Led => {
                        let vd = node_v(x, cc.p0) - node_v(x, cc.p1);
                        let vf = comp.params.primary_value.clamp(0.25, 4.5);
                        let (i_d, g_d) = diode_iv(vd, vf, mem.temperature_c);
                        let i_eq = i_d - g_d * vd;
                        stamp_conductance(a, dim, cc.p0, cc.p1, g_d);
                        stamp_current(rhs, cc.p0, cc.p1, i_eq);
                    }
                    ComponentKind::MosfetN => {
                        let (ng, nd, ns) = (cc.p0, cc.p1, cc.p2);
                        let vgs = node_v(x, ng) - node_v(x, ns);
                        let vds = node_v(x, nd) - node_v(x, ns);
                        let vth = comp.params.primary_value.clamp(0.4, 6.0);
                        let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                        let kn = comp.params.gain.clamp(0.05, 10.0);

                        let (ids, gm, gds) = mosfet_n_iv(vgs, vds, vth, kn, rds_on);
                        let i_eq = ids - gm * vgs - gds * vds;

                        stamp_conductance(a, dim, ng, ns, 1e-7);
                        stamp_conductance(a, dim, nd, ns, gds);
                        stamp_vccs(a, dim, nd, ns, ng, ns, gm);
                        stamp_current(rhs, nd, ns, i_eq);
                    }
                    ComponentKind::MosfetP => {
                        let (ng, nd, ns) = (cc.p0, cc.p1, cc.p2);
                        let vsg = node_v(x, ns) - node_v(x, ng);
                        let vsd = node_v(x, ns) - node_v(x, nd);
                        let vth = comp.params.primary_value.clamp(0.4, 6.0);
                        let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                        let kp = comp.params.gain.clamp(0.05, 10.0);

                        let (isd, gm, gds) = mosfet_n_iv(vsg, vsd, vth, kp, rds_on);
                        let i_eq = isd - gm * vsg - gds * vsd;

                        stamp_conductance(a, dim, ng, ns, 1e-7);
                        stamp_conductance(a, dim, ns, nd, gds);
                        stamp_vccs(a, dim, ns, nd, ns, ng, gm);
                        stamp_current(rhs, ns, nd, i_eq);
                    }
                    ComponentKind::BjtNpn => {
                        let (nb, nc, ne) = (cc.p0, cc.p1, cc.p2);
                        let vbe = node_v(x, nb) - node_v(x, ne);
                        let vce = node_v(x, nc) - node_v(x, ne);
                        let beta = comp.params.gain.clamp(10.0, 500.0);
                        let vbe_on = comp.params.secondary_value.clamp(0.5, 0.9);

                        let (ib, gbe) = diode_iv(vbe, vbe_on, mem.temperature_c);
                        let i_be_eq = ib - gbe * vbe;
                        stamp_conductance(a, dim, nb, ne, gbe);
                        stamp_current(rhs, nb, ne, i_be_eq);

                        let sat = (vce / 0.2).tanh();
                        let dsat_dvce = (1.0 - sat * sat) / 0.2;
                        let ic = (beta * ib * sat).clamp(-5.0, 5.0);
                        let gm = (beta * gbe * sat).clamp(-100.0, 100.0);
                        let gce = (beta * ib * dsat_dvce).abs() + 1e-6;
                        let i_ce_eq = ic - gm * vbe - gce * vce;

                        stamp_conductance(a, dim, nc, ne, gce);
                        stamp_vccs(a, dim, nc, ne, nb, ne, gm);
                        stamp_current(rhs, nc, ne, i_ce_eq);
                    }
                    ComponentKind::OpAmp => {
                        let (np, nn, nout) = (cc.p0, cc.p1, cc.p2);
                        let av = comp.params.primary_value.clamp(100.0, 100_000.0);
                        let v_hi = if comp.params.secondary_value > 1.0 {
                            comp.params.secondary_value
                        } else {
                            12.0
                        };
                        let v_lo = comp.params.offset_value;
                        let v_mid = 0.5 * (v_hi + v_lo);
                        let v_half = (0.5 * (v_hi - v_lo)).max(1.0);

                        let vdiff = node_v(x, np) - node_v(x, nn);
                        let arg = (av * vdiff / v_half).clamp(-20.0, 20.0);
                        let th = arg.tanh();
                        let v_target = v_mid + v_half * th;
                        let dv_dvdiff = av * (1.0 - th * th);

                        stamp_conductance(a, dim, np, nn, 1e-7);
                        let g_out = 1.0 / 25.0;
                        stamp_conductance(a, dim, nout, 0, g_out);
                        stamp_vccs(a, dim, nout, 0, np, nn, -g_out * dv_dvdiff);
                        let rhs_i = g_out * (v_target - dv_dvdiff * vdiff);
                        stamp_current(rhs, nout, 0, -rhs_i);
                    }
                    ComponentKind::LogicAnd
                    | ComponentKind::LogicOr
                    | ComponentKind::LogicNot
                    | ComponentKind::LogicNand
                    | ComponentKind::LogicXor => {
                        let (na, nb, ny) = (cc.p0, cc.p1, cc.p2);
                        stamp_conductance(a, dim, na, 0, 1e-6);
                        if comp.kind != ComponentKind::LogicNot {
                            stamp_conductance(a, dim, nb, 0, 1e-6);
                        }
                        let (_, v_out) = self.logic_buf[idx];
                        let g_out = 1.0 / 35.0;
                        stamp_conductance(a, dim, ny, 0, g_out);
                        stamp_current(rhs, ny, 0, -g_out * v_out);
                    }
                    ComponentKind::Ground | ComponentKind::Probe => {}
                }
            }

            // Stamp active mixed-signal / cross-domain interface bridges (high-Z input sense + 30Ω Thevenin driver)
            if bridges_active {
                let g_out = 1.0 / 30.0;
                for br in &self.bridges {
                    stamp_conductance(a, dim, br.from_node, 0, 1e-7);
                    stamp_conductance(a, dim, br.to_node, 0, g_out);
                    stamp_current(rhs, br.to_node, 0, -g_out * br.latched_v_out);
                }
            }

            if !solve_linear_in_place(
                &mut self.a_buf,
                &mut self.rhs_buf,
                &mut self.x_next_buf,
                &mut self.nz_cols,
                dim,
            ) {
                break;
            }

            let mut max_v_delta = 0.0f64;
            let mut max_delta = 0.0f64;
            for i in 0..dim {
                let d = (self.x_next_buf[i] - self.x_buf[i]).abs();
                if d > max_delta {
                    max_delta = d;
                }
                if i < n_nodes && d > max_v_delta {
                    max_v_delta = d;
                }
            }

            if iter >= 4 && max_delta > prev_max_delta * 1.08 && max_v_delta > 0.01 {
                adaptive_damp = (adaptive_damp * 0.72).max(0.35);
            } else if max_delta < prev_max_delta * 0.78 {
                adaptive_damp = (adaptive_damp * 1.35).min(1.0);
            }
            prev_max_delta = max_delta;

            // SPICE-style per-node voltage clamping: prevents one stiff diode/MOSFET transient
            // from globally stalling independent subcircuits on large multi-stage boards.
            let v_cap = if iter < 16 { 3.5 } else { 1.6 };
            for i in 0..n_nodes {
                let dx = (self.x_next_buf[i] - self.x_buf[i]) * adaptive_damp;
                self.x_buf[i] += dx.clamp(-v_cap, v_cap);
            }
            for i in n_nodes..dim {
                self.x_buf[i] += (self.x_next_buf[i] - self.x_buf[i]) * adaptive_damp;
            }

            if max_delta < 1e-5 && (self.bridges.is_empty() || bridges_active) {
                converged = true;
                break;
            }
        }

        // Sanitize solution vector against non-finite drift before telemetry extraction
        for val in &mut self.x_buf {
            if !val.is_finite() {
                *val = 0.0;
            }
        }

        // Persist solution & update reactive memory (caps, inductors) and coupled thermal network
        self.last_solution.copy_from_slice(&self.x_buf);
        let x = &self.x_buf;

        let mut node_voltages_v = BTreeMap::new();
        node_voltages_v.insert("GND".into(), 0.0);
        for (i, name) in self.node_names.iter().enumerate() {
            node_voltages_v.insert(name.clone(), x[i]);
        }

        let mut component_states = BTreeMap::new();
        self.net_curr_buf.fill(0.0);
        let mut total_power_w = 0.0;
        let mut peak_temp = ambient;

        for (idx, (comp, cc)) in self.circuit.components.iter().zip(self.compiled.iter()).enumerate() {
            let mem = &mut self.memory[idx];

            let (v_drop, current_a, power_w, luminance, logic_out) = if cc.fault_mode != 0 {
                let (t0, t1) = match comp.kind {
                    ComponentKind::MosfetN | ComponentKind::MosfetP | ComponentKind::BjtNpn => (cc.p1, cc.p2),
                    ComponentKind::OpAmp => (cc.p2, 0),
                    _ => (cc.p0, cc.p1),
                };
                let v = node_v(&x, t0) - node_v(&x, t1);
                let i = if cc.fault_mode == 1 { v * 1e-9 } else { v / 0.05 };
                (v, i, (v * i).abs(), 0.0, LogicLevel::Undefined)
            } else {
                match comp.kind {
                ComponentKind::Resistor => {
                    let v = node_v(&x, cc.p0) - node_v(&x, cc.p1);
                    let tempco = if include_parasitics && comp.params.parasitics.tempco_ppm.is_finite() {
                        comp.params.parasitics.tempco_ppm * 1e-6
                    } else {
                        0.0
                    };
                    let r_base = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value
                    } else {
                        1_000.0
                    };
                    let r = (r_base
                        * (1.0 + tempco * (mem.temperature_c - 25.0)))
                        .clamp(1e-3, 1e12);
                    let i = v / r;
                    (v, i, (v * i).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Switch => {
                    let v = node_v(&x, cc.p0) - node_v(&x, cc.p1);
                    let r_on = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value.clamp(1e-3, 1e9)
                    } else {
                        0.05
                    };
                    let g = if comp.params.state_active {
                        1.0 / r_on
                    } else {
                        1e-9
                    };
                    let i = v * g;
                    (v, i, (v * i).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Capacitor => {
                    let v = node_v(&x, cc.p0) - node_v(&x, cc.p1);
                    let c_val = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value.clamp(1e-12, 10.0)
                    } else {
                        1e-6
                    };
                    let i = if is_dc_op {
                        mem.cap_voltage = v;
                        0.0
                    } else {
                        let esr = if include_parasitics && comp.params.parasitics.esr_ohms.is_finite() {
                            comp.params.parasitics.esr_ohms.clamp(0.01, 1e6)
                        } else {
                            0.01
                        };
                        let i_cap = (v - mem.cap_voltage) / (esr + dt / c_val);
                        mem.cap_voltage += (dt / c_val) * i_cap;
                        i_cap
                    };
                    let p_esr = i * i
                        * if comp.params.parasitics.esr_ohms.is_finite() {
                            comp.params.parasitics.esr_ohms.clamp(0.01, 1e6)
                        } else {
                            0.01
                        };
                    (v, i, p_esr, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Inductor => {
                    let v = node_v(&x, cc.p0) - node_v(&x, cc.p1);
                    let l_val = if comp.params.primary_value.is_finite() {
                        comp.params.primary_value.clamp(1e-9, 1e3)
                    } else {
                        1e-3
                    };
                    let dcr = if include_parasitics && comp.params.parasitics.esr_ohms.is_finite() {
                        comp.params.parasitics.esr_ohms.clamp(0.05, 1e6)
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
                    let v = node_v(&x, cc.p0) - node_v(&x, cc.p1);
                    let i = -x[cc.vsrc_row];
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
                    let v = node_v(&x, cc.p0) - node_v(&x, cc.p1);
                    let i = Self::eval_source_voltage(comp, time_s, is_dc_op);
                    (v, i, 0.0, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::Diode | ComponentKind::Led => {
                    let vd = node_v(&x, cc.p0) - node_v(&x, cc.p1);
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
                    let vgs = node_v(&x, cc.p0) - node_v(&x, cc.p2);
                    let vds = node_v(&x, cc.p1) - node_v(&x, cc.p2);
                    let vth = comp.params.primary_value.clamp(0.4, 6.0);
                    let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                    let kn = comp.params.gain.clamp(0.05, 10.0);
                    let (ids, _, _) = mosfet_n_iv(vgs, vds, vth, kn, rds_on);
                    (vds, ids, (vds * ids).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::MosfetP => {
                    let vsg = node_v(&x, cc.p2) - node_v(&x, cc.p0);
                    let vsd = node_v(&x, cc.p2) - node_v(&x, cc.p1);
                    let vth = comp.params.primary_value.clamp(0.4, 6.0);
                    let rds_on = comp.params.secondary_value.clamp(0.01, 10.0);
                    let kp = comp.params.gain.clamp(0.05, 10.0);
                    let (isd, _, _) = mosfet_n_iv(vsg, vsd, vth, kp, rds_on);
                    (vsd, isd, (vsd * isd).abs(), 0.0, LogicLevel::Undefined)
                }
                ComponentKind::BjtNpn => {
                    let vbe = node_v(&x, cc.p0) - node_v(&x, cc.p2);
                    let vce = node_v(&x, cc.p1) - node_v(&x, cc.p2);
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
                    let vout = node_v(&x, cc.p2);
                    let vdiff = node_v(&x, cc.p0) - node_v(&x, cc.p1);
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
                    let p = (i_out.abs() * (v_hi - vout).abs() * 0.35) + 0.015;
                    (vout, i_out, p, 0.0, LogicLevel::Undefined)
                }
                ComponentKind::LogicAnd
                | ComponentKind::LogicOr
                | ComponentKind::LogicNot
                | ComponentKind::LogicNand
                | ComponentKind::LogicXor => {
                    let (hi, v_target) = self.logic_buf[idx];
                    mem.logic_high = hi;
                    let vy = node_v(&x, cc.p2);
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
                    let v = node_v(&x, cc.p0);
                    (v, 0.0, 0.0, 0.0, LogicLevel::Undefined)
                }
            }
            };

            // Coupled thermal RC integration (including localized ThermalHotspot board probes!)
            if include_thermal {
                let mut local_ambient = ambient;
                if !self.circuit.spatial_noise_probes.is_empty() {
                    for probe in &self.circuit.spatial_noise_probes {
                        if probe.enabled && probe.kind == NoiseSourceKind::ThermalHotspot {
                            let d = comp.position_mm.dist(probe.position_mm);
                            let r = probe.radius_mm.clamp(2.0, 80.0);
                            if d < r * 1.6 {
                                let k = 1.0 / (1.0 + (d / (r * 0.55)).powi(2));
                                local_ambient += 48.0 * probe.amplitude_v.abs().clamp(0.2, 4.0) * k;
                            }
                        }
                    }
                }
                let r_th = comp.params.thermal.r_theta_ja.max(5.0);
                let c_th = comp.params.thermal.thermal_capacitance.max(0.01);
                if is_dc_op {
                    mem.temperature_c = local_ambient + power_w * r_th;
                } else {
                    let alpha = dt * 6.0 / c_th;
                    mem.temperature_c = (mem.temperature_c
                        + alpha * (power_w + local_ambient / r_th))
                        / (1.0 + alpha / r_th);
                }
            } else {
                mem.temperature_c = ambient;
            }

            let temp_c = mem.temperature_c.clamp(ambient - 10.0, 400.0);
            mem.temperature_c = temp_c;
            let thermal_warning = temp_c >= comp.params.thermal.max_temp_c * 0.82
                || power_w >= comp.params.thermal.rated_power_w * 1.15;

            total_power_w += power_w;
            peak_temp = peak_temp.max(temp_c);

            // Flat zero-allocation net current accumulation
            for &ni in &cc.net_indices {
                if current_a.abs() > self.net_curr_buf[ni].abs() {
                    self.net_curr_buf[ni] = current_a;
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
            .enumerate()
            .map(|(ni, net)| {
                let node = self.net_to_node[ni];
                let v = if node > 0 { x[node - 1] } else { 0.0 };
                TraceFlow {
                    net_name: net.name.clone(),
                    current_a: self.net_curr_buf[ni],
                    voltage_v: v,
                }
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
fn node_v(x: &[f64], node: usize) -> f64 {
    if node == 0 {
        0.0
    } else {
        x[node - 1]
    }
}

#[inline]
fn stamp_conductance(a: &mut [f64], dim: usize, n1: usize, n2: usize, g: f64) {
    if n1 > 0 {
        a[(n1 - 1) * dim + (n1 - 1)] += g;
    }
    if n2 > 0 {
        a[(n2 - 1) * dim + (n2 - 1)] += g;
    }
    if n1 > 0 && n2 > 0 {
        a[(n1 - 1) * dim + (n2 - 1)] -= g;
        a[(n2 - 1) * dim + (n1 - 1)] -= g;
    }
}

/// Stamps current `i` flowing FROM `n_from` TO `n_to`.
#[inline]
fn stamp_current(rhs: &mut [f64], n_from: usize, n_to: usize, i: f64) {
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
    a: &mut [f64],
    dim: usize,
    n_from: usize,
    n_to: usize,
    ctrl_p: usize,
    ctrl_n: usize,
    gm: f64,
) {
    if n_from > 0 && ctrl_p > 0 {
        a[(n_from - 1) * dim + (ctrl_p - 1)] += gm;
    }
    if n_from > 0 && ctrl_n > 0 {
        a[(n_from - 1) * dim + (ctrl_n - 1)] -= gm;
    }
    if n_to > 0 && ctrl_p > 0 {
        a[(n_to - 1) * dim + (ctrl_p - 1)] -= gm;
    }
    if n_to > 0 && ctrl_n > 0 {
        a[(n_to - 1) * dim + (ctrl_n - 1)] += gm;
    }
}

/// Zero-allocation sparse-aware in-place Gaussian elimination with partial pivoting.
/// Collects active non-zero columns of each pivot row so sparse MNA matrices eliminate in O(N·d²)
/// instead of O(N³), yielding 4×–12× speedups on 50..200-component boards with identical pivoting.
fn solve_linear_in_place(
    a: &mut [f64],
    rhs: &mut [f64],
    out: &mut [f64],
    nz_cols: &mut Vec<usize>,
    n: usize,
) -> bool {
    for k in 0..n {
        // Partial pivoting
        let mut piv_row = k;
        let mut piv_val = a[k * n + k].abs();
        for r in (k + 1)..n {
            let v = a[r * n + k].abs();
            if v > piv_val {
                piv_val = v;
                piv_row = r;
            }
        }
        if piv_val < 1e-18 || !piv_val.is_finite() {
            return false;
        }
        let rk = k * n;
        if piv_row != k {
            let rp = piv_row * n;
            for c in k..n {
                a.swap(rk + c, rp + c);
            }
            rhs.swap(k, piv_row);
        }

        let inv_piv = 1.0 / a[rk + k];
        let rhs_k = rhs[k];

        // Track only non-zero columns in pivot row k (typically 2-6 entries on real circuits!)
        nz_cols.clear();
        for c in (k + 1)..n {
            if a[rk + c].abs() > 1e-24 {
                nz_cols.push(c);
            }
        }

        for r in (k + 1)..n {
            let rr = r * n;
            let ark = a[rr + k];
            if ark.abs() < 1e-24 {
                continue;
            }
            let factor = ark * inv_piv;
            for &c in nz_cols.iter() {
                a[rr + c] -= factor * a[rk + c];
            }
            rhs[r] -= factor * rhs_k;
        }
    }

    // Back-substitution
    for i in (0..n).rev() {
        let ri = i * n;
        let mut sum = rhs[i];
        for c in (i + 1)..n {
            sum -= a[ri + c] * out[c];
        }
        let val = sum / a[ri + i];
        if !val.is_finite() {
            return false;
        }
        out[i] = val;
    }
    true
}

/// Smooth C¹-continuous Shockley diode/LED I-V characteristic calibrated so I(Vf) ≈ 20mA.
/// Exact analytical linear-extension knee `v_lin` guarantees zero derivative discontinuity.
pub(crate) fn diode_iv(vd: f64, vf: f64, temp_c: f64) -> (f64, f64) {
    let vt = VT_25C * ((temp_c + 273.15) / 298.15).clamp(0.7, 1.8);
    let n_vt = (vt * (vf / 0.36).clamp(1.2, 6.5)).max(0.032);
    let i_nom = 0.020; // 20 mA at V = Vf
    let i_s = i_nom / (vf / n_vt).exp();

    // Analytical knee where dI/dV == 2.5 S -> guarantees exact C¹ continuity across v_lin!
    let g_cap = 2.5;
    let v_gcap = n_vt * ((g_cap * n_vt) / i_s).ln();
    let v_lin = (vf + 0.35).min(v_gcap);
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
        let g_base = (i_s / n_vt) * e + 1e-9;
        let i = i_base + g_base * (vd - v_lin);
        (i, g_base)
    }
}

/// Smooth C¹-continuous Shichman-Hodges Level-1 N-MOSFET model across ALL quadrants (including vds = 0!).
pub(crate) fn mosfet_n_iv(
    vgs: f64,
    vds: f64,
    vth: f64,
    kn: f64,
    rds_on: f64,
) -> (f64, f64, f64) {
    let g_off = 1e-7;
    let g_on_cap = 1.0 / rds_on.max(0.05);
    let kn_eff = kn.min(g_on_cap * 0.35);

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
        // Symmetric 3rd-quadrant ohmic channel (C¹ continuous at vds == 0!) + intrinsic body diode
        let v_rev = -vds;
        let (i_ch, gm_ch, gds_ch) = if v_rev < v_ov {
            let i = kn_eff * (v_ov * v_rev - 0.5 * v_rev * v_rev);
            let gm_r = kn_eff * v_rev * dv_ov_dvgs;
            let gds_r = kn_eff * (v_ov - v_rev);
            (i, gm_r, gds_r)
        } else {
            let i = 0.5 * kn_eff * v_ov * v_ov;
            let gm_r = kn_eff * v_ov * dv_ov_dvgs;
            (i, gm_r, 0.0)
        };
        let (i_body, g_body) = diode_iv(v_rev, 0.7, 25.0);
        return (-(i_ch + i_body) + vds * g_off, -gm_ch, gds_ch + g_body + g_off);
    }

    let lambda = 0.02;
    let (ids, gm, gds) = if vds < v_ov {
        let i = kn_eff * (v_ov * vds - 0.5 * vds * vds) * (1.0 + lambda * vds);
        let gm_raw = kn_eff * vds * (1.0 + lambda * vds) * dv_ov_dvgs;
        let gds_raw = kn_eff * (v_ov - vds) * (1.0 + lambda * vds)
            + kn_eff * (v_ov * vds - 0.5 * vds * vds) * lambda;
        (i, gm_raw, gds_raw)
    } else {
        let i = 0.5 * kn_eff * v_ov * v_ov * (1.0 + lambda * vds);
        let gm_raw = kn_eff * v_ov * (1.0 + lambda * vds) * dv_ov_dvgs;
        let gds_raw = 0.5 * kn_eff * v_ov * v_ov * lambda;
        (i, gm_raw, gds_raw)
    };

    (ids + vds * g_off, gm, gds.max(g_off))
}

/// Fast deterministic SplitMix64 -> Box-Muller standard normal N(0, 1) sample (zero allocations).
#[inline]
fn next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[inline]
fn next_gaussian(state: &mut u64) -> f64 {
    let u1 = ((next_u64(state) >> 11) as f64 * (1.0 / ((1u64 << 53) as f64))).clamp(1e-12, 1.0 - 1e-12);
    let u2 = (next_u64(state) >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
    (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
}

#[inline]
fn next_hash_jitter(time_s: f64, idx: usize) -> f64 {
    let mut s = time_s.to_bits() ^ ((idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let u = (next_u64(&mut s) >> 11) as f64 * (1.0 / ((1u64 << 53) as f64));
    u * 2.0 - 1.0
}

#[cfg(test)]
mod spatial_noise_tests {
    use super::*;

    #[test]
    fn test_spatial_noise_probe_couples_locally_by_distance() {
        // Two identical independent high-Z resistor dividers placed at x = -35mm (NEAR) and x = +35mm (FAR).
        let mut circuit = Circuit::new("spatial_test", "Spatial EMI Localization Test");
        let mut v1 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(0.0, -20.0));
        v1.params.primary_value = 5.0;
        v1.pins[0].net_name = "VCC".into();
        v1.pins[1].net_name = "GND".into();

        // Near divider at x = -35mm
        let mut r1 = make_component("R1", ComponentKind::Resistor, Vec2::new(-35.0, -5.0));
        r1.params.primary_value = 10_000.0;
        r1.pins[0].net_name = "VCC".into();
        r1.pins[1].net_name = "NEAR_SIG".into();
        let mut r2 = make_component("R2", ComponentKind::Resistor, Vec2::new(-35.0, 5.0));
        r2.params.primary_value = 10_000.0;
        r2.pins[0].net_name = "NEAR_SIG".into();
        r2.pins[1].net_name = "GND".into();

        // Far divider at x = +35mm
        let mut r3 = make_component("R3", ComponentKind::Resistor, Vec2::new(35.0, -5.0));
        r3.params.primary_value = 10_000.0;
        r3.pins[0].net_name = "VCC".into();
        r3.pins[1].net_name = "FAR_SIG".into();
        let mut r4 = make_component("R4", ComponentKind::Resistor, Vec2::new(35.0, 5.0));
        r4.params.primary_value = 10_000.0;
        r4.pins[0].net_name = "FAR_SIG".into();
        r4.pins[1].net_name = "GND".into();

        circuit.components.extend([v1, r1, r2, r3, r4]);
        circuit.spatial_noise_probes.push(SpatialNoiseSource {
            id: "EMI1".into(),
            label: "EMI Spot (-35, 0)".into(),
            kind: NoiseSourceKind::EmiRadiator,
            position_mm: Vec2::new(-35.0, 0.0),
            radius_mm: 14.0,
            amplitude_v: 2.5,
            frequency_hz: 60.0,
            enabled: true,
        });

        let mut sim = LiveSimulator::new(circuit, SimulationConfig::default());
        sim.solve_dc_operating_point();
        let mut near_dev = 0.0f64;
        let mut far_dev = 0.0f64;
        for _ in 0..40 {
            let f = sim.step(0.001);
            let vn = *f.node_voltages_v.get("NEAR_SIG").unwrap_or(&2.5);
            let vf = *f.node_voltages_v.get("FAR_SIG").unwrap_or(&2.5);
            near_dev = near_dev.max((vn - 2.5).abs());
            far_dev = far_dev.max((vf - 2.5).abs());
        }
        assert!(
            near_dev > 1.0,
            "expected strong EMI coupling on NEAR_SIG near probe, got max dev {near_dev:.3}V"
        );
        assert!(
            far_dev < 0.05,
            "expected distant FAR_SIG outside coupling radius to remain clean, got max dev {far_dev:.3}V"
        );
    }

    #[test]
    fn test_fmea_open_and_short_fault_injection() {
        let yaml = r#"
opencircuit: v1
name: FMEA Divider
components:
  V1: { type: voltage_source, value: 10V }
  R1: { type: resistor, value: 1k }
  R2: { type: resistor, value: 1k }
nets:
  VCC: [V1.+, R1.1]
  MID: [R1.2, R2.1]
  GND: [V1.-, R2.2]
"#;
        let (mut c, _) = compile_yaml(yaml).unwrap();
        // Normal: MID = 5.0V
        let mut s0 = LiveSimulator::new(c.clone(), SimulationConfig::default());
        let f0 = s0.solve_dc_operating_point();
        assert!((f0.node_voltages_v["MID"] - 5.0).abs() < 0.05);

        // Open R1: MID drops to ~0V
        c.components
            .iter_mut()
            .find(|x| x.id == "R1")
            .unwrap()
            .metadata
            .insert("fault".into(), "open".into());
        let mut s1 = LiveSimulator::new(c.clone(), SimulationConfig::default());
        let f1 = s1.solve_dc_operating_point();
        assert!(f1.node_voltages_v["MID"].abs() < 0.05);

        // Short R1: MID pulls straight up to ~10V!
        c.components
            .iter_mut()
            .find(|x| x.id == "R1")
            .unwrap()
            .metadata
            .insert("fault".into(), "short".into());
        let mut s2 = LiveSimulator::new(c, SimulationConfig::default());
        let f2 = s2.solve_dc_operating_point();
        assert!((f2.node_voltages_v["MID"] - 10.0).abs() < 0.15);
    }

    #[test]
    fn test_active_mixed_signal_bridge_schmitt_hysteresis_and_level_shifter() {
        // 1. Schmitt trigger comparator with hysteresis band [v_il = 1.0V, v_ih = 2.0V] driving 3.3V digital output
        let yaml_schmitt = r#"
opencircuit: v1
name: Schmitt Hysteresis Bridge Test
components:
  V1: { type: voltage_source, value: 0.5V }
  R_IN: { type: resistor, value: 1k }
  R_LOAD: { type: resistor, value: 10k }
nets:
  ANALOG_IN: [V1.+, R_IN.1]
  SENSE: [R_IN.2]
  DIG_OUT: [R_LOAD.1]
  GND: [V1.-, R_LOAD.2]
domains:
  SENSE: { kind: analog, voltage_nom_v: 3.3 }
  DIG_OUT: { kind: digital, voltage_nom_v: 3.3 }
bridges:
  - id: BR_SCHMITT
    kind: schmitt_comparator
    from_net: SENSE
    to_net: DIG_OUT
    v_il_v: 1.0
    v_ih_v: 2.0
"#;
        let (mut c, _) = compile_yaml(yaml_schmitt).unwrap();
        let mut sim = LiveSimulator::new(c.clone(), SimulationConfig::default());
        let f_lo = sim.solve_dc_operating_point();
        assert!(
            f_lo.node_voltages_v["DIG_OUT"] < 0.2,
            "below v_ih, DIG_OUT should start LOW, got {}",
            f_lo.node_voltages_v["DIG_OUT"]
        );

        // Raise input into hysteresis band (1.5V): must STAY LOW!
        c.component_mut("V1").unwrap().params.primary_value = 1.5;
        sim.update_circuit(c.clone());
        let _ = sim.step(0.001);
        let f_mid_rise = sim.step(0.001);
        assert!(
            f_mid_rise.node_voltages_v["DIG_OUT"] < 0.2,
            "rising inside hysteresis band (1.5V < 2.0V) must remain LOW, got {}",
            f_mid_rise.node_voltages_v["DIG_OUT"]
        );

        // Cross above v_ih (2.4V): must flip HIGH to ~3.3V!
        c.component_mut("V1").unwrap().params.primary_value = 2.4;
        sim.update_circuit(c.clone());
        let _ = sim.step(0.001);
        let f_hi = sim.step(0.001);
        assert!(
            (f_hi.node_voltages_v["DIG_OUT"] - 3.3).abs() < 0.15,
            "above v_ih (2.4V > 2.0V) must flip HIGH (~3.3V), got {}",
            f_hi.node_voltages_v["DIG_OUT"]
        );

        // Drop back into hysteresis band (1.5V): must STAY HIGH (true Schmitt hysteresis!)
        c.component_mut("V1").unwrap().params.primary_value = 1.5;
        sim.update_circuit(c.clone());
        let _ = sim.step(0.001);
        let f_mid_fall = sim.step(0.001);
        assert!(
            (f_mid_fall.node_voltages_v["DIG_OUT"] - 3.3).abs() < 0.15,
            "falling inside hysteresis band (1.5V > 1.0V) must latch HIGH, got {}",
            f_mid_fall.node_voltages_v["DIG_OUT"]
        );

        // Drop below v_il (0.7V): must flip back LOW!
        c.component_mut("V1").unwrap().params.primary_value = 0.7;
        sim.update_circuit(c.clone());
        let _ = sim.step(0.001);
        let f_back_lo = sim.step(0.001);
        assert!(
            f_back_lo.node_voltages_v["DIG_OUT"] < 0.2,
            "below v_il (0.7V < 1.0V) must flip LOW, got {}",
            f_back_lo.node_voltages_v["DIG_OUT"]
        );

        // 2. Level shifter translating 1.8V digital input domain to 5.0V output domain rail
        let yaml_lvl = r#"
opencircuit: v1
name: Level Shifter 1V8 to 5V
components:
  V1: { type: voltage_source, value: 1.8V }
  R_IN: { type: resistor, value: 1k }
  R_LOAD: { type: resistor, value: 10k }
nets:
  BUS_1V8: [V1.+, R_IN.1]
  IN_1V8: [R_IN.2]
  OUT_5V: [R_LOAD.1]
  GND: [V1.-, R_LOAD.2]
domains:
  IN_1V8: { kind: digital, voltage_nom_v: 1.8 }
  OUT_5V: { kind: digital, voltage_nom_v: 5.0 }
bridges:
  - id: U_SHIFT
    kind: level_shifter
    from_net: IN_1V8
    to_net: OUT_5V
"#;
        let (c_lvl, _) = compile_yaml(yaml_lvl).unwrap();
        let mut s_lvl = LiveSimulator::new(c_lvl, SimulationConfig::default());
        let f_lvl = s_lvl.solve_dc_operating_point();
        let v_out = f_lvl.node_voltages_v["OUT_5V"];
        assert!(
            (v_out - 5.0).abs() < 0.15,
            "expected 1.8V->5.0V level shifter to drive ~5.0V on OUT_5V, got {v_out:.3}V"
        );
    }
}

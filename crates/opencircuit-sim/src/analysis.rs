use crate::solver::LiveSimulator;
use opencircuit_core::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParametricPoint {
    pub param_value: f64,
    pub node_voltages_v: BTreeMap<String, f64>,
    pub total_power_w: f64,
    pub peak_temperature_c: f64,
    pub component_current_ma: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParametricSweepResult {
    pub component_id: String,
    pub start_value: f64,
    pub stop_value: f64,
    pub unit: String,
    pub points: Vec<ParametricPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloStat {
    pub name: String,
    pub nominal: f64,
    pub min: f64,
    pub mean: f64,
    pub max: f64,
    pub std_dev: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloResult {
    pub trials: usize,
    pub net_stats: Vec<MonteCarloStat>,
    pub total_power: MonteCarloStat,
    pub peak_temperature: MonteCarloStat,
}

/// Sweeps a component's primary electrical parameter from `start` to `stop` across `steps` points
/// and evaluates the steady-state DC operating point + coupled thermal response at each step.
pub fn run_parametric_sweep(
    circuit: &Circuit,
    component_id: &str,
    start_value: f64,
    stop_value: f64,
    steps: usize,
) -> ParametricSweepResult {
    let steps = steps.clamp(3, 64);
    let unit = circuit
        .component(component_id)
        .map(|c| c.kind.primary_unit().to_string())
        .unwrap_or_default();

    let mut points = Vec::with_capacity(steps);
    let cfg = SimulationConfig {
        mode: AnalysisMode::DcOperatingPoint,
        include_parasitics: true,
        include_thermal: true,
        ..Default::default()
    };

    for i in 0..steps {
        let frac = i as f64 / (steps - 1) as f64;
        let val = start_value + (stop_value - start_value) * frac;
        let mut cloned = circuit.clone();
        if let Some(comp) = cloned.component_mut(component_id) {
            comp.params.primary_value = val;
        }
        let mut sim = LiveSimulator::new(cloned, cfg.clone());
        let frame = sim.solve_dc_operating_point();
        let comp_i_ma = frame
            .component_states
            .get(component_id)
            .map(|s| s.current_a.abs() * 1000.0)
            .unwrap_or(0.0);
        points.push(ParametricPoint {
            param_value: val,
            node_voltages_v: frame.node_voltages_v,
            total_power_w: frame.total_power_w,
            peak_temperature_c: frame.peak_temperature_c,
            component_current_ma: comp_i_ma,
        });
    }

    ParametricSweepResult {
        component_id: component_id.to_string(),
        start_value,
        stop_value,
        unit,
        points,
    }
}

/// Runs deterministic Monte Carlo manufacturing tolerance analysis using every component's
/// `parasitics.tolerance_ratio` (Gaussian Box-Muller perturbation) across `trials` boards!
pub fn run_monte_carlo(circuit: &Circuit, trials: usize, seed: u64) -> MonteCarloResult {
    let trials = trials.clamp(5, 100);
    let cfg = SimulationConfig {
        mode: AnalysisMode::DcOperatingPoint,
        include_parasitics: true,
        include_thermal: true,
        ..Default::default()
    };

    // Baseline nominal operating point
    let mut nom_sim = LiveSimulator::new(circuit.clone(), cfg.clone());
    let nom_frame = nom_sim.solve_dc_operating_point();

    let mut net_samples: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for net in &circuit.nets {
        if !net.is_ground {
            net_samples.insert(net.name.clone(), Vec::with_capacity(trials));
        }
    }
    let mut power_samples = Vec::with_capacity(trials);
    let mut temp_samples = Vec::with_capacity(trials);

    let mut rng_state = seed.wrapping_add(0xD1B54A32D192ED03);
    let mut next_u01 = || -> f64 {
        rng_state = rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((rng_state >> 11) as f64 / ((1u64 << 53) as f64)).clamp(1e-9, 1.0 - 1e-9)
    };

    for _ in 0..trials {
        let mut perturbed = circuit.clone();
        for comp in &mut perturbed.components {
            let tol = comp.params.parasitics.tolerance_ratio;
            if tol > 1e-6
                && matches!(
                    comp.kind,
                    ComponentKind::Resistor
                        | ComponentKind::Capacitor
                        | ComponentKind::Inductor
                        | ComponentKind::Led
                        | ComponentKind::Diode
                        | ComponentKind::MosfetN
                        | ComponentKind::MosfetP
                        | ComponentKind::BjtNpn
                )
            {
                let u1 = next_u01();
                let u2 = next_u01();
                // Truncated Gaussian within ±3 sigma where 3 sigma = tolerance_ratio
                let z = ((-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos())
                    .clamp(-3.0, 3.0);
                let factor = 1.0 + (z / 3.0) * tol;
                comp.params.primary_value = (comp.params.primary_value * factor).max(1e-12);
            }
        }

        let mut sim = LiveSimulator::new(perturbed, cfg.clone());
        let frame = sim.solve_dc_operating_point();
        power_samples.push(frame.total_power_w);
        temp_samples.push(frame.peak_temperature_c);
        for (net, samples) in &mut net_samples {
            samples.push(*frame.node_voltages_v.get(net).unwrap_or(&0.0));
        }
    }

    let net_stats = net_samples
        .into_iter()
        .map(|(name, samples)| {
            let nom = *nom_frame.node_voltages_v.get(&name).unwrap_or(&0.0);
            summarize_stat(name, nom, &samples)
        })
        .collect();

    MonteCarloResult {
        trials,
        net_stats,
        total_power: summarize_stat("Total Power (W)".into(), nom_frame.total_power_w, &power_samples),
        peak_temperature: summarize_stat(
            "Peak Temp (°C)".into(),
            nom_frame.peak_temperature_c,
            &temp_samples,
        ),
    }
}

fn summarize_stat(name: String, nominal: f64, samples: &[f64]) -> MonteCarloStat {
    if samples.is_empty() {
        return MonteCarloStat {
            name,
            nominal,
            min: nominal,
            mean: nominal,
            max: nominal,
            std_dev: 0.0,
        };
    }
    let n = samples.len() as f64;
    let mean = samples.iter().sum::<f64>() / n;
    let min = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let max = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let var = samples.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
    MonteCarloStat {
        name,
        nominal,
        min,
        mean,
        max,
        std_dev: var.sqrt(),
    }
}

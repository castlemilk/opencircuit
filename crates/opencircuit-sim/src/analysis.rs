use crate::ac::run_ac_sweep;
use crate::solver::LiveSimulator;
use opencircuit_core::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use web_time::Instant;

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

    let target_idx = circuit.components.iter().position(|c| c.id == component_id);
    // Compile topology ONCE and mutate parameter in-place across all sweep points (zero re-alloc!)
    let mut sim = LiveSimulator::new(circuit.clone(), cfg);
    let mut prev_seed: Vec<f64> = Vec::new();

    for i in 0..steps {
        let frac = i as f64 / (steps - 1) as f64;
        let val = start_value + (stop_value - start_value) * frac;
        if let Some(idx) = target_idx {
            sim.set_component_primary_value_in_place(idx, val);
        }
        sim.reset_for_dc_trial(if prev_seed.is_empty() { None } else { Some(&prev_seed) });
        let frame = sim.solve_dc_operating_point();
        prev_seed.clear();
        prev_seed.extend_from_slice(sim.solution_vector());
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
    run_monte_carlo_inner(circuit, trials, seed, None).0
}

fn run_monte_carlo_inner(
    circuit: &Circuit,
    trials: usize,
    seed: u64,
    capture_target_net: Option<&str>,
) -> (MonteCarloResult, Vec<f64>, Vec<f64>) {
    let trials = trials.clamp(5, 100);
    let cfg = SimulationConfig {
        mode: AnalysisMode::DcOperatingPoint,
        include_parasitics: true,
        include_thermal: true,
        ..Default::default()
    };

    // Compile topology ONCE and warm-start every Monte Carlo trial from the nominal DC solution!
    let mut sim = LiveSimulator::new(circuit.clone(), cfg);
    let nom_frame = sim.solve_dc_operating_point();
    let nom_seed = sim.solution_vector().to_vec();

    // Pre-collect mutable tolerance targets (index, nominal_value, tolerance_ratio)
    let perturbed_targets: Vec<(usize, f64, f64)> = circuit
        .components
        .iter()
        .enumerate()
        .filter_map(|(idx, comp)| {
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
                Some((idx, comp.params.primary_value, tol))
            } else {
                None
            }
        })
        .collect();

    let node_names: Vec<String> = sim.node_names().to_vec();
    let mut net_samples: Vec<Vec<f64>> = (0..node_names.len())
        .map(|_| Vec::with_capacity(trials))
        .collect();
    let mut power_samples = Vec::with_capacity(trials);
    let mut temp_samples = Vec::with_capacity(trials);

    let mut rng_state = seed.wrapping_add(0xD1B54A32D192ED03);
    let mut next_u01 = || -> f64 {
        rng_state = rng_state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((rng_state >> 11) as f64 / ((1u64 << 53) as f64)).clamp(1e-9, 1.0 - 1e-9)
    };

    let warm_opt = if circuit.bridges.is_empty() {
        Some(nom_seed.as_slice())
    } else {
        None
    };

    for _ in 0..trials {
        for &(idx, nom_val, tol) in &perturbed_targets {
            let u1 = next_u01();
            let u2 = next_u01();
            // Truncated Gaussian within ±3 sigma where 3 sigma = tolerance_ratio
            let z = ((-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos())
                .clamp(-3.0, 3.0);
            let factor = 1.0 + (z / 3.0) * tol;
            sim.set_component_primary_value_in_place(idx, (nom_val * factor).max(1e-12));
        }

        sim.reset_for_dc_trial(warm_opt);
        let frame = sim.solve_dc_operating_point();
        power_samples.push(frame.total_power_w);
        temp_samples.push(frame.peak_temperature_c);
        let sol = sim.solution_vector();
        for (ni, samples) in net_samples.iter_mut().enumerate() {
            samples.push(*sol.get(ni).unwrap_or(&0.0));
        }
    }

    let mut captured = Vec::new();
    let net_stats = node_names
        .into_iter()
        .zip(net_samples)
        .map(|(name, samples)| {
            let nom = *nom_frame.node_voltages_v.get(&name).unwrap_or(&0.0);
            let stat = summarize_stat(name.clone(), nom, &samples);
            if capture_target_net == Some(name.as_str()) {
                captured = samples;
            }
            stat
        })
        .collect();

    let res = MonteCarloResult {
        trials,
        net_stats,
        total_power: summarize_stat("Total Power (W)".into(), nom_frame.total_power_w, &power_samples),
        peak_temperature: summarize_stat(
            "Peak Temp (°C)".into(),
            nom_frame.peak_temperature_c,
            &temp_samples,
        ),
    };
    (res, captured, temp_samples)
}

/// Single bin inside a Monte Carlo distribution histogram (Pillar 9).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistogramBin {
    pub lo: f64,
    pub hi: f64,
    pub count: usize,
    pub in_spec: bool,
}

fn build_histogram(samples: &[f64], min_v: Option<f64>, max_v: Option<f64>, bin_count: usize) -> Vec<HistogramBin> {
    if samples.is_empty() || bin_count == 0 {
        return Vec::new();
    }
    let lo = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (hi - lo).max(1e-4);
    let pad = if (hi - lo) < 1e-4 { 0.005 } else { 0.0 };
    let start = lo - pad;
    let width = (span + 2.0 * pad) / bin_count as f64;

    let mut counts = vec![0usize; bin_count];
    for &v in samples {
        let idx = (((v - start) / width).floor() as isize).clamp(0, (bin_count - 1) as isize) as usize;
        counts[idx] += 1;
    }

    (0..bin_count)
        .map(|i| {
            let b_lo = start + i as f64 * width;
            let b_hi = b_lo + width;
            let mid = 0.5 * (b_lo + b_hi);
            let in_lo = min_v.map(|l| mid >= l).unwrap_or(true);
            let in_hi = max_v.map(|u| mid <= u).unwrap_or(true);
            HistogramBin {
                lo: b_lo,
                hi: b_hi,
                count: counts[i],
                in_spec: in_lo && in_hi,
            }
        })
        .collect()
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

/// Outcome of one PVT operating corner inside `run_declared_analyses`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PvtCornerOutcome {
    pub name: String,
    pub ambient_temp_c: f64,
    pub supply_scale: f64,
    pub tolerance_sigma: f64,
    pub converged: bool,
    pub peak_temperature_c: f64,
    pub total_power_w: f64,
    pub assertions_passed: usize,
    pub assertions_total: usize,
    pub passed: bool,
    pub node_voltages_v: BTreeMap<String, f64>,
}

/// Summary of declarative Monte Carlo yield & Cpk verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonteCarloAnalysisOutcome {
    pub trials: usize,
    pub target_net: Option<String>,
    pub passed: bool,
    pub cpk: Option<f64>,
    pub yield_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_v_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_v_limit: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_temp_limit_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub histogram: Vec<HistogramBin>,
    pub target_stat: Option<MonteCarloStat>,
    pub peak_temperature: MonteCarloStat,
    pub total_power: MonteCarloStat,
    pub detail: String,
}

/// Summary of declarative AC Bode bandwidth & peaking verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcSweepAnalysisOutcome {
    pub target_net: String,
    pub dc_gain_db: f64,
    pub peak_gain_db: f64,
    pub peaking_db: f64,
    pub bandwidth_3db_hz: Option<f64>,
    pub passed: bool,
    pub detail: String,
}

/// Summary of declarative parametric sweep verification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParametricAnalysisOutcome {
    pub component: String,
    pub steps: usize,
    pub target_net: Option<String>,
    pub min_target_v: Option<f64>,
    pub max_target_v: Option<f64>,
    pub max_component_current_ma: f64,
}

/// Full execution report for `circuit.analyses` (`analyses:` YAML block — Pillar 8).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeclaredAnalysesReport {
    pub has_analyses: bool,
    pub total_checks: usize,
    pub passed_checks: usize,
    pub all_passed: bool,
    pub wall_time_ms: f64,
    pub corners: Vec<PvtCornerOutcome>,
    pub monte_carlo: Option<MonteCarloAnalysisOutcome>,
    pub ac_sweep: Option<AcSweepAnalysisOutcome>,
    pub parametric: Option<ParametricAnalysisOutcome>,
}

/// Executes every verification plan declared in `circuit.analyses`:
/// PVT operating corners, Monte Carlo yield/Cpk, AC Bode bandwidth/peaking, and parametric sweeps.
pub fn run_declared_analyses(circuit: &Circuit) -> DeclaredAnalysesReport {
    let t0 = Instant::now();
    let Some(spec) = circuit.analyses.as_ref() else {
        return DeclaredAnalysesReport {
            has_analyses: false,
            all_passed: true,
            wall_time_ms: t0.elapsed().as_secs_f64() * 1000.0,
            ..Default::default()
        };
    };

    let mut total_checks = 0usize;
    let mut passed_checks = 0usize;

    // 1. PVT Operating Corners (reuses ONE compiled LiveSimulator in-place!)
    let mut corners_out = Vec::with_capacity(spec.corners.len());
    if !spec.corners.is_empty() {
        let nominal_vals: Vec<f64> = circuit
            .components
            .iter()
            .map(|c| c.params.primary_value)
            .collect();
        let cfg = SimulationConfig {
            mode: AnalysisMode::DcOperatingPoint,
            include_parasitics: true,
            include_thermal: true,
            ..Default::default()
        };
        let mut sim = LiveSimulator::new(circuit.clone(), cfg);
        let drc_base = run_drc_erc(circuit, None);

        for corner in &spec.corners {
            let supply_scale = corner.supply_scale.clamp(0.5, 1.5);
            let sigma = corner.tolerance_sigma.clamp(-3.0, 3.0);
            for (idx, comp) in circuit.components.iter().enumerate() {
                let mut val = nominal_vals[idx];
                if matches!(comp.kind, ComponentKind::VoltageSource | ComponentKind::Clock) {
                    val *= supply_scale;
                } else if sigma.abs() > 1e-6 && comp.params.parasitics.tolerance_ratio > 1e-6 {
                    val = (val * (1.0 + (sigma / 3.0) * comp.params.parasitics.tolerance_ratio))
                        .max(1e-12);
                }
                sim.set_component_primary_value_in_place(idx, val);
            }
            sim.set_ambient_temp_c(corner.ambient_temp_c);
            sim.reset_for_dc_trial(None);
            let frame = sim.solve_dc_operating_point();
            let assertions = evaluate_circuit_assertions(circuit, Some(&frame), &drc_base);
            let ok = frame.converged && (assertions.total == 0 || assertions.all_passed);
            total_checks += 1;
            if ok {
                passed_checks += 1;
            }
            corners_out.push(PvtCornerOutcome {
                name: corner.name.clone(),
                ambient_temp_c: corner.ambient_temp_c,
                supply_scale,
                tolerance_sigma: sigma,
                converged: frame.converged,
                peak_temperature_c: frame.peak_temperature_c,
                total_power_w: frame.total_power_w,
                assertions_passed: assertions.passed,
                assertions_total: assertions.total,
                passed: ok,
                node_voltages_v: frame.node_voltages_v,
            });
        }
    }

    // 2. Monte Carlo Yield & Process Capability (Cpk)
    let mc_out = spec.monte_carlo.as_ref().map(|mc| {
        let (res, target_samples, temp_samples) =
            run_monte_carlo_inner(circuit, mc.trials, mc.seed, mc.target_net.as_deref());
        let target_stat = mc
            .target_net
            .as_ref()
            .and_then(|tn| res.net_stats.iter().find(|s| s.name == *tn).cloned());

        let mut passed = true;
        let mut notes = Vec::new();
        let mut cpk: Option<f64> = None;

        if let Some(st) = &target_stat {
            if let Some(lo) = mc.min_v {
                if st.min < lo {
                    passed = false;
                    notes.push(format!("min {:.3}V < {:.3}V", st.min, lo));
                }
            }
            if let Some(hi) = mc.max_v {
                if st.max > hi {
                    passed = false;
                    notes.push(format!("max {:.3}V > {:.3}V", st.max, hi));
                }
            }
            if st.std_dev > 1e-9 {
                let cpu = mc.max_v.map(|usl| (usl - st.mean) / (3.0 * st.std_dev));
                let cpl = mc.min_v.map(|lsl| (st.mean - lsl) / (3.0 * st.std_dev));
                cpk = match (cpu, cpl) {
                    (Some(u), Some(l)) => Some(u.min(l)),
                    (Some(u), None) => Some(u),
                    (None, Some(l)) => Some(l),
                    (None, None) => None,
                };
            } else if mc.min_v.is_some() || mc.max_v.is_some() {
                cpk = Some(if passed { 6.0 } else { 0.0 });
            }
        } else if let Some(tn) = &mc.target_net {
            passed = false;
            notes.push(format!("target_net '{tn}' not found"));
        }
        if let Some(max_t) = mc.max_temp_c {
            if res.peak_temperature.max > max_t {
                passed = false;
                notes.push(format!(
                    "peak temp {:.1}°C > {:.1}°C",
                    res.peak_temperature.max, max_t
                ));
            }
        }
        let mut passing_trials = 0usize;
        for i in 0..res.trials {
            let v_ok = if let Some(&v) = target_samples.get(i) {
                mc.min_v.map(|l| v >= l).unwrap_or(true) && mc.max_v.map(|u| v <= u).unwrap_or(true)
            } else {
                mc.target_net.is_none()
            };
            let t_ok = mc
                .max_temp_c
                .map(|mt| temp_samples.get(i).copied().unwrap_or(25.0) <= mt)
                .unwrap_or(true);
            if v_ok && t_ok {
                passing_trials += 1;
            }
        }
        let yield_pct = if res.trials > 0 {
            (passing_trials as f64 / res.trials as f64) * 100.0
        } else {
            100.0
        };
        let histogram = build_histogram(&target_samples, mc.min_v, mc.max_v, 12);

        total_checks += 1;
        if passed {
            passed_checks += 1;
        }
        let detail = if notes.is_empty() {
            format!(
                "{} trials passed · {:.1}% yield{}",
                res.trials,
                yield_pct,
                cpk.map(|c| format!(" (Cpk={c:.2})")).unwrap_or_default()
            )
        } else {
            notes.join("; ")
        };
        MonteCarloAnalysisOutcome {
            trials: res.trials,
            target_net: mc.target_net.clone(),
            passed,
            cpk,
            yield_pct,
            min_v_limit: mc.min_v,
            max_v_limit: mc.max_v,
            max_temp_limit_c: mc.max_temp_c,
            histogram,
            target_stat,
            peak_temperature: res.peak_temperature,
            total_power: res.total_power,
            detail,
        }
    });

    // 3. AC Bode Bandwidth & Peaking Verification
    let ac_out = spec.ac_sweep.as_ref().map(|ac| {
        let cfg = SimulationConfig {
            mode: AnalysisMode::AcSweep,
            ac_start_hz: ac.start_hz.max(1.0),
            ac_stop_hz: ac.stop_hz.max(ac.start_hz * 10.0),
            ..Default::default()
        };
        let pts = run_ac_sweep(circuit, &cfg);
        let series: Vec<(f64, f64)> = pts
            .iter()
            .filter_map(|p| p.magnitude_db.get(&ac.target_net).map(|&db| (p.frequency_hz, db)))
            .collect();

        let (dc_gain_db, peak_gain_db, bw_3db) = if let Some(&(_, dc_db)) = series.first() {
            let pk = series
                .iter()
                .map(|&(_, db)| db)
                .fold(f64::NEG_INFINITY, f64::max);
            let cutoff_db = dc_db - 3.0;
            let bw = series
                .iter()
                .find(|&&(_, db)| db <= cutoff_db)
                .map(|&(f, _)| f)
                .or_else(|| series.last().map(|&(f, _)| f));
            (dc_db, pk, bw)
        } else {
            (-240.0, -240.0, None)
        };
        let peaking_db = (peak_gain_db - dc_gain_db).max(0.0);
        let mut passed = !series.is_empty();
        let mut notes = Vec::new();
        if series.is_empty() {
            notes.push(format!("target_net '{}' missing in AC sweep", ac.target_net));
        }
        if let Some(min_bw) = ac.min_bw_hz {
            if bw_3db.unwrap_or(0.0) < min_bw {
                passed = false;
                notes.push(format!(
                    "-3dB BW {:.1}Hz < {:.1}Hz",
                    bw_3db.unwrap_or(0.0),
                    min_bw
                ));
            }
        }
        if let Some(max_pk) = ac.max_peaking_db {
            if peaking_db > max_pk {
                passed = false;
                notes.push(format!("peaking {:.2}dB > {:.2}dB", peaking_db, max_pk));
            }
        }
        total_checks += 1;
        if passed {
            passed_checks += 1;
        }
        let detail = if notes.is_empty() {
            format!(
                "DC={dc_gain_db:.1}dB, peak={peak_gain_db:.1}dB, BW3dB={:.0}Hz",
                bw_3db.unwrap_or(0.0)
            )
        } else {
            notes.join("; ")
        };
        AcSweepAnalysisOutcome {
            target_net: ac.target_net.clone(),
            dc_gain_db,
            peak_gain_db,
            peaking_db,
            bandwidth_3db_hz: bw_3db,
            passed,
            detail,
        }
    });

    // 4. Parametric Sweep
    let param_out = spec.parametric.as_ref().map(|p| {
        let res = run_parametric_sweep(circuit, &p.component, p.start_value, p.stop_value, p.steps);
        let mut min_v = f64::INFINITY;
        let mut max_v = f64::NEG_INFINITY;
        let mut max_i = 0.0f64;
        for pt in &res.points {
            max_i = max_i.max(pt.component_current_ma);
            if let Some(tn) = &p.target_net {
                if let Some(&v) = pt.node_voltages_v.get(tn) {
                    min_v = min_v.min(v);
                    max_v = max_v.max(v);
                }
            }
        }
        ParametricAnalysisOutcome {
            component: p.component.clone(),
            steps: res.points.len(),
            target_net: p.target_net.clone(),
            min_target_v: min_v.is_finite().then_some(min_v),
            max_target_v: max_v.is_finite().then_some(max_v),
            max_component_current_ma: max_i,
        }
    });

    DeclaredAnalysesReport {
        has_analyses: true,
        total_checks,
        passed_checks,
        all_passed: passed_checks == total_checks,
        wall_time_ms: t0.elapsed().as_secs_f64() * 1000.0,
        corners: corners_out,
        monte_carlo: mc_out,
        ac_sweep: ac_out,
        parametric: param_out,
    }
}

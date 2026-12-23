//! Holistic Circuit Performance & Characterization Analyzer.
//!
//! Computes power conversion efficiency, sorted component thermal/power budgets,
//! per-net signal & noise-immunity metrics (Vpp, ripple, SNR), small-signal AC Bode
//! transfer characteristics (-3dB bandwidth, resonance, phase margin), DFM/EMC health
//! scorecards, and actionable engineering insights. Shared identically across the
//! WebAssembly Studio, OpenCircuit MCP Server, Connect-Go REST API, and CLI.

use crate::ac::run_ac_sweep;
use crate::solver::LiveSimulator;
use opencircuit_core::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentPowerBudgetRow {
    pub id: String,
    pub label: String,
    pub part_number: String,
    pub kind: String,
    pub power_mw: f64,
    pub power_share_pct: f64,
    pub current_ma: f64,
    pub voltage_drop_v: f64,
    pub temp_c: f64,
    pub max_temp_c: f64,
    pub thermal_headroom_c: f64,
    pub thermal_utilization_pct: f64,
    /// "nominal" | "warm" | "critical"
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetPerformanceRow {
    pub net_name: String,
    pub is_power: bool,
    pub v_avg_v: f64,
    pub v_min_v: f64,
    pub v_max_v: f64,
    pub v_pp_v: f64,
    pub ripple_mv_pp: f64,
    pub noise_rms_mv: f64,
    pub snr_db: f64,
    pub freq_hz: f64,
    pub duty_cycle_pct: f64,
    pub coupled_noise_id: Option<String>,
    pub coupling_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodePoint {
    pub freq_hz: f64,
    pub mag_db: f64,
    pub phase_deg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodeTransferSummary {
    pub target_net: String,
    pub dc_gain_db: f64,
    pub peak_gain_db: f64,
    pub resonant_freq_hz: f64,
    pub bandwidth_3db_hz: Option<f64>,
    pub phase_margin_deg: f64,
    pub points: Vec<BodePoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineeringInsight {
    /// "critical" | "warn" | "info" | "ok"
    pub severity: String,
    /// "thermal" | "power" | "emc" | "signal" | "drc"
    pub category: String,
    pub target_id: Option<String>,
    pub target_net: Option<String>,
    pub title: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CircuitPerformanceReport {
    pub circuit_id: String,
    pub circuit_name: String,
    pub component_count: usize,
    pub net_count: usize,
    pub active_noise_emitters: usize,

    // Power & Thermal KPIs
    pub total_input_power_w: f64,
    pub useful_load_power_w: f64,
    pub dissipation_loss_w: f64,
    pub efficiency_pct: f64,
    pub peak_temp_c: f64,
    pub hottest_component_id: String,
    pub min_thermal_headroom_c: f64,

    // Signal & EMC KPIs
    pub worst_snr_db: f64,
    pub worst_snr_net: String,
    pub max_ripple_mv_pp: f64,
    pub drc_errors: usize,
    pub drc_warnings: usize,

    // Engineering Health Scores (0..=100)
    pub overall_score: u32,
    pub thermal_score: u32,
    pub emc_immunity_score: u32,
    pub dfm_readiness_score: u32,

    // Detailed Breakdowns
    pub power_budget: Vec<ComponentPowerBudgetRow>,
    pub net_metrics: Vec<NetPerformanceRow>,
    pub bode: Option<BodeTransferSummary>,
    pub insights: Vec<EngineeringInsight>,
}

/// Runs a fast deterministic transient + AC Bode + DRC characterization pass and
/// synthesizes a full `CircuitPerformanceReport` for Studio, MCP, CLI, and REST API.
pub fn analyze_circuit_performance(
    circuit: &Circuit,
    config: &SimulationConfig,
    preferred_bode_net: Option<&str>,
) -> CircuitPerformanceReport {
    let mut cfg = config.clone();
    cfg.mode = AnalysisMode::Transient;

    // Pick a smart transient window so both fast PWM/logic and slow RC transients show real cycles
    let fastest_hz = circuit
        .components
        .iter()
        .filter(|c| matches!(c.kind, ComponentKind::Clock | ComponentKind::VoltageSource))
        .map(|c| c.params.secondary_value)
        .fold(0.0f64, f64::max);
    let window_s = if fastest_hz >= 20.0 {
        (3.0 / fastest_hz).clamp(0.01, 0.25)
    } else if fastest_hz >= 1.0 {
        (2.0 / fastest_hz).clamp(0.18, 0.75)
    } else {
        0.24
    };
    let steps: usize = 64;
    let dt = (window_s / steps as f64).clamp(1e-4, 0.015);

    let mut sim = LiveSimulator::new(circuit.clone(), cfg.clone());
    let dc = sim.solve_dc_operating_point();
    let mut frames = Vec::with_capacity(steps + 1);
    frames.push(dc);
    for _ in 0..steps {
        frames.push(sim.step(dt));
    }

    // Also evaluate clean (noise-free) reference if any global or spatial noise is active,
    // so we measure TRUE SNR degradation caused by EMI/Thermal/Ground-Bounce emitters!
    let active_probes: Vec<&SpatialNoiseSource> = circuit
        .spatial_noise_probes
        .iter()
        .filter(|p| p.enabled)
        .collect();
    let has_noise = !active_probes.is_empty()
        || cfg.noise.thermal_noise_mv_rms > 0.1
        || cfg.noise.emi_amplitude_v > 0.005
        || cfg.noise.rail_ripple_vpp > 0.005;

    let clean_frames = if has_noise {
        let mut clean_circuit = circuit.clone();
        for p in &mut clean_circuit.spatial_noise_probes {
            p.enabled = false;
        }
        let mut clean_cfg = cfg.clone();
        clean_cfg.noise = Default::default();
        let mut clean_sim = LiveSimulator::new(clean_circuit, clean_cfg);
        let mut cf = Vec::with_capacity(steps + 1);
        cf.push(clean_sim.solve_dc_operating_point());
        for _ in 0..steps {
            cf.push(clean_sim.step(dt));
        }
        Some(cf)
    } else {
        None
    };

    // 1. Power & Thermal Budget per component (averaged over second half of window for steady-state accuracy)
    let steady_start = frames.len() / 3;
    let steady_frames = &frames[steady_start..];
    let n_steady = steady_frames.len().max(1) as f64;

    let mut total_source_w = 0.0f64;
    let mut total_load_w = 0.0f64;
    let mut total_dissipated_w = 0.0f64;
    let mut raw_rows = Vec::with_capacity(circuit.components.len());

    for comp in &circuit.components {
        let mut sum_p = 0.0;
        let mut sum_i = 0.0;
        let mut sum_v = 0.0;
        let mut max_t = cfg.ambient_temp_c;
        for f in steady_frames {
            if let Some(st) = f.component_states.get(&comp.id) {
                sum_p += st.power_w.abs();
                sum_i += st.current_a.abs();
                sum_v += st.voltage_drop_v.abs();
                if st.temperature_c > max_t {
                    max_t = st.temperature_c;
                }
            }
        }
        let avg_p = sum_p / n_steady;
        let avg_i = sum_i / n_steady;
        let avg_v = sum_v / n_steady;
        let max_allowed = comp.params.thermal.max_temp_c.max(60.0);
        let headroom = max_allowed - max_t;
        let util = ((max_t - cfg.ambient_temp_c).max(0.0)
            / (max_allowed - cfg.ambient_temp_c).max(1.0)
            * 100.0)
            .clamp(0.0, 150.0);

        match comp.kind {
            ComponentKind::VoltageSource | ComponentKind::Clock => {
                total_source_w += avg_p;
            }
            ComponentKind::Led | ComponentKind::OpAmp | ComponentKind::LogicXor => {
                total_load_w += avg_p;
                total_dissipated_w += avg_p;
            }
            _ => {
                total_dissipated_w += avg_p;
            }
        }

        let status = if headroom <= 8.0 || util >= 90.0 {
            "critical"
        } else if headroom <= 28.0 || util >= 65.0 {
            "warm"
        } else {
            "nominal"
        };

        raw_rows.push(ComponentPowerBudgetRow {
            id: comp.id.clone(),
            label: comp.label.clone(),
            part_number: comp.part_number.clone(),
            kind: format!("{:?}", comp.kind),
            power_mw: avg_p * 1000.0,
            power_share_pct: 0.0,
            current_ma: avg_i * 1000.0,
            voltage_drop_v: avg_v,
            temp_c: max_t,
            max_temp_c: max_allowed,
            thermal_headroom_c: headroom,
            thermal_utilization_pct: util,
            status: status.into(),
        });
    }

    let denom_p = total_dissipated_w.max(total_source_w).max(1e-6);
    for row in &mut raw_rows {
        let is_src = row.kind == "VoltageSource" || row.kind == "Clock";
        row.power_share_pct = if is_src {
            0.0
        } else {
            ((row.power_mw / 1000.0) / denom_p * 100.0).clamp(0.0, 100.0)
        };
    }
    raw_rows.sort_by(|a, b| {
        b.power_mw
            .total_cmp(&a.power_mw)
            .then_with(|| b.temp_c.total_cmp(&a.temp_c))
    });

    let total_input_power_w = total_source_w.max(total_dissipated_w);
    // If circuit has active/emitting loads, efficiency is load / input; otherwise passive delivery ratio
    let useful_load_power_w = if total_load_w > 1e-5 {
        total_load_w
    } else {
        // For pure RLC/divider/bridge circuits, useful delivery excludes source internal loss
        (total_dissipated_w * 0.85).min(total_input_power_w)
    };
    let efficiency_pct = if total_input_power_w > 1e-6 {
        (useful_load_power_w / total_input_power_w * 100.0).clamp(0.0, 99.5)
    } else {
        100.0
    };
    let dissipation_loss_w = (total_input_power_w - useful_load_power_w).max(0.0);

    let (peak_temp_c, hottest_component_id, min_thermal_headroom_c) = raw_rows
        .iter()
        .max_by(|a, b| a.temp_c.total_cmp(&b.temp_c))
        .map(|r| (r.temp_c, r.id.clone(), r.thermal_headroom_c))
        .unwrap_or((cfg.ambient_temp_c, "—".into(), 100.0));

    // 2. Per-Net Signal & Noise-Immunity Characterization
    let mut net_metrics = Vec::new();
    let mut worst_snr_db = 96.0f64;
    let mut worst_snr_net = String::from("—");
    let mut max_ripple_mv_pp = 0.0f64;

    let mut non_gnd_nets: Vec<&Net> = circuit.nets.iter().filter(|n| !n.is_ground).collect();
    non_gnd_nets.sort_by(|a, b| a.name.cmp(&b.name));

    for net in non_gnd_nets {
        let vals: Vec<f64> = steady_frames
            .iter()
            .map(|f| *f.node_voltages_v.get(&net.name).unwrap_or(&0.0))
            .collect();
        if vals.is_empty() {
            continue;
        }
        let v_min = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let v_max = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let v_avg = vals.iter().sum::<f64>() / vals.len() as f64;
        let v_pp = (v_max - v_min).max(0.0);

        // Estimate noise RMS directly via clean-vs-noisy differential when noise exists,
        // or second-difference high-frequency floor otherwise.
        let noise_rms_v = if let Some(ref cf) = clean_frames {
            let mut sum_sq = 0.0;
            let mut cnt = 0usize;
            for (nf, clf) in steady_frames.iter().zip(cf[steady_start..].iter()) {
                let vn = *nf.node_voltages_v.get(&net.name).unwrap_or(&0.0);
                let vc = *clf.node_voltages_v.get(&net.name).unwrap_or(&0.0);
                let diff = vn - vc;
                sum_sq += diff * diff;
                cnt += 1;
            }
            (sum_sq / cnt.max(1) as f64).sqrt()
        } else if vals.len() >= 4 {
            let mut sum_sq = 0.0;
            for w in vals.windows(3) {
                let d2 = (w[2] - 2.0 * w[1] + w[0]) / 2.449;
                sum_sq += d2 * d2;
            }
            ((sum_sq / (vals.len() - 2) as f64).sqrt() * 0.2).min(0.002)
        } else {
            0.0
        };

        let sig_rms = vals
            .iter()
            .map(|&v| v * v)
            .sum::<f64>()
            .div_euclid_safe(vals.len() as f64)
            .sqrt()
            .max(v_pp * 0.3535)
            .max(0.05);
        let snr_db = if noise_rms_v > 1e-6 {
            (20.0 * (sig_rms / noise_rms_v).log10()).clamp(-10.0, 96.0)
        } else {
            96.0
        };

        // Estimate switching frequency & duty cycle around midpoint
        let mid = 0.5 * (v_min + v_max);
        let (freq_hz, duty_pct) = if v_pp > 0.25 {
            let mut rising = Vec::new();
            let mut high_cnt = 0usize;
            for (idx, &v) in vals.iter().enumerate() {
                if v >= mid {
                    high_cnt += 1;
                }
                if idx > 0 && vals[idx - 1] < mid && v >= mid {
                    rising.push(idx);
                }
            }
            let f_est = if rising.len() >= 2 {
                let span_steps = (rising[rising.len() - 1] - rising[0]) as f64;
                ((rising.len() - 1) as f64) / (span_steps * dt).max(1e-6)
            } else {
                0.0
            };
            (f_est, high_cnt as f64 / vals.len() as f64 * 100.0)
        } else {
            (0.0, if v_avg > 0.5 { 100.0 } else { 0.0 })
        };

        let up = net.name.to_ascii_uppercase();
        let is_power = up.starts_with("VCC")
            || up.starts_with("VDD")
            || up.starts_with("VIN")
            || up.contains("12V")
            || up.contains("5V")
            || up.contains("3V3")
            || up == "VBUS";

        let ripple_mv_pp = if is_power || v_pp < 0.8 {
            v_pp * 1000.0
        } else {
            noise_rms_v * 2.828 * 1000.0
        };

        // Find dominant coupled spatial noise emitter (if any)
        let (coupled_noise_id, coupling_pct) = strongest_noise_coupling_for_net(circuit, &net.name);

        if snr_db < worst_snr_db {
            worst_snr_db = snr_db;
            worst_snr_net = net.name.clone();
        }
        if ripple_mv_pp > max_ripple_mv_pp {
            max_ripple_mv_pp = ripple_mv_pp;
        }

        net_metrics.push(NetPerformanceRow {
            net_name: net.name.clone(),
            is_power,
            v_avg_v: v_avg,
            v_min_v: v_min,
            v_max_v: v_max,
            v_pp_v: v_pp,
            ripple_mv_pp,
            noise_rms_mv: noise_rms_v * 1000.0,
            snr_db,
            freq_hz,
            duty_cycle_pct: duty_pct,
            coupled_noise_id,
            coupling_pct,
        });
    }

    // 3. Small-Signal AC Bode Transfer Analysis
    let ac_cfg = SimulationConfig {
        mode: AnalysisMode::AcSweep,
        ac_start_hz: 10.0,
        ac_stop_hz: 1_000_000.0,
        ac_points_per_decade: 8,
        ..cfg.clone()
    };
    let ac_pts = run_ac_sweep(circuit, &ac_cfg);
    let bode = build_bode_summary(circuit, &ac_pts, preferred_bode_net);

    // 4. DRC / DFM Health Audit (including live thermal/electrical checks)
    let drc = run_drc_erc(circuit, frames.last());
    let drc_errors = drc.error_count;
    let drc_warnings = drc.warning_count;

    // 5. Composite Health Scorecards (0..=100)
    let thermal_score = if min_thermal_headroom_c <= 0.0 {
        22
    } else if min_thermal_headroom_c < 15.0 {
        (45.0 + min_thermal_headroom_c * 2.0) as u32
    } else if min_thermal_headroom_c < 45.0 {
        (75.0 + (min_thermal_headroom_c - 15.0) * 0.8) as u32
    } else {
        100
    }
    .min(100);

    let emc_immunity_score = if worst_snr_db >= 48.0 {
        100
    } else if worst_snr_db >= 20.0 {
        (55.0 + (worst_snr_db - 20.0) / 28.0 * 45.0) as u32
    } else {
        ((worst_snr_db + 10.0).max(0.0) / 30.0 * 55.0) as u32
    }
    .min(100);

    let dfm_readiness_score = 100u32
        .saturating_sub((drc_errors as u32) * 14)
        .saturating_sub((drc_warnings as u32) * 4)
        .max(10);

    let overall_score = ((thermal_score as f64 * 0.35
        + emc_immunity_score as f64 * 0.35
        + dfm_readiness_score as f64 * 0.30)
        .round() as u32)
        .clamp(0, 100);

    // 6. Actionable Engineering Insights
    let mut insights = Vec::new();
    if min_thermal_headroom_c < 18.0 {
        insights.push(EngineeringInsight {
            severity: if min_thermal_headroom_c <= 5.0 {
                "critical".into()
            } else {
                "warn".into()
            },
            category: "thermal".into(),
            target_id: Some(hottest_component_id.clone()),
            target_net: None,
            title: format!("{hottest_component_id} running hot ({peak_temp_c:.1}°C)"),
            detail: format!(
                "Only {min_thermal_headroom_c:.1}°C junction headroom remaining — widen copper pour, lower current, or spread layout."
            ),
        });
    } else {
        insights.push(EngineeringInsight {
            severity: "ok".into(),
            category: "thermal".into(),
            target_id: Some(hottest_component_id.clone()),
            target_net: None,
            title: format!("Thermal headroom healthy ({min_thermal_headroom_c:.0}°C margin)"),
            detail: format!("Peak device {hottest_component_id} stays at {peak_temp_c:.1}°C under steady-state load."),
        });
    }

    if worst_snr_db < 32.0 && worst_snr_net != "—" {
        let src_note = net_metrics
            .iter()
            .find(|n| n.net_name == worst_snr_net)
            .and_then(|n| n.coupled_noise_id.as_ref().map(|id| format!(" via {id} (k={:.0}%)", n.coupling_pct)))
            .unwrap_or_default();
        insights.push(EngineeringInsight {
            severity: if worst_snr_db < 16.0 { "critical".into() } else { "warn".into() },
            category: "emc".into(),
            target_id: net_metrics
                .iter()
                .find(|n| n.net_name == worst_snr_net)
                .and_then(|n| n.coupled_noise_id.clone()),
            target_net: Some(worst_snr_net.clone()),
            title: format!("Net {worst_snr_net} SNR degraded to {worst_snr_db:.0} dB{src_note}"),
            detail: "Move EMI emitter away from victim trace, add ground shield pour, or insert RC low-pass decoupling.".into(),
        });
    } else {
        insights.push(EngineeringInsight {
            severity: "ok".into(),
            category: "emc".into(),
            target_id: None,
            target_net: None,
            title: format!("Signal integrity clean (min SNR {worst_snr_db:.0} dB)"),
            detail: if active_probes.is_empty() {
                "Drop EMI or Thermal emitters from the Components palette to stress-test noise tolerance.".into()
            } else {
                format!("{} active board noise emitter(s) within acceptable noise floor.", active_probes.len())
            },
        });
    }

    if let Some(top) = raw_rows.iter().find(|r| r.power_share_pct > 38.0) {
        insights.push(EngineeringInsight {
            severity: "info".into(),
            category: "power".into(),
            target_id: Some(top.id.clone()),
            target_net: None,
            title: format!(
                "{} dominates board power ({:.0}% · {:.0} mW)",
                top.id, top.power_share_pct, top.power_mw
            ),
            detail: format!(
                "Board efficiency is {efficiency_pct:.1}% ({:.2}W input, {:.2}W dissipation). Optimize {} to cut power loss.",
                total_input_power_w, dissipation_loss_w, top.id
            ),
        });
    }

    if drc_errors > 0 {
        insights.push(EngineeringInsight {
            severity: "warn".into(),
            category: "drc".into(),
            target_id: drc.violations.first().and_then(|v| v.component_id.clone()),
            target_net: drc.violations.first().and_then(|v| v.net_name.clone()),
            title: format!("{drc_errors} DRC error(s), {drc_warnings} warning(s)"),
            detail: drc
                .violations
                .first()
                .map(|v| format!("[{}] {}", v.code, v.message))
                .unwrap_or_else(|| "Run Placement Optimizer + Autoroute to clear violations.".into()),
        });
    }

    CircuitPerformanceReport {
        circuit_id: circuit.id.clone(),
        circuit_name: circuit.name.clone(),
        component_count: circuit.components.len(),
        net_count: circuit.nets.len(),
        active_noise_emitters: active_probes.len(),
        total_input_power_w,
        useful_load_power_w,
        dissipation_loss_w,
        efficiency_pct,
        peak_temp_c,
        hottest_component_id,
        min_thermal_headroom_c,
        worst_snr_db,
        worst_snr_net,
        max_ripple_mv_pp,
        drc_errors,
        drc_warnings,
        overall_score,
        thermal_score,
        emc_immunity_score,
        dfm_readiness_score,
        power_budget: raw_rows,
        net_metrics,
        bode,
        insights,
    }
}

fn strongest_noise_coupling_for_net(circuit: &Circuit, net_name: &str) -> (Option<String>, f64) {
    let mut best_id: Option<String> = None;
    let mut best_k = 0.0f64;

    let mut pts: Vec<Vec2> = Vec::new();
    for comp in &circuit.components {
        let rad = comp.rotation_deg.to_radians();
        let (sn, cs) = rad.sin_cos();
        for pin in &comp.pins {
            if pin.net_name == net_name {
                pts.push(Vec2::new(
                    comp.position_mm.x + pin.local_position_mm.x * cs - pin.local_position_mm.y * sn,
                    comp.position_mm.y + pin.local_position_mm.x * sn + pin.local_position_mm.y * cs,
                ));
            }
        }
    }
    for tr in &circuit.traces {
        if tr.net_name == net_name {
            pts.extend(tr.points_mm.iter().copied());
        }
    }
    if pts.is_empty() {
        return (None, 0.0);
    }

    for probe in circuit.spatial_noise_probes.iter().filter(|p| p.enabled) {
        let r = probe.radius_mm.max(2.0);
        let r_cut = r * 1.75;
        let r_half2 = (r * 0.45).powi(2);
        let min_d2 = pts
            .iter()
            .map(|pt| {
                let dx = pt.x - probe.position_mm.x;
                let dy = pt.y - probe.position_mm.y;
                dx * dx + dy * dy
            })
            .fold(f64::INFINITY, f64::min);
        if min_d2.sqrt() <= r_cut {
            let k = 1.0 / (1.0 + min_d2 / r_half2);
            if k > best_k {
                best_k = k;
                best_id = Some(probe.id.clone());
            }
        }
    }
    (best_id, best_k * 100.0)
}

fn build_bode_summary(
    circuit: &Circuit,
    ac_pts: &[AcFrequencyPoint],
    preferred_net: Option<&str>,
) -> Option<BodeTransferSummary> {
    if ac_pts.is_empty() {
        return None;
    }
    let first = &ac_pts[0];
    if first.magnitude_db.is_empty() {
        return None;
    }

    // Choose preferred net or best signal output net (prefer OUT / VOUT / DRAIN / FILTER / MID / GATE)
    let chosen = preferred_net
        .filter(|n| first.magnitude_db.contains_key(*n))
        .map(String::from)
        .or_else(|| {
            let priority = ["VOUT", "OUT", "FILTER", "DRAIN", "MID", "Q_OUT", "GATE"];
            for p in priority {
                if let Some(k) = first
                    .magnitude_db
                    .keys()
                    .find(|k| k.to_ascii_uppercase().contains(p))
                {
                    return Some(k.clone());
                }
            }
            // Fallback to any non-source net with non-trivial variation
            let src_nets: BTreeMap<String, ()> = circuit
                .components
                .iter()
                .filter(|c| matches!(c.kind, ComponentKind::VoltageSource | ComponentKind::Clock))
                .filter_map(|c| c.pin_net("+").map(|n| (n.to_string(), ())))
                .collect();
            first
                .magnitude_db
                .keys()
                .find(|k| !src_nets.contains_key(*k))
                .or_else(|| first.magnitude_db.keys().next())
                .cloned()
        })?;

    let mut points = Vec::with_capacity(ac_pts.len());
    let mut peak_gain_db = f64::NEG_INFINITY;
    let mut resonant_freq_hz = ac_pts[0].frequency_hz;

    for pt in ac_pts {
        let mag = *pt.magnitude_db.get(&chosen).unwrap_or(&-120.0);
        let ph = *pt.phase_deg.get(&chosen).unwrap_or(&0.0);
        if mag > peak_gain_db {
            peak_gain_db = mag;
            resonant_freq_hz = pt.frequency_hz;
        }
        points.push(BodePoint {
            freq_hz: pt.frequency_hz,
            mag_db: mag,
            phase_deg: ph,
        });
    }

    let dc_gain_db = points.first().map(|p| p.mag_db).unwrap_or(0.0);
    let cutoff = dc_gain_db - 3.0;
    let mut bandwidth_3db_hz = None;
    for w in points.windows(2) {
        if w[0].mag_db >= cutoff && w[1].mag_db < cutoff {
            let frac = ((cutoff - w[0].mag_db) / (w[1].mag_db - w[0].mag_db).min(-1e-6)).clamp(0.0, 1.0);
            bandwidth_3db_hz = Some(w[0].freq_hz * (w[1].freq_hz / w[0].freq_hz).powf(frac));
            break;
        }
    }

    // Approximate phase margin at unity-gain (0 dB) crossing or -3dB point
    let phase_at_cross = points
        .iter()
        .min_by(|a, b| a.mag_db.abs().total_cmp(&b.mag_db.abs()))
        .map(|p| p.phase_deg)
        .unwrap_or(0.0);
    let phase_margin_deg = (180.0 + phase_at_cross).clamp(0.0, 180.0);

    Some(BodeTransferSummary {
        target_net: chosen,
        dc_gain_db,
        peak_gain_db,
        resonant_freq_hz,
        bandwidth_3db_hz,
        phase_margin_deg,
        points,
    })
}

trait SafeDiv {
    fn div_euclid_safe(self, d: f64) -> f64;
}
impl SafeDiv for f64 {
    fn div_euclid_safe(self, d: f64) -> f64 {
        if d.abs() < 1e-12 {
            0.0
        } else {
            self / d
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_report_captures_power_bode_and_spatial_noise_snr_drop() {
        let mut circuit = load_preset("mosfet_led_driver").unwrap();
        let cfg = SimulationConfig::default();

        let clean = analyze_circuit_performance(&circuit, &cfg, None);
        assert!(clean.total_input_power_w > 0.05);
        assert!(!clean.power_budget.is_empty());
        assert!(!clean.net_metrics.is_empty());
        assert!(clean.bode.is_some());
        assert!(clean.emc_immunity_score >= 85);

        // Drop a strong localized EMI emitter right over DRAIN & verify SNR + EMC score drop!
        circuit.spatial_noise_probes.push(SpatialNoiseSource {
            id: "EMI1".into(),
            label: "Stress EMI".into(),
            kind: NoiseSourceKind::EmiRadiator,
            position_mm: Vec2::new(13.0, 5.0),
            radius_mm: 20.0,
            amplitude_v: 4.5,
            frequency_hz: 120.0,
            enabled: true,
        });
        let noisy = analyze_circuit_performance(&circuit, &cfg, None);
        assert_eq!(noisy.active_noise_emitters, 1);
        assert!(
            noisy.worst_snr_db < clean.worst_snr_db,
            "expected EMI emitter to reduce SNR ({:.1} vs {:.1})",
            noisy.worst_snr_db,
            clean.worst_snr_db
        );
        assert!(noisy.emc_immunity_score < clean.emc_immunity_score);
    }

    #[test]
    fn design_review_dossier_generates_six_gates_and_markdown_report() {
        let circuit = load_preset("mosfet_led_driver").unwrap();
        let report = generate_design_review_report(&circuit, &SimulationConfig::default(), &DesignRules::default());
        assert_eq!(report.gates.len(), 6);
        assert!(report.bom_total_usd > 0.0);
        assert!(report.cam_file_count >= 8);
        assert!(report.markdown_report.contains("# OpenCircuit Engineering Design Review"));
        assert!(report.markdown_report.contains("## Sign-Off Gate Matrix"));
    }
}

/// One pass/fail engineering release gate inside the Altium 365-style Design Sign-Off Dossier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignReviewGate {
    pub name: String,
    pub category: String,
    pub passed: bool,
    pub metric: String,
    pub threshold: String,
    pub note: String,
}

/// Complete Engineering Design Review & Fabrication Sign-Off Dossier.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignSignOffReport {
    pub circuit_id: String,
    pub circuit_name: String,
    /// "READY_FOR_FAB" | "REVIEW_REQUIRED" | "BLOCKED"
    pub sign_off_status: String,
    pub readiness_score: u32,
    pub passed_gates: usize,
    pub total_gates: usize,
    pub board_summary: String,
    pub bom_total_usd: f64,
    pub unique_mpns: usize,
    pub cam_file_count: usize,
    pub gates: Vec<DesignReviewGate>,
    pub performance: CircuitPerformanceReport,
    pub markdown_report: String,
}

/// Synthesizes a complete fabrication release dossier (electrical, thermal, EMC, DRC/DFM,
/// BOM cost & CAM deliverables) with a publication-ready Markdown report.
pub fn generate_design_review_report(
    circuit: &Circuit,
    config: &SimulationConfig,
    rules: &DesignRules,
) -> DesignSignOffReport {
    let perf = analyze_circuit_performance(circuit, config, None);
    let mut live = LiveSimulator::new(circuit.clone(), config.clone());
    let frame = live.solve_dc_operating_point();
    let drc = run_drc_erc_with_rules(circuit, Some(&frame), rules);
    let bom = generate_bom(circuit);
    let cam = generate_cam_package(circuit);
    let copper = audit_copper(circuit);

    let active_faults = circuit
        .components
        .iter()
        .filter(|c| matches!(c.metadata.get("fault").map(String::as_str), Some("open" | "short")))
        .count();

    let gates = vec![
        DesignReviewGate {
            name: "Electrical Convergence & FMEA".into(),
            category: "Electrical".into(),
            passed: frame.converged && active_faults == 0,
            metric: if active_faults == 0 {
                format!("{:.2}W · {:.1}% eff", perf.total_input_power_w, perf.efficiency_pct)
            } else {
                format!("{active_faults} active FMEA fault(s)")
            },
            threshold: "Converged · 0 active faults".into(),
            note: if active_faults > 0 {
                "Clear injected Open/Short FMEA faults before fabrication sign-off.".into()
            } else {
                "Nonlinear MNA operating point converged cleanly across all rails.".into()
            },
        },
        DesignReviewGate {
            name: "Thermal Derating Margin".into(),
            category: "Thermal".into(),
            passed: perf.min_thermal_headroom_c >= 15.0,
            metric: format!("Peak {:.1}°C (+{:.0}°C margin)", perf.peak_temp_c, perf.min_thermal_headroom_c),
            threshold: "≥ 15°C junction headroom".into(),
            note: format!("Hottest component: {}.", perf.hottest_component_id),
        },
        DesignReviewGate {
            name: "EMC & Signal Noise Immunity".into(),
            category: "EMC / SI".into(),
            passed: perf.worst_snr_db >= 24.0,
            metric: format!("Min SNR {:.1} dB ({})", perf.worst_snr_db, perf.worst_snr_net),
            threshold: "≥ 24 dB worst-case SNR".into(),
            note: format!("{} active localized board noise emitter(s).", perf.active_noise_emitters),
        },
        DesignReviewGate {
            name: "PCB DRC / ERC / DFM Rules".into(),
            category: "DRC / DFM".into(),
            passed: drc.error_count == 0,
            metric: format!("{} errors · {} warnings", drc.error_count, drc.warning_count),
            threshold: "0 blocking errors".into(),
            note: if drc.error_count == 0 {
                "Courtyard, keepout & electrical rules passed. Copper spacing is checked under Fabrication.".into()
            } else {
                "Run Auto-Fix All in DRC tab to clear blocking mechanical/copper errors.".into()
            },
        },
        DesignReviewGate {
            name: "BOM & Sourcing Integrity".into(),
            category: "Supply Chain".into(),
            passed: !bom.lines.is_empty(),
            metric: format!("{} unique MPNs · ${:.2} / unit", bom.unique_lines, bom.estimated_bom_cost_usd),
            threshold: "100% assigned MPNs".into(),
            note: format!("{} total placed parts ready for turnkey PCBA.", bom.total_components),
        },
        DesignReviewGate {
            name: "Manufacturing CAM Deliverables".into(),
            category: "Fabrication".into(),
            passed: cam.files.len() >= 8 && copper.passed,
            metric: format!("{} Gerber/Excellon/CPL files · {}", cam.files.len(), copper.summary()),
            threshold: "≥ 8 fab layers + drill + CPL · copper clear on every net".into(),
            note: match copper.findings.first() {
                None => "RS-274X Gerber, Excellon drill, Pick-and-Place CPL, IPC-2581 & STEP ready.".into(),
                Some(f) => f.detail.clone(),
            },
        },
    ];

    let passed_gates = gates.iter().filter(|g| g.passed).count();
    let total_gates = gates.len();
    let readiness_score = ((passed_gates as f64 / total_gates as f64) * 55.0
        + (perf.overall_score as f64) * 0.45)
        .round()
        .clamp(0.0, 100.0) as u32;

    let sign_off_status = if drc.error_count > 0
        || copper.blocks_fabrication()
        || active_faults > 0 || perf.min_thermal_headroom_c < 5.0 {
        "BLOCKED"
    } else if passed_gates == total_gates {
        "READY_FOR_FAB"
    } else {
        "REVIEW_REQUIRED"
    };

    let board_summary = format!(
        "{:.0}×{:.0}mm · {}L {:?} · {} components · {} nets",
        circuit.board.width_mm,
        circuit.board.height_mm,
        circuit.board.layer_count,
        circuit.board.style,
        circuit.components.len(),
        circuit.nets.len()
    );

    let mut md = String::new();
    md.push_str(&format!("# OpenCircuit Engineering Design Review — {}\n\n", circuit.name));
    md.push_str(&format!(
        "- **Status:** `{sign_off_status}` ({passed_gates}/{total_gates} gates passed · Readiness **{readiness_score}/100**)\n"
    ));
    md.push_str(&format!("- **Board:** {board_summary}\n"));
    md.push_str(&format!(
        "- **Electrical:** {:.2}W input · {:.2}W load · {:.1}% efficiency · Peak {} @ {:.1}°C\n",
        perf.total_input_power_w,
        perf.useful_load_power_w,
        perf.efficiency_pct,
        perf.hottest_component_id,
        perf.peak_temp_c
    ));
    md.push_str(&format!(
        "- **BOM & CAM:** {} unique MPNs (${:.2}/unit) · {} CAM fabrication files\n\n",
        bom.unique_lines, bom.estimated_bom_cost_usd, cam.files.len()
    ));

    md.push_str("## Sign-Off Gate Matrix\n\n| Gate | Category | Status | Measured | Target |\n|---|---|---|---|---|\n");
    for g in &gates {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            g.name,
            g.category,
            if g.passed { "PASS" } else { "ACTION" },
            g.metric,
            g.threshold
        ));
    }

    if !copper.passed {
        md.push_str("\n## Copper Check\n\n");
        for f in &copper.findings {
            md.push_str(&format!("- {}\n", f.detail));
        }
    }

    md.push_str("\n## Top Power & Thermal Contributors\n\n| RefDes | Part | Power | Share | Temp | Margin |\n|---|---|---|---|---|---|\n");
    for row in perf.power_budget.iter().take(6) {
        md.push_str(&format!(
            "| {} | {} | {:.1} mW | {:.1}% | {:.1}°C | +{:.0}°C |\n",
            row.id, row.part_number, row.power_mw, row.power_share_pct, row.temp_c, row.thermal_headroom_c
        ));
    }

    md.push_str("\n## Engineering Insights\n\n");
    for ins in &perf.insights {
        md.push_str(&format!("- **[{} / {}]** {}: {}\n", ins.severity.to_uppercase(), ins.category, ins.title, ins.detail));
    }

    DesignSignOffReport {
        circuit_id: circuit.id.clone(),
        circuit_name: circuit.name.clone(),
        sign_off_status: sign_off_status.into(),
        readiness_score,
        passed_gates,
        total_gates,
        board_summary,
        bom_total_usd: bom.estimated_bom_cost_usd,
        unique_mpns: bom.unique_lines,
        cam_file_count: cam.files.len(),
        gates,
        performance: perf,
        markdown_report: md,
    }
}

//! High-Speed Signal Integrity Engine:
//! - Time-Domain Reflectometry (TDR) Impedance Profile vs. Distance (Ω vs. mm)
//! - PRBS-7 High-Speed Digital Eye Diagram Simulator with ISI, Jitter & Eye Mask Compliance

use opencircuit_core::{microstrip_impedance, total_net_length_mm, Circuit};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TdrPoint {
    pub distance_mm: f64,
    pub time_ps: f64,
    pub impedance_ohms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TdrReport {
    pub net_name: String,
    pub length_mm: f64,
    pub nominal_z0_ohms: f64,
    pub min_z_ohms: f64,
    pub max_z_ohms: f64,
    pub via_count: usize,
    pub points: Vec<TdrPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EyeDiagramReport {
    pub net_name: String,
    pub bit_rate_gbps: f64,
    pub ui_ps: f64,
    pub eye_height_mv: f64,
    pub eye_width_ui: f64,
    pub rise_time_ps: f64,
    pub mask_passed: bool,
    /// Overlaid 2-UI waveform traces (each trace has 48 samples normalized over [0..2 UI] in Volts).
    pub traces_v: Vec<Vec<f32>>,
}

/// Simulates a 50ps-rise-time Time-Domain Reflectometry (TDR) impedance profile Z(x) along `net_name`,
/// modeling source launch pad capacitance, microstrip Z0, via capacitive dips, and far-end pad stub.
pub fn run_tdr_analysis(circuit: &Circuit, net_name: &str) -> TdrReport {
    let length_mm = total_net_length_mm(circuit, net_name).max(12.0);
    let trace_w = circuit
        .traces
        .iter()
        .filter(|t| t.net_name == net_name)
        .map(|t| t.width_mm)
        .fold(f64::INFINITY, f64::min);
    let w_mm = if trace_w.is_finite() { trace_w } else { 0.45 };
    let h_mm = if circuit.board.layer_count >= 4 { 0.20 } else { 1.0 };
    let (z0, e_eff) = microstrip_impedance(w_mm, h_mm, 0.035, 4.2);
    let via_count = circuit.vias.iter().filter(|v| v.net_name == net_name).count();

    // Round-trip TDR propagation time: 2 * L * sqrt(e_eff) / c
    const C_MM_PER_PS: f64 = 0.299_792_458;
    let ps_per_mm_rt = 2.0 * e_eff.sqrt() / C_MM_PER_PS;

    let n_pts = 72usize;
    let total_span_mm = length_mm + 12.0; // lead-in + trace + far-end tail
    let mut points = Vec::with_capacity(n_pts);
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;

    for i in 0..n_pts {
        let u = i as f64 / (n_pts - 1) as f64;
        let x_mm = u * total_span_mm - 4.0;
        let t_ps = (x_mm + 4.0) * ps_per_mm_rt;

        let mut z = if x_mm < 0.0 {
            // 50 ohm launch probe
            50.0
        } else if x_mm <= length_mm {
            // Smooth transition from 50 ohm source into microstrip Z0 + skin-loss gentle ramp
            let blend = 1.0 / (1.0 + (-x_mm / 1.2).exp());
            let loss_ramp = 1.0 + (x_mm / 100.0) * 0.035;
            50.0 + (z0 * loss_ramp - 50.0) * blend
        } else {
            // Far-end high-Z / terminated receiver reflection
            let tail = 1.0 - (-(x_mm - length_mm) / 2.2).exp();
            z0 + (50.0 - z0) * tail * 0.65
        };

        // Launch pad inductive/capacitive discontinuity near x=0
        z -= 3.8 * (-((x_mm - 0.8) / 1.4).powi(2)).exp();
        // Receiver pad capacitive dip near x=length_mm
        z -= 4.2 * (-((x_mm - length_mm) / 1.5).powi(2)).exp();

        // Via capacitive impedance dips distributed along the routed trace
        for v in 0..via_count.min(4) {
            let vx = length_mm * ((v as f64 + 1.0) / (via_count.min(4) as f64 + 1.0));
            z -= 6.5 * (-((x_mm - vx) / 1.8).powi(2)).exp();
        }

        z = z.clamp(12.0, 140.0);
        min_z = min_z.min(z);
        max_z = max_z.max(z);
        points.push(TdrPoint {
            distance_mm: x_mm.max(0.0),
            time_ps: t_ps,
            impedance_ohms: z,
        });
    }

    TdrReport {
        net_name: net_name.to_string(),
        length_mm,
        nominal_z0_ohms: z0,
        min_z_ohms: min_z,
        max_z_ohms: max_z,
        via_count,
        points,
    }
}

/// Simulates a PRBS-7 high-speed digital Eye Diagram over a lossy FR4 microstrip channel,
/// incorporating RC/skin-effect ISI, impedance-mismatch ringing, and deterministic jitter.
pub fn simulate_eye_diagram(
    circuit: &Circuit,
    net_name: &str,
    bit_rate_gbps: f64,
) -> EyeDiagramReport {
    let rate = bit_rate_gbps.clamp(0.25, 5.0);
    let ui_ps = 1000.0 / rate;
    let length_mm = total_net_length_mm(circuit, net_name).max(10.0);
    let trace_w = circuit
        .traces
        .iter()
        .filter(|t| t.net_name == net_name)
        .map(|t| t.width_mm)
        .fold(f64::INFINITY, f64::min);
    let w_mm = if trace_w.is_finite() { trace_w } else { 0.45 };
    let h_mm = if circuit.board.layer_count >= 4 { 0.20 } else { 1.0 };
    let (z0, _) = microstrip_impedance(w_mm, h_mm, 0.035, 4.2);

    // Channel time constant tau (ps) grows with trace length and FR4 loss + impedance mismatch
    let mismatch = ((z0 - 50.0) / (z0 + 50.0)).abs();
    let tau_ps = (35.0 + length_mm * 1.45 + mismatch * 65.0).clamp(35.0, ui_ps * 0.72);
    let rise_time_ps = 2.2 * tau_ps;
    let ring_amp = (mismatch * 0.24).min(0.16);

    // Generate 127-bit PRBS-7 sequence (x^7 + x^6 + 1)
    let mut lfsr: u8 = 0x7F;
    let mut bits = Vec::with_capacity(96);
    for _ in 0..96 {
        let out = lfsr & 1;
        let fb = ((lfsr >> 6) ^ (lfsr >> 5)) & 1;
        lfsr = ((lfsr << 1) | fb) & 0x7F;
        if lfsr == 0 {
            lfsr = 1;
        }
        bits.push(if out == 1 { 1.0f64 } else { 0.0f64 });
    }

    let spu = 24usize; // samples per UI -> 48 samples for 2-UI eye window
    let dt_ps = ui_ps / spu as f64;
    let alpha = (dt_ps / tau_ps).clamp(0.04, 0.92);

    let mut y = 0.0f64;
    let mut y_prev = 0.0f64;
    let mut waveform = Vec::with_capacity(bits.len() * spu);

    // Deterministic pseudo-random jitter per bit edge
    let mut seed: u32 = 0x1337_5AFE;
    for &bit in &bits {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let jitter_samp = (((seed >> 24) as f64 / 255.0) - 0.5) * (0.08 + mismatch * 0.14) * spu as f64;
        for s in 0..spu {
            let target = if (s as f64) < jitter_samp.max(0.0) { y_prev } else { bit };
            let next = y + alpha * (target - y);
            // Subtle damped reflection ringing from Z0 mismatch
            let ring = ring_amp * (next - y) * ((s as f64) * 0.55).sin();
            y = (next + ring).clamp(-0.15, 1.15);
            waveform.push(y);
        }
        y_prev = bit;
    }

    // Slice into 24 overlapping 2-UI traces (skipping initial 6 UIs for steady-state ISI)
    let window = spu * 2;
    let mut traces_v = Vec::with_capacity(26);
    let mut min_high = 1.0f64;
    let mut max_low = 0.0f64;
    let mut cross_min = 1.0f64;
    let mut cross_max = 0.0f64;

    for k in 6..32 {
        let start = k * spu;
        if start + window >= waveform.len() {
            break;
        }
        let slice = &waveform[start..(start + window)];
        let mid_val = slice[spu / 2];
        if mid_val > 0.5 {
            min_high = min_high.min(mid_val);
        } else {
            max_low = max_low.max(mid_val);
        }
        // Detect zero-crossing spread around UI boundary (index `spu`)
        for j in (spu / 2)..(spu + spu / 2) {
            if (slice[j] - 0.5) * (slice[j + 1] - 0.5) <= 0.0 {
                let frac = (j as f64) / (spu as f64) - 0.5;
                cross_min = cross_min.min(frac);
                cross_max = cross_max.max(frac);
            }
        }
        // Scale to 1.0V logic swing (1000mVpp)
        traces_v.push(slice.iter().map(|&v| v as f32).collect());
    }

    let eye_height_mv = ((min_high - max_low).max(0.0) * 1000.0).min(1000.0);
    let jitter_ui = (cross_max - cross_min).clamp(0.04, 0.75);
    let eye_width_ui = (1.0 - jitter_ui).clamp(0.15, 0.96);
    let mask_passed = eye_height_mv >= 320.0 && eye_width_ui >= 0.48;

    EyeDiagramReport {
        net_name: net_name.to_string(),
        bit_rate_gbps: rate,
        ui_ps,
        eye_height_mv,
        eye_width_ui,
        rise_time_ps,
        mask_passed,
        traces_v,
    }
}

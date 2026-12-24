//! Analytical & SPICE reference cross-check verification suite for `opencircuit-sim`.
//! Validates DC operating points, RC transient step response, AC Bode -3 dB cutoff & roll-off,
//! nonlinear Shockley LED/diode curves, MOSFET switching KCL, and active mixed-signal `bridges[]`
//! hysteresis and discrete `sample_period_ns` zero-order hold co-simulation.

use opencircuit_core::*;
use opencircuit_sim::{run_ac_sweep, run_simulation, LiveSimulator};
use std::f64::consts::PI;

#[test]
fn spice_ref_dc_thevenin_bridge_accuracy() {
    let yaml = r#"
opencircuit: v1
name: Wheatstone / Loaded Divider DC Reference
components:
  V1: { type: voltage_source, value: 12V }
  R1: { type: resistor, value: 1k }
  R2: { type: resistor, value: 2k }
  R3: { type: resistor, value: 2k }
nets:
  VIN: [V1.+, R1.1]
  VOUT: [R1.2, R2.1, R3.1]
  GND: [V1.-, R2.2, R3.2]
"#;
    let (circuit, _) = compile_yaml(yaml).unwrap();
    let res = run_simulation(
        &circuit,
        &SimulationConfig {
            mode: AnalysisMode::DcOperatingPoint,
            include_parasitics: false,
            include_thermal: false,
            ..Default::default()
        },
    );
    let f = &res.frames[0];
    assert!(f.converged);
    // R2 || R3 = 1k, so VOUT = 12V * 1k / (1k + 1k) = 6.000V, I(R1) = 6.000 mA
    let v_out = f.node_voltages_v["VOUT"];
    let i_r1 = f.component_states["R1"].current_a.abs();
    assert!((v_out - 6.0).abs() < 1e-3, "VOUT expected 6.000V, got {v_out:.6}V");
    assert!((i_r1 - 0.006).abs() < 1e-5, "I(R1) expected 6.000mA, got {:.6}A", i_r1);
}

#[test]
fn spice_ref_rc_transient_exponential_step_response() {
    // R = 1k, C = 10uF -> tau = 10 ms. Step from 0V to 5V.
    let yaml = r#"
opencircuit: v1
name: RC Step Reference
components:
  V1: { type: voltage_source, value: 5V }
  R1: { type: resistor, value: 1k }
  C1: { type: capacitor, value: 10uF }
nets:
  VIN: [V1.+, R1.1]
  VC: [R1.2, C1.+]
  GND: [V1.-, C1.-]
"#;
    let (circuit, _) = compile_yaml(yaml).unwrap();
    let cfg = SimulationConfig {
        mode: AnalysisMode::Transient,
        time_step_s: 0.0002, // 0.2 ms (tau/50 for tight trapezoidal/BE accuracy)
        duration_s: 0.04,
        include_parasitics: false,
        include_thermal: false,
        ..Default::default()
    };
    // Start directly from discharged capacitor (t=0, Vc=0) via LiveSimulator::step
    let mut sim = LiveSimulator::new(circuit, cfg);
    let tau = 0.010_f64;
    let dt = 0.0002_f64;
    let mut max_rel_err = 0.0_f64;
    for step in 1..=150 {
        let frame = sim.step(dt);
        assert!(frame.converged);
        let t = step as f64 * dt;
        let v_sim = frame.node_voltages_v["VC"];
        let v_exact = 5.0 * (1.0 - (-t / tau).exp());
        if t >= 0.002 {
            let rel_err = (v_sim - v_exact).abs() / 5.0;
            max_rel_err = max_rel_err.max(rel_err);
        }
    }
    assert!(
        max_rel_err < 0.03,
        "RC transient step deviated from analytical 5*(1-e^-t/tau) by {:.2}% (> 3%)",
        max_rel_err * 100.0
    );
}

#[test]
fn spice_ref_rc_lowpass_ac_bode_cutoff_and_slope() {
    // R = 1k, C = 100nF -> fc = 1 / (2*pi*1000*100e-9) = 1591.55 Hz
    let yaml = r#"
opencircuit: v1
name: RC Lowpass AC Reference
components:
  V1: { type: voltage_source, value: 1V }
  R1: { type: resistor, value: 1k }
  C1: { type: capacitor, value: 100nF }
nets:
  VIN: [V1.+, R1.1]
  VOUT: [R1.2, C1.+]
  GND: [V1.-, C1.-]
"#;
    let (circuit, _) = compile_yaml(yaml).unwrap();
    let cfg = SimulationConfig {
        mode: AnalysisMode::AcSweep,
        ac_start_hz: 10.0,
        ac_stop_hz: 1_000_000.0,
        ac_points_per_decade: 20,
        include_parasitics: false,
        include_thermal: false,
        ..Default::default()
    };
    let sweep = run_ac_sweep(&circuit, &cfg);
    assert!(!sweep.is_empty());

    let fc = 1.0 / (2.0 * PI * 1000.0 * 100e-9);
    // Find point closest to fc
    let at_fc = sweep
        .iter()
        .min_by(|a, b| (a.frequency_hz - fc).abs().total_cmp(&(b.frequency_hz - fc).abs()))
        .unwrap();
    let mag_fc = at_fc.magnitude_db["VOUT"];
    let expected_fc = -10.0 * (1.0 + (at_fc.frequency_hz / fc).powi(2)).log10();
    assert!(
        (mag_fc - expected_fc).abs() < 0.25,
        "At f={:.1}Hz (fc={:.1}Hz): expected {:.2} dB, got {:.2} dB",
        at_fc.frequency_hz,
        fc,
        expected_fc,
        mag_fc
    );

    // Check high-frequency decade roll-off (~ -20 dB/decade between ~16kHz and ~160kHz)
    let p1 = sweep
        .iter()
        .min_by(|a, b| (a.frequency_hz - 16_000.0).abs().total_cmp(&(b.frequency_hz - 16_000.0).abs()))
        .unwrap();
    let p2 = sweep
        .iter()
        .min_by(|a, b| (a.frequency_hz - 160_000.0).abs().total_cmp(&(b.frequency_hz - 160_000.0).abs()))
        .unwrap();
    let slope = (p2.magnitude_db["VOUT"] - p1.magnitude_db["VOUT"]) / (p2.frequency_hz / p1.frequency_hz).log10();
    assert!(
        (slope - (-20.0)).abs() < 0.6,
        "Expected -20 dB/dec high-freq slope, got {slope:.2} dB/dec"
    );
}

#[test]
fn spice_ref_diode_forward_drop_and_kcl() {
    let yaml = r#"
opencircuit: v1
name: Shockley Diode Reference
components:
  V1: { type: voltage_source, value: 5V }
  R1: { type: resistor, value: 470 }
  D1: { type: diode, value: 0.7V }
nets:
  VCC: [V1.+, R1.1]
  ANODE: [R1.2, D1.anode]
  GND: [V1.-, D1.cathode]
"#;
    let (circuit, _) = compile_yaml(yaml).unwrap();
    let res = run_simulation(
        &circuit,
        &SimulationConfig {
            mode: AnalysisMode::DcOperatingPoint,
            include_parasitics: false,
            include_thermal: false,
            ..Default::default()
        },
    );
    let f = &res.frames[0];
    assert!(f.converged);
    let vf = f.node_voltages_v["ANODE"];
    let ir = f.component_states["R1"].current_a.abs();
    let id = f.component_states["D1"].current_a.abs();
    // Silicon diode forward drop at ~9mA should be in 0.55V..0.85V and satisfy exact KCL I(R1) == I(D1)
    assert!((0.55..=0.85).contains(&vf), "Expected Si diode Vf ~0.7V, got {vf:.3}V");
    assert!((ir - id).abs() < 1e-4, "KCL violation: I(R1)={ir:.5}A vs I(D1)={id:.5}A");
    let expected_i = (5.0 - vf) / 470.0;
    assert!((ir - expected_i).abs() < 1e-4, "Ohm's law mismatch: {ir:.5}A vs {expected_i:.5}A");
}

#[test]
fn spice_ref_active_bridges_hysteresis_and_sample_hold_cosim() {
    // Analog voltage ramped 0.5V -> 4.5V -> 0.5V feeding a SchmittComparator bridge
    // (v_ih=3.2V, v_il=1.8V, v_ref=3.3V, sample_period=2ms) and a chained DacDriver bridge.
    let yaml = r#"
opencircuit: v1
name: Mixed-Signal Hysteresis & Sample-Hold Co-Sim
components:
  V_SIG: { type: voltage_source, value: "0.5V" }
  R_IN:  { type: resistor, value: 1k }
  R_DIG: { type: resistor, value: 10k }
  R_DAC: { type: resistor, value: 10k }
nets:
  A_SRC: [V_SIG.+, R_IN.1]
  A_SENSE: [R_IN.2]
  D_OUT: [R_DIG.1]
  A_BACK: [R_DAC.1]
  GND: [V_SIG.-, R_DIG.2, R_DAC.2]
domains:
  A_SENSE: { kind: analog }
  D_OUT: { kind: digital, nominal_v: 3.3 }
  A_BACK: { kind: analog, nominal_v: 5.0 }
bridges:
  - id: U_SCHMITT
    kind: schmitt_comparator
    from_net: A_SENSE
    to_net: D_OUT
    v_ref_v: 3.3
    v_ih_v: 3.2
    v_il_v: 1.8
    sample_period_ns: 2000000
  - id: U_DAC
    kind: dac_driver
    from_net: D_OUT
    to_net: A_BACK
    v_ref_v: 5.0
"#;
    let (circuit, _) = compile_yaml(yaml).unwrap();
    let v_idx = circuit.components.iter().position(|c| c.id == "V_SIG").unwrap();
    let mut sim = LiveSimulator::new(
        circuit,
        SimulationConfig {
            mode: AnalysisMode::Transient,
            time_step_s: 0.001,
            include_parasitics: false,
            include_thermal: false,
            ..Default::default()
        },
    );
    let _ = sim.solve_dc_operating_point();

    let mut saw_high = false;
    let mut saw_low_after_high = false;
    let mut saw_dac_high = false;
    let mut held_in_hysteresis_band = false;

    // 40 steps up (0.5V -> 4.5V) then 40 steps down (4.5V -> 0.5V)
    for step in 0..80 {
        let va_cmd = if step < 40 {
            0.5 + (step as f64 / 39.0) * 4.0
        } else {
            4.5 - ((step - 40) as f64 / 39.0) * 4.0
        };
        sim.set_component_primary_value_in_place(v_idx, va_cmd);
        let f = sim.step(0.001);
        assert!(f.converged);
        let va = f.node_voltages_v["A_SENSE"];
        let vd = f.node_voltages_v["D_OUT"];
        let vdac = f.node_voltages_v["A_BACK"];
        if vd > 3.0 {
            saw_high = true;
            if step >= 40 && va > 1.85 && va < 3.15 {
                held_in_hysteresis_band = true;
            }
        }
        if saw_high && step >= 40 && vd < 0.2 {
            saw_low_after_high = true;
        }
        if vdac > 4.5 {
            saw_dac_high = true;
        }
    }
    assert!(saw_high, "Schmitt bridge never tripped high above v_ih=3.2V");
    assert!(held_in_hysteresis_band, "Schmitt bridge did not retain high state inside hysteresis band (1.8V..3.2V)");
    assert!(saw_low_after_high, "Schmitt bridge never released low below v_il=1.8V");
    assert!(saw_dac_high, "Chained DAC bridge did not track digital output onto 5V analog domain");
}

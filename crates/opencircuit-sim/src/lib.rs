pub mod ac;
pub mod analysis;
pub mod eye_tdr;
pub mod pdn_fem;
pub mod performance;
pub mod solver;

pub use ac::run_ac_sweep;
pub use analysis::{
    run_declared_analyses, run_monte_carlo, run_parametric_sweep, AcSweepAnalysisOutcome,
    DeclaredAnalysesReport, HistogramBin, MonteCarloAnalysisOutcome, MonteCarloResult,
    MonteCarloStat, ParametricAnalysisOutcome, ParametricPoint, ParametricSweepResult,
    PvtCornerOutcome,
};
pub use eye_tdr::{
    run_tdr_analysis, simulate_eye_diagram, EyeDiagramReport, TdrPoint, TdrReport,
};
pub use pdn_fem::{
    run_sparameter_sweep, solve_board_thermal_pdn_fem, SParamPoint, SParamSweepResult,
    ThermalPdnFemResult,
};
pub use performance::{
    analyze_circuit_performance, generate_design_review_report, BodePoint, BodeTransferSummary,
    CircuitPerformanceReport, ComponentPowerBudgetRow, DesignReviewGate, DesignSignOffReport,
    EngineeringInsight, NetPerformanceRow,
};
pub use solver::LiveSimulator;

use opencircuit_core::*;
use web_time::Instant;

/// Executes a batch simulation (DC operating point, Transient waveform, or AC Frequency Sweep)
/// and returns full waveforms, component states, thermal warnings, and solver timing.
pub fn run_simulation(circuit: &Circuit, config: &SimulationConfig) -> SimulationResult {
    let start = Instant::now();
    let mut warnings = Vec::new();
    let mut frames = Vec::new();
    let mut ac_sweep = Vec::new();

    match config.mode {
        AnalysisMode::DcOperatingPoint => {
            let mut sim = LiveSimulator::new(circuit.clone(), config.clone());
            let frame = sim.solve_dc_operating_point();
            collect_frame_warnings(&frame, &mut warnings);
            frames.push(frame);
        }
        AnalysisMode::Transient => {
            let mut sim = LiveSimulator::new(circuit.clone(), config.clone());
            let dt = config.time_step_s.clamp(1e-6, 0.05);
            let steps = ((config.duration_s / dt).ceil() as usize).clamp(1, 2000);
            // Warm-start from DC operating point for clean initial conditions
            let dc_frame = sim.solve_dc_operating_point();
            frames.push(dc_frame);
            for _ in 0..steps {
                let frame = sim.step(dt);
                frames.push(frame);
            }
            if let Some(last) = frames.last() {
                collect_frame_warnings(last, &mut warnings);
            }
        }
        AnalysisMode::AcSweep => {
            let mut sim = LiveSimulator::new(circuit.clone(), config.clone());
            let dc = sim.solve_dc_operating_point();
            frames.push(dc);
            ac_sweep = run_ac_sweep(circuit, config);
        }
    }

    SimulationResult {
        circuit_id: circuit.id.clone(),
        mode: config.mode,
        frames,
        ac_sweep,
        warnings,
        wall_time_ms: start.elapsed().as_secs_f64() * 1000.0,
    }
}

fn collect_frame_warnings(frame: &SimulationFrame, warnings: &mut Vec<String>) {
    if !frame.converged {
        warnings.push("Nonlinear solver reached max iterations before full convergence".into());
    }
    for (id, st) in &frame.component_states {
        if st.thermal_warning {
            warnings.push(format!(
                "Thermal warning on {id}: {:.1}°C ({:.2}W)",
                st.temperature_c, st.power_w
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voltage_divider_exact_dc() {
        let yaml = r#"
opencircuit: v1
name: Voltage Divider
components:
  V1: { type: voltage_source, value: 10V }
  R1: { type: resistor, value: 1k }
  R2: { type: resistor, value: 1k }
nets:
  VCC: [V1.+, R1.1]
  MID: [R1.2, R2.1]
  GND: [V1.-, R2.2]
"#;
        let (circuit, _) = compile_yaml(yaml).unwrap();
        let cfg = SimulationConfig {
            mode: AnalysisMode::DcOperatingPoint,
            include_parasitics: false,
            include_thermal: false,
            ..Default::default()
        };
        let res = run_simulation(&circuit, &cfg);
        let frame = &res.frames[0];
        assert!(frame.converged);
        let v_mid = frame.node_voltages_v["MID"];
        assert!(
            (v_mid - 5.0).abs() < 0.02,
            "expected ~5.0V at MID, got {v_mid}"
        );
    }

    #[test]
    fn test_mosfet_led_driver_preset_simulates_and_illuminates_leds() {
        let circuit = load_preset("mosfet_led_driver").unwrap();
        let cfg = SimulationConfig {
            mode: AnalysisMode::Transient,
            time_step_s: 0.005,
            duration_s: 0.25,
            ..Default::default()
        };
        let res = run_simulation(&circuit, &cfg);
        assert!(res.frames.len() > 20);
        let peak_lum = res
            .frames
            .iter()
            .filter_map(|f| f.component_states.get("LED1"))
            .map(|s| s.luminance)
            .fold(0.0f64, f64::max);
        assert!(
            peak_lum > 0.5,
            "expected LED1 to illuminate during PWM high pulse, got peak_lum={peak_lum}"
        );
        // Verify exact KCL convergence across every single PWM switching frame (I(Q1) == I(R3))
        for frame in &res.frames {
            assert!(frame.converged, "solver failed to converge at t={}", frame.time_s);
            let iq = frame.component_states["Q1"].current_a;
            let ir = frame.component_states["R3"].current_a;
            assert!(
                (iq - ir).abs() < 5e-3,
                "KCL mismatch at t={:.4}s: I(Q1)={iq:.4}A vs I(R3)={ir:.4}A",
                frame.time_s
            );
        }
    }

    #[test]
    fn test_rlc_opamp_ac_sweep_has_gain_and_rolloff() {
        let circuit = load_preset("rlc_opamp_filter").unwrap();
        let cfg = SimulationConfig {
            mode: AnalysisMode::AcSweep,
            ac_start_hz: 1.0,
            ac_stop_hz: 10_000.0,
            ac_points_per_decade: 10,
            ..Default::default()
        };
        let res = run_simulation(&circuit, &cfg);
        assert!(res.ac_sweep.len() > 20);
        let low_gain = res.ac_sweep.first().unwrap().magnitude_db["VOUT"];
        let high_gain = res.ac_sweep.last().unwrap().magnitude_db["VOUT"];
        assert!(
            low_gain > 8.0 && high_gain < low_gain - 15.0,
            "expected ~10dB low-freq gain and strong low-pass rolloff: low={low_gain}, high={high_gain}"
        );
    }

    #[test]
    fn test_cmos_logic_mixed_signal_toggles() {
        let circuit = load_preset("cmos_logic_clock").unwrap();
        let cfg = SimulationConfig {
            mode: AnalysisMode::Transient,
            time_step_s: 0.01,
            duration_s: 0.5,
            ..Default::default()
        };
        let res = run_simulation(&circuit, &cfg);
        let highs = res
            .frames
            .iter()
            .filter(|f| f.component_states["U1"].logic_output == LogicLevel::High)
            .count();
        let lows = res
            .frames
            .iter()
            .filter(|f| f.component_states["U1"].logic_output == LogicLevel::Low)
            .count();
        assert!(highs > 5 && lows > 5, "expected XOR gate to toggle high={highs} low={lows}");
    }

    #[test]
    fn test_thermal_stress_preset_heats_up() {
        let circuit = load_preset("thermal_stress_array").unwrap();
        let cfg = SimulationConfig {
            mode: AnalysisMode::DcOperatingPoint,
            include_thermal: true,
            ..Default::default()
        };
        let res = run_simulation(&circuit, &cfg);
        let frame = &res.frames[0];
        assert!(
            frame.peak_temperature_c > 90.0,
            "expected thermal stress board to heat >90C, got {}",
            frame.peak_temperature_c
        );
        assert!(!res.warnings.is_empty());
    }

    #[test]
    fn test_parametric_sweep_and_monte_carlo() {
        let circuit = load_preset("mosfet_led_driver").unwrap();
        let sweep = run_parametric_sweep(&circuit, "R4", 100.0, 1000.0, 10);
        assert_eq!(sweep.points.len(), 10);
        assert!(
            sweep.points[0].component_current_ma > sweep.points[9].component_current_ma,
            "higher resistance should reduce LED branch current"
        );

        let mc = run_monte_carlo(&circuit, 20, 1337);
        assert_eq!(mc.trials, 20);
        assert!(!mc.net_stats.is_empty());
        assert!(mc.total_power.max >= mc.total_power.min);
    }

    #[test]
    fn test_all_eight_library_presets_simulate_cleanly() {
        for meta in list_presets() {
            let c = load_preset(meta.id).unwrap();
            let res = run_simulation(
                &c,
                &SimulationConfig {
                    mode: AnalysisMode::Transient,
                    time_step_s: 0.005,
                    duration_s: 0.1,
                    ..Default::default()
                },
            );
            assert!(!res.frames.is_empty(), "preset {} produced no frames", meta.id);
            let last = res.frames.last().unwrap();
            assert!(
                last.total_power_w.is_finite() && last.peak_temperature_c.is_finite(),
                "preset {} produced non-finite state",
                meta.id
            );
        }
    }

    #[test]
    fn test_interactive_switch_toggling_flips_logic_and_power() {
        let mut c = load_preset("breadboard_logic_switches").expect("preset 10 exists");
        assert_eq!(c.board.style, BoardStyle::Breadboard);
        let mut sim = LiveSimulator::new(c.clone(), SimulationConfig::default());
        let f1 = sim.solve_dc_operating_point();
        // Initially SW1=ON, SW2=OFF -> XOR=HIGH, AND=LOW
        assert!(f1.component_states["LED1"].luminance > 0.2, "XOR LED should be lit initially");
        assert!(f1.component_states["LED2"].luminance < 0.05, "AND LED should be dark initially");

        // Flip SW2 ON -> now A=1, B=1 -> XOR=LOW, AND=HIGH, ALARM=HIGH
        c.component_mut("SW2").unwrap().params.state_active = true;
        sim.update_circuit(c);
        let f2 = sim.solve_dc_operating_point();
        assert!(f2.component_states["LED1"].luminance < 0.05, "XOR LED should turn off when A=B=1");
        assert!(f2.component_states["LED2"].luminance > 0.2, "AND LED should ignite when A=B=1");
        assert!(f2.component_states["LED3"].luminance > 0.2, "ALARM LED should ignite via OR gate");
    }

    #[test]
    fn test_thermal_pdn_fem_and_sparameter_vna() {
        let circuit = load_preset("mosfet_led_driver").unwrap();
        let mut sim = LiveSimulator::new(circuit.clone(), SimulationConfig::default());
        let _ = sim.solve_dc_operating_point();
        let frame = sim.step(0.01);

        let fem = solve_board_thermal_pdn_fem(&circuit, &frame);
        assert_eq!(fem.temp_grid_c.len(), fem.nx * fem.ny);
        assert_eq!(fem.ir_drop_grid_mv.len(), fem.nx * fem.ny);
        assert!(fem.max_temp_c > circuit.board.ambient_temp_c + 1.0);
        assert!(fem.max_ir_drop_mv > 0.001);
        assert!(fem.max_current_density_a_mm2 > 0.0);

        let sp = run_sparameter_sweep(&circuit, "DRAIN", 50.0);
        assert_eq!(sp.points.len(), 56);
        assert!(sp.points[0].s21_db > sp.points[55].s21_db, "higher RF frequency should increase insertion loss");
        assert!(sp.worst_s11_db <= 0.0);

        let tdr = run_tdr_analysis(&circuit, "DRAIN");
        assert_eq!(tdr.points.len(), 72);
        assert!(tdr.nominal_z0_ohms > 20.0);

        let eye = simulate_eye_diagram(&circuit, "DRAIN", 1.25);
        assert!(eye.traces_v.len() >= 16);
        assert!(eye.eye_height_mv > 0.0 && eye.eye_width_ui > 0.0);
    }

    #[test]
    fn test_stress_102_converges_every_step() {
        let circuit = build_stress_circuit(20);
        assert_eq!(circuit.components.len(), 102);
        let mut sim = LiveSimulator::new(circuit, SimulationConfig::default());
        let dc = sim.solve_dc_operating_point();
        assert!(dc.converged, "102-part DC operating point failed to converge");
        for step in 0..80 {
            let f = sim.step(0.002);
            assert!(
                f.converged,
                "102-part transient step {step} (t={:.4}s) failed to converge ({} iters)",
                f.time_s, f.solver_iterations
            );
        }
    }

    #[test]
    fn test_noise_emi_brownout_and_esd_injection_physics() {
        let circuit = load_preset("breadboard_logic_switches").unwrap();
        let mut sim = LiveSimulator::new(circuit, SimulationConfig::default());
        let base = sim.solve_dc_operating_point();
        let v_base_rail = base.node_voltages_v["VDD_5V"];
        assert!((v_base_rail - 5.0).abs() < 0.15);

        // 1. Enable thermal noise + radiated EMI + 20% brownout sag
        sim.set_noise_config(NoiseInjectionConfig {
            thermal_noise_mv_rms: 80.0,
            emi_amplitude_v: 0.6,
            emi_freq_hz: 60.0,
            rail_ripple_vpp: 0.4,
            supply_sag_pct: 20.0,
            seed: 42,
        });
        let mut v_rail_samples = Vec::new();
        let mut v_sigb_samples = Vec::new();
        for _ in 0..24 {
            let f = sim.step(0.002);
            assert!(f.converged, "noisy MNA step must remain converged");
            v_rail_samples.push(f.node_voltages_v["VDD_5V"]);
            v_sigb_samples.push(f.node_voltages_v["SIG_B"]);
        }
        let avg_rail = v_rail_samples.iter().sum::<f64>() / v_rail_samples.len() as f64;
        assert!(avg_rail < 4.4 && avg_rail > 3.5, "expected ~4.0V under 20% brownout sag, got {avg_rail}");
        let sigb_min = v_sigb_samples.iter().cloned().fold(f64::INFINITY, f64::min);
        let sigb_max = v_sigb_samples.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        assert!(sigb_max - sigb_min > 0.05, "expected EMI/noise ripple on high-Z SIG_B node, got span {}", sigb_max - sigb_min);

        // 2. Fire an ESD impulse spike on SIG_B and verify transient jump & decay
        sim.set_noise_config(NoiseInjectionConfig::default());
        let hit_net = sim.inject_esd_pulse(Some("SIG_B"), 4.5, 25.0).expect("net hit");
        assert_eq!(hit_net, "SIG_B");
        let f_esd = sim.step(0.001);
        assert!(f_esd.converged);
        assert!(f_esd.node_voltages_v["SIG_B"] > 1.5, "expected ESD spike on SIG_B, got {}", f_esd.node_voltages_v["SIG_B"]);
    }
}

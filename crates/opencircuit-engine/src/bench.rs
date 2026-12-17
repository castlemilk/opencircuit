use anyhow::Result;
use opencircuit_core as core;
use opencircuit_render::{build_circuit_scene, patch_scene_telemetry};
use opencircuit_sim::{
    run_ac_sweep, run_monte_carlo, run_sparameter_sweep, run_tdr_analysis, simulate_eye_diagram,
    solve_board_thermal_pdn_fem, LiveSimulator,
};
use std::hint::black_box;
use std::path::PathBuf;

pub fn run_benchmark_suite(
    label: String,
    save_baseline: Option<PathBuf>,
    compare_baseline: Option<PathBuf>,
    as_json: bool,
) -> Result<()> {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
    .to_string();

    let mosfet = core::load_preset("mosfet_led_driver").expect("mosfet preset");
    let breadboard = core::load_preset("breadboard_logic_switches").expect("breadboard preset");
    let rlc = core::load_preset("rlc_opamp_filter").expect("rlc preset");
    let thermal = core::load_preset("thermal_stress_array").expect("thermal preset");
    let stress52 = core::build_stress_circuit(10); // 52 components, 32+ nets

    let mut entries = Vec::new();
    let mut issues = Vec::new();

    // 1. MNA Simulation: MOSFET PWM Driver Transient Step
    {
        let mut sim = LiveSimulator::new(mosfet.clone(), core::SimulationConfig::default());
        let _ = sim.solve_dc_operating_point();
        let mut max_it = 0u32;
        let mut non_conv = 0u32;
        let entry = core::run_bench(
            "sim::mosfet_transient_step",
            "sim",
            20,
            250,
            "12 parts · nonlinear MOSFET+LED+PWM",
            || {
                let f = sim.step(0.002);
                max_it = max_it.max(f.solver_iterations);
                if !f.converged {
                    non_conv += 1;
                }
                black_box(f.total_power_w);
            },
        );
        if non_conv > 0 {
            issues.push(core::PerfAnomaly {
                code: "BENCH-SIM-01".into(),
                severity: "warn".into(),
                message: format!("sim::mosfet_transient_step had {non_conv} non-converged steps (max {max_it} iters)"),
                suggestion: "Check Newton step damping or initial guess warm-start".into(),
            });
        }
        entries.push(entry);
    }

    // 2. MNA Simulation: Breadboard 3-Switch CMOS Logic Lab
    {
        let mut sim = LiveSimulator::new(breadboard.clone(), core::SimulationConfig::default());
        let _ = sim.solve_dc_operating_point();
        entries.push(core::run_bench(
            "sim::breadboard_logic_step",
            "sim",
            20,
            250,
            "16 parts · 3 switches + XOR/AND/OR + 3 LEDs",
            || {
                let f = sim.step(0.002);
                black_box(f.total_power_w);
            },
        ));
    }

    // 3. MNA Simulation: 52-Component Stress Board (10 PWM MOSFET+RC+LED stages)
    {
        let mut sim = LiveSimulator::new(stress52.clone(), core::SimulationConfig::default());
        let _ = sim.solve_dc_operating_point();
        let mut max_it = 0u32;
        let mut non_conv = 0u32;
        let entry = core::run_bench(
            "sim::stress_52_comp_step",
            "sim",
            6,
            60,
            "52 parts · 34 nets · dense nonlinear MNA",
            || {
                let f = sim.step(0.002);
                max_it = max_it.max(f.solver_iterations);
                if !f.converged {
                    non_conv += 1;
                }
                black_box(f.total_power_w);
            },
        );
        if entry.p95_us > 8_000.0 {
            issues.push(core::PerfAnomaly {
                code: "BENCH-SIM-02".into(),
                severity: "warn".into(),
                message: format!(
                    "sim::stress_52_comp_step P95 = {:.2}ms (max {max_it} Newton iters)",
                    entry.p95_us / 1000.0
                ),
                suggestion: "Pre-compile flat node indices & reuse scratch MNA matrices".into(),
            });
        }
        if non_conv > 0 {
            issues.push(core::PerfAnomaly {
                code: "BENCH-SIM-03".into(),
                severity: "critical".into(),
                message: format!("sim::stress_52_comp_step failed convergence {non_conv} times"),
                suggestion: "Tune Newton damping for large multi-stage nonlinear arrays".into(),
            });
        }
        entries.push(entry);
    }

    // 4. AC Bode Sweep
    {
        let cfg = core::SimulationConfig::default();
        entries.push(core::run_bench(
            "sim::ac_bode_sweep",
            "sim",
            3,
            30,
            "RLC Op-Amp 10Hz..100kHz sweep",
            || {
                let pts = run_ac_sweep(&rlc, &cfg);
                black_box(pts.len());
            },
        ));
    }

    // 5. Monte Carlo 25-Trial Tolerance Sweep
    entries.push(core::run_bench(
        "sim::monte_carlo_25",
        "sim",
        2,
        15,
        "25 randomized parasitic/tolerance DC+transient runs",
        || {
            let res = run_monte_carlo(&mosfet, 25, 42);
            black_box(res.trials);
        },
    ));

    // 6. 2D Thermal + PDN FEM PDE Solver
    {
        let mut sim = LiveSimulator::new(thermal.clone(), core::SimulationConfig::default());
        let frame = sim.solve_dc_operating_point();
        entries.push(core::run_bench(
            "sim::fem_thermal_pdn",
            "sim",
            3,
            30,
            "36x24 steady-state thermal + IR-drop PDE",
            || {
                let fem = solve_board_thermal_pdn_fem(&thermal, &frame);
                black_box(fem.max_temp_c);
            },
        ));
    }

    // 7. RF/SI Suite (S11/S21 + TDR + PRBS-7 Eye)
    entries.push(core::run_bench(
        "sim::rf_sparam_tdr_eye",
        "sim",
        5,
        60,
        "1MHz-5GHz VNA + 50ps TDR + PRBS-7 Eye",
        || {
            let s = run_sparameter_sweep(&mosfet, "DRAIN", 50.0);
            let t = run_tdr_analysis(&mosfet, "DRAIN");
            let e = simulate_eye_diagram(&mosfet, "DRAIN", 1.25);
            black_box((s.points.len(), t.points.len(), e.traces_v.len()));
        },
    ));

    // 8-11. 3D Hardware Mesh Generation & Per-Frame Telemetry Update
    {
        let settings = core::RenderSettings::default();
        let mut sim_m = LiveSimulator::new(mosfet.clone(), core::SimulationConfig::default());
        let frame_m = sim_m.solve_dc_operating_point();
        let sample_m = build_circuit_scene(&mosfet, Some(&frame_m), None, &settings);
        entries.push(core::run_bench(
            "render::mesh_pcb_full",
            "render",
            5,
            80,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_m.vertices.len(),
                sample_m.indices.len() / 3,
                (sample_m.vertices.len() * std::mem::size_of::<opencircuit_render::HardwareVertex>()) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&mosfet, Some(&frame_m), None, &settings);
                black_box(s.vertices.len());
            },
        ));

        let mut sim_b = LiveSimulator::new(breadboard.clone(), core::SimulationConfig::default());
        let frame_b = sim_b.solve_dc_operating_point();
        let sample_b = build_circuit_scene(&breadboard, Some(&frame_b), None, &settings);
        let bb_entry = core::run_bench(
            "render::mesh_breadboard_full",
            "render",
            5,
            80,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_b.vertices.len(),
                sample_b.indices.len() / 3,
                (sample_b.vertices.len() * std::mem::size_of::<opencircuit_render::HardwareVertex>()) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&breadboard, Some(&frame_b), None, &settings);
                black_box(s.vertices.len());
            },
        );
        entries.push(bb_entry);

        let mut sim_s = LiveSimulator::new(stress52.clone(), core::SimulationConfig::default());
        let frame_s = sim_s.solve_dc_operating_point();
        let sample_s = build_circuit_scene(&stress52, Some(&frame_s), None, &settings);
        let stress_mesh_entry = core::run_bench(
            "render::mesh_stress_52_full",
            "render",
            3,
            40,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_s.vertices.len(),
                sample_s.indices.len() / 3,
                (sample_s.vertices.len() * std::mem::size_of::<opencircuit_render::HardwareVertex>()) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&stress52, Some(&frame_s), None, &settings);
                black_box(s.vertices.len());
            },
        );
        if stress_mesh_entry.p95_us > 4_000.0 {
            issues.push(core::PerfAnomaly {
                code: "BENCH-MESH-01".into(),
                severity: "warn".into(),
                message: format!(
                    "Full 3D mesh rebuild on 52-part board takes {:.2}ms P95 ({} verts)",
                    stress_mesh_entry.p95_us / 1000.0,
                    sample_s.vertices.len()
                ),
                suggestion: "Use fast telemetry-only vertex patching during live 60Hz playback".into(),
            });
        }
        entries.push(stress_mesh_entry);

        // Live 60Hz telemetry update benchmark (fast in-place vertex patching without re-tessellation!)
        let mut cached_scene = build_circuit_scene(&breadboard, Some(&frame_b), None, &settings);
        let live_entry = core::run_bench(
            "render::live_frame_update_breadboard",
            "render",
            10,
            250,
            format!(
                "Zero-alloc telemetry patch ({} dynamic / {} total verts)",
                cached_scene.vertices.len().saturating_sub(cached_scene.dynamic_vertex_start),
                cached_scene.vertices.len()
            ),
            || {
                patch_scene_telemetry(&mut cached_scene, &breadboard, &frame_b);
                black_box(cached_scene.heat_source_count);
            },
        );
        if live_entry.p50_us > 500.0 {
            issues.push(core::PerfAnomaly {
                code: "BENCH-MESH-02".into(),
                severity: "critical".into(),
                message: format!(
                    "Per-frame live telemetry update takes {:.2}ms P50 (full mesh rebuild every frame!)",
                    live_entry.p50_us / 1000.0
                ),
                suggestion: "Cache static geometry & patch only net flow + component thermal/LED slices".into(),
            });
        }
        entries.push(live_entry);
    }

    // 12. PCB Autorouter on 52-component stress board
    entries.push(core::run_bench(
        "core::autoroute_stress_52",
        "core",
        3,
        30,
        "52 parts · 34 nets · MST + Manhattan/45° routing",
        || {
            let mut c = stress52.clone();
            core::autoroute_board(&mut c);
            black_box(c.traces.len());
        },
    ));

    // 13. Placement Optimizer (220 iterations + legalizer + autoroute)
    {
        let mut scrambled = mosfet.clone();
        core::scramble_placement(&mut scrambled, 42);
        entries.push(core::run_bench(
            "core::optimize_placement_signal_flow",
            "core",
            3,
            30,
            "220-iter force-directed + overlap legalizer",
            || {
                let mut c = scrambled.clone();
                let m = core::optimize_placement(&mut c, core::PlacementStrategy::SignalFlow, None);
                black_box(m.wirelength_after_mm);
            },
        ));
    }

    // 14. DRC/ERC/DFM Verification
    entries.push(core::run_bench(
        "core::drc_erc_stress_52",
        "core",
        5,
        80,
        "Courtyard, clearance, acid-trap, annular ring DFM",
        || {
            let rep = core::run_drc_erc(&stress52, None);
            black_box(rep.violations.len());
        },
    ));

    // 15. Full Manufacturing CAM Export (9-file Gerber/Drill/CPL ZIP + STEP AP214)
    entries.push(core::run_bench(
        "core::cam_fab_zip_and_step",
        "core",
        2,
        20,
        "RS-274X + Excellon + CPL PKZIP + ISO-10303-21 STEP",
        || {
            let z = core::build_fab_zip_bytes(&mosfet);
            let s = core::export_board_step_ap214(&mosfet);
            black_box((z.len(), s.len()));
        },
    ));

    let report = core::BenchSuiteReport {
        label,
        profile,
        entries,
        issues_detected: issues,
    };

    if let Some(save_path) = &save_baseline {
        if let Some(parent) = save_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(save_path, serde_json::to_string_pretty(&report)?)?;
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    println!(
        "\n◈ OpenCircuit Engine Benchmark Suite  (label={}, profile={})",
        report.label, report.profile
    );
    println!("{}", "─".repeat(106));
    println!(
        "{:<38} {:>9} {:>9} {:>9} {:>10}  {}",
        "BENCHMARK", "P50 (µs)", "MEAN (µs)", "P95 (µs)", "OPS/SEC", "NOTES"
    );
    println!("{}", "─".repeat(106));
    for e in &report.entries {
        println!(
            "{:<38} {:>9.1} {:>9.1} {:>9.1} {:>10.0}  {}",
            e.name, e.p50_us, e.mean_us, e.p95_us, e.ops_per_sec, e.notes
        );
    }
    println!("{}", "─".repeat(106));

    if !report.issues_detected.is_empty() {
        println!("\n⚠ Automated Bottleneck & Issue Findings ({}):", report.issues_detected.len());
        for a in &report.issues_detected {
            println!("  [{} · {}] {}", a.code, a.severity.to_uppercase(), a.message);
            println!("     → {}", a.suggestion);
        }
    } else {
        println!("\n✓ Zero critical performance anomalies detected.");
    }

    if let Some(base_path) = &compare_baseline {
        let raw = std::fs::read_to_string(base_path)?;
        let baseline: core::BenchSuiteReport = serde_json::from_str(&raw)?;
        let diffs = core::compare_benchmarks(&baseline, &report);
        println!(
            "\n◈ Comparison vs Baseline '{}' ({}):",
            baseline.label,
            base_path.display()
        );
        println!("{}", "─".repeat(92));
        println!(
            "{:<38} {:>11} {:>11} {:>9} {:>9}  {}",
            "BENCHMARK", "BASE P50", "CURR P50", "SPEEDUP", "DELTA", "STATUS"
        );
        println!("{}", "─".repeat(92));
        for d in &diffs {
            println!(
                "{:<38} {:>9.1}µs {:>9.1}µs {:>8.2}× {:>+8.1}%  {}",
                d.name, d.baseline_p50_us, d.current_p50_us, d.speedup, d.delta_pct, d.status
            );
        }
        println!("{}", "─".repeat(92));
    }

    if let Some(save_path) = &save_baseline {
        println!("Saved baseline JSON -> {}", save_path.display());
    }

    Ok(())
}

/// Runs an instrumented N-frame profile session, printing phase breakdowns & emitting a Perfetto Chrome Trace.
pub fn run_profile_session(
    target: &str,
    frames: usize,
    trace_out: Option<PathBuf>,
) -> Result<()> {
    let circuit = if target == "stress_52" {
        core::build_stress_circuit(10)
    } else if let Some(preset) = core::load_preset(target) {
        preset
    } else {
        let src = std::fs::read_to_string(target)?;
        core::compile_yaml(&src)?.0
    };

    let settings = core::RenderSettings::default();
    let mut sim = LiveSimulator::new(circuit.clone(), core::SimulationConfig::default());
    let _ = sim.solve_dc_operating_point();
    let mut profiler = core::PerfProfiler::new();

    // Frame 0 full geometry build
    let mut scene = build_circuit_scene(&circuit, Some(sim.last_frame()), None, &settings);
    profiler.vertex_count = scene.vertices.len() as u32;
    profiler.triangle_count = (scene.indices.len() / 3) as u32;
    profiler.vertex_buffer_bytes =
        scene.vertices.len() * std::mem::size_of::<opencircuit_render::HardwareVertex>();
    profiler.full_mesh_rebuilds = 1;

    for i in 0..frames.max(1) {
        let frame_ts = profiler.now_us();
        let t_frame = web_time::Instant::now();

        let t_sim = web_time::Instant::now();
        let _ = sim.step(0.002);
        let f = sim.step(0.002);
        let sim_us = t_sim.elapsed().as_micros() as u32;

        let t_mesh = web_time::Instant::now();
        patch_scene_telemetry(&mut scene, &circuit, &f);
        profiler.fast_telemetry_patches += 1;
        let mesh_us = t_mesh.elapsed().as_micros() as u32;

        let total_us = t_frame.elapsed().as_micros() as u32;
        profiler.record_frame(
            frame_ts,
            sim_us,
            mesh_us,
            0,
            total_us,
            f.solver_iterations,
            f.converged,
            true,
            i == 0,
        );
    }

    let snap = profiler.snapshot();
    println!(
        "\n◈ OpenCircuit Frame Profile · {} ({} parts, {} frames)",
        circuit.name,
        circuit.components.len(),
        snap.frame_count
    );
    println!("  Engine Frame Time : P50={:.3}ms · P95={:.3}ms · P99={:.3}ms · Max={:.3}ms ({:.1}% of 60Hz budget)",
        snap.p50_ms, snap.p95_ms, snap.p99_ms, snap.max_ms, snap.budget_pct);
    println!("  Phase Averages    : MNA Sim={:.3}ms · Mesh/Patch={:.3}ms · Newton avg={:.1} (max {})",
        snap.avg_sim_ms, snap.avg_mesh_ms, snap.avg_newton_iters, snap.max_newton_iters);
    println!("  3D Geometry       : {} verts · {} tris · {:.1} KB VB · {} full rebuilds / {} fast patches ({:.1}% hit)",
        snap.vertex_count, snap.triangle_count, snap.vertex_buffer_kb,
        snap.full_mesh_rebuilds, snap.fast_telemetry_patches, snap.patch_hit_rate_pct);
    if !snap.anomalies.is_empty() {
        for a in &snap.anomalies {
            println!("  ⚠ [{}] {} — {}", a.code, a.message, a.suggestion);
        }
    }

    if let Some(out) = trace_out {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(&out, profiler.export_chrome_trace_json())?;
        println!("  ✓ Exported Perfetto / Chrome Trace -> {}  (open at https://ui.perfetto.dev)", out.display());
    }
    Ok(())
}

use anyhow::{bail, Result};
use opencircuit_core as core;
use opencircuit_render::{build_circuit_scene, update_scene_telemetry_uniforms};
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
    markdown_out: Option<PathBuf>,
    fail_on_regression_pct: Option<f64>,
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
    let mut perfboard = breadboard.clone();
    perfboard.board.style = core::BoardStyle::Perfboard;
    let mut flex_fpc = mosfet.clone();
    flex_fpc.board.style = core::BoardStyle::FlexFpc;
    let stress52 = core::build_stress_circuit(10); // 52 components, 34 nets
    let stress102 = core::build_stress_circuit(20); // 102 components, 64 nets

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
            25,
            300,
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
                severity: "critical".into(),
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
            25,
            300,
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
            8,
            80,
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
        if non_conv > 0 {
            issues.push(core::PerfAnomaly {
                code: "BENCH-SIM-03".into(),
                severity: "critical".into(),
                message: format!("sim::stress_52_comp_step failed convergence {non_conv} times (max {max_it})"),
                suggestion: "Check C1 semiconductor smoothness & Newton damping".into(),
            });
        }
        entries.push(entry);
    }

    // 4. MNA Scaling Stress: 102-Component Board (20 PWM MOSFET+RC+LED stages, 64+ MNA vars!)
    {
        let mut sim = LiveSimulator::new(stress102.clone(), core::SimulationConfig::default());
        let _ = sim.solve_dc_operating_point();
        let mut max_it = 0u32;
        let mut non_conv = 0u32;
        let entry = core::run_bench(
            "sim::stress_102_comp_step",
            "sim",
            5,
            45,
            "102 parts · 64 nets · large-scale MNA scaling",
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
                code: "BENCH-SIM-04".into(),
                severity: "critical".into(),
                message: format!("sim::stress_102_comp_step failed convergence {non_conv} times (max {max_it})"),
                suggestion: "Inspect sparse LU pivot stability on large circuits".into(),
            });
        }
        entries.push(entry);
    }

    // 5. AC Bode Sweep
    {
        let cfg = core::SimulationConfig::default();
        entries.push(core::run_bench(
            "sim::ac_bode_sweep",
            "sim",
            4,
            40,
            "RLC Op-Amp 10Hz..100kHz sweep",
            || {
                let pts = run_ac_sweep(&rlc, &cfg);
                black_box(pts.len());
            },
        ));
    }

    // 6. Monte Carlo 25-Trial Tolerance Sweep
    entries.push(core::run_bench(
        "sim::monte_carlo_25",
        "sim",
        2,
        20,
        "25 randomized parasitic/tolerance DC+transient runs",
        || {
            let res = run_monte_carlo(&mosfet, 25, 42);
            black_box(res.trials);
        },
    ));

    // 7. 2D Thermal + PDN FEM PDE Solver
    {
        let mut sim = LiveSimulator::new(thermal.clone(), core::SimulationConfig::default());
        let frame = sim.solve_dc_operating_point();
        entries.push(core::run_bench(
            "sim::fem_thermal_pdn",
            "sim",
            4,
            40,
            "36x24 steady-state thermal + IR-drop PDE",
            || {
                let fem = solve_board_thermal_pdn_fem(&thermal, &frame);
                black_box(fem.max_temp_c);
            },
        ));
    }

    // 8. RF/SI Suite (S11/S21 + TDR + PRBS-7 Eye)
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

    // 9-15. 3D Hardware Mesh Generation across all 4 board styles + Live Frame Telemetry Updates
    {
        let settings = core::RenderSettings::default();
        let v_bytes = std::mem::size_of::<opencircuit_render::HardwareVertex>();

        let mut sim_m = LiveSimulator::new(mosfet.clone(), core::SimulationConfig::default());
        let frame_m = sim_m.solve_dc_operating_point();
        let sample_m = build_circuit_scene(&mosfet, Some(&frame_m), None, &settings);
        entries.push(core::run_bench(
            "render::mesh_pcb_full",
            "render",
            6,
            90,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_m.vertices.len(),
                sample_m.indices.len() / 3,
                (sample_m.vertices.len() * v_bytes) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&mosfet, Some(&frame_m), None, &settings);
                black_box(s.vertices.len());
            },
        ));

        let mut sim_b = LiveSimulator::new(breadboard.clone(), core::SimulationConfig::default());
        let frame_b = sim_b.solve_dc_operating_point();
        let sample_b = build_circuit_scene(&breadboard, Some(&frame_b), None, &settings);
        entries.push(core::run_bench(
            "render::mesh_breadboard_full",
            "render",
            6,
            90,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_b.vertices.len(),
                sample_b.indices.len() / 3,
                (sample_b.vertices.len() * v_bytes) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&breadboard, Some(&frame_b), None, &settings);
                black_box(s.vertices.len());
            },
        ));

        let sample_p = build_circuit_scene(&perfboard, Some(&frame_b), None, &settings);
        entries.push(core::run_bench(
            "render::mesh_perfboard_full",
            "render",
            6,
            80,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_p.vertices.len(),
                sample_p.indices.len() / 3,
                (sample_p.vertices.len() * v_bytes) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&perfboard, Some(&frame_b), None, &settings);
                black_box(s.vertices.len());
            },
        ));

        let sample_f = build_circuit_scene(&flex_fpc, Some(&frame_m), None, &settings);
        entries.push(core::run_bench(
            "render::mesh_flex_fpc_full",
            "render",
            6,
            80,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_f.vertices.len(),
                sample_f.indices.len() / 3,
                (sample_f.vertices.len() * v_bytes) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&flex_fpc, Some(&frame_m), None, &settings);
                black_box(s.vertices.len());
            },
        ));

        let mut sim_s = LiveSimulator::new(stress52.clone(), core::SimulationConfig::default());
        let frame_s = sim_s.solve_dc_operating_point();
        let sample_s = build_circuit_scene(&stress52, Some(&frame_s), None, &settings);
        entries.push(core::run_bench(
            "render::mesh_stress_52_full",
            "render",
            4,
            50,
            format!(
                "{} verts / {} tris ({:.0} KB)",
                sample_s.vertices.len(),
                sample_s.indices.len() / 3,
                (sample_s.vertices.len() * v_bytes) as f64 / 1024.0
            ),
            || {
                let s = build_circuit_scene(&stress52, Some(&frame_s), None, &settings);
                black_box(s.vertices.len());
            },
        ));

        // Live 60Hz/120Hz GPU-driven telemetry update (4 KB uniform buffer, 0 vertex writes!)
        let mut cached_bb = build_circuit_scene(&breadboard, Some(&frame_b), None, &settings);
        entries.push(core::run_bench(
            "render::live_frame_update_breadboard",
            "render",
            15,
            300,
            format!(
                "GPU 4 KB uniform telemetry update (0 / {} verts written)",
                cached_bb.vertices.len()
            ),
            || {
                update_scene_telemetry_uniforms(&mut cached_bb, &breadboard, &frame_b);
                black_box(cached_bb.telemetry.net_flows[0][0]);
            },
        ));

        // Live 60Hz/120Hz GPU-driven telemetry update on Stress-52 heavy board
        let mut cached_s52 = build_circuit_scene(&stress52, Some(&frame_s), None, &settings);
        entries.push(core::run_bench(
            "render::live_frame_update_stress_52",
            "render",
            10,
            200,
            format!(
                "GPU 4 KB uniform telemetry update (0 / {} verts written)",
                cached_s52.vertices.len()
            ),
            || {
                update_scene_telemetry_uniforms(&mut cached_s52, &stress52, &frame_s);
                black_box(cached_s52.telemetry.net_flows[0][0]);
            },
        ));

        // 16. WASM/JSON Frame Serialization Overhead (runs every frame across WASM -> JS)
        entries.push(core::run_bench(
            "core::frame_json_serialize_52",
            "core",
            10,
            200,
            "SimulationFrame JSON bridge on 52-part board",
            || {
                let j = serde_json::to_string(&frame_s).unwrap();
                black_box(j.len());
            },
        ));
    }

    // 17. PCB Autorouter on 52-component stress board
    entries.push(core::run_bench(
        "core::autoroute_stress_52",
        "core",
        4,
        40,
        "52 parts · 34 nets · clearance-aware maze routing",
        || {
            let mut c = stress52.clone();
            core::autoroute_board(&mut c);
            black_box(c.traces.len());
        },
    ));

    // 18. Placement Optimizer (220 iterations + legalizer + autoroute)
    {
        let mut scrambled = mosfet.clone();
        core::scramble_placement(&mut scrambled, 42);
        entries.push(core::run_bench(
            "core::optimize_placement_signal_flow",
            "core",
            4,
            40,
            "220-iter force-directed + overlap legalizer",
            || {
                let mut c = scrambled.clone();
                let m = core::optimize_placement(&mut c, core::PlacementStrategy::SignalFlow, None);
                black_box(m.wirelength_after_mm);
            },
        ));
    }

    // 19. High-Speed PCB Routing (Diff Pair + Length Meanders + Push-and-Shove)
    entries.push(core::run_bench(
        "core::highspeed_diff_pair_and_meander",
        "core",
        4,
        40,
        "90Ω diff pair + 45° serpentine meander + shove",
        || {
            let mut c = mosfet.clone();
            let _ = core::route_differential_pair(&mut c, "GATE", "DRAIN", 90.0);
            let len = core::total_net_length_mm(&c, "DRAIN");
            let _ = core::apply_length_tuning_trombone(&mut c, "DRAIN", len + 16.0);
            let s = core::shove_clear_trace_obstacles(&mut c, 0.25);
            black_box(s.vertices_nudged);
        },
    ));

    // 20. DRC/ERC/DFM Verification
    entries.push(core::run_bench(
        "core::drc_erc_stress_52",
        "core",
        6,
        100,
        "Courtyard, clearance, acid-trap, annular ring DFM",
        || {
            let rep = core::run_drc_erc(&stress52, None);
            black_box(rep.violations.len());
        },
    ));

    // 21. Full Manufacturing CAM Export (9-file Gerber/Drill/CPL ZIP + STEP AP214)
    entries.push(core::run_bench(
        "core::cam_fab_zip_and_step",
        "core",
        3,
        25,
        "RS-274X + Excellon + CPL PKZIP + ISO-10303-21 STEP",
        || {
            let z = core::build_fab_zip_bytes(&mosfet);
            let s = core::export_board_step_ap214(&mosfet);
            black_box((z.len(), s.len()));
        },
    ));

    // 22. YAML Roundtrip + KiCad 8 / Altium ASCII CAD Importers
    {
        let yaml_src = core::export_yaml(&mosfet)?;
        let kicad_src = core::sample_kicad_pcb();
        let altium_src = core::sample_altium_ascii();
        entries.push(core::run_bench(
            "core::yaml_and_cad_import",
            "core",
            4,
            50,
            "YAML compile + KiCad 8 .kicad_pcb + Altium .PcbDoc",
            || {
                let (c1, _) = core::compile_yaml(&yaml_src).unwrap();
                let c2 = core::import_kicad_pcb(kicad_src).unwrap();
                let c3 = core::import_altium_ascii(altium_src).unwrap();
                black_box(c1.components.len() + c2.components.len() + c3.components.len());
            },
        ));
    }

    // 23. Pillar 8/9: Declarative Verification Plan (3 PVT corners + 25-trial MC w/ 12-bin histogram + AC Bode + Parametric)
    {
        let pvt = core::load_preset("mixed_signal_pvt_dft").expect("mixed_signal_pvt_dft preset");
        entries.push(core::run_bench(
            "sim::pillar8_pvt_cpk_ac_suite",
            "sim",
            3,
            25,
            "3 PVT corners + 25-trial MC (Cpk/12-bin hist) + AC Bode + Parametric",
            || {
                let rep = opencircuit_sim::run_declared_analyses(&pvt);
                black_box(rep.passed_checks);
            },
        ));
    }

    // 24-26. Pillar 10: Multi-Board System Verify + AP214 STEP, Release ZIP, and 3D Stacked Assembly Mesh
    {
        let sys_raw = core::sample_stacked_mezzanine_system_yaml();
        let sys_manifest = core::parse_system_manifest(sys_raw).expect("stacked system manifest");
        let compiled_boards = core::compile_system_boards(&sys_manifest).expect("compile system boards");
        let sys_rep = core::verify_compiled_system(&sys_manifest, &compiled_boards, None)
            .expect("verify compiled system");

        entries.push(core::run_bench(
            "core::pillar10_system_verify_step",
            "core",
            3,
            30,
            "2-PCB stacked SYS-501..504 verify + combined AP214 STEP (zero-recompile)",
            || {
                let rep = core::verify_compiled_system(&sys_manifest, &compiled_boards, None).unwrap();
                let step = core::export_compiled_system_step_ap214(&sys_manifest, &compiled_boards);
                black_box((rep.total_wires, step.len()));
            },
        ));

        entries.push(core::run_bench(
            "core::pillar10_system_release_zip",
            "core",
            2,
            20,
            "47-file deterministic PKZIP (per-board CAM + PDF + iBOM + SVGs + KiCad + SPICE + STEP + SHA256SUMS)",
            || {
                let (zip, sum) =
                    core::build_system_release_zip_bytes(&sys_manifest, Some(sys_raw), None)
                        .unwrap();
                black_box((zip.len(), sum.file_count));
            },
        ));

        let settings = core::RenderSettings::default();
        let boards_with_none: Vec<_> = compiled_boards
            .iter()
            .map(|(n, c)| (n.clone(), c.clone(), None))
            .collect();
        let sample_sys_scene = opencircuit_render::build_system_assembly_scene(
            &sys_manifest,
            &boards_with_none,
            &sys_rep,
            &settings,
        );
        entries.push(core::run_bench(
            "render::pillar10_system_3d_assembly",
            "render",
            4,
            40,
            format!(
                "{} verts / {} tris (2 PCBs + M3 standoffs + cables + CNC cage)",
                sample_sys_scene.vertices.len(),
                sample_sys_scene.indices.len() / 3
            ),
            || {
                let s = opencircuit_render::build_system_assembly_scene(
                    &sys_manifest,
                    &boards_with_none,
                    &sys_rep,
                    &settings,
                );
                black_box(s.vertices.len());
            },
        ));

        // 27-30. Print Pack PDF, ISO-7200 SVGs, Bidirectional KiCad 8/9 & Hierarchical SPICE .SUBCKT/System
        let p8_circuit = core::load_preset("mixed_signal_pvt_dft").unwrap();
        let sample_pdf = core::export_print_pack_pdf(&p8_circuit);
        entries.push(core::run_bench(
            "core::export_print_pack_pdf_3page",
            "core",
            4,
            60,
            format!("3-page ISO-32000 PDF ({:.1} KB, zero deps)", sample_pdf.len() as f64 / 1024.0),
            || {
                let pdf = core::export_print_pack_pdf(&p8_circuit);
                black_box(pdf.len());
            },
        ));

        let sample_sch_svg = core::export_schematic_drawing_svg(&p8_circuit);
        let sample_asm_svg = core::export_assembly_drawing_svg(&p8_circuit);
        entries.push(core::run_bench(
            "core::export_schematic_and_assembly_svg",
            "core",
            4,
            60,
            format!(
                "ISO-7200 Schematic ({:.1} KB) + Assembly ({:.1} KB)",
                sample_sch_svg.len() as f64 / 1024.0,
                sample_asm_svg.len() as f64 / 1024.0
            ),
            || {
                let s1 = core::export_schematic_drawing_svg(&p8_circuit);
                let s2 = core::export_assembly_drawing_svg(&p8_circuit);
                black_box(s1.len() + s2.len());
            },
        ));

        entries.push(core::run_bench(
            "core::kicad_sch_pcb_roundtrip",
            "core",
            3,
            30,
            "KiCad 8/9 .kicad_sch + .kicad_pcb export -> re-import round-trip",
            || {
                let sch = core::export_kicad_sch(&p8_circuit);
                let pcb = core::export_kicad_pcb(&p8_circuit);
                let c_sch = core::import_kicad_sch(&sch).unwrap();
                let c_pcb = core::import_kicad_pcb(&pcb).unwrap();
                black_box((c_sch.components.len(), c_pcb.components.len()));
            },
        ));

        entries.push(core::run_bench(
            "core::spice_subckt_and_system_netlist",
            "core",
            4,
            50,
            "SPICE .SUBCKT export -> import + 2-board hierarchical .system.cir",
            || {
                let sub = core::export_spice_subckt(&p8_circuit);
                let imp = core::import_spice_subckt_to_circuit(&sub).unwrap();
                let sys_cir = core::export_compiled_system_spice_netlist(&sys_manifest, &compiled_boards);
                black_box((imp.component_count, sys_cir.len()));
            },
        ));

        // 31-32. Loop-6: Offline Interactive BOM HTML (iBOM) & Full Structural ECO Diff + PR Markdown
        let sample_ibom = core::export_interactive_bom_html(&p8_circuit);
        entries.push(core::run_bench(
            "core::export_interactive_bom_html",
            "core",
            4,
            60,
            format!(
                "Standalone single-file offline iBOM HTML ({:.1} KB, SVG + JS)",
                sample_ibom.len() as f64 / 1024.0
            ),
            || {
                let html = core::export_interactive_bom_html(&p8_circuit);
                black_box(html.len());
            },
        ));

        let mosfet_base = core::load_preset("mosfet_led_driver").unwrap();
        entries.push(core::run_bench(
            "core::compute_full_eco_diff_and_markdown",
            "core",
            4,
            50,
            "Full Hardware ECO Diff (Dual RFC-8785 hashes + DRC + SI deltas + PR Markdown)",
            || {
                let full = core::compute_full_eco_diff(&mosfet_base, &p8_circuit);
                let md = core::format_eco_diff_markdown(&full);
                black_box((full.eco.total_changes, md.len()));
            },
        ));
    }

    let report = core::BenchSuiteReport {
        label,
        profile,
        entries,
        issues_detected: issues,
    };

    let mut diffs = Vec::new();
    let mut baseline_label: Option<String> = None;
    let reg_thresh = fail_on_regression_pct.unwrap_or(15.0);
    if let Some(base_path) = &compare_baseline {
        let raw = std::fs::read_to_string(base_path)?;
        let baseline: core::BenchSuiteReport = serde_json::from_str(&raw)?;
        baseline_label = Some(baseline.label.clone());
        diffs = core::compare_benchmarks_with_threshold(&baseline, &report, reg_thresh);
    }

    if let Some(save_path) = &save_baseline {
        if let Some(parent) = save_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(save_path, serde_json::to_string_pretty(&report)?)?;
    }

    if let Some(md_path) = &markdown_out {
        if let Some(parent) = md_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let md = core::format_benchmark_markdown(&report, baseline_label.as_deref(), &diffs);
        std::fs::write(md_path, md)?;
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "\n◈ OpenCircuit Release Benchmark Suite  ({} benchmarks · label={}, profile={})",
            report.entries.len(),
            report.label,
            report.profile
        );
        println!("{}", "─".repeat(110));
        println!(
            "{:<40} {:>9} {:>9} {:>9} {:>10}  {}",
            "BENCHMARK", "P50 (µs)", "MEAN (µs)", "P95 (µs)", "OPS/SEC", "NOTES"
        );
        println!("{}", "─".repeat(110));
        for e in &report.entries {
            println!(
                "{:<40} {:>9.1} {:>9.1} {:>9.1} {:>10.0}  {}",
                e.name, e.p50_us, e.mean_us, e.p95_us, e.ops_per_sec, e.notes
            );
        }
        println!("{}", "─".repeat(110));

        if !report.issues_detected.is_empty() {
            println!("\n⚠ Automated Bottleneck & Issue Findings ({}):", report.issues_detected.len());
            for a in &report.issues_detected {
                println!("  [{} · {}] {}", a.code, a.severity.to_uppercase(), a.message);
                println!("     → {}", a.suggestion);
            }
        } else {
            println!("\n✓ Zero critical performance anomalies detected.");
        }

        if !diffs.is_empty() {
            println!(
                "\n◈ Release Checkpoint Diff vs '{}' (regression gate: +>{:.0}%):",
                baseline_label.as_deref().unwrap_or("baseline"),
                reg_thresh
            );
            println!("{}", "─".repeat(96));
            println!(
                "{:<40} {:>11} {:>11} {:>9} {:>9}  {}",
                "BENCHMARK", "BASE P50", "CURR P50", "SPEEDUP", "DELTA", "STATUS"
            );
            println!("{}", "─".repeat(96));
            for d in &diffs {
                println!(
                    "{:<40} {:>9.1}µs {:>9.1}µs {:>8.2}× {:>+8.1}%  {}",
                    d.name, d.baseline_p50_us, d.current_p50_us, d.speedup, d.delta_pct, d.status
                );
            }
            println!("{}", "─".repeat(96));
        }

        if let Some(save_path) = &save_baseline {
            println!("Saved baseline JSON -> {}", save_path.display());
        }
        if let Some(md_path) = &markdown_out {
            println!("Saved Markdown checkpoint report -> {}", md_path.display());
        }
    }

    // Release Gate Enforcement
    let critical_count = report
        .issues_detected
        .iter()
        .filter(|i| i.severity == "critical")
        .count();
    if critical_count > 0 && fail_on_regression_pct.is_some() {
        bail!("Performance gate failed: {critical_count} critical engine anomaly(s) detected");
    }
    if let Some(thresh) = fail_on_regression_pct {
        let regs: Vec<&core::BenchDiffEntry> =
            diffs.iter().filter(|d| d.status == "REGRESSION").collect();
        if !regs.is_empty() {
            let names: Vec<&str> = regs.iter().map(|r| r.name.as_str()).collect();
            bail!(
                "Performance regression gate (+>{thresh:.0}%) failed on {} benchmark(s): {}",
                regs.len(),
                names.join(", ")
            );
        }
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
    } else if target == "stress_102" {
        core::build_stress_circuit(20)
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
        update_scene_telemetry_uniforms(&mut scene, &circuit, &f);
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

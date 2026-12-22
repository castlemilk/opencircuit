use opencircuit_core::*;
use opencircuit_sim::{
    analyze_circuit_performance, generate_design_review_report, run_ac_sweep, run_simulation,
    solve_board_thermal_pdn_fem, LiveSimulator,
};

fn assert_frame_finite(frame: &SimulationFrame, ctx: &str) {
    assert!(
        frame.total_power_w.is_finite(),
        "{ctx}: total_power_w is non-finite: {}",
        frame.total_power_w
    );
    assert!(
        frame.peak_temperature_c.is_finite(),
        "{ctx}: peak_temperature_c is non-finite: {}",
        frame.peak_temperature_c
    );
    for (net, &v) in &frame.node_voltages_v {
        assert!(v.is_finite(), "{ctx}: net '{net}' has non-finite voltage {v}");
    }
    for (cid, st) in &frame.component_states {
        assert!(
            st.voltage_drop_v.is_finite()
                && st.current_a.is_finite()
                && st.power_w.is_finite()
                && st.temperature_c.is_finite(),
            "{ctx}: component '{cid}' has non-finite telemetry: {st:?}"
        );
    }
}

#[test]
fn e2e_fmea_faults_on_every_component_kind_including_vsrc_and_clock() {
    for preset_id in ["mosfet_led_driver", "breadboard_logic_switches"] {
        let base = load_preset(preset_id).expect("preset must load");
        let comp_ids: Vec<String> = base.components.iter().map(|c| c.id.clone()).collect();
        for cid in comp_ids {
            for fault in ["open", "short"] {
                let mut c = base.clone();
                if let Some(comp) = c.component_mut(&cid) {
                    comp.metadata.insert("fault".into(), fault.into());
                }
                let mut sim = LiveSimulator::new(c.clone(), SimulationConfig::default());
                let dc = sim.solve_dc_operating_point();
                assert_frame_finite(&dc, &format!("{preset_id}/{cid}/{fault}/dc"));
                for step_i in 0..5 {
                    let tr = sim.step(0.002);
                    assert_frame_finite(&tr, &format!("{preset_id}/{cid}/{fault}/step{step_i}"));
                }
                let ac = run_ac_sweep(&c, &SimulationConfig::default());
                for pt in &ac {
                    assert!(pt.frequency_hz.is_finite());
                    for (n, &db) in &pt.magnitude_db {
                        assert!(db.is_finite(), "{preset_id}/{cid}/{fault}/ac {n} db={db}");
                    }
                    for (n, &ph) in &pt.phase_deg {
                        assert!(ph.is_finite(), "{preset_id}/{cid}/{fault}/ac {n} ph={ph}");
                    }
                }
            }
        }
    }
}

#[test]
fn e2e_adversarial_numerical_edge_cases_never_panic_or_nan() {
    // 1. Empty board
    let empty = Circuit::new("empty", "Empty Board");
    let mut sim_empty = LiveSimulator::new(empty.clone(), SimulationConfig::default());
    assert_frame_finite(&sim_empty.solve_dc_operating_point(), "empty/dc");
    assert_frame_finite(&sim_empty.step(0.001), "empty/tr");
    assert!(run_ac_sweep(&empty, &SimulationConfig::default()).is_empty());

    // 2. Unwired / shorted voltage sources, 0-ohm resistor, 0F cap, 0H inductor, NaN/Inf params, orphan bridge
    let mut nasty = Circuit::new("nasty", "Adversarial Numerical Stress Board");
    let mut v_float = make_component("V_FLOAT", ComponentKind::VoltageSource, Vec2::new(-20.0, 0.0));
    v_float.params.primary_value = 5.0; // pins left unwired (both GND/0)

    let mut v_nan = make_component("V_NAN", ComponentKind::VoltageSource, Vec2::new(-10.0, 0.0));
    v_nan.params.primary_value = f64::NAN;
    v_nan.params.secondary_value = f64::INFINITY;
    v_nan.params.offset_value = f64::NEG_INFINITY;
    v_nan.pins[0].net_name = "VCC".into();
    v_nan.pins[1].net_name = "GND".into();

    let mut r_zero = make_component("R_ZERO", ComponentKind::Resistor, Vec2::new(0.0, 0.0));
    r_zero.params.primary_value = 0.0;
    r_zero.pins[0].net_name = "VCC".into();
    r_zero.pins[1].net_name = "N1".into();

    let mut r_inf = make_component("R_INF", ComponentKind::Resistor, Vec2::new(10.0, 0.0));
    r_inf.params.primary_value = f64::INFINITY;
    r_inf.pins[0].net_name = "N1".into();
    r_inf.pins[1].net_name = "GND".into();

    let mut c_zero = make_component("C_ZERO", ComponentKind::Capacitor, Vec2::new(15.0, 0.0));
    c_zero.params.primary_value = 0.0;
    c_zero.params.parasitics.esr_ohms = f64::NAN;
    c_zero.pins[0].net_name = "N1".into();
    c_zero.pins[1].net_name = "GND".into();

    let mut l_zero = make_component("L_ZERO", ComponentKind::Inductor, Vec2::new(20.0, 0.0));
    l_zero.params.primary_value = -5.0;
    l_zero.params.parasitics.esr_ohms = f64::INFINITY;
    l_zero.pins[0].net_name = "N1".into();
    l_zero.pins[1].net_name = "N2".into();

    let mut r_load = make_component("R_LOAD", ComponentKind::Resistor, Vec2::new(25.0, 0.0));
    r_load.params.primary_value = f64::NAN;
    r_load.pins[0].net_name = "N2".into();
    r_load.pins[1].net_name = "GND".into();

    nasty.components.extend([v_float, v_nan, r_zero, r_inf, c_zero, l_zero, r_load]);
    nasty.bridges.push(DomainBridgeSpec {
        id: "BR_ORPHAN".into(),
        kind: BridgeKind::SchmittComparator,
        from_net: "MISSING_IN".into(),
        to_net: "MISSING_OUT".into(),
        v_ref_v: Some(f64::NAN),
        v_ih_v: None,
        v_il_v: None,
        hysteresis_v: Some(-1.0),
        sample_period_ns: Some(0.0),
        isolation_kv: None,
    });

    let mut sim = LiveSimulator::new(nasty.clone(), SimulationConfig::default());
    assert_frame_finite(&sim.solve_dc_operating_point(), "nasty/dc");
    for step_i in 0..8 {
        assert_frame_finite(&sim.step(0.002), &format!("nasty/step{step_i}"));
    }
    let ac = run_ac_sweep(&nasty, &SimulationConfig::default());
    assert!(!ac.is_empty());
    for pt in &ac {
        for (n, &db) in &pt.magnitude_db {
            assert!(db.is_finite(), "nasty/ac {n} non-finite db={db}");
        }
    }
}

#[test]
fn e2e_full_v2_hardware_pipeline_compile_sim_drc_cam_canonical() {
    let yaml = r#"
opencircuit: v1
name: E2E Production Mixed-Signal Sensor Node
board:
  width_mm: 92
  height_mm: 64
  layers: 4
  solder_mask: matte_obsidian
  outline:
    - [-46, -32]
    - [40, -32]
    - [46, -26]
    - [46, 32]
    - [-46, 32]
  cutouts:
    - id: SLOT_ANT
      center_mm: { x: 33, y: -19 }
      width_mm: 10
      height_mm: 10
  zones:
    - id: Z_GND_BOT
      net: GND
      layer: bottom
      outline: [[-42, -28], [42, -28], [42, 28], [-42, 28]]
constraints:
  fab_profile: jlcpcb_4l_standard
components:
  V1: { type: voltage_source, value: 3.3V, pos: [-30, 0] }
  R_TOP: { type: resistor, value: 5k, pos: [-14, 6] }
  R_BOT: { type: resistor, value: 10k, pos: [-14, -8] }
  R_LOAD: { type: resistor, value: 10k, pos: [12, 0] }
  R_OPT: { type: resistor, value: 4.7k, pos: [12, 14] }
nets:
  VCC: [V1.+, R_TOP.1]
  SENSE_ANALOG: [R_TOP.2, R_BOT.1]
  DIG_5V: [R_LOAD.1, R_OPT.1]
  GND: [V1.-, R_BOT.2, R_LOAD.2, R_OPT.2]
domains:
  VCC: { kind: power, voltage_nom_v: 3.3 }
  SENSE_ANALOG: { kind: analog, voltage_nom_v: 3.3 }
  DIG_5V: { kind: digital, voltage_nom_v: 5.0 }
bridges:
  - id: BR_LEVEL_CMP
    kind: schmitt_comparator
    from_net: SENSE_ANALOG
    to_net: DIG_5V
    v_il_v: 1.0
    v_ih_v: 2.0
variants:
  prod:
    dnp: [R_OPT]
assertions:
  - id: sense_2v2
    kind: net_voltage
    net: SENSE_ANALOG
    target_v: 2.2
    tolerance_pct: 5.0
  - id: dig_5v_hi
    kind: net_voltage
    net: DIG_5V
    min_v: 4.5
    max_v: 5.1
  - id: drc_zero
    kind: drc_clean
    max_errors: 0
"#;

    let (mut circuit, diags) = compile_yaml_with_variant(yaml, Some("prod")).expect("YAML v2 must compile");
    assert!(
        diags.iter().any(|d| d.contains("Applied assembly variant 'prod'")),
        "expected variant diagnostic, got: {diags:?}"
    );
    assert_eq!(circuit.active_variant.as_deref(), Some("prod"));
    assert_eq!(
        circuit.component("R_OPT").unwrap().metadata.get("dnp").map(String::as_str),
        Some("true")
    );

    // 1. Simulate DC + Transient + AC + Thermal/PDN FEM + Performance + Review Dossier
    let sim_cfg = SimulationConfig {
        mode: AnalysisMode::Transient,
        duration_s: 0.04,
        time_step_s: 0.004,
        ..Default::default()
    };
    let sim_res = run_simulation(&circuit, &sim_cfg);
    assert!(!sim_res.frames.is_empty());
    let last = sim_res.frames.last().unwrap();
    assert_frame_finite(last, "e2e_v2/last");
    assert!(
        (last.node_voltages_v["DIG_5V"] - 5.0).abs() < 0.25,
        "expected Schmitt bridge to drive 5V domain rail, got {}",
        last.node_voltages_v["DIG_5V"]
    );

    // 2. DRC/ERC + Hardware TDD Assertions
    let drc = run_drc_erc(&circuit, Some(last));
    let assertions = evaluate_circuit_assertions(&circuit, Some(last), &drc);
    assert!(
        assertions.all_passed,
        "expected all 3 v2 assertions to pass, got: {:?}",
        assertions.outcomes
    );

    // 3. Thermal/PDN FEM + Performance + Design Review Dossier
    let fem = solve_board_thermal_pdn_fem(&circuit, last);
    assert!(fem.max_temp_c.is_finite() && fem.nx > 4 && fem.ny > 4);
    let perf = analyze_circuit_performance(&circuit, &sim_cfg, None);
    assert!(perf.total_input_power_w.is_finite());
    let rules = resolve_design_rules_for_circuit(&circuit);
    let dossier = generate_design_review_report(&circuit, &sim_cfg, &rules);
    assert_eq!(dossier.gates.len(), 6);

    // 4. Full Manufacturing Exports (CAM Gerbers/Drill/CPL + BOM CSV + SPICE + STEP + IPC-2581)
    let cam = generate_cam_package(&circuit);
    assert!(cam.files.len() >= 8);
    let zip_bytes = build_fab_zip_bytes(&circuit);
    assert!(zip_bytes.starts_with(b"PK\x03\x04"), "fab ZIP must start with PKZIP magic");
    let bom = generate_bom(&circuit);
    assert!(
        bom.lines.iter().all(|l| !l.designators.contains(&"R_OPT".to_string())),
        "DNP component R_OPT must be excluded from production BOM"
    );
    let spice = export_spice_netlist(&circuit);
    assert!(spice.contains("V1"));
    let step = export_board_step_ap214(&circuit);
    assert!(step.contains("ISO-10303-21"));
    let ipc = export_ipc2581_xml(&circuit);
    assert!(ipc.contains("<IPC-2581"));

    // 5. Canonical v2 Dual SHA-256 Invariance (cosmetic silkscreen change alters source_sha256 only)
    let snap1 = build_canonical_snapshot(&circuit);
    circuit.board.silkscreen_title = "REV 2.0 COSMETIC".into();
    let snap2 = build_canonical_snapshot(&circuit);
    assert_ne!(snap1.source_sha256, snap2.source_sha256);
    assert_eq!(snap1.sim_semantic_sha256, snap2.sim_semantic_sha256);
}

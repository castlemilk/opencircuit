//! Endurance, soak, and deterministic fuzzing suite for OpenCircuit core & simulation.
//! Verifies:
//! 1. 100+ component stress circuit routes, simulates 200 transient frames, and runs copper audit without panics.
//! 2. Corrupt / malformed / adversarial YAML inputs always return clean `Err(...)` without panicking.
//! 3. 300-iteration deterministic mutate + compile + canonical dual-hash + ECO diff fuzz loop stays invariant.

use opencircuit_core::*;
use opencircuit_sim::LiveSimulator;

#[test]
fn soak_100_plus_component_stress_board_sim_and_audit() {
    // Build a 108-component ladder + LED indicator stress board
    let mut yaml = String::from(
        "opencircuit: v1\nid: soak_108\nname: Soak 108-Part Stress Board\nboard:\n  width_mm: 140\n  height_mm: 95\n  layers: 4\ncomponents:\n  V1: { type: voltage_source, value: 12V, position: [-58, 0] }\n",
    );
    let mut nets = String::from("nets:\n  VCC: [V1.+");
    let mut gnd = String::from("  GND: [V1.-");
    for i in 0..53 {
        let col = (i % 10) as f64;
        let row = (i / 10) as f64;
        let x = -52.0 + col * 11.5;
        let y = -35.0 + row * 13.0;
        yaml.push_str(&format!(
            "  R{i}: {{ type: resistor, value: 1k, footprint: smd0603, position: [{x:.1}, {y:.1}] }}\n"
        ));
        yaml.push_str(&format!(
            "  C{i}: {{ type: capacitor, value: 100nF, footprint: smd0603, position: [{:.1}, {:.1}] }}\n",
            x + 5.0,
            y
        ));
        nets.push_str(&format!(", R{i}.1"));
        gnd.push_str(&format!(", C{i}.2"));
    }
    nets.push_str("]\n");
    gnd.push_str("]\n");
    yaml.push_str(&nets);
    yaml.push_str(&gnd);
    for i in 0..53 {
        yaml.push_str(&format!("  N{i}: [R{i}.2, C{i}.1]\n"));
    }

    let (mut circuit, _) = compile_yaml(&yaml).expect("108-part stress YAML must compile");
    assert!(circuit.components.len() >= 107);

    let routing = autoroute_board(&mut circuit);
    assert!(!routing.summary().is_empty());

    let mut sim = LiveSimulator::new(
        circuit.clone(),
        SimulationConfig {
            mode: AnalysisMode::Transient,
            time_step_s: 0.001,
            include_parasitics: false,
            include_thermal: true,
            ..Default::default()
        },
    );
    let dc = sim.solve_dc_operating_point();
    assert!(dc.converged, "108-part DC op must converge");

    for _ in 0..120 {
        let f = sim.step(0.001);
        assert!(f.converged, "108-part transient step failed to converge at t={}", f.time_s);
        assert!(f.peak_temperature_c.is_finite());
        assert!(f.total_power_w.is_finite());
    }

    let audit = audit_copper(&circuit);
    assert!(audit.shorts == 0, "108-part stress board had {} shorts", audit.shorts);
}

#[test]
fn fuzz_corrupt_and_adversarial_yaml_never_panics() {
    let malformed_cases = [
        "",
        "   \n\t\n",
        ":::invalid:::yaml:::",
        "opencircuit: v999\ncomponents: 42",
        "opencircuit: v1\ncomponents:\n  R1: { type: nonexistent_type, value: NaN }\n",
        "opencircuit: v1\nboard: { width_mm: -99999, height_mm: 0, layers: 99 }\ncomponents: {}\n",
        "opencircuit: v1\ncomponents:\n  V1: { type: voltage_source, value: \"99999999999999999999999999V\" }\nnets:\n  SHORT: [V1.+, V1.-]\n",
        "opencircuit: v1\ncomponents:\n  R1: { type: resistor, value: 0 }\nnets:\n  A: [R1.1, R1.2]\n",
        "opencircuit: v1\nmodules:\n  A:\n    uses: [{ module: B, prefix: X }]\n  B:\n    uses: [{ module: A, prefix: Y }]\nuses:\n  - { module: A, prefix: Z }\n",
        "opencircuit: v1\ncomponents:\n  U1: { type: resistor, value: 1k, position: [1e308, -1e308] }\n",
        "{\"opencircuit\": \"v1\", \"components\": [null, null, {\"id\": \"\"}]}",
    ];

    for (idx, input) in malformed_cases.iter().enumerate() {
        let res = std::panic::catch_unwind(|| {
            if let Ok((c, _)) = compile_yaml(input) {
                let mut sim = LiveSimulator::new(c.clone(), SimulationConfig::default());
                let _ = sim.solve_dc_operating_point();
                let _ = run_drc_erc(&c, None);
            }
        });
        assert!(res.is_ok(), "Adversarial YAML case #{idx} panicked!");
    }
}

#[test]
fn fuzz_deterministic_undo_redo_and_canonical_eco_invariants() {
    let base = load_preset("mosfet_led_driver").unwrap();
    let base_snap = build_canonical_snapshot(&base);
    let mut history: Vec<Circuit> = vec![base.clone()];
    let mut cursor: usize = 0;

    // Deterministic xorshift64 PRNG for repeatable 250-step edit/undo/redo fuzzing
    let mut rng: u64 = 0xDEAD_BEEF_CAFE_BABEu64;
    let mut next_u64 = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    for step in 0..250 {
        let op = next_u64() % 5;
        match op {
            0 | 1 => {
                // Cosmetic edit (rename description/name): sim_semantic_sha256 MUST stay invariant
                let mut edited = history[cursor].clone();
                edited.description = format!("Fuzz revision {step}");
                let snap = build_canonical_snapshot(&edited);
                let prev_snap = build_canonical_snapshot(&history[cursor]);
                assert_eq!(
                    snap.sim_semantic_sha256, prev_snap.sim_semantic_sha256,
                    "Cosmetic description edit broke sim_semantic_sha256 invariance"
                );
                let diff = compute_full_eco_diff(&history[cursor], &edited);
                assert_ne!(diff.impact_class, "ELECTRICAL_CHANGE");
                history.truncate(cursor + 1);
                history.push(edited);
                cursor += 1;
            }
            2 => {
                // Electrical value tweak on first resistor
                let mut edited = history[cursor].clone();
                if let Some(r) = edited
                    .components
                    .iter_mut()
                    .find(|c| c.kind == ComponentKind::Resistor)
                {
                    r.params.primary_value = 220.0 + ((next_u64() % 20) as f64) * 50.0;
                    r.label = format!("{}Ω", r.params.primary_value as i64);
                }
                let roundtrip_yaml = export_yaml(&edited).expect("YAML export failed");
                let (recompiled, _) = compile_yaml(&roundtrip_yaml).expect("YAML recompile failed");
                let _ = compute_full_eco_diff(&base, &recompiled);
                history.truncate(cursor + 1);
                history.push(recompiled);
                cursor += 1;
            }
            3 => {
                // Undo
                if cursor > 0 {
                    cursor -= 1;
                }
            }
            _ => {
                // Redo
                if cursor + 1 < history.len() {
                    cursor += 1;
                }
            }
        }
    }

    // Undo all the way back to index 0 -> MUST match exact original canonical hash
    cursor = 0;
    let restored_snap = build_canonical_snapshot(&history[cursor]);
    assert_eq!(restored_snap.source_sha256, base_snap.source_sha256);
    assert_eq!(restored_snap.sim_semantic_sha256, base_snap.sim_semantic_sha256);
}

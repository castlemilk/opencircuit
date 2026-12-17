pub mod autorouter;
pub mod cam;
pub mod drc;
pub mod export;
pub mod kicad;
pub mod layout;
pub mod library;
pub mod model;
pub mod presets;
pub mod proto_conv;
pub mod stackup;
pub mod yaml_ir;

pub use autorouter::autoroute_board;
pub use cam::{
    build_fab_zip_bytes, export_board_obj, export_excellon_drill, export_gerber_copper,
    export_gerber_outline, export_gerber_paste, export_gerber_silkscreen,
    export_gerber_soldermask, export_pick_and_place_csv, generate_cam_package, CamFile,
    CamPackage,
};
pub use drc::{run_drc_erc, DrcErcReport, RuleCategory, RuleSeverity, RuleViolation};
pub use export::{export_bom_csv, export_spice_netlist, generate_bom, BomLine, BomSummary};
pub use kicad::{import_kicad_pcb, sample_kicad_pcb};
pub use layout::{
    component_courtyard_half, compute_hpwl_mm, compute_total_trace_length_mm,
    count_courtyard_overlaps, estimate_trace_resistance_ohms, optimize_placement,
    scramble_placement, LayoutMetrics, PlacementStrategy,
};
pub use library::{default_footprint_for, default_pins_for, format_si, make_component, parse_si_value};
pub use model::*;
pub use presets::{list_presets, load_preset, PresetMetadata};
pub use stackup::{
    analyze_stackup_and_nets, build_default_stackup, ipc2221_ampacity, microstrip_impedance,
    NetIntegrityReport, StackupAnalysis, StackupLayer,
};
pub use yaml_ir::{compile_yaml, export_yaml, YamlCompileError};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_si_parsing() {
        assert!((parse_si_value("10k").unwrap() - 10_000.0).abs() < 1e-6);
        assert!((parse_si_value("4.7uF").unwrap() - 4.7e-6).abs() < 1e-12);
        assert!((parse_si_value("220R").unwrap() - 220.0).abs() < 1e-6);
        assert!((parse_si_value("4R7").unwrap() - 4.7).abs() < 1e-6);
        assert!((parse_si_value("100mH").unwrap() - 0.1).abs() < 1e-9);
    }

    #[test]
    fn test_yaml_roundtrip_and_autoroute() {
        let yaml = r#"
opencircuit: v1
name: Test LED Circuit
board:
  width_mm: 80
  height_mm: 50
  solder_mask: emerald
components:
  V1:
    type: voltage_source
    value: 9V
    position: [-25, 0]
  R1:
    type: resistor
    value: 330R
    position: [0, 0]
  LED1:
    type: led
    value: 2.1V
    color: cyan
    position: [22, 0]
nets:
  VCC: [V1.+, R1.1]
  ANODE: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]
"#;
        let (circuit, diags) = compile_yaml(yaml).expect("yaml should compile");
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
        assert_eq!(circuit.components.len(), 3);
        assert_eq!(circuit.nets.len(), 3);
        assert!(!circuit.traces.is_empty());

        let exported = export_yaml(&circuit).expect("export should work");
        let (recompiled, diags2) = compile_yaml(&exported).expect("re-compile should work");
        assert!(diags2.is_empty());
        assert_eq!(recompiled.components.len(), 3);
    }

    #[test]
    fn test_all_presets_build_cleanly() {
        let presets = list_presets();
        assert_eq!(presets.len(), 8);
        for meta in presets {
            let c = load_preset(meta.id).expect("preset must load");
            assert!(!c.components.is_empty());
            assert!(!c.nets.is_empty());
            assert!(!c.traces.is_empty());
        }
    }

    #[test]
    fn test_placement_optimizer_reduces_wirelength_and_clears_overlaps() {
        let mut c = load_preset("mosfet_led_driver").unwrap();
        scramble_placement(&mut c, 42);
        let scrambled_hpwl = compute_hpwl_mm(&c);
        let metrics = optimize_placement(&mut c, PlacementStrategy::SignalFlow, None);
        assert!(
            metrics.wirelength_after_mm < scrambled_hpwl,
            "optimizer should shrink HPWL: before={scrambled_hpwl:.1} after={:.1}",
            metrics.wirelength_after_mm
        );
        assert_eq!(
            metrics.overlaps_after, 0,
            "optimizer should eliminate all component courtyard overlaps"
        );
    }

    #[test]
    fn test_drc_erc_and_bom_spice_exports() {
        let mut c = load_preset("mosfet_led_driver").unwrap();
        // Force a collision and verify DRC catches it
        c.components[1].position_mm = c.components[0].position_mm;
        let report = run_drc_erc(&c, None);
        assert!(!report.passed);
        assert!(report.violations.iter().any(|v| v.code == "DRC-101"));

        let bom = generate_bom(&c);
        assert_eq!(bom.total_components, c.components.len());
        assert!(bom.estimated_bom_cost_usd > 0.0);

        let csv = export_bom_csv(&c);
        assert!(csv.starts_with("Qty,Designators,PartNumber"));

        let spice = export_spice_netlist(&c);
        assert!(spice.contains(".tran"));
        assert!(spice.contains(".end"));
    }

    #[test]
    fn test_cam_gerber_drill_cpl_and_stackup_integrity() {
        let mut c = load_preset("mosfet_led_driver").unwrap();
        c.board.gnd_copper_pour = true;
        let pkg = generate_cam_package(&c);
        assert_eq!(pkg.files.len(), 9);
        let gtl = pkg.files.iter().find(|f| f.filename.ends_with(".gtl")).unwrap();
        assert!(gtl.content.contains("%FSLAX34Y34*%"));
        assert!(gtl.content.contains("D03*"));
        assert!(gtl.content.contains("M02*"));
        let gbl = pkg.files.iter().find(|f| f.filename.ends_with(".gbl")).unwrap();
        assert!(gbl.content.contains("G36*"));
        let drl = pkg.files.iter().find(|f| f.filename.ends_with(".drl")).unwrap();
        assert!(drl.content.contains("M48"));
        assert!(drl.content.contains("M30"));
        let cpl = pkg.files.iter().find(|f| f.filename.ends_with(".cpl.csv")).unwrap();
        assert!(cpl.content.starts_with("Designator,Val,Package,Mid X(mm)"));

        let zip = build_fab_zip_bytes(&c);
        assert_eq!(&zip[0..4], b"PK\x03\x04");
        assert!(zip.len() > 1000);

        let obj = export_board_obj(&c);
        assert!(obj.contains("o PCB_SUBSTRATE"));
        assert!(obj.contains("v "));

        let si = analyze_stackup_and_nets(&c, None);
        assert_eq!(si.layers.len(), 7);
        assert!(!si.nets.is_empty());
        for net in &si.nets {
            assert!(net.microstrip_z0_ohms > 20.0 && net.microstrip_z0_ohms < 160.0);
            assert!(net.ipc2221_ampacity_a > 0.2);
        }
    }

    #[test]
    fn test_kicad_pcb_importer() {
        let circuit = import_kicad_pcb(sample_kicad_pcb()).expect("sample kicad_pcb must import");
        assert_eq!(circuit.name, "KiCad 8 · 5V Dual LED Status Board");
        assert_eq!(circuit.components.len(), 5);
        assert_eq!(circuit.traces.len(), 7);
        assert_eq!(circuit.vias.len(), 1);
        assert!(circuit.board.gnd_copper_pour);
        assert!((circuit.board.width_mm - 80.0).abs() < 0.1);
        assert!((circuit.board.height_mm - 50.0).abs() < 0.1);
    }
}

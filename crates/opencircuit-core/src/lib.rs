pub mod altium;
pub mod autorouter;
pub mod cam;
pub mod copper;
pub mod canonical;
pub mod catalog;
pub mod component_spec;
pub mod datasheet_ingest;
pub mod drc;
pub mod drawing;
pub mod eco;
pub mod enclosure;
pub mod export;
pub mod footprints;
mod parts;
pub mod hierarchy;
pub mod ibom;
pub mod ipc2581;
pub mod ir_preview;
pub mod kicad;
pub mod layout;
pub mod library;
pub mod model;
pub mod pads;
pub mod pdf_export;
pub mod perf;
pub mod presets;
pub mod proto_conv;
pub mod routing;
pub mod spice_import;
pub mod stackup;
pub mod step_export;
pub mod system;
pub mod yaml_ir;

pub use altium::{import_altium_ascii, sample_altium_ascii};
pub use autorouter::{autoroute_board, open_connections, OpenConnection, RoutingReport};
pub use copper::{
    audit_copper, resolve_pours, CopperAudit, CopperFinding, CopperFindingKind, PourPolygon, ResolvedCopper, ResolvedPour,
};
pub use cam::{
    build_fab_zip_bytes, build_zip_from_entries, export_board_obj, export_excellon_drill,
    export_excellon_drill_unplated, export_gerber_copper,
    export_gerber_outline, export_gerber_paste, export_gerber_silkscreen,
    export_gerber_soldermask, export_harness_wirelist_csv, export_pick_and_place_csv,
    export_testpoints_csv,
    generate_cam_package, preflight_cam_export, preflight_cam_export_strict, CamFile, CamPackage,
    CamPreflightError,
};
pub use canonical::{
    build_canonical_snapshot, mm_to_nm, sha256_hex, stamp_durable_entity_ids, to_canonical_json,
    CanonicalBoard, CanonicalDesignSnapshot, CanonicalNet, CanonicalPart, CanonicalTrace,
};
pub use catalog::{component_catalog, find_catalog_part, CatalogPart, CatalogPin, DatasheetSpecs};
pub use component_spec::{
    infer_package_geometry, parse_component_spec, parse_hex_rgb, validate_component_spec,
    ComponentSpec, SpecBodyStyle, SpecIssueSeverity, SpecPackage, SpecPadShape, SpecPadstack,
    SpecPin, SpecRatings, SpecSimulationModel, SpecSymbolUnit, SpecTolerances, SpecValidationIssue,
    SpecValidationReport,
};
pub use datasheet_ingest::{
    auto_process_datasheet_to_spec, sample_datasheet_presets, DatasheetIngestResult,
    ExtractedFieldTrace, SampleDatasheetPreset,
};
pub use drc::{
    auto_fix_drc_with_rules, evaluate_circuit_assertions, resolve_design_rules_for_circuit,
    run_drc_erc, run_drc_erc_with_rules, DesignRules, DrcAutoFixReport, DrcErcReport,
    RuleCategory, RuleSeverity, RuleViolation,
};
pub use drawing::{export_assembly_drawing_svg, export_schematic_drawing_svg};
pub use eco::{
    compute_circuit_eco_diff, compute_full_eco_diff, format_eco_diff_markdown, EcoChange,
    EcoDiffReport, EcoRevisionSummary, FullEcoDiffReport,
};
pub use enclosure::{
    check_enclosure_fit, component_height_mm, EnclosureFitReport, EnclosureSpec,
    EnclosureViolation,
};
pub use export::{
    collect_subckt_ports, export_bom_csv, export_compiled_system_spice_netlist,
    export_spice_netlist, export_spice_subckt, export_system_spice_netlist, generate_bom, BomLine,
    BomSummary,
};
pub use footprints::{chip_outline, data_sheet_pins, fit_pins, land_pattern, package_name, pad_fault, placement_angle_deg, ChipOutline, Land, LandPattern};
pub use hierarchy::{
    instantiate_subcircuit_block, list_subcircuit_blocks, InstantiateBlockReport,
    SubCircuitBlockMeta,
};
pub use ibom::export_interactive_bom_html;
pub use ipc2581::export_ipc2581_xml;
pub use kicad::{
    export_kicad_pcb, export_kicad_sch, import_kicad_pcb, import_kicad_sch, sample_kicad_pcb,
};
pub use layout::{
    component_courtyard_half, compute_hpwl_mm, compute_total_trace_length_mm,
    count_courtyard_overlaps, estimate_trace_resistance_ohms, optimize_placement,
    scramble_placement, snap_components_to_pitch, LayoutMetrics, PlacementStrategy,
};
pub use library::{default_footprint_for, default_pins_for, format_si, make_component, parse_si_value};
pub use model::*;
pub use pads::{board_holes, board_pads, check_drill_files, component_pads, connector_without_pads, BoardHole, BoardPad, HoleKind, PadOwner};
pub use pdf_export::export_print_pack_pdf;
pub use perf::{
    build_stress_circuit, compare_benchmarks, compare_benchmarks_with_threshold,
    format_benchmark_markdown, run_bench, BenchDiffEntry, BenchEntry, BenchSuiteReport,
    FrameSample, PerfAnomaly, PerfProfiler, PerfSnapshot, TraceEvent,
};
pub use presets::{list_presets, load_preset, load_preset_unrouted, PresetMetadata};
pub use routing::{
    apply_length_tuning_trombone, coupled_microstrip_zdiff, route_differential_pair,
    shove_clear_trace_obstacles, total_net_length_mm, DiffPairReport, LengthTuneReport,
    ShoveReport,
};
pub use spice_import::{
    apply_spice_model_to_circuit, builtin_spice_model_presets, import_spice_subckt_to_circuit,
    parse_spice_model, sample_spice_subckt, ParsedSpiceModel, ParsedSpiceSubckt,
};
pub use stackup::{
    analyze_stackup_and_nets, build_default_stackup, calculate_ipc2141_impedance,
    ipc2221_ampacity, microstrip_impedance, ImpedanceCalcInput, ImpedanceCalcResult,
    NetIntegrityReport, StackupAnalysis, StackupLayer,
};
pub use step_export::{
    export_board_step_ap214, export_compiled_system_step_ap214, export_system_step_ap214,
};
pub use system::{
    build_system_release_zip_bytes, compile_and_verify_system,
    compile_and_verify_system_with_powers, compile_system_boards, export_system_signoff_markdown,
    parse_system_manifest, sample_dual_board_system_yaml, sample_stacked_mezzanine_system_yaml,
    verify_compiled_system, EnclosureMaterial, SystemAssertion, SystemAssertionKind,
    SystemAssertionOutcome,
    SystemBoardNode, SystemBoardSummary, SystemBomRow, SystemEnclosureSpec,
    SystemEnclosureSummary, SystemInterconnect, SystemIssue, SystemManifest,
    SystemReleaseBundleSummary, SystemThermalSummary, SystemVerificationReport, SystemWireLink,
    SystemWireOutcome,
};
pub use yaml_ir::{compile_yaml, compile_yaml_with_variant, export_yaml, YamlCompileError};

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
        assert_eq!(presets.len(), 11);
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
        assert_eq!(pkg.files.len(), 12); // 4L board: .gtl, .g1l, .g2l, .gbl + mask/silk/paste/outline/drl/npth.drl/cpl
        assert!(pkg.files.iter().any(|f| f.filename.ends_with(".g1l")));
        assert!(pkg.files.iter().any(|f| f.filename.ends_with(".g2l")));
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
        assert_eq!(circuit.traces.len(), 9);
        assert_eq!(circuit.vias.len(), 1);
        assert!(circuit.board.gnd_copper_pour);
        assert!((circuit.board.width_mm - 80.0).abs() < 0.1);
        assert!((circuit.board.height_mm - 50.0).abs() < 0.1);
    }

    #[test]
    fn test_sprint2_highspeed_routing_dfm_spice_and_hierarchy() {
        let mut c = load_preset("mosfet_led_driver").unwrap();

        // 1. Serpentine Length-Matching Meander Trombone
        let before = total_net_length_mm(&c, "DRAIN");
        let tune = apply_length_tuning_trombone(&mut c, "DRAIN", before + 14.0).unwrap();
        assert!(tune.meanders_added >= 1);
        assert!(tune.length_after_mm > before + 4.0);

        // 2. Coupled Differential Pair Routing (90 ohm USB)
        let dp = route_differential_pair(&mut c, "GATE", "DRAIN", 90.0).unwrap();
        assert!(dp.coupled_zdiff_ohms > 60.0 && dp.coupled_zdiff_ohms < 120.0);
        assert!(dp.length_p_mm > 5.0 && dp.length_n_mm > 5.0);

        // 3. Push-and-Shove Clearance Detour
        let _shove = shove_clear_trace_obstacles(&mut c, 0.25);

        // 4. Custom Design Rules DFM check (acid trap + tight annular ring)
        c.traces.push(TraceSegment {
            net_name: "ACID_TEST".into(),
            layer: CopperLayer::Top,
            width_mm: 0.25,
            points_mm: vec![Vec2::new(0.0, 0.0), Vec2::new(5.0, 0.0), Vec2::new(2.0, 1.5)],
        });
        let strict_rules = DesignRules {
            min_annular_ring_mm: 0.40,
            ..DesignRules::default()
        };
        let drc = run_drc_erc_with_rules(&c, None, &strict_rules);
        assert!(drc.violations.iter().any(|v| v.code == "DFM-201"));
        assert!(drc.violations.iter().any(|v| v.code == "DFM-203"));

        // 5. SPICE .MODEL Vendor Device Importer
        let (applied_id, parsed) = apply_spice_model_to_circuit(
            &mut c,
            ".MODEL IRF540N NMOS(VTO=3.6 KP=14.2 RD=0.044 RS=0.008)",
            Some("Q1"),
        )
        .unwrap();
        assert_eq!(applied_id, "Q1");
        assert!((parsed.primary_value - 3.6).abs() < 1e-6);
        assert_eq!(c.component("Q1").unwrap().part_number, "IRF540N");

        // 6. Hierarchical Reusable Sub-Circuit Block Instancing
        let before_count = c.components.len();
        let mut ports = std::collections::BTreeMap::new();
        ports.insert("SIG".into(), "VCC_12V".into());
        ports.insert("GND".into(), "GND".into());
        let rep = instantiate_subcircuit_block(&mut c, "led_indicator", &ports).unwrap();
        assert_eq!(rep.added_components.len(), 2);
        assert_eq!(c.components.len(), before_count + 2);
    }

    #[test]
    fn test_sprint3_step_ap214_ipc2581_and_distributor_bom() {
        let c = load_preset("mosfet_led_driver").unwrap();

        let step = export_board_step_ap214(&c);
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.contains("AUTOMOTIVE_DESIGN"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('PCB_SUBSTRATE'"));
        assert!(step.contains("END-ISO-10303-21;"));

        let ipc = export_ipc2581_xml(&c);
        assert!(ipc.contains(r#"<IPC-2581 revision="B""#));
        assert!(ipc.contains("<Stackup name=\"PRIMARY_STACKUP\""));
        assert!(ipc.contains("<LogicalNet"));
        assert!(ipc.contains("</IPC-2581>"));

        let bom = generate_bom(&c);
        assert!(bom.estimated_100pc_unit_usd < bom.estimated_bom_cost_usd);
        assert!(bom.lines.iter().all(|l| l.lcsc_part.starts_with('C') && !l.digikey_part.is_empty()));
    }

    #[test]
    fn test_sprint4_enclosure_eco_and_altium_importer() {
        let base = load_preset("mosfet_led_driver").unwrap();
        // 1. Tight enclosure ceiling triggers ENC-301 collision on tall TO-220 MOSFET (14.5mm)
        let tight = EnclosureSpec {
            enabled: true,
            inner_ceiling_mm: 14.0,
            ..EnclosureSpec::default()
        };
        let fit_fail = check_enclosure_fit(&base, &tight);
        assert!(!fit_fail.passed);
        assert!(fit_fail.violations.iter().any(|v| v.code == "ENC-301" && v.component_id == "Q1"));

        let tall = EnclosureSpec {
            enabled: true,
            inner_ceiling_mm: 24.0,
            ..EnclosureSpec::default()
        };
        assert!(check_enclosure_fit(&base, &tall).passed);

        // 2. Structural Hardware ECO Diff
        let mut edited = base.clone();
        edited.components[0].position_mm.x += 4.0;
        edited.board.gnd_copper_pour = true;
        let eco = compute_circuit_eco_diff(&base, &edited);
        assert!(eco.components_modified >= 1);
        assert!(eco.total_changes >= 2);

        // 3. Altium ASCII .PcbDoc Importer
        let alt = import_altium_ascii(sample_altium_ascii()).expect("altium sample must import");
        assert_eq!(alt.components.len(), 5);
        assert_eq!(alt.traces.len(), 7);
        assert_eq!(alt.vias.len(), 1);
        assert!(alt.board.gnd_copper_pour);
    }

    #[test]
    fn test_spice_subckt_roundtrip_system_netlist_and_assembly_svg() {
        // 1. Single-board SPICE .SUBCKT export -> re-import round-trip
        let base = load_preset("mixed_signal_pvt_dft").unwrap();
        let subckt = export_spice_subckt(&base);
        let expected_sub = format!(
            "OC_{}",
            base.id
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
                .collect::<String>()
                .to_ascii_uppercase()
        );
        assert!(subckt.contains(&format!(".SUBCKT {expected_sub}")));
        assert!(subckt.contains(&format!(".ENDS {expected_sub}")));

        let imported = import_spice_subckt_to_circuit(&subckt).unwrap();
        assert_eq!(imported.name, expected_sub);
        assert!(imported.component_count >= 4);
        assert!(!imported.circuit.traces.is_empty());
        assert!(!imported.circuit.connectors.is_empty());

        // 2. Built-in sample .SUBCKT import
        let sample_imp = import_spice_subckt_to_circuit(sample_spice_subckt()).unwrap();
        assert_eq!(sample_imp.name, "RC_LPF_STAGE");
        assert_eq!(sample_imp.component_count, 7);
        assert_eq!(sample_imp.ports, vec!["VIN", "VOUT", "GND"]);

        // 3. Multi-board System SPICE .CIR netlist with ASTM B258 harness resistors
        let manifest = parse_system_manifest(sample_stacked_mezzanine_system_yaml()).unwrap();
        let sys_spice = export_system_spice_netlist(&manifest).unwrap();
        assert!(sys_spice.contains(".SUBCKT OC_BRD_CARRIER_MAIN"));
        assert!(sys_spice.contains(".SUBCKT OC_BRD_REMOTE_SENSOR"));
        assert!(sys_spice.contains("X_carrier_main"));
        assert!(sys_spice.contains("R_H_"));
        assert!(sys_spice.contains(".end"));

        // 4. Deterministic ISO-7200 Production Assembly Drawing SVG
        let svg1 = export_assembly_drawing_svg(&base);
        let svg2 = export_assembly_drawing_svg(&base);
        assert_eq!(svg1, svg2, "Assembly SVG must be 100% deterministic");
        assert!(svg1.starts_with("<?xml version=\"1.0\""));
        assert!(svg1.contains("OPENCIRCUIT · ASSEMBLY PRINT PACK"));
        assert!(svg1.contains("RFC-8785 source_sha256:"));
        assert!(svg1.contains("id=\"bom-table\""));
        assert!(svg1.contains("id=\"testpoints\""));

        // 5. Deterministic ISO-7200 IEEE/IEC 2D Schematic Print Sheet SVG
        let sch1 = export_schematic_drawing_svg(&base);
        let sch2 = export_schematic_drawing_svg(&base);
        assert_eq!(sch1, sch2, "Schematic SVG must be 100% deterministic");
        assert!(sch1.starts_with("<?xml version=\"1.0\""));
        assert!(sch1.contains("OPENCIRCUIT · SCHEMATIC PRINT SHEET"));
        assert!(sch1.contains("id=\"schematic-symbols\""));
        assert!(sch1.contains("id=\"net-directory\""));
        assert!(sch1.contains("RFC-8785 source_sha256:"));

        // 6. Deterministic 3-page ISO-32000 PDF 1.4 Vector Print Pack (zero external deps)
        let pdf1 = export_print_pack_pdf(&base);
        let pdf2 = export_print_pack_pdf(&base);
        assert_eq!(pdf1, pdf2, "Print Pack PDF must be byte-for-byte deterministic");
        assert!(pdf1.starts_with(b"%PDF-1.4\n"));
        assert!(pdf1.ends_with(b"%%EOF\n"));
        let pdf_txt = String::from_utf8_lossy(&pdf1);
        assert!(pdf_txt.contains("/Count 3"));
        assert!(pdf_txt.contains("OPENCIRCUIT | ELECTRICAL SCHEMATIC"));
        assert!(pdf_txt.contains("OPENCIRCUIT | PCB ASSEMBLY DRAWING"));
        assert!(pdf_txt.contains("OPENCIRCUIT MANUFACTURING BOM"));
        let snap = build_canonical_snapshot(&base);
        assert!(pdf_txt.contains(&snap.source_sha256));

        // 7. Bidirectional KiCad 8/9 (.kicad_sch + .kicad_pcb -> re-import round-trip)
        let ksch1 = export_kicad_sch(&base);
        let ksch2 = export_kicad_sch(&base);
        assert_eq!(ksch1, ksch2, "KiCad schematic must be deterministic");
        assert!(ksch1.starts_with("(kicad_sch\n"));
        assert!(ksch1.contains("(version 20231120)"));
        assert!(ksch1.contains("(lib_symbols"));
        assert!(ksch1.contains("(global_label "));
        let reimported_sch = import_kicad_sch(&ksch1).expect("exported .kicad_sch must round-trip cleanly");
        assert_eq!(reimported_sch.components.len(), base.components.len());
        assert!(!reimported_sch.nets.is_empty());
        assert!(!reimported_sch.traces.is_empty());

        let kpcb1 = export_kicad_pcb(&base);
        let kpcb2 = export_kicad_pcb(&base);
        assert_eq!(kpcb1, kpcb2, "KiCad PCB must be deterministic");
        assert!(kpcb1.starts_with("(kicad_pcb\n"));
        let reimported = import_kicad_pcb(&kpcb1).expect("exported .kicad_pcb must round-trip cleanly");
        assert!(reimported.components.len() >= base.components.len());

        // 8. Standalone Offline Interactive HTML BOM (iBOM)
        let ibom1 = export_interactive_bom_html(&base);
        let ibom2 = export_interactive_bom_html(&base);
        assert_eq!(ibom1, ibom2, "Interactive BOM HTML must be deterministic");
        assert!(ibom1.starts_with("<!DOCTYPE html>"));
        assert!(ibom1.contains("OpenCircuit Interactive BOM"));
        assert!(ibom1.contains(&snap.source_sha256));
    }
}

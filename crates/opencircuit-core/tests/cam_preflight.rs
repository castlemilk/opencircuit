use opencircuit_core::*;

fn two_layer() -> Circuit {
    let mut board = Circuit::new("control", "Two-layer control");
    board.board.layer_count = 2;
    board
}

fn trace(layer: CopperLayer, name: &str, width_mm: f64) -> TraceSegment {
    TraceSegment {
        net_name: name.into(),
        layer,
        width_mm,
        points_mm: vec![Vec2::new(0., 0.), Vec2::new(2., 0.)],
    }
}

fn blocked(board: &Circuit, reason: CamError) {
    assert_eq!(generate_cam_package(board).unwrap_err(), reason);
    assert_eq!(build_fab_zip_bytes(board).unwrap_err(), reason);
}

#[test]
fn no_partial_files_for_unsupported_stacks_or_unresolved_pours() {
    let mut board = two_layer();
    for count in [0, 1, 3, 4, 6] {
        board.board.layer_count = count;
        blocked(&board, CamError::UnsupportedStackup(count));
    }
    board.board.layer_count = 2;
    for layer in [CopperLayer::Inner1, CopperLayer::Inner2] {
        board.traces = vec![trace(layer, "INNER", 0.31)];
        blocked(&board, CamError::InnerCopper);
    }
    board.traces.clear();
    board.board.gnd_copper_pour = true;
    blocked(&board, CamError::UnresolvedPour);
    assert_eq!(
        export_gerber_copper(&board, CopperLayer::Bottom),
        Err(CamError::UnresolvedPour)
    );
}

#[test]
fn single_layer_inspection_never_flattens_traces_or_apertures() {
    let mut board = Circuit::new("layers", "Layer test");
    let layers = [
        (CopperLayer::Top, "T", 0.21),
        (CopperLayer::Inner1, "A", 0.31),
        (CopperLayer::Inner2, "B", 0.41),
        (CopperLayer::Bottom, "C", 0.51),
    ];
    for (layer, net, width) in layers {
        board.traces.push(trace(layer, net, width));
    }
    for (layer, net, width) in layers {
        let plot = export_gerber_copper(&board, layer).unwrap();
        assert_eq!(plot.matches("G04 Net ").count(), 1);
        assert!(plot.contains(&format!("G04 Net {net}*")));
        assert_eq!(plot.matches("%ADD").count(), 1);
        assert!(plot.contains(&format!("%ADD10C,{width:.4}*%")));
    }
}

#[test]
fn two_layer_smd_control_has_no_invented_drills() {
    let mut board = two_layer();
    let mut resistor = make_component("R1", ComponentKind::Resistor, Vec2::default());
    resistor.footprint = PackageFootprint::Smd0805;
    board.components.push(resistor);
    let package = generate_cam_package(&board).unwrap();
    assert_eq!(package.files.len(), 9);
    assert_eq!(package.total_drill_hits, 0);
    let drill = package
        .files
        .iter()
        .find(|f| f.filename.ends_with(".drl"))
        .unwrap();
    assert!(!drill
        .content
        .lines()
        .any(|line| line.starts_with('X') || line.starts_with("T1")));
    let zip = build_fab_zip_bytes(&board).unwrap();
    assert!(zip.starts_with(b"PK\x03\x04"));
    assert!(zip
        .windows(drill.content.len())
        .any(|bytes| bytes == drill.content.as_bytes()));
}

#[test]
fn drill_tools_follow_declared_via_sizes_and_count_actual_hits() {
    let mut board = two_layer();
    for (x, drill) in [(1., 0.6), (2., 0.35), (3., 0.6)] {
        board.vias.push(Via {
            net_name: "GND".into(),
            position_mm: Vec2::new(x, 4.),
            outer_diameter_mm: 1.2,
            drill_diameter_mm: drill,
        });
    }
    let mut resistor = make_component("R1", ComponentKind::Resistor, Vec2::default());
    resistor.footprint = PackageFootprint::AxialTht;
    board.components.push(resistor);
    let drill = export_excellon_drill(&board).unwrap();
    assert!(drill.contains("T1C0.350\nT2C0.600\nT3C0.900\n"));
    assert!(drill.contains("T1\nX2.000Y-4.000\nT2\nX1.000Y-4.000\nX3.000Y-4.000\nT3\n"));
    let hits = drill.lines().filter(|s| s.starts_with('X')).count();
    assert_eq!(hits, 5);
    assert_eq!(generate_cam_package(&board).unwrap().total_drill_hits, hits);
    for invalid in [f64::NAN, -1., 0., 0.0001, 0.3515, 1.2] {
        board.vias[0].drill_diameter_mm = invalid;
        blocked(&board, CamError::InvalidDrill(1));
    }
    // 0.354 mm rounds down to the same aperture as the 0.350 mm drill.
    board.vias[0].drill_diameter_mm = 0.350;
    board.vias[0].outer_diameter_mm = 0.354;
    blocked(&board, CamError::InvalidDrill(1));
}

#[test]
fn all_current_presets_remain_inspectable_but_are_not_two_layer_fab_jobs() {
    for preset in list_presets() {
        let board = load_preset(preset.id).unwrap();
        blocked(&board, CamError::UnsupportedStackup(4));
        assert!(generate_bom(&board).total_components > 0);
        assert!(export_board_obj(&board).contains("o PCB_SUBSTRATE"));
    }
}

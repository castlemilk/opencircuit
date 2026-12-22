use opencircuit_core::{
    export_gerber_copper, generate_cam_package, preflight_cam_export, preflight_cam_export_strict,
    CamPreflightError, Circuit, CopperLayer, TraceSegment, Vec2, Via,
};

#[test]
fn gerber_copper_layers_plot_strictly_without_inner_layer_bleed() {
    let mut c = Circuit::new("cam_4l_sep", "4-Layer Strict Separation");
    c.board.layer_count = 4;
    c.traces = vec![
        TraceSegment {
            net_name: "NET_TOP".into(),
            layer: CopperLayer::Top,
            width_mm: 0.4,
            points_mm: vec![Vec2::new(-10.0, 0.0), Vec2::new(10.0, 0.0)],
        },
        TraceSegment {
            net_name: "NET_IN1".into(),
            layer: CopperLayer::Inner1,
            width_mm: 0.8,
            points_mm: vec![Vec2::new(-10.0, 4.0), Vec2::new(10.0, 4.0)],
        },
        TraceSegment {
            net_name: "NET_IN2".into(),
            layer: CopperLayer::Inner2,
            width_mm: 1.0,
            points_mm: vec![Vec2::new(-10.0, -4.0), Vec2::new(10.0, -4.0)],
        },
        TraceSegment {
            net_name: "NET_BOT".into(),
            layer: CopperLayer::Bottom,
            width_mm: 0.4,
            points_mm: vec![Vec2::new(-10.0, 8.0), Vec2::new(10.0, 8.0)],
        },
    ];

    let gtl = export_gerber_copper(&c, CopperLayer::Top);
    let g1l = export_gerber_copper(&c, CopperLayer::Inner1);
    let g2l = export_gerber_copper(&c, CopperLayer::Inner2);
    let gbl = export_gerber_copper(&c, CopperLayer::Bottom);

    assert!(gtl.contains("NET_TOP") && !gtl.contains("NET_IN1") && !gtl.contains("NET_IN2"));
    assert!(g1l.contains("NET_IN1") && !g1l.contains("NET_TOP") && !g1l.contains("NET_IN2"));
    assert!(g2l.contains("NET_IN2") && !g2l.contains("NET_TOP") && !g2l.contains("NET_IN1"));
    assert!(gbl.contains("NET_BOT") && !gbl.contains("NET_TOP"));

    let pkg = generate_cam_package(&c);
    assert_eq!(pkg.files.len(), 11);
    assert!(pkg.files.iter().any(|f| f.filename.ends_with(".g1l")));
    assert!(pkg.files.iter().any(|f| f.filename.ends_with(".g2l")));
}

#[test]
fn cam_preflight_catches_invalid_drills_unsupported_stackup_and_unresolved_pour() {
    let mut c = Circuit::new("cam_guard", "CAM Guard Test");
    c.board.layer_count = 4;
    assert_eq!(preflight_cam_export(&c), Ok(()));

    c.board.gnd_copper_pour = true;
    assert_eq!(preflight_cam_export_strict(&c), Err(CamPreflightError::UnresolvedPour));
    c.board.gnd_copper_pour = false;

    c.vias.push(Via {
        net_name: "GND".into(),
        position_mm: Vec2::new(0.0, 0.0),
        outer_diameter_mm: 0.6,
        drill_diameter_mm: 0.8, // invalid: drill > outer pad!
    });
    assert_eq!(preflight_cam_export(&c), Err(CamPreflightError::InvalidDrill(0)));
    c.vias.clear();

    c.board.layer_count = 6;
    assert_eq!(preflight_cam_export(&c), Err(CamPreflightError::UnsupportedStackup(6)));
}

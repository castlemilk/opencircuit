//! The auto-router must never lay copper that touches or crowds another net, and must say what it left open.

mod support;

use opencircuit_core::*;
use support::{check, sense_drive};

fn assert_legal(name: &str, c: &Circuit) {
    let f = check(c);
    assert!(
        f.shorts.is_empty() && f.crowded.is_empty() && f.outside.is_empty(),
        "{name}: shorts {:?}\ncrowded {:?}\noutside {:?}",
        f.shorts,
        f.crowded,
        f.outside
    );
}

#[test]
fn every_example_routes_without_touching_another_net() {
    for p in list_presets() {
        let mut c = load_preset(p.id).unwrap();
        assert_legal(p.id, &c);
        let report = autoroute_board(&mut c);
        if p.id == "mosfet_led_driver" {
            // R5 is placed on LED1 and R7 on LED3, so four pads can't be reached. They are named, not shorted.
            let open: Vec<String> = report.open.iter().map(|o| o.to_string()).collect();
            assert_eq!(
                open,
                [
                    "ANODE_2: R5.2 to LED2.A (R5.2 overlaps LED1.K)",
                    "ANODE_4: R7.2 to LED4.A (R7.2 overlaps LED3.K)",
                    "VCC_12V: R4.1 to R5.1 (R5.1 overlaps LED1.A)",
                    "VCC_12V: R6.1 to R7.1 (R7.1 overlaps LED3.A)",
                ]
            );
            continue;
        }
        assert!(report.is_complete(), "{}: {}", p.id, report.summary());
        let audit = audit_copper(&c);
        assert!(audit.passed, "{}: {:?}", p.id, audit.findings);
    }
}

#[test]
fn a_dense_70_part_board_routes_completely_on_its_planes() {
    let mut c = sense_drive(true);
    assert_legal("sense and drive", &c);
    let report = autoroute_board(&mut c);
    assert_eq!((report.connections > 80, report.summary()), (true, format!("all {} connections routed", report.connections)));
    let audit = audit_copper(&c);
    assert!(audit.passed, "{:?}", audit.findings);
    // Ground belongs on Inner1 and supply on Inner2; nobody else may slice those planes.
    for t in &c.traces {
        match t.layer {
            CopperLayer::Inner1 => assert_eq!(t.net_name, "GND"),
            CopperLayer::Inner2 => assert_eq!(t.net_name, "VCC"),
            _ => {}
        }
    }
}

#[test]
fn hand_drawn_copper_is_kept_exactly_and_routed_around() {
    let first = sense_drive(false);
    let mut again = first.clone();
    let report = autoroute_board(&mut again);
    let same = first.traces.len() == again.traces.len() && first.traces.iter().all(|t| again.traces.contains(t));
    assert!(same, "re-routing must not move locked traces, or stack a second copy of explicit ones");
    assert!(first.vias == again.vias);
    assert_legal("sense and drive, hand routed", &again);
    assert!(report.is_complete(), "{}", report.summary());

    // A locked net keeps its vias as well as its tracks.
    let mut c = load_preset("buck_converter_stage").unwrap();
    let before = c.clone();
    c.routing.locked_nets.push("GND".into());
    autoroute_board(&mut c);
    let gnd = |c: &Circuit| c.vias.iter().filter(|v| v.net_name == "GND").cloned().collect::<Vec<_>>();
    assert!(!gnd(&before).is_empty());
    assert_eq!(gnd(&before), gnd(&c));
    assert_legal("buck with GND locked", &c);
}

#[test]
fn scrambled_boards_stay_legal_under_every_kind_of_rule() {
    type Setup = (&'static str, fn(&mut Circuit));
    let setups: [Setup; 9] = [
        ("defaults", |_| {}),
        ("two layers", |c| c.board.layer_count = 2),
        ("one layer", |c| c.board.layer_count = 1),
        ("manhattan", |c| c.routing.strategy = RouteStrategy::Manhattan),
        ("tight fab rules", |c| {
            c.constraints = Some(BoardConstraints { fab_profile: Some("jlcpcb".into()), ..Default::default() })
        }),
        ("net rule", |c| {
            let rule = NetRouteRule {
                clearance_mm: Some(0.6),
                layer: Some(CopperLayer::Inner1),
                width_mm: Some(1.0),
                via_stitch: true,
                ..Default::default()
            };
            c.routing.net_rules.insert("GND".into(), rule);
        }),
        ("outline and slot", |c| {
            c.board.outline = vec![[-46.0, -30.0], [30.0, -30.0], [46.0, -10.0], [46.0, 30.0], [-20.0, 30.0], [-46.0, 12.0]];
            c.board.cutouts.push(BoardCutout {
                id: "S1".into(),
                label: String::new(),
                center_mm: Vec2::new(2.0, 1.0),
                width_mm: 3.0,
                height_mm: 18.0,
                plated: false,
            });
        }),
        ("holes and keepout", |c| {
            c.board.add_corner_mounting_holes("M3");
            c.board.keepouts.push(KeepoutZone {
                id: "K1".into(),
                label: "antenna".into(),
                kind: KeepoutKind::RfAntenna,
                center_mm: Vec2::new(10.0, -8.0),
                width_mm: 14.0,
                height_mm: 9.0,
            });
        }),
        ("perfboard", |c| c.board.style = BoardStyle::Perfboard),
    ];
    let boards = ["rlc_opamp_filter", "wheatstone_sensor_bridge", "h_bridge_switch_bench"];
    for (i, (name, setup)) in setups.iter().enumerate() {
        for (k, id) in boards.iter().enumerate() {
            let mut c = load_preset(id).unwrap();
            setup(&mut c);
            scramble_placement(&mut c, (i * 10 + k) as u64);
            for (n, part) in c.components.iter_mut().enumerate() {
                part.rotation_deg = [0.0, 90.0, 45.0, 30.0][(n + k) % 4];
            }
            let report = autoroute_board(&mut c);
            let label = format!("{id}, {name}");
            assert_legal(&label, &c);
            assert_eq!(check(&c).open.len(), report.open.len(), "{label}: every open link must be reported");
            assert!(report.open.iter().all(|o| !o.reason.is_empty()), "{label}: {:?}", report.open);
        }
    }
}

#[test]
fn routing_is_the_same_every_time() {
    let mut a = load_preset("h_bridge_switch_bench").unwrap();
    let mut b = a.clone();
    // Where the parts were before must not matter either.
    scramble_placement(&mut b, 9);
    for (p, q) in b.components.iter_mut().zip(&a.components) {
        p.position_mm = q.position_mm;
    }
    assert_eq!(autoroute_board(&mut a), autoroute_board(&mut b));
    assert!(a.traces == b.traces && a.vias == b.vias);
}

#[test]
fn a_connection_that_cannot_be_made_is_named_and_never_forced() {
    // A wall of fixed copper on the only layer cuts the board in two.
    let yaml = r#"
opencircuit: v1
name: Walled
board: { width_mm: 60, height_mm: 40, layers: 1 }
components:
  R1: { type: resistor, value: 1k, position: [-15, 0] }
  R2: { type: resistor, value: 1k, position: [15, 0] }
nets:
  SIG: [R1.2, R2.1]
routing:
  explicit_traces:
    - { net: WALL, layer: top, width_mm: 0.5, points: [[0, -20], [0, 20]] }
"#;
    let (c, diagnostics) = compile_yaml(yaml).unwrap();
    assert!(!c.traces.iter().any(|t| t.net_name == "SIG"));
    assert_eq!(open_connections(&c).len(), 1);
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].starts_with("Not routed: SIG: R1.2 to R2.1 (no clear way is left"), "{diagnostics:?}");

    // With a second layer the same board goes under the wall.
    let (c, diagnostics) = compile_yaml(&yaml.replace("layers: 1", "layers: 2")).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert!(c.vias.len() == 2 && c.traces.iter().any(|t| t.net_name == "SIG" && t.layer == CopperLayer::Bottom));
    assert_legal("two-layer wall", &c);
}

#[test]
fn prototyping_boards_use_insulated_jumpers_that_may_cross() {
    let c = load_preset("breadboard_logic_switches").unwrap();
    assert!(c.vias.is_empty());
    assert!(open_connections(&c).is_empty());
    let audit = audit_copper(&c);
    assert!(audit.passed, "{:?}", audit.findings);

    let mut perf = load_preset("cmos_logic_clock").unwrap();
    perf.board.style = BoardStyle::Perfboard;
    let report = autoroute_board(&mut perf);
    assert!(report.is_complete(), "{}", report.summary());
    assert!(perf.traces.iter().any(|t| t.layer == CopperLayer::Bottom));
    assert_legal("perfboard", &perf);
}

#[test]
fn connector_pins_are_routed_and_connectors_without_pads_are_named() {
    let yaml = r#"
opencircuit: v1
name: Connectors
board: { width_mm: 80, height_mm: 50, layers: 2 }
components:
  R1: { type: resistor, value: 1k, position: [0, 0] }
connectors:
  - { id: J1, family: jst_xh, position: [-32, 0], pins: [{ pin: 1, name: A, net: SIG }, { pin: 2, name: B, net: LINK }, { pin: 3, name: C, net: RET }] }
  - { id: J2, family: terminal_block, position: [32, 0], rotation_deg: 180, pins: [{ pin: 1, name: A, net: LINK }, { pin: 2, name: B, net: RET }] }
nets:
  SIG: [R1.1]
  RET: [R1.2]
"#;
    let (c, diagnostics) = compile_yaml(yaml).unwrap();
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    // LINK joins two connectors and no part.
    assert!(c.traces.iter().any(|t| t.net_name == "LINK"));
    assert_legal("connectors", &c);
    let audit = audit_copper(&c);
    assert!(audit.passed, "{:?}", audit.findings);

    let (c, diagnostics) = compile_yaml(&yaml.replace("family: jst_xh", "family: usb_c")).unwrap();
    assert_legal("a connector without pads", &c);
    let open: Vec<String> = open_connections(&c).iter().map(|o| format!("{} {} {}", o.net, o.from, o.to)).collect();
    assert_eq!(open, ["LINK J2.1 J1.2", "RET R1.2 J1.3", "SIG R1.1 J1.1"]);
    assert!(diagnostics.len() == 3 && diagnostics[0].contains("no pads or holes are exported"), "{diagnostics:?}");
}

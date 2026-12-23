//! Sign-off has to follow the copper that is really exported, not only the design rules.

use opencircuit_core::*;
use opencircuit_sim::generate_design_review_report;

const BOARD: &str = r#"
opencircuit: v1
id: signoff_planes
name: "Hand-routed board with two planes"
board: { width_mm: 60, height_mm: 40, layers: 4, style: pcb }
components:
  V1: { type: voltage_source, value: 5V, footprint: terminal2_p, position: [-16, 0] }
  R1: { type: resistor, value: 1k, footprint: axial_tht, position: [0, 0] }
  LED1: { type: led, value: 2V, footprint: led5mm, position: [16, 0] }
nets:
  VCC: [V1.+, R1.1]
  MID: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]
routing:
  auto_route: false
zones:
  - { id: GND_PLANE, net: GND, layer: inner1, outline: [[-29,-19],[29,-19],[29,19],[-29,19]], clearance_mm: 0.3, thermal_spokes: true, priority: 1 }
  - { id: VCC_PLANE, net: VCC, layer: inner2, outline: [[-29,-19],[29,-19],[29,19],[-29,19]], clearance_mm: 0.3, thermal_spokes: true, priority: 1 }
"#;

fn board() -> Circuit {
    let (mut c, _) = compile_yaml(BOARD).expect("board compiles");
    let pin = |c: &Circuit, id: &str, i: usize| {
        let comp = c.components.iter().find(|k| k.id == id).unwrap();
        comp.pins[i].local_position_mm.rotate_deg(comp.rotation_deg).add(comp.position_mm)
    };
    let mid: Vec<Vec2> = c
        .components
        .iter()
        .flat_map(|k| k.pins.iter().enumerate().map(move |(i, p)| (k.id.clone(), i, p.net_name.clone())))
        .filter(|(_, _, n)| n == "MID")
        .map(|(id, i, _)| pin(&c, &id, i))
        .collect();
    c.traces.push(TraceSegment { net_name: "MID".into(), layer: CopperLayer::Top, width_mm: 0.6, points_mm: mid });
    c
}

fn sign_off(c: &Circuit) -> (String, bool, String) {
    let r = generate_design_review_report(c, &SimulationConfig::default(), &resolve_design_rules_for_circuit(c));
    let cam = r.gates.iter().find(|g| g.category == "Fabrication").unwrap();
    (r.sign_off_status.clone(), cam.passed, format!("{} {}\n{}", cam.metric, cam.note, r.markdown_report))
}

#[test]
fn a_board_with_resolved_planes_can_be_signed_off() {
    let (status, cam, text) = sign_off(&board());
    assert!(cam, "{text}");
    assert_eq!(status, "READY_FOR_FAB", "{text}");
}

#[test]
fn shorted_or_open_copper_blocks_sign_off() {
    let mut shorted = board();
    let gnd = shorted.traces[0].points_mm[0];
    shorted.traces.push(TraceSegment {
        net_name: "GND".into(),
        layer: CopperLayer::Bottom,
        width_mm: 0.6,
        points_mm: vec![gnd, Vec2::new(gnd.x, gnd.y + 5.0)],
    });
    let (status, cam, text) = sign_off(&shorted);
    assert_eq!((status.as_str(), cam), ("BLOCKED", false));
    assert!(text.contains("Nets 'GND' and 'MID' touch"), "{text}");

    let mut open = board();
    open.traces.clear();
    let (status, cam, text) = sign_off(&open);
    assert_eq!((status.as_str(), cam), ("BLOCKED", false));
    assert!(text.contains("Net 'MID' is in 2 separate pieces"), "{text}");
}

/// The same board with a connector in the middle of each net's copper: planes for VCC and GND, a trace for MID.
fn connector_board(family: ConnectorFamily) -> Circuit {
    let mut c = board();
    c.connectors.push(ConnectorSpec {
        id: "J1".into(),
        label: "Header".into(),
        family,
        mpn: String::new(),
        position_mm: Vec2::new(0.0, 12.0),
        rotation_deg: 90.0,
        side: ConnectorSide::Top,
        pins: ["VCC", "GND"]
            .iter()
            .enumerate()
            .map(|(i, net)| ConnectorPinSpec { pin: i as u32 + 1, name: String::new(), net: net.to_string(), max_current_a: 1.0 })
            .collect(),
    });
    c
}

#[test]
fn a_connector_with_pads_and_holes_can_be_signed_off() {
    for family in [ConnectorFamily::JstXh, ConnectorFamily::PinHeader, ConnectorFamily::TerminalBlock] {
        let (status, cam, text) = sign_off(&connector_board(family));
        assert!(cam, "{text}");
        assert_eq!(status, "READY_FOR_FAB", "{text}");
    }
}

#[test]
fn a_connector_without_holes_or_a_wrong_hole_blocks_sign_off() {
    let (status, cam, text) = sign_off(&connector_board(ConnectorFamily::UsbC));
    assert_eq!((status.as_str(), cam), ("BLOCKED", false));
    assert!(text.contains("no pads or holes are exported"), "{text}");

    let mut c = board();
    c.board.mounting_holes.push(MountingHole {
        id: "MH1".into(), position_mm: Vec2::new(-24.0, -14.0), drill_mm: 3.2, pad_mm: 3.2, plated: true,
    });
    let (status, cam, text) = sign_off(&c);
    assert_eq!((status.as_str(), cam), ("BLOCKED", false));
    assert!(text.contains("no copper ring"), "{text}");
}

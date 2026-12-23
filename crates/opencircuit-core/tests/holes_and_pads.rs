//! Reads the drill, copper, mask, paste, IPC-2581 and KiCad files back and checks every hole and pad in them.
//!
//! Sizes and places are written out here as numbers, not taken from the exporter.

use opencircuit_core::*;
use std::collections::BTreeMap;

const BOARD: &str = r#"
opencircuit: v1
id: holes
name: "Every kind of hole"
board:
  width_mm: 90
  height_mm: 60
  layers: 4
  style: pcb
  mounting_holes:
    - { id: MH1, position_mm: {x: -40, y: -25}, drill_mm: 3.2, pad_mm: 6.2, plated: true }
    - { id: MH2, position_mm: {x: 40, y: -25}, drill_mm: 2.2, pad_mm: 4.4, plated: true }
    - { id: MH3, position_mm: {x: 40, y: 25}, drill_mm: 4.3, pad_mm: 8.0, plated: false }
components:
  R1: { type: resistor, value: 1k, footprint: axial_tht, position: [-10, 12], rotation: 90 }
  Q1: { type: mosfet_n, footprint: to220, position: [8, 12], rotation: 30 }
  R2: { type: resistor, value: 1k, footprint: smd1206, position: [22, 12] }
nets:
  VCC: [R1.1]
  G: [R1.2, Q1.G, R2.1]
  D: [Q1.D]
  GND: [Q1.S, R2.2]
connectors:
  - { id: J1, family: jst_xh, position_mm: {x: -30, y: -12}, pins: [ {pin: 1, net: VCC}, {pin: 2, net: G}, {pin: 3, net: GND} ] }
  - { id: J2, family: pin_header, position_mm: {x: -8, y: -12}, rotation_deg: 90, pins: [ {pin: 1, net: VCC}, {pin: 2, net: SPARE} ] }
  - { id: J3, family: terminal_block, side: bottom, position_mm: {x: 18, y: -12}, rotation_deg: 180, pins: [ {pin: 1, net: D}, {pin: 2, net: GND} ] }
testpoints:
  - { id: TP1, net: G, pos: {x: 0, y: 0}, diameter_mm: 1.5 }
  - { id: TP2, net: D, pos: {x: 6, y: 0}, diameter_mm: 1.2, side: bottom }
routing: { auto_route: false }
"#;

fn board() -> Circuit {
    let mut c = compile_yaml(BOARD).expect("board compiles").0;
    for (x, outer, drill) in [(-2.0, 0.6, 0.3), (0.0, 0.8, 0.4), (2.0, 1.2, 0.6), (4.0, 0.6, 0.3)] {
        c.vias.push(Via { net_name: "GND".into(), position_mm: Vec2::new(x, 22.0), outer_diameter_mm: outer, drill_diameter_mm: drill });
    }
    c
}

type Spot = (f64, f64, f64);

fn file(c: &Circuit, ext: &str) -> String {
    let name = format!("{}.{ext}", c.id);
    generate_cam_package(c).files.into_iter().find(|f| f.filename == name).map(|f| f.content).unwrap_or_default()
}

/// Holes as (x, y, diameter), y down like the board model.
fn holes(text: &str) -> Vec<Spot> {
    let (mut tools, mut tool, mut out) = (BTreeMap::new(), 0.0, Vec::new());
    for l in text.lines().filter(|l| !l.starts_with(';')) {
        if let Some((t, d)) = l.split_once('C').filter(|_| l.starts_with('T')) {
            tools.insert(t.to_string(), d.parse::<f64>().unwrap());
        } else if l.starts_with('T') && l != "T0" {
            tool = tools[l];
        } else if let Some((x, y)) = l.strip_prefix('X').and_then(|l| l.split_once('Y')) {
            out.push((x.parse().unwrap(), -y.parse::<f64>().unwrap(), tool));
        }
    }
    out
}

/// Flashed discs of a Gerber file as (x, y, diameter), y down like the board model.
fn flashes(text: &str) -> Vec<Spot> {
    let (mut apertures, mut size, mut out) = (BTreeMap::new(), 0.0, Vec::new());
    for l in text.lines() {
        if let Some((code, d)) = l.strip_prefix("%AD").and_then(|l| l.split_once("C,")) {
            apertures.insert(code.to_string(), d.trim_end_matches("*%").parse::<f64>().unwrap());
        } else if l.starts_with('D') {
            size = apertures[l.trim_end_matches('*')];
        } else if let Some((x, y)) = l.strip_prefix('X').and_then(|l| l.strip_suffix("D03*")).and_then(|l| l.split_once('Y')) {
            out.push((x.parse::<f64>().unwrap() / 1e4, -y.parse::<f64>().unwrap() / 1e4, size));
        }
    }
    out
}

fn same(a: &Spot, b: &Spot) -> bool {
    (a.0 - b.0).abs() < 0.002 && (a.1 - b.1).abs() < 0.002 && (a.2 - b.2).abs() < 0.006
}

/// The two lists hold the same spots, in any order.
fn assert_same(what: &str, found: &[Spot], wanted: &[Spot]) {
    let mut left = found.to_vec();
    let mut missing = Vec::new();
    for w in wanted {
        match left.iter().position(|f| same(f, w)) {
            Some(i) => drop(left.swap_remove(i)),
            None => missing.push(*w),
        }
    }
    assert!(missing.is_empty() && left.is_empty(), "{what}: missing {missing:?}, extra {left:?}");
}

fn lead_places(c: &Circuit, id: &str) -> Vec<(f64, f64)> {
    let k = c.components.iter().find(|k| k.id == id).unwrap();
    let (s, co) = k.rotation_deg.to_radians().sin_cos();
    k.pins
        .iter()
        .map(|p| p.local_position_mm)
        .map(|p| (k.position_mm.x + p.x * co - p.y * s, k.position_mm.y + p.x * s + p.y * co))
        .collect()
}

const VIAS: [(f64, f64, f64, f64); 4] = [(-2.0, 22.0, 0.3, 0.6), (0.0, 22.0, 0.4, 0.8), (2.0, 22.0, 0.6, 1.2), (4.0, 22.0, 0.3, 0.6)];
/// x, y, hole, pad. The row runs along Y at rotation 0, as in the 3D view.
const CONNECTOR_PINS: [(f64, f64, f64, f64); 7] = [
    (-30.0, -14.5, 0.95, 1.7),
    (-30.0, -12.0, 0.95, 1.7),
    (-30.0, -9.5, 0.95, 1.7),
    (-6.73, -12.0, 1.0, 1.7),
    (-9.27, -12.0, 1.0, 1.7),
    (18.0, -9.46, 1.3, 2.6),
    (18.0, -14.54, 1.3, 2.6),
];
const RINGS: [(f64, f64, f64, f64); 2] = [(-40.0, -25.0, 3.2, 6.2), (40.0, -25.0, 2.2, 4.4)];

/// Everything that goes through the board and is plated: x, y, hole, copper.
fn plated(c: &Circuit) -> Vec<(f64, f64, f64, f64)> {
    let mut all = [&VIAS[..], &CONNECTOR_PINS, &RINGS].concat();
    all.extend(lead_places(c, "R1").iter().map(|&(x, y)| (x, y, 0.9, 1.8)));
    all.extend(lead_places(c, "Q1").iter().map(|&(x, y)| (x, y, 1.1, 1.95)));
    all
}

#[test]
fn every_hole_is_drilled_once_at_its_own_size() {
    let c = board();
    let want: Vec<Spot> = plated(&c).iter().map(|&(x, y, d, _)| (x, y, d)).collect();
    assert_same("plated", &holes(&file(&c, "drl")), &want);
    assert_same("unplated", &holes(&file(&c, "npth.drl")), &[(40.0, 25.0, 4.3)]);
    assert_eq!(generate_cam_package(&c).total_drill_hits, want.len() + 1);

    // The same via listed twice is one hole.
    let mut twice = c.clone();
    twice.vias.push(twice.vias[0].clone());
    assert_same("plated", &holes(&file(&twice, "drl")), &want);
}

#[test]
fn a_board_without_mounting_holes_gets_four_unplated_corner_holes() {
    let mut c = board();
    c.board.mounting_holes.clear();
    let corners = [(-40.8, -25.8, 2.5), (40.8, -25.8, 2.5), (40.8, 25.8, 2.5), (-40.8, 25.8, 2.5)];
    assert_same("unplated", &holes(&file(&c, "npth.drl")), &corners);

    c.board.mounting_holes = vec![MountingHole { id: "M".into(), position_mm: Vec2::new(-40.0, 0.0), drill_mm: 3.2, pad_mm: 6.2, plated: true }];
    assert!(file(&c, "npth.drl").is_empty(), "no unplated file without unplated holes");
}

#[test]
fn copper_mask_and_paste_have_every_pad() {
    let c = board();
    let through: Vec<Spot> = plated(&c).iter().map(|&(x, y, _, pad)| (x, y, pad)).collect();
    let smd: Vec<Spot> = lead_places(&c, "R2").iter().map(|&(x, y)| (x, y, 1.55)).collect();
    let (tp1, tp2) = ((0.0, 0.0, 1.5), (6.0, 0.0, 1.2));
    let top = [&through[..], &smd, &[tp1]].concat();
    let bottom = [&through[..], &[tp2]].concat();
    assert_same("top copper", &flashes(&file(&c, "gtl")), &top);
    assert_same("inner 1", &flashes(&file(&c, "g1l")), &through);
    assert_same("inner 2", &flashes(&file(&c, "g2l")), &through);
    assert_same("bottom copper", &flashes(&file(&c, "gbl")), &bottom);

    // Mask: 0.1 mm wider than the pad, vias covered, unplated hole open.
    let open = |copper: &[Spot]| -> Vec<Spot> {
        let mut m: Vec<Spot> = copper
            .iter()
            .filter(|p| !VIAS.iter().any(|v| (v.0, v.1) == (p.0, p.1)))
            .map(|p| (p.0, p.1, p.2 + 0.1))
            .collect();
        m.push((40.0, 25.0, 4.4));
        m
    };
    assert_same("top mask", &flashes(&file(&c, "gts")), &open(&top));
    assert_same("bottom mask", &flashes(&file(&c, "gbs")), &open(&bottom));
    // Paste goes on surface-mount parts only.
    assert_same("paste", &flashes(&file(&c, "gtp")), &smd.iter().map(|p| (p.0, p.1, 1.55 * 0.92)).collect::<Vec<_>>());
}

#[test]
fn a_connector_without_a_known_pattern_is_left_out_everywhere_and_reported() {
    let clean = board();
    for (family, name) in [
        (ConnectorFamily::UsbC, "USB-C"),
        (ConnectorFamily::Xt60, "XT60"),
        (ConnectorFamily::MolexMicroFit, "Micro-Fit"),
        (ConnectorFamily::SmaRf, "SMA"),
        (ConnectorFamily::Custom, "Connector"),
    ] {
        let mut c = clean.clone();
        c.connectors[0].family = family;
        assert_eq!(holes(&file(&c, "drl")).len(), holes(&file(&clean, "drl")).len() - 3);
        assert_eq!(flashes(&file(&c, "gtl")).len(), flashes(&file(&clean, "gtl")).len() - 3);
        assert_eq!(export_kicad_pcb(&c).matches("(pad \"").count(), export_kicad_pcb(&clean).matches("(pad \"").count() - 3);
        let audit = audit_copper(&c);
        assert!(audit.blocks_fabrication());
        assert!(audit.findings.iter().any(|f| f.kind == CopperFindingKind::Unresolved && f.detail.contains("J1") && f.detail.contains(name)));
    }
    // Pin numbers that don't match their place in the row could put a net on the wrong pin.
    let mut c = clean.clone();
    c.connectors[0].pins[2].pin = 4;
    assert_eq!(audit_copper(&c).unresolved, audit_copper(&clean).unresolved + 1);
}

#[test]
fn the_drill_check_finds_a_wrong_missing_extra_moved_or_unplated_hole() {
    let c = board();
    let (drl, npth) = (file(&c, "drl"), file(&c, "npth.drl"));
    assert_eq!(check_drill_files(&c, &drl, Some(&npth)), Vec::<String>::new());

    let faults = |drl: &str, npth: Option<&str>| check_drill_files(&c, drl, npth).join("\n");
    // All vias at one size, as the files used to have it.
    let one_size = drl.replace("C0.400", "C0.300").replace("C0.600", "C0.300");
    let said = faults(&one_size, Some(&npth));
    assert!(said.contains("Via 2") && said.contains("Via 3") && !said.contains("Via 1"), "{said}");
    assert!(said.contains("needs a 0.600 mm plated hole, but the drill files have a 0.300 mm plated one there"), "{said}");

    let said = faults(&drl.replace("X-30.000Y14.500\n", ""), Some(&npth));
    assert!(said.contains("J1.1") && said.contains("none there"), "{said}");
    let said = faults(&drl.replace("X-30.000Y14.500\n", "X-30.000Y14.500\nX5.000Y5.000\n"), Some(&npth));
    assert!(said.contains("at (5.000, -5.000) that the design doesn't ask for"), "{said}");
    assert_eq!(check_drill_files(&c, &drl.replace("X-30.000Y14.500", "X-30.100Y14.500"), Some(&npth)).len(), 2, "one missing, one extra");
    assert!(faults(&drl, None).contains("Mounting hole MH3"));
    assert!(faults(&drl.replace("X40.000Y25.000", "X40.000Y25.000\nX40.000Y-25.000"), None).contains("needs a 4.300 mm unplated hole"));
    assert!(faults("M48\nrubbish\n", Some(&npth)).contains("can't be read: rubbish"));
}

#[test]
fn holes_that_can_not_be_made_block_fabrication() {
    let faults = |c: &Circuit| audit_copper(c).findings.into_iter().filter(|f| f.kind == CopperFindingKind::HoleFault).map(|f| f.detail).collect::<Vec<_>>();
    let mut c = board();
    assert!(faults(&c).is_empty(), "{:?}", faults(&c));

    c.board.mounting_holes[0].pad_mm = 3.2;
    assert_eq!(faults(&c), ["The plated hole of MH1 is 3.20 mm wide and has no copper ring around it."]);
    assert!(audit_copper(&c).blocks_fabrication());

    let mut c = board();
    let at = c.vias[0].position_mm;
    c.vias.push(Via { net_name: "GND".into(), position_mm: at.add(Vec2::new(0.2, 0.0)), outer_diameter_mm: 0.6, drill_diameter_mm: 0.3 });
    assert_eq!(faults(&c), ["The holes of via 1 and via 5 cut into each other."]);

    // The ring of a plated mounting hole is copper like any other.
    let mut c = board();
    c.traces.push(TraceSegment { net_name: "VCC".into(), layer: CopperLayer::Bottom, width_mm: 0.4, points_mm: vec![Vec2::new(-37.5, -25.0), Vec2::new(-32.0, -25.0)] });
    assert!(audit_copper(&c).findings.iter().any(|f| f.kind == CopperFindingKind::Short && f.detail.contains("MH1")));
}

/// Pads of a `.kicad_pcb`, placed the way KiCad does it: a positive angle turns anticlockwise on screen.
fn kicad_pads(text: &str) -> Vec<(f64, f64, f64, Option<f64>, String)> {
    let numbers = |l: &str, tag: &str| -> Vec<f64> {
        l.split_once(tag).map_or(Vec::new(), |(_, r)| r.split(')').next().unwrap().split_whitespace().filter_map(|n| n.parse().ok()).collect())
    };
    let (mut at, mut out) = (Vec::new(), Vec::new());
    for l in text.lines() {
        if l.starts_with("  (footprint") {
            at = numbers(l, "(at ");
        } else if l.starts_with("    (at ") {
            at = numbers(l, "(at ");
        } else if l.starts_with("    (pad ") {
            let (s, c) = at.get(2).copied().unwrap_or(0.0).to_radians().sin_cos();
            let p = numbers(l, "(at ");
            let net = l.rsplit_once("(net ").map_or("", |(_, r)| r.split('"').nth(1).unwrap());
            out.push((
                at[0] - 150.0 + p[0] * c + p[1] * s,
                at[1] - 100.0 - p[0] * s + p[1] * c,
                numbers(l, "(size ")[0],
                numbers(l, "(drill ").first().copied(),
                net.to_string(),
            ));
        }
    }
    out
}

#[test]
fn kicad_gets_the_same_pads_and_holes() {
    let c = board();
    let text = export_kicad_pcb(&c);
    let pads = kicad_pads(&text);
    let mut want: Vec<Spot> = plated(&c)[VIAS.len()..].iter().map(|p| (p.0, p.1, p.3)).collect();
    want.extend(lead_places(&c, "R2").iter().map(|&(x, y)| (x, y, 1.55)));
    want.extend([(0.0, 0.0, 1.5), (6.0, 0.0, 1.2), (40.0, 25.0, 4.3)]);
    assert_same("KiCad pads", &pads.iter().map(|p| (p.0, p.1, p.2)).collect::<Vec<_>>(), &want);
    let mut drills: Vec<Spot> = plated(&c)[VIAS.len()..].iter().map(|p| (p.0, p.1, p.2)).collect();
    drills.push((40.0, 25.0, 4.3));
    assert_same("KiCad holes", &pads.iter().filter_map(|p| Some((p.0, p.1, p.3?))).collect::<Vec<_>>(), &drills);
    // A net that only a connector uses still reaches KiCad.
    assert!(pads.iter().any(|p| p.4 == "SPARE" && (p.0 + 9.27).abs() < 0.01));

    let back = import_kicad_pcb(&text).unwrap();
    assert_eq!(back.board.mounting_holes, c.board.mounting_holes);
    assert_eq!(back.board.testpoints.iter().map(|t| (t.net.as_str(), t.side)).collect::<Vec<_>>(), [("G", TestpointSide::Top), ("D", TestpointSide::Bottom)]);
    for (a, b) in c.components.iter().zip(&back.components) {
        assert_eq!((&a.id, a.position_mm, a.rotation_deg), (&b.id, b.position_mm, b.rotation_deg));
    }
}

#[test]
fn the_assembly_drawing_puts_connector_pins_where_the_holes_are() {
    let c = board();
    let svg = export_assembly_drawing_svg(&c);
    let j1 = svg.split("<g id=\"connectors\">").nth(1).unwrap().split("</g>").next().unwrap();
    assert_eq!(j1.matches("<circle cx=\"0\" cy=").count(), 3, "J1's row runs along Y: {j1}");
}

#[test]
fn ipc2581_lists_every_hole_with_its_plating() {
    let c = board();
    let xml = export_ipc2581_xml(&c);
    let layer = |name: &str| -> Vec<Spot> {
        let part = xml.split(&format!("<LayerFeature layerRef=\"{name}\">")).nth(1).unwrap().split("</LayerFeature>").next().unwrap();
        let value = |l: &str, k: &str| l.split_once(&format!(" {k}=\"")).unwrap().1.split('"').next().unwrap().parse::<f64>().unwrap();
        part.lines().filter(|l| l.contains("<Hole ")).map(|l| (value(l, "x"), -value(l, "y"), value(l, "diameter"))).collect()
    };
    assert_same("IPC plated", &layer("DRILL_PLATED"), &plated(&c).iter().map(|p| (p.0, p.1, p.2)).collect::<Vec<_>>());
    assert_same("IPC unplated", &layer("DRILL_NONPLATED"), &[(40.0, 25.0, 4.3)]);
    assert!(!layer("DRILL_NONPLATED").is_empty() && xml.contains("platingStatus=\"NONPLATED\""));
}

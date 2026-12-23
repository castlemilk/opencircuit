//! Reads the drill, copper, mask, paste, IPC-2581 and KiCad files back and checks every hole and pad in them.
//!
//! Sizes and places are written out here as numbers, not taken from the exporter.

mod support;

use opencircuit_core::*;
use std::collections::BTreeMap;
use support::lands;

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
  U1: { type: op_amp, position: [-24, 8], rotation: 30 }
  U2: { type: logic_nand, position: [32, 0], rotation: 90 }
  Q2: { type: bjt_npn, position: [30, 14], rotation: 45 }
  SW1: { type: switch, position: [-34, 12], rotation: 90 }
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

/// Copper of one pad: everything within a radius of a filled core, which has one, two or four corners.
type Shape = (Vec<(f64, f64)>, f64);

/// Flashes of a Gerber file, y down like the board model.
fn flashes(text: &str) -> Vec<Shape> {
    let (mut apertures, mut now, mut out) = (BTreeMap::new(), (vec![(0.0, 0.0)], 0.0), Vec::new());
    for l in text.lines() {
        if let Some(def) = l.strip_prefix("%ADD") {
            let (name, values) = def.trim_end_matches("*%").split_once(',').unwrap();
            let code: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
            let v: Vec<f64> = values.split('X').map(|v| v.parse().unwrap()).collect();
            let shape: Shape = match &name[code.len()..] {
                "C" => (vec![(0.0, 0.0)], v[0] * 0.5),
                "Oval" | "RoundRect" => (v[1..].chunks(2).map(|p| (p[0], -p[1])).collect(), v[0]),
                other => panic!("aperture {other}"),
            };
            apertures.insert(code, shape);
        } else if l.starts_with('D') {
            now = apertures[l[1..].trim_end_matches('*')].clone();
        } else if let Some((x, y)) = l.strip_prefix('X').and_then(|l| l.strip_suffix("D03*")).and_then(|l| l.split_once('Y')) {
            let (x, y) = (x.parse::<f64>().unwrap() / 1e4, -y.parse::<f64>().unwrap() / 1e4);
            out.push((now.0.iter().map(|p| (p.0 + x, p.1 + y)).collect(), now.1));
        }
    }
    out
}

fn disc(x: f64, y: f64, diameter: f64) -> Shape {
    (vec![(x, y)], diameter * 0.5)
}

fn wider(s: &Shape, by: f64) -> Shape {
    (s.0.clone(), s.1 + by)
}

fn assert_same_copper(what: &str, found: &[Shape], wanted: &[Shape]) {
    let near = |a: &(f64, f64), b: &(f64, f64)| (a.0 - b.0).abs() < 0.002 && (a.1 - b.1).abs() < 0.002;
    let same = |a: &Shape, b: &Shape| (a.1 - b.1).abs() < 0.003 && a.0.len() == b.0.len() && a.0.iter().all(|p| b.0.iter().any(|q| near(p, q)));
    let mut left = found.to_vec();
    let mut missing = Vec::new();
    for w in wanted {
        match left.iter().position(|f| same(f, w)) {
            Some(i) => drop(left.swap_remove(i)),
            None => missing.push(w.clone()),
        }
    }
    assert!(missing.is_empty() && left.is_empty(), "{what}: missing {missing:?}, extra {left:?}");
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

fn part<'a>(c: &'a Circuit, id: &str) -> &'a Component {
    c.components.iter().find(|k| k.id == id).unwrap()
}

/// Pads of some parts, in the order they are listed.
fn part_pads(c: &Circuit, ids: &[&str]) -> Vec<Shape> {
    ids.iter().flat_map(|id| lands::pads(part(c, id)).into_iter().map(|p| lands::core(part(c, id), &p))).collect()
}

/// Leads of some parts: x, y, hole.
fn leads(c: &Circuit, ids: &[&str]) -> Vec<Spot> {
    ids.iter()
        .flat_map(|id| lands::pads(part(c, id)).into_iter().filter_map(|p| Some((lands::on_board(part(c, id), p.x, p.y), p.drill?))))
        .map(|(at, d)| (at.x, at.y, d))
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

const THROUGH_PARTS: [&str; 3] = ["R1", "Q1", "SW1"];
const SURFACE_PARTS: [&str; 4] = ["R2", "U1", "U2", "Q2"];

/// Every plated hole: x, y, diameter.
fn plated(c: &Circuit) -> Vec<Spot> {
    let mut all: Vec<Spot> = [&VIAS[..], &CONNECTOR_PINS, &RINGS].concat().iter().map(|&(x, y, d, _)| (x, y, d)).collect();
    all.extend(leads(c, &THROUGH_PARTS));
    all
}

/// Copper of everything that goes through the board, vias first.
fn through(c: &Circuit) -> Vec<Shape> {
    let mut all: Vec<Shape> = [&VIAS[..], &CONNECTOR_PINS, &RINGS].concat().iter().map(|&(x, y, _, pad)| disc(x, y, pad)).collect();
    all.extend(part_pads(c, &THROUGH_PARTS));
    all
}

#[test]
fn every_hole_is_drilled_once_at_its_own_size() {
    let c = board();
    let want = plated(&c);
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
    let (through, smd) = (through(&c), part_pads(&c, &SURFACE_PARTS));
    let (tp1, tp2) = (disc(0.0, 0.0, 1.5), disc(6.0, 0.0, 1.2));
    let top = [&through[..], &smd, &[tp1]].concat();
    let bottom = [&through[..], &[tp2]].concat();
    assert_same_copper("top copper", &flashes(&file(&c, "gtl")), &top);
    assert_same_copper("inner 1", &flashes(&file(&c, "g1l")), &through);
    assert_same_copper("inner 2", &flashes(&file(&c, "g2l")), &through);
    assert_same_copper("bottom copper", &flashes(&file(&c, "gbl")), &bottom);

    // Mask: 0.05 mm wider than the pad on each side, vias covered, unplated hole open.
    let open = |copper: &[Shape]| -> Vec<Shape> {
        let mut m: Vec<Shape> = copper[VIAS.len()..].iter().map(|p| wider(p, 0.05)).collect();
        m.push(disc(40.0, 25.0, 4.4));
        m
    };
    assert_same_copper("top mask", &flashes(&file(&c, "gts")), &open(&top));
    assert_same_copper("bottom mask", &flashes(&file(&c, "gbs")), &open(&bottom));
    // Paste goes on surface-mount parts only.
    assert_same_copper("paste", &flashes(&file(&c, "gtp")), &smd);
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

struct KicadPad {
    shape: Shape,
    drill: Option<f64>,
    net: String,
}

/// Pads of a `.kicad_pcb`, placed the way KiCad does it: a positive angle turns anticlockwise on screen, and a pad's
/// own angle already includes its footprint's.
fn kicad_pads(text: &str) -> Vec<KicadPad> {
    let numbers = |l: &str, tag: &str| -> Vec<f64> {
        l.split_once(tag).map_or(Vec::new(), |(_, r)| r.split(')').next().unwrap().split_whitespace().filter_map(|n| n.parse().ok()).collect())
    };
    let (mut at, mut out) = (Vec::new(), Vec::new());
    for l in text.lines() {
        if l.starts_with("  (footprint") || l.starts_with("    (at ") {
            at = numbers(l, "(at ");
        } else if l.starts_with("    (pad ") {
            let turn = |deg: f64, x: f64, y: f64| {
                let (s, c) = deg.to_radians().sin_cos();
                (x * c + y * s, -x * s + y * c)
            };
            let (p, size) = (numbers(l, "(at "), numbers(l, "(size "));
            let middle = turn(at.get(2).copied().unwrap_or(0.0), p[0], p[1]);
            let narrow = size[0].min(size[1]);
            let corner = match l.split_whitespace().nth(3).unwrap() {
                "circle" | "oval" => narrow * 0.5,
                "roundrect" => narrow * numbers(l, "(roundrect_rratio ")[0],
                other => panic!("pad shape {other}"),
            };
            let mut core: Vec<(f64, f64)> = Vec::new();
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let q = turn(p.get(2).copied().unwrap_or(0.0), sx * (size[0] * 0.5 - corner), sy * (size[1] * 0.5 - corner));
                let q = (at[0] - 150.0 + middle.0 + q.0, at[1] - 100.0 + middle.1 + q.1);
                if !core.iter().any(|r| (r.0 - q.0).hypot(r.1 - q.1) < 1e-4) {
                    core.push(q);
                }
            }
            out.push(KicadPad {
                shape: (core, corner),
                drill: numbers(l, "(drill ").first().copied(),
                net: l.rsplit_once("(net ").map_or("", |(_, r)| r.split('"').nth(1).unwrap()).to_string(),
            });
        }
    }
    out
}

#[test]
fn kicad_gets_the_same_pads_and_holes() {
    let c = board();
    let text = export_kicad_pcb(&c);
    let pads = kicad_pads(&text);
    let mut want = through(&c)[VIAS.len()..].to_vec();
    want.extend(part_pads(&c, &SURFACE_PARTS));
    want.extend([disc(0.0, 0.0, 1.5), disc(6.0, 0.0, 1.2), disc(40.0, 25.0, 4.3)]);
    assert_same_copper("KiCad pads", &pads.iter().map(|p| p.shape.clone()).collect::<Vec<_>>(), &want);
    let mut drills = plated(&c)[VIAS.len()..].to_vec();
    drills.push((40.0, 25.0, 4.3));
    let middle = |s: &Shape| (s.0.iter().map(|p| p.0).sum::<f64>() / s.0.len() as f64, s.0.iter().map(|p| p.1).sum::<f64>() / s.0.len() as f64);
    let found: Vec<Spot> = pads.iter().filter_map(|p| Some((middle(&p.shape).0, middle(&p.shape).1, p.drill?))).collect();
    assert_same("KiCad holes", &found, &drills);
    // A net that only a connector uses still reaches KiCad.
    assert!(pads.iter().any(|p| p.net == "SPARE" && (p.shape.0[0].0 + 9.27).abs() < 0.01));

    let back = import_kicad_pcb(&text).unwrap();
    assert_eq!(back.board.mounting_holes, c.board.mounting_holes);
    assert_eq!(back.board.testpoints.iter().map(|t| (t.net.as_str(), t.side)).collect::<Vec<_>>(), [("G", TestpointSide::Top), ("D", TestpointSide::Bottom)]);
    for (a, b) in c.components.iter().zip(&back.components) {
        assert!(a.id == b.id && a.position_mm.dist(b.position_mm) < 0.001 && (a.rotation_deg - b.rotation_deg).abs() < 0.001, "{a:?} {b:?}");
        assert_eq!(a.pins.iter().map(|p| (&p.name, &p.net_name)).collect::<Vec<_>>(), b.pins.iter().map(|p| (&p.name, &p.net_name)).collect::<Vec<_>>());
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
    assert_same("IPC plated", &layer("DRILL_PLATED"), &plated(&c));
    assert_same("IPC unplated", &layer("DRILL_NONPLATED"), &[(40.0, 25.0, 4.3)]);
    assert!(!layer("DRILL_NONPLATED").is_empty() && xml.contains("platingStatus=\"NONPLATED\""));
}

fn one_part(body: &str) -> Circuit {
    let yaml = format!("opencircuit: v1\nid: one\nname: One\nboard: {{ width_mm: 60, height_mm: 40, layers: 2 }}\ncomponents:\n  P: {{ {body}, position: [3, -2], rotation: 30 }}\nrouting: {{ auto_route: false }}\n");
    compile_yaml(&yaml).unwrap().0
}

/// Why the part's pads can't be trusted, or an empty string.
fn pad_fault_of(c: &Circuit) -> String {
    let all = audit_copper(c).findings;
    all.into_iter().filter(|f| f.kind == CopperFindingKind::Unresolved && !f.detail.contains("gets no power")).map(|f| f.detail).collect()
}

#[test]
fn every_package_has_the_pads_of_its_real_footprint() {
    for body in [
        "type: resistor, footprint: smd0603",
        "type: resistor, footprint: smd1206",
        "type: resistor, footprint: axial_tht",
        "type: capacitor, footprint: smd0603",
        "type: capacitor, footprint: electrolytic_radial",
        "type: inductor, footprint: inductor_shielded",
        "type: diode, footprint: smd1206",
        "type: led, footprint: led_smd",
        "type: led, footprint: led5mm",
        "type: mosfet_n, footprint: to220",
        "type: mosfet_p, footprint: sot23",
        "type: bjt_npn, footprint: sot23",
        "type: op_amp, footprint: soic8",
        "type: logic_xor, footprint: soic8",
        "type: logic_and, footprint: dip8",
        "type: switch, footprint: terminal2_p",
        "type: voltage_source, footprint: terminal2_p",
    ] {
        let c = one_part(body);
        let p = &c.components[0];
        assert_eq!(pad_fault_of(&c), "", "{body}");
        assert_same_copper(body, &flashes(&file(&c, "gtl")), &part_pads(&c, &["P"]));
        // Each pin sits on its own pad, which is what the router and the 3D view go by.
        for pad in lands::pads(p).iter().filter(|l| !l.pin.is_empty()) {
            let pin = p.pins.iter().find(|q| q.name == pad.pin).unwrap().local_position_mm;
            let on = |l: &lands::Pad| (l.x - pin.x).hypot(l.y - pin.y) < 0.001;
            assert!(lands::pads(p).iter().any(|l| l.pin == pad.pin && on(l)), "{body} pin {} is at {pin:?}", pad.pin);
        }
    }
}

#[test]
fn a_part_whose_pads_are_not_known_blocks_fabrication_until_they_are_given() {
    for (body, why) in [
        ("part_id: tps63020", "no pad sizes for its 3 × 4 mm VSON-14 package could be confirmed"),
        ("part_id: usb4105_5v", "its shell tabs go in slots"),
        ("type: clock, footprint: soic8", "which SOIC-8 pad each pin of OSC-PWM-5V is, is not known"),
        ("type: op_amp, part_number: MAX4238", "which SOIC-8 pad each pin of MAX4238 is, is not known"),
        // One gate in a five-pin package, not four in a SOIC-14.
        ("type: logic_and, part_number: SN74LVC1G08", "which SOIC-14 pad"),
        ("type: mosfet_n, footprint: qfp32", "which LQFP-32 pad"),
        ("type: resistor, metadata: { package: '2010' }", "it comes in 2010"),
        ("type: clock, footprint: soic8, metadata: { pinout: '+=9, -=4' }", "pad 9, which SOIC-8 doesn't have"),
        ("type: clock, footprint: soic8, metadata: { pinout: '+=3' }", "no pad is given for its pin -"),
    ] {
        let c = one_part(body);
        assert!(pad_fault_of(&c).contains(why), "{body}: {}", pad_fault_of(&c));
        assert!(audit_copper(&c).blocks_fabrication());
    }

    // Saying which pad is which settles it, and moves the pins there.
    let c = one_part("type: clock, footprint: soic8, metadata: { pinout: '+=3, -=4' }");
    assert_eq!(pad_fault_of(&c), "");
    assert_eq!(c.components[0].pins[0].local_position_mm, Vec2::new(-2.475, 0.635));
    // A single op-amp in the same package has its output on 6 and its supply on 7.
    let c = one_part("type: op_amp, part_number: TL071CDR");
    let at = |pin: &str| c.components[0].pins.iter().find(|p| p.name == pin).unwrap().local_position_mm;
    assert_eq!((pad_fault_of(&c).as_str(), at("OUT"), at("V+")), ("", Vec2::new(2.475, 0.635), Vec2::new(2.475, -0.635)));

    // A pin that has been moved off its pad is caught, and put back when the nets are rebuilt.
    let mut c = one_part("type: resistor, footprint: smd0603");
    c.components[0].pins[1].local_position_mm = Vec2::new(1.2, 0.0);
    assert!(pad_fault_of(&c).contains("Pin 2 of P (RC1206FR-07) is 0.38 mm off its 0603 pad"), "{}", pad_fault_of(&c));
    c.rebuild_nets_from_pins();
    assert_eq!(pad_fault_of(&c), "");
}

#[test]
fn a_chip_without_power_blocks_fabrication() {
    let c = one_part("type: logic_nand");
    let said: Vec<String> = audit_copper(&c).findings.into_iter().map(|f| f.detail).collect();
    assert!(said.iter().any(|d| d == "P gets no power: its supply pin VCC is on net 'VCC', which nothing else feeds."), "{said:?}");
    assert!(audit_copper(&c).blocks_fabrication());
    // A gate saved before gates had supply pins gets them back.
    let mut c = one_part("type: logic_nand");
    c.components[0].pins.truncate(3);
    c.rebuild_nets_from_pins();
    assert_eq!(c.components[0].pins.iter().map(|p| p.net_name.as_str()).collect::<Vec<_>>(), ["", "", "", "VCC", "GND"]);
}

#[test]
fn the_placement_file_counts_angles_from_the_kicad_footprint() {
    // The angle a KiCad 7 board gives each of these parts when its pads are where OpenCircuit draws them: anticlockwise,
    // with the cathode of a diode and pin 1 of a SOT-23 on the left at 0.
    for (body, angle, package) in [
        ("type: resistor, footprint: smd0603", 330.0, "0603"),
        ("type: led, footprint: led_smd", 150.0, "PLCC-2"),
        ("type: bjt_npn", 60.0, "SOT-23"),
        ("type: logic_or", 330.0, "SOIC-14"),
        ("type: voltage_source", 240.0, "terminal block 5.08 mm"),
    ] {
        let c = one_part(body);
        let csv = file(&c, "cpl.csv");
        assert!(csv.lines().nth(1).unwrap().ends_with(&format!(",{package},3.000,2.000,{angle:.1},Top")), "{body}: {csv}");
        assert!(export_ipc2581_xml(&c).contains(&format!("<Xform rotation=\"{angle:.1}\"/>")), "{body}");
        assert!(export_kicad_pcb(&c).contains(&format!("(at 153.000 98.000 {angle:.1})")), "{body}");
    }
}

#[test]
fn a_kicad_part_with_other_pads_keeps_them() {
    // The same resistor on the longer pads KiCad offers for hand soldering, and a capacitor with leads 5 mm apart.
    let text = r#"(kicad_pcb (version 20240108) (generator "pcbnew")
  (net 0 "") (net 1 "A") (net 2 "B")
  (gr_rect (start 100 70) (end 180 120) (layer "Edge.Cuts") (width 0.15))
  (footprint "Resistor_SMD:R_0603_1608Metric_Pad0.98x0.95mm_HandSolder" (layer "F.Cu") (at 138 84 90)
    (property "Reference" "R1") (property "Value" "220R")
    (pad "1" smd roundrect (at -0.9125 0 90) (size 0.975 0.95) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25) (net 1 "A"))
    (pad "2" smd roundrect (at 0.9125 0 90) (size 0.975 0.95) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25) (net 2 "B")))
  (footprint "Capacitor_THT:CP_Radial_D10.0mm_P5.00mm" (layer "F.Cu") (at 120 100)
    (property "Reference" "C1") (property "Value" "470uF")
    (pad "1" thru_hole rect (at 0 0) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask") (net 1 "A"))
    (pad "2" thru_hole circle (at 5 0) (size 2 2) (drill 1) (layers "*.Cu" "*.Mask") (net 2 "B")))
)"#;
    let c = import_kicad_pcb(text).unwrap();
    assert_eq!(pad_fault_of(&c), "");
    let pads: Vec<BoardPad> = board_pads(&c);
    let found: Vec<(&str, &str, f64, f64)> = pads.iter().map(|p| (p.label.as_str(), p.net.as_str(), p.position_mm.x, p.position_mm.y)).collect();
    // Board middle is (140, 95). Turned 90 degrees anticlockwise, pad 1 of the resistor is at the bottom.
    let want = [("R1.1", "A", -2.0, -10.0875), ("R1.2", "B", -2.0, -11.9125), ("C1.+", "A", -20.0, 5.0), ("C1.-", "B", -15.0, 5.0)];
    for (f, w) in found.iter().zip(&want) {
        assert!((f.0, f.1) == (w.0, w.1) && (f.2 - w.2).abs() < 0.001 && (f.3 - w.3).abs() < 0.001, "{found:?}");
    }
    assert_same("leads", &holes(&file(&c, "drl")), &[(-20.0, 5.0, 1.0), (-15.0, 5.0, 1.0)]);
    // And they go back to KiCad the same.
    let again = import_kicad_pcb(&export_kicad_pcb(&c)).unwrap();
    let spots = |c: &Circuit| flashes(&file(c, "gtl"));
    assert_same_copper("after a round trip", &spots(&again), &spots(&c));
}

/// The design rules measure from the edge of the real pad: a 1206 pad is 1.125 mm wide and 1.75 mm long, a
/// 0603 pad 0.8 mm by 0.95 mm.
#[test]
fn trace_and_mask_rules_measure_from_the_real_pad() {
    let hits = |footprint: &str, y: f64, code: &str| {
        let mut c = compile_yaml(&format!(
            "opencircuit: v1\nid: gap\nname: Gap\nboard: {{ width_mm: 40, height_mm: 30, style: pcb }}\ncomponents:\n  \
             R1: {{ type: resistor, value: 1k, footprint: {footprint}, position: [0, 0] }}\n  \
             R2: {{ type: resistor, value: 1k, footprint: {footprint}, position: [0, 1.15] }}\n\
             nets:\n  A: [R1.1]\n  B: [R1.2]\n  C: [R2.1]\n  D: [R2.2]\nrouting: {{ auto_route: false }}\n"
        ))
        .expect("board compiles")
        .0;
        c.traces = vec![TraceSegment {
            net_name: "X".into(),
            points_mm: vec![Vec2::new(-10.0, y), Vec2::new(10.0, y)],
            width_mm: 0.25,
            layer: CopperLayer::Top,
        }];
        run_drc_erc(&c, None).violations.iter().filter(|v| v.code == code).count()
    };
    // Half of 0.95 mm, 0.2 mm of space and half the trace come to 0.8 mm.
    let rule = DesignRules::default().min_clearance_mm;
    let clear = 0.475 + rule + 0.125;
    assert_eq!(hits("smd0603", -(clear + 0.01), "DRC-106"), 0, "far enough from a 0603 pad");
    assert_eq!(hits("smd0603", -(clear - 0.02), "DRC-106"), 1, "too close to a 0603 pad");
    assert_eq!(hits("smd1206", -(clear + 0.01), "DRC-106"), 1, "touching a longer 1206 pad");
    // The pads of two 0603 parts 1.15 mm apart leave 0.2 mm; those of two 1206 parts overlap.
    assert_eq!(hits("smd0603", 9.0, "DFM-202"), 0);
    assert!(hits("smd1206", 9.0, "DFM-202") > 0);
}

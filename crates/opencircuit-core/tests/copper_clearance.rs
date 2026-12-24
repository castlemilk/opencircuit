//! Reads the exported Gerber files back and checks the copper by net.
//!
//! The reader below knows nothing about how pours are made. It replays the file (dark and clear regions,
//! strokes, flashes), so a pour that touches another net fails here whatever the source model claims.

use opencircuit_core::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

// ---------------------------------------------------------------- a small, independent RS-274X reader

enum Drawn {
    Region { dark: bool, ring: Vec<(f64, f64)>, lo: (f64, f64), hi: (f64, f64) },
    Stroke { a: (f64, f64), b: (f64, f64), r: f64 },
}

struct Gerber(Vec<Drawn>);

fn seg_dist(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

fn in_ring(p: (f64, f64), ring: &[(f64, f64)]) -> bool {
    let mut inside = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
    }
    inside
}

impl Gerber {
    fn read(src: &str) -> Self {
        assert!(src.contains("%FSLAX34Y34*%") && src.contains("%MOMM*%") && src.trim_end().ends_with("M02*"));
        let (mut out, mut ap, mut cur) = (Vec::new(), HashMap::new(), (0.0, 0.0));
        let (mut dark, mut region, mut ring, mut r) = (true, false, Vec::new(), 0.0);
        for line in src.lines() {
            if line.starts_with("G04") || line.starts_with("%FS") || line.starts_with("%MO") {
                continue;
            } else if let Some(def) = line.strip_prefix("%ADD") {
                let (code, d) = def.trim_end_matches("*%").split_once("C,").expect("round aperture");
                ap.insert(code.to_string(), d.parse::<f64>().unwrap() * 0.5);
            } else if let Some(p) = line.strip_prefix("%LP") {
                dark = p.starts_with('D');
            } else if line == "G36*" {
                region = true;
                ring = Vec::new();
            } else if line == "G37*" {
                assert_eq!(ring.first(), ring.last(), "regions must be closed");
                let (lo, hi) = ring.iter().fold(((f64::MAX, f64::MAX), (f64::MIN, f64::MIN)), |(l, h): ((f64, f64), (f64, f64)), p: &(f64, f64)| {
                    ((l.0.min(p.0), l.1.min(p.1)), (h.0.max(p.0), h.1.max(p.1)))
                });
                out.push(Drawn::Region { dark, ring: std::mem::take(&mut ring), lo, hi });
                region = false;
            } else if let Some(code) = line.strip_prefix('D') {
                r = ap[code.trim_end_matches('*')];
            } else if let Some(xy) = line.strip_prefix('X') {
                let (x, rest) = xy.split_once('Y').unwrap();
                let (y, op) = rest.trim_end_matches('*').split_once('D').unwrap();
                // Files are written with Y up; the board model has Y down.
                let to = (x.parse::<f64>().unwrap() / 1e4, -y.parse::<f64>().unwrap() / 1e4);
                match (region, op) {
                    (true, _) => ring.push(to),
                    (false, "01") => out.push(Drawn::Stroke { a: cur, b: to, r }),
                    (false, "03") => out.push(Drawn::Stroke { a: to, b: to, r }),
                    _ => {}
                }
                cur = to;
            } else {
                assert!(line == "G01*" || line == "M02*", "unexpected Gerber line {line}");
            }
        }
        Self(out)
    }

    fn copper_at(&self, p: (f64, f64), regions_only: bool) -> bool {
        let mut on = false;
        for d in &self.0 {
            match d {
                Drawn::Region { dark, ring, lo, hi }
                    if p.0 >= lo.0 && p.0 <= hi.0 && p.1 >= lo.1 && p.1 <= hi.1 && in_ring(p, ring) =>
                {
                    on = *dark
                }
                Drawn::Stroke { a, b, r } if !regions_only && seg_dist(p, *a, *b) <= *r => on = true,
                _ => {}
            }
        }
        on
    }

    /// Paints the file onto a raster and numbers each connected piece of copper.
    fn pieces(&self, w: f64, h: f64) -> Raster {
        const S: f64 = 0.05;
        let (nx, ny) = ((w / S) as usize, (h / S) as usize);
        let at = |i: usize, j: usize| ((i as f64 + 0.5) * S - w * 0.5, (j as f64 + 0.5) * S - h * 0.5);
        let mut on = vec![false; nx * ny];
        for d in &self.0 {
            let pts: Vec<(f64, f64)> = match d {
                Drawn::Region { ring, .. } => ring.clone(),
                Drawn::Stroke { a, b, r } => vec![(a.0 - r, a.1 - r), (a.0 + r, a.1 + r), (b.0 - r, b.1 - r), (b.0 + r, b.1 + r)],
            };
            let lim = |v: f64, half: f64, n: usize| (((v + half) / S).max(0.0) as usize).min(n);
            let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
            let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            for j in lim(y0, h * 0.5, ny)..lim(y1 + S, h * 0.5, ny) {
                for i in lim(x0, w * 0.5, nx)..lim(x1 + S, w * 0.5, nx) {
                    match d {
                        Drawn::Region { dark, ring, .. } => {
                            if in_ring(at(i, j), ring) {
                                on[j * nx + i] = *dark;
                            }
                        }
                        Drawn::Stroke { a, b, r } => {
                            if seg_dist(at(i, j), *a, *b) <= *r {
                                on[j * nx + i] = true;
                            }
                        }
                    }
                }
            }
        }
        let mut id = vec![0u32; nx * ny];
        let mut count = 0;
        for s in 0..nx * ny {
            if !on[s] || id[s] != 0 {
                continue;
            }
            count += 1;
            id[s] = count;
            let mut stack = vec![s];
            while let Some(c) = stack.pop() {
                let (i, j) = (c % nx, c / nx);
                let mut go = |n: usize| {
                    if on[n] && id[n] == 0 {
                        id[n] = count;
                        stack.push(n);
                    }
                };
                if i > 0 { go(c - 1) }
                if i + 1 < nx { go(c + 1) }
                if j > 0 { go(c - nx) }
                if j + 1 < ny { go(c + nx) }
            }
        }
        Raster { id, nx, s: S, w, h }
    }
}

struct Raster {
    id: Vec<u32>,
    nx: usize,
    s: f64,
    w: f64,
    h: f64,
}

impl Raster {
    fn piece(&self, p: Vec2) -> u32 {
        let (i, j) = (((p.x + self.w * 0.5) / self.s) as usize, ((p.y + self.h * 0.5) / self.s) as usize);
        self.id[j * self.nx + i]
    }
}

// ---------------------------------------------------------------- what the board says should be there

const LAYERS: [CopperLayer; 4] = [CopperLayer::Top, CopperLayer::Inner1, CopperLayer::Inner2, CopperLayer::Bottom];

struct Point {
    net: String,
    at: Vec2,
    r: f64,
    plated: bool,
    layers: Vec<CopperLayer>,
}

fn tht(fp: PackageFootprint) -> Option<f64> {
    match fp {
        PackageFootprint::AxialTht | PackageFootprint::Led5mm => Some(0.9),
        PackageFootprint::Smd1206 => None,
        other => panic!("test boards don't use {other:?}"),
    }
}

fn points(c: &Circuit) -> Vec<Point> {
    let mut out = Vec::new();
    for comp in &c.components {
        for pin in &comp.pins {
            let hole = tht(comp.footprint);
            out.push(Point {
                net: pin.net_name.clone(),
                at: pin.local_position_mm.rotate_deg(comp.rotation_deg).add(comp.position_mm),
                r: hole.unwrap_or(1.55 * 0.5),
                plated: hole.is_some(),
                layers: if hole.is_some() { LAYERS.to_vec() } else { vec![CopperLayer::Top] },
            });
        }
    }
    for v in &c.vias {
        out.push(Point { net: v.net_name.clone(), at: v.position_mm, r: v.outer_diameter_mm * 0.5, plated: true, layers: LAYERS.to_vec() });
    }
    out
}

/// Nets that share a piece of copper, and nets left in more than one piece, read from the four files.
fn nets_in_files(c: &Circuit) -> (Vec<Vec<String>>, Vec<String>) {
    let maps: Vec<Raster> = LAYERS
        .iter()
        .map(|l| Gerber::read(&export_gerber_copper(c, *l)).pieces(c.board.width_mm, c.board.height_mm))
        .collect();
    let mut parent: BTreeMap<(usize, u32), (usize, u32)> = BTreeMap::new();
    fn root(p: &BTreeMap<(usize, u32), (usize, u32)>, mut k: (usize, u32)) -> (usize, u32) {
        while let Some(n) = p.get(&k).filter(|n| **n != k) {
            k = *n;
        }
        k
    }
    let pts = points(c);
    let on = |p: &Point| -> Vec<(usize, u32)> {
        p.layers
            .iter()
            .map(|l| {
                let i = LAYERS.iter().position(|x| x == l).unwrap();
                let id = maps[i].piece(p.at);
                assert_ne!(id, 0, "no copper at a pad or via of {} on {l:?}", p.net);
                (i, id)
            })
            .collect()
    };
    for p in pts.iter().filter(|p| p.plated) {
        let ks = on(p);
        for k in &ks[1..] {
            let (a, b) = (root(&parent, ks[0]), root(&parent, *k));
            parent.insert(a.max(b), a.min(b));
        }
    }
    let (mut by_piece, mut by_net): (BTreeMap<_, BTreeSet<String>>, BTreeMap<String, BTreeSet<_>>) = Default::default();
    for p in &pts {
        for k in on(p) {
            let r = root(&parent, k);
            by_piece.entry(r).or_default().insert(p.net.clone());
            by_net.entry(p.net.clone()).or_default().insert(r);
        }
    }
    (
        by_piece.into_values().filter(|s| s.len() > 1).map(|s| s.into_iter().collect()).collect(),
        by_net.into_iter().filter(|(_, s)| s.len() > 1).map(|(n, _)| n).collect(),
    )
}

/// Walks round every pad, via and trace at the required gap and asserts that no pour copper of another net is there.
/// `owner` names the net of the pour copper at a point on a layer.
fn assert_pour_gaps(c: &Circuit, clearance: f64, owner: impl Fn(CopperLayer, (f64, f64)) -> Option<String>) {
    let inside = clearance - 0.0005;
    for layer in LAYERS {
        let file = Gerber::read(&export_gerber_copper(c, layer));
        let check = |net: &str, at: Vec2, r: f64, what: &str| {
            for ring in [r * 0.5, r + 0.01, r + inside * 0.5, r + inside] {
                for k in 0..90 {
                    let a = k as f64 * std::f64::consts::TAU / 90.0;
                    let p = (at.x + ring * a.cos(), at.y + ring * a.sin());
                    if file.copper_at(p, true) {
                        assert_eq!(owner(layer, p).as_deref(), Some(net), "{what} of {net} at {at:?} on {layer:?}: pour copper at {p:?}");
                    }
                }
            }
        };
        for p in points(c).iter().filter(|p| p.layers.contains(&layer)) {
            check(&p.net, p.at, p.r, "pad or via");
        }
        for t in c.traces.iter().filter(|t| t.layer == layer) {
            for w in t.points_mm.windows(2) {
                let n = (w[0].dist(w[1]) / 0.2).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let f = k as f64 / n as f64;
                    let at = Vec2::new(w[0].x + (w[1].x - w[0].x) * f, w[0].y + (w[1].y - w[0].y) * f);
                    check(&t.net_name, at, t.width_mm * 0.5, "trace");
                }
            }
        }
        // Holes, cutouts, keepouts and the board edge belong to no net at all.
        let b = &c.board;
        for h in &b.mounting_holes {
            check("(hole)", h.position_mm, h.pad_mm * 0.5, "mounting hole");
        }
        let edge = 0.5 - 0.0005;
        for i in 0..400 {
            let f = i as f64 / 400.0 - 0.5;
            for m in [0.0, edge * 0.5, edge] {
                let (hw, hh) = (b.width_mm * 0.5 - m, b.height_mm * 0.5 - m);
                for p in [(f * b.width_mm, hh), (f * b.width_mm, -hh), (hw, f * b.height_mm), (-hw, f * b.height_mm)] {
                    assert!(!file.copper_at(p, true), "pour within {m} mm of the edge at {p:?}");
                }
                for cut in &b.cutouts {
                    let (x, y) = (cut.width_mm * 0.5 + m, cut.height_mm * 0.5);
                    let p = (cut.center_mm.x + x, cut.center_mm.y + 2.0 * f * y);
                    assert!(!file.copper_at(p, true), "pour within {m} mm of a cutout at {p:?}");
                }
            }
            for k in &b.keepouts {
                let g = (i as f64 * 0.618).fract() - 0.5;
                let p = (k.center_mm.x + f * k.width_mm, k.center_mm.y + g * k.height_mm);
                assert!(!file.copper_at(p, true), "pour inside keepout at {p:?}");
            }
        }
    }
}

// ---------------------------------------------------------------- boards

fn part(id: &str, fp: PackageFootprint, x: f64, y: f64, pitch: f64, nets: [&str; 2]) -> Component {
    // Plain round pads at the given pitch, so that the numbers below stay easy to follow.
    let (size, drill) = if fp == PackageFootprint::Smd1206 { (1.55, None) } else { (1.8, Some(0.9)) };
    let land = |number: &str, x: f64| Land { number: number.into(), at_mm: Vec2::new(x, 0.0), size_mm: Vec2::new(size, size), corner_mm: size * 0.5, drill_mm: drill, slot_mm: None, paste_windows: (1, 1) };
    let lands = serde_json::to_string(&[land("1", -pitch * 0.5), land("2", pitch * 0.5)]).unwrap();
    let pin = |name: &str, dx: f64, net: &str| Pin { name: name.into(), local_position_mm: Vec2::new(dx, 0.0), net_name: net.into() };
    Component {
        id: id.into(),
        label: id.into(),
        kind: ComponentKind::Resistor,
        footprint: fp,
        position_mm: Vec2::new(x, y),
        rotation_deg: 0.0,
        params: ComponentParams::default(),
        pins: vec![pin("1", -pitch * 0.5, nets[0]), pin("2", pitch * 0.5, nets[1])],
        part_number: String::new(),
        metadata: BTreeMap::from([("lands".into(), lands), ("pinout".into(), "1=1, 2=2".into())]),
    }
}

fn trace(net: &str, layer: CopperLayer, w: f64, pts: &[(f64, f64)]) -> TraceSegment {
    TraceSegment { net_name: net.into(), layer, width_mm: w, points_mm: pts.iter().map(|p| Vec2::new(p.0, p.1)).collect() }
}

fn via(net: &str, x: f64, y: f64) -> Via {
    Via { net_name: net.into(), position_mm: Vec2::new(x, y), outer_diameter_mm: 0.8, drill_diameter_mm: 0.4 }
}

fn zone(id: &str, net: &str, layer: CopperLayer, half: (f64, f64), priority: u32) -> CopperZone {
    let (x, y) = half;
    CopperZone {
        id: id.into(),
        net: net.into(),
        layer,
        outline: vec![[-x, -y], [x, -y], [x, y], [-x, y]],
        clearance_mm: 0.3,
        thermal_spokes: true,
        priority,
    }
}

/// Four copper layers, hand routed: supply and ground planes inside, ground poured on top and bottom, and a
/// signal that crosses every plane through vias.
fn planes_board() -> Circuit {
    let mut c = Circuit::new("planes", "Planes under foreign vias");
    c.board.width_mm = 40.0;
    c.board.height_mm = 30.0;
    c.board.layer_count = 4;
    c.constraints = Some(BoardConstraints { min_edge_clearance_mm: Some(0.5), ..Default::default() });
    c.board.mounting_holes = [(-16.0, -11.0), (16.0, -11.0), (16.0, 11.0), (-16.0, 11.0)]
        .iter()
        .enumerate()
        .map(|(i, p)| MountingHole { id: format!("MH{i}"), position_mm: Vec2::new(p.0, p.1), drill_mm: 2.7, pad_mm: 5.0, plated: false })
        .collect();
    c.board.cutouts.push(BoardCutout { id: "SLOT".into(), label: String::new(), center_mm: Vec2::new(0.0, 10.0), width_mm: 6.0, height_mm: 1.5, plated: false });
    c.board.keepouts.push(KeepoutZone {
        id: "RF".into(), label: "antenna".into(), kind: KeepoutKind::RfAntenna, center_mm: Vec2::new(0.0, -10.0), width_mm: 8.0, height_mm: 4.0,
    });
    c.components = vec![
        part("V1", PackageFootprint::AxialTht, -9.0, 0.0, 5.0, ["VCC", "GND"]),
        part("R1", PackageFootprint::Smd1206, 1.0, 0.0, 3.2, ["VCC", "SIG"]),
        part("LED1", PackageFootprint::Led5mm, 10.0, 0.0, 2.54, ["SIG", "GND"]),
    ];
    c.rebuild_nets_from_pins();
    c.traces = vec![
        trace("VCC", CopperLayer::Top, 0.5, &[(-0.6, 0.0), (-0.6, -3.0)]),
        trace("SIG", CopperLayer::Top, 0.4, &[(2.6, 0.0), (2.6, 4.0)]),
        trace("SIG", CopperLayer::Bottom, 0.4, &[(2.6, 4.0), (6.0, 4.0)]),
        trace("SIG", CopperLayer::Inner1, 0.4, &[(6.0, 4.0), (8.73, 4.0), (8.73, 0.0)]),
    ];
    c.vias = vec![via("VCC", -0.6, -3.0), via("SIG", 2.6, 4.0), via("SIG", 6.0, 4.0), via("GND", -12.0, 5.0), via("GND", 13.0, 6.0)];
    c.board.gnd_copper_pour = true;
    c.board.zones = vec![
        zone("TOP_GND", "GND", CopperLayer::Top, (19.8, 14.8), 1),
        zone("GND_PLANE", "GND", CopperLayer::Inner1, (30.0, 30.0), 1), // drawn past the board on purpose
        zone("VCC_PLANE", "VCC", CopperLayer::Inner2, (19.8, 14.8), 1),
    ];
    c
}

fn planes_owner(layer: CopperLayer, _: (f64, f64)) -> Option<String> {
    Some(if layer == CopperLayer::Inner2 { "VCC" } else { "GND" }.into())
}

// ---------------------------------------------------------------- tests

#[test]
fn the_reader_sees_the_short_in_a_plain_solid_plane() {
    // What the exporter used to write: one solid region over everything.
    let mut c = planes_board();
    c.board.gnd_copper_pour = false;
    let solid = export_gerber_copper(&c, CopperLayer::Bottom)
        .replace("M02*", "G36*\nX-190000Y-140000D02*\nX190000Y-140000D01*\nX190000Y140000D01*\nX-190000Y140000D01*\nX-190000Y-140000D01*\nG37*\nM02*");
    let map = Gerber::read(&solid).pieces(40.0, 30.0);
    assert_eq!(map.piece(Vec2::new(-11.5, 0.0)), map.piece(Vec2::new(-6.5, 0.0)), "VCC and GND pins share the plane");
}

#[test]
fn exported_planes_join_their_own_net_and_no_other() {
    let c = planes_board();
    let (shorts, opens) = nets_in_files(&c);
    assert!(shorts.is_empty(), "shorted nets: {shorts:?}");
    assert!(opens.is_empty(), "nets in pieces: {opens:?}");
    let audit = audit_copper(&c);
    assert!(audit.passed, "{:#?}", audit.findings);
    assert_eq!(preflight_cam_export_strict(&c), Ok(()));
}

#[test]
fn exported_planes_keep_their_distance_from_everything_else() {
    let mut c = planes_board();
    c.board.gnd_copper_pour = false;
    c.board.zones.push(zone("BOT_GND", "GND", CopperLayer::Bottom, (19.8, 14.8), 1));
    assert_pour_gaps(&c, 0.3, planes_owner);
    // A wider board rule and a wider net rule both win over the zone's own figure.
    c.constraints.as_mut().unwrap().min_clearance_mm = Some(0.45);
    assert_pour_gaps(&c, 0.45, planes_owner);
    c.routing.net_rules.insert("SIG".into(), NetRouteRule { clearance_mm: Some(0.9), ..Default::default() });
    let file = Gerber::read(&export_gerber_copper(&c, CopperLayer::Bottom));
    assert!(!file.copper_at((6.0 + 0.4 + 0.89, 4.0), true) && file.copper_at((6.0 + 0.4 + 0.93, 4.0), true));
}

#[test]
fn own_pads_get_spokes_only_where_the_zone_asks_for_them() {
    let mut c = planes_board();
    let (gnd_pin, gap_mid) = ((-6.5, 0.0), 0.9 + 0.15);
    let around = |c: &Circuit| -> Vec<bool> {
        let file = Gerber::read(&export_gerber_copper(c, CopperLayer::Inner1));
        (0..360)
            .map(|d| (d as f64).to_radians())
            .map(|a| file.copper_at((gnd_pin.0 + gap_mid * a.cos(), gnd_pin.1 + gap_mid * a.sin()), false))
            .collect()
    };
    let spoked = around(&c);
    let spokes = (0..360).filter(|&i| spoked[i] && !spoked[(i + 359) % 360]).count();
    assert_eq!(spokes, 4);
    assert!(spoked.iter().filter(|on| !**on).count() > 200, "most of the ring is a gap");
    c.board.zones[1].thermal_spokes = false;
    assert!(around(&c).iter().all(|on| *on), "a solid zone covers its own pads");
}

#[test]
fn the_higher_priority_zone_wins_and_the_other_steps_back() {
    let mut c = planes_board();
    c.board.zones[1].priority = 1;
    let mut inner = zone("VCC_ISLAND", "VCC", CopperLayer::Inner1, (4.0, 4.0), 5);
    inner.outline = vec![[-14.0, -3.0], [-8.0, -3.0], [-8.0, 3.0], [-14.0, 3.0]];
    c.board.zones.push(inner);
    let owner = |layer: CopperLayer, p: (f64, f64)| {
        if layer == CopperLayer::Inner1 && p.0 > -14.01 && p.0 < -7.99 && p.1.abs() < 3.01 {
            Some("VCC".into())
        } else {
            planes_owner(layer, p)
        }
    };
    let file = Gerber::read(&export_gerber_copper(&c, CopperLayer::Inner1));
    assert!(file.copper_at((-13.0, 2.0), true), "the island is filled");
    for d in [0.02, 0.15, 0.29] {
        assert!(!file.copper_at((-8.0 + d, 2.0), true), "gap between the zones at {d}");
    }
    assert!(file.copper_at((-8.0 + 0.32, 2.0), true));
    assert_pour_gaps(&c, 0.25, owner);
    let (shorts, _) = nets_in_files(&c);
    assert!(shorts.is_empty(), "{shorts:?}");
}

#[test]
fn copper_cut_off_from_its_net_is_left_out() {
    let mut c = planes_board();
    // A closed SIG loop on the bottom fences off a patch of ground with nothing of its own inside.
    c.traces.push(trace("SIG", CopperLayer::Bottom, 0.4, &[(2.6, 4.0), (-4.0, 4.0), (-4.0, 7.5), (2.6, 7.5), (2.6, 4.0)]));
    let pour = resolve_pours(&c).pours.into_iter().find(|p| p.id == "GND_POUR").unwrap();
    assert_eq!(pour.removed_islands, 1);
    let file = Gerber::read(&export_gerber_copper(&c, CopperLayer::Bottom));
    assert!(!file.copper_at((-1.0, 5.5), true));
    // With a ground via inside, the same patch reaches the other planes and stays.
    c.vias.push(via("GND", -1.0, 5.5));
    let file = Gerber::read(&export_gerber_copper(&c, CopperLayer::Bottom));
    assert!(file.copper_at((-2.5, 6.0), true));
    assert!(audit_copper(&c).passed, "{:#?}", audit_copper(&c).findings);
}

#[test]
fn pours_never_add_a_short_on_scattered_boards() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut rnd = move |lo: f64, hi: f64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        lo + (hi - lo) * (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    for round in 0..12 {
        let mut c = planes_board();
        c.board.gnd_copper_pour = false;
        c.board.zones.push(zone("BOT", "GND", CopperLayer::Bottom, (19.8, 14.8), 1));
        c.board.zones.iter_mut().for_each(|z| z.thermal_spokes = round % 2 == 0);
        for i in 0..40 {
            let net = ["GND", "VCC", "SIG"][i % 3];
            let (x, y) = (rnd(-17.0, 17.0), rnd(-12.0, 12.0));
            c.vias.push(via(net, x, y));
            if i % 4 == 0 {
                c.traces.push(trace(net, LAYERS[i / 4 % 4], (rnd(15.0, 100.0)).round() / 100.0, &[(x, y), (rnd(-17.0, 17.0), rnd(-12.0, 12.0))]));
            }
        }
        let with = audit_copper(&c);
        let zones = std::mem::take(&mut c.board.zones);
        let without = audit_copper(&c);
        c.board.zones = zones;
        assert_eq!(with.shorts, without.shorts, "round {round}");
        assert_pour_gaps(&c, 0.3, planes_owner);
    }
}

#[test]
fn the_audit_names_shorts_open_nets_and_unresolved_copper() {
    let kinds = |c: &Circuit| -> BTreeSet<String> { audit_copper(c).findings.iter().map(|f| format!("{:?}", f.kind)).collect() };
    let has = |c: &Circuit, k: &str| assert!(kinds(c).contains(k), "expected {k}: {:#?}", audit_copper(c).findings);

    let mut c = planes_board();
    c.traces.push(trace("VCC", CopperLayer::Top, 0.4, &[(-0.6, 0.0), (2.6, 0.0)]));
    has(&c, "Short");
    assert!(matches!(preflight_cam_export_strict(&c), Err(CamPreflightError::UnsafeCopper(_))));

    let mut c = planes_board();
    c.vias.remove(1); // SIG no longer reaches the bottom trace
    has(&c, "OpenNet");

    let mut c = planes_board();
    c.traces.push(trace("SIG", CopperLayer::Top, 0.4, &[(2.6, 4.0), (-0.6 + 0.4 + 0.2 + 0.1, -3.0)]));
    has(&c, "Clearance");
    assert!(!audit_copper(&c).blocks_fabrication());

    let mut c = planes_board();
    c.board.zones.push(zone("LOST", "NOWHERE", CopperLayer::Bottom, (3.0, 3.0), 9));
    has(&c, "Unresolved");

    let mut c = planes_board();
    c.board.zones[1].outline.truncate(2);
    has(&c, "Unresolved");

    let mut c = planes_board();
    c.vias.push(via("SIG", f64::NAN, 0.0));
    has(&c, "Unresolved");

    let mut c = planes_board();
    c.traces.push(trace("GND", CopperLayer::Top, 0.4, &[(-12.0, 5.0), (-16.0, 11.0)]));
    has(&c, "HoleThroughCopper");

    let mut c = planes_board();
    c.board.zones.remove(1);
    c.board.layer_stackup.push(BoardLayerSpec {
        name: CopperLayer::Inner1, role: LayerRole::GroundPlane, copper_oz: 1.0, dielectric_mm: 0.2, net: Some("GND".into()),
    });
    has(&c, "Unresolved");
}

#[test]
fn an_unsafe_board_carries_its_warning_in_the_fab_archive() {
    let text = |c: &Circuit| String::from_utf8_lossy(&build_fab_zip_bytes(c)).into_owned();
    let mut c = planes_board();
    assert!(!text(&c).contains("DO_NOT_FABRICATE"));
    c.traces.push(trace("VCC", CopperLayer::Top, 0.4, &[(-0.6, 0.0), (2.6, 0.0)]));
    let zip = text(&c);
    assert!(zip.contains("planes.DO_NOT_FABRICATE.txt") && zip.contains("Nets 'SIG' and 'VCC' touch"));
}

#[test]
fn ipc2581_and_kicad_carry_the_same_zones() {
    let c = planes_board();
    let xml = export_ipc2581_xml(&c);
    let layer = |name: &str| xml.split(&format!("<LayerFeature layerRef=\"{name}\">")).nth(1).unwrap().split("</LayerFeature>").next().unwrap();
    for name in ["L1_TOP_COPPER", "L2_INNER1_COPPER", "L3_INNER2_COPPER", "L4_BOTTOM_COPPER"] {
        assert!(layer(name).contains("<Cutout>"), "{name} plane has openings");
    }
    // Inner traces stay on their own layer; they used to land on the top copper.
    assert!(layer("L2_INNER1_COPPER").contains("endX=\"8.730\"") && !layer("L1_TOP_COPPER").contains("endX=\"8.730\""));

    let back = import_kicad_pcb(&export_kicad_pcb(&c)).unwrap();
    assert!(back.board.gnd_copper_pour);
    let zones: Vec<_> = back.board.zones.iter().map(|z| (z.net.as_str(), z.layer, z.clearance_mm, z.thermal_spokes)).collect();
    assert_eq!(
        zones,
        [("GND", CopperLayer::Top, 0.3, true), ("GND", CopperLayer::Inner1, 0.3, true), ("VCC", CopperLayer::Inner2, 0.3, true)]
    );
    assert!(back.traces.iter().any(|t| t.layer == CopperLayer::Inner1));
}

#[test]
fn the_same_board_always_gives_the_same_bytes() {
    let c = planes_board();
    assert_eq!(build_fab_zip_bytes(&c), build_fab_zip_bytes(&c.clone()));
}

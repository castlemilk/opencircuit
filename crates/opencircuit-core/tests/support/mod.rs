//! Exact check of what the auto-router laid, for boards the copper audit can't judge.
//!
//! `audit_copper` speaks for a whole board, so on a scrambled placement it reports parts that already sit
//! on top of each other. This looks only at tracks and vias the router placed, and adds the board edge,
//! slots and keepouts. It shares no code with the router.

use opencircuit_core::*;

#[derive(Clone, Debug)]
pub struct Conductor {
    pub net: String,
    pub what: String,
    a: Vec2,
    b: Vec2,
    r: f64,
    /// `None` = every layer.
    layer: Option<CopperLayer>,
    /// Copper the router placed (as opposed to pads, holes and copper it was given).
    routed: bool,
}

#[derive(Default, Debug)]
pub struct Findings {
    /// Different nets touching.
    pub shorts: Vec<String>,
    /// Different nets closer than the rule, without touching.
    pub crowded: Vec<String>,
    /// Tracks or vias too near the board edge, a slot or a keepout.
    pub outside: Vec<String>,
    pub open: Vec<String>,
}

fn pad(fp: PackageFootprint) -> (f64, bool) {
    use PackageFootprint::*;
    match fp {
        Smd0603 => (0.95, false),
        Smd0805 => (1.25, false),
        Smd1206 => (1.55, false),
        LedSmd => (1.30, false),
        Sot23 => (0.90, false),
        Soic8 => (0.85, false),
        Qfp32 => (0.60, false),
        InductorShielded => (2.40, false),
        AxialTht => (1.80, true),
        ElectrolyticRadial => (1.90, true),
        Led5mm => (1.80, true),
        To220 => (1.95, true),
        Dip8 => (1.60, true),
        Terminal2P => (2.40, true),
    }
}

fn point_seg(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0) };
    p.dist(Vec2::new(a.x + t * dx, a.y + t * dy))
}

fn seg_seg(p: &Conductor, q: &Conductor) -> f64 {
    let side = |a: Vec2, b: Vec2, c: Vec2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    if side(p.a, p.b, q.a) * side(p.a, p.b, q.b) < 0.0 && side(q.a, q.b, p.a) * side(q.a, q.b, p.b) < 0.0 {
        return 0.0;
    }
    [point_seg(p.a, q.a, q.b), point_seg(p.b, q.a, q.b), point_seg(q.a, p.a, p.b), point_seg(q.b, p.a, p.b)]
        .into_iter()
        .fold(f64::INFINITY, f64::min)
}

pub fn conductors(c: &Circuit) -> Vec<Conductor> {
    let given = |net: &str| {
        c.routing.locked_nets.iter().any(|n| n.eq_ignore_ascii_case(net)) || c.routing.explicit_traces.iter().any(|t| t.net == net)
    };
    let mut out = Vec::new();
    let through = matches!(c.board.style, BoardStyle::Breadboard | BoardStyle::Perfboard);
    for comp in &c.components {
        let (d, tht) = pad(comp.footprint);
        for pin in &comp.pins {
            let p = pin.local_position_mm.rotate_deg(comp.rotation_deg).add(comp.position_mm);
            let id = format!("{}.{}", comp.id, pin.name);
            let net = if pin.net_name.is_empty() { format!("(no net) {id}") } else { pin.net_name.clone() };
            out.push(Conductor { net, what: id, a: p, b: p, r: d * 0.5, layer: if tht || through { None } else { Some(CopperLayer::Top) }, routed: false });
        }
    }
    for conn in &c.connectors {
        // JST-XH, pin header and screw terminal rows, written out from their datasheets. Other families have no pads.
        let (d, pitch) = match conn.family {
            ConnectorFamily::JstXh => (1.70, 2.50),
            ConnectorFamily::PinHeader => (1.70, 2.54),
            ConnectorFamily::TerminalBlock => (2.60, 5.08),
            _ => continue,
        };
        for (i, pin) in conn.pins.iter().enumerate() {
            let y = (i as f64 - (conn.pins.len() as f64 - 1.0) * 0.5) * pitch;
            let p = Vec2::new(0.0, y).rotate_deg(conn.rotation_deg).add(conn.position_mm);
            out.push(Conductor { net: pin.net.clone(), what: format!("{}.{}", conn.id, pin.pin), a: p, b: p, r: d * 0.5, layer: None, routed: false });
        }
    }
    for tp in &c.board.testpoints {
        let layer = if tp.side == TestpointSide::Top { CopperLayer::Top } else { CopperLayer::Bottom };
        out.push(Conductor { net: tp.net.clone(), what: tp.id.clone(), a: tp.position_mm, b: tp.position_mm, r: tp.diameter_mm * 0.5, layer: Some(layer), routed: false });
    }
    for (i, t) in c.traces.iter().enumerate() {
        // Insulated jumper wires can't touch anything but their two ends.
        if c.board.style == BoardStyle::Breadboard || (c.board.style == BoardStyle::Perfboard && t.layer != CopperLayer::Bottom) {
            for p in [t.points_mm[0], *t.points_mm.last().unwrap()] {
                out.push(Conductor { net: t.net_name.clone(), what: format!("jumper {i}"), a: p, b: p, r: 0.05, layer: None, routed: false });
            }
            continue;
        }
        for s in t.points_mm.windows(2) {
            out.push(Conductor { net: t.net_name.clone(), what: format!("track {i}"), a: s[0], b: s[1], r: t.width_mm * 0.5, layer: Some(t.layer), routed: !given(&t.net_name) });
        }
    }
    for (i, v) in c.vias.iter().enumerate() {
        out.push(Conductor { net: v.net_name.clone(), what: format!("via {i}"), a: v.position_mm, b: v.position_mm, r: v.outer_diameter_mm * 0.5, layer: None, routed: !given(&v.net_name) && !c.routing.explicit_vias.contains(v) });
    }
    let holes: Vec<(Vec2, f64)> = if c.board.mounting_holes.is_empty() {
        let (x, y) = (c.board.width_mm * 0.5 - 4.2, c.board.height_mm * 0.5 - 4.2);
        vec![(Vec2::new(-x, -y), 1.25), (Vec2::new(x, -y), 1.25), (Vec2::new(x, y), 1.25), (Vec2::new(-x, y), 1.25)]
    } else {
        c.board.mounting_holes.iter().map(|h| (h.position_mm, h.pad_mm.max(h.drill_mm) * 0.5)).collect()
    };
    for (i, (p, r)) in holes.into_iter().enumerate() {
        out.push(Conductor { net: format!("(mounting hole {i})"), what: format!("mounting hole {i}"), a: p, b: p, r, layer: None, routed: false });
    }
    out
}

fn gap_for(c: &Circuit, net: &str, base: f64) -> f64 {
    c.routing.net_rules.iter().find(|(k, _)| k.eq_ignore_ascii_case(net)).and_then(|(_, r)| r.clearance_mm).unwrap_or(0.0).max(base)
}

pub fn check(c: &Circuit) -> Findings {
    let base = resolve_design_rules_for_circuit(c);
    let all = conductors(c);
    let mut f = Findings::default();
    for (i, p) in all.iter().enumerate() {
        for q in &all[i + 1..] {
            if p.net == q.net || !(p.routed || q.routed) || matches!((p.layer, q.layer), (Some(x), Some(y)) if x != y) {
                continue;
            }
            let gap = seg_seg(p, q) - p.r - q.r;
            let need = gap_for(c, &p.net, base.min_clearance_mm).max(gap_for(c, &q.net, base.min_clearance_mm));
            let line = || format!("{} {} / {} {}: {gap:.3} mm (rule {need:.2})", p.net, p.what, q.net, q.what);
            if gap <= 0.0 {
                f.shorts.push(line());
            } else if gap < need - 1e-3 {
                f.crowded.push(line());
            }
        }
        if !p.routed {
            continue;
        }
        // Sample along the conductor: edges, slots and keepouts.
        let n = (p.a.dist(p.b) / 0.2).ceil().max(1.0) as usize;
        let pads: Vec<&Conductor> = all.iter().filter(|q| q.net == p.net && !q.routed).collect();
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let s = Vec2::new(p.a.x + (p.b.x - p.a.x) * t, p.a.y + (p.b.y - p.a.y) * t);
            let mut edge = edge_distance(c, s) - p.r;
            for k in &c.board.keepouts {
                if c.routing.avoid_keepouts && !matches!(k.kind, KeepoutKind::CourtyardKeepout) {
                    let d = rect_distance(s, k.center_mm, k.width_mm, k.height_mm) - p.r;
                    if d < 0.0 {
                        f.outside.push(format!("{} {} enters keepout {}", p.net, p.what, k.id));
                    }
                }
            }
            // Its own pad may already sit nearer to the edge than tracks may go.
            edge += pads.iter().filter(|q| q.a.dist(s) < base.min_edge_clearance_mm + p.r + 1.0).map(|q| (base.min_edge_clearance_mm - (edge_distance(c, q.a) - q.r) + 0.2).max(0.0)).fold(0.0, f64::max);
            if edge < base.min_edge_clearance_mm - 1e-3 {
                f.outside.push(format!("{} {} is {edge:.2} mm from the edge at {s:?}", p.net, p.what));
                break;
            }
        }
    }
    f.open = open_links(&all);
    f
}

fn rect_distance(p: Vec2, c: Vec2, w: f64, h: f64) -> f64 {
    let dx = (p.x - c.x).abs() - w * 0.5;
    let dy = (p.y - c.y).abs() - h * 0.5;
    if dx < 0.0 && dy < 0.0 { dx.max(dy) } else { dx.max(0.0).hypot(dy.max(0.0)) }
}

fn edge_distance(c: &Circuit, p: Vec2) -> f64 {
    let mut d = if c.board.outline.len() >= 3 {
        let o: Vec<Vec2> = c.board.outline.iter().map(|q| Vec2::new(q[0], q[1])).collect();
        let near = (0..o.len()).map(|i| point_seg(p, o[i], o[(i + 1) % o.len()])).fold(f64::INFINITY, f64::min);
        let crossings = (0..o.len()).filter(|&i| {
            let (a, b) = (o[i], o[(i + 1) % o.len()]);
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        });
        if crossings.count() % 2 == 1 { near } else { -near }
    } else {
        (c.board.width_mm * 0.5 - p.x.abs()).min(c.board.height_mm * 0.5 - p.y.abs())
    };
    for k in &c.board.cutouts {
        d = d.min(rect_distance(p, k.center_mm, k.width_mm, k.height_mm));
    }
    d
}

/// Joins missing per net, from touching copper alone: pours are ignored on purpose.
fn open_links(all: &[Conductor]) -> Vec<String> {
    let mut open = Vec::new();
    let nets: std::collections::BTreeSet<&str> = all.iter().map(|q| q.net.as_str()).filter(|n| !n.starts_with('(')).collect();
    for net in nets {
        let items: Vec<&Conductor> = all.iter().filter(|q| q.net == net).collect();
        let mut group: Vec<usize> = (0..items.len()).collect();
        for i in 1..items.len() {
            if items[i].what.starts_with("jumper") && items[i].what == items[i - 1].what {
                group[i] = group[i - 1];
            }
        }
        for i in 0..items.len() {
            for j in 0..i {
                let same = !matches!((items[i].layer, items[j].layer), (Some(x), Some(y)) if x != y);
                if same && group[i] != group[j] && seg_seg(items[i], items[j]) < items[i].r + items[j].r - 1e-6 {
                    let (from, to) = (group[i], group[j]);
                    group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
                }
            }
        }
        let is_pad = |q: &Conductor| ["track", "via", "jumper"].iter().all(|w| !q.what.starts_with(w));
        let mut seen: Vec<usize> = Vec::new();
        for (i, q) in items.iter().enumerate().filter(|(_, q)| is_pad(q)) {
            if !seen.contains(&group[i]) {
                if !seen.is_empty() {
                    open.push(format!("{net} {}", q.what));
                }
                seen.push(group[i]);
            }
        }
    }
    open
}

/// The 70-part, 45-net board from the copper-export fault, with its hand routing taken off when `bare`.
pub fn sense_drive(bare: bool) -> Circuit {
    let (mut c, _) = compile_yaml(include_str!("six-channel-sense-drive.oc.yaml")).unwrap();
    if bare {
        c.routing.locked_nets.clear();
        c.routing.explicit_traces.clear();
        c.routing.explicit_vias.clear();
        autoroute_board(&mut c);
    }
    c
}

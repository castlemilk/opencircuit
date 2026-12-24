//! Resolved copper: turns pour zones into the copper that is really etched, and audits it by net.
//!
//! `board.zones[]` and `board.gnd_copper_pour` say where a net *may* have copper. A fabrication file has
//! to say where it *does*: cut back from every other net, from drilled holes, from the board edge and from
//! keepouts, and joined to its own pads. [`resolve_pours`] does that once, and every exporter that writes
//! copper uses its result, so the files can't disagree with each other.
//!
//! [`audit_copper`] then checks the finished copper net by net: shorts, spacing below the rules, nets left
//! in separate pieces, and copper that could not be resolved. It also reads the drill files back and compares
//! every hole with the design. Sign-off relies on it.
//!
//! All boolean geometry runs on the integer grid of the Gerber files (0.1 µm), so what is checked is what
//! is written, and the same board always gives the same bytes.

use crate::autorouter::is_jumper_wire;
use crate::drc::{resolve_design_rules_for_circuit, DesignRules};
use crate::model::*;
use crate::pads::{board_holes, board_pads, mounting_holes, PadOwner, Rounded};
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::{Overlay, ShapeType};
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::i_shape::int::shape::{IntContour, IntShapes};
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::outline::offset::IntOutlineOffset;
use i_overlay::mesh::int::style::{IntLineJoin, IntOutlineStyle};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Gerber `%FSLAX34Y34*%` units per millimetre.
const GRID: f64 = 10_000.0;
/// Added to every clearance so that rounding to the file grid can never eat into the rule.
const GRID_GUARD_MM: f64 = 0.001;
/// Pour copper narrower than this etches unpredictably, so it is removed.
pub(crate) const MIN_POUR_WIDTH_MM: f64 = 0.20;
/// Width of one thermal-relief spoke.
pub(crate) const THERMAL_SPOKE_WIDTH_MM: f64 = 0.50;
/// How far a spoke runs into the plane beyond the relief gap.
const THERMAL_SPOKE_OVERLAP_MM: f64 = 0.15;
/// Copper has to overlap its own pad or trace by at least this much to count as joined.
const MIN_JOIN_MM: f64 = 0.02;
/// Gap between two pads of one part that is fine unless the design asks for more. The maker sets the spacing,
/// and every board house holds 5 mil.
const WITHIN_PART_MM: f64 = 0.127;

/// `gnd_copper_pour` carries no clearance of its own; this matches the default for `zones[]`.
pub(crate) const GND_POUR_CLEARANCE_MM: f64 = 0.25;
/// Identifier of the zone that `board.gnd_copper_pour` stands for.
pub const GND_POUR_ZONE_ID: &str = "GND_POUR";

const LAYERS: [CopperLayer; 4] = [
    CopperLayer::Top,
    CopperLayer::Inner1,
    CopperLayer::Inner2,
    CopperLayer::Bottom,
];

/// Diameter that the Gerber aperture table really uses for a requested width or diameter.
pub(crate) fn exported_aperture_mm(diam_mm: f64) -> f64 {
    (diam_mm.clamp(0.15, 100.0) * 100.0).round() / 100.0
}

/// One solid piece of pour copper: an outer boundary with the openings cut into it (board mm).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PourPolygon {
    pub outer: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Vec<[f64; 2]>>,
}

impl PourPolygon {
    fn rings(&self) -> impl Iterator<Item = &Vec<[f64; 2]>> {
        std::iter::once(&self.outer).chain(self.holes.iter())
    }

    fn edges(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
        self.rings().flat_map(|r| {
            (0..r.len()).map(move |i| {
                let (a, b) = (r[i], r[(i + 1) % r.len()]);
                (Vec2::new(a[0], a[1]), Vec2::new(b[0], b[1]))
            })
        })
    }

    fn bounds(&self) -> (f64, f64, f64, f64) {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &[x, y] in &self.outer {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        (min_x, min_y, max_x, max_y)
    }

    fn contains(&self, p: Vec2) -> bool {
        let (min_x, min_y, max_x, max_y) = self.bounds();
        if p.x < min_x || p.x > max_x || p.y < min_y || p.y > max_y {
            return false;
        }
        let mut inside = false;
        for (a, b) in self.edges() {
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        inside
    }

    pub(crate) fn outer_area_mm2(&self) -> f64 {
        ring_area(&self.outer).abs()
    }
}

fn ring_area(r: &[[f64; 2]]) -> f64 {
    (0..r.len())
        .map(|i| {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        * 0.5
}

/// The etched result of one zone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedPour {
    pub id: String,
    pub net: String,
    pub layer: CopperLayer,
    pub clearance_mm: f64,
    pub thermal_spokes: bool,
    pub polygons: Vec<PourPolygon>,
    /// Scraps that reached no pad, via or trace of the zone's net and were left out.
    pub removed_islands: usize,
    /// False when the zone's net has nothing under it, so the whole pour floats.
    pub connected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CopperFindingKind {
    /// Copper of two nets touches.
    Short,
    /// One net is left in two or more pieces that no copper joins.
    OpenNet,
    /// A mounting hole is drilled through copper.
    HoleThroughCopper,
    /// A hole that is missing, extra, the wrong size, without a ring, or cuts into another hole.
    HoleFault,
    /// Copper the design asks for could not be produced.
    Unresolved,
    /// Copper of two nets is closer than the rules allow, but does not touch.
    Clearance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CopperFinding {
    pub kind: CopperFindingKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<CopperLayer>,
    pub nets: Vec<String>,
    /// Board position in mm, where the finding has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_mm: Option<[f64; 2]>,
    pub detail: String,
}

/// Net-by-net check of all copper on a board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CopperAudit {
    /// No finding of any kind.
    pub passed: bool,
    pub shorts: usize,
    pub open_nets: usize,
    pub unresolved: usize,
    pub clearance_faults: usize,
    #[serde(default)]
    pub hole_faults: usize,
    pub findings: Vec<CopperFinding>,
}

impl CopperAudit {
    /// True when the board must not be ordered: shorted, open or unresolved copper, or a wrong hole.
    pub fn blocks_fabrication(&self) -> bool {
        self.shorts + self.open_nets + self.unresolved + self.hole_faults > 0
    }

    pub fn summary(&self) -> String {
        if self.passed {
            return "copper clear on every net, every hole as designed".into();
        }
        let count = |n: usize, one: &str, many: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {many}")),
        };
        [
            count(self.shorts, "short", "shorts"),
            count(self.open_nets, "open net", "open nets"),
            count(self.unresolved, "unresolved copper item", "unresolved copper items"),
            count(self.hole_faults, "hole fault", "hole faults"),
            count(self.clearance_faults, "gap below the rule", "gaps below the rule"),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

// ---------------------------------------------------------------------------------------------------------
// Copper items: everything that is not a pour
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ItemKind {
    Trace,
    Pad,
    Via,
    Testpoint,
    /// Ring of a plated mounting hole. It belongs to no net.
    MountingRing,
}

/// One pad, via or trace exactly as the Gerber file draws it: everything within `radius` of `points`, which are a
/// point, a line, or the corners of a filled shape.
#[derive(Debug, Clone)]
pub(crate) struct CopperItem {
    pub net: String,
    pub label: String,
    pub kind: ItemKind,
    pub layers: Vec<CopperLayer>,
    pub points: Vec<Vec2>,
    pub bounds: (f64, f64, f64, f64),
    pub radius: f64,
    /// `points` go round a filled shape rather than along a line.
    pub filled: bool,
    /// Middle of the copper.
    pub at: Vec2,
    /// Clockwise turn of a pad's own sides.
    pub turn_deg: f64,
    /// Label of the pad this one is joined to inside its part.
    pub joined_inside: Option<String>,
}

fn points_bounds(points: &[Vec2]) -> (f64, f64, f64, f64) {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in points {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    (min_x, min_y, max_x, max_y)
}

impl CopperItem {
    fn on(&self, layer: CopperLayer) -> bool {
        self.layers.contains(&layer)
    }

    fn segments(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
        let n = self.points.len();
        let count = if self.filled { n } else { n.max(2) - 1 };
        (0..count).map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }

    /// Whether `p` lies in the filled middle, which the segments only go round.
    fn core_contains(&self, p: Vec2) -> bool {
        if !self.filled
            || p.x < self.bounds.0
            || p.x > self.bounds.2
            || p.y < self.bounds.1
            || p.y > self.bounds.3
        {
            return false;
        }
        crate::autorouter::point_in_polygon(p, &self.points)
    }

    /// Distance from the copper's edge to `p`; negative inside.
    fn distance_to(&self, p: Vec2) -> f64 {
        if self.core_contains(p) {
            return -self.radius;
        }
        self.segments().map(|(a, b)| point_segment(p, a, b)).fold(f64::INFINITY, f64::min) - self.radius
    }

    /// Everything within `grow` of the copper, as shapes to cut out.
    fn grown(&self, grow: f64, out: &mut Vec<Contour>) {
        if self.filled {
            out.push(ccw(&self.points));
        }
        stroke_cuts(&self.points, self.radius + grow, self.filled, out);
    }

    fn takes_thermal(&self) -> bool {
        matches!(self.kind, ItemKind::Pad | ItemKind::Testpoint)
    }
}

/// All traces, pads, vias, testpoints and mounting-hole rings. A pin without a net gets a name of its own: nothing may touch it.
pub(crate) fn copper_items(circuit: &Circuit) -> Vec<CopperItem> {
    let own_net = |net: &str, label: &str| {
        if net.trim().is_empty() {
            format!("(no net) {label}")
        } else {
            net.to_string()
        }
    };
    let mut items = Vec::new();
    for (i, t) in circuit.traces.iter().enumerate() {
        // Jumper wires on prototyping boards are insulated: they join their two ends and touch nothing between.
        if t.points_mm.len() < 2 || is_jumper_wire(circuit.board.style, t.layer) {
            continue;
        }
        let label = format!("trace {}", i + 1);
        let bounds = points_bounds(&t.points_mm);
        items.push(CopperItem {
            net: own_net(&t.net_name, &label),
            label,
            kind: ItemKind::Trace,
            layers: vec![t.layer],
            at: t.points_mm[0],
            points: t.points_mm.clone(),
            bounds,
            radius: exported_aperture_mm(t.width_mm) * 0.5,
            filled: false,
            turn_deg: 0.0,
            joined_inside: None,
        });
    }
    for pad in board_pads(circuit) {
        let copper = pad.copper();
        let radius = if pad.is_round() { exported_aperture_mm(pad.size_mm.x) * 0.5 } else { copper.radius };
        let bounds = points_bounds(&copper.core);
        items.push(CopperItem {
            net: own_net(&pad.net, &pad.label),
            kind: match pad.owner {
                PadOwner::Component | PadOwner::Connector => ItemKind::Pad,
                PadOwner::MountingHole => ItemKind::MountingRing,
                PadOwner::Testpoint => ItemKind::Testpoint,
            },
            label: pad.label,
            layers: pad.layers,
            filled: copper.core.len() > 2,
            radius,
            points: copper.core,
            bounds,
            at: pad.position_mm,
            turn_deg: pad.rotation_deg,
            joined_inside: pad.joined_inside,
        });
    }
    for (i, v) in circuit.vias.iter().enumerate() {
        let label = format!("via {}", i + 1);
        items.push(CopperItem {
            net: own_net(&v.net_name, &label),
            label,
            kind: ItemKind::Via,
            layers: LAYERS.to_vec(),
            points: vec![v.position_mm],
            bounds: (v.position_mm.x, v.position_mm.y, v.position_mm.x, v.position_mm.y),
            radius: exported_aperture_mm(v.outer_diameter_mm) * 0.5,
            filled: false,
            at: v.position_mm,
            turn_deg: 0.0,
            joined_inside: None,
        });
    }
    items
}

pub(crate) fn board_outline(board: &BoardConfig) -> Vec<Vec2> {
    if board.outline.len() >= 3 {
        return board.outline.iter().map(|p| Vec2::new(p[0], p[1])).collect();
    }
    rect(Vec2::new(0.0, 0.0), board.width_mm * 0.5, board.height_mm * 0.5)
}

fn rect(c: Vec2, hx: f64, hy: f64) -> Vec<Vec2> {
    vec![
        Vec2::new(c.x - hx, c.y - hy),
        Vec2::new(c.x + hx, c.y - hy),
        Vec2::new(c.x + hx, c.y + hy),
        Vec2::new(c.x - hx, c.y + hy),
    ]
}

/// The net `gnd_copper_pour` belongs to: "GND" if there is one, else the only net marked as ground.
pub(crate) fn ground_net(circuit: &Circuit) -> Option<String> {
    let nets = &circuit.nets;
    if let Some(n) = nets
        .iter()
        .find(|n| n.name == "GND")
        .or_else(|| nets.iter().find(|n| n.name.eq_ignore_ascii_case("GND")))
    {
        return Some(n.name.clone());
    }
    let mut grounds = nets.iter().filter(|n| n.is_ground);
    match (grounds.next(), grounds.next()) {
        (Some(n), None) => Some(n.name.clone()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------
// Integer geometry helpers
// ---------------------------------------------------------------------------------------------------------

type Contour = IntContour<i32>;
type Shapes = IntShapes<i32>;

fn grid(v: Vec2) -> IntPoint<i32> {
    IntPoint::new((v.x * GRID).round() as i32, (v.y * GRID).round() as i32)
}

fn millimetres(p: IntPoint<i32>) -> Vec2 {
    Vec2::new(p.x as f64 / GRID, p.y as f64 / GRID)
}

/// Counter-clockwise copy, so that overlapping cuts always add up under the non-zero rule.
fn ccw(points: &[Vec2]) -> Contour {
    let mut c: Contour = points.iter().map(|&p| grid(p)).collect();
    let area: i64 = (0..c.len())
        .map(|i| {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            a.x as i64 * b.y as i64 - b.x as i64 * a.y as i64
        })
        .sum();
    if area < 0 {
        c.reverse();
    }
    c
}

/// Polygon around a round-ended segment that never cuts inside the true shape (error at most 5 µm).
fn capsule(a: Vec2, b: Vec2, r: f64) -> Contour {
    let n: usize = if r <= 1.0 { 32 } else if r <= 2.5 { 48 } else { 72 };
    let step = std::f64::consts::TAU / n as f64;
    let rr = r / (step * 0.5).cos();
    let dir = if a.dist(b) < 1e-9 { 0.0 } else { (b.y - a.y).atan2(b.x - a.x) };
    // Vertices sit half a step off the normals, which leaves a flat side exactly on each long edge.
    let mut c: Contour = Vec::with_capacity(n);
    let start = dir - std::f64::consts::FRAC_PI_2;
    for (centre, turn) in [(b, 0), (a, n / 2)] {
        for k in 0..n / 2 {
            let ang = start + step * (turn + k) as f64 + step * 0.5;
            c.push(grid(Vec2::new(centre.x + rr * ang.cos(), centre.y + rr * ang.sin())));
        }
    }
    c
}

fn stroke_cuts(points: &[Vec2], r: f64, closed: bool, out: &mut Vec<Contour>) {
    if points.len() == 1 {
        out.push(capsule(points[0], points[0], r));
        return;
    }
    let n = if closed { points.len() } else { points.len() - 1 };
    for i in 0..n {
        out.push(capsule(points[i], points[(i + 1) % points.len()], r));
    }
}

fn combine(subject: &Shapes, clip: &[Contour], rule: OverlayRule) -> Shapes {
    let mut o = Overlay::<i32>::new(256);
    o.add_source(subject, ShapeType::Subject);
    o.add_source(clip, ShapeType::Clip);
    o.overlay(rule, FillRule::NonZero)
}

/// Removes everything narrower than `width_mm` and leaves the rest as it was, with rounded corners.
fn drop_narrow_copper(shapes: &Shapes, width_mm: f64) -> Shapes {
    let r = (width_mm * 0.5 * GRID).round() as i32;
    // Shrinking with sharp corners keeps one vertex per corner; growing back with round ones is what
    // takes the tip off a wedge.
    let sharp = IntLineJoin::Miter(Angle::from_bits(1 << 29)); // 45 degrees
    let round = IntLineJoin::Round(ArcOptions {
        max_step: Angle::from_bits(1 << 28), // 22.5 degrees
        ..ArcOptions::default()
    });
    let shrink = IntOutlineStyle::new(-r).line_join(sharp).miter_min_turn(Angle::from_bits(0));
    let eroded = match shapes.outline(&shrink) {
        Ok(s) if !s.is_empty() => s,
        _ => return Vec::new(),
    };
    let Ok(grown) = eroded.outline(&IntOutlineStyle::new(r).line_join(round)) else {
        return Vec::new();
    };
    // Rounding while growing back must not reach outside the copper that was allowed.
    let mut o = Overlay::<i32>::new(256);
    o.add_source(&grown, ShapeType::Subject);
    o.add_source(shapes, ShapeType::Clip);
    o.overlay(OverlayRule::Intersect, FillRule::NonZero)
}

fn to_polygons(shapes: &Shapes) -> Vec<PourPolygon> {
    let ring = |c: &Contour| -> Vec<[f64; 2]> {
        c.iter()
            .map(|&p| {
                let v = millimetres(p);
                [v.x, v.y]
            })
            .collect()
    };
    shapes
        .iter()
        .filter(|s| s.first().is_some_and(|c| c.len() >= 3))
        .map(|s| PourPolygon {
            outer: ring(&s[0]),
            holes: s[1..].iter().filter(|c| c.len() >= 3).map(ring).collect(),
        })
        .collect()
}

#[inline]
fn point_segment_sq(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    if len2 < 1e-18 {
        let ex = p.x - a.x;
        let ey = p.y - a.y;
        return ex * ex + ey * ey;
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0);
    let ex = p.x - (a.x + t * dx);
    let ey = p.y - (a.y + t * dy);
    ex * ex + ey * ey
}

fn point_segment(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    point_segment_sq(p, a, b).sqrt()
}

/// Shortest distance between two segments, and a point near where it occurs.
fn segment_segment(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> (f64, Vec2) {
    let cross = |o: Vec2, p: Vec2, q: Vec2| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let (d1, d2) = (cross(a, b, c), cross(a, b, d));
    let (d3, d4) = (cross(c, d, a), cross(c, d, b));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        let t = d1 / (d1 - d2);
        return (0.0, Vec2::new(c.x + (d.x - c.x) * t, c.y + (d.y - c.y) * t));
    }
    let mut best_sq = point_segment_sq(a, c, d);
    let mut best_pt = a;
    let s1 = point_segment_sq(b, c, d);
    if s1 < best_sq {
        best_sq = s1;
        best_pt = b;
    }
    let s2 = point_segment_sq(c, a, b);
    if s2 < best_sq {
        best_sq = s2;
        best_pt = c;
    }
    let s3 = point_segment_sq(d, a, b);
    if s3 < best_sq {
        best_sq = s3;
        best_pt = d;
    }
    (best_sq.sqrt(), best_pt)
}

impl Rounded {
    fn sides(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
        let n = self.core.len();
        (0..n).map(move |i| (self.core[i], self.core[(i + 1) % n]))
    }

    /// Distance from this copper's edge to the line from `a` to `b`; negative when they overlap.
    pub(crate) fn distance_to_line(&self, a: Vec2, b: Vec2) -> f64 {
        if self.core.len() > 2 && crate::autorouter::point_in_polygon(a, &self.core) {
            return -self.radius;
        }
        self.sides().map(|(c, d)| segment_segment(a, b, c, d).0).fold(f64::INFINITY, f64::min) - self.radius
    }

    /// Distance between the edges of two pieces of copper; negative when they overlap.
    pub(crate) fn gap_to(&self, other: &Rounded) -> f64 {
        let inside = other.core.len() > 2 && crate::autorouter::point_in_polygon(self.core[0], &other.core);
        let apart = other.sides().map(|(a, b)| self.distance_to_line(a, b)).fold(f64::INFINITY, f64::min);
        if inside { -self.radius - other.radius } else { apart - other.radius }
    }
}

/// Distance from an item's copper to the nearest pour copper (negative when they overlap).
fn item_to_polygon(item: &CopperItem, poly: &PourPolygon) -> f64 {
    if item.points.iter().any(|&p| poly.contains(p)) {
        return -item.radius;
    }
    let (ix0, iy0, ix1, iy1) = item.bounds;
    let mut best = f64::INFINITY;
    for (a, b) in poly.edges() {
        if item.core_contains(a) {
            return -item.radius;
        }
        if best.is_finite()
            && (a.x.max(b.x) < ix0 - best
                || a.x.min(b.x) > ix1 + best
                || a.y.max(b.y) < iy0 - best
                || a.y.min(b.y) > iy1 + best)
        {
            continue;
        }
        for (c, d) in item.segments() {
            best = best.min(segment_segment(a, b, c, d).0);
        }
    }
    best - item.radius
}

/// Fast threshold check equivalent to `item_to_polygon(item, poly) <= max_gap`.
fn item_within_polygon(
    item: &CopperItem,
    poly: &PourPolygon,
    idx: &EdgeIndex,
    poly_bounds: (f64, f64, f64, f64),
    max_gap: f64,
) -> bool {
    let m = item.radius + max_gap;
    if m < 0.0 {
        return false;
    }
    let (ix0, iy0, ix1, iy1) = item.bounds;
    if ix1 + m < poly_bounds.0
        || poly_bounds.2 + m < ix0
        || iy1 + m < poly_bounds.1
        || poly_bounds.3 + m < iy0
    {
        return false;
    }
    if item.points.iter().any(|&p| {
        p.x >= poly_bounds.0
            && p.x <= poly_bounds.2
            && p.y >= poly_bounds.1
            && p.y <= poly_bounds.3
            && idx.contains(p)
    }) {
        return true;
    }
    for (a, b) in poly.edges() {
        if a.x.max(b.x) < ix0 - m
            || a.x.min(b.x) > ix1 + m
            || a.y.max(b.y) < iy0 - m
            || a.y.min(b.y) > iy1 + m
        {
            continue;
        }
        if item.core_contains(a) {
            return true;
        }
        for (c, d) in item.segments() {
            if segment_segment(a, b, c, d).0 <= m {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------------------------------------
// Pour resolution
// ---------------------------------------------------------------------------------------------------------

struct ZoneJob {
    id: String,
    net: String,
    layer: CopperLayer,
    outline: Vec<Vec2>,
    clearance_mm: f64,
    thermal_spokes: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedCopper {
    pub pours: Vec<ResolvedPour>,
    pub unresolved: Vec<CopperFinding>,
}

impl ResolvedCopper {
    pub fn on_layer(&self, layer: CopperLayer) -> impl Iterator<Item = &ResolvedPour> {
        self.pours.iter().filter(move |p| p.layer == layer)
    }
}

fn unresolved(layer: Option<CopperLayer>, net: &str, detail: String) -> CopperFinding {
    CopperFinding {
        kind: CopperFindingKind::Unresolved,
        layer,
        nets: if net.is_empty() { Vec::new() } else { vec![net.to_string()] },
        at_mm: None,
        detail,
    }
}

pub(crate) fn net_clearance(circuit: &Circuit, net: &str) -> f64 {
    let rules = &circuit.routing.net_rules;
    rules
        .get(net)
        .or_else(|| rules.iter().find(|(k, _)| k.eq_ignore_ascii_case(net)).map(|(_, r)| r))
        .and_then(|r| r.clearance_mm)
        .filter(|c| c.is_finite())
        .unwrap_or(0.0)
}

/// Anything whose size or position is missing or far beyond a real board, which no clearance can be cut around.
fn unusable_geometry(circuit: &Circuit, items: &[CopperItem]) -> Option<String> {
    let ok = |v: f64| v.is_finite() && v.abs() < 10_000.0;
    let b = &circuit.board;
    if !ok(b.width_mm) || !ok(b.height_mm) || b.outline.iter().flatten().any(|&v| !ok(v)) {
        return Some("the board".into());
    }
    if let Some(i) = items.iter().find(|i| !ok(i.radius) || i.points.iter().any(|p| !ok(p.x) || !ok(p.y))) {
        return Some(i.label.clone());
    }
    let boxes = b
        .cutouts
        .iter()
        .map(|c| (&c.id, c.center_mm, c.width_mm, c.height_mm))
        .chain(b.keepouts.iter().map(|k| (&k.id, k.center_mm, k.width_mm, k.height_mm)))
        .chain(b.mounting_holes.iter().map(|h| (&h.id, h.position_mm, h.drill_mm, h.pad_mm)));
    boxes
        .into_iter()
        .find(|(_, c, w, h)| ![c.x, c.y, *w, *h].into_iter().all(ok))
        .map(|(id, ..)| id.clone())
}

/// Resolves every pour on the board into the copper that will be etched.
pub fn resolve_pours(circuit: &Circuit) -> ResolvedCopper {
    resolve_pours_on(circuit, &LAYERS)
}

pub(crate) fn resolve_pours_on(circuit: &Circuit, layers: &[CopperLayer]) -> ResolvedCopper {
    let mut out = ResolvedCopper::default();
    let board = &circuit.board;
    if board.zones.is_empty() && !board.gnd_copper_pour {
        return out;
    }
    let rules = resolve_design_rules_for_circuit(circuit);
    let items = copper_items(circuit);
    if let Some(what) = unusable_geometry(circuit, &items) {
        out.unresolved.push(unresolved(None, "", format!("No pour could be resolved, because {what} has no usable size or position.")));
        return out;
    }

    for &layer in layers {
        // Highest priority first; zones of equal priority keep the order they were declared in.
        let mut zones: Vec<&CopperZone> = board.zones.iter().filter(|z| z.layer == layer).collect();
        zones.sort_by_key(|z| std::cmp::Reverse(z.priority));
        let mut jobs: Vec<ZoneJob> = Vec::new();
        for z in zones {
            let finite = z.outline.iter().flatten().all(|v| v.is_finite() && v.abs() < 10_000.0);
            if z.outline.len() < 3 || !finite || !z.clearance_mm.is_finite() {
                out.unresolved.push(unresolved(
                    Some(layer),
                    &z.net,
                    format!("Zone {} has no usable outline or clearance, so it was left out.", z.id),
                ));
                continue;
            }
            jobs.push(ZoneJob {
                id: z.id.clone(),
                net: z.net.clone(),
                layer,
                outline: z.outline.iter().map(|p| Vec2::new(p[0], p[1])).collect(),
                clearance_mm: z.clearance_mm,
                thermal_spokes: z.thermal_spokes,
            });
        }
        if layer == CopperLayer::Bottom && board.gnd_copper_pour {
            match ground_net(circuit) {
                Some(net) => jobs.push(ZoneJob {
                    id: GND_POUR_ZONE_ID.into(),
                    net,
                    layer,
                    outline: board_outline(board),
                    clearance_mm: GND_POUR_CLEARANCE_MM,
                    thermal_spokes: true,
                }),
                None => out.unresolved.push(unresolved(
                    Some(layer),
                    "",
                    "The ground pour is on, but the board has no single ground net to give it to, so it was left out."
                        .into(),
                )),
            }
        }
        for i in 0..jobs.len() {
            let pour = resolve_zone(circuit, &rules, &items, &jobs, i);
            if pour.polygons.is_empty() {
                out.unresolved.push(unresolved(
                    Some(layer),
                    &pour.net,
                    format!("Zone {} has no copper left once other nets are cleared.", pour.id),
                ));
            } else if !pour.connected {
                out.unresolved.push(unresolved(
                    Some(layer),
                    &pour.net,
                    format!("Zone {} joins no pad, via or trace of net '{}', so its copper floats.", pour.id, pour.net),
                ));
            }
            out.pours.push(pour);
        }
    }
    out
}

fn resolve_zone(
    circuit: &Circuit,
    rules: &DesignRules,
    items: &[CopperItem],
    jobs: &[ZoneJob],
    index: usize,
) -> ResolvedPour {
    let job = &jobs[index];
    let board = &circuit.board;
    let base_clearance = job
        .clearance_mm
        .max(rules.min_clearance_mm)
        .max(net_clearance(circuit, &job.net));
    let edge = rules.min_edge_clearance_mm.max(0.0) + GRID_GUARD_MM;

    let mut result = ResolvedPour {
        id: job.id.clone(),
        net: job.net.clone(),
        layer: job.layer,
        clearance_mm: base_clearance,
        thermal_spokes: job.thermal_spokes,
        polygons: Vec::new(),
        removed_islands: 0,
        connected: false,
    };

    // 1. Everything this zone has to stay away from.
    let outline = board_outline(board);
    let mut cuts: Vec<Contour> = Vec::new();
    stroke_cuts(&outline, edge, true, &mut cuts);
    for cut in &board.cutouts {
        let r = rect(cut.center_mm, cut.width_mm * 0.5, cut.height_mm * 0.5);
        cuts.push(ccw(&r));
        stroke_cuts(&r, edge, true, &mut cuts);
    }
    for k in &board.keepouts {
        if matches!(k.kind, KeepoutKind::RfAntenna | KeepoutKind::CopperKeepout) {
            let m = base_clearance + GRID_GUARD_MM;
            cuts.push(ccw(&rect(k.center_mm, k.width_mm * 0.5 + m, k.height_mm * 0.5 + m)));
        }
    }
    for h in mounting_holes(board) {
        cuts.push(capsule(h.position_mm, h.position_mm, h.keepout_mm * 0.5 + base_clearance + GRID_GUARD_MM));
    }
    let mut own: Vec<&CopperItem> = Vec::new();
    for item in items.iter().filter(|i| i.on(job.layer)) {
        if item.net == job.net {
            own.push(item);
            continue;
        }
        let c = base_clearance.max(net_clearance(circuit, &item.net)) + GRID_GUARD_MM;
        item.grown(c, &mut cuts);
    }
    for hi in jobs[..index].iter().filter(|z| z.net != job.net) {
        let c = base_clearance.max(hi.clearance_mm).max(net_clearance(circuit, &hi.net)) + GRID_GUARD_MM;
        cuts.push(ccw(&hi.outline));
        stroke_cuts(&hi.outline, c, true, &mut cuts);
    }

    let on_board = combine(&vec![vec![ccw(&job.outline)]], &[ccw(&outline)], OverlayRule::Intersect);
    let allowed = combine(&on_board, &cuts, OverlayRule::Difference);

    // 2. Relief gaps around the zone's own pads, then drop slivers.
    let gap = base_clearance;
    let thermal: Vec<&CopperItem> = own
        .iter()
        .copied()
        .filter(|i| job.thermal_spokes && i.takes_thermal())
        .collect();
    let plane = if thermal.is_empty() {
        allowed.clone()
    } else {
        let mut relief: Vec<Contour> = Vec::new();
        for pad in &thermal {
            pad.grown(gap, &mut relief);
        }
        combine(&allowed, &relief, OverlayRule::Difference)
    };
    let plane = drop_narrow_copper(&plane, MIN_POUR_WIDTH_MM.max(rules.min_trace_width_mm));

    // 3. Spokes, only where one fits whole and lands on the plane.
    let mut spokes: Vec<Contour> = Vec::new();
    if !thermal.is_empty() && !plane.is_empty() {
        let plane_mm = EdgeIndex::new(&to_polygons(&plane));
        let allowed_mm = EdgeIndex::new(&to_polygons(&allowed));
        for pad in &thermal {
            let straight = fit_spokes(pad, gap, 0.0, &plane_mm, &allowed_mm);
            let chosen = if straight.len() < 2 {
                let turned = fit_spokes(pad, gap, 45.0, &plane_mm, &allowed_mm);
                if turned.len() > straight.len() { turned } else { straight }
            } else {
                straight
            };
            spokes.extend(chosen.iter().map(|s| ccw(s)));
        }
    }
    let copper = if spokes.is_empty() {
        plane
    } else {
        // Clip the spokes back to the allowed area, so that no rounding can carry them into a gap.
        let mut o = Overlay::<i32>::new(256);
        o.add_source(&spokes, ShapeType::Subject);
        o.add_source(&allowed, ShapeType::Clip);
        let spokes = o.overlay(OverlayRule::Intersect, FillRule::NonZero);
        let mut o = Overlay::<i32>::new(256);
        o.add_source(&plane, ShapeType::Subject);
        o.add_source(&spokes, ShapeType::Clip);
        o.overlay(OverlayRule::Union, FillRule::NonZero)
    };

    // 4. Keep the pieces that reach the zone's own net. If none does, keep the shape so that the pour is
    //    visible, and let the audit report it as floating.
    let (joined, islands): (Vec<PourPolygon>, Vec<PourPolygon>) = to_polygons(&copper)
        .into_iter()
        .partition(|poly| {
            let pb = poly.bounds();
            let idx = EdgeIndex::new(std::slice::from_ref(poly));
            own.iter().any(|i| item_within_polygon(i, poly, &idx, pb, -MIN_JOIN_MM))
        });
    result.connected = !joined.is_empty();
    if result.connected {
        result.removed_islands = islands.len();
        result.polygons = joined;
    } else {
        result.polygons = islands;
    }
    result
}

fn fit_spokes(pad: &CopperItem, gap: f64, turn_deg: f64, plane: &EdgeIndex, allowed: &EdgeIndex) -> Vec<Vec<Vec2>> {
    let at = |deg: f64, along: f64, across: f64| Vec2::new(along, across).rotate_deg(deg).add(pad.at);
    // How far out the edge of the copper, grown by `grow`, is in a direction. A pad has one edge each way.
    let edge = |deg: f64, grow: f64| {
        let (mut inside, mut outside) = (0.0, 1.0);
        while pad.distance_to(at(deg, outside, 0.0)) < grow {
            outside *= 2.0;
        }
        for _ in 0..40 {
            let middle = (inside + outside) * 0.5;
            if pad.distance_to(at(deg, middle, 0.0)) < grow { inside = middle } else { outside = middle }
        }
        outside
    };
    let narrowest = edge(pad.turn_deg, 0.0).min(edge(pad.turn_deg + 90.0, 0.0));
    let half = (THERMAL_SPOKE_WIDTH_MM * 0.5).min(narrowest * 0.8);
    (0..4)
        .map(|q| pad.turn_deg + turn_deg + 90.0 * q as f64)
        .filter_map(|deg| {
            let near = edge(deg, 0.0);
            let reach = edge(deg, gap) + THERMAL_SPOKE_OVERLAP_MM;
            // The far end sits on the plane, and both sides stay clear of other nets the whole way.
            let lands = [-half, 0.0, half].iter().all(|&s| plane.contains(at(deg, reach - 0.02, s)));
            let steps = ((reach - near) / 0.05).ceil() as usize;
            let fits = lands
                && (0..=steps).all(|k| {
                    let along = near + (reach - near) * k as f64 / steps as f64;
                    allowed.contains(at(deg, along, -half)) && allowed.contains(at(deg, along, half))
                });
            fits.then(|| vec![at(deg, 0.0, -half), at(deg, reach, -half), at(deg, reach, half), at(deg, 0.0, half)])
        })
        .collect()
}

/// Point-in-copper test over many edges, bucketed by height.
struct EdgeIndex {
    y0: f64,
    rows: Vec<Vec<(Vec2, Vec2)>>,
}

impl EdgeIndex {
    const ROW_MM: f64 = 0.5;

    fn new(polys: &[PourPolygon]) -> Self {
        let edges: Vec<(Vec2, Vec2)> = polys.iter().flat_map(|p| p.edges()).collect();
        let (y0, y1) = edges.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), (a, b)| {
            (lo.min(a.y).min(b.y), hi.max(a.y).max(b.y))
        });
        let count = if edges.is_empty() { 0 } else { ((y1 - y0) / Self::ROW_MM) as usize + 1 };
        let mut rows = vec![Vec::new(); count];
        for (a, b) in edges {
            let lo = ((a.y.min(b.y) - y0) / Self::ROW_MM) as usize;
            let hi = ((a.y.max(b.y) - y0) / Self::ROW_MM) as usize;
            for row in rows.iter_mut().take(hi + 1).skip(lo) {
                row.push((a, b));
            }
        }
        Self { y0, rows }
    }

    fn contains(&self, p: Vec2) -> bool {
        if p.y < self.y0 {
            return false;
        }
        let Some(row) = self.rows.get(((p.y - self.y0) / Self::ROW_MM) as usize) else {
            return false;
        };
        let mut inside = false;
        for (a, b) in row {
            if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        inside
    }
}

// ---------------------------------------------------------------------------------------------------------
// Audit
// ---------------------------------------------------------------------------------------------------------

struct Union(Vec<usize>);

impl Union {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Closest approach found so far between two pieces of copper on one layer.
struct Near {
    gap: f64,
    at: Vec2,
}

/// Checks all copper on the board net by net.
pub fn audit_copper(circuit: &Circuit) -> CopperAudit {
    audit_resolved_copper(circuit, &resolve_pours(circuit))
}

pub fn audit_resolved_copper(circuit: &Circuit, resolved: &ResolvedCopper) -> CopperAudit {
    let rules = resolve_design_rules_for_circuit(circuit);
    let items = copper_items(circuit);
    let mut findings: Vec<CopperFinding> = resolved.unresolved.clone();
    if let Err(e) = crate::cam::preflight_cam_export(circuit) {
        findings.push(unresolved(None, "", e.to_string()));
    }

    // Pieces: every item once (a via or plated pad is one piece through all layers), then every pour polygon.
    struct Piece<'a> {
        net: &'a str,
        label: String,
        clearance: f64,
        poly: Option<&'a PourPolygon>,
        /// Part whose pad this is.
        part: Option<&'a str>,
    }
    let part_of = |i: &'_ CopperItem| {
        let pad = i.kind == ItemKind::Pad;
        circuit.components.iter().filter(|_| pad).map(|c| c.id.as_str()).find(|id| i.label.strip_prefix(id).is_some_and(|rest| rest.starts_with(['.', ' '])))
    };
    let own_gap = circuit.constraints.as_ref().and_then(|c| c.min_clearance_mm).unwrap_or(WITHIN_PART_MM).min(rules.min_clearance_mm);
    let mut pieces: Vec<Piece> = items
        .iter()
        .map(|i| Piece {
            net: &i.net,
            label: i.label.clone(),
            clearance: net_clearance(circuit, &i.net).max(rules.min_clearance_mm),
            poly: None,
            part: part_of(i),
        })
        .collect();
    let mut poly_layers: Vec<(usize, CopperLayer)> = Vec::new();
    for pour in &resolved.pours {
        for poly in &pour.polygons {
            poly_layers.push((pieces.len(), pour.layer));
            pieces.push(Piece {
                net: &pour.net,
                label: format!("zone {}", pour.id),
                clearance: pour.clearance_mm.max(net_clearance(circuit, &pour.net)),
                poly: Some(poly),
                part: None,
            });
        }
    }

    let mut joined = Union((0..pieces.len()).collect());
    let mut shorts: BTreeMap<(String, String), (CopperLayer, Vec2, String, usize)> = BTreeMap::new();
    let mut tight: BTreeMap<(String, String), (CopperLayer, Vec2, f64, f64, usize)> = BTreeMap::new();

    for layer in LAYERS {
        // Every piece on this layer as round-ended segments.
        let mut segs: Vec<(usize, Vec2, Vec2, f64)> = Vec::new();
        for (i, item) in items.iter().enumerate().filter(|(_, i)| i.on(layer)) {
            segs.extend(item.segments().map(|(a, b)| (i, a, b, item.radius)));
        }
        let polys: Vec<usize> = poly_layers.iter().filter(|(_, l)| *l == layer).map(|(i, _)| *i).collect();
        for &p in &polys {
            if let Some(poly) = pieces[p].poly {
                segs.extend(poly.edges().map(|(a, b)| (p, a, b, 0.0)));
            }
        }
        let reach = pieces.iter().map(|p| p.clearance).fold(0.0, f64::max);

        let mut near: BTreeMap<(usize, usize), Near> = BTreeMap::new();
        for_each_close_pair(&segs, reach, |s, t| {
            let (i, a, b, ra) = segs[s];
            let (j, c, d, rb) = segs[t];
            if i == j {
                return;
            }
            let (dist, at) = segment_segment(a, b, c, d);
            let gap = dist - ra - rb;
            let e = near.entry((i.min(j), i.max(j))).or_insert(Near { gap: f64::INFINITY, at });
            if gap < e.gap {
                *e = Near { gap, at };
            }
        });
        // Copper wholly inside the filled middle of a pad touches no side of it.
        for (i, pad) in items.iter().enumerate().filter(|(_, i)| i.filled && i.on(layer)) {
            let (px0, py0, px1, py1) = pad.bounds;
            for (j, item) in items.iter().enumerate().filter(|(j, o)| *j != i && o.on(layer)) {
                let (ix0, iy0, ix1, iy1) = item.bounds;
                if ix1 < px0 || px1 < ix0 || iy1 < py0 || py1 < iy0 {
                    continue;
                }
                if let Some(&p) = item.points.iter().find(|&&p| pad.core_contains(p)) {
                    near.insert((i.min(j), i.max(j)), Near { gap: -pad.radius - item.radius, at: p });
                }
            }
        }
        // An item wholly inside pour copper touches no edge of it.
        for &p in &polys {
            let Some(poly) = pieces[p].poly else { continue };
            let pb = poly.bounds();
            let idx = EdgeIndex::new(std::slice::from_ref(poly));
            for (i, item) in items.iter().enumerate().filter(|(_, i)| i.on(layer)) {
                let pt = item.points[0];
                if pt.x >= pb.0 && pt.x <= pb.2 && pt.y >= pb.1 && pt.y <= pb.3 && idx.contains(pt) {
                    near.insert((i, p), Near { gap: -item.radius, at: pt });
                }
            }
        }

        for ((i, j), n) in near {
            let (p, q) = (&pieces[i], &pieces[j]);
            if p.net == q.net {
                if n.gap <= -MIN_JOIN_MM {
                    joined.join(i, j);
                }
                continue;
            }
            let (first, second) = if p.net <= q.net { (p, q) } else { (q, p) };
            let key = (first.net.to_string(), second.net.to_string());
            let need = match p.part {
                Some(_) if p.part == q.part => net_clearance(circuit, p.net).max(net_clearance(circuit, q.net)).max(own_gap),
                _ => p.clearance.max(q.clearance),
            };
            if n.gap <= 1e-6 {
                let what = format!("{} and {}", first.label, second.label);
                shorts.entry(key).and_modify(|e| e.3 += 1).or_insert((layer, n.at, what, 1));
            } else if n.gap < need - 1e-3 {
                tight
                    .entry(key)
                    .and_modify(|e| {
                        e.4 += 1;
                        if n.gap < e.2 {
                            (e.0, e.1, e.2, e.3) = (layer, n.at, n.gap, need);
                        }
                    })
                    .or_insert((layer, n.at, n.gap, need, 1));
            }
        }
    }

    // Two leads that are one piece of metal inside the part.
    for (i, item) in items.iter().enumerate() {
        if let Some(other) = item.joined_inside.as_ref().and_then(|l| items.iter().position(|o| o.label == *l)) {
            joined.join(i, other);
        }
    }

    // Insulated jumper wires join the pads at their two ends, whatever they pass over.
    for t in circuit.traces.iter().filter(|t| is_jumper_wire(circuit.board.style, t.layer)) {
        let (Some(&a), Some(&b)) = (t.points_mm.first(), t.points_mm.last()) else { continue };
        let pad = |p: Vec2| items.iter().position(|i| i.net == t.net_name && i.takes_thermal() && i.distance_to(p) < 0.0);
        if let (Some(i), Some(j)) = (pad(a), pad(b)) {
            joined.join(i, j);
        }
    }

    let place = |p: Vec2| Some([(p.x * 1000.0).round() / 1000.0, (p.y * 1000.0).round() / 1000.0]);
    let more = |n: usize| if n > 1 { format!(" ({n} places)") } else { String::new() };
    for ((a, b), (layer, at, what, n)) in &shorts {
        findings.push(CopperFinding {
            kind: CopperFindingKind::Short,
            layer: Some(*layer),
            nets: vec![a.clone(), b.clone()],
            at_mm: place(*at),
            detail: format!("Nets '{a}' and '{b}' touch: {what}{}.", more(*n)),
        });
    }

    // Open nets: component pads and testpoints of one net that no copper joins.
    let mut groups: BTreeMap<&str, BTreeMap<usize, Vec<&str>>> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        if item.takes_thermal() && !item.net.starts_with("(no net) ") {
            let root = joined.root(i);
            groups.entry(&item.net).or_default().entry(root).or_default().push(&item.label);
        }
    }
    for (net, parts) in &groups {
        if parts.len() > 1 {
            // Name the smaller pieces: those are the pads that were missed.
            let largest = parts.iter().max_by_key(|(_, v)| v.len()).map(|(k, _)| *k);
            let missed: Vec<&str> = parts
                .iter()
                .filter(|(k, _)| Some(**k) != largest)
                .flat_map(|(_, v)| v.iter().copied())
                .collect();
            let shown = missed.iter().take(6).copied().collect::<Vec<_>>().join(", ");
            let rest = missed.len().saturating_sub(6);
            findings.push(CopperFinding {
                kind: CopperFindingKind::OpenNet,
                layer: None,
                nets: vec![net.to_string()],
                at_mm: None,
                detail: format!(
                    "Net '{net}' is in {} separate pieces. Not joined to the rest: {shown}{}.",
                    parts.len(),
                    if rest > 0 { format!(" and {rest} more") } else { String::new() }
                ),
            });
        }
    }

    // A plated hole's ring is in `items`, so anything that reaches the hole is already a short.
    for hole in mounting_holes(&circuit.board).iter().filter(|h| h.ring_mm <= h.drill_mm) {
        let drill_r = hole.drill_mm * 0.5;
        let disc = CopperItem {
            net: String::new(),
            label: String::new(),
            kind: ItemKind::Pad,
            layers: Vec::new(),
            points: vec![hole.position_mm],
            bounds: (hole.position_mm.x, hole.position_mm.y, hole.position_mm.x, hole.position_mm.y),
            radius: drill_r,
            filled: false,
            at: hole.position_mm,
            turn_deg: 0.0,
            joined_inside: None,
        };
        let mut hit: BTreeSet<&str> = items
            .iter()
            .filter(|i| i.distance_to(hole.position_mm) < drill_r)
            .map(|i| i.net.as_str())
            .collect();
        for pour in &resolved.pours {
            if pour.polygons.iter().any(|p| item_to_polygon(&disc, p) < 0.0) {
                hit.insert(&pour.net);
            }
        }
        if !hit.is_empty() {
            findings.push(CopperFinding {
                kind: CopperFindingKind::HoleThroughCopper,
                layer: None,
                nets: hit.iter().map(|s| s.to_string()).collect(),
                at_mm: place(hole.position_mm),
                detail: format!("Mounting hole {} is drilled through copper.", hole.label),
            });
        }
    }

    for spec in &circuit.board.layer_stackup {
        let plane = matches!(spec.role, LayerRole::GroundPlane | LayerRole::PowerPlane);
        let Some(net) = spec.net.as_deref().filter(|n| plane && !n.trim().is_empty()) else { continue };
        if !resolved.on_layer(spec.name).any(|p| p.net.eq_ignore_ascii_case(net)) {
            findings.push(unresolved(
                Some(spec.name),
                net,
                format!("Layer {:?} is declared as a plane for '{net}', but no zone fills it.", spec.name),
            ));
        }
    }
    findings.extend(
        circuit
            .connectors
            .iter()
            .filter_map(crate::pads::connector_without_pads)
            .map(|why| unresolved(None, "", why)),
    );
    findings.extend(circuit.components.iter().filter_map(|c| {
        let detail = crate::footprints::pad_fault(c)?;
        Some(CopperFinding { at_mm: place(c.position_mm), ..unresolved(Some(CopperLayer::Top), "", detail) })
    }));
    findings.extend(unpowered_chips(circuit).into_iter().map(|(net, detail)| unresolved(None, &net, detail)));
    findings.extend(hole_faults(circuit).into_iter().map(|(at, detail)| CopperFinding {
        kind: CopperFindingKind::HoleFault,
        layer: None,
        nets: Vec::new(),
        at_mm: at.and_then(place),
        detail,
    }));

    for ((a, b), (layer, at, gap, need, n)) in &tight {
        findings.push(CopperFinding {
            kind: CopperFindingKind::Clearance,
            layer: Some(*layer),
            nets: vec![a.clone(), b.clone()],
            at_mm: place(*at),
            detail: format!("Nets '{a}' and '{b}' are {gap:.3} mm apart, under the {need:.2} mm rule{}.", more(*n)),
        });
    }

    let count = |k: &[CopperFindingKind]| findings.iter().filter(|f| k.contains(&f.kind)).count();
    use CopperFindingKind as K;
    CopperAudit {
        passed: findings.is_empty(),
        shorts: count(&[K::Short, K::HoleThroughCopper]),
        open_nets: count(&[K::OpenNet]),
        unresolved: count(&[K::Unresolved]),
        clearance_faults: count(&[K::Clearance]),
        hole_faults: count(&[K::HoleFault]),
        findings,
    }
}

/// Chips with a supply pin that no source, connector or other part feeds: the net and one sentence each.
/// The same goes for other pins a chip can't work without, such as a converter's switch and feedback pins.
fn unpowered_chips(circuit: &Circuit) -> Vec<(String, String)> {
    let needed: Vec<(Vec<String>, Vec<String>)> = circuit.components.iter().map(crate::footprints::needed_pins).collect();
    let mut fed: BTreeSet<&str> = circuit.connectors.iter().flat_map(|c| &c.pins).map(|p| p.net.trim()).collect();
    for (comp, (supply, _)) in circuit.components.iter().zip(&needed) {
        fed.extend(comp.pins.iter().filter(|p| !supply.contains(&p.name)).map(|p| p.net_name.as_str()));
    }
    fed.remove("");
    // How many pins and connector pins are on a net.
    let ends = |net: &str| {
        let pins = circuit.components.iter().flat_map(|c| &c.pins).filter(|p| p.net_name == net).count();
        pins + circuit.connectors.iter().flat_map(|c| &c.pins).filter(|p| p.net.trim() == net).count()
    };
    let mut out = Vec::new();
    for (comp, (supply, needs)) in circuit.components.iter().zip(&needed) {
        for pin in comp.pins.iter().filter(|p| needs.contains(&p.name) && (p.net_name.is_empty() || ends(&p.net_name) < 2)) {
            let why = match pin.net_name.as_str() {
                "" => "has no net".to_string(),
                net => format!("is alone on net '{net}'"),
            };
            let part = if comp.part_number.is_empty() { comp.id.clone() } else { format!("{} ({})", comp.id, comp.part_number) };
            out.push((pin.net_name.clone(), format!("{part} can't work as wired: its pin {} {why}.", pin.name)));
        }
        for pin in comp.pins.iter().filter(|p| supply.contains(&p.name) && !fed.contains(p.net_name.as_str())) {
            let why = match pin.net_name.as_str() {
                "" => "has no net".to_string(),
                net => format!("is on net '{net}', which nothing else feeds"),
            };
            out.push((pin.net_name.clone(), format!("{} gets no power: its supply pin {} {why}.", comp.id, pin.name)));
        }
    }
    out
}

/// Holes that can't be drilled as the design means them, and differences between the drill files and the design.
fn hole_faults(circuit: &Circuit) -> Vec<(Option<Vec2>, String)> {
    let holes = board_holes(circuit);
    if holes.iter().any(|h| ![h.position_mm.x, h.position_mm.y, h.drill_mm].iter().all(|v| v.is_finite() && v.abs() < 10_000.0)) {
        return vec![(None, "A hole has no usable size or position.".into())];
    }
    let mut out = Vec::new();
    for h in &holes {
        if h.drill_mm < 0.001 {
            out.push((Some(h.position_mm), format!("The hole of {} has no size.", h.label)));
        } else if h.plated && h.ring_mm <= h.drill_mm {
            out.push((
                Some(h.position_mm),
                format!("The plated hole of {} is {:.2} mm wide and has no copper ring around it.", h.label, h.drill_mm),
            ));
        }
    }
    let discs: Vec<(usize, Vec2, Vec2, f64)> =
        holes.iter().enumerate().map(|(i, h)| (i, h.position_mm, h.position_mm, h.drill_mm.max(0.0) * 0.5)).collect();
    let mut overlaps: BTreeSet<(usize, usize)> = BTreeSet::new();
    for_each_close_pair(&discs, 0.0, |s, t| {
        let ((i, a, _, ra), (j, b, _, rb)) = (discs[s], discs[t]);
        if a.dist(b) < ra + rb {
            overlaps.insert((i.min(j), i.max(j)));
        }
    });
    for (i, j) in overlaps {
        let (a, b) = (&holes[i], &holes[j]);
        out.push((Some(a.position_mm), format!("The holes of {} and {} cut into each other.", a.label, b.label)));
    }

    let differences = crate::pads::check_drill_files(
        circuit,
        &crate::cam::export_excellon_drill(circuit),
        crate::cam::export_excellon_drill_unplated(circuit).as_deref(),
    );
    const SHOWN: usize = 12;
    let more = differences.len().saturating_sub(SHOWN);
    out.extend(differences.into_iter().take(SHOWN).map(|d| (None, format!("Drill check: {d}."))));
    if more > 0 {
        out.push((None, format!("Drill check: {more} more holes differ.")));
    }
    out
}

/// Calls `f` for every pair of segments whose copper could be within `reach` of each other.
fn for_each_close_pair(segs: &[(usize, Vec2, Vec2, f64)], reach: f64, mut f: impl FnMut(usize, usize)) {
    if segs.len() < 2 {
        return;
    }
    const CELL_MM: f64 = 1.0;
    let cell = |v: f64| (v / CELL_MM).floor() as i32;
    let mut boxes = Vec::with_capacity(segs.len());
    let (mut cx_min, mut cy_min) = (i32::MAX, i32::MAX);
    let (mut cx_max, mut cy_max) = (i32::MIN, i32::MIN);
    for &(_, a, b, r) in segs {
        let m = r + reach * 0.5 + 1e-6;
        let bx = (a.x.min(b.x) - m, a.y.min(b.y) - m, a.x.max(b.x) + m, a.y.max(b.y) + m);
        cx_min = cx_min.min(cell(bx.0));
        cx_max = cx_max.max(cell(bx.2));
        cy_min = cy_min.min(cell(bx.1));
        cy_max = cy_max.max(cell(bx.3));
        boxes.push(bx);
    }

    let nx = (cx_max as i64 - cx_min as i64 + 1) as usize;
    let ny = (cy_max as i64 - cy_min as i64 + 1) as usize;
    let use_grid = nx.checked_mul(ny).is_some_and(|n| n <= 250_000);

    if use_grid {
        let mut grid: Vec<Vec<u32>> = vec![Vec::new(); nx * ny];
        for (k, &bx) in boxes.iter().enumerate() {
            let x0 = (cell(bx.0) - cx_min) as usize;
            let x1 = (cell(bx.2) - cx_min) as usize;
            let y0 = (cell(bx.1) - cy_min) as usize;
            let y1 = (cell(bx.3) - cy_min) as usize;
            for ix in x0..=x1 {
                let col = ix * ny;
                for iy in y0..=y1 {
                    grid[col + iy].push(k as u32);
                }
            }
        }
        for ix in 0..nx {
            let cx = cx_min + ix as i32;
            let col = ix * ny;
            for iy in 0..ny {
                let list = &grid[col + iy];
                if list.len() < 2 {
                    continue;
                }
                let cy = cy_min + iy as i32;
                for (n, &s) in list.iter().enumerate() {
                    let sb = boxes[s as usize];
                    let sp = segs[s as usize].0;
                    for &t in &list[n + 1..] {
                        if sp == segs[t as usize].0 {
                            continue;
                        }
                        let tb = boxes[t as usize];
                        if sb.0 > tb.2 || tb.0 > sb.2 || sb.1 > tb.3 || tb.1 > sb.3 {
                            continue;
                        }
                        // Report each pair once, from the cell that holds the corner of their overlap.
                        if cell(sb.0.max(tb.0)) == cx && cell(sb.1.max(tb.1)) == cy {
                            f(s as usize, t as usize);
                        }
                    }
                }
            }
        }
        return;
    }

    let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    for (k, &bx) in boxes.iter().enumerate() {
        for cx in cell(bx.0)..=cell(bx.2) {
            for cy in cell(bx.1)..=cell(bx.3) {
                cells.entry((cx, cy)).or_default().push(k as u32);
            }
        }
    }
    // Fixed order, so that the same board always gives the same report.
    let mut cells: Vec<_> = cells.into_iter().collect();
    cells.sort_unstable_by_key(|(k, _)| *k);
    for &((cx, cy), ref list) in &cells {
        for (n, &s) in list.iter().enumerate() {
            let sb = boxes[s as usize];
            for &t in &list[n + 1..] {
                if segs[s as usize].0 == segs[t as usize].0 {
                    continue;
                }
                let tb = boxes[t as usize];
                if sb.0 > tb.2 || tb.0 > sb.2 || sb.1 > tb.3 || tb.1 > sb.3 {
                    continue;
                }
                // Report each pair once, from the cell that holds the corner of their overlap.
                if cell(sb.0.max(tb.0)) == cx && cell(sb.1.max(tb.1)) == cy {
                    f(s as usize, t as usize);
                }
            }
        }
    }
}

//! Clearance-aware maze router used by [`super::autoroute_board`].
//!
//! Every conductor on the board (pads, holes, fixed copper and copper this router has already laid)
//! is rasterised into per-class occupancy maps inflated by *half the new track + the required gap*,
//! so a free grid node is, by construction, a legal place for the centre of that track. A* then
//! searches all enabled layers at once, changing layer only where a plated via fits on every layer.
//!
//! When a connection is boxed in by copper that was routed earlier, the search may push through it at
//! a price; the tracks it displaces are lifted and queued again (rip-up and retry). Nothing illegal is
//! ever committed: a connection that still can't be made is returned as a [`Failure`].
//!
//! The search is integer-only, ordered, and bounded by a node budget rather than a clock, so the same
//! board always routes the same way on every machine.

use super::lead_out::lead_out;
use crate::model::Vec2;
use std::collections::{BTreeMap, HashMap, VecDeque};

pub(super) const MAX_LAYERS: usize = 4;
/// Slack under which two measurements count as equal (0.1 µm).
pub(super) const TOL: f64 = 1e-4;
/// Minimum wall between two drilled holes.
const HOLE_TO_HOLE_MM: f64 = 0.25;

const STEP_ORTHO: u32 = 5;
const STEP_DIAG: u32 = 7;
/// Layer multiplier for a net's preferred layer. No layer may be cheaper: the A* bound relies on it.
pub(super) const MULT_PREFERRED: u32 = 4;
const BOUND_WEIGHT: u32 = MULT_PREFERRED;
const ESCAPE_CHECK_AFTER: u32 = 3_000;
const ESCAPE_NODES: usize = 6_000;
const BEND_45: u32 = 10;
const BEND_90: u32 = 45;
const VIA_COST: u32 = 260;
/// Price of pushing through copper that would then have to move, per node, rising each time it does.
/// High enough that a net takes a via or a short detour first; cheaper settings let supply nets fight.
const RIP_COST: u32 = 300;
const RIP_HISTORY_COST: u32 = 300;
/// After this many moves a net has to work round what is there.
const MAX_LIFTS: u32 = 10;

#[derive(Debug, Clone, Copy)]
pub(super) enum Shape {
    Disc { c: Vec2, r: f64 },
    Track { a: Vec2, b: Vec2, r: f64 },
    Rect { min: Vec2, max: Vec2 },
    /// Everything within `r` of a filled four-cornered core, turned any way.
    Pad { core: [Vec2; 4], r: f64 },
}

impl Shape {
    /// Radius of its corners.
    pub(super) fn radius(&self) -> f64 {
        match *self {
            Shape::Disc { r, .. } | Shape::Track { r, .. } | Shape::Pad { r, .. } => r,
            Shape::Rect { .. } => 0.0,
        }
    }
}

/// Copper or mechanical feature the router must stay clear of.
#[derive(Debug, Clone)]
pub(super) struct Obstacle {
    /// What to call it when it is the reason a connection fails.
    pub label: String,
    pub shape: Shape,
    /// Bit `l` set when present on layer `l` (index into `Problem::layer_count`).
    pub layers: u8,
    /// Index into `Problem::nets`, or `None` when it belongs to no routed net.
    pub net: Option<usize>,
    pub clearance: f64,
    /// Pads refuse vias on top of them even on their own net (solder would wick away).
    pub no_via: bool,
}

#[derive(Debug, Clone)]
pub(super) struct Terminal {
    pub label: String,
    pub pos: Vec2,
    /// Largest circle that fits in the pad: how wide a track can be and still land inside it.
    pub radius: f64,
    pub layers: u8,
    /// From the centre to the middle of the sides a lead-out may leave by, the best one first.
    pub ways_out: Vec<Vec2>,
}

/// Track width, gap and via size used for one attempt at a connection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Style {
    pub width: f64,
    pub clearance: f64,
    pub via_outer: f64,
    pub via_drill: f64,
}

#[derive(Debug, Clone)]
pub(super) struct NetTask {
    pub terminals: Vec<Terminal>,
    /// Preferred style first, then the narrower ones the design's rules still allow.
    pub styles: Vec<Style>,
    /// Whether a track may be narrowed to the pad it lands on (false for a declared net width).
    pub may_neck: bool,
    pub min_width: f64,
    /// Narrowest track the board's rules allow at all, for the lead-out of a closely spaced pad.
    pub least_width: f64,
    pub layer_mult: [u32; MAX_LAYERS],
    /// Place one via beside every pad.
    pub stitch: bool,
}

pub(super) struct Problem {
    pub half_w: f64,
    pub half_h: f64,
    /// Custom outline, or empty for the plain rectangle.
    pub outline: Vec<Vec2>,
    /// Milled slots: treated as board edge.
    pub cutouts: Vec<(Vec2, Vec2)>,
    pub edge_clearance: f64,
    pub layer_count: usize,
    pub obstacles: Vec<Obstacle>,
    pub nets: Vec<NetTask>,
    pub manhattan: bool,
    /// Upper bound on A* node expansions for the whole board.
    pub budget: u64,
}

#[derive(Debug, Clone)]
pub(super) struct RoutedTrack {
    pub net: usize,
    pub layer: usize,
    pub width: f64,
    pub points: Vec<Vec2>,
}

#[derive(Debug, Clone)]
pub(super) struct RoutedVia {
    pub net: usize,
    pub pos: Vec2,
    pub outer: f64,
    pub drill: f64,
}

#[derive(Debug, Clone)]
pub(super) struct Failure {
    pub net: usize,
    pub from: usize,
    pub to: usize,
    pub reason: String,
}

#[derive(Debug, Default)]
pub(super) struct Solution {
    pub tracks: Vec<RoutedTrack>,
    pub vias: Vec<RoutedVia>,
    pub failures: Vec<Failure>,
}

// ---------------------------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------------------------

#[inline]
fn point_segment_dist_sq(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ex = p.x - a.x - t * dx;
    let ey = p.y - a.y - t * dy;
    ex * ex + ey * ey
}

pub(super) fn point_segment_dist(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    point_segment_dist_sq(p, a, b).sqrt()
}

pub(super) fn segment_segment_dist(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> f64 {
    let cross = |o: Vec2, p: Vec2, q: Vec2| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    point_segment_dist_sq(a, c, d)
        .min(point_segment_dist_sq(b, c, d))
        .min(point_segment_dist_sq(c, a, b))
        .min(point_segment_dist_sq(d, a, b))
        .sqrt()
}

/// Distance from the line `a`-`b` to a filled four-cornered shape; 0 when they meet.
pub(super) fn core_dist(core: &[Vec2; 4], a: Vec2, b: Vec2) -> f64 {
    if point_in_polygon(a, core) {
        return 0.0;
    }
    (0..4).map(|i| segment_segment_dist(a, b, core[i], core[(i + 1) % 4])).fold(f64::INFINITY, f64::min)
}

fn rect_dist(p: Vec2, min: Vec2, max: Vec2) -> f64 {
    let dx = (min.x - p.x).max(p.x - max.x).max(0.0);
    let dy = (min.y - p.y).max(p.y - max.y).max(0.0);
    dx.hypot(dy)
}

pub(crate) fn point_in_polygon(p: Vec2, poly: &[Vec2]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

impl Problem {
    /// Distance from `p` to the nearest milled edge; negative outside the board.
    pub(super) fn edge_distance(&self, p: Vec2) -> f64 {
        let mut d = if self.outline.len() >= 3 {
            let n = self.outline.len();
            let near = (0..n)
                .map(|i| point_segment_dist(p, self.outline[i], self.outline[(i + 1) % n]))
                .fold(f64::INFINITY, f64::min);
            if point_in_polygon(p, &self.outline) {
                near
            } else {
                -near
            }
        } else {
            (self.half_w - p.x.abs()).min(self.half_h - p.y.abs())
        };
        for &(min, max) in &self.cutouts {
            let out = rect_dist(p, min, max);
            let slot = if out > 0.0 {
                out
            } else {
                -(p.x - min.x).min(max.x - p.x).min(p.y - min.y).min(max.y - p.y)
            };
            d = d.min(slot);
        }
        d
    }
}

// ---------------------------------------------------------------------------------------------
// Grid + occupancy
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub(super) struct Grid {
    nx: usize,
    ny: usize,
    x0: f64,
    y0: f64,
    pub(super) h: f64,
}

impl Grid {
    fn new(half_w: f64, half_h: f64) -> Self {
        // 0.25 mm resolves every pad in the footprint library; only very large boards coarsen,
        // to keep the search inside an interactive edit.
        let mut h = 0.25;
        while (2.0 * half_w / h) * (2.0 * half_h / h) > 300_000.0 {
            h += 0.05;
        }
        let ix = (half_w / h).floor();
        let iy = (half_h / h).floor();
        Self {
            nx: 2 * ix as usize + 1,
            ny: 2 * iy as usize + 1,
            x0: -ix * h,
            y0: -iy * h,
            h,
        }
    }
    fn cells(&self) -> usize {
        self.nx * self.ny
    }
    fn pos(&self, cell: usize) -> Vec2 {
        Vec2::new(
            self.x0 + (cell % self.nx) as f64 * self.h,
            self.y0 + (cell / self.nx) as f64 * self.h,
        )
    }
    /// The nodes round `p` that a track may leave a pad of this radius from.
    pub(super) fn around(&self, p: Vec2, radius: f64) -> Vec<(usize, Vec2)> {
        let (fx, fy) = ((p.x - self.x0) / self.h, (p.y - self.y0) / self.h);
        let mut out = Vec::new();
        for iy in [fy.floor(), fy.floor() + 1.0] {
            for ix in [fx.floor(), fx.floor() + 1.0] {
                if ix < 0.0 || iy < 0.0 || ix >= self.nx as f64 || iy >= self.ny as f64 {
                    continue;
                }
                let cell = iy as usize * self.nx + ix as usize;
                let off = self.pos(cell).dist(p);
                if off <= self.h * 0.75 || off <= radius {
                    out.push((cell, self.pos(cell)));
                }
            }
        }
        out
    }
    /// Index range of grid lines within `[lo, hi]` along one axis.
    fn span(&self, lo: f64, hi: f64, origin: f64, n: usize) -> std::ops::Range<usize> {
        let a = ((lo - origin) / self.h).ceil().max(0.0) as usize;
        let b = ((hi - origin) / self.h).floor();
        if b < 0.0 {
            return 0..0;
        }
        a.min(n)..(b as usize + 1).min(n)
    }
    /// Inflation that keeps the *middle* of a diagonal step legal when both of its ends are.
    pub(super) fn guard(&self, r: f64) -> f64 {
        (r * r + self.h * self.h * 0.5).sqrt()
    }
    /// Calls `f` for every cell whose centre is closer than `reach` to `shape`.
    fn each_cell(&self, shape: &Shape, reach: f64, f: &mut impl FnMut(usize)) {
        match *shape {
            Shape::Disc { c, r } => {
                let lim = r + reach - TOL;
                if lim <= 0.0 {
                    return;
                }
                let lim2 = lim * lim;
                for iy in self.span(c.y - lim, c.y + lim, self.y0, self.ny) {
                    let dy = self.y0 + iy as f64 * self.h - c.y;
                    let rem = lim2 - dy * dy;
                    if rem <= 0.0 {
                        continue;
                    }
                    let dx_max = rem.sqrt();
                    let row = iy * self.nx;
                    for ix in self.span(c.x - dx_max, c.x + dx_max, self.x0, self.nx) {
                        let dx = self.x0 + ix as f64 * self.h - c.x;
                        if dx * dx + dy * dy < lim2 {
                            f(row + ix);
                        }
                    }
                }
            }
            Shape::Rect { min, max } => {
                let lim = reach - TOL;
                if lim <= 0.0 {
                    return;
                }
                let lim2 = lim * lim;
                for iy in self.span(min.y - lim, max.y + lim, self.y0, self.ny) {
                    let y = self.y0 + iy as f64 * self.h;
                    let dy = (min.y - y).max(y - max.y).max(0.0);
                    let dy2 = dy * dy;
                    if dy2 >= lim2 {
                        continue;
                    }
                    let row = iy * self.nx;
                    for ix in self.span(min.x - lim, max.x + lim, self.x0, self.nx) {
                        let x = self.x0 + ix as f64 * self.h;
                        let dx = (min.x - x).max(x - max.x).max(0.0);
                        if dx * dx + dy2 < lim2 {
                            f(row + ix);
                        }
                    }
                }
            }
            Shape::Pad { core, r } => {
                let lim = r + reach - TOL;
                if lim <= 0.0 {
                    return;
                }
                let lim2 = lim * lim;
                let min_x = core[0].x.min(core[1].x).min(core[2].x).min(core[3].x);
                let max_x = core[0].x.max(core[1].x).max(core[2].x).max(core[3].x);
                let min_y = core[0].y.min(core[1].y).min(core[2].y).min(core[3].y);
                let max_y = core[0].y.max(core[1].y).max(core[2].y).max(core[3].y);
                let mut edges = [(Vec2::new(0.0, 0.0), 0.0f64, 0.0f64, 0.0f64); 4];
                for i in 0..4 {
                    let a = core[i];
                    let b = core[(i + 1) & 3];
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    let len2 = dx * dx + dy * dy;
                    edges[i] = (a, dx, dy, if len2 > 0.0 { 1.0 / len2 } else { 0.0 });
                }
                for iy in self.span(min_y - lim, max_y + lim, self.y0, self.ny) {
                    let y = self.y0 + iy as f64 * self.h;
                    let row = iy * self.nx;
                    for ix in self.span(min_x - lim, max_x + lim, self.x0, self.nx) {
                        let x = self.x0 + ix as f64 * self.h;
                        let p = Vec2::new(x, y);
                        if point_in_polygon(p, &core) {
                            f(row + ix);
                            continue;
                        }
                        let mut best2 = f64::INFINITY;
                        for &(a, dx, dy, inv) in &edges {
                            let t = if inv > 0.0 { ((x - a.x) * dx + (y - a.y) * dy) * inv } else { 0.0 }.clamp(0.0, 1.0);
                            let ex = x - (a.x + t * dx);
                            let ey = y - (a.y + t * dy);
                            best2 = best2.min(ex * ex + ey * ey);
                        }
                        if best2 < lim2 {
                            f(row + ix);
                        }
                    }
                }
            }
            Shape::Track { a, b, r } => {
                let lim = r + reach - TOL;
                if lim <= 0.0 {
                    return;
                }
                let lim2 = lim * lim;
                // Short pieces keep the bounding boxes of long diagonals small. Pieces overlap, so a
                // cell can be visited twice; adding and removing visit the same cells, so counts balance.
                let axis_aligned = (a.x - b.x).abs() < 1e-9 || (a.y - b.y).abs() < 1e-9;
                let n = if axis_aligned { 1 } else { (a.dist(b) / 3.0).ceil().max(1.0) as usize };
                let inv_n = 1.0 / n as f64;
                for k in 0..n {
                    let t0 = k as f64 * inv_n;
                    let t1 = (k + 1) as f64 * inv_n;
                    let s = Vec2::new(a.x + (b.x - a.x) * t0, a.y + (b.y - a.y) * t0);
                    let e = Vec2::new(a.x + (b.x - a.x) * t1, a.y + (b.y - a.y) * t1);
                    let (dx, dy) = (e.x - s.x, e.y - s.y);
                    let len2 = dx * dx + dy * dy;
                    let inv_len2 = if len2 > 0.0 { 1.0 / len2 } else { 0.0 };
                    let min_x = s.x.min(e.x);
                    let max_x = s.x.max(e.x);
                    let min_y = s.y.min(e.y);
                    let max_y = s.y.max(e.y);
                    for iy in self.span(min_y - lim, max_y + lim, self.y0, self.ny) {
                        let y = self.y0 + iy as f64 * self.h;
                        let row = iy * self.nx;
                        for ix in self.span(min_x - lim, max_x + lim, self.x0, self.nx) {
                            let x = self.x0 + ix as f64 * self.h;
                            let t = if inv_len2 > 0.0 { ((x - s.x) * dx + (y - s.y) * dy) * inv_len2 } else { 0.0 }.clamp(0.0, 1.0);
                            let ex = x - (s.x + t * dx);
                            let ey = y - (s.y + t * dy);
                            if ex * ex + ey * ey < lim2 {
                                f(row + ix);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Occupancy seen by tracks and vias of one [`Style`].
struct ClassMap {
    style: Style,
    /// What a track centred on `layer * cells + cell` would crowd.
    track: Vec<Occupancy>,
    /// What a via centred on `cell` would crowd, on any layer.
    via: Vec<Occupancy>,
    /// Cells too close to the board edge or a slot for a track (already counted in `track`).
    edge: Vec<bool>,
}

/// How many features rule a node out.
#[derive(Clone, Copy, Default)]
struct Occupancy {
    /// Pads, holes, keepouts, edges, fixed copper.
    hard: u16,
    /// Copper this router laid and may lift again.
    soft: u16,
}

impl Occupancy {
    fn blocks(self, lift: bool) -> bool {
        self.hard > 0 || (self.soft > 0 && !lift)
    }
}

/// A* bookkeeping for one node, valid while `mark` carries the current round.
#[derive(Clone, Copy, Default)]
struct Visit {
    cost: u32,
    /// `round << 8 | arrival`.
    mark: u32,
}

#[derive(Clone)]
struct Path {
    /// `layer * cells + cell`, in order from one end to the other.
    nodes: Vec<u32>,
    /// Exact pad centres at each end, when that end lands on a pad.
    ends: [Option<Vec2>; 2],
    style: Style,
    /// Cached simplified track geometry + vias for this path.
    geo: Geometry,
    /// Cached bounding box `(min_x, min_y, max_x, max_y)` of `geo`.
    aabb: (f64, f64, f64, f64),
}

struct NetState {
    paths: Vec<Path>,
    /// Shortest-first spanning links between terminals.
    links: Vec<(usize, usize)>,
    lifted: u32,
    failures: Vec<Failure>,
}

/// A net's own copper and pads, taken out of one occupancy map while that net is searched.
struct Hidden {
    class: usize,
    edge_cells: Vec<usize>,
}

struct Router<'a> {
    pb: &'a Problem,
    grid: Grid,
    cells: usize,
    classes: Vec<ClassMap>,
    nets: Vec<NetState>,
    /// How often copper has been lifted from a cell; raises its price so nets settle apart.
    history: Vec<u16>,
    /// `legal_nodes` results; pads and obstacles never move during a run.
    pad_nodes: HashMap<(usize, usize, usize), Vec<(u32, u32)>>,
    // A* scratch, reused between searches through `round`.
    visit: Vec<Visit>,
    goal: Vec<u32>,
    round: u32,
    buckets: Vec<Vec<(u32, u32)>>,
    last_max_bucket: usize,
    field: GoalField,
    flood: Vec<u32>,
    flooded: Vec<u32>,
    spent: u64,
}

/// Lower bound on the distance to the nearest goal, measured between 4x4 blocks of cells. A net that is
/// already half routed offers goals all over the board, where one bounding box would say nothing.
#[derive(Default)]
struct GoalField {
    bx: usize,
    by: usize,
    dist: Vec<u32>,
    exact: Vec<(usize, usize)>,
    dist_ready: bool,
}

const BLOCK: usize = 4;

impl GoalField {
    fn begin(&mut self, nx: usize, ny: usize) {
        self.bx = nx.div_ceil(BLOCK);
        self.by = ny.div_ceil(BLOCK);
        self.exact.clear();
        self.dist_ready = false;
    }
    fn add(&mut self, x: usize, y: usize) {
        if !self.dist_ready {
            if self.exact.contains(&(x, y)) {
                return;
            }
            if self.exact.len() < 4 {
                self.exact.push((x, y));
                return;
            }
            // Transition to block distance field when more than 4 distinct goal cells exist.
            self.dist.clear();
            self.dist.resize(self.bx * self.by, u32::MAX / 2);
            for &(gx, gy) in &self.exact {
                self.dist[(gy / BLOCK) * self.bx + (gx / BLOCK)] = 0;
            }
            self.exact.push((x, y));
            self.dist_ready = true;
        }
        self.dist[(y / BLOCK) * self.bx + (x / BLOCK)] = 0;
    }
    fn spread(&mut self, manhattan: bool) {
        if !self.dist_ready {
            return;
        }
        let (ortho, diag) = (STEP_ORTHO, if manhattan { 2 * STEP_ORTHO } else { STEP_DIAG });
        let (bx, by) = (self.bx, self.by);
        for y in 0..by {
            for x in 0..bx {
                let i = y * bx + x;
                let mut d = self.dist[i];
                if x > 0 {
                    d = d.min(self.dist[i - 1] + ortho);
                }
                if y > 0 {
                    d = d.min(self.dist[i - bx] + ortho);
                    if x > 0 {
                        d = d.min(self.dist[i - bx - 1] + diag);
                    }
                    if x + 1 < bx {
                        d = d.min(self.dist[i - bx + 1] + diag);
                    }
                }
                self.dist[i] = d;
            }
        }
        for y in (0..by).rev() {
            for x in (0..bx).rev() {
                let i = y * bx + x;
                let mut d = self.dist[i];
                if x + 1 < bx {
                    d = d.min(self.dist[i + 1] + ortho);
                }
                if y + 1 < by {
                    d = d.min(self.dist[i + bx] + ortho);
                    if x > 0 {
                        d = d.min(self.dist[i + bx - 1] + diag);
                    }
                    if x + 1 < bx {
                        d = d.min(self.dist[i + bx + 1] + diag);
                    }
                }
                self.dist[i] = d;
            }
        }
    }
    #[inline]
    fn bound(&self, x: usize, y: usize) -> u32 {
        if !self.dist_ready {
            let mut best = u32::MAX;
            for &(gx, gy) in &self.exact {
                let dx = x.abs_diff(gx) as u32;
                let dy = y.abs_diff(gy) as u32;
                let (hi, lo) = if dx >= dy { (dx, dy) } else { (dy, dx) };
                let d = STEP_ORTHO * hi + (STEP_DIAG - STEP_ORTHO) * lo;
                if d < best {
                    best = d;
                }
            }
            return if best == u32::MAX { 0 } else { best };
        }
        let blocks = self.dist[(y >> 2) * self.bx + (x >> 2)];
        (blocks * BLOCK as u32).saturating_sub((BLOCK as u32 - 1) * STEP_DIAG)
    }
}

const VIA_FROM: u8 = 16;
const START: u8 = 255;
const DIRS: [(i32, i32); 8] = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)];
/// Legal `(dir, turn)` transitions with `turn <= 2` in ascending `dir` order (bit-identical to `0..8` loop).
const LEGAL_TURNS: [[(u8, u8); 5]; 8] = [
    [(0, 0), (1, 1), (2, 2), (6, 2), (7, 1)],
    [(0, 1), (1, 0), (2, 1), (3, 2), (7, 2)],
    [(0, 2), (1, 1), (2, 0), (3, 1), (4, 2)],
    [(1, 2), (2, 1), (3, 0), (4, 1), (5, 2)],
    [(2, 2), (3, 1), (4, 0), (5, 1), (6, 2)],
    [(3, 2), (4, 1), (5, 0), (6, 1), (7, 2)],
    [(0, 2), (4, 2), (5, 1), (6, 0), (7, 1)],
    [(0, 1), (1, 2), (5, 2), (6, 1), (7, 0)],
];
const ALL_DIRS: [(u8, u8); 8] = [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0)];

pub(super) fn solve(pb: &mut Problem) -> Solution {
    let grid = Grid::new(pb.half_w, pb.half_h);
    let leads = lead_out(pb, &grid);
    let pb = &*pb;
    let cells = grid.cells();
    let nodes = cells * pb.layer_count;
    let mut r = Router {
        pb,
        grid,
        cells,
        classes: Vec::new(),
        nets: pb
            .nets
            .iter()
            .map(|n| NetState { paths: Vec::new(), links: spanning_links(&n.terminals), lifted: 0, failures: Vec::new() })
            .collect(),
        history: Vec::new(),
        pad_nodes: HashMap::new(),
        visit: vec![Visit::default(); nodes],
        goal: vec![0; nodes],
        round: 0,
        buckets: Vec::new(),
        last_max_bucket: 0,
        field: GoalField::default(),
        flood: Vec::new(),
        flooded: Vec::new(),
        spent: 0,
    };
    r.run();
    let mut solution = r.finish();
    solution.tracks.extend(leads);
    solution
}

fn spanning_links(t: &[Terminal]) -> Vec<(usize, usize)> {
    let n = t.len();
    let mut links = Vec::with_capacity(n.saturating_sub(1));
    if n < 2 {
        return links;
    }
    let mut best = vec![(f64::INFINITY, 0usize); n];
    let mut done = vec![false; n];
    done[0] = true;
    for v in 1..n {
        best[v] = (t[0].pos.dist(t[v].pos), 0);
    }
    for _ in 1..n {
        let mut pick = usize::MAX;
        for v in 0..n {
            if !done[v] && (pick == usize::MAX || best[v].0 < best[pick].0) {
                pick = v;
            }
        }
        done[pick] = true;
        links.push((best[pick].1, pick));
        for v in 0..n {
            let d = t[pick].pos.dist(t[v].pos);
            if !done[v] && d < best[v].0 {
                best[v] = (d, pick);
            }
        }
    }
    links.sort_by(|a, b| {
        let len = |l: &(usize, usize)| t[l.0].pos.dist(t[l.1].pos);
        len(a).total_cmp(&len(b)).then(a.cmp(b))
    });
    links
}

struct Clusters {
    parent: Vec<usize>,
}

impl Clusters {
    fn new(n: usize) -> Self {
        Self { parent: (0..n).collect() }
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.parent[a.max(b)] = a.min(b);
    }
}

impl<'a> Router<'a> {
    // ----- main loop -------------------------------------------------------------------------

    fn run(&mut self) {
        let mut queue: VecDeque<usize> = (0..self.pb.nets.len()).filter(|&n| !self.nets[n].links.is_empty()).collect();
        let mut queued: Vec<bool> = vec![false; self.pb.nets.len()];
        for &n in &queue {
            queued[n] = true;
        }
        while let Some(n) = queue.pop_front() {
            queued[n] = false;
            let may_lift = self.nets[n].lifted < MAX_LIFTS && self.spent < self.pb.budget * 3 / 4;
            for victim in self.route_net(n, may_lift) {
                self.nets[victim].lifted += 1;
                if !queued[victim] {
                    queued[victim] = true;
                    queue.push_back(victim);
                }
            }
        }
        // Lifted copper leaves room behind: give every incomplete net a last look without disturbing others.
        let open: Vec<usize> = (0..self.nets.len()).filter(|&n| !self.nets[n].failures.is_empty()).collect();
        for n in open {
            self.route_net(n, false);
        }
        self.tidy();
        for n in 0..self.pb.nets.len() {
            if self.pb.nets[n].stitch {
                self.stitch(n);
            }
        }
    }

    /// Re-lays each net once with everyone else in place, which removes detours round copper that has
    /// since moved. A net keeps its old copper unless the new one is complete and shorter.
    fn tidy(&mut self) {
        if self.nets.iter().all(|n| n.lifted == 0) {
            return;
        }
        for n in 0..self.nets.len() {
            if self.spent > self.pb.budget || !self.nets[n].failures.is_empty() || self.nets[n].paths.is_empty() {
                continue;
            }
            let before = self.nets[n].paths.clone();
            for p in &before {
                self.occupy(n, p, -1);
            }
            self.nets[n].paths.clear();
            self.route_net(n, false);
            let worse = !self.nets[n].failures.is_empty() || self.price(&self.nets[n].paths) >= self.price(&before);
            if worse {
                let now = std::mem::take(&mut self.nets[n].paths);
                for p in &now {
                    self.occupy(n, p, -1);
                }
                for p in &before {
                    self.occupy(n, p, 1);
                }
                self.nets[n].paths = before;
                self.nets[n].failures.clear();
            }
        }
    }

    fn price(&self, paths: &[Path]) -> f64 {
        paths
            .iter()
            .map(|p| {
                let (tracks, vias) = &p.geo;
                tracks.iter().map(|(_, pts)| pts.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>() + 0.2 * pts.len() as f64).sum::<f64>()
                    + 3.0 * vias.len() as f64
            })
            .sum()
    }

    /// Completes every link of net `n` that copper doesn't join yet. Returns the nets it displaced.
    fn route_net(&mut self, n: usize, may_lift: bool) -> Vec<usize> {
        let net = &self.pb.nets[n];
        self.nets[n].failures.clear();
        let links = self.nets[n].links.clone();
        let mut displaced = Vec::new();
        let mut hidden: Vec<Hidden> = Vec::new();
        for &(u, v) in &links {
            // Each pass joins two parts of the net, so this ends; usually after one.
            loop {
                let mut cl = self.clusters(n);
                if cl.find(u) == cl.find(v) {
                    break;
                }
                let mut found = None;
                'attempt: for style in &net.styles {
                    let style = self.neck(n, u, v, *style);
                    let class = self.class(style);
                    self.hide(n, class, &mut hidden);
                    // Aim for the link's own target; failing that, join either end to any other part of the net.
                    for (link, any_target) in [((u, v), false), ((u, v), true), ((v, u), true)] {
                        if any_target && links.len() < 2 {
                            continue;
                        }
                        if let Some(nodes) = self.astar(n, class, link, any_target, may_lift, &mut cl) {
                            found = Some((nodes, class));
                            break 'attempt;
                        }
                    }
                }
                let Some((nodes, class)) = found else {
                    let reason = self.explain(n, u, v, &mut hidden);
                    self.nets[n].failures.push(Failure { net: n, from: u, to: v, reason });
                    break;
                };
                let path = self.make_path(n, class, nodes);
                for victim in self.lift_conflicts(n, &path) {
                    if !displaced.contains(&victim) {
                        displaced.push(victim);
                    }
                }
                self.occupy(n, &path, 1);
                for h in &hidden {
                    self.toggle_path(n, h.class, &path, -1);
                }
                self.nets[n].paths.push(path);
            }
        }
        self.unhide(n, hidden);
        // A later link may have reached a pad an earlier one couldn't.
        if !self.nets[n].failures.is_empty() {
            let mut cl = self.clusters(n);
            self.nets[n].failures.retain(|f| cl.find(f.from) != cl.find(f.to));
        }
        displaced
    }

    /// Takes net `n`'s own copper out of one occupancy map, so the net can run along and into itself.
    fn hide(&mut self, n: usize, class: usize, hidden: &mut Vec<Hidden>) {
        if hidden.iter().any(|h| h.class == class) {
            return;
        }
        self.toggle_own(n, class, -1);
        let edge_cells = self.open_edge_near_pads(n, class);
        hidden.push(Hidden { class, edge_cells });
    }

    fn unhide(&mut self, n: usize, hidden: Vec<Hidden>) {
        for h in hidden {
            for cell in h.edge_cells {
                self.shift_edge(h.class, cell, 1);
            }
            self.toggle_own(n, h.class, 1);
        }
    }

    fn neck(&self, n: usize, u: usize, v: usize, mut style: Style) -> Style {
        let net = &self.pb.nets[n];
        if net.may_neck {
            let pad = 2.0 * net.terminals[u].radius.min(net.terminals[v].radius);
            style.width = style.width.min(pad).max(net.min_width);
        }
        style
    }

    // ----- occupancy -------------------------------------------------------------------------

    /// Index of the occupancy map for `style`, building it on first use.
    fn class(&mut self, style: Style) -> usize {
        if let Some(i) = self.classes.iter().position(|c| c.style == style) {
            return i;
        }
        let nodes = self.cells * self.pb.layer_count;
        let mut map = ClassMap {
            style,
            track: vec![Occupancy::default(); nodes],
            via: vec![Occupancy::default(); self.cells],
            edge: vec![false; self.cells],
        };
        let need = self.pb.edge_clearance + style.width * 0.5;
        let via_need = self.pb.edge_clearance + style.via_outer * 0.5;
        let widest = need.max(via_need) + TOL;
        let plain = self.pb.outline.len() < 3 && self.pb.cutouts.is_empty();
        let g = self.grid;
        // Round an outside corner the middle of a diagonal step runs closer than its ends.
        let need = if plain { need } else { g.guard(need) };
        if plain {
            let inner_x_lo = self.pb.half_w - widest;
            let inner_y_lo = self.pb.half_h - widest;
            let mut mark_border_cell = |ix: usize, iy: usize, x: f64, y: f64| {
                let d = (self.pb.half_w - x.abs()).min(self.pb.half_h - y.abs()) + TOL;
                let cell = iy * g.nx + ix;
                if d < need {
                    map.edge[cell] = true;
                    for l in 0..self.pb.layer_count {
                        map.track[l * self.cells + cell].hard += 1;
                    }
                }
                if d < via_need {
                    map.via[cell].hard += 1;
                }
            };
            let left_end = g.span(-self.pb.half_w - g.h, -inner_x_lo, g.x0, g.nx).end;
            let right_start = g.span(inner_x_lo, self.pb.half_w + g.h, g.x0, g.nx).start.max(left_end);
            for iy in 0..g.ny {
                let y = g.y0 + iy as f64 * g.h;
                if y.abs() >= inner_y_lo {
                    for ix in 0..g.nx {
                        mark_border_cell(ix, iy, g.x0 + ix as f64 * g.h, y);
                    }
                } else {
                    for ix in 0..left_end {
                        mark_border_cell(ix, iy, g.x0 + ix as f64 * g.h, y);
                    }
                    for ix in right_start..g.nx {
                        mark_border_cell(ix, iy, g.x0 + ix as f64 * g.h, y);
                    }
                }
            }
        } else {
            for iy in 0..g.ny {
                let y = g.y0 + iy as f64 * g.h;
                for ix in 0..g.nx {
                    let x = g.x0 + ix as f64 * g.h;
                    let d = self.pb.edge_distance(Vec2::new(x, y)) + TOL;
                    let cell = iy * g.nx + ix;
                    if d < need {
                        map.edge[cell] = true;
                        for l in 0..self.pb.layer_count {
                            map.track[l * self.cells + cell].hard += 1;
                        }
                    }
                    if d < via_need {
                        map.via[cell].hard += 1;
                    }
                }
            }
        }
        for o in &self.pb.obstacles {
            stamp_obstacle(&self.grid, self.cells, self.pb.layer_count, &mut map, o, 1);
        }
        for (n, net) in self.nets.iter().enumerate() {
            for p in &net.paths {
                stamp_path(&self.grid, self.cells, self.pb.layer_count, &mut map, &p.geo, p.style, self.pb.nets[n].styles[0].clearance, 1);
            }
        }
        self.classes.push(map);
        self.classes.len() - 1
    }

    fn occupy(&mut self, n: usize, p: &Path, delta: i32) {
        let clearance = self.pb.nets[n].styles[0].clearance;
        for map in &mut self.classes {
            stamp_path(&self.grid, self.cells, self.pb.layer_count, map, &p.geo, p.style, clearance, delta);
        }
    }

    fn toggle_own(&mut self, n: usize, class: usize, delta: i32) {
        let map = &mut self.classes[class];
        let (grid, style) = (&self.grid, map.style);
        for o in self.pb.obstacles.iter().filter(|o| o.net == Some(n)) {
            stamp_obstacle(grid, self.cells, self.pb.layer_count, map, o, delta);
            if o.no_via {
                grid.each_cell(&o.shape, style.via_outer * 0.5 + 0.05, &mut |c| bump(&mut map.via[c].hard, -delta));
            }
        }
        let paths = std::mem::take(&mut self.nets[n].paths);
        for p in &paths {
            self.toggle_path(n, class, p, delta);
        }
        self.nets[n].paths = paths;
    }

    fn toggle_path(&mut self, n: usize, class: usize, p: &Path, delta: i32) {
        let map = &mut self.classes[class];
        let (grid, style) = (&self.grid, map.style);
        stamp_path(grid, self.cells, self.pb.layer_count, map, &p.geo, p.style, self.pb.nets[n].styles[0].clearance, delta);
        for &c in &p.geo.1 {
            // Vias of one net may not overlap each other either.
            let reach = (style.via_outer * 0.5).max(style.via_drill * 0.5 + HOLE_TO_HOLE_MM);
            let disc = Shape::Disc { c, r: p.style.via_outer * 0.5 };
            grid.each_cell(&disc, reach, &mut |c| bump(&mut map.via[c].hard, -delta));
        }
    }

    // ----- connectivity ----------------------------------------------------------------------

    /// Grid nodes at which other copper of the same net joins this terminal.
    fn terminal_nodes(&self, t: &Terminal) -> Vec<(u32, u32)> {
        let g = &self.grid;
        let mut out = Vec::new();
        for (cell, at) in g.around(t.pos, t.radius) {
            for l in (0..self.pb.layer_count).filter(|l| t.layers >> l & 1 == 1) {
                out.push(((l * self.cells + cell) as u32, (at.dist(t.pos) / g.h * 60.0) as u32));
            }
        }
        if let Some(best) = out.iter().map(|o| o.1).min() {
            if best == 0 {
                out.retain(|o| o.1 == 0);
            }
        }
        out
    }

    /// The terminal nodes a track may really start from: the last hop to the exact pad centre lies off
    /// the grid, so it is measured rather than looked up.
    fn legal_nodes(&mut self, n: usize, class: usize, i: usize) -> Vec<(u32, u32)> {
        if let Some(found) = self.pad_nodes.get(&(n, class, i)) {
            return found.clone();
        }
        let style = self.classes[class].style;
        let t = &self.pb.nets[n].terminals[i];
        let mut nodes = self.terminal_nodes(t);
        nodes.retain(|&(node, _)| {
            let (layer, at) = (node as usize / self.cells, self.grid.pos(node as usize % self.cells));
            let hop = last_hop(at, t.pos, self.pb.manhattan);
            let hmin_x = at.x.min(t.pos.x);
            let hmax_x = at.x.max(t.pos.x);
            let hmin_y = at.y.min(t.pos.y);
            let hmax_y = at.y.max(t.pos.y);
            self.pb.obstacles.iter().filter(|o| o.net != Some(n) && o.layers >> layer & 1 == 1).all(|o| {
                let need = style.width * 0.5 + style.clearance.max(o.clearance) - TOL;
                let (ox0, oy0, ox1, oy1) = shape_bounds(&o.shape);
                if ox1 + need < hmin_x || hmax_x + need < ox0 || oy1 + need < hmin_y || hmax_y + need < oy0 {
                    return true;
                }
                hop.windows(2).all(|s| track_gap(&o.shape, s[0], s[1]) >= need)
            })
        });
        self.pad_nodes.insert((n, class, i), nodes.clone());
        nodes
    }

    fn touch_nodes(&self, p: &Path) -> Vec<u32> {
        let mut out = p.nodes.clone();
        for w in p.nodes.windows(2) {
            if w[0] as usize / self.cells != w[1] as usize / self.cells {
                let cell = w[0] as usize % self.cells;
                out.extend((0..self.pb.layer_count).map(|l| (l * self.cells + cell) as u32));
            }
        }
        out
    }

    /// Union-find over the net's terminals (first) and paths (after them).
    fn clusters(&mut self, n: usize) -> Clusters {
        let terms = &self.pb.nets[n].terminals;
        let mut cl = Clusters::new(terms.len() + self.nets[n].paths.len());
        self.round += 1;
        let claim = |r: &mut Self, node: u32, id: usize, cl: &mut Clusters| {
            let node = node as usize;
            if r.visit[node].mark == r.round << 8 {
                cl.join(r.visit[node].cost as usize, id);
            } else {
                r.visit[node] = Visit { cost: id as u32, mark: r.round << 8 };
            }
        };
        for (i, t) in terms.iter().enumerate() {
            for (node, _) in self.terminal_nodes(t) {
                claim(self, node, i, &mut cl);
            }
        }
        for k in 0..self.nets[n].paths.len() {
            for node in self.touch_nodes(&self.nets[n].paths[k]) {
                claim(self, node, terms.len() + k, &mut cl);
            }
        }
        cl
    }

    // ----- search ----------------------------------------------------------------------------

    fn shift_edge(&mut self, class: usize, cell: usize, delta: i32) {
        let map = &mut self.classes[class];
        map.edge[cell] = delta > 0;
        for l in 0..self.pb.layer_count {
            bump(&mut map.track[l * self.cells + cell].hard, delta);
        }
    }

    /// A pad can sit closer to the board edge than tracks may. Let its own net reach it, without ever
    /// going nearer to the edge than the pad already is.
    fn open_edge_near_pads(&mut self, n: usize, class: usize) -> Vec<usize> {
        let mut opened = Vec::new();
        let width = self.classes[class].style.width;
        let need = self.pb.edge_clearance + width * 0.5;
        for t in &self.pb.nets[n].terminals {
            let pad_edge = self.pb.edge_distance(t.pos);
            if pad_edge >= need || pad_edge <= 0.0 {
                continue;
            }
            let floor = pad_edge + (width * 0.5 - t.radius).max(0.0) - self.grid.h * 0.75;
            let mut cells = Vec::new();
            self.grid.each_cell(&Shape::Disc { c: t.pos, r: 0.0 }, need + 0.75, &mut |c| cells.push(c));
            for c in cells {
                if self.classes[class].edge[c] && self.pb.edge_distance(self.grid.pos(c)) >= floor.max(0.1 + width * 0.5) {
                    self.shift_edge(class, c, -1);
                    opened.push(c);
                }
            }
        }
        opened
    }

    /// Cheapest legal way from everything already joined to `link.0` to everything joined to `link.1`
    /// (or, with `any_target`, to any other part of the net).
    fn astar(&mut self, n: usize, class: usize, link: (usize, usize), any_target: bool, lift: bool, cl: &mut Clusters) -> Option<Vec<u32>> {
        if self.spent > self.pb.budget {
            return None;
        }
        let pb = self.pb;
        let (nx, cells, layers) = (self.grid.nx, self.cells, pb.layer_count);
        let terms = &pb.nets[n].terminals;
        let mult = pb.nets[n].layer_mult;
        self.round += 1;
        let round = self.round;

        // Seed with everything already joined to `u`; aim for everything joined to `v` (or anything else).
        let (src, dst) = (cl.find(link.0), cl.find(link.1));
        let mut seeds: Vec<(u32, u32)> = Vec::new();
        let mut goals: Vec<u32> = Vec::new();
        let mut own_vias: Vec<usize> = Vec::new();
        for i in 0..terms.len() {
            let c = cl.find(i);
            if c == src {
                seeds.extend(self.legal_nodes(n, class, i));
            } else if c == dst || any_target {
                goals.extend(self.legal_nodes(n, class, i).iter().map(|x| x.0));
            }
        }
        for (k, p) in self.nets[n].paths.iter().enumerate() {
            let c = cl.find(terms.len() + k);
            let touch = self.touch_nodes(p);
            if c == src {
                seeds.extend(touch.iter().map(|&x| (x, 0)));
            } else if c == dst || any_target {
                goals.extend(&touch);
            }
            for w in p.nodes.windows(2) {
                if w[0] as usize / cells != w[1] as usize / cells {
                    let vc = w[0] as usize % cells;
                    if !own_vias.contains(&vc) {
                        own_vias.push(vc);
                    }
                }
            }
        }

        let map = &self.classes[class];
        let free = |node: usize| map.track[node].hard == 0;
        let mut any_goal = false;
        self.field.begin(self.grid.nx, self.grid.ny);
        for &g in &goals {
            let node = g as usize;
            let cell = node % cells;
            if free(node) {
                any_goal = true;
                self.goal[node] = round;
                self.field.add(cell % nx, cell / nx);
            }
        }
        if !any_goal {
            return None;
        }
        let manhattan = pb.manhattan;
        self.field.spread(manhattan);
        let field = &self.field;
        let bound_xy = |x: usize, y: usize| BOUND_WEIGHT * field.bound(x, y);
        let bound = |cell: usize| bound_xy(cell % nx, cell / nx);

        let clear_len = self.buckets.len().min(self.last_max_bucket + 1);
        for b in &mut self.buckets[..clear_len] {
            b.clear();
        }
        self.last_max_bucket = 0;
        let mut base = u32::MAX;
        for &(s, extra) in &seeds {
            let cell = s as usize % cells;
            if free(s as usize) {
                base = base.min(extra + bound(cell));
            }
        }
        if base == u32::MAX {
            return None;
        }
        // `at` is the bucket being drained: the weighted bound can dip, and nothing may land behind it.
        let mut max_bucket = 0usize;
        let push = |buckets: &mut Vec<Vec<(u32, u32)>>, max_b: &mut usize, at: usize, g: u32, h: u32, node: u32| {
            let i = ((g + h).saturating_sub(base) as usize).max(at);
            if i >= buckets.len() {
                buckets.resize_with(i + 1, Vec::new);
            }
            if i > *max_b {
                *max_b = i;
            }
            buckets[i].push((node, g));
        };
        for &(s, extra) in &seeds {
            let node = s as usize;
            let cell = node % cells;
            if free(node) && (self.visit[node].mark >> 8 != round || extra < self.visit[node].cost) {
                self.visit[node] = Visit { cost: extra, mark: round << 8 | START as u32 };
                push(&mut self.buckets, &mut max_bucket, 0, extra, bound(cell), s);
            }
        }

        let mut expanded = 0u32;
        let mut i = 0;
        let ny_i32 = self.grid.ny as i32;
        let nx_i32 = nx as i32;
        while i <= max_bucket {
            let Some((node, g)) = self.buckets[i].pop() else {
                i += 1;
                continue;
            };
            let node = node as usize;
            if g != self.visit[node].cost {
                continue; // superseded by a cheaper visit
            }
            if self.goal[node] == round {
                self.last_max_bucket = max_bucket;
                return Some(self.trace_back(node));
            }
            self.spent += 1;
            expanded += 1;
            if self.spent > pb.budget {
                self.last_max_bucket = max_bucket;
                return None;
            }
            // A search this wide is often hunting for a target nothing can reach. Look out from the
            // target's side once: if that is sealed in, stop before flooding the whole board.
            if expanded == ESCAPE_CHECK_AFTER {
                if self.flooded.is_empty() {
                    self.flooded.resize(cells * layers, 0);
                }
                if sealed(map, &goals, &mut self.flood, &mut self.flooded, round, nx, cells, layers, lift) {
                    self.last_max_bucket = max_bucket;
                    return None;
                }
            }
            let mut layer = 0usize;
            let mut cell = node;
            while cell >= cells {
                cell -= cells;
                layer += 1;
            }
            let layer_base = layer * cells;
            let came = self.visit[node].mark as u8;
            let turns: &[(u8, u8)] = if came < 8 { &LEGAL_TURNS[came as usize] } else { &ALL_DIRS };
            let (x, y) = ((cell % nx) as i32, (cell / nx) as i32);
            let layer_step_mult = mult[layer];
            for &(d, turn) in turns {
                if manhattan && d & 1 == 1 {
                    continue;
                }
                let (dx, dy) = DIRS[d as usize];
                let (tx, ty) = (x + dx, y + dy);
                if tx < 0 || ty < 0 || tx >= nx_i32 || ty >= ny_i32 {
                    continue;
                }
                let tcell = ty as usize * nx + tx as usize;
                let to = layer_base + tcell;
                let there = map.track[to];
                if there.blocks(lift) {
                    continue;
                }
                let step = if d & 1 == 0 { STEP_ORTHO } else { STEP_DIAG };
                let mut c = g + step * layer_step_mult + [0, BEND_45, BEND_90][turn as usize];
                if there.soft > 0 {
                    let h_val = if self.history.is_empty() { 0 } else { self.history[to] as u32 };
                    c += RIP_COST + RIP_HISTORY_COST * h_val;
                }
                let seen = &mut self.visit[to];
                if seen.mark >> 8 != round || c < seen.cost {
                    *seen = Visit { cost: c, mark: round << 8 | d as u32 };
                    push(&mut self.buckets, &mut max_bucket, i, c, bound_xy(tx as usize, ty as usize), to as u32);
                }
            }
            if came >= VIA_FROM && came != START {
                continue; // one via already spans every layer
            }
            let reuse = !own_vias.is_empty() && own_vias.contains(&cell);
            if !reuse && map.via[cell].blocks(lift) {
                continue;
            }
            let via_h = bound_xy(x as usize, y as usize);
            let via_soft = !reuse && map.via[cell].soft > 0;
            for l in 0..layers {
                if l == layer {
                    continue;
                }
                let to = l * cells + cell;
                if map.track[to].blocks(lift) {
                    continue;
                }
                let mut c = g + if reuse { 0 } else { VIA_COST };
                if via_soft {
                    let h_val = if self.history.is_empty() { 0 } else { self.history[to] as u32 };
                    c += 6 * (RIP_COST + RIP_HISTORY_COST * h_val);
                }
                let seen = &mut self.visit[to];
                if seen.mark >> 8 != round || c < seen.cost {
                    *seen = Visit { cost: c, mark: round << 8 | (VIA_FROM + layer as u8) as u32 };
                    push(&mut self.buckets, &mut max_bucket, i, c, via_h, to as u32);
                }
            }
        }
        self.last_max_bucket = max_bucket;
        None
    }

    fn trace_back(&self, mut node: usize) -> Vec<u32> {
        let mut out = vec![node as u32];
        loop {
            match self.visit[node].mark as u8 {
                START => break,
                d if d < 8 => {
                    let (dx, dy) = DIRS[d as usize];
                    node = (node as i64 - dx as i64 - dy as i64 * self.grid.nx as i64) as usize;
                }
                v => node = (v - VIA_FROM) as usize * self.cells + node % self.cells,
            }
            out.push(node as u32);
        }
        out.reverse();
        out
    }

    // ----- paths -----------------------------------------------------------------------------

    fn make_path(&mut self, n: usize, class: usize, nodes: Vec<u32>) -> Path {
        let mut ends = [None; 2];
        for (end, node) in [(0, nodes[0]), (1, *nodes.last().unwrap())] {
            // A node beside a pad it may not legally enter still touches it; it just gets no last hop.
            let pad = (0..self.pb.nets[n].terminals.len()).find(|&i| self.legal_nodes(n, class, i).iter().any(|&(x, _)| x == node));
            ends[end] = pad.map(|i| self.pb.nets[n].terminals[i].pos);
        }
        let geo = path_geometry(&self.grid, self.cells, self.pb.manhattan, &nodes, ends);
        let aabb = geo_aabb(&geo);
        Path { nodes, ends, style: self.classes[class].style, geo, aabb }
    }

    /// Lifts every path of another net that the new path of `n` would crowd.
    fn lift_conflicts(&mut self, n: usize, path: &Path) -> Vec<usize> {
        let clear_n = self.pb.nets[n].styles[0].clearance;
        let mut victims = Vec::new();
        for m in 0..self.nets.len() {
            if m == n || self.nets[m].paths.is_empty() {
                continue;
            }
            let gap = clear_n.max(self.pb.nets[m].styles[0].clearance);
            let any_hit = self.nets[m]
                .paths
                .iter()
                .any(|p| crowds(&path.geo, path.aabb, path.style, &p.geo, p.aabb, p.style, gap));
            if !any_hit {
                continue;
            }
            let hit: Vec<bool> = self.nets[m]
                .paths
                .iter()
                .map(|p| crowds(&path.geo, path.aabb, path.style, &p.geo, p.aabb, p.style, gap))
                .collect();
            victims.push(m);
            if self.history.is_empty() {
                self.history.resize(self.cells * self.pb.layer_count, 0);
            }
            let old = std::mem::take(&mut self.nets[m].paths);
            for (p, hit) in old.into_iter().zip(hit) {
                if hit {
                    self.occupy(m, &p, -1);
                    for &node in &p.nodes {
                        self.history[node as usize] = self.history[node as usize].saturating_add(1).min(400);
                    }
                } else {
                    self.nets[m].paths.push(p);
                }
            }
            self.prune(m);
        }
        victims
    }

    /// Trims copper of net `n` that no longer leads anywhere.
    fn prune(&mut self, n: usize) {
        loop {
            let mut uses: HashMap<u32, u32> = HashMap::new();
            for t in &self.pb.nets[n].terminals {
                for (node, _) in self.terminal_nodes(t) {
                    *uses.entry(node).or_default() += 1;
                }
            }
            for p in &self.nets[n].paths {
                let mut touch = self.touch_nodes(p);
                touch.sort_unstable();
                touch.dedup();
                for node in touch {
                    *uses.entry(node).or_default() += 1;
                }
            }
            let mut edit = None;
            for (k, p) in self.nets[n].paths.iter().enumerate() {
                let is_via = |i: usize| {
                    let l = |j: usize| p.nodes[j] as usize / self.cells;
                    (i > 0 && l(i - 1) != l(i)) || (i + 1 < p.nodes.len() && l(i + 1) != l(i))
                };
                let anchored = |i: usize| {
                    let node = p.nodes[i] as usize;
                    if is_via(i) {
                        (0..self.pb.layer_count).any(|l| uses.get(&((l * self.cells + node % self.cells) as u32)).copied().unwrap_or(0) > 1)
                    } else {
                        uses.get(&(node as u32)).copied().unwrap_or(0) > 1
                    }
                };
                let first = (0..p.nodes.len()).find(|&i| anchored(i));
                let last = (0..p.nodes.len()).rev().find(|&i| anchored(i));
                match (first, last) {
                    (Some(0), Some(b)) if b + 1 == p.nodes.len() => {}
                    (a, b) => {
                        edit = Some((k, a, b));
                        break;
                    }
                }
            }
            let Some((k, a, b)) = edit else { return };
            let old = self.nets[n].paths.remove(k);
            self.occupy(n, &old, -1);
            if let (Some(a), Some(b)) = (a, b) {
                if b > a {
                    let cut_nodes = old.nodes[a..=b].to_vec();
                    let mut cut_ends = old.ends;
                    if a > 0 {
                        cut_ends[0] = None;
                    }
                    if b + 1 < old.nodes.len() {
                        cut_ends[1] = None;
                    }
                    let geo = path_geometry(&self.grid, self.cells, self.pb.manhattan, &cut_nodes, cut_ends);
                    let aabb = geo_aabb(&geo);
                    let cut = Path { nodes: cut_nodes, ends: cut_ends, style: old.style, geo, aabb };
                    self.occupy(n, &cut, 1);
                    self.nets[n].paths.insert(k, cut);
                }
            }
        }
    }

    /// Adds one via beside each pad for nets declared `via_stitch`, where one fits.
    fn stitch(&mut self, n: usize) {
        let style = self.pb.nets[n].styles[0];
        let class = self.class(style);
        for i in 0..self.pb.nets[n].terminals.len() {
            let t = &self.pb.nets[n].terminals[i];
            let near = t.radius + style.via_outer * 0.5 + 0.05;
            let already = self.nets[n].paths.iter().any(|p| p.geo.1.iter().any(|v| v.dist(t.pos) < near + 1.5));
            if already || self.pb.layer_count < 2 {
                continue;
            }
            let starts = self.legal_nodes(n, class, i);
            self.toggle_own(n, class, -1);
            let map = &self.classes[class];
            let g = &self.grid;
            let mut best: Option<(u64, Vec<u32>)> = None;
            for &(start, _) in &starts {
                let (layer, cell) = (start as usize / self.cells, start as usize % self.cells);
                for (d, (dx, dy)) in DIRS.iter().enumerate() {
                    if self.pb.manhattan && d % 2 == 1 {
                        continue;
                    }
                    let mut nodes = Vec::new();
                    for k in 0..=(((near + 1.5) / g.h) as i64) {
                        let (x, y) = ((cell % g.nx) as i64 + k * *dx as i64, (cell / g.nx) as i64 + k * *dy as i64);
                        if x < 0 || y < 0 || x >= g.nx as i64 || y >= g.ny as i64 {
                            break;
                        }
                        let c = y as usize * g.nx + x as usize;
                        let node = layer * self.cells + c;
                        if map.track[node].blocks(false) {
                            break;
                        }
                        nodes.push(node as u32);
                        if !map.via[c].blocks(false) {
                            let other = if layer == 0 { self.pb.layer_count - 1 } else { 0 };
                            let key = (g.pos(c).dist(t.pos) * 1e4) as u64;
                            if best.as_ref().map_or(true, |b| key < b.0) {
                                nodes.push((other * self.cells + c) as u32);
                                best = Some((key, nodes));
                            }
                            break;
                        }
                    }
                }
            }
            self.toggle_own(n, class, 1);
            if let Some((_, nodes)) = best {
                let path = self.make_path(n, class, nodes);
                self.occupy(n, &path, 1);
                self.nets[n].paths.push(path);
            }
        }
    }

    // ----- results ---------------------------------------------------------------------------

    fn explain(&mut self, n: usize, u: usize, v: usize, hidden: &mut Vec<Hidden>) -> String {
        let style = *self.pb.nets[n].styles.last().unwrap();
        let style = self.neck(n, u, v, style);
        let class = self.class(style);
        if self.spent > self.pb.budget {
            return "the search limit for one board was reached before a clear path was found".into();
        }
        self.hide(n, class, hidden);
        for i in [u, v] {
            let t = &self.pb.nets[n].terminals[i];
            let map = &self.classes[class];
            let nodes = self.terminal_nodes(t);
            if self.pb.edge_distance(t.pos) <= 0.0 || nodes.is_empty() {
                return format!("{} is off the board or inside a slot", t.label);
            }
            if nodes.iter().all(|&(x, _)| map.edge[x as usize % self.cells]) {
                return format!("{} is too close to the board edge", t.label);
            }
            if self.legal_nodes(n, class, i).iter().all(|&(x, _)| self.classes[class].track[x as usize].hard > 0) {
                let t = &self.pb.nets[n].terminals[i];
                // Whatever crowds the pad most is what the person has to move.
                let crowd = self
                    .pb
                    .obstacles
                    .iter()
                    .filter(|o| o.net != Some(n) && o.layers & t.layers != 0)
                    .map(|o| (track_gap(&o.shape, t.pos, t.pos) - t.radius, o))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                return match crowd {
                    Some((gap, o)) if gap < 0.0 => format!("{} overlaps {}", t.label, o.label),
                    Some((gap, o)) => format!("{} is only {gap:.2} mm from {}, and {:.2} mm is needed", t.label, o.label, style.clearance.max(o.clearance)),
                    None => format!("{} is boxed in", t.label),
                };
            }
        }
        format!("no clear way is left for a {:.2} mm track with {:.2} mm clearance", style.width, style.clearance)
    }

    fn finish(self) -> Solution {
        let mut out = Solution::default();
        for (n, net) in self.nets.iter().enumerate() {
            let mut placed: BTreeMap<(i64, i64), usize> = BTreeMap::new();
            for p in &net.paths {
                let (tracks, vias) = &p.geo;
                for (layer, points) in tracks {
                    out.tracks.push(RoutedTrack { net: n, layer: *layer, width: p.style.width, points: points.clone() });
                }
                for &v in vias {
                    let key = ((v.x * 1e4).round() as i64, (v.y * 1e4).round() as i64);
                    match placed.get(&key) {
                        Some(&i) => {
                            let old: &mut RoutedVia = &mut out.vias[i];
                            old.outer = old.outer.min(p.style.via_outer);
                            old.drill = old.drill.min(p.style.via_drill);
                        }
                        None => {
                            placed.insert(key, out.vias.len());
                            out.vias.push(RoutedVia { net: n, pos: v, outer: p.style.via_outer, drill: p.style.via_drill });
                        }
                    }
                }
            }
            out.failures.extend(net.failures.iter().cloned());
        }
        out
    }
}

type Geometry = (Vec<(usize, Vec<Vec2>)>, Vec<Vec2>);

fn bump(v: &mut u16, delta: i32) {
    *v = (*v as i32 + delta) as u16;
}

/// The off-grid move between a grid node and the exact centre of the pad it serves.
fn last_hop(node: Vec2, pad: Vec2, manhattan: bool) -> Vec<Vec2> {
    if manhattan && (node.x - pad.x).abs() > 1e-6 && (node.y - pad.y).abs() > 1e-6 {
        vec![node, Vec2::new(pad.x, node.y), pad]
    } else {
        vec![node, pad]
    }
}

#[inline]
fn shape_bounds(shape: &Shape) -> (f64, f64, f64, f64) {
    match *shape {
        Shape::Disc { c, r } => (c.x - r, c.y - r, c.x + r, c.y + r),
        Shape::Track { a, b, r } => (a.x.min(b.x) - r, a.y.min(b.y) - r, a.x.max(b.x) + r, a.y.max(b.y) + r),
        Shape::Pad { ref core, r } => {
            let min_x = core[0].x.min(core[1].x).min(core[2].x).min(core[3].x) - r;
            let max_x = core[0].x.max(core[1].x).max(core[2].x).max(core[3].x) + r;
            let min_y = core[0].y.min(core[1].y).min(core[2].y).min(core[3].y) - r;
            let max_y = core[0].y.max(core[1].y).max(core[2].y).max(core[3].y) + r;
            (min_x, min_y, max_x, max_y)
        }
        Shape::Rect { min, max } => (min.x, min.y, max.x, max.y),
    }
}

/// Bare gap between the line `a`-`b` and the edge of `shape`.
pub(super) fn track_gap(shape: &Shape, a: Vec2, b: Vec2) -> f64 {
    match *shape {
        Shape::Disc { c, r } => point_segment_dist(c, a, b) - r,
        Shape::Track { a: c, b: d, r } => segment_segment_dist(a, b, c, d) - r,
        Shape::Pad { ref core, r } => core_dist(core, a, b) - r,
        // Only ever asked about hops shorter than a grid step, so the ends decide.
        Shape::Rect { min, max } => rect_dist(a, min, max).min(rect_dist(b, min, max)),
    }
}

/// Turns grid nodes into straight runs per layer, plus the vias between them.
fn path_geometry(grid: &Grid, cells: usize, manhattan: bool, nodes: &[u32], ends: [Option<Vec2>; 2]) -> Geometry {
    let mut tracks: Vec<(usize, Vec<Vec2>)> = Vec::new();
    let mut vias = Vec::new();
    let mut i = 0;
    while i < nodes.len() {
        let layer = nodes[i] as usize / cells;
        let mut j = i;
        while j + 1 < nodes.len() && nodes[j + 1] as usize / cells == layer {
            j += 1;
        }
        let mut pts: Vec<Vec2> = Vec::new();
        if i == 0 {
            if let Some(e) = ends[0] {
                pts.extend(last_hop(grid.pos(nodes[0] as usize % cells), e, manhattan).into_iter().skip(1).rev());
            }
        }
        for k in i..=j {
            let straight = k > i && k < j && {
                let step = |a: usize, b: usize| nodes[b] as i64 - nodes[a] as i64;
                step(k - 1, k) == step(k, k + 1)
            };
            if !straight {
                pts.push(grid.pos(nodes[k] as usize % cells));
            }
        }
        if j + 1 == nodes.len() {
            if let Some(e) = ends[1] {
                pts.extend(last_hop(grid.pos(nodes[j] as usize % cells), e, manhattan).into_iter().skip(1));
            }
        } else {
            vias.push(grid.pos(nodes[j] as usize % cells));
        }
        pts.dedup_by(|a, b| a.dist(*b) < 1e-9);
        if pts.len() >= 2 {
            tracks.push((layer, pts));
        }
        i = j + 1;
    }
    (tracks, vias)
}

fn stamp_obstacle(grid: &Grid, cells: usize, layers: usize, map: &mut ClassMap, o: &Obstacle, delta: i32) {
    let gap = map.style.clearance.max(o.clearance);
    let radius = o.shape.radius();
    let reach = grid.guard(radius + map.style.width * 0.5 + gap) - radius;
    let active_mask = o.layers & ((1u8 << layers) - 1);
    if active_mask.count_ones() == 1 {
        let base = active_mask.trailing_zeros() as usize * cells;
        grid.each_cell(&o.shape, reach, &mut |c| bump(&mut map.track[base + c].hard, delta));
    } else if active_mask != 0 {
        grid.each_cell(&o.shape, reach, &mut |c| {
            let mut m = active_mask;
            while m != 0 {
                let l = m.trailing_zeros() as usize;
                m &= m - 1;
                bump(&mut map.track[l * cells + c].hard, delta);
            }
        });
    }
    grid.each_cell(&o.shape, map.style.via_outer * 0.5 + gap, &mut |c| bump(&mut map.via[c].hard, delta));
}

#[allow(clippy::too_many_arguments)]
fn stamp_path(grid: &Grid, cells: usize, layers: usize, map: &mut ClassMap, geo: &Geometry, style: Style, clearance: f64, delta: i32) {
    let gap = map.style.clearance.max(clearance);
    let (new_r, new_via) = (map.style.width * 0.5, map.style.via_outer * 0.5);
    let r = style.width * 0.5;
    let reach = grid.guard(r + new_r + gap) - r;
    for (layer, pts) in &geo.0 {
        let base = layer * cells;
        for s in pts.windows(2) {
            let shape = Shape::Track { a: s[0], b: s[1], r };
            grid.each_cell(&shape, reach, &mut |c| bump(&mut map.track[base + c].soft, delta));
            grid.each_cell(&shape, new_via + gap, &mut |c| bump(&mut map.via[c].soft, delta));
        }
    }
    let vr = style.via_outer * 0.5;
    for &c in &geo.1 {
        let disc = Shape::Disc { c, r: vr };
        let reach = grid.guard(vr + new_r + gap) - vr;
        grid.each_cell(&disc, reach, &mut |cell| {
            for l in 0..layers {
                bump(&mut map.track[l * cells + cell].soft, delta);
            }
        });
        grid.each_cell(&disc, new_via + gap, &mut |cell| bump(&mut map.via[cell].soft, delta));
    }
}

fn geo_aabb(g: &Geometry) -> (f64, f64, f64, f64) {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (_, pts) in &g.0 {
        for p in pts {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    for v in &g.1 {
        min_x = min_x.min(v.x);
        min_y = min_y.min(v.y);
        max_x = max_x.max(v.x);
        max_y = max_y.max(v.y);
    }
    (min_x, min_y, max_x, max_y)
}

fn crowds(
    a: &Geometry,
    (ax0, ay0, ax1, ay1): (f64, f64, f64, f64),
    sa: Style,
    b: &Geometry,
    (bx0, by0, bx1, by1): (f64, f64, f64, f64),
    sb: Style,
    gap: f64,
) -> bool {
    let (wa, wb, va, vb) = (sa.width * 0.5, sb.width * 0.5, sa.via_outer * 0.5, sb.via_outer * 0.5);
    let pad = wa.max(va) + wb.max(vb) + gap;
    if ax1 + pad < bx0 || bx1 + pad < ax0 || ay1 + pad < by0 || by1 + pad < ay0 {
        return false;
    }
    let near = |d: f64, need: f64| d < need - TOL;
    for (la, pa) in &a.0 {
        for (lb, pb) in &b.0 {
            if la == lb
                && pa.windows(2).any(|s| pb.windows(2).any(|t| near(segment_segment_dist(s[0], s[1], t[0], t[1]), wa + wb + gap)))
            {
                return true;
            }
        }
        if pa.windows(2).any(|s| b.1.iter().any(|&v| near(point_segment_dist(v, s[0], s[1]), wa + vb + gap))) {
            return true;
        }
    }
    for &v in &a.1 {
        if b.1.iter().any(|w| near(v.dist(*w), va + vb + gap))
            || b.0.iter().any(|(_, p)| p.windows(2).any(|t| near(point_segment_dist(v, t[0], t[1]), va + wb + gap)))
        {
            return true;
        }
    }
    false
}

/// Whether the region round `goals` closes on itself within [`ESCAPE_NODES`] nodes.
#[allow(clippy::too_many_arguments)]
fn sealed(map: &ClassMap, goals: &[u32], queue: &mut Vec<u32>, seen: &mut [u32], round: u32, nx: usize, cells: usize, layers: usize, lift: bool) -> bool {
    let open = |node: usize| !map.track[node].blocks(lift);
    queue.clear();
    for &g in goals {
        // The goal's own nodes may lie under soft copper only when lifting is allowed.
        if open(g as usize) && seen[g as usize] != round {
            seen[g as usize] = round;
            queue.push(g);
        }
    }
    let mut at = 0;
    while at < queue.len() {
        if queue.len() > ESCAPE_NODES {
            return false;
        }
        let node = queue[at] as usize;
        at += 1;
        let cell = node % cells;
        let (x, base) = (cell % nx, node - cell);
        let mut visit = |n: usize| {
            if open(n) && seen[n] != round {
                seen[n] = round;
                queue.push(n as u32);
            }
        };
        for dy in [-1i64, 0, 1] {
            for dx in [-1i64, 0, 1] {
                let (tx, tc) = (x as i64 + dx, cell as i64 + dx + dy * nx as i64);
                if tx >= 0 && tx < nx as i64 && tc >= 0 && tc < cells as i64 {
                    visit(base + tc as usize);
                }
            }
        }
        if !map.via[cell].blocks(lift) {
            for l in 0..layers {
                visit(l * cells + cell);
            }
        }
    }
    true
}

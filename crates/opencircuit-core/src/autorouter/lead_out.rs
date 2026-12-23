//! Short, narrow tracks that lead out of closely spaced pads.
//!
//! The pads of a fine-pitch chip leave no room for a track of the net's own width, and seldom line up
//! with the routing grid. Such a pad gets a straight lead-out no wider than itself, along its own axis,
//! to the first grid node where the net's own track fits; routing starts from there.

use super::grid::{track_gap, Grid, Obstacle, Problem, RoutedTrack, Shape, Style, TOL};
use crate::model::Vec2;

/// Furthest a lead-out may run past its pad. The width rules let such a short stretch be as narrow as the pad.
pub(crate) const LONGEST_MM: f64 = 3.0;
/// Within this distance the net's preferred width is worth waiting for.
const PREFERRED_WITHIN_MM: f64 = 2.5;
/// Width that still passes between the lead-outs of two pads 0.5 mm apart, for a net that has no wider way.
const THIN_MM: f64 = 0.2;
/// Clear way ahead that the end of a lead-out needs, so that it isn't walled in.
const AHEAD_MM: f64 = 0.5;

/// Moves every terminal that no track can start from to the end of a lead-out, and returns those.
pub(super) fn lead_out(pb: &mut Problem, grid: &Grid) -> Vec<RoutedTrack> {
    let mut tracks = Vec::new();
    // Room for the tracks that carry on, which later lead-outs have to leave free.
    let mut kept_free: Vec<(usize, u8, Shape, f64)> = Vec::new();
    for n in 0..pb.nets.len() {
        for i in 0..pb.nets[n].terminals.len() {
            let Some((points, next, layer, width, style)) = find(pb, grid, &kept_free, n, i) else { continue };
            let net = &mut pb.nets[n];
            let end = points[1];
            pb.obstacles.push(Obstacle {
                label: format!("the lead-out of {}", net.terminals[i].label),
                shape: Shape::Track { a: points[0], b: end, r: width * 0.5 },
                layers: 1 << layer,
                net: Some(n),
                clearance: style.clearance,
                no_via: false,
            });
            kept_free.push((n, 1 << layer, Shape::Track { a: end, b: next, r: style.width * 0.5 }, style.clearance));
            if !net.styles.contains(&style) {
                net.styles.push(style);
                net.min_width = net.min_width.min(style.width);
            }
            net.terminals[i].pos = end;
            net.terminals[i].radius = style.width * 0.5;
            tracks.push(RoutedTrack { net: n, layer, width, points: points.to_vec() });
        }
    }
    tracks
}

/// Ends of the lead-out, a point further on, its layer and width, and the style of the track that carries on.
fn find(pb: &Problem, grid: &Grid, kept_free: &[(usize, u8, Shape, f64)], n: usize, i: usize) -> Option<([Vec2; 2], Vec2, usize, f64, Style)> {
    let net = &pb.nets[n];
    let t = &net.terminals[i];
    if t.ways_out.is_empty() || t.layers.count_ones() != 1 {
        return None;
    }
    let layer = t.layers.trailing_zeros() as usize;
    let others: Vec<&Obstacle> = pb.obstacles.iter().filter(|o| o.net != Some(n) && o.layers >> layer & 1 == 1).collect();
    let clear = |a: Vec2, b: Vec2, width: f64, clearance: f64| {
        others.iter().all(|o| track_gap(&o.shape, a, b) >= width * 0.5 + clearance.max(o.clearance) - TOL)
    };
    let unblocking = |a: Vec2, b: Vec2, width: f64, clearance: f64| {
        kept_free.iter().filter(|k| k.0 != n && k.1 >> layer & 1 == 1).all(|k| track_gap(&k.2, a, b) >= width * 0.5 + clearance.max(k.3) - TOL)
    };
    // The same test as the occupancy maps make.
    let open = |p: Vec2, s: &Style| {
        pb.edge_distance(p) >= pb.edge_clearance + s.width * 0.5
            && others.iter().all(|o| {
                let r = o.shape.radius();
                track_gap(&o.shape, p, p) >= grid.guard(r + s.width * 0.5 + s.clearance.max(o.clearance)) - r - TOL
            })
    };
    let starts = |p: Vec2, s: &Style| {
        grid.around(p, s.width * 0.5).into_iter().any(|(_, node)| open(node, s) && clear(node, p, s.width, s.clearance))
    };
    let necked = |s: &Style| match net.may_neck {
        true => Style { width: s.width.min(2.0 * t.radius).max(net.min_width), ..*s },
        false => *s,
    };
    if net.styles.iter().any(|s| starts(t.pos, &necked(s))) {
        return None;
    }
    let widest = (2.0 * t.radius).min(net.styles[0].width);
    let mut styles = net.styles.clone();
    let thin = THIN_MM.max(net.least_width);
    if net.may_neck && thin < net.min_width {
        styles.push(Style { width: thin, ..*styles.last()? });
    }
    for (s, style) in styles.iter().enumerate() {
        let reach = if s + 1 < styles.len() { PREFERRED_WITHIN_MM } else { LONGEST_MM };
        let mut best: Option<(f64, [Vec2; 2], Vec2, f64)> = None;
        for (w, way) in t.ways_out.iter().enumerate() {
            let half = way.dist(Vec2::new(0.0, 0.0));
            let along = |mm: f64| Vec2::new(t.pos.x + way.x / half * mm, t.pos.y + way.y / half * mm);
            let mut run = 0.0;
            while run <= reach {
                let end = along(half + run);
                // Turning back under the part is the second choice.
                let cost = run + if w == 0 { 0.0 } else { 1.0 };
                if best.as_ref().is_some_and(|b| b.0 <= cost) {
                    break;
                }
                let steps = ((widest - net.least_width).max(0.0) / 0.05).ceil() as usize;
                let width = (0..=steps).map(|k| (widest - 0.05 * k as f64).max(net.least_width)).find(|&w| clear(t.pos, end, w, style.clearance));
                let Some(width) = width else { break };
                if !unblocking(t.pos, end, width, style.clearance) {
                    break;
                }
                let next = along(half + run + AHEAD_MM);
                if starts(end, style) && open(next, style) && unblocking(end, next, style.width, style.clearance) {
                    best = Some((cost, [t.pos, end], next, width));
                    break;
                }
                run += grid.h * 0.5;
            }
        }
        if let Some((_, points, next, width)) = best {
            return Some((points, next, layer, width, *style));
        }
    }
    None
}

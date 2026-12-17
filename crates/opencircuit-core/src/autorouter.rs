use crate::model::*;
use std::collections::BTreeMap;

/// Automatically routes crisp 45-degree chamfered Manhattan PCB traces & vias
/// for every net in the circuit using Prim's minimum spanning tree per net.
pub fn autoroute_board(circuit: &mut Circuit) {
    circuit.rebuild_nets_from_pins();
    circuit.traces.clear();
    circuit.vias.clear();

    // Collect world coordinates of every pin grouped by net
    let mut net_pins: BTreeMap<String, Vec<Vec2>> = BTreeMap::new();
    for comp in &circuit.components {
        for pin in &comp.pins {
            if pin.net_name.is_empty() {
                continue;
            }
            let world = pin
                .local_position_mm
                .rotate_deg(comp.rotation_deg)
                .add(comp.position_mm);
            net_pins.entry(pin.net_name.clone()).or_default().push(world);
        }
    }

    let mut net_idx: usize = 0;
    for (net_name, points) in net_pins {
        if points.len() < 2 {
            continue;
        }
        let upper = net_name.to_ascii_uppercase();
        let is_gnd = upper == "GND" || upper == "0" || upper == "VSS";
        let is_pwr = upper.starts_with("VCC")
            || upper.starts_with("VDD")
            || upper.starts_with("VIN")
            || upper.ends_with('V');

        let trace_width = if is_pwr || is_gnd { 0.85 } else { 0.45 };
        // Route ground on bottom layer with plated vias so top copper stays clean & readable,
        // and alternate signal layers slightly on dense nets.
        let layer = if is_gnd {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };

        // Prim's MST over pin points
        let n = points.len();
        let mut visited = vec![false; n];
        visited[0] = true;

        for _ in 1..n {
            let mut best_u = 0;
            let mut best_v = 0;
            let mut best_d = f64::INFINITY;
            for u in 0..n {
                if !visited[u] {
                    continue;
                }
                for v in 0..n {
                    if visited[v] {
                        continue;
                    }
                    let d = points[u].dist(points[v]);
                    if d < best_d {
                        best_d = d;
                        best_u = u;
                        best_v = v;
                    }
                }
            }
            visited[best_v] = true;

            let a = points[best_u];
            let b = points[best_v];
            let chamfer_offset = ((net_idx % 5) as f64 - 2.0) * 0.65;
            let poly = route_octilinear(a, b, chamfer_offset);

            circuit.traces.push(TraceSegment {
                net_name: net_name.clone(),
                layer,
                width_mm: trace_width,
                points_mm: poly,
            });
        }

        // Add plated through-hole vias at each ground pin landing
        if is_gnd {
            for pt in &points {
                circuit.vias.push(Via {
                    net_name: net_name.clone(),
                    position_mm: Vec2::new(pt.x + 1.1, pt.y + 1.1),
                    outer_diameter_mm: 1.2,
                    drill_diameter_mm: 0.6,
                });
            }
        }
        net_idx += 1;
    }

    circuit.revision += 1;
}

/// Builds a clean 45-degree chamfered PCB trace path between `a` and `b`.
fn route_octilinear(a: Vec2, b: Vec2, lane_offset: f64) -> Vec<Vec2> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    if dx.abs() < 0.25 || dy.abs() < 0.25 {
        return vec![a, b];
    }

    let diag = dx.abs().min(dy.abs()).min(3.5);
    let sx = dx.signum();
    let sy = dy.signum();

    if dx.abs() >= dy.abs() {
        let mid_x = a.x + dx * 0.5 + lane_offset;
        let corner1 = Vec2::new(mid_x - sx * diag * 0.5, a.y);
        let corner2 = Vec2::new(mid_x + sx * diag * 0.5, b.y);
        // If chamfer overshoots, fall back to crisp single-45° elbow
        if (corner1.x - a.x) * sx < 0.0 || (b.x - corner2.x) * sx < 0.0 {
            let elbow = Vec2::new(b.x - sx * diag, a.y);
            vec![a, elbow, Vec2::new(b.x, a.y + sy * diag), b]
        } else {
            vec![a, corner1, corner2, b]
        }
    } else {
        let mid_y = a.y + dy * 0.5 + lane_offset;
        let corner1 = Vec2::new(a.x, mid_y - sy * diag * 0.5);
        let corner2 = Vec2::new(b.x, mid_y + sy * diag * 0.5);
        if (corner1.y - a.y) * sy < 0.0 || (b.y - corner2.y) * sy < 0.0 {
            let elbow = Vec2::new(a.x, b.y - sy * diag);
            vec![a, elbow, Vec2::new(a.x + sx * diag, b.y), b]
        } else {
            vec![a, corner1, corner2, b]
        }
    }
}

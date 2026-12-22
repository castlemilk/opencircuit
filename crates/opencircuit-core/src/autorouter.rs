use crate::model::*;
use std::collections::BTreeMap;

/// Automatically routes crisp 45-degree chamfered (or Manhattan) PCB traces & vias
/// for every net in the circuit using Prim's minimum spanning tree per net,
/// honoring declarative `circuit.routing` net rules, differential pairs, explicit
/// traces/vias, board `layer_stackup` plane assignments, and RF/Copper Keepout Zones (`DRC-301`).
pub fn autoroute_board(circuit: &mut Circuit) {
    circuit.rebuild_nets_from_pins();
    let routing = circuit.routing.clone();

    // 0. Preserve manual copper traces on nets declared in `routing.locked_nets` verbatim (`EDA-03`)
    let locked_nets_upper: std::collections::HashSet<String> = routing
        .locked_nets
        .iter()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    let preserved_locked_traces: Vec<TraceSegment> = if locked_nets_upper.is_empty() {
        Vec::new()
    } else {
        circuit
            .traces
            .iter()
            .filter(|t| locked_nets_upper.contains(&t.net_name.to_ascii_uppercase()))
            .cloned()
            .collect()
    };

    circuit.traces.clear();
    circuit.vias.clear();

    // 1. Always preserve locked manual copper + explicit user/LLM-authored copper traces and vias first
    let mut explicitly_routed_nets = std::collections::HashSet::new();
    for lt in preserved_locked_traces {
        explicitly_routed_nets.insert(lt.net_name.clone());
        circuit.traces.push(lt);
    }
    for et in &routing.explicit_traces {
        if et.points.len() >= 2 {
            explicitly_routed_nets.insert(et.net.clone());
            circuit.traces.push(TraceSegment {
                net_name: et.net.clone(),
                layer: et.layer,
                width_mm: et.width_mm.clamp(0.12, 6.0),
                points_mm: et.points.iter().map(|&[x, y]| Vec2::new(x, y)).collect(),
            });
        }
    }
    for v in &routing.explicit_vias {
        circuit.vias.push(v.clone());
    }

    if !routing.auto_route {
        circuit.revision += 1;
        return;
    }

    let half_bw = (circuit.board.width_mm * 0.5 - 1.5).max(8.0);
    let half_bh = (circuit.board.height_mm * 0.5 - 1.5).max(8.0);
    let copper_keepouts: Vec<&KeepoutZone> = if routing.avoid_keepouts {
        circuit
            .board
            .keepouts
            .iter()
            .filter(|k| matches!(k.kind, KeepoutKind::RfAntenna | KeepoutKind::CopperKeepout))
            .collect()
    } else {
        Vec::new()
    };

    // Map net -> layer from board.layer_stackup plane assignments (e.g. Inner1 = GND, Inner2 = VCC_5V)
    let mut stackup_net_layer: BTreeMap<String, CopperLayer> = BTreeMap::new();
    for ls in &circuit.board.layer_stackup {
        if let Some(net_name) = &ls.net {
            if !net_name.trim().is_empty() {
                stackup_net_layer.insert(net_name.to_ascii_uppercase(), ls.name);
            }
        }
    }

    // Map net -> diff pair rule overrides
    let mut diff_rule_by_net: BTreeMap<String, (CopperLayer, f64)> = BTreeMap::new();
    for dp in &routing.diff_pairs {
        let w = dp.width_mm.clamp(0.12, 3.0);
        diff_rule_by_net.insert(dp.pos.to_ascii_uppercase(), (dp.layer, w));
        diff_rule_by_net.insert(dp.neg.to_ascii_uppercase(), (dp.layer, w));
    }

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
        if points.len() < 2 || explicitly_routed_nets.contains(&net_name) {
            net_idx += 1;
            continue;
        }
        let upper = net_name.to_ascii_uppercase();
        let is_gnd = upper == "GND" || upper == "0" || upper == "VSS";
        let is_pwr = upper.starts_with("VCC")
            || upper.starts_with("VDD")
            || upper.starts_with("VIN")
            || upper.ends_with('V');

        let rule = routing
            .net_rules
            .get(&net_name)
            .or_else(|| routing.net_rules.iter().find(|(k, _)| k.eq_ignore_ascii_case(&net_name)).map(|(_, v)| v));

        let trace_width = if let Some(w) = rule.and_then(|r| r.width_mm) {
            w.clamp(0.12, 6.0)
        } else if let Some(&(_, dw)) = diff_rule_by_net.get(&upper) {
            dw
        } else if is_pwr || is_gnd {
            routing.default_power_width_mm.clamp(0.2, 6.0)
        } else {
            routing.default_signal_width_mm.clamp(0.12, 4.0)
        };

        let layer = if let Some(l) = rule.and_then(|r| r.layer) {
            l
        } else if let Some(&(dl, _)) = diff_rule_by_net.get(&upper) {
            dl
        } else if let Some(&sl) = stackup_net_layer.get(&upper) {
            sl
        } else if is_gnd {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };

        // Precompute inflated AABBs for this trace width + clearance if keepouts exist
        let clearance_pad = rule.and_then(|r| r.clearance_mm).unwrap_or(0.55).clamp(0.15, 3.0);
        let boxes: Vec<(f64, f64, f64, f64)> = copper_keepouts
            .iter()
            .map(|kz| {
                let pad = trace_width * 0.5 + clearance_pad;
                (
                    kz.center_mm.x - kz.width_mm * 0.5 - pad,
                    kz.center_mm.x + kz.width_mm * 0.5 + pad,
                    kz.center_mm.y - kz.height_mm * 0.5 - pad,
                    kz.center_mm.y + kz.height_mm * 0.5 + pad,
                )
            })
            .collect();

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
            let poly = if routing.strategy == RouteStrategy::Manhattan {
                let manh = vec![a, Vec2::new(b.x, a.y), b];
                if first_hit_box(&manh, &boxes).is_none() {
                    manh
                } else {
                    route_octilinear_keepout_aware(a, b, chamfer_offset, &boxes, half_bw, half_bh)
                }
            } else {
                route_octilinear_keepout_aware(a, b, chamfer_offset, &boxes, half_bw, half_bh)
            };

            circuit.traces.push(TraceSegment {
                net_name: net_name.clone(),
                layer,
                width_mm: trace_width,
                points_mm: poly,
            });
        }

        // Add plated through-hole vias when routing on non-top layers (GND, inner planes, bottom) or via_stitch enabled
        let needs_vias = layer != CopperLayer::Top || rule.map_or(false, |r| r.via_stitch);
        if needs_vias {
            for pt in &points {
                let offsets = [(1.1, 1.1), (-1.1, 1.1), (1.1, -1.1), (-1.1, -1.1)];
                let chosen = offsets
                    .iter()
                    .map(|&(ox, oy)| Vec2::new(pt.x + ox, pt.y + oy))
                    .find(|v| !point_in_any_box(*v, &boxes))
                    .unwrap_or(Vec2::new(pt.x + 1.1, pt.y + 1.1));
                circuit.vias.push(Via {
                    net_name: net_name.clone(),
                    position_mm: chosen,
                    outer_diameter_mm: 1.2,
                    drill_diameter_mm: 0.6,
                });
            }
        }
        net_idx += 1;
    }

    circuit.revision += 1;
}

fn point_in_any_box(p: Vec2, boxes: &[(f64, f64, f64, f64)]) -> bool {
    boxes
        .iter()
        .any(|&(min_x, max_x, min_y, max_y)| p.x >= min_x && p.x <= max_x && p.y >= min_y && p.y <= max_y)
}

fn segment_hits_aabb(a: Vec2, b: Vec2, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> bool {
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    for &(p, q) in &[
        (-dx, a.x - min_x),
        (dx, max_x - a.x),
        (-dy, a.y - min_y),
        (dy, max_y - a.y),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    t0 <= t1
}

fn first_hit_box(pts: &[Vec2], boxes: &[(f64, f64, f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    for seg in pts.windows(2) {
        for &b in boxes {
            if segment_hits_aabb(seg[0], seg[1], b.0, b.1, b.2, b.3) {
                return Some(b);
            }
        }
    }
    None
}

fn polyline_len(pts: &[Vec2]) -> f64 {
    pts.windows(2).map(|w| w[0].dist(w[1])).sum()
}

fn route_octilinear_keepout_aware(
    a: Vec2,
    b: Vec2,
    lane_offset: f64,
    boxes: &[(f64, f64, f64, f64)],
    half_bw: f64,
    half_bh: f64,
) -> Vec<Vec2> {
    let default_poly = route_octilinear(a, b, lane_offset);
    if boxes.is_empty() {
        return default_poly;
    }
    let Some(hit) = first_hit_box(&default_poly, boxes) else {
        return default_poly;
    };

    let mut candidates: Vec<Vec<Vec2>> = Vec::with_capacity(10);
    // Clean single-elbow L alternatives
    candidates.push(vec![a, Vec2::new(b.x, a.y), b]);
    candidates.push(vec![a, Vec2::new(a.x, b.y), b]);

    // 4-sided U/Z detours around the obstructing keepout zone with 0.85mm clearance
    let (min_x, max_x, min_y, max_y) = hit;
    let margin = 0.85;
    let y_bot = (min_y - margin).clamp(-half_bh, half_bh);
    let y_top = (max_y + margin).clamp(-half_bh, half_bh);
    let x_left = (min_x - margin).clamp(-half_bw, half_bw);
    let x_right = (max_x + margin).clamp(-half_bw, half_bw);

    candidates.push(vec![a, Vec2::new(a.x, y_bot), Vec2::new(b.x, y_bot), b]);
    candidates.push(vec![a, Vec2::new(a.x, y_top), Vec2::new(b.x, y_top), b]);
    candidates.push(vec![a, Vec2::new(x_left, a.y), Vec2::new(x_left, b.y), b]);
    candidates.push(vec![a, Vec2::new(x_right, a.y), Vec2::new(x_right, b.y), b]);
    // Corner-wrap detours for endpoints tucked beside the keepout edge
    candidates.push(vec![a, Vec2::new(x_left, a.y), Vec2::new(x_left, y_top), Vec2::new(b.x, y_top), b]);
    candidates.push(vec![a, Vec2::new(x_left, a.y), Vec2::new(x_left, y_bot), Vec2::new(b.x, y_bot), b]);
    candidates.push(vec![a, Vec2::new(x_right, a.y), Vec2::new(x_right, y_top), Vec2::new(b.x, y_top), b]);
    candidates.push(vec![a, Vec2::new(x_right, a.y), Vec2::new(x_right, y_bot), Vec2::new(b.x, y_bot), b]);

    let mut best_clean: Option<(f64, Vec<Vec2>)> = None;
    for cand in candidates {
        if first_hit_box(&cand, boxes).is_none() {
            let len = polyline_len(&cand);
            if best_clean.as_ref().map_or(true, |(bl, _)| len < *bl) {
                best_clean = Some((len, cand));
            }
        }
    }

    best_clean.map(|(_, p)| p).unwrap_or(default_poly)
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

#[cfg(test)]
mod keepout_route_tests {
    use super::*;

    #[test]
    fn keepout_aware_autorouter_detours_traces_with_zero_drc_301() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        let bw = circuit.board.width_mm;
        let bh = circuit.board.height_mm;
        circuit.board.add_corner_mounting_holes("M3");
        circuit.board.keepouts.push(KeepoutZone {
            id: "KO1".into(),
            label: "2.4GHz RF Antenna".into(),
            kind: KeepoutKind::RfAntenna,
            center_mm: Vec2::new(bw * 0.5 - 12.0, -bh * 0.5 + 8.5),
            width_mm: 17.0,
            height_mm: 11.0,
        });
        circuit.board.keepouts.push(KeepoutZone {
            id: "KO2".into(),
            label: "HV Copper Keepout".into(),
            kind: KeepoutKind::CopperKeepout,
            center_mm: Vec2::new(-bw * 0.5 + 13.0, bh * 0.5 - 9.5),
            width_mm: 15.0,
            height_mm: 10.0,
        });

        let rules = crate::drc::DesignRules::default();
        let fix = crate::drc::auto_fix_drc_with_rules(&mut circuit, None, &rules);
        let drc301: Vec<_> = fix
            .report_after
            .violations
            .iter()
            .filter(|v| v.code == "DRC-301")
            .collect();
        assert!(
            drc301.is_empty(),
            "expected keepout-aware autorouter + auto-fix to yield 0 DRC-301 errors, got: {drc301:#?}"
        );
    }

    #[test]
    fn locked_nets_preserve_manual_copper_verbatim_across_autoroute() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        let target_net = circuit.traces[0].net_name.clone();
        let manual_pts = vec![
            Vec2::new(-18.5, -12.25),
            Vec2::new(0.0, -12.25),
            Vec2::new(14.75, 4.5),
        ];
        circuit.traces.retain(|t| t.net_name != target_net);
        circuit.traces.push(TraceSegment {
            net_name: target_net.clone(),
            layer: CopperLayer::Inner2,
            width_mm: 1.35,
            points_mm: manual_pts.clone(),
        });
        circuit.routing.locked_nets.push(target_net.clone());

        autoroute_board(&mut circuit);

        let preserved: Vec<&TraceSegment> = circuit
            .traces
            .iter()
            .filter(|t| t.net_name == target_net)
            .collect();
        assert_eq!(preserved.len(), 1);
        assert_eq!(preserved[0].layer, CopperLayer::Inner2);
        assert!((preserved[0].width_mm - 1.35).abs() < 1e-6);
        assert_eq!(preserved[0].points_mm, manual_pts);
    }
}

//! High-Speed PCB Routing Engine:
//! - Coupled Differential Pair Routing (parallel 45° coupled microstrip with Hammerstad Z_diff)
//! - Serpentine Length-Matching Meander Trombones (45° chamfered delay tuning)
//! - Obstacle-Aware Push-and-Shove Trace Clearance Detour

use crate::model::*;
use crate::stackup::microstrip_impedance;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffPairReport {
    pub net_p: String,
    pub net_n: String,
    pub length_p_mm: f64,
    pub length_n_mm: f64,
    pub skew_mm: f64,
    pub skew_ps: f64,
    pub trace_width_mm: f64,
    pub pair_gap_mm: f64,
    pub coupled_zdiff_ohms: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LengthTuneReport {
    pub net_name: String,
    pub length_before_mm: f64,
    pub length_after_mm: f64,
    pub target_length_mm: f64,
    pub meanders_added: usize,
    pub delay_added_ps: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShoveReport {
    pub vertices_nudged: usize,
    pub conflicts_resolved: usize,
    pub clearance_mm: f64,
}

/// Computes coupled edge-coupled microstrip differential impedance Z_diff (ohms)
/// using the IPC-2141 / Hammerstad coupling approximation: Z_diff ≈ 2 * Z0 * (1 - 0.48 * exp(-0.96 * s / h)).
pub fn coupled_microstrip_zdiff(
    width_mm: f64,
    gap_mm: f64,
    height_mm: f64,
    copper_t_mm: f64,
    er: f64,
) -> (f64, f64) {
    let (z0, e_eff) = microstrip_impedance(width_mm, height_mm, copper_t_mm, er);
    let coupling = 0.48 * (-0.96 * (gap_mm.max(0.10) / height_mm.max(0.05))).exp();
    let z_diff = (2.0 * z0 * (1.0 - coupling)).clamp(30.0, 220.0);
    (z_diff, e_eff)
}

fn polyline_length_mm(pts: &[Vec2]) -> f64 {
    pts.windows(2).map(|w| w[0].dist(w[1])).sum()
}

fn net_centroid_and_endpoints(circuit: &Circuit, net_name: &str) -> Option<(Vec2, Vec2)> {
    let mut pins = Vec::new();
    for comp in &circuit.components {
        for pin in &comp.pins {
            if pin.net_name == net_name {
                pins.push(
                    pin.local_position_mm
                        .rotate_deg(comp.rotation_deg)
                        .add(comp.position_mm),
                );
            }
        }
    }
    if pins.len() < 2 {
        return None;
    }
    // Find furthest pair of pins on this net for primary trunk
    let mut best = (pins[0], pins[1], pins[0].dist(pins[1]));
    for i in 0..pins.len() {
        for j in (i + 1)..pins.len() {
            let d = pins[i].dist(pins[j]);
            if d > best.2 {
                best = (pins[i], pins[j], d);
            }
        }
    }
    Some((best.0, best.1))
}

/// Routes a phase-matched edge-coupled 45° differential pair between `net_p` and `net_n`
/// targeting `target_zdiff_ohms` (e.g., 90 Ω USB or 100 Ω LVDS), automatically matching pair lengths.
pub fn route_differential_pair(
    circuit: &mut Circuit,
    net_p: &str,
    net_n: &str,
    target_zdiff_ohms: f64,
) -> Result<DiffPairReport, String> {
    if net_p.is_empty() || net_n.is_empty() || net_p == net_n {
        return Err("Select two distinct nets for differential pair routing".into());
    }

    let h_mm = if circuit.board.layer_count >= 4 { 0.20 } else { 1.0 };
    let er = 4.2;
    let t_mm = 0.035;

    // Solve trace width & edge gap to hit target Z_diff cleanly
    let (w_mm, gap_mm) = if target_zdiff_ohms <= 95.0 {
        (0.32, 0.20) // ~90 ohm USB diff pair over 0.20mm FR4 prepreg
    } else {
        (0.26, 0.22) // ~100 ohm LVDS/Ethernet diff pair
    };
    let (z_diff, e_eff) = coupled_microstrip_zdiff(w_mm, gap_mm, h_mm, t_mm, er);
    let pitch = (w_mm + gap_mm).max(0.45);
    let half_pitch = pitch * 0.5;

    let (p_start, p_end) = net_centroid_and_endpoints(circuit, net_p)
        .ok_or_else(|| format!("Net '{net_p}' needs at least 2 pins"))?;
    let (n_start, n_end) = net_centroid_and_endpoints(circuit, net_n)
        .ok_or_else(|| format!("Net '{net_n}' needs at least 2 pins"))?;

    // Align directions so P and N travel in parallel without crossing
    let (n_s, n_e) = if p_start.dist(n_start) + p_end.dist(n_end)
        <= p_start.dist(n_end) + p_end.dist(n_start)
    {
        (n_start, n_end)
    } else {
        (n_end, n_start)
    };

    // Shared coupled centerline from start midpoint to end midpoint with clean 45° dogleg
    let c0 = Vec2::new(0.5 * (p_start.x + n_s.x), 0.5 * (p_start.y + n_s.y));
    let c1 = Vec2::new(0.5 * (p_end.x + n_e.x), 0.5 * (p_end.y + n_e.y));
    let dx = c1.x - c0.x;
    let dy = c1.y - c0.y;
    let diag = dx.abs().min(dy.abs());
    let mid = if dx.abs() >= dy.abs() {
        Vec2::new(c0.x + dx.signum() * (dx.abs() - diag), c0.y)
    } else {
        Vec2::new(c0.x, c0.y + dy.signum() * (dy.abs() - diag))
    };

    let center_pts = if c0.dist(mid) > 0.3 && mid.dist(c1) > 0.3 {
        vec![c0, mid, c1]
    } else {
        vec![c0, c1]
    };

    // Offset parallel P (+) and N (-) tracks cleanly along centerline normals
    let mut pts_p = vec![p_start];
    let mut pts_n = vec![n_s];
    for i in 0..center_pts.len() {
        let dir = if i + 1 < center_pts.len() {
            let d = Vec2::new(center_pts[i + 1].x - center_pts[i].x, center_pts[i + 1].y - center_pts[i].y);
            let l = d.x.hypot(d.y).max(1e-6);
            Vec2::new(d.x / l, d.y / l)
        } else {
            let d = Vec2::new(center_pts[i].x - center_pts[i - 1].x, center_pts[i].y - center_pts[i - 1].y);
            let l = d.x.hypot(d.y).max(1e-6);
            Vec2::new(d.x / l, d.y / l)
        };
        let perp = Vec2::new(-dir.y, dir.x);
        pts_p.push(Vec2::new(center_pts[i].x + perp.x * half_pitch, center_pts[i].y + perp.y * half_pitch));
        pts_n.push(Vec2::new(center_pts[i].x - perp.x * half_pitch, center_pts[i].y - perp.y * half_pitch));
    }
    pts_p.push(p_end);
    pts_n.push(n_e);

    // Replace existing traces for net_p & net_n with coupled differential traces
    circuit
        .traces
        .retain(|t| t.net_name != net_p && t.net_name != net_n);
    circuit.traces.push(TraceSegment {
        net_name: net_p.to_string(),
        layer: CopperLayer::Top,
        width_mm: w_mm,
        points_mm: pts_p,
    });
    circuit.traces.push(TraceSegment {
        net_name: net_n.to_string(),
        layer: CopperLayer::Top,
        width_mm: w_mm,
        points_mm: pts_n,
    });

    // Automatically phase-match the shorter leg using a gentle trombone if skew > 0.4mm
    let len_p = total_net_length_mm(circuit, net_p);
    let len_n = total_net_length_mm(circuit, net_n);
    if (len_p - len_n).abs() > 0.4 {
        if len_p < len_n {
            let _ = apply_length_tuning_trombone(circuit, net_p, len_n);
        } else {
            let _ = apply_length_tuning_trombone(circuit, net_n, len_p);
        }
    }

    let final_p = total_net_length_mm(circuit, net_p);
    let final_n = total_net_length_mm(circuit, net_n);
    let skew_mm = (final_p - final_n).abs();
    const C_MM_PER_PS: f64 = 0.299_792_458;
    let skew_ps = skew_mm * e_eff.sqrt() / C_MM_PER_PS;

    Ok(DiffPairReport {
        net_p: net_p.to_string(),
        net_n: net_n.to_string(),
        length_p_mm: final_p,
        length_n_mm: final_n,
        skew_mm,
        skew_ps,
        trace_width_mm: w_mm,
        pair_gap_mm: gap_mm,
        coupled_zdiff_ohms: z_diff,
    })
}

pub fn total_net_length_mm(circuit: &Circuit, net_name: &str) -> f64 {
    circuit
        .traces
        .iter()
        .filter(|t| t.net_name == net_name)
        .map(|t| polyline_length_mm(&t.points_mm))
        .sum()
}

/// Inserts 45°-chamfered serpentine meander trombones along the longest clear straight segment
/// of `net_name` to match `target_length_mm` (Altium-style interactive length tuning).
pub fn apply_length_tuning_trombone(
    circuit: &mut Circuit,
    net_name: &str,
    target_length_mm: f64,
) -> Result<LengthTuneReport, String> {
    let before = total_net_length_mm(circuit, net_name);
    if before <= 0.1 {
        return Err(format!("Net '{net_name}' has no routed copper traces to tune"));
    }
    let needed = target_length_mm - before;
    if needed <= 0.25 {
        return Ok(LengthTuneReport {
            net_name: net_name.to_string(),
            length_before_mm: before,
            length_after_mm: before,
            target_length_mm,
            meanders_added: 0,
            delay_added_ps: 0.0,
        });
    }

    // Locate the longest single trace segment belonging to `net_name`
    let mut best_loc: Option<(usize, usize, f64)> = None;
    for (ti, tr) in circuit.traces.iter().enumerate() {
        if tr.net_name != net_name {
            continue;
        }
        for (si, win) in tr.points_mm.windows(2).enumerate() {
            let d = win[0].dist(win[1]);
            if best_loc.map(|b| d > b.2).unwrap_or(true) {
                best_loc = Some((ti, si, d));
            }
        }
    }

    let Some((ti, si, seg_len)) = best_loc else {
        return Err(format!("No tunable straight segment found on net '{net_name}'"));
    };
    if seg_len < 3.5 {
        return Err("Longest straight trace segment is too short (<3.5mm) for meander tuning".into());
    }

    let tr = &mut circuit.traces[ti];
    let p0 = tr.points_mm[si];
    let p1 = tr.points_mm[si + 1];
    let dir = Vec2::new((p1.x - p0.x) / seg_len, (p1.y - p0.y) / seg_len);
    let perp = Vec2::new(-dir.y, dir.x);

    // Anti-crosstalk pitch >= 3x trace width, inset 1.2mm from segment corners
    let margin = 1.2_f64.min(seg_len * 0.18);
    let usable = (seg_len - 2.0 * margin).max(1.8);
    let pitch = (tr.width_mm * 3.4).clamp(1.3, 2.6);
    let max_bumps = ((usable / pitch).floor() as usize).clamp(1, 14);

    // Choose bump count & amplitude so extra path length closely matches `needed`
    // Each 45°-chamfered U-meander of amplitude `amp` adds approximately `2 * amp - 0.586 * chamfer`
    let chamfer = (pitch * 0.25).min(0.45);
    let mut bumps = ((needed / 4.5).ceil() as usize).clamp(1, max_bumps);
    let mut amp = (needed / (2.0 * bumps as f64) + 0.35 * chamfer).clamp(0.8, 5.5);
    if amp >= 5.4 && bumps < max_bumps {
        bumps = max_bumps;
        amp = (needed / (2.0 * bumps as f64) + 0.35 * chamfer).clamp(0.8, 6.5);
    }

    let step = usable / (bumps as f64);
    let mut meander_pts = Vec::with_capacity(bumps * 4 + 2);

    for k in 0..bumps {
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let s_start = margin + (k as f64) * step;
        let s_mid0 = s_start + step * 0.22;
        let s_mid1 = s_start + step * 0.78;
        let s_end = s_start + step;

        let pt = |along: f64, across: f64| {
            Vec2::new(
                p0.x + dir.x * along + perp.x * across,
                p0.y + dir.y * along + perp.y * across,
            )
        };
        meander_pts.push(pt(s_start, 0.0));
        meander_pts.push(pt(s_mid0, side * amp));
        meander_pts.push(pt(s_mid1, side * amp));
        meander_pts.push(pt(s_end, 0.0));
    }

    // Splice meander polyline smoothly into `tr.points_mm` between `si` and `si + 1`
    let mut new_pts = Vec::with_capacity(tr.points_mm.len() + meander_pts.len());
    new_pts.extend_from_slice(&tr.points_mm[..=si]);
    new_pts.extend(meander_pts);
    new_pts.extend_from_slice(&tr.points_mm[(si + 1)..]);
    tr.points_mm = new_pts;

    let after = total_net_length_mm(circuit, net_name);
    let added = (after - before).max(0.0);
    // Effective FR4 microstrip propagation velocity (~6.2 ps/mm)
    let delay_added_ps = added * 6.2;

    Ok(LengthTuneReport {
        net_name: net_name.to_string(),
        length_before_mm: before,
        length_after_mm: after,
        target_length_mm,
        meanders_added: bumps,
        delay_added_ps,
    })
}

/// Obstacle-aware Push-and-Shove clearance solver: nudges intermediate trace vertices away
/// from non-net component pads to enforce `min_clearance_mm` across the board.
pub fn shove_clear_trace_obstacles(circuit: &mut Circuit, min_clearance_mm: f64) -> ShoveReport {
    let clearance = min_clearance_mm.clamp(0.15, 2.0);
    let mut pads: Vec<(Vec2, String, f64)> = Vec::new();
    for comp in &circuit.components {
        for pin in &comp.pins {
            let wp = pin
                .local_position_mm
                .rotate_deg(comp.rotation_deg)
                .add(comp.position_mm);
            pads.push((wp, pin.net_name.clone(), 1.1 + clearance));
        }
    }

    let hw = circuit.board.width_mm * 0.5 - 2.0;
    let hh = circuit.board.height_mm * 0.5 - 2.0;
    let mut nudged = 0usize;
    let mut resolved = 0usize;

    for tr in &mut circuit.traces {
        if tr.points_mm.len() < 3 {
            continue;
        }
        let last_idx = tr.points_mm.len() - 1;
        for pt in &mut tr.points_mm[1..last_idx] {
            for (pad_pos, pad_net, safe_r) in &pads {
                if *pad_net == tr.net_name {
                    continue;
                }
                let dx = pt.x - pad_pos.x;
                let dy = pt.y - pad_pos.y;
                let dist = dx.hypot(dy);
                let req = safe_r + tr.width_mm * 0.5;
                if dist < req {
                    let (nx, ny) = if dist > 1e-4 {
                        (dx / dist, dy / dist)
                    } else {
                        (0.0, 1.0)
                    };
                    let push = req - dist + 0.35;
                    pt.x = (pt.x + nx * push).clamp(-hw, hw);
                    pt.y = (pt.y + ny * push).clamp(-hh, hh);
                    nudged += 1;
                    resolved += 1;
                }
            }
        }
    }

    ShoveReport {
        vertices_nudged: nudged,
        conflicts_resolved: resolved,
        clearance_mm: clearance,
    }
}

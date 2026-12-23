use crate::autorouter::autoroute_board;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlacementStrategy {
    #[default]
    SignalFlow,
    MinWirelength,
    ThermalSpread,
    CompactGrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutMetrics {
    pub wirelength_before_mm: f64,
    pub wirelength_after_mm: f64,
    pub wirelength_reduction_pct: f64,
    pub overlaps_before: usize,
    pub overlaps_after: usize,
    pub total_trace_length_mm: f64,
    pub trace_count: usize,
    pub via_count: usize,
    pub board_utilization_pct: f64,
    pub iterations_run: usize,
    pub strategy: PlacementStrategy,
}

/// Returns physical courtyard half-extents `(half_w_mm, half_h_mm)` including assembly clearance.
pub fn component_courtyard_half(comp: &Component) -> (f64, f64) {
    let (w, h): (f64, f64) = match comp.footprint {
        PackageFootprint::Smd0603 => (2.4, 1.8),
        PackageFootprint::Smd0805 => (3.0, 2.2),
        PackageFootprint::Smd1206 => (3.8, 2.6),
        PackageFootprint::AxialTht => (6.6, 3.0),
        PackageFootprint::ElectrolyticRadial => (4.6, 4.6),
        PackageFootprint::Led5mm => (3.8, 3.8),
        PackageFootprint::LedSmd => (2.8, 2.4),
        PackageFootprint::Sot23 => (3.2, 2.8),
        PackageFootprint::To220 => (6.2, 4.4),
        PackageFootprint::Soic8 => (5.2, 4.6),
        PackageFootprint::Dip8 => (6.2, 4.8),
        PackageFootprint::Qfp32 => (7.2, 7.2),
        PackageFootprint::Terminal2P => (4.8, 6.2),
        PackageFootprint::InductorShielded => (5.6, 5.6),
    };
    // A few real packages reach further than the footprint choice they share.
    let (w, h) = crate::footprints::land_pattern(comp).map_or((w, h), |p| {
        let (w, h) = p.body_mm.map_or((w, h), |[x0, y0, x1, y1]| {
            let far = Vec2::new(x0.abs().max(x1.abs()), y0.abs().max(y1.abs())).rotate_deg(p.turn_deg);
            (w.max(far.x.abs() + 0.25), h.max(far.y.abs() + 0.25))
        });
        p.lands.iter().enumerate().fold((w, h), |(w, h): (f64, f64), (i, land)| {
            let (at, size) = (p.local_mm(i), land.size_mm.rotate_deg(p.turn_deg));
            (w.max(at.x.abs() + size.x.abs() * 0.5 + 0.25), h.max(at.y.abs() + size.y.abs() * 0.5 + 0.25))
        })
    });
    let rot = (comp.rotation_deg.rem_euclid(180.0) - 90.0).abs();
    if rot < 45.0 {
        (h, w)
    } else {
        (w, h)
    }
}

/// Computes Half-Perimeter Wire Length (HPWL) over all non-ground signal nets in millimeters.
pub fn compute_hpwl_mm(circuit: &Circuit) -> f64 {
    let mut net_pts: BTreeMap<String, Vec<Vec2>> = BTreeMap::new();
    for comp in &circuit.components {
        for pin in &comp.pins {
            if pin.net_name.is_empty()
                || pin.net_name.eq_ignore_ascii_case("GND")
                || pin.net_name == "0"
                || pin.net_name.eq_ignore_ascii_case("VSS")
            {
                continue;
            }
            let wp = pin
                .local_position_mm
                .rotate_deg(comp.rotation_deg)
                .add(comp.position_mm);
            net_pts.entry(pin.net_name.clone()).or_default().push(wp);
        }
    }

    let mut total = 0.0;
    for pts in net_pts.values() {
        if pts.len() < 2 {
            continue;
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in pts {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
        total += (max_x - min_x) + (max_y - min_y);
    }
    total
}

/// Counts overlapping component courtyard pairs.
pub fn count_courtyard_overlaps(circuit: &Circuit) -> usize {
    let mut count = 0;
    let n = circuit.components.len();
    for i in 0..n {
        let a = &circuit.components[i];
        let (aw, ah) = component_courtyard_half(a);
        for j in (i + 1)..n {
            let b = &circuit.components[j];
            let (bw, bh) = component_courtyard_half(b);
            let dx = (a.position_mm.x - b.position_mm.x).abs();
            let dy = (a.position_mm.y - b.position_mm.y).abs();
            if dx < (aw + bw - 0.15) && dy < (ah + bh - 0.15) {
                count += 1;
            }
        }
    }
    count
}

/// Total routed copper trace length across all segments in mm.
pub fn compute_total_trace_length_mm(circuit: &Circuit) -> f64 {
    circuit
        .traces
        .iter()
        .map(|t| {
            t.points_mm
                .windows(2)
                .map(|w| w[0].dist(w[1]))
                .sum::<f64>()
        })
        .sum()
}

/// Estimates DC trace resistance in Ohms for 1 oz (35 µm) copper at 25°C.
pub fn estimate_trace_resistance_ohms(length_mm: f64, width_mm: f64) -> f64 {
    // Copper resistivity rho = 1.68e-8 Ohm*m, thickness t = 35e-6 m -> R_sq ≈ 0.00048 Ohm/square
    let r_sheet = 0.00048;
    r_sheet * (length_mm.max(0.0) / width_mm.max(0.1))
}

/// Scrambles component positions deterministically into a messy unplaced layout
/// so engineers can test & visualize the Placement Optimizer live!
pub fn scramble_placement(circuit: &mut Circuit, seed: u64) {
    let half_w = (circuit.board.width_mm * 0.5 - 10.0).max(12.0);
    let half_h = (circuit.board.height_mm * 0.5 - 10.0).max(10.0);
    let mut state = seed.wrapping_add(0x9E3779B97F4A7C15);

    let mut next_unit = || -> f64 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bits = (state >> 11) as f64 / ((1u64 << 53) as f64);
        bits * 2.0 - 1.0
    };

    for comp in &mut circuit.components {
        comp.position_mm.x = (next_unit() * half_w).round();
        comp.position_mm.y = (next_unit() * half_h).round();
    }
    autoroute_board(circuit);
}

/// Runs a multi-stage Force-Directed + Overlap-Legalization + Grid-Snap PCB Placement Optimizer
/// minimizing HPWL wirelength, respecting signal flow, eliminating courtyard overlaps, and re-routing!
pub fn optimize_placement(
    circuit: &mut Circuit,
    strategy: PlacementStrategy,
    sim_frame: Option<&SimulationFrame>,
) -> LayoutMetrics {
    circuit.rebuild_nets_from_pins();
    let n = circuit.components.len();
    let wire_before = compute_hpwl_mm(circuit);
    let overlaps_before = count_courtyard_overlaps(circuit);

    if n == 0 {
        return LayoutMetrics {
            wirelength_before_mm: 0.0,
            wirelength_after_mm: 0.0,
            wirelength_reduction_pct: 0.0,
            overlaps_before: 0,
            overlaps_after: 0,
            total_trace_length_mm: 0.0,
            trace_count: 0,
            via_count: 0,
            board_utilization_pct: 0.0,
            iterations_run: 0,
            strategy,
        };
    }

    let half_bw = (circuit.board.width_mm * 0.5 - 6.5).max(14.0);
    let half_bh = (circuit.board.height_mm * 0.5 - 6.5).max(12.0);

    // Build undirected unique edge list `(i, j, w)` with `i < j` so each pair computes sqrt ONCE per iter!
    let mut edges: Vec<(usize, usize, f64)> = Vec::new();
    let mut net_members: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, comp) in circuit.components.iter().enumerate() {
        for pin in &comp.pins {
            if pin.net_name.is_empty()
                || pin.net_name.eq_ignore_ascii_case("GND")
                || pin.net_name == "0"
                || pin.net_name.eq_ignore_ascii_case("VSS")
            {
                continue;
            }
            let list = net_members.entry(pin.net_name.as_str()).or_default();
            if !list.contains(&i) {
                list.push(i);
            }
        }
    }
    for members in net_members.values() {
        if members.len() < 2 {
            continue;
        }
        let w = 1.0 / (members.len() as f64 - 1.0).powf(0.65);
        for a in 0..members.len() {
            for b in (a + 1)..members.len() {
                edges.push((members[a], members[b], w));
            }
        }
    }

    // Precompute per-component signal-flow anchor stiffness
    let anchor_ks: Vec<f64> = circuit
        .components
        .iter()
        .map(|c| match c.kind {
            ComponentKind::VoltageSource
            | ComponentKind::CurrentSource
            | ComponentKind::Clock => 0.34,
            ComponentKind::Led | ComponentKind::Probe => 0.24,
            _ => 0.10,
        })
        .collect();

    // Power / heat weight per component for ThermalSpread
    let heat_weights: Vec<f64> = circuit
        .components
        .iter()
        .map(|c| {
            sim_frame
                .and_then(|f| f.component_states.get(&c.id))
                .map(|s| (s.power_w * 3.0 + (s.temperature_c - 25.0).max(0.0) * 0.05).clamp(0.0, 5.0))
                .unwrap_or_else(|| {
                    if matches!(
                        c.footprint,
                        PackageFootprint::To220 | PackageFootprint::AxialTht | PackageFootprint::InductorShielded
                    ) {
                        1.2
                    } else {
                        0.1
                    }
                })
        })
        .collect();

    // Signal-flow target X anchors (Left = Sources/Inputs, Middle = Conditioning/Switching/ICs, Right = Outputs/LEDs)
    let flow_target_x: Vec<Option<f64>> = circuit
        .components
        .iter()
        .map(|c| match c.kind {
            ComponentKind::VoltageSource | ComponentKind::CurrentSource | ComponentKind::Clock => {
                Some(-half_bw * 0.80)
            }
            ComponentKind::Capacitor => Some(-half_bw * 0.42),
            ComponentKind::Inductor | ComponentKind::MosfetN | ComponentKind::MosfetP | ComponentKind::BjtNpn => {
                Some(-half_bw * 0.05)
            }
            ComponentKind::OpAmp
            | ComponentKind::LogicAnd
            | ComponentKind::LogicOr
            | ComponentKind::LogicNot
            | ComponentKind::LogicNand
            | ComponentKind::LogicXor => Some(0.0),
            ComponentKind::Led | ComponentKind::Probe => Some(half_bw * 0.74),
            _ => None,
        })
        .collect();

    let mut pos: Vec<Vec2> = circuit.components.iter().map(|c| c.position_mm).collect();
    let courtyards: Vec<(f64, f64)> = circuit
        .components
        .iter()
        .map(component_courtyard_half)
        .collect();

    if strategy == PlacementStrategy::CompactGrid {
        // Topological signal-flow sorted neat grid layout
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| {
            let xa = flow_target_x[a].unwrap_or(0.0);
            let xb = flow_target_x[b].unwrap_or(0.0);
            xa.total_cmp(&xb).then_with(|| circuit.components[a].id.cmp(&circuit.components[b].id))
        });
        let cols = ((n as f64 * 1.35).sqrt().ceil() as usize).max(2);
        let rows = (n + cols - 1) / cols;
        let step_x = ((half_bw * 1.85) / (cols.saturating_sub(1).max(1) as f64)).min(18.0);
        let step_y = ((half_bh * 1.75) / (rows.saturating_sub(1).max(1) as f64)).min(16.0);
        for (slot, &idx) in order.iter().enumerate() {
            let col = slot / rows;
            let row = slot % rows;
            let x = -step_x * (cols.saturating_sub(1) as f64) * 0.5 + col as f64 * step_x;
            let y = -step_y * (rows.saturating_sub(1) as f64) * 0.5 + row as f64 * step_y;
            pos[idx] = Vec2::new(x, y);
        }
    }

    let iterations = 220usize;
    let clearance = match strategy {
        PlacementStrategy::ThermalSpread => 4.2,
        PlacementStrategy::CompactGrid => 2.2,
        _ => 2.8,
    };

    let mut forces = vec![Vec2::new(0.0, 0.0); n];
    for iter in 0..iterations {
        let temp = 1.0 - (iter as f64 / iterations as f64);
        let step_cap = 0.45 + 3.2 * temp;
        forces.fill(Vec2::new(0.0, 0.0));

        // 1. Net attraction forces (symmetric edge pass -> 2x fewer sqrts!)
        let k_attract = match strategy {
            PlacementStrategy::MinWirelength => 0.16,
            PlacementStrategy::ThermalSpread => 0.09,
            PlacementStrategy::CompactGrid => 0.05,
            PlacementStrategy::SignalFlow => 0.13,
        };
        for &(i, j, w) in &edges {
            let dx = pos[j].x - pos[i].x;
            let dy = pos[j].y - pos[i].y;
            let ideal_dist = courtyards[i].0 + courtyards[j].0 + clearance;
            let dist2 = dx * dx + dy * dy;
            if dist2 > ideal_dist * ideal_dist {
                let dist = dist2.sqrt();
                let pull = ((dist - ideal_dist) * k_attract * w) / dist;
                let fx = dx * pull;
                let fy = dy * pull;
                forces[i].x += fx;
                forces[i].y += fy;
                forces[j].x -= fx;
                forces[j].y -= fy;
            }
        }

        // 2. Signal-flow left-to-right stage anchoring (Sources Left -> Switching/ICs Center -> Outputs Right)
        if matches!(strategy, PlacementStrategy::SignalFlow | PlacementStrategy::ThermalSpread) {
            for i in 0..n {
                if let Some(tx) = flow_target_x[i] {
                    forces[i].x += (tx - pos[i].x) * anchor_ks[i];
                }
            }
        }

        // 3. Courtyard non-overlap + thermal repulsion
        let is_thermal = strategy == PlacementStrategy::ThermalSpread;
        for i in 0..n {
            let pix = pos[i].x;
            let piy = pos[i].y;
            let cix = courtyards[i].0 + clearance;
            let ciy = courtyards[i].1 + clearance;
            for j in (i + 1)..n {
                let mut dx = pix - pos[j].x;
                let mut dy = piy - pos[j].y;
                let min_dx = cix + courtyards[j].0;
                let min_dy = ciy + courtyards[j].1;
                let adx = dx.abs();
                let ady = dy.abs();
                let ov_x = min_dx - adx;
                let ov_y = min_dy - ady;

                if ov_x > 0.0 && ov_y > 0.0 {
                    if adx < 1e-4 && ady < 1e-4 {
                        dx = 0.5 * ((i as f64) - (j as f64)).signum();
                        dy = 0.35;
                    }
                    // Strong overlap separation along minimum penetration axis
                    if ov_x < ov_y {
                        let push = ov_x * 0.62 * dx.signum();
                        forces[i].x += push;
                        forces[j].x -= push;
                    } else {
                        let push = ov_y * 0.62 * dy.signum();
                        forces[i].y += push;
                        forces[j].y -= push;
                    }
                }

                // Extra thermal spread force between hot components (squared-distance early exit!)
                if is_thermal {
                    let h = heat_weights[i] * heat_weights[j];
                    if h > 0.25 {
                        let dist2 = (dx * dx + dy * dy).max(9.0);
                        if dist2 < 784.0 {
                            let dist = dist2.sqrt();
                            let rep = (h * 42.0) / (dist2 * dist);
                            forces[i].x += dx * rep;
                            forces[i].y += dy * rep;
                            forces[j].x -= dx * rep;
                            forces[j].y -= dy * rep;
                        }
                    }
                }
            }
        }

        // 4. Gentle centering & corner mounting-hole keepout (squared-distance early exit!)
        let mx = circuit.board.width_mm * 0.5 - 4.2;
        let mz = circuit.board.height_mm * 0.5 - 4.2;
        let mounts = [(-mx, -mz), (mx, -mz), (mx, mz), (-mx, mz)];

        for i in 0..n {
            forces[i].y += -pos[i].y * 0.008;
            let keep = courtyards[i].0.max(courtyards[i].1) + 4.0;
            let keep2 = keep * keep;
            for (hole_x, hole_y) in mounts {
                let dx = pos[i].x - hole_x;
                let dy = pos[i].y - hole_y;
                let dist2 = dx * dx + dy * dy;
                if dist2 < keep2 {
                    let dist = dist2.sqrt().max(0.1);
                    let push = ((keep - dist) * 0.7) / dist;
                    forces[i].x += dx * push;
                    forces[i].y += dy * push;
                }
            }

            let mag2 = forces[i].x * forces[i].x + forces[i].y * forces[i].y;
            if mag2 > step_cap * step_cap {
                let scale = step_cap / mag2.sqrt();
                forces[i].x *= scale;
                forces[i].y *= scale;
            }
            pos[i].x = (pos[i].x + forces[i].x).clamp(-half_bw + courtyards[i].0 * 0.5, half_bw - courtyards[i].0 * 0.5);
            pos[i].y = (pos[i].y + forces[i].y).clamp(-half_bh + courtyards[i].1 * 0.5, half_bh - courtyards[i].1 * 0.5);
        }
    }

    // Final hard legalization & 1.0mm manufacturing grid snap
    for _ in 0..40 {
        let mut any_overlap = false;
        for i in 0..n {
            for j in (i + 1)..n {
                let dx = pos[i].x - pos[j].x;
                let dy = pos[i].y - pos[j].y;
                let min_dx = courtyards[i].0 + courtyards[j].0 + 1.2;
                let min_dy = courtyards[i].1 + courtyards[j].1 + 1.2;
                let ov_x = min_dx - dx.abs();
                let ov_y = min_dy - dy.abs();
                if ov_x > 0.0 && ov_y > 0.0 {
                    any_overlap = true;
                    if ov_x < ov_y {
                        let s = if dx >= 0.0 { 1.0 } else { -1.0 };
                        pos[i].x += ov_x * 0.52 * s;
                        pos[j].x -= ov_x * 0.52 * s;
                    } else {
                        let s = if dy >= 0.0 { 1.0 } else { -1.0 };
                        pos[i].y += ov_y * 0.52 * s;
                        pos[j].y -= ov_y * 0.52 * s;
                    }
                }
            }
        }
        for i in 0..n {
            pos[i].x = pos[i].x.clamp(-half_bw + courtyards[i].0 * 0.4, half_bw - courtyards[i].0 * 0.4);
            pos[i].y = pos[i].y.clamp(-half_bh + courtyards[i].1 * 0.4, half_bh - courtyards[i].1 * 0.4);
        }
        if !any_overlap {
            break;
        }
    }

    for (i, comp) in circuit.components.iter_mut().enumerate() {
        comp.position_mm.x = (pos[i].x * 2.0).round() * 0.5;
        comp.position_mm.y = (pos[i].y * 2.0).round() * 0.5;
    }

    autoroute_board(circuit);

    let wire_after = compute_hpwl_mm(circuit);
    let overlaps_after = count_courtyard_overlaps(circuit);
    let total_trace_length_mm = compute_total_trace_length_mm(circuit);
    let reduction = if wire_before > 1e-3 {
        ((wire_before - wire_after) / wire_before) * 100.0
    } else {
        0.0
    };

    let used_area: f64 = courtyards.iter().map(|(w, h)| 4.0 * w * h).sum();
    let board_area = (circuit.board.width_mm * circuit.board.height_mm).max(1.0);

    LayoutMetrics {
        wirelength_before_mm: wire_before,
        wirelength_after_mm: wire_after,
        wirelength_reduction_pct: reduction,
        overlaps_before,
        overlaps_after,
        total_trace_length_mm,
        trace_count: circuit.traces.len(),
        via_count: circuit.vias.len(),
        board_utilization_pct: (used_area / board_area * 100.0).min(100.0),
        iterations_run: iterations,
        strategy,
    }
}

/// Snaps every component cleanly onto a standard prototyping grid pitch (e.g. 2.54mm / 0.1" imperial
/// breadboard & perfboard pitch), nudging non-DIP components clear of the central breadboard IC valley
/// and centering DIP/SOIC ICs to straddle the channel cleanly, then re-routes jumpers/traces.
pub fn snap_components_to_pitch(circuit: &mut Circuit, pitch_mm: f64) {
    let pitch = pitch_mm.clamp(0.5, 10.0);
    let max_x = (circuit.board.width_mm * 0.5 - 6.0).max(5.0);
    let max_y = (circuit.board.height_mm * 0.5 - 9.0).max(5.0);
    let is_bb = circuit.board.style == BoardStyle::Breadboard;

    for comp in &mut circuit.components {
        let mut sx = (comp.position_mm.x / pitch).round() * pitch;
        let mut sy = (comp.position_mm.y / pitch).round() * pitch;
        sx = sx.clamp(-max_x, max_x);
        sy = sy.clamp(-max_y, max_y);

        if is_bb {
            let is_ic = matches!(
                comp.footprint,
                PackageFootprint::Dip8 | PackageFootprint::Soic8 | PackageFootprint::Qfp32
            );
            if is_ic && sy.abs() < 6.0 {
                // DIP / SOIC packages naturally straddle the central breadboard trench (y = 0)
                sy = 0.0;
            } else if !is_ic && sy.abs() < 2.6 {
                // Keep discrete components out of the center valley
                sy = if sy >= 0.0 { pitch * 2.0 } else { -pitch * 2.0 };
            }
        }

        comp.position_mm.x = (sx * 100.0).round() / 100.0;
        comp.position_mm.y = (sy * 100.0).round() / 100.0;
    }

    autoroute_board(circuit);
}

#[cfg(test)]
mod board_style_tests {
    use super::*;
    use crate::presets::load_preset;
    use crate::yaml_ir::{compile_yaml, export_yaml};

    #[test]
    fn board_style_roundtrips_yaml_and_snaps_to_2_54mm() {
        let mut c = load_preset("mosfet_led_driver").expect("preset exists");
        c.board.style = BoardStyle::Breadboard;
        snap_components_to_pitch(&mut c, 2.54);
        for comp in &c.components {
            let rem_x = (comp.position_mm.x / 2.54).fract().abs();
            assert!(rem_x < 0.02 || (1.0 - rem_x) < 0.02, "x not snapped: {}", comp.position_mm.x);
        }
        let yaml = export_yaml(&c).expect("export yaml");
        assert!(yaml.contains("style: breadboard"), "yaml should serialize style: {yaml}");
        let (rebuilt, _) = compile_yaml(&yaml).expect("compile yaml");
        assert_eq!(rebuilt.board.style, BoardStyle::Breadboard);
        assert!(rebuilt.board.surface_y_mm() > 4.0);
    }
}

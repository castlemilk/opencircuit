use crate::layout::{component_courtyard_half, estimate_trace_resistance_ohms};
use crate::model::*;
use crate::pads::{board_pads, component_pads, BoardPad, Rounded};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleCategory {
    Drc,
    Erc,
    Thermal,
    Dfm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignRules {
    pub min_trace_width_mm: f64,
    pub power_net_min_width_mm: f64,
    pub min_clearance_mm: f64,
    pub min_edge_clearance_mm: f64,
    pub min_via_drill_mm: f64,
    pub min_annular_ring_mm: f64,
    pub check_acid_traps: bool,
    pub check_mask_slivers: bool,
}

impl Default for DesignRules {
    fn default() -> Self {
        Self {
            min_trace_width_mm: 0.15,
            power_net_min_width_mm: 0.60,
            min_clearance_mm: 0.20,
            min_edge_clearance_mm: 1.50,
            min_via_drill_mm: 0.30,
            min_annular_ring_mm: 0.15,
            check_acid_traps: true,
            check_mask_slivers: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleViolation {
    pub code: String,
    pub category: RuleCategory,
    pub severity: RuleSeverity,
    pub message: String,
    pub component_id: Option<String>,
    pub net_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrcErcReport {
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub info_count: usize,
    pub violations: Vec<RuleViolation>,
}

/// Resolves effective `DesignRules` from optional `circuit.constraints` (fab profile + overrides).
pub fn resolve_design_rules_for_circuit(circuit: &Circuit) -> DesignRules {
    let mut r = DesignRules::default();
    let Some(c) = &circuit.constraints else {
        return r;
    };
    if let Some(ref prof) = c.fab_profile {
        match prof.to_ascii_lowercase().as_str() {
            "jlcpcb_4l_standard" | "jlcpcb" => {
                r.min_trace_width_mm = 0.13;
                r.min_clearance_mm = 0.13;
                r.min_via_drill_mm = 0.30;
                r.min_annular_ring_mm = 0.125;
                r.min_edge_clearance_mm = 0.50;
            }
            "oshpark_2l" | "oshpark" => {
                r.min_trace_width_mm = 0.15;
                r.min_clearance_mm = 0.15;
                r.min_via_drill_mm = 0.254;
                r.min_annular_ring_mm = 0.127;
                r.min_edge_clearance_mm = 0.38;
            }
            "pcbway_hdi" | "hdi" => {
                r.min_trace_width_mm = 0.10;
                r.min_clearance_mm = 0.10;
                r.min_via_drill_mm = 0.15;
                r.min_annular_ring_mm = 0.10;
                r.min_edge_clearance_mm = 0.40;
            }
            _ => {}
        }
    }
    if let Some(v) = c.min_trace_width_mm { r.min_trace_width_mm = v; }
    if let Some(v) = c.min_clearance_mm { r.min_clearance_mm = v; }
    if let Some(v) = c.min_edge_clearance_mm { r.min_edge_clearance_mm = v; }
    if let Some(v) = c.power_net_min_width_mm { r.power_net_min_width_mm = v; }
    if let Some(v) = c.min_via_drill_mm { r.min_via_drill_mm = v; }
    if let Some(v) = c.min_annular_ring_mm { r.min_annular_ring_mm = v; }
    if let Some(v) = c.check_acid_traps { r.check_acid_traps = v; }
    r
}

/// Runs full PCB Design Rule Checks (DRC), Electrical Rule Checks (ERC),
/// Manufacturing DFM checks, and Thermal/Power Integrity verification using `circuit.constraints` (or defaults).
pub fn run_drc_erc(circuit: &Circuit, sim_frame: Option<&SimulationFrame>) -> DrcErcReport {
    let rules = resolve_design_rules_for_circuit(circuit);
    run_drc_erc_with_rules(circuit, sim_frame, &rules)
}

/// Evaluates declarative `assertions:` contracts against live MNA simulation & DRC results.
pub fn evaluate_circuit_assertions(
    circuit: &Circuit,
    sim_frame: Option<&SimulationFrame>,
    drc: &DrcErcReport,
) -> AssertionReport {
    let mut outcomes = Vec::with_capacity(circuit.assertions.len());
    for a in &circuit.assertions {
        let outcome = match a.kind {
            AssertionKind::DrcClean => {
                let max_err = a.max_errors.unwrap_or(0);
                let passed = drc.error_count <= max_err;
                AssertionOutcome {
                    id: a.id.clone(),
                    kind: a.kind,
                    passed,
                    measured: format!("{} error(s)", drc.error_count),
                    expected: format!("<= {max_err} error(s)"),
                    detail: if passed {
                        "DRC/ERC clean".into()
                    } else {
                        format!("{} DRC/ERC errors exceed limit {max_err}", drc.error_count)
                    },
                }
            }
            AssertionKind::NetVoltage => {
                let net_name = a.net.as_deref().unwrap_or("");
                if let Some(v) = sim_frame.and_then(|f| f.node_voltages_v.get(net_name)).copied() {
                    let (passed, expected) = if let Some(target) = a.target_v {
                        let tol = a.tolerance_pct.unwrap_or(5.0).max(0.01);
                        let band = (target.abs() * tol * 0.01).max(0.02);
                        ((v - target).abs() <= band, format!("{target:.3}V ±{tol:.1}%"))
                    } else {
                        let lo = a.min_v.unwrap_or(f64::NEG_INFINITY);
                        let hi = a.max_v.unwrap_or(f64::INFINITY);
                        (v >= lo && v <= hi, format!("[{lo:.2}V, {hi:.2}V]"))
                    };
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed,
                        measured: format!("{v:.3}V"),
                        expected: expected.clone(),
                        detail: format!("Net '{net_name}' measured {v:.3}V vs {expected}"),
                    }
                } else {
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed: false,
                        measured: "missing".into(),
                        expected: format!("net '{net_name}' simulated"),
                        detail: format!("Net '{net_name}' not found in simulation frame"),
                    }
                }
            }
            AssertionKind::MaxTempC => {
                let cid = a.component.as_deref().unwrap_or("");
                let limit = a.max_c.unwrap_or(85.0);
                if let Some(st) = sim_frame.and_then(|f| f.component_states.get(cid)) {
                    let passed = st.temperature_c <= limit;
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed,
                        measured: format!("{:.1}°C", st.temperature_c),
                        expected: format!("<= {limit:.1}°C"),
                        detail: format!("Component '{cid}' junction {:.1}°C vs limit {limit:.1}°C", st.temperature_c),
                    }
                } else {
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed: false,
                        measured: "missing".into(),
                        expected: format!("<= {limit:.1}°C"),
                        detail: format!("Component '{cid}' not found in simulation frame"),
                    }
                }
            }
            AssertionKind::ComponentCurrentMa => {
                let cid = a.component.as_deref().unwrap_or("");
                let lo = a.min_ma.unwrap_or(0.0);
                let hi = a.max_ma.unwrap_or(f64::INFINITY);
                if let Some(st) = sim_frame.and_then(|f| f.component_states.get(cid)) {
                    let ma = st.current_a.abs() * 1000.0;
                    let passed = ma >= lo && ma <= hi;
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed,
                        measured: format!("{ma:.2}mA"),
                        expected: format!("[{lo:.2}mA, {hi:.2}mA]"),
                        detail: format!("Component '{cid}' current {ma:.2}mA"),
                    }
                } else {
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed: false,
                        measured: "missing".into(),
                        expected: format!("[{lo:.2}mA, {hi:.2}mA]"),
                        detail: format!("Component '{cid}' not found in simulation frame"),
                    }
                }
            }
            AssertionKind::LedActive => {
                let cid = a.component.as_deref().unwrap_or("");
                let min_lum = a.min_luminance.unwrap_or(0.05);
                if let Some(st) = sim_frame.and_then(|f| f.component_states.get(cid)) {
                    let passed = st.luminance >= min_lum;
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed,
                        measured: format!("lum={:.2}", st.luminance),
                        expected: format!(">= {min_lum:.2}"),
                        detail: format!("LED '{cid}' luminance {:.2}", st.luminance),
                    }
                } else {
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed: false,
                        measured: "missing".into(),
                        expected: format!(">= {min_lum:.2}"),
                        detail: format!("LED '{cid}' not found in simulation frame"),
                    }
                }
            }
            AssertionKind::TotalPowerW => {
                let max_w = a.max_w.unwrap_or(5.0);
                if let Some(frame) = sim_frame {
                    let passed = frame.total_power_w <= max_w;
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed,
                        measured: format!("{:.4}W", frame.total_power_w),
                        expected: format!("<= {max_w:.3}W"),
                        detail: format!("Board total power {:.4}W vs budget {max_w:.3}W", frame.total_power_w),
                    }
                } else {
                    AssertionOutcome {
                        id: a.id.clone(),
                        kind: a.kind,
                        passed: false,
                        measured: "no sim".into(),
                        expected: format!("<= {max_w:.3}W"),
                        detail: "Simulation frame unavailable".into(),
                    }
                }
            }
        };
        outcomes.push(outcome);
    }
    let total = outcomes.len();
    let passed = outcomes.iter().filter(|o| o.passed).count();
    let failed = total - passed;
    AssertionReport {
        total,
        passed,
        failed,
        all_passed: failed == 0,
        outcomes,
    }
}

/// Two parts' pads closer than this leave less than 0.1 mm of solder mask between their openings.
const MIN_PAD_GAP_MM: f64 = 0.2;

fn point_to_segment_dist(p: Vec2, a: Vec2, b: Vec2) -> f64 {
    let vx = b.x - a.x;
    let vy = b.y - a.y;
    let len2 = vx * vx + vy * vy;
    if len2 < 1e-9 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * vx + (p.y - a.y) * vy) / len2).clamp(0.0, 1.0);
    let proj = Vec2::new(a.x + t * vx, a.y + t * vy);
    p.dist(proj)
}

/// Exact slab-intersection test for a 2D segment against an axis-aligned rectangle.
fn segment_intersects_aabb(a: Vec2, b: Vec2, min_x: f64, max_x: f64, min_y: f64, max_y: f64) -> bool {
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

/// Runs configurable Constraint Matrix DRC, ERC, DFM (Acid-Trap, Solder-Mask Sliver,
/// Annular Ring, Power Net Class), and Thermal/Power Integrity verification.
pub fn run_drc_erc_with_rules(
    circuit: &Circuit,
    sim_frame: Option<&SimulationFrame>,
    rules: &DesignRules,
) -> DrcErcReport {
    let mut violations = Vec::new();

    // --- ERC: Ground reference check ---
    let has_gnd = circuit.nets.iter().any(|n| n.is_ground && !n.connections.is_empty());
    if !has_gnd {
        violations.push(RuleViolation {
            code: "ERC-001".into(),
            category: RuleCategory::Erc,
            severity: RuleSeverity::Error,
            message: "No ground (GND) reference net found in circuit".into(),
            component_id: None,
            net_name: Some("GND".into()),
        });
    }

    // --- ERC: Floating pins ---
    for comp in &circuit.components {
        for pin in &comp.pins {
            if pin.net_name.is_empty() {
                violations.push(RuleViolation {
                    code: "ERC-002".into(),
                    category: RuleCategory::Erc,
                    severity: RuleSeverity::Warning,
                    message: format!("Pin '{}.{}' is unconnected (floating)", comp.id, pin.name),
                    component_id: Some(comp.id.clone()),
                    net_name: None,
                });
            }
        }
    }

    // --- ERC: Single-pin dangling nets ---
    for net in &circuit.nets {
        if net.connections.len() < 2 && !net.is_ground {
            violations.push(RuleViolation {
                code: "ERC-003".into(),
                category: RuleCategory::Erc,
                severity: RuleSeverity::Warning,
                message: format!("Net '{}' has only {} connection (dangling net)", net.name, net.connections.len()),
                component_id: net
                    .connections
                    .first()
                    .and_then(|ep| ep.split_once('.').map(|(c, _)| c.to_string())),
                net_name: Some(net.name.clone()),
            });
        }
    }

    // --- DRC: Component courtyard overlap check ---
    let n = circuit.components.len();
    let courtyards: Vec<(f64, f64)> = circuit
        .components
        .iter()
        .map(component_courtyard_half)
        .collect();
    for i in 0..n {
        let a = &circuit.components[i];
        let (aw, ah) = courtyards[i];
        for j in (i + 1)..n {
            let b = &circuit.components[j];
            let (bw, bh) = courtyards[j];
            let dx = (a.position_mm.x - b.position_mm.x).abs();
            let dy = (a.position_mm.y - b.position_mm.y).abs();
            if dx < (aw + bw - 0.15) && dy < (ah + bh - 0.15) {
                violations.push(RuleViolation {
                    code: "DRC-101".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!("Courtyard collision between {} and {} (run Placement Optimizer)", a.id, b.id),
                    component_id: Some(a.id.clone()),
                    net_name: None,
                });
            }
        }
    }

    // --- DRC: Board edge keepout & mounting hole clearance ---
    let half_bw = circuit.board.width_mm * 0.5;
    let half_bh = circuit.board.height_mm * 0.5;
    let mx = half_bw - 4.2;
    let mz = half_bh - 4.2;
    let mounts = [(-mx, -mz), (mx, -mz), (mx, mz), (-mx, mz)];

    let edge_margin = rules.min_edge_clearance_mm.max(0.5);
    for (ci, comp) in circuit.components.iter().enumerate() {
        let (cw, ch) = courtyards[ci];
        if comp.position_mm.x.abs() + cw > half_bw - edge_margin
            || comp.position_mm.y.abs() + ch > half_bh - edge_margin
        {
            violations.push(RuleViolation {
                code: "DRC-102".into(),
                category: RuleCategory::Drc,
                severity: RuleSeverity::Warning,
                message: format!(
                    "Component {} encroaches within {:.1}mm of PCB board edge",
                    comp.id, edge_margin
                ),
                component_id: Some(comp.id.clone()),
                net_name: None,
            });
        }
        if circuit.board.mounting_holes.is_empty() {
            for (hx, hy) in mounts {
                let d = comp.position_mm.dist(Vec2::new(hx, hy));
                if d < cw.max(ch) + 2.4 {
                    violations.push(RuleViolation {
                        code: "DRC-103".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Warning,
                        message: format!("Component {} is close to a corner mounting hole ({d:.1}mm)", comp.id),
                        component_id: Some(comp.id.clone()),
                        net_name: None,
                    });
                    break;
                }
            }
        } else {
            for mh in &circuit.board.mounting_holes {
                let req = mh.pad_mm * 0.5 + 1.2 + cw.max(ch);
                let d = comp.position_mm.dist(mh.position_mm);
                if d + 0.05 < req {
                    violations.push(RuleViolation {
                        code: "DFM-302".into(),
                        category: RuleCategory::Dfm,
                        severity: RuleSeverity::Warning,
                        message: format!(
                            "Component {} violates mounting hole {} (Ø{:.1}mm) clearance ({d:.1}mm < {req:.1}mm)",
                            comp.id, mh.id, mh.drill_mm
                        ),
                        component_id: Some(comp.id.clone()),
                        net_name: None,
                    });
                }
            }
        }

        // --- DRC-301: Explicit Keepout Zone Intrusion (RF Antenna / Copper / Courtyard) ---
        for kz in &circuit.board.keepouts {
            let dx = (comp.position_mm.x - kz.center_mm.x).abs();
            let dy = (comp.position_mm.y - kz.center_mm.y).abs();
            if dx < (cw + kz.width_mm * 0.5 - 0.1) && dy < (ch + kz.height_mm * 0.5 - 0.1) && !only_its_antenna_is_in(comp, kz) {
                violations.push(RuleViolation {
                    code: "DRC-301".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Component {} intrudes into {} '{}' ({:.0}×{:.0}mm)",
                        comp.id,
                        kz.kind.display_name(),
                        kz.label,
                        kz.width_mm,
                        kz.height_mm
                    ),
                    component_id: Some(comp.id.clone()),
                    net_name: None,
                });
            }
        }

        // --- DRC-303: Component Courtyard Intruding Into Internal Milling Cutout ---
        for cut in &circuit.board.cutouts {
            let dx = (comp.position_mm.x - cut.center_mm.x).abs();
            let dy = (comp.position_mm.y - cut.center_mm.y).abs();
            if dx < (cw + cut.width_mm * 0.5 - 0.1) && dy < (ch + cut.height_mm * 0.5 - 0.1) {
                violations.push(RuleViolation {
                    code: "DRC-303".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Component {} intrudes into PCB milling cutout '{}' ({:.1}×{:.1}mm)",
                        comp.id, cut.id, cut.width_mm, cut.height_mm
                    ),
                    component_id: Some(comp.id.clone()),
                    net_name: None,
                });
            }
        }
    }

    // --- DRC / DFM: Minimum trace width, Power Net-Class width & Acid-Trap Acute Angle checks ---
    // Every pad as it is etched, with how far it reaches from its middle.
    let pad_world: Vec<(&str, BoardPad, Rounded, f64)> = circuit
        .components
        .iter()
        .flat_map(|comp| component_pads(comp).into_iter().map(move |pad| (comp.id.as_str(), pad)))
        .map(|(id, pad)| {
            let copper = pad.copper();
            let reach = pad.size_mm.x.hypot(pad.size_mm.y) * 0.5;
            (id, pad, copper, reach)
        })
        .collect();

    let top_pad_indices: Vec<usize> = pad_world
        .iter()
        .enumerate()
        .filter(|(_, (_, pad, _, _))| pad.layers.contains(&CopperLayer::Top))
        .map(|(i, _)| i)
        .collect();

    for trace in &circuit.traces {
        if trace.width_mm < rules.min_trace_width_mm {
            violations.push(RuleViolation {
                code: "DRC-104".into(),
                category: RuleCategory::Drc,
                severity: RuleSeverity::Error,
                message: format!(
                    "Trace on net '{}' width {:.2}mm violates {:.2}mm min width rule",
                    trace.net_name, trace.width_mm, rules.min_trace_width_mm
                ),
                component_id: None,
                net_name: Some(trace.net_name.clone()),
            });
        }

        // Power Net-Class minimum copper width rule (DFM-204)
        if trace.width_mm + 1e-4 < rules.power_net_min_width_mm {
            let upper_net = trace.net_name.to_ascii_uppercase();
            let is_power = upper_net == "GND"
                || upper_net.starts_with("VCC")
                || upper_net.starts_with("VDD")
                || upper_net.contains("PWR")
                || upper_net.contains("12V")
                || upper_net.contains("24V");
            if is_power && !pad_world.iter().any(|(_, pad, _, _)| is_lead_out(trace, pad, rules.power_net_min_width_mm)) {
                violations.push(RuleViolation {
                    code: "DFM-204".into(),
                    category: RuleCategory::Dfm,
                    severity: RuleSeverity::Warning,
                    message: format!(
                        "Power net '{}' routed at {:.2}mm (< {:.2}mm Power Net-Class rule)",
                        trace.net_name, trace.width_mm, rules.power_net_min_width_mm
                    ),
                    component_id: None,
                    net_name: Some(trace.net_name.clone()),
                });
            }
        }

        // Acid-trap acute angle check (<85° bend between consecutive trace segments, DFM-201)
        if rules.check_acid_traps && trace.points_mm.len() >= 3 {
            for win in trace.points_mm.windows(3) {
                let v1 = Vec2::new(win[0].x - win[1].x, win[0].y - win[1].y);
                let v2 = Vec2::new(win[2].x - win[1].x, win[2].y - win[1].y);
                let l1 = v1.x.hypot(v1.y);
                let l2 = v2.x.hypot(v2.y);
                if l1 > 0.2 && l2 > 0.2 {
                    let cos_a = ((v1.x * v2.x + v1.y * v2.y) / (l1 * l2)).clamp(-1.0, 1.0);
                    let deg = cos_a.acos().to_degrees();
                    if deg < 85.0 {
                        violations.push(RuleViolation {
                            code: "DFM-201".into(),
                            category: RuleCategory::Dfm,
                            severity: RuleSeverity::Warning,
                            message: format!(
                                "Acid-trap acute bend ({deg:.0}°) on net '{}' — prefer ≥90° / 135° miters",
                                trace.net_name
                            ),
                            component_id: None,
                            net_name: Some(trace.net_name.clone()),
                        });
                        break;
                    }
                }
            }
        }

        // Trace-to-pad clearance violation against non-net pads on Top Copper (DRC-106)
        if trace.layer == CopperLayer::Top && !crate::autorouter::is_jumper_wire(circuit.board.style, trace.layer) {
            let half_width = trace.width_mm * 0.5;
            let near = half_width + rules.min_clearance_mm;
            'seg_check: for seg in trace.points_mm.windows(2) {
                let smin_x = seg[0].x.min(seg[1].x) - near;
                let smax_x = seg[0].x.max(seg[1].x) + near;
                let smin_y = seg[0].y.min(seg[1].y) - near;
                let smax_y = seg[0].y.max(seg[1].y) + near;
                for &pi in &top_pad_indices {
                    let (cid, pad, copper, reach) = &pad_world[pi];
                    if pad.net == trace.net_name {
                        continue;
                    }
                    let px = pad.position_mm.x;
                    let py = pad.position_mm.y;
                    if px < smin_x - reach || px > smax_x + reach || py < smin_y - reach || py > smax_y + reach {
                        continue;
                    }
                    if point_to_segment_dist(pad.position_mm, seg[0], seg[1]) > reach + near {
                        continue;
                    }
                    let gap = copper.distance_to_line(seg[0], seg[1]) - half_width;
                    if gap < rules.min_clearance_mm - 1e-6 {
                        violations.push(RuleViolation {
                            code: "DRC-106".into(),
                            category: RuleCategory::Drc,
                            severity: RuleSeverity::Warning,
                            message: format!(
                                "Trace '{}' passes within {:.2}mm of {} pad (rule {:.2}mm — try Shove Clear)",
                                trace.net_name,
                                gap.max(0.0),
                                cid,
                                rules.min_clearance_mm
                            ),
                            component_id: Some(cid.to_string()),
                            net_name: Some(trace.net_name.clone()),
                        });
                        break 'seg_check;
                    }
                }
            }
        }

        // --- DRC-301: Copper trace crossing RF Antenna or Copper Keepout Zone ---
        for kz in &circuit.board.keepouts {
            if !matches!(kz.kind, KeepoutKind::RfAntenna | KeepoutKind::CopperKeepout) {
                continue;
            }
            let min_x = kz.center_mm.x - kz.width_mm * 0.5 - trace.width_mm * 0.5;
            let max_x = kz.center_mm.x + kz.width_mm * 0.5 + trace.width_mm * 0.5;
            let min_y = kz.center_mm.y - kz.height_mm * 0.5 - trace.width_mm * 0.5;
            let max_y = kz.center_mm.y + kz.height_mm * 0.5 + trace.width_mm * 0.5;
            if trace
                .points_mm
                .windows(2)
                .any(|seg| segment_intersects_aabb(seg[0], seg[1], min_x, max_x, min_y, max_y))
            {
                violations.push(RuleViolation {
                    code: "DRC-301".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Copper trace '{}' crosses {} '{}'",
                        trace.net_name,
                        kz.kind.display_name(),
                        kz.label
                    ),
                    component_id: None,
                    net_name: Some(trace.net_name.clone()),
                });
            }
        }

        // --- DRC-303: Copper Trace Crossing Internal PCB Milling Cutout ---
        for cut in &circuit.board.cutouts {
            let min_x = cut.center_mm.x - cut.width_mm * 0.5 - trace.width_mm * 0.5;
            let max_x = cut.center_mm.x + cut.width_mm * 0.5 + trace.width_mm * 0.5;
            let min_y = cut.center_mm.y - cut.height_mm * 0.5 - trace.width_mm * 0.5;
            let max_y = cut.center_mm.y + cut.height_mm * 0.5 + trace.width_mm * 0.5;
            if trace
                .points_mm
                .windows(2)
                .any(|seg| segment_intersects_aabb(seg[0], seg[1], min_x, max_x, min_y, max_y))
            {
                violations.push(RuleViolation {
                    code: "DRC-303".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Copper trace '{}' crosses PCB milling cutout '{}'",
                        trace.net_name, cut.id
                    ),
                    component_id: None,
                    net_name: Some(trace.net_name.clone()),
                });
            }
        }
    }

    // --- DRC-304: Copper Pour Zones Validation (geometry, net binding & clearance) ---
    let existing_nets: std::collections::HashSet<&str> =
        circuit.nets.iter().map(|n| n.name.as_str()).collect();
    for zone in &circuit.board.zones {
        if zone.outline.len() < 3 {
            violations.push(RuleViolation {
                code: "DRC-304".into(),
                category: RuleCategory::Drc,
                severity: RuleSeverity::Error,
                message: format!(
                    "Copper zone '{}' has {} vertices (minimum 3 required for a valid polygon)",
                    zone.id,
                    zone.outline.len()
                ),
                component_id: None,
                net_name: Some(zone.net.clone()),
            });
        }
        if zone.net.trim().is_empty() || !existing_nets.contains(zone.net.as_str()) {
            violations.push(RuleViolation {
                code: "DRC-304".into(),
                category: RuleCategory::Drc,
                severity: if zone.net.trim().is_empty() {
                    RuleSeverity::Error
                } else {
                    RuleSeverity::Warning
                },
                message: format!(
                    "Copper zone '{}' references unknown or unconnected net '{}'",
                    zone.id, zone.net
                ),
                component_id: None,
                net_name: Some(zone.net.clone()),
            });
        }
        if zone.clearance_mm + 1e-4 < rules.min_clearance_mm {
            violations.push(RuleViolation {
                code: "DRC-304".into(),
                category: RuleCategory::Drc,
                severity: RuleSeverity::Error,
                message: format!(
                    "Copper zone '{}' clearance {:.2}mm violates board minimum {:.2}mm",
                    zone.id, zone.clearance_mm, rules.min_clearance_mm
                ),
                component_id: None,
                net_name: Some(zone.net.clone()),
            });
        }
    }

    // --- ERC-405: Explicit Mixed-Signal Domain Bridges Validation ---
    for br in &circuit.bridges {
        if br.from_net == br.to_net {
            violations.push(RuleViolation {
                code: "ERC-405".into(),
                category: RuleCategory::Erc,
                severity: RuleSeverity::Error,
                message: format!(
                    "Domain bridge '{}' connects net '{}' to itself",
                    br.id, br.from_net
                ),
                component_id: None,
                net_name: Some(br.from_net.clone()),
            });
        }
        if !existing_nets.contains(br.from_net.as_str()) {
            violations.push(RuleViolation {
                code: "ERC-405".into(),
                category: RuleCategory::Erc,
                severity: RuleSeverity::Error,
                message: format!(
                    "Domain bridge '{}' references missing source net '{}'",
                    br.id, br.from_net
                ),
                component_id: None,
                net_name: Some(br.from_net.clone()),
            });
        }
        if !existing_nets.contains(br.to_net.as_str()) {
            violations.push(RuleViolation {
                code: "ERC-405".into(),
                category: RuleCategory::Erc,
                severity: RuleSeverity::Error,
                message: format!(
                    "Domain bridge '{}' references missing target net '{}'",
                    br.id, br.to_net
                ),
                component_id: None,
                net_name: Some(br.to_net.clone()),
            });
        }
        if let (Some(vil), Some(vih)) = (br.v_il_v, br.v_ih_v) {
            if vil >= vih {
                violations.push(RuleViolation {
                    code: "ERC-405".into(),
                    category: RuleCategory::Erc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Domain bridge '{}' has invalid logic thresholds: v_il_v ({:.2}V) >= v_ih_v ({:.2}V)",
                        br.id, vil, vih
                    ),
                    component_id: None,
                    net_name: Some(br.from_net.clone()),
                });
            }
        }
                if let Some(sp) = br.sample_period_ns {
            if sp <= 0.0 {
                violations.push(RuleViolation {
                    code: "ERC-405".into(),
                    category: RuleCategory::Erc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Domain bridge '{}' has non-positive sample_period_ns ({:.2})",
                        br.id, sp
                    ),
                    component_id: None,
                    net_name: Some(br.from_net.clone()),
                });
            }
        }
    }

    // --- ERC-407 & DRC-305: First-Class DFT Testpoint Connectivity, Fixture Pitch & Keepout Checks ---
    if !circuit.board.testpoints.is_empty() {
        let tps = &circuit.board.testpoints;
        let half_w = circuit.board.width_mm * 0.5;
        let half_h = circuit.board.height_mm * 0.5;
        for (i, tp) in tps.iter().enumerate() {
            if !existing_nets.contains(tp.net.as_str()) {
                violations.push(RuleViolation {
                    code: "ERC-407".into(),
                    category: RuleCategory::Erc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Testpoint '{}' references unconnected/missing net '{}'",
                        tp.id, tp.net
                    ),
                    component_id: Some(tp.id.clone()),
                    net_name: Some(tp.net.clone()),
                });
            }
            let r = tp.diameter_mm.max(0.4) * 0.5;
            if tp.position_mm.x.abs() + r > half_w - rules.min_edge_clearance_mm
                || tp.position_mm.y.abs() + r > half_h - rules.min_edge_clearance_mm
            {
                violations.push(RuleViolation {
                    code: "DRC-305".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Testpoint '{}' at ({:.1}, {:.1})mm violates board edge clearance",
                        tp.id, tp.position_mm.x, tp.position_mm.y
                    ),
                    component_id: Some(tp.id.clone()),
                    net_name: Some(tp.net.clone()),
                });
            }
            for cut in &circuit.board.cutouts {
                if (tp.position_mm.x - cut.center_mm.x).abs() < cut.width_mm * 0.5 + r
                    && (tp.position_mm.y - cut.center_mm.y).abs() < cut.height_mm * 0.5 + r
                {
                    violations.push(RuleViolation {
                        code: "DRC-305".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Testpoint '{}' overlaps board milling cutout '{}'",
                            tp.id, cut.id
                        ),
                        component_id: Some(tp.id.clone()),
                        net_name: Some(tp.net.clone()),
                    });
                }
            }
            for ko in &circuit.board.keepouts {
                if (tp.position_mm.x - ko.center_mm.x).abs() < ko.width_mm * 0.5 + r
                    && (tp.position_mm.y - ko.center_mm.y).abs() < ko.height_mm * 0.5 + r
                {
                    violations.push(RuleViolation {
                        code: "DRC-305".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Testpoint '{}' sits inside keepout zone '{}'",
                            tp.id, ko.id
                        ),
                        component_id: Some(tp.id.clone()),
                        net_name: Some(tp.net.clone()),
                    });
                }
            }
            // ICT bed-of-nails / pogo-pin minimum center-to-center probe pitch (2.0 mm)
            for other in tps.iter().skip(i + 1) {
                if tp.side == other.side
                    && matches!(tp.kind, TestpointKind::IctNail | TestpointKind::PogoPin)
                    && matches!(other.kind, TestpointKind::IctNail | TestpointKind::PogoPin)
                {
                    let pitch = tp.position_mm.dist(other.position_mm);
                    if pitch < 2.0 - 1e-4 {
                        violations.push(RuleViolation {
                            code: "DRC-305".into(),
                            category: RuleCategory::Drc,
                            severity: RuleSeverity::Error,
                            message: format!(
                                "ICT testpoints '{}' and '{}' pitch {:.2}mm is below 2.00mm bed-of-nails minimum",
                                tp.id, other.id, pitch
                            ),
                            component_id: Some(tp.id.clone()),
                            net_name: Some(tp.net.clone()),
                        });
                    }
                }
            }
        }
    }

    // --- ERC-408 & DRC-306: Multi-Board Connectors & Cable Harness Interconnects (Pillar 9) ---
    if !circuit.connectors.is_empty() || !circuit.harnesses.is_empty() {
        let half_w = circuit.board.width_mm * 0.5;
        let half_h = circuit.board.height_mm * 0.5;
        let mut conn_map: HashMap<&str, &ConnectorSpec> = HashMap::new();

        for conn in &circuit.connectors {
            if conn_map.insert(conn.id.as_str(), conn).is_some() {
                violations.push(RuleViolation {
                    code: "ERC-408".into(),
                    category: RuleCategory::Erc,
                    severity: RuleSeverity::Error,
                    message: format!("Duplicate connector designator '{}'", conn.id),
                    component_id: Some(conn.id.clone()),
                    net_name: None,
                });
            }
            let mut seen_pins: HashSet<u32> = HashSet::new();
            for p in &conn.pins {
                if !seen_pins.insert(p.pin) {
                    violations.push(RuleViolation {
                        code: "ERC-408".into(),
                        category: RuleCategory::Erc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Connector '{}' has duplicate pin number {}",
                            conn.id, p.pin
                        ),
                        component_id: Some(conn.id.clone()),
                        net_name: Some(p.net.clone()),
                    });
                }
                if !p.net.is_empty() && !existing_nets.contains(p.net.as_str()) {
                    violations.push(RuleViolation {
                        code: "ERC-408".into(),
                        category: RuleCategory::Erc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Connector '{}' pin {} references unconnected/missing net '{}'",
                            conn.id, p.pin, p.net
                        ),
                        component_id: Some(conn.id.clone()),
                        net_name: Some(p.net.clone()),
                    });
                }
            }
            // Mechanical bounds, cutouts & keepouts (DRC-306)
            let margin = if matches!(conn.side, ConnectorSide::Edge) {
                0.0
            } else {
                rules.min_edge_clearance_mm
            };
            if conn.position_mm.x.abs() > half_w - margin + 1e-4
                || conn.position_mm.y.abs() > half_h - margin + 1e-4
            {
                violations.push(RuleViolation {
                    code: "DRC-306".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Connector '{}' at ({:.1}, {:.1})mm exceeds board bounds ({:.0}×{:.0}mm)",
                        conn.id,
                        conn.position_mm.x,
                        conn.position_mm.y,
                        circuit.board.width_mm,
                        circuit.board.height_mm
                    ),
                    component_id: Some(conn.id.clone()),
                    net_name: None,
                });
            }
            let half_span = ((conn.pins.len().max(2) as f64) * conn.family.pitch_mm() * 0.5).max(2.5);
            for cut in &circuit.board.cutouts {
                if (conn.position_mm.x - cut.center_mm.x).abs() < cut.width_mm * 0.5 + 2.0
                    && (conn.position_mm.y - cut.center_mm.y).abs() < cut.height_mm * 0.5 + 2.0
                {
                    violations.push(RuleViolation {
                        code: "DRC-306".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Connector '{}' ({:.1}mm body) collides with board milling cutout '{}'",
                            conn.id,
                            half_span * 2.0,
                            cut.id
                        ),
                        component_id: Some(conn.id.clone()),
                        net_name: None,
                    });
                }
            }
            for ko in &circuit.board.keepouts {
                if (conn.position_mm.x - ko.center_mm.x).abs() < ko.width_mm * 0.5 + 2.0
                    && (conn.position_mm.y - ko.center_mm.y).abs() < ko.height_mm * 0.5 + 2.0
                {
                    violations.push(RuleViolation {
                        code: "DRC-306".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Connector '{}' intrudes into keepout zone '{}'",
                            conn.id, ko.id
                        ),
                        component_id: Some(conn.id.clone()),
                        net_name: None,
                    });
                }
            }
        }

        for h in &circuit.harnesses {
            if h.shielded {
                match h.shield_net.as_deref() {
                    Some(sn) if !sn.is_empty() && existing_nets.contains(sn) => {}
                    Some(sn) if !sn.is_empty() => {
                        violations.push(RuleViolation {
                            code: "ERC-408".into(),
                            category: RuleCategory::Erc,
                            severity: RuleSeverity::Warning,
                            message: format!(
                                "Shielded harness '{}' references unknown shield_net '{}'",
                                h.id, sn
                            ),
                            component_id: Some(h.id.clone()),
                            net_name: Some(sn.into()),
                        });
                    }
                    _ => {
                        violations.push(RuleViolation {
                            code: "ERC-408".into(),
                            category: RuleCategory::Erc,
                            severity: RuleSeverity::Warning,
                            message: format!(
                                "Shielded harness '{}' has no shield_net termination specified",
                                h.id
                            ),
                            component_id: Some(h.id.clone()),
                            net_name: None,
                        });
                    }
                }
            }
            for w in &h.wires {
                let from_c = conn_map.get(w.from_connector.as_str()).copied();
                let to_c = conn_map.get(w.to_connector.as_str()).copied();
                if from_c.is_none() {
                    violations.push(RuleViolation {
                        code: "ERC-408".into(),
                        category: RuleCategory::Erc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Harness '{}' wire '{}' references unknown from_connector '{}'",
                            h.id, w.id, w.from_connector
                        ),
                        component_id: Some(h.id.clone()),
                        net_name: Some(w.net.clone()),
                    });
                }
                if to_c.is_none() {
                    violations.push(RuleViolation {
                        code: "ERC-408".into(),
                        category: RuleCategory::Erc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Harness '{}' wire '{}' references unknown to_connector '{}'",
                            h.id, w.id, w.to_connector
                        ),
                        component_id: Some(h.id.clone()),
                        net_name: Some(w.net.clone()),
                    });
                }
                if let Some(fc) = from_c {
                    match fc.pins.iter().find(|p| p.pin == w.from_pin) {
                        None => violations.push(RuleViolation {
                            code: "ERC-408".into(),
                            category: RuleCategory::Erc,
                            severity: RuleSeverity::Error,
                            message: format!(
                                "Harness '{}' wire '{}' references missing pin {} on '{}'",
                                h.id, w.id, w.from_pin, fc.id
                            ),
                            component_id: Some(h.id.clone()),
                            net_name: Some(w.net.clone()),
                        }),
                        Some(fp) => {
                            if !fp.net.is_empty() && !w.net.is_empty() && fp.net != w.net {
                                violations.push(RuleViolation {
                                    code: "ERC-408".into(),
                                    category: RuleCategory::Erc,
                                    severity: RuleSeverity::Error,
                                    message: format!(
                                        "Harness '{}' wire '{}' net '{}' mismatches {}.{} net '{}'",
                                        h.id, w.id, w.net, fc.id, fp.pin, fp.net
                                    ),
                                    component_id: Some(h.id.clone()),
                                    net_name: Some(w.net.clone()),
                                });
                            }
                            let amp = HarnessSpec::wire_ampacity_a(w.awg);
                            if fp.max_current_a > amp + 1e-6 {
                                violations.push(RuleViolation {
                                    code: "ERC-408".into(),
                                    category: RuleCategory::Erc,
                                    severity: RuleSeverity::Warning,
                                    message: format!(
                                        "Harness '{}' wire '{}' ({} AWG, {:.2}A ampacity) undersized for {}.{} rated {:.2}A",
                                        h.id, w.id, w.awg, amp, fc.id, fp.pin, fp.max_current_a
                                    ),
                                    component_id: Some(h.id.clone()),
                                    net_name: Some(w.net.clone()),
                                });
                            }
                        }
                    }
                }
                if let Some(tc) = to_c {
                    match tc.pins.iter().find(|p| p.pin == w.to_pin) {
                        None => violations.push(RuleViolation {
                            code: "ERC-408".into(),
                            category: RuleCategory::Erc,
                            severity: RuleSeverity::Error,
                            message: format!(
                                "Harness '{}' wire '{}' references missing pin {} on '{}'",
                                h.id, w.id, w.to_pin, tc.id
                            ),
                            component_id: Some(h.id.clone()),
                            net_name: Some(w.net.clone()),
                        }),
                        Some(tp) if !tp.net.is_empty() && !w.net.is_empty() && tp.net != w.net => {
                            violations.push(RuleViolation {
                                code: "ERC-408".into(),
                                category: RuleCategory::Erc,
                                severity: RuleSeverity::Error,
                                message: format!(
                                    "Harness '{}' wire '{}' net '{}' mismatches {}.{} net '{}'",
                                    h.id, w.id, w.net, tc.id, tp.pin, tp.net
                                ),
                                component_id: Some(h.id.clone()),
                                net_name: Some(w.net.clone()),
                            });
                        }
                        _ => {}
                    }
                }
                if w.awg > 28 {
                    let up = w.net.to_ascii_uppercase();
                    if up.contains("VCC") || up.contains("VDD") || up.contains("VIN") || up.contains("5V") || up.contains("12V") {
                        violations.push(RuleViolation {
                            code: "ERC-408".into(),
                            category: RuleCategory::Erc,
                            severity: RuleSeverity::Warning,
                            message: format!(
                                "Harness '{}' wire '{}' uses thin {} AWG conductor on power rail '{}'",
                                h.id, w.id, w.awg, w.net
                            ),
                            component_id: Some(h.id.clone()),
                            net_name: Some(w.net.clone()),
                        });
                    }
                }
            }
        }
    }

    // --- ERC-406: Undeclared Analog<->Digital Domain Crossing & Digital Rail Overvoltage ---
    if !circuit.net_domains.is_empty() {
        for comp in &circuit.components {
            let mut analog_nets: Vec<&str> = Vec::new();
            let mut digital_nets: Vec<&str> = Vec::new();
            for pin in &comp.pins {
                if let Some(dom) = circuit.net_domains.get(&pin.net_name) {
                    match dom.kind {
                        NetDomainKind::Analog => {
                            if !analog_nets.contains(&pin.net_name.as_str()) {
                                analog_nets.push(pin.net_name.as_str());
                            }
                        }
                        NetDomainKind::Digital => {
                            if !digital_nets.contains(&pin.net_name.as_str()) {
                                digital_nets.push(pin.net_name.as_str());
                            }
                        }
                        _ => {}
                    }
                }
            }
            if !analog_nets.is_empty() && !digital_nets.is_empty() {
                let bridged = analog_nets.iter().any(|an| {
                    digital_nets.iter().any(|dn| {
                        circuit.bridges.iter().any(|b| {
                            (b.from_net == *an && b.to_net == *dn)
                                || (b.from_net == *dn && b.to_net == *an)
                        })
                    })
                });
                if !bridged {
                    violations.push(RuleViolation {
                        code: "ERC-406".into(),
                        category: RuleCategory::Erc,
                        severity: RuleSeverity::Warning,
                        message: format!(
                            "Component {} bridges analog net(s) [{}] directly to digital net(s) [{}] without a declared entry in `bridges:`",
                            comp.id,
                            analog_nets.join(", "),
                            digital_nets.join(", ")
                        ),
                        component_id: Some(comp.id.clone()),
                        net_name: Some(digital_nets[0].to_string()),
                    });
                }
            }
        }

        if let Some(frame) = sim_frame {
            for (net_name, dom) in &circuit.net_domains {
                if dom.kind == NetDomainKind::Digital {
                    if let (Some(v_nom), Some(&v_meas)) =
                        (dom.voltage_nom_v, frame.node_voltages_v.get(net_name))
                    {
                        if v_nom > 0.1 && v_meas.abs() > v_nom * 1.25 {
                            violations.push(RuleViolation {
                                code: "ERC-406".into(),
                                category: RuleCategory::Erc,
                                severity: RuleSeverity::Error,
                                message: format!(
                                    "Digital domain net '{}' measured {:.2}V exceeds 1.25× nominal {:.2}V limit",
                                    net_name, v_meas, v_nom
                                ),
                                component_id: None,
                                net_name: Some(net_name.clone()),
                            });
                        }
                    }
                }
            }
        }
    }

    // --- DRC-401..404: Declarative `routing.net_rules`, `routing.diff_pairs`, & stackup plane checks ---
    let mut routed_length_by_net: std::collections::BTreeMap<String, f64> =
        std::collections::BTreeMap::new();
    for tr in &circuit.traces {
        let len: f64 = tr.points_mm.windows(2).map(|s| s[0].dist(s[1])).sum();
        *routed_length_by_net.entry(tr.net_name.clone()).or_insert(0.0) += len;
    }

    let dielectric_for_layer = |layer: CopperLayer| -> (f64, f64) {
        if let Some(spec) = circuit
            .board
            .layer_stackup
            .iter()
            .find(|l| l.name == layer)
        {
            (spec.dielectric_mm.max(0.05), spec.copper_oz.max(0.5))
        } else {
            (0.20, 1.0)
        }
    };

    for (rule_net, net_rule) in &circuit.routing.net_rules {
        let matching_traces: Vec<_> = circuit
            .traces
            .iter()
            .filter(|t| t.net_name.eq_ignore_ascii_case(rule_net))
            .collect();
        for tr in &matching_traces {
            // DRC-401: Declared per-net minimum width check
            if let Some(req_w) = net_rule.width_mm {
                if tr.width_mm + 1e-4 < req_w && !pad_world.iter().any(|(_, pad, _, _)| is_lead_out(tr, pad, req_w)) {
                    violations.push(RuleViolation {
                        code: "DRC-401".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "Trace on net '{}' width {:.2}mm violates net_rules width {:.2}mm",
                            tr.net_name, tr.width_mm, req_w
                        ),
                        component_id: None,
                        net_name: Some(tr.net_name.clone()),
                    });
                }
            }
            // DRC-403: Declared per-net preferred layer check
            if let Some(req_layer) = net_rule.layer {
                if tr.layer != req_layer {
                    violations.push(RuleViolation {
                        code: "DRC-403".into(),
                        category: RuleCategory::Drc,
                        severity: RuleSeverity::Warning,
                        message: format!(
                            "Net '{}' routed on {:?} instead of net_rules layer {:?}",
                            tr.net_name, tr.layer, req_layer
                        ),
                        component_id: None,
                        net_name: Some(tr.net_name.clone()),
                    });
                }
            }
            // DRC-404: Controlled single-ended impedance Z0 check via IPC-2141
            if let Some(target_z0) = net_rule.impedance_ohms {
                if target_z0 > 5.0 {
                    let (dh, oz) = dielectric_for_layer(tr.layer);
                    let topo = match tr.layer {
                        CopperLayer::Inner1 | CopperLayer::Inner2 => "stripline",
                        _ => "microstrip",
                    };
                    let imp = crate::stackup::calculate_ipc2141_impedance(
                        &crate::stackup::ImpedanceCalcInput {
                            topology: topo.into(),
                            width_mm: tr.width_mm,
                            spacing_mm: net_rule.clearance_mm.unwrap_or(0.20),
                            dielectric_h_mm: dh,
                            copper_oz: oz,
                            epsilon_r: 4.2,
                        },
                    );
                    let rel_err = ((imp.z0_ohms - target_z0) / target_z0).abs();
                    if rel_err > 0.15 {
                        violations.push(RuleViolation {
                            code: "DRC-404".into(),
                            category: RuleCategory::Drc,
                            severity: RuleSeverity::Warning,
                            message: format!(
                                "Net '{}' controlled Z0={:.1}Ω ({}) deviates {:.0}% from target {:.0}Ω (width {:.2}mm; 50Ω target ≈ {:.2}mm)",
                                tr.net_name,
                                imp.z0_ohms,
                                topo,
                                rel_err * 100.0,
                                target_z0,
                                tr.width_mm,
                                imp.width_for_50ohm_mm
                            ),
                            component_id: None,
                            net_name: Some(tr.net_name.clone()),
                        });
                    }
                }
            }
        }
        // DRC-402: Per-net max routed length budget
        if let Some(max_len) = net_rule.max_length_mm {
            let actual_len = routed_length_by_net
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(rule_net))
                .map(|(_, &v)| v)
                .unwrap_or(0.0);
            if actual_len > max_len + 1e-3 {
                violations.push(RuleViolation {
                    code: "DRC-402".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Error,
                    message: format!(
                        "Net '{}' routed length {:.1}mm exceeds net_rules max_length_mm {:.1}mm",
                        rule_net, actual_len, max_len
                    ),
                    component_id: None,
                    net_name: Some(rule_net.clone()),
                });
            }
        }
    }

    // DRC-404: Differential pair skew & Zdiff validation
    for dp in &circuit.routing.diff_pairs {
        let len_p = routed_length_by_net
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&dp.pos))
            .map(|(_, &v)| v);
        let len_n = routed_length_by_net
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&dp.neg))
            .map(|(_, &v)| v);
        if let (Some(lp), Some(ln)) = (len_p, len_n) {
            let skew = (lp - ln).abs();
            if skew > 2.5 {
                violations.push(RuleViolation {
                    code: "DRC-404".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Warning,
                    message: format!(
                        "Diff pair '{}' ({}/{}) length skew {:.1}mm exceeds 2.5mm matching window ({:.1}mm vs {:.1}mm)",
                        dp.name, dp.pos, dp.neg, skew, lp, ln
                    ),
                    component_id: None,
                    net_name: Some(dp.pos.clone()),
                });
            }
        }
        if dp.target_zdiff_ohms > 10.0 {
            let dp_layer = dp.layer;
            let (dh, oz) = dielectric_for_layer(dp_layer);
            let topo = match dp_layer {
                CopperLayer::Inner1 | CopperLayer::Inner2 => "stripline",
                _ => "microstrip",
            };
            let imp = crate::stackup::calculate_ipc2141_impedance(
                &crate::stackup::ImpedanceCalcInput {
                    topology: topo.into(),
                    width_mm: dp.width_mm,
                    spacing_mm: dp.spacing_mm,
                    dielectric_h_mm: dh,
                    copper_oz: oz,
                    epsilon_r: 4.2,
                },
            );
            let rel_err = ((imp.z_diff_ohms - dp.target_zdiff_ohms) / dp.target_zdiff_ohms).abs();
            if rel_err > 0.20 {
                violations.push(RuleViolation {
                    code: "DRC-404".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Warning,
                    message: format!(
                        "Diff pair '{}' calculated Zdiff={:.1}Ω deviates {:.0}% from target {:.0}Ω (w={:.2}mm, s={:.2}mm)",
                        dp.name, imp.z_diff_ohms, rel_err * 100.0, dp.target_zdiff_ohms, dp.width_mm, dp.spacing_mm
                    ),
                    component_id: None,
                    net_name: Some(dp.pos.clone()),
                });
            }
        }
    }

    // --- DFM-203: Via Annular Ring & Minimum Drill Check ---
    for via in &circuit.vias {
        let annular = (via.outer_diameter_mm - via.drill_diameter_mm) * 0.5;
        if via.drill_diameter_mm + 1e-4 < rules.min_via_drill_mm
            || annular + 1e-4 < rules.min_annular_ring_mm
        {
            violations.push(RuleViolation {
                code: "DFM-203".into(),
                category: RuleCategory::Dfm,
                severity: RuleSeverity::Error,
                message: format!(
                    "Via on net '{}' (drill {:.2}mm, ring {:.2}mm) violates fab minimum ({:.2}mm / {:.2}mm)",
                    via.net_name, via.drill_diameter_mm, annular, rules.min_via_drill_mm, rules.min_annular_ring_mm
                ),
                component_id: None,
                net_name: Some(via.net_name.clone()),
            });
        }
    }

    // --- DFM-202: Inter-Component Solder-Mask Web / Sliver Check ---
    if rules.check_mask_slivers {
        let mut sliver_hits = 0usize;
        for i in 0..pad_world.len() {
            let (id_a, pad_a, copper_a, reach_a) = &pad_world[i];
            let ax = pad_a.position_mm.x;
            let ay = pad_a.position_mm.y;
            let base_lim = reach_a + MIN_PAD_GAP_MM;
            for j in (i + 1)..pad_world.len() {
                let (id_b, pad_b, copper_b, reach_b) = &pad_world[j];
                if id_a == id_b || pad_a.net == pad_b.net {
                    continue;
                }
                let lim = base_lim + reach_b;
                let dx = ax - pad_b.position_mm.x;
                if dx.abs() > lim {
                    continue;
                }
                let dy = ay - pad_b.position_mm.y;
                if dy.abs() > lim || dx * dx + dy * dy > lim * lim {
                    continue;
                }
                let gap = copper_a.gap_to(copper_b);
                if gap < MIN_PAD_GAP_MM {
                    violations.push(RuleViolation {
                        code: "DFM-202".into(),
                        category: RuleCategory::Dfm,
                        severity: RuleSeverity::Warning,
                        message: format!(
                            "Solder-mask bridge risk between {} and {} pads ({:.2}mm apart)",
                            id_a, id_b, gap.max(0.0)
                        ),
                        component_id: Some(id_a.to_string()),
                        net_name: None,
                    });
                    sliver_hits += 1;
                    if sliver_hits >= 4 {
                        break;
                    }
                }
            }
            if sliver_hits >= 4 {
                break;
            }
        }
    }

    // --- Thermal & Power Integrity checks from live simulation ---
    if let Some(frame) = sim_frame {
        for comp in &circuit.components {
            if let Some(st) = frame.component_states.get(&comp.id) {
                if st.temperature_c >= comp.params.thermal.max_temp_c {
                    violations.push(RuleViolation {
                        code: "THM-201".into(),
                        category: RuleCategory::Thermal,
                        severity: RuleSeverity::Error,
                        message: format!(
                            "{} exceeds max junction temp: {:.1}°C / {:.0}°C ({:.2}W)",
                            comp.id, st.temperature_c, comp.params.thermal.max_temp_c, st.power_w
                        ),
                        component_id: Some(comp.id.clone()),
                        net_name: None,
                    });
                } else if st.thermal_warning {
                    violations.push(RuleViolation {
                        code: "THM-202".into(),
                        category: RuleCategory::Thermal,
                        severity: RuleSeverity::Warning,
                        message: format!(
                            "{} thermal derating warning: {:.1}°C ({:.2}W vs {:.2}W rated)",
                            comp.id, st.temperature_c, st.power_w, comp.params.thermal.rated_power_w
                        ),
                        component_id: Some(comp.id.clone()),
                        net_name: None,
                    });
                }
            }
        }

        // Check IPC-2152 copper trace current capacity (~1A per 0.5mm on 1oz Cu)
        for tf in &frame.trace_flows {
            let max_w = circuit
                .traces
                .iter()
                .filter(|t| t.net_name == tf.net_name)
                .map(|t| t.width_mm)
                .fold(0.0f64, f64::max);
            let total_len: f64 = circuit
                .traces
                .iter()
                .filter(|t| t.net_name == tf.net_name)
                .flat_map(|t| t.points_mm.windows(2))
                .map(|w| w[0].dist(w[1]))
                .sum();
            if max_w > 0.0 && tf.current_a.abs() > max_w * 2.2 {
                let r_cu = estimate_trace_resistance_ohms(total_len, max_w) * 1000.0;
                violations.push(RuleViolation {
                    code: "DRC-105".into(),
                    category: RuleCategory::Drc,
                    severity: RuleSeverity::Warning,
                    message: format!(
                        "Net '{}' carries {:.2}A on {:.2}mm trace (~{:.1}mΩ) — consider widening copper",
                        tf.net_name, tf.current_a.abs(), max_w, r_cu
                    ),
                    component_id: None,
                    net_name: Some(tf.net_name.clone()),
                });
            }
        }
    }

    // Apply scoped, audited waivers from `circuit.constraints.waivers` (must have reason + reviewer)
    if let Some(ref cons) = circuit.constraints {
        for v in &mut violations {
            if let Some(w) = cons.waivers.iter().find(|w| {
                !w.reason.trim().is_empty()
                    && !w.reviewer.trim().is_empty()
                    && w.code.eq_ignore_ascii_case(&v.code)
                    && match w.target.as_deref() {
                        Some(t) => {
                            v.component_id.as_deref() == Some(t)
                                || v.net_name.as_deref() == Some(t)
                        }
                        None => true,
                    }
            }) {
                v.severity = RuleSeverity::Info;
                v.message = format!("{} [WAIVED by {}: {}]", v.message, w.reviewer, w.reason);
            }
        }
    }

    let error_count = violations.iter().filter(|v| v.severity == RuleSeverity::Error).count();
    let warning_count = violations.iter().filter(|v| v.severity == RuleSeverity::Warning).count();
    let info_count = violations.iter().filter(|v| v.severity == RuleSeverity::Info).count();

    DrcErcReport {
        passed: error_count == 0,
        error_count,
        warning_count,
        info_count,
        violations,
    }
}

/// Summary returned by the Altium-style Smart DRC Auto-Fixer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrcAutoFixReport {
    pub errors_before: usize,
    pub errors_after: usize,
    pub warnings_before: usize,
    pub warnings_after: usize,
    pub actions: Vec<String>,
    pub report_after: DrcErcReport,
}

/// Whether `comp` is a radio module that reaches into an antenna keepout with nothing but its antenna, which is what
/// the keepout is there for.
fn only_its_antenna_is_in(comp: &Component, zone: &KeepoutZone) -> bool {
    let inside = |p: &BoardPad| {
        let reach = p.size_mm.x.hypot(p.size_mm.y) * 0.5;
        (p.position_mm.x - zone.center_mm.x).abs() < zone.width_mm * 0.5 + reach
            && (p.position_mm.y - zone.center_mm.y).abs() < zone.height_mm * 0.5 + reach
    };
    zone.kind == KeepoutKind::RfAntenna && crate::parts::has_own_antenna(&comp.part_number) && !component_pads(comp).iter().any(inside)
}

/// Whether `trace` is the short way out of `pad`, a pad narrower than the width its net should have.
fn is_lead_out(trace: &TraceSegment, pad: &BoardPad, full_width_mm: f64) -> bool {
    let ends = [trace.points_mm.first(), trace.points_mm.last()];
    pad.net == trace.net_name
        && pad.narrow_mm() < full_width_mm
        && pad.layers.contains(&trace.layer)
        && ends.into_iter().flatten().any(|p| p.dist(pad.position_mm) < 0.01)
        && trace.points_mm.windows(2).map(|s| s[0].dist(s[1])).sum::<f64>()
            <= pad.size_mm.x.max(pad.size_mm.y) * 0.5 + crate::autorouter::LONGEST_LEAD_OUT_MM + 0.01
}

/// Whether `trace` could be `width_mm` wide without coming too close to other copper.
fn has_room(circuit: &Circuit, pads: &[BoardPad], trace: &TraceSegment, width_mm: f64, clearance_mm: f64) -> bool {
    let need = width_mm * 0.5 + clearance_mm - 1e-6;
    let line = |a: Vec2, b: Vec2| Rounded { core: vec![a, b], radius: 0.0 };
    let clear_of = |copper: &Rounded| trace.points_mm.windows(2).all(|s| copper.distance_to_line(s[0], s[1]) >= need);
    if crate::autorouter::is_jumper_wire(circuit.board.style, trace.layer) {
        return true;
    }
    pads.iter().filter(|p| p.net != trace.net_name && p.layers.contains(&trace.layer)).all(|p| clear_of(&p.copper()))
        && circuit.vias.iter().filter(|v| v.net_name != trace.net_name).all(|v| {
            clear_of(&Rounded { core: vec![v.position_mm], radius: v.outer_diameter_mm * 0.5 })
        })
        && circuit.traces.iter().filter(|t| t.net_name != trace.net_name && t.layer == trace.layer).all(|t| {
            t.points_mm.windows(2).all(|s| clear_of(&Rounded { radius: t.width_mm * 0.5, ..line(s[0], s[1]) }))
        })
}

/// Automatically repairs mechanical & copper DRC/DFM violations on `circuit`:
/// 1. Pulls board-edge-violating components cleanly inside `min_edge_clearance_mm`.
/// 2. Separates overlapping component courtyards (via iterative repulsion & placement polish).
/// 3. Widens undersized signal & power traces to meet `min_trace_width_mm` and `power_net_min_width_mm`.
/// 4. Enforces minimum via drill / annular ring compliance and autoroutes any missing connections.
pub fn auto_fix_drc_with_rules(
    circuit: &mut Circuit,
    sim_frame: Option<&SimulationFrame>,
    rules: &DesignRules,
) -> DrcAutoFixReport {
    let before = run_drc_erc_with_rules(circuit, sim_frame, rules);
    let mut actions: Vec<String> = Vec::new();

    let half_w = circuit.board.width_mm * 0.5;
    let half_h = circuit.board.height_mm * 0.5;
    let edge_pad = rules.min_edge_clearance_mm.max(1.0) + 0.6;

    // 1. Clamp components cleanly within board edge clearance
    let mut edge_fixed = 0usize;
    for comp in &mut circuit.components {
        let (hx, hy) = component_courtyard_half(comp);
        let max_x = (half_w - hx - edge_pad).max(2.0);
        let max_y = (half_h - hy - edge_pad).max(2.0);
        let nx = comp.position_mm.x.clamp(-max_x, max_x);
        let ny = comp.position_mm.y.clamp(-max_y, max_y);
        if (nx - comp.position_mm.x).abs() > 1e-3 || (ny - comp.position_mm.y).abs() > 1e-3 {
            comp.position_mm.x = (nx * 2.0).round() * 0.5;
            comp.position_mm.y = (ny * 2.0).round() * 0.5;
            edge_fixed += 1;
        }
    }
    if edge_fixed > 0 {
        actions.push(format!("Pulled {edge_fixed} component(s) inside {:.1}mm board edge keepout", rules.min_edge_clearance_mm));
    }

    // 1b. Push components cleanly out of explicit Keepout Zones (DRC-301) and Mounting Holes (DFM-302)
    let mut mechanics_fixed = 0usize;
    let keepouts_snapshot = circuit.board.keepouts.clone();
    let holes_snapshot = circuit.board.mounting_holes.clone();
    if !keepouts_snapshot.is_empty() || !holes_snapshot.is_empty() {
        for comp in &mut circuit.components {
            let (hx, hy) = component_courtyard_half(comp);
            let max_x = (half_w - hx - edge_pad).max(2.0);
            let max_y = (half_h - hy - edge_pad).max(2.0);
            let mut moved = false;

            for kz in &keepouts_snapshot {
                let req_x = hx + kz.width_mm * 0.5 + 0.8;
                let req_y = hy + kz.height_mm * 0.5 + 0.8;
                let dx = comp.position_mm.x - kz.center_mm.x;
                let dy = comp.position_mm.y - kz.center_mm.y;
                if dx.abs() < req_x && dy.abs() < req_y && !only_its_antenna_is_in(comp, kz) {
                    let ox = req_x - dx.abs();
                    let oy = req_y - dy.abs();
                    if ox < oy {
                        // Prefer pushing toward board center if near edge
                        let dir = if dx.abs() > 1e-3 {
                            dx.signum()
                        } else if kz.center_mm.x >= 0.0 {
                            -1.0
                        } else {
                            1.0
                        };
                        let cand = kz.center_mm.x + dir * req_x;
                        let target_x = if cand.abs() <= max_x {
                            cand
                        } else {
                            kz.center_mm.x - dir * req_x
                        };
                        comp.position_mm.x = target_x.clamp(-max_x, max_x);
                    } else {
                        let dir = if dy.abs() > 1e-3 {
                            dy.signum()
                        } else if kz.center_mm.y >= 0.0 {
                            -1.0
                        } else {
                            1.0
                        };
                        let cand = kz.center_mm.y + dir * req_y;
                        let target_y = if cand.abs() <= max_y {
                            cand
                        } else {
                            kz.center_mm.y - dir * req_y
                        };
                        comp.position_mm.y = target_y.clamp(-max_y, max_y);
                    }
                    moved = true;
                }
            }

            for mh in &holes_snapshot {
                let req = mh.pad_mm * 0.5 + 1.6 + hx.max(hy);
                let dx = comp.position_mm.x - mh.position_mm.x;
                let dy = comp.position_mm.y - mh.position_mm.y;
                let d = dx.hypot(dy);
                if d < req {
                    let (ux, uy) = if d > 1e-3 {
                        (dx / d, dy / d)
                    } else {
                        let cx = -mh.position_mm.x;
                        let cy = -mh.position_mm.y;
                        let cl = cx.hypot(cy).max(1.0);
                        (cx / cl, cy / cl)
                    };
                    comp.position_mm.x = (mh.position_mm.x + ux * req).clamp(-max_x, max_x);
                    comp.position_mm.y = (mh.position_mm.y + uy * req).clamp(-max_y, max_y);
                    moved = true;
                }
            }

            if moved {
                comp.position_mm.x = (comp.position_mm.x * 2.0).round() * 0.5;
                comp.position_mm.y = (comp.position_mm.y * 2.0).round() * 0.5;
                mechanics_fixed += 1;
            }
        }
    }
    if mechanics_fixed > 0 {
        actions.push(format!(
            "Moved {mechanics_fixed} component(s) clear of Keepout Zones & Mounting Holes"
        ));
    }

    // 2. Iteratively resolve courtyard overlaps via gentle deterministic separation
    let mut overlap_pushes = 0usize;
    let n = circuit.components.len();
    for _iter in 0..18 {
        let mut any = false;
        for i in 0..n {
            for j in (i + 1)..n {
                let (hxi, hyi) = component_courtyard_half(&circuit.components[i]);
                let (hxj, hyj) = component_courtyard_half(&circuit.components[j]);
                let dx = circuit.components[j].position_mm.x - circuit.components[i].position_mm.x;
                let dy = circuit.components[j].position_mm.y - circuit.components[i].position_mm.y;
                let ox = (hxi + hxj + 0.8) - dx.abs();
                let oy = (hyi + hyj + 0.8) - dy.abs();
                if ox > 0.0 && oy > 0.0 {
                    any = true;
                    overlap_pushes += 1;
                    if ox < oy {
                        let s = if dx >= 0.0 { 1.0 } else { -1.0 };
                        let shift = ox * 0.55;
                        circuit.components[i].position_mm.x -= s * shift;
                        circuit.components[j].position_mm.x += s * shift;
                    } else {
                        let s = if dy >= 0.0 { 1.0 } else { -1.0 };
                        let shift = oy * 0.55;
                        circuit.components[i].position_mm.y -= s * shift;
                        circuit.components[j].position_mm.y += s * shift;
                    }
                }
            }
        }
        // Re-clamp inside board boundary after repulsion
        for comp in &mut circuit.components {
            let (hx, hy) = component_courtyard_half(comp);
            let max_x = (half_w - hx - edge_pad).max(2.0);
            let max_y = (half_h - hy - edge_pad).max(2.0);
            comp.position_mm.x = (comp.position_mm.x.clamp(-max_x, max_x) * 2.0).round() * 0.5;
            comp.position_mm.y = (comp.position_mm.y.clamp(-max_y, max_y) * 2.0).round() * 0.5;
        }
        if !any {
            break;
        }
    }
    if overlap_pushes > 0 || mechanics_fixed > 0 {
        if overlap_pushes > 0 {
            actions.push("Resolved component courtyard collisions & rerouted copper".into());
        }
        crate::autorouter::autoroute_board(circuit);
    } else if circuit.traces.is_empty() && circuit.nets.len() > 1 {
        crate::autorouter::autoroute_board(circuit);
        actions.push("Autorouted missing PCB traces".into());
    }

    // 3. Widen undersized power and signal traces
    let mut widened = 0usize;
    let power_nets: std::collections::HashSet<String> = circuit
        .nets
        .iter()
        .filter(|n| {
            n.is_power_rail
                || n.is_ground
                || n.name.to_ascii_uppercase().starts_with("VCC")
                || n.name.to_ascii_uppercase().starts_with("VDD")
                || n.name.to_ascii_uppercase().contains("12V")
                || n.name.to_ascii_uppercase().contains("5V")
        })
        .map(|n| n.name.clone())
        .collect();

    let pads = board_pads(circuit);
    for i in 0..circuit.traces.len() {
        let tr = &circuit.traces[i];
        let req_w = if power_nets.contains(&tr.net_name) && !pads.iter().any(|p| is_lead_out(tr, p, rules.power_net_min_width_mm)) {
            rules.power_net_min_width_mm.max(rules.min_trace_width_mm)
        } else {
            rules.min_trace_width_mm
        };
        let wide = (req_w * 100.0).ceil() / 100.0;
        // Never at the price of a gap: a track that has no room stays as it is, and the report says so.
        if tr.width_mm < req_w && has_room(circuit, &pads, tr, wide, rules.min_clearance_mm) {
            circuit.traces[i].width_mm = wide;
            widened += 1;
        }
    }
    if widened > 0 {
        actions.push(format!("Widened {widened} trace segment(s) to meet power/signal width constraints"));
    }

    // 4. Enforce via drill & annular ring compliance
    let mut vias_fixed = 0usize;
    let min_drill = rules.min_via_drill_mm.max(0.20);
    let min_outer = min_drill + 2.0 * rules.min_annular_ring_mm.max(0.12);
    for v in &mut circuit.vias {
        let mut changed = false;
        if v.drill_diameter_mm < min_drill {
            v.drill_diameter_mm = min_drill;
            changed = true;
        }
        if v.outer_diameter_mm < min_outer {
            v.outer_diameter_mm = min_outer;
            changed = true;
        }
        if changed {
            vias_fixed += 1;
        }
    }
    if vias_fixed > 0 {
        actions.push(format!("Adjusted {vias_fixed} via(s) to satisfy drill/annular-ring DFM rules"));
    }

    if actions.is_empty() {
        actions.push("All automated layout, trace-width & DFM rules already satisfied".into());
    }

    let after = run_drc_erc_with_rules(circuit, sim_frame, rules);
    DrcAutoFixReport {
        errors_before: before.error_count,
        errors_after: after.error_count,
        warnings_before: before.warning_count,
        warnings_after: after.warning_count,
        actions,
        report_after: after,
    }
}

#[cfg(test)]
mod autofix_tests {
    use super::*;

    #[test]
    fn auto_fix_drc_resolves_overlaps_edge_and_narrow_power_traces() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        // Deliberately introduce 3 violations: edge overhang, courtyard collision, and undersized power trace
        circuit.components[0].position_mm = Vec2::new(circuit.board.width_mm * 0.5, 0.0);
        circuit.components[2].position_mm = circuit.components[3].position_mm;
        if let Some(tr) = circuit.traces.iter_mut().find(|t| t.net_name.contains("12V") || t.net_name == "GND") {
            tr.width_mm = 0.08;
        }
        let rules = DesignRules::default();
        let res = auto_fix_drc_with_rules(&mut circuit, None, &rules);
        assert!(res.errors_before > 0);
        assert!(
            res.errors_after < res.errors_before,
            "expected auto-fix to reduce errors ({} -> {})",
            res.errors_before,
            res.errors_after
        );
        assert!(!res.actions.is_empty());
    }

    #[test]
    fn keepout_and_mounting_hole_drc_and_autofix() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        circuit.board.add_corner_mounting_holes("M3");
        // Drop an RF Antenna Keepout right on top of component 0 to trigger DRC-301
        let c0 = circuit.components[0].position_mm;
        circuit.board.keepouts.push(KeepoutZone {
            id: "KO1".into(),
            label: "2.4GHz RF Antenna".into(),
            kind: KeepoutKind::RfAntenna,
            center_mm: c0,
            width_mm: 12.0,
            height_mm: 10.0,
        });
        // Move component 1 right onto mounting hole MH1 to trigger DFM-302
        let mh1 = circuit.board.mounting_holes[0].position_mm;
        circuit.components[1].position_mm = mh1;

        let rules = DesignRules::default();
        let before = run_drc_erc_with_rules(&circuit, None, &rules);
        assert!(
            before.violations.iter().any(|v| v.code == "DRC-301"),
            "expected DRC-301 keepout intrusion violation"
        );
        assert!(
            before.violations.iter().any(|v| v.code == "DFM-302"),
            "expected DFM-302 mounting hole clearance violation"
        );

        let fix = auto_fix_drc_with_rules(&mut circuit, None, &rules);
        assert!(
            !fix.report_after
                .violations
                .iter()
                .any(|v| v.code == "DRC-301" && v.component_id.as_deref() == Some(circuit.components[0].id.as_str())),
            "expected auto-fix to move component 0 out of RF keepout"
        );
        assert!(
            !fix.report_after
                .violations
                .iter()
                .any(|v| v.code == "DFM-302" && v.component_id.as_deref() == Some(circuit.components[1].id.as_str())),
            "expected auto-fix to clear component 1 from mounting hole"
        );
    }

    #[test]
    fn routing_rules_diff_pairs_and_impedance_drc_checks() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        let target_net = circuit.traces[0].net_name.clone();
        // Force a narrow width, tight max_length_mm, mismatched layer, and strict Z0 on target_net
        circuit.routing.net_rules.insert(
            target_net.clone(),
            NetRouteRule {
                layer: Some(CopperLayer::Inner2),
                width_mm: Some(2.0),
                clearance_mm: Some(0.2),
                impedance_ohms: Some(120.0),
                max_length_mm: Some(1.0),
                class: Some("high_speed".into()),
                via_stitch: false,
            },
        );
        // Add a diff pair with intentional skew by pairing two differently lengthed traces
        if circuit.traces.len() >= 2 {
            let n1 = circuit.traces[0].net_name.clone();
            let n2 = circuit.traces[1].net_name.clone();
            circuit.traces[0].points_mm = vec![Vec2::new(0.0, 0.0), Vec2::new(30.0, 0.0)];
            circuit.traces[1].points_mm = vec![Vec2::new(0.0, 5.0), Vec2::new(5.0, 5.0)];
            circuit.routing.diff_pairs.push(DiffPairRule {
                name: "USB_DP_DM".into(),
                pos: n1,
                neg: n2,
                target_zdiff_ohms: 90.0,
                spacing_mm: 0.2,
                width_mm: 0.28,
                layer: CopperLayer::Top,
            });
        }

        let report = run_drc_erc(&circuit, None);
        assert!(report.violations.iter().any(|v| v.code == "DRC-401"), "expected DRC-401 width rule violation");
        assert!(report.violations.iter().any(|v| v.code == "DRC-402"), "expected DRC-402 max_length_mm violation");
        assert!(report.violations.iter().any(|v| v.code == "DRC-403"), "expected DRC-403 layer mismatch warning");
        assert!(report.violations.iter().any(|v| v.code == "DRC-404"), "expected DRC-404 impedance/skew warning");
    }

    #[test]
    fn domains_bridges_cutouts_and_zones_drc_erc_checks() {
        let mut circuit = crate::presets::load_preset("mosfet_led_driver").unwrap();
        // 1. Cutout directly under component 0 -> DRC-303
        let c0 = circuit.components[0].position_mm;
        circuit.board.cutouts.push(BoardCutout {
            id: "SLOT1".into(),
            label: "HV Isolation Slot".into(),
            center_mm: c0,
            width_mm: 8.0,
            height_mm: 3.0,
            plated: false,
        });
        // 2. Invalid copper zone (2 vertices + too-tight clearance) -> DRC-304
        circuit.board.zones.push(CopperZone {
            id: "Z_BAD".into(),
            net: "GND".into(),
            layer: CopperLayer::Bottom,
            outline: vec![[0.0, 0.0], [10.0, 0.0]],
            clearance_mm: 0.05,
            thermal_spokes: true,
            priority: 0,
        });
        // 3. Invalid domain bridge (missing target + inverted thresholds) -> ERC-405
        let n0 = circuit.nets[0].name.clone();
        circuit.bridges.push(DomainBridgeSpec {
            id: "BR_BAD".into(),
            kind: BridgeKind::SchmittComparator,
            from_net: n0.clone(),
            to_net: "NONEXISTENT_NET".into(),
            v_ref_v: None,
            v_ih_v: Some(1.0),
            v_il_v: Some(2.0),
            hysteresis_v: None,
            sample_period_ns: Some(-5.0),
            isolation_kv: None,
        });
        // 4. Undeclared analog <-> digital crossing across a component -> ERC-406
        if let Some(comp) = circuit.components.iter().find(|c| c.pins.len() >= 2 && c.pins[0].net_name != c.pins[1].net_name) {
            let a_net = comp.pins[0].net_name.clone();
            let d_net = comp.pins[1].net_name.clone();
            circuit.net_domains.insert(
                a_net,
                NetDomainSpec { kind: NetDomainKind::Analog, voltage_nom_v: Some(5.0), ..Default::default() },
            );
            circuit.net_domains.insert(
                d_net,
                NetDomainSpec { kind: NetDomainKind::Digital, voltage_nom_v: Some(3.3), ..Default::default() },
            );
        }

        let report = run_drc_erc(&circuit, None);
        assert!(report.violations.iter().any(|v| v.code == "DRC-303"), "expected DRC-303 cutout violation");
        assert!(report.violations.iter().any(|v| v.code == "DRC-304"), "expected DRC-304 copper zone violation");
        assert!(report.violations.iter().any(|v| v.code == "ERC-405"), "expected ERC-405 invalid bridge violation");
        assert!(report.violations.iter().any(|v| v.code == "ERC-406"), "expected ERC-406 undeclared domain crossing warning");
    }

    #[test]
    fn drc_catches_connector_and_harness_erc408_drc306_and_exports_wirelist() {
        let mut circuit = crate::presets::load_preset("mixed_signal_pvt_dft").unwrap();
        let valid_net = circuit.nets[0].name.clone();
        // Good connector on board edge + bad connector outside board with missing net
        circuit.connectors.push(ConnectorSpec {
            id: "J_GOOD".into(),
            label: "Sensor Harness".into(),
            family: ConnectorFamily::JstXh,
            mpn: "B3B-XH-A".into(),
            position_mm: Vec2::new(-38.0, 0.0),
            rotation_deg: 0.0,
            side: ConnectorSide::Edge,
            pins: vec![ConnectorPinSpec {
                pin: 1,
                name: "SIG".into(),
                net: valid_net.clone(),
                max_current_a: 1.5,
            }],
        });
        circuit.connectors.push(ConnectorSpec {
            id: "J_BAD".into(),
            label: "Off-Board".into(),
            family: ConnectorFamily::PinHeader,
            mpn: "HDR-2P".into(),
            position_mm: Vec2::new(99.0, 0.0),
            rotation_deg: 0.0,
            side: ConnectorSide::Top,
            pins: vec![ConnectorPinSpec {
                pin: 1,
                name: "NC".into(),
                net: "MISSING_NET_XYZ".into(),
                max_current_a: 3.0,
            }],
        });
        circuit.harnesses.push(HarnessSpec {
            id: "H1".into(),
            name: "Sensor Loom".into(),
            length_mm: 250.0,
            shielded: true,
            shield_net: Some("GND".into()),
            jacket: "Silicone".into(),
            wires: vec![WireSpec {
                id: "W1".into(),
                from_connector: "J_GOOD".into(),
                from_pin: 1,
                to_connector: "J_BAD".into(),
                to_pin: 99, // missing pin -> ERC-408
                net: valid_net,
                awg: 24,
                color: "RD".into(),
                twisted_pair_group: Some("TP_A".into()),
            }],
        });

        let report = run_drc_erc(&circuit, None);
        assert!(report.violations.iter().any(|v| v.code == "ERC-408"), "expected ERC-408 harness/connector violation");
        assert!(report.violations.iter().any(|v| v.code == "DRC-306"), "expected DRC-306 connector out-of-bounds violation");

        let cam = crate::cam::generate_cam_package(&circuit);
        let wl = cam.files.iter().find(|f| f.filename.ends_with(".wirelist.csv")).expect("wirelist.csv emitted");
        assert!(wl.content.contains("H1,W1,J_GOOD,1,J_BAD,99"));
        // 24 AWG 250mm copper wire is ~21.1 mOhm
        let r_mohm = HarnessSpec::wire_resistance_ohms(24, 250.0) * 1000.0;
        assert!(r_mohm > 18.0 && r_mohm < 24.0, "expected ~21mOhm, got {r_mohm}");
    }
}

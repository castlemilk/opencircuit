use crate::layout::{component_courtyard_half, estimate_trace_resistance_ohms};
use crate::model::*;
use serde::{Deserialize, Serialize};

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

/// Runs full PCB Design Rule Checks (DRC), Electrical Rule Checks (ERC),
/// and Thermal/Power Integrity verification against the board & latest simulation state.
pub fn run_drc_erc(circuit: &Circuit, sim_frame: Option<&SimulationFrame>) -> DrcErcReport {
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
    for i in 0..n {
        let a = &circuit.components[i];
        let (aw, ah) = component_courtyard_half(a);
        for j in (i + 1)..n {
            let b = &circuit.components[j];
            let (bw, bh) = component_courtyard_half(b);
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

    for comp in &circuit.components {
        let (cw, ch) = component_courtyard_half(comp);
        if comp.position_mm.x.abs() + cw > half_bw - 1.5 || comp.position_mm.y.abs() + ch > half_bh - 1.5 {
            violations.push(RuleViolation {
                code: "DRC-102".into(),
                category: RuleCategory::Drc,
                severity: RuleSeverity::Warning,
                message: format!("Component {} encroaches within 1.5mm of PCB board edge", comp.id),
                component_id: Some(comp.id.clone()),
                net_name: None,
            });
        }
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
    }

    // --- DRC: Minimum trace width & high-current copper width check ---
    for trace in &circuit.traces {
        if trace.width_mm < 0.15 {
            violations.push(RuleViolation {
                code: "DRC-104".into(),
                category: RuleCategory::Drc,
                severity: RuleSeverity::Error,
                message: format!("Trace on net '{}' width {:.2}mm violates 0.15mm fab minimum", trace.net_name, trace.width_mm),
                component_id: None,
                net_name: Some(trace.net_name.clone()),
            });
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

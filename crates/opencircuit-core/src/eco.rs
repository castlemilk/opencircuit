//! Hardware ECO (Engineering Change Order) & Structural Git-Style Circuit Diff Engine.
//! Computes exact component, parameter, placement, netlist, copper wirelength, via, and BOM cost deltas
//! between a baseline circuit snapshot and the current working revision.

use crate::export::generate_bom;
use crate::layout::compute_total_trace_length_mm;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcoChange {
    pub kind: String, // "added" | "removed" | "modified"
    pub domain: String, // "component" | "net" | "board"
    pub target: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcoDiffReport {
    pub total_changes: usize,
    pub components_added: usize,
    pub components_removed: usize,
    pub components_modified: usize,
    pub nets_changed: usize,
    pub copper_delta_mm: f64,
    pub via_delta: i64,
    pub bom_cost_delta_usd: f64,
    pub changes: Vec<EcoChange>,
}

/// Computes a structured Hardware ECO diff comparing `current` against `baseline`.
pub fn compute_circuit_eco_diff(baseline: &Circuit, current: &Circuit) -> EcoDiffReport {
    let mut changes = Vec::new();
    let mut comp_added = 0usize;
    let mut comp_removed = 0usize;
    let mut comp_modified = 0usize;
    let mut nets_changed = 0usize;

    let base_map: BTreeMap<&str, &Component> = baseline
        .components
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();
    let cur_map: BTreeMap<&str, &Component> = current
        .components
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();

    for (&id, cur) in &cur_map {
        match base_map.get(id) {
            None => {
                comp_added += 1;
                changes.push(EcoChange {
                    kind: "added".into(),
                    domain: "component".into(),
                    target: id.to_string(),
                    detail: format!(
                        "{:?} · {} ({}) at ({:.1}, {:.1})mm",
                        cur.kind, cur.part_number, cur.label, cur.position_mm.x, cur.position_mm.y
                    ),
                });
            }
            Some(old) => {
                let mut diffs = Vec::new();
                let old_v = old.params.primary_value;
                let cur_v = cur.params.primary_value;
                let denom = old_v.abs().max(cur_v.abs()).max(1e-18);
                if (old_v - cur_v).abs() / denom > 1e-6 {
                    let unit = cur.kind.primary_unit();
                    diffs.push(format!(
                        "val {} → {}",
                        crate::library::format_si(old_v, unit),
                        crate::library::format_si(cur_v, unit)
                    ));
                }
                if old.part_number != cur.part_number {
                    diffs.push(format!("MPN {} → {}", old.part_number, cur.part_number));
                }
                let move_d = old.position_mm.dist(cur.position_mm);
                if move_d > 0.25 {
                    diffs.push(format!(
                        "moved Δ{move_d:.1}mm ({:.1},{:.1})",
                        cur.position_mm.x, cur.position_mm.y
                    ));
                }
                if (old.rotation_deg - cur.rotation_deg).abs() > 0.5 {
                    diffs.push(format!("rot {:.0}° → {:.0}°", old.rotation_deg, cur.rotation_deg));
                }
                if !diffs.is_empty() {
                    comp_modified += 1;
                    changes.push(EcoChange {
                        kind: "modified".into(),
                        domain: "component".into(),
                        target: id.to_string(),
                        detail: diffs.join(" · "),
                    });
                }
            }
        }
    }

    for (&id, old) in &base_map {
        if !cur_map.contains_key(id) {
            comp_removed += 1;
            changes.push(EcoChange {
                kind: "removed".into(),
                domain: "component".into(),
                target: id.to_string(),
                detail: format!("Removed {:?} ({})", old.kind, old.part_number),
            });
        }
    }

    // Netlist connectivity diff
    let base_nets: BTreeMap<&str, BTreeSet<&str>> = baseline
        .nets
        .iter()
        .map(|n| (n.name.as_str(), n.connections.iter().map(|s| s.as_str()).collect()))
        .collect();
    let cur_nets: BTreeMap<&str, BTreeSet<&str>> = current
        .nets
        .iter()
        .map(|n| (n.name.as_str(), n.connections.iter().map(|s| s.as_str()).collect()))
        .collect();

    for (&n, cur_pins) in &cur_nets {
        match base_nets.get(n) {
            None => {
                nets_changed += 1;
                changes.push(EcoChange {
                    kind: "added".into(),
                    domain: "net".into(),
                    target: n.to_string(),
                    detail: format!("New net ({} pins)", cur_pins.len()),
                });
            }
            Some(old_pins) if old_pins != cur_pins => {
                nets_changed += 1;
                changes.push(EcoChange {
                    kind: "modified".into(),
                    domain: "net".into(),
                    target: n.to_string(),
                    detail: format!("Pins {} → {}", old_pins.len(), cur_pins.len()),
                });
            }
            _ => {}
        }
    }
    for &n in base_nets.keys() {
        if !cur_nets.contains_key(n) {
            nets_changed += 1;
            changes.push(EcoChange {
                kind: "removed".into(),
                domain: "net".into(),
                target: n.to_string(),
                detail: "Removed net".into(),
            });
        }
    }

    if baseline.board.solder_mask != current.board.solder_mask {
        changes.push(EcoChange {
            kind: "modified".into(),
            domain: "board".into(),
            target: "SolderMask".into(),
            detail: format!(
                "{} → {}",
                baseline.board.solder_mask.display_name(),
                current.board.solder_mask.display_name()
            ),
        });
    }
    if baseline.board.gnd_copper_pour != current.board.gnd_copper_pour {
        changes.push(EcoChange {
            kind: "modified".into(),
            domain: "board".into(),
            target: "GndCopperPour".into(),
            detail: if current.board.gnd_copper_pour {
                "Enabled GND polygon pour".into()
            } else {
                "Disabled GND polygon pour".into()
            },
        });
    }

    let len_before = compute_total_trace_length_mm(baseline);
    let len_after = compute_total_trace_length_mm(current);
    let bom_before = generate_bom(baseline).estimated_bom_cost_usd;
    let bom_after = generate_bom(current).estimated_bom_cost_usd;

    EcoDiffReport {
        total_changes: changes.len(),
        components_added: comp_added,
        components_removed: comp_removed,
        components_modified: comp_modified,
        nets_changed,
        copper_delta_mm: len_after - len_before,
        via_delta: current.vias.len() as i64 - baseline.vias.len() as i64,
        bom_cost_delta_usd: bom_after - bom_before,
        changes,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EcoRevisionSummary {
    pub id: String,
    pub name: String,
    pub source_sha256: String,
    pub sim_semantic_sha256: String,
    pub drc_errors: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FullEcoDiffReport {
    pub base: EcoRevisionSummary,
    pub head: EcoRevisionSummary,
    /// `"IDENTICAL"` | `"LAYOUT_OR_METADATA_ONLY"` | `"ELECTRICAL_CHANGE"`
    pub impact_class: String,
    pub source_changed: bool,
    pub sim_semantic_changed: bool,
    pub drc_error_delta: i64,
    pub eco: EcoDiffReport,
}

/// Computes the complete Hardware ECO Diff including Dual RFC-8785 hashes (`source_sha256` &
/// `sim_semantic_sha256`), impact classification, and DRC/ERC error delta.
pub fn compute_full_eco_diff(baseline: &Circuit, current: &Circuit) -> FullEcoDiffReport {
    let eco = compute_circuit_eco_diff(baseline, current);
    let snap_base = crate::canonical::build_canonical_snapshot(baseline);
    let snap_head = crate::canonical::build_canonical_snapshot(current);
    let drc_base = crate::drc::run_drc_erc(baseline, None);
    let drc_head = crate::drc::run_drc_erc(current, None);

    let source_changed = snap_base.source_sha256 != snap_head.source_sha256;
    let sim_changed = snap_base.sim_semantic_sha256 != snap_head.sim_semantic_sha256;
    let impact_class = if !source_changed {
        "IDENTICAL"
    } else if !sim_changed {
        "LAYOUT_OR_METADATA_ONLY"
    } else {
        "ELECTRICAL_CHANGE"
    };
    let drc_delta = drc_head.error_count as i64 - drc_base.error_count as i64;

    FullEcoDiffReport {
        base: EcoRevisionSummary {
            id: baseline.id.clone(),
            name: baseline.name.clone(),
            source_sha256: snap_base.source_sha256,
            sim_semantic_sha256: snap_base.sim_semantic_sha256,
            drc_errors: drc_base.error_count,
        },
        head: EcoRevisionSummary {
            id: current.id.clone(),
            name: current.name.clone(),
            source_sha256: snap_head.source_sha256,
            sim_semantic_sha256: snap_head.sim_semantic_sha256,
            drc_errors: drc_head.error_count,
        },
        impact_class: impact_class.to_string(),
        source_changed,
        sim_semantic_changed: sim_changed,
        drc_error_delta: drc_delta,
        eco,
    }
}

/// Formats a `FullEcoDiffReport` as a GitHub/Cuttlefish PR-ready Markdown table & hash provenance summary.
pub fn format_eco_diff_markdown(report: &FullEcoDiffReport) -> String {
    use std::fmt::Write;
    let mut md = String::with_capacity(2048);
    let base_short = &report.base.source_sha256[..report.base.source_sha256.len().min(12)];
    let head_short = &report.head.source_sha256[..report.head.source_sha256.len().min(12)];
    let _ = writeln!(md, "## OpenCircuit Hardware ECO Diff");
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Base**: `{}` ({}) · `src={}`",
        report.base.id, report.base.name, base_short
    );
    let _ = writeln!(
        md,
        "- **Head**: `{}` ({}) · `src={}`",
        report.head.id, report.head.name, head_short
    );
    let _ = writeln!(
        md,
        "- **Impact Classification**: **`{}`** (`sim_semantic_sha256`: {})",
        report.impact_class,
        if report.sim_semantic_changed {
            "CHANGED — re-verify simulation"
        } else {
            "INVARIANT — electrical behavior preserved"
        }
    );
    let _ = writeln!(
        md,
        "- **Summary**: `+{}` / `-{}` / `~{}` components · `{}` net changes · `ΔCopper {:+.1} mm` · `ΔVias {:+}` · `ΔBOM ${:+.2}` · `ΔDRC {:+}` ({} → {})",
        report.eco.components_added,
        report.eco.components_removed,
        report.eco.components_modified,
        report.eco.nets_changed,
        report.eco.copper_delta_mm,
        report.eco.via_delta,
        report.eco.bom_cost_delta_usd,
        report.drc_error_delta,
        report.base.drc_errors,
        report.head.drc_errors
    );
    if !report.eco.changes.is_empty() {
        let _ = writeln!(md);
        let _ = writeln!(md, "| Kind | Domain | Target | Detail |");
        let _ = writeln!(md, "|---|---|---|---|");
        for ch in &report.eco.changes {
            let _ = writeln!(
                md,
                "| `{}` | `{}` | `{}` | {} |",
                ch.kind, ch.domain, ch.target, ch.detail
            );
        }
    }
    md
}

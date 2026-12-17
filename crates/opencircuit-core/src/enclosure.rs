//! 3D Mechanical Enclosure Co-Design & Clearance / Collision Audit Engine.
//! Checks every mounted 3D component envelope against enclosure ceiling height, wall clearance,
//! and standoff elevation for SolidWorks / Fusion 360 mechanical co-design.

use crate::layout::component_courtyard_half;
use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnclosureSpec {
    pub enabled: bool,
    pub inner_width_mm: f64,
    pub inner_height_mm: f64,
    pub inner_ceiling_mm: f64,
    pub wall_thickness_mm: f64,
    pub standoff_mm: f64,
}

impl Default for EnclosureSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            inner_width_mm: 102.0,
            inner_height_mm: 72.0,
            inner_ceiling_mm: 18.0,
            wall_thickness_mm: 2.2,
            standoff_mm: 3.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnclosureViolation {
    pub code: String,
    pub component_id: String,
    pub component_height_mm: f64,
    pub available_mm: f64,
    pub interference_mm: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnclosureFitReport {
    pub passed: bool,
    pub max_component_height_mm: f64,
    pub tallest_component_id: String,
    pub available_headroom_mm: f64,
    pub min_ceiling_clearance_mm: f64,
    pub violations: Vec<EnclosureViolation>,
}

/// Returns physical mounted height (mm) above PCB top copper for each package footprint.
pub fn component_height_mm(fp: PackageFootprint) -> f64 {
    match fp {
        PackageFootprint::To220 => 14.5,
        PackageFootprint::ElectrolyticRadial => 11.0,
        PackageFootprint::Led5mm => 9.0,
        PackageFootprint::Terminal2P => 8.5,
        PackageFootprint::InductorShielded => 6.0,
        PackageFootprint::AxialTht => 4.2,
        PackageFootprint::Soic8 | PackageFootprint::Dip8 | PackageFootprint::Qfp32 => 3.2,
        _ => 1.8,
    }
}

/// Runs 3D mechanical interference & clearance checks of the PCB assembly inside `spec`.
pub fn check_enclosure_fit(circuit: &Circuit, spec: &EnclosureSpec) -> EnclosureFitReport {
    let available_headroom = (spec.inner_ceiling_mm - spec.standoff_mm - circuit.board.thickness_mm).max(1.0);
    let half_w = spec.inner_width_mm * 0.5;
    let half_h = spec.inner_height_mm * 0.5;

    let mut max_h = 0.0f64;
    let mut tallest_id = String::new();
    let mut violations = Vec::new();

    if circuit.board.width_mm > spec.inner_width_mm - 0.5 || circuit.board.height_mm > spec.inner_height_mm - 0.5 {
        violations.push(EnclosureViolation {
            code: "ENC-300".into(),
            component_id: "PCB".into(),
            component_height_mm: circuit.board.thickness_mm,
            available_mm: spec.inner_width_mm.min(spec.inner_height_mm),
            interference_mm: (circuit.board.width_mm - spec.inner_width_mm)
                .max(circuit.board.height_mm - spec.inner_height_mm)
                .max(0.5),
            message: format!(
                "PCB ({:.0}×{:.0}mm) exceeds enclosure cavity ({:.0}×{:.0}mm)",
                circuit.board.width_mm, circuit.board.height_mm, spec.inner_width_mm, spec.inner_height_mm
            ),
        });
    }

    for comp in &circuit.components {
        let h = component_height_mm(comp.footprint);
        if h > max_h {
            max_h = h;
            tallest_id = comp.id.clone();
        }
        if h > available_headroom {
            let clash = h - available_headroom;
            violations.push(EnclosureViolation {
                code: "ENC-301".into(),
                component_id: comp.id.clone(),
                component_height_mm: h,
                available_mm: available_headroom,
                interference_mm: clash,
                message: format!(
                    "{} ({:.1}mm tall) collides with enclosure lid by {:.1}mm (headroom {:.1}mm)",
                    comp.id, h, clash, available_headroom
                ),
            });
        }
        let (hx, hy) = component_courtyard_half(comp);
        if comp.position_mm.x.abs() + hx > half_w - 0.8 || comp.position_mm.y.abs() + hy > half_h - 0.8 {
            violations.push(EnclosureViolation {
                code: "ENC-302".into(),
                component_id: comp.id.clone(),
                component_height_mm: h,
                available_mm: 0.8,
                interference_mm: 0.8,
                message: format!("{} violates 0.8mm inner enclosure wall clearance", comp.id),
            });
        }
    }

    EnclosureFitReport {
        passed: violations.is_empty(),
        max_component_height_mm: max_h,
        tallest_component_id: tallest_id,
        available_headroom_mm: available_headroom,
        min_ceiling_clearance_mm: available_headroom - max_h,
        violations,
    }
}

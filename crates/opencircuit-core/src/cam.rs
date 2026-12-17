//! Manufacturing CAM Export Engine:
//! - RS-274X Gerber layers (Top Copper .gtl, Bottom Copper .gbl, Board Outline .gko)
//! - Excellon NC Drill (.drl) for vias, THT pins, and corner mounting standoffs
//! - SMT Pick-and-Place Centroid (.cpl.csv) ready for JLCPCB / PCBWay / Eurocircuits

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CamFile {
    pub filename: String,
    pub format: String,
    pub layer_role: String,
    pub line_count: usize,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CamPackage {
    pub circuit_id: String,
    pub board_width_mm: f64,
    pub board_height_mm: f64,
    pub layer_count: u32,
    pub total_pads: usize,
    pub total_vias: usize,
    pub total_drill_hits: usize,
    pub files: Vec<CamFile>,
}

/// Converts millimeter coordinate to Gerber 3.6 fixed-point integer string (1e-6 mm units -> 1e6 scale? Standard MM 3.4 or 4.6 -> here 4.4 / 3.4: 10_000 units per mm for crisp %FSLAX34Y34*%).
fn gerber_coord(mm: f64) -> i64 {
    (mm * 10_000.0).round() as i64
}

fn pad_size_for_footprint(fp: PackageFootprint) -> (f64, bool) {
    // Returns (diameter_mm, is_through_hole)
    match fp {
        PackageFootprint::Smd0603 => (0.95, false),
        PackageFootprint::Smd0805 => (1.25, false),
        PackageFootprint::Smd1206 => (1.55, false),
        PackageFootprint::LedSmd => (1.30, false),
        PackageFootprint::Sot23 => (0.90, false),
        PackageFootprint::Soic8 => (0.85, false),
        PackageFootprint::Qfp32 => (0.60, false),
        PackageFootprint::InductorShielded => (2.40, false),
        PackageFootprint::AxialTht => (1.80, true),
        PackageFootprint::ElectrolyticRadial => (1.90, true),
        PackageFootprint::Led5mm => (1.80, true),
        PackageFootprint::To220 => (1.95, true),
        PackageFootprint::Dip8 => (1.60, true),
        PackageFootprint::Terminal2P => (2.40, true),
    }
}

fn component_pin_world_mm(comp: &Component, pin: &Pin) -> (f64, f64) {
    let wp = pin
        .local_position_mm
        .rotate_deg(comp.rotation_deg)
        .add(comp.position_mm);
    (wp.x, wp.y)
}

/// Generates a standards-compliant RS-274X Gerber copper layer (.gtl or .gbl).
pub fn export_gerber_copper(circuit: &Circuit, layer: CopperLayer) -> String {
    let mut out = String::with_capacity(4096);
    let layer_tag = match layer {
        CopperLayer::Top => "Top Copper (GTL)",
        CopperLayer::Bottom => "Bottom Copper (GBL)",
        CopperLayer::Inner1 => "Inner Layer 1 (G1)",
        CopperLayer::Inner2 => "Inner Layer 2 (G2)",
    };

    let _ = writeln!(out, "G04 OpenCircuit RS-274X Gerber Export — {} ({})*", circuit.name, layer_tag);
    let _ = writeln!(out, "G04 Board: {:.2}mm x {:.2}mm, {} layers*", circuit.board.width_mm, circuit.board.height_mm, circuit.board.layer_count);
    let _ = writeln!(out, "%FSLAX34Y34*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%LPD*%");

    // Collect distinct aperture diameters (rounded to 0.01 mm)
    let mut apertures: BTreeMap<i32, usize> = BTreeMap::new();
    let mut next_d = 10usize;
    let mut register_ap = |diam_mm: f64| -> usize {
        let key = (diam_mm.clamp(0.15, 5.0) * 100.0).round() as i32;
        *apertures.entry(key).or_insert_with(|| {
            let code = next_d;
            next_d += 1;
            code
        })
    };

    // Register trace widths, via annular rings, and pad diameters
    for tr in &circuit.traces {
        let matches = match layer {
            CopperLayer::Bottom => tr.layer == CopperLayer::Bottom,
            _ => tr.layer != CopperLayer::Bottom,
        };
        if matches {
            register_ap(tr.width_mm);
        }
    }
    for via in &circuit.vias {
        register_ap(via.outer_diameter_mm);
    }
    for comp in &circuit.components {
        let (pad_d, is_tht) = pad_size_for_footprint(comp.footprint);
        if layer == CopperLayer::Top || is_tht {
            register_ap(pad_d);
        }
    }

    // Emit aperture table
    let mut sorted_aps: Vec<(usize, f64)> = apertures
        .iter()
        .map(|(k, &d)| (d, *k as f64 / 100.0))
        .collect();
    sorted_aps.sort_by_key(|(d, _)| *d);
    for (code, diam) in sorted_aps {
        let _ = writeln!(out, "%ADD{}C,{:.4}*%", code, diam);
    }

    let lookup_ap = |diam_mm: f64| -> usize {
        let key = (diam_mm.clamp(0.15, 5.0) * 100.0).round() as i32;
        *apertures.get(&key).unwrap_or(&10)
    };

    // Draw traces
    let mut active_d = 0usize;
    let _ = writeln!(out, "G01*");
    for tr in &circuit.traces {
        let matches = match layer {
            CopperLayer::Bottom => tr.layer == CopperLayer::Bottom,
            _ => tr.layer != CopperLayer::Bottom,
        };
        if !matches || tr.points_mm.len() < 2 {
            continue;
        }
        let d = lookup_ap(tr.width_mm);
        if d != active_d {
            let _ = writeln!(out, "D{}*", d);
            active_d = d;
        }
        let _ = writeln!(out, "G04 Net {}*", tr.net_name);
        let p0 = tr.points_mm[0];
        let _ = writeln!(out, "X{}Y{}D02*", gerber_coord(p0.x), gerber_coord(-p0.y));
        for pt in &tr.points_mm[1..] {
            let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(pt.x), gerber_coord(-pt.y));
        }
    }

    // Flash component pads
    let _ = writeln!(out, "G04 Component Pads*");
    for comp in &circuit.components {
        let (pad_d, is_tht) = pad_size_for_footprint(comp.footprint);
        if layer != CopperLayer::Top && !is_tht {
            continue;
        }
        let d = lookup_ap(pad_d);
        if d != active_d {
            let _ = writeln!(out, "D{}*", d);
            active_d = d;
        }
        for pin in &comp.pins {
            let (wx, wy) = component_pin_world_mm(comp, pin);
            let _ = writeln!(out, "X{}Y{}D03*", gerber_coord(wx), gerber_coord(-wy));
        }
    }

    // Flash via annular rings
    if !circuit.vias.is_empty() {
        let _ = writeln!(out, "G04 Via Annular Rings*");
        for via in &circuit.vias {
            let d = lookup_ap(via.outer_diameter_mm);
            if d != active_d {
                let _ = writeln!(out, "D{}*", d);
                active_d = d;
            }
            let _ = writeln!(
                out,
                "X{}Y{}D03*",
                gerber_coord(via.position_mm.x),
                gerber_coord(-via.position_mm.y)
            );
        }
    }

    let _ = writeln!(out, "M02*");
    out
}

/// Generates an RS-274X Gerber Board Outline (.gko) file.
pub fn export_gerber_outline(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(512);
    let hw = circuit.board.width_mm * 0.5;
    let hh = circuit.board.height_mm * 0.5;
    let _ = writeln!(out, "G04 OpenCircuit Board Outline (GKO) — {}*", circuit.name);
    let _ = writeln!(out, "%FSLAX34Y34*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%LPD*%");
    let _ = writeln!(out, "%ADD10C,0.1500*%");
    let _ = writeln!(out, "D10*");
    let _ = writeln!(out, "G01*");
    let _ = writeln!(out, "X{}Y{}D02*", gerber_coord(-hw), gerber_coord(-hh));
    let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(hw), gerber_coord(-hh));
    let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(hw), gerber_coord(hh));
    let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(-hw), gerber_coord(hh));
    let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(-hw), gerber_coord(-hh));
    let _ = writeln!(out, "M02*");
    out
}

/// Generates an Excellon NC Drill (.drl) file for vias, THT pins, and 4 corner mounting holes.
pub fn export_excellon_drill(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(1024);
    let _ = writeln!(out, "; OpenCircuit Excellon NC Drill — {}", circuit.name);
    let _ = writeln!(out, "M48");
    let _ = writeln!(out, "METRIC,TZ");
    let _ = writeln!(out, "T1C0.300"); // Standard 0.30mm plated via drill
    let _ = writeln!(out, "T2C0.900"); // Standard 0.90mm THT component lead drill
    let _ = writeln!(out, "T3C2.500"); // M2.5 corner mounting holes
    let _ = writeln!(out, "%");
    let _ = writeln!(out, "G90");
    let _ = writeln!(out, "G05");

    // T1: Vias
    if !circuit.vias.is_empty() {
        let _ = writeln!(out, "T1");
        for via in &circuit.vias {
            let _ = writeln!(out, "X{:.3}Y{:.3}", via.position_mm.x, -via.position_mm.y);
        }
    }

    // T2: Through-hole component leads
    let mut tht_hits = Vec::new();
    for comp in &circuit.components {
        let (_, is_tht) = pad_size_for_footprint(comp.footprint);
        if is_tht {
            for pin in &comp.pins {
                tht_hits.push(component_pin_world_mm(comp, pin));
            }
        }
    }
    if !tht_hits.is_empty() {
        let _ = writeln!(out, "T2");
        for (wx, wy) in tht_hits {
            let _ = writeln!(out, "X{:.3}Y{:.3}", wx, -wy);
        }
    }

    // T3: 4 corner mounting holes
    let mx = circuit.board.width_mm * 0.5 - 4.2;
    let mz = circuit.board.height_mm * 0.5 - 4.2;
    let _ = writeln!(out, "T3");
    for (sx, sy) in [(-mx, -mz), (mx, -mz), (mx, mz), (-mx, mz)] {
        let _ = writeln!(out, "X{:.3}Y{:.3}", sx, -sy);
    }

    let _ = writeln!(out, "T0");
    let _ = writeln!(out, "M30");
    out
}

/// Generates an SMT Pick-and-Place Centroid file (.cpl.csv) compatible with JLCPCB / Altium assembly.
pub fn export_pick_and_place_csv(circuit: &Circuit) -> String {
    let mut out = String::from("Designator,Val,Package,Mid X(mm),Mid Y(mm),Rotation,Layer\n");
    for comp in &circuit.components {
        let pkg = format!("{:?}", comp.footprint);
        let _ = writeln!(
            out,
            "{},\"{}\",{},{:.3},{:.3},{:.1},Top",
            comp.id,
            comp.label.replace('"', "'"),
            pkg,
            comp.position_mm.x,
            -comp.position_mm.y,
            comp.rotation_deg.rem_euclid(360.0)
        );
    }
    out
}

/// Builds the complete manufacturing CAM package (Gerbers + Excellon Drill + Pick-and-Place CPL).
pub fn generate_cam_package(circuit: &Circuit) -> CamPackage {
    let gtl = export_gerber_copper(circuit, CopperLayer::Top);
    let gbl = export_gerber_copper(circuit, CopperLayer::Bottom);
    let gko = export_gerber_outline(circuit);
    let drl = export_excellon_drill(circuit);
    let cpl = export_pick_and_place_csv(circuit);

    let total_pads: usize = circuit.components.iter().map(|c| c.pins.len()).sum();
    let tht_pins: usize = circuit
        .components
        .iter()
        .filter(|c| pad_size_for_footprint(c.footprint).1)
        .map(|c| c.pins.len())
        .sum();
    let total_drill_hits = circuit.vias.len() + tht_pins + 4;

    let base = circuit.id.replace(' ', "_");
    let make_file = |ext: &str, format: &str, role: &str, content: String| CamFile {
        filename: format!("{base}.{ext}"),
        format: format.to_string(),
        layer_role: role.to_string(),
        line_count: content.lines().count(),
        content,
    };

    CamPackage {
        circuit_id: circuit.id.clone(),
        board_width_mm: circuit.board.width_mm,
        board_height_mm: circuit.board.height_mm,
        layer_count: circuit.board.layer_count,
        total_pads,
        total_vias: circuit.vias.len(),
        total_drill_hits,
        files: vec![
            make_file("gtl", "RS-274X", "Top Copper", gtl),
            make_file("gbl", "RS-274X", "Bottom Copper", gbl),
            make_file("gko", "RS-274X", "Board Outline", gko),
            make_file("drl", "Excellon NC", "Plated Drill Holes", drl),
            make_file("cpl.csv", "SMT Centroid CSV", "Pick & Place Assembly", cpl),
        ],
    }
}

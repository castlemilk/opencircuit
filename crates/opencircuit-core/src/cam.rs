//! Manufacturing CAM Export Engine:
//! - RS-274X Gerber layers (Top Copper .gtl, Bottom Copper .gbl, Board Outline .gko)
//! - Excellon NC Drill (.drl) for vias, THT pins, and corner mounting standoffs
//! - SMT Pick-and-Place Centroid (.cpl.csv) ready for JLCPCB / PCBWay / Eurocircuits

use crate::copper::{audit_resolved_copper, resolve_pours, resolve_pours_on, ResolvedCopper, ResolvedPour};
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

/// Preflight safety errors preventing misleading or partial CAM fabrication exports.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CamPreflightError {
    #[error("Board dimensions must be positive before CAM export.")]
    InvalidBoardDimensions,
    #[error("This board has {0} layers; CAM plotter currently emits up to 4 copper layers (.gtl/.g1l/.g2l/.gbl).")]
    UnsupportedStackup(u32),
    #[error("Via {0} needs a positive drill diameter (>= 0.001 mm) strictly smaller than its outer copper pad.")]
    InvalidDrill(usize),
    #[error("A copper pour could not be resolved into copper with clearance to other nets.")]
    UnresolvedPour,
    #[error("The copper is not safe to fabricate: {0}.")]
    UnsafeCopper(String),
}

/// Runs core geometric and stackup preflight checks on a board before CAM export.
pub fn preflight_cam_export(circuit: &Circuit) -> Result<(), CamPreflightError> {
    if circuit.board.width_mm <= 0.0 || circuit.board.height_mm <= 0.0 {
        return Err(CamPreflightError::InvalidBoardDimensions);
    }
    if circuit.board.layer_count > 4 {
        return Err(CamPreflightError::UnsupportedStackup(circuit.board.layer_count));
    }
    for (idx, via) in circuit.vias.iter().enumerate() {
        if !via.drill_diameter_mm.is_finite()
            || !via.outer_diameter_mm.is_finite()
            || via.drill_diameter_mm < 0.001
            || via.drill_diameter_mm >= via.outer_diameter_mm
        {
            return Err(CamPreflightError::InvalidDrill(idx));
        }
    }
    Ok(())
}

/// Strict fabrication preflight: also refuses pours that could not be resolved, and copper that is shorted,
/// open or incomplete when checked net by net.
pub fn preflight_cam_export_strict(circuit: &Circuit) -> Result<(), CamPreflightError> {
    preflight_cam_export(circuit)?;
    let copper = resolve_pours(circuit);
    if !copper.unresolved.is_empty() {
        return Err(CamPreflightError::UnresolvedPour);
    }
    let audit = audit_resolved_copper(circuit, &copper);
    if audit.blocks_fabrication() {
        return Err(CamPreflightError::UnsafeCopper(audit.summary()));
    }
    Ok(())
}

/// Converts millimeter coordinate to Gerber 3.6 fixed-point integer string (1e-6 mm units -> 1e6 scale? Standard MM 3.4 or 4.6 -> here 4.4 / 3.4: 10_000 units per mm for crisp %FSLAX34Y34*%).
fn gerber_coord(mm: f64) -> i64 {
    (mm * 10_000.0).round() as i64
}

pub(crate) fn pad_size_for_footprint(fp: PackageFootprint) -> (f64, bool) {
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

pub(crate) fn component_pin_world_mm(comp: &Component, pin: &Pin) -> (f64, f64) {
    let wp = pin
        .local_position_mm
        .rotate_deg(comp.rotation_deg)
        .add(comp.position_mm);
    (wp.x, wp.y)
}

/// Generates a standards-compliant RS-274X Gerber copper layer (.gtl or .gbl).
pub fn export_gerber_copper(circuit: &Circuit, layer: CopperLayer) -> String {
    export_gerber_copper_resolved(circuit, layer, &resolve_pours_on(circuit, &[layer]))
}

/// Writes the pours of one layer as Gerber regions: each solid piece dark, then its openings clear.
/// Larger pieces go first, so a piece that sits inside an opening is drawn after that opening is cleared.
fn write_pour_regions(out: &mut String, pours: &[&ResolvedPour]) {
    fn region(out: &mut String, ring: &[[f64; 2]]) {
        let _ = writeln!(out, "G36*");
        for (i, p) in ring.iter().chain(ring.first()).enumerate() {
            let d = if i == 0 { "D02" } else { "D01" };
            let _ = writeln!(out, "X{}Y{}{d}*", gerber_coord(p[0]), gerber_coord(-p[1]));
        }
        let _ = writeln!(out, "G37*");
    }
    let mut pieces: Vec<_> = pours.iter().flat_map(|p| p.polygons.iter()).collect();
    pieces.sort_by(|a, b| b.outer_area_mm2().total_cmp(&a.outer_area_mm2()));
    for piece in pieces {
        region(out, &piece.outer);
        if !piece.holes.is_empty() {
            let _ = writeln!(out, "%LPC*%");
            for hole in &piece.holes {
                region(out, hole);
            }
            let _ = writeln!(out, "%LPD*%");
        }
    }
}

pub(crate) fn export_gerber_copper_resolved(circuit: &Circuit, layer: CopperLayer, copper: &ResolvedCopper) -> String {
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

    // Register trace widths, via annular rings, and pad diameters (strict per-layer separation!)
    for tr in &circuit.traces {
        if tr.layer == layer {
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
    for tp in &circuit.board.testpoints {
        let on_layer = (layer == CopperLayer::Top && tp.side == TestpointSide::Top)
            || (layer == CopperLayer::Bottom && tp.side == TestpointSide::Bottom);
        if on_layer {
            register_ap(tp.diameter_mm);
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

    let _ = writeln!(out, "G01*");

    // Pours come first: their openings are drawn clear, and must not erase the pads and traces inside them.
    let pours: Vec<&ResolvedPour> = copper.on_layer(layer).collect();
    for pour in &pours {
        let _ = writeln!(
            out,
            "G04 Copper Zone {} (Net: {}, Clearance: {:.2}mm, Thermal: {})*",
            pour.id,
            pour.net,
            pour.clearance_mm,
            if pour.thermal_spokes { "spokes" } else { "solid" }
        );
    }
    write_pour_regions(&mut out, &pours);

    // Draw traces strictly belonging to `layer`
    let mut active_d = 0usize;
    for tr in &circuit.traces {
        if tr.layer != layer || tr.points_mm.len() < 2 {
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

    // Flash DFT / ICT testpoint copper pads on Top / Bottom layers
    let layer_tps: Vec<&TestpointSpec> = circuit
        .board
        .testpoints
        .iter()
        .filter(|tp| {
            (layer == CopperLayer::Top && tp.side == TestpointSide::Top)
                || (layer == CopperLayer::Bottom && tp.side == TestpointSide::Bottom)
        })
        .collect();
    if !layer_tps.is_empty() {
        let _ = writeln!(out, "G04 DFT / ICT Testpoint Copper Pads*");
        for tp in layer_tps {
            let d = lookup_ap(tp.diameter_mm);
            if d != active_d {
                let _ = writeln!(out, "D{}*", d);
                active_d = d;
            }
            let _ = writeln!(
                out,
                "X{}Y{}D03*",
                gerber_coord(tp.position_mm.x),
                gerber_coord(-tp.position_mm.y)
            );
        }
    }

    let _ = writeln!(out, "M02*");
    out
}

/// Generates RS-274X Solder Mask opening layer (.gts Top or .gbs Bottom, +0.10mm mask expansion).
pub fn export_gerber_soldermask(circuit: &Circuit, layer: CopperLayer) -> String {
    let mut out = String::with_capacity(2048);
    let tag = if layer == CopperLayer::Bottom { "Bottom Solder Mask (GBS)" } else { "Top Solder Mask (GTS)" };
    let _ = writeln!(out, "G04 OpenCircuit RS-274X {} — {}*", tag, circuit.name);
    let _ = writeln!(out, "%FSLAX34Y34*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%LPD*%");
    let mut apertures: BTreeMap<i32, usize> = BTreeMap::new();
    let mut next_d = 10usize;
    let mut reg = |diam: f64| {
        let key = ((diam + 0.10).clamp(0.25, 5.2) * 100.0).round() as i32;
        *apertures.entry(key).or_insert_with(|| {
            let c = next_d;
            next_d += 1;
            c
        })
    };
    for comp in &circuit.components {
        let (d, tht) = pad_size_for_footprint(comp.footprint);
        if layer == CopperLayer::Top || tht {
            reg(d);
        }
    }
    let mut sorted: Vec<(usize, f64)> = apertures.iter().map(|(k, &d)| (d, *k as f64 / 100.0)).collect();
    sorted.sort_by_key(|(d, _)| *d);
    for (c, diam) in sorted {
        let _ = writeln!(out, "%ADD{}C,{:.4}*%", c, diam);
    }
    let mut active_d = 0usize;
    for comp in &circuit.components {
        let (d, tht) = pad_size_for_footprint(comp.footprint);
        if layer != CopperLayer::Top && !tht {
            continue;
        }
        let key = ((d + 0.10).clamp(0.25, 5.2) * 100.0).round() as i32;
        let code = *apertures.get(&key).unwrap_or(&10);
        if code != active_d {
            let _ = writeln!(out, "D{}*", code);
            active_d = code;
        }
        for pin in &comp.pins {
            let (wx, wy) = component_pin_world_mm(comp, pin);
            let _ = writeln!(out, "X{}Y{}D03*", gerber_coord(wx), gerber_coord(-wy));
        }
    }
    let _ = writeln!(out, "M02*");
    out
}

/// Generates RS-274X Top SMT Solder Paste Stencil layer (.gtp — SMD pads only).
pub fn export_gerber_paste(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "G04 OpenCircuit RS-274X Top Solder Paste (GTP) — {}*", circuit.name);
    let _ = writeln!(out, "%FSLAX34Y34*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%LPD*%");
    let mut apertures: BTreeMap<i32, usize> = BTreeMap::new();
    let mut next_d = 10usize;
    for comp in &circuit.components {
        let (d, tht) = pad_size_for_footprint(comp.footprint);
        if !tht {
            let key = ((d * 0.92).clamp(0.20, 4.5) * 100.0).round() as i32;
            apertures.entry(key).or_insert_with(|| {
                let c = next_d;
                next_d += 1;
                c
            });
        }
    }
    let mut sorted: Vec<(usize, f64)> = apertures.iter().map(|(k, &d)| (d, *k as f64 / 100.0)).collect();
    sorted.sort_by_key(|(d, _)| *d);
    for (c, diam) in sorted {
        let _ = writeln!(out, "%ADD{}C,{:.4}*%", c, diam);
    }
    let mut active_d = 0usize;
    for comp in &circuit.components {
        let (d, tht) = pad_size_for_footprint(comp.footprint);
        if tht {
            continue;
        }
        let key = ((d * 0.92).clamp(0.20, 4.5) * 100.0).round() as i32;
        let code = *apertures.get(&key).unwrap_or(&10);
        if code != active_d {
            let _ = writeln!(out, "D{}*", code);
            active_d = code;
        }
        for pin in &comp.pins {
            let (wx, wy) = component_pin_world_mm(comp, pin);
            let _ = writeln!(out, "X{}Y{}D03*", gerber_coord(wx), gerber_coord(-wy));
        }
    }
    let _ = writeln!(out, "M02*");
    out
}

/// Generates RS-274X Top Silkscreen Legend layer (.gto — board frame & component courtyard outlines).
pub fn export_gerber_silkscreen(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(2048);
    let _ = writeln!(out, "G04 OpenCircuit RS-274X Top Silkscreen (GTO) — {}*", circuit.name);
    let _ = writeln!(out, "%FSLAX34Y34*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%LPD*%");
    let _ = writeln!(out, "%ADD10C,0.1500*%");
    let _ = writeln!(out, "D10*");
    let _ = writeln!(out, "G01*");
    for comp in &circuit.components {
        let (hx, hy) = crate::layout::component_courtyard_half(comp);
        let cx = comp.position_mm.x;
        let cy = comp.position_mm.y;
        let _ = writeln!(out, "G04 Courtyard {} ({})*", comp.id, comp.label);
        let _ = writeln!(out, "X{}Y{}D02*", gerber_coord(cx - hx), gerber_coord(-(cy - hy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx + hx), gerber_coord(-(cy - hy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx + hx), gerber_coord(-(cy + hy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx - hx), gerber_coord(-(cy + hy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx - hx), gerber_coord(-(cy - hy)));
    }
    let _ = writeln!(out, "M02*");
    out
}

/// Generates an RS-274X Gerber Board Outline (.gko) file including custom polygon outlines and internal milling cutouts.
pub fn export_gerber_outline(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(768);
    let hw = circuit.board.width_mm * 0.5;
    let hh = circuit.board.height_mm * 0.5;
    let _ = writeln!(out, "G04 OpenCircuit Board Outline (GKO) — {}*", circuit.name);
    let _ = writeln!(out, "%FSLAX34Y34*%");
    let _ = writeln!(out, "%MOMM*%");
    let _ = writeln!(out, "%LPD*%");
    let _ = writeln!(out, "%ADD10C,0.1500*%");
    let _ = writeln!(out, "D10*");
    let _ = writeln!(out, "G01*");
    if circuit.board.outline.len() >= 3 {
        let _ = writeln!(
            out,
            "G04 Custom Polygon Board Outline ({} vertices)*",
            circuit.board.outline.len()
        );
        let first = circuit.board.outline[0];
        let _ = writeln!(out, "X{}Y{}D02*", gerber_coord(first[0]), gerber_coord(-first[1]));
        for pt in &circuit.board.outline[1..] {
            let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(pt[0]), gerber_coord(-pt[1]));
        }
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(first[0]), gerber_coord(-first[1]));
    } else {
        let _ = writeln!(out, "X{}Y{}D02*", gerber_coord(-hw), gerber_coord(-hh));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(hw), gerber_coord(-hh));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(hw), gerber_coord(hh));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(-hw), gerber_coord(hh));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(-hw), gerber_coord(-hh));
    }
    for cut in &circuit.board.cutouts {
        let cx = cut.center_mm.x;
        let cy = cut.center_mm.y;
        let chx = cut.width_mm * 0.5;
        let chy = cut.height_mm * 0.5;
        let _ = writeln!(
            out,
            "G04 Internal Milling Cutout {} ({}, {:.1}x{:.1}mm)*",
            cut.id, cut.label, cut.width_mm, cut.height_mm
        );
        let _ = writeln!(out, "X{}Y{}D02*", gerber_coord(cx - chx), gerber_coord(-(cy - chy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx + chx), gerber_coord(-(cy - chy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx + chx), gerber_coord(-(cy + chy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx - chx), gerber_coord(-(cy + chy)));
        let _ = writeln!(out, "X{}Y{}D01*", gerber_coord(cx - chx), gerber_coord(-(cy - chy)));
    }
    let _ = writeln!(out, "M02*");
    out
}

/// Generates an Excellon NC Drill (.drl) file for vias, THT pins, and 4 corner mounting holes.
pub fn export_excellon_drill(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(1024);
    let _ = writeln!(out, "; OpenCircuit Excellon NC Drill — {}", circuit.name);
    let _ = writeln!(out, "M48");
    let _ = writeln!(out, "METRIC,TZ");
    let mount_drill_mm = circuit
        .board
        .mounting_holes
        .first()
        .map(|h| h.drill_mm)
        .unwrap_or(2.5);
    let _ = writeln!(out, "T1C0.300"); // Standard 0.30mm plated via drill
    let _ = writeln!(out, "T2C0.900"); // Standard 0.90mm THT component lead drill
    let _ = writeln!(out, "T3C{mount_drill_mm:.3}"); // Mounting holes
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

    // T3: Explicit mounting holes (or 4 default corner holes)
    let _ = writeln!(out, "T3");
    if !circuit.board.mounting_holes.is_empty() {
        for mh in &circuit.board.mounting_holes {
            let _ = writeln!(out, "X{:.3}Y{:.3}", mh.position_mm.x, -mh.position_mm.y);
        }
    } else {
        let mx = circuit.board.width_mm * 0.5 - 4.2;
        let mz = circuit.board.height_mm * 0.5 - 4.2;
        for (sx, sy) in [(-mx, -mz), (mx, -mz), (mx, mz), (-mx, mz)] {
            let _ = writeln!(out, "X{:.3}Y{:.3}", sx, -sy);
        }
    }

    let _ = writeln!(out, "T0");
    let _ = writeln!(out, "M30");
    out
}

/// Generates an SMT Pick-and-Place Centroid file (.cpl.csv) compatible with JLCPCB / Altium assembly.
/// Excludes declared Do-Not-Populate (`metadata.dnp == "true"`) variant components while preserving copper pads.
pub fn export_pick_and_place_csv(circuit: &Circuit) -> String {
    let mut out = String::from("Designator,Val,Package,Mid X(mm),Mid Y(mm),Rotation,Layer\n");
    for comp in &circuit.components {
        if comp.metadata.get("dnp").map(|v| v == "true").unwrap_or(false) {
            continue;
        }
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

/// Generates a production From-To Cable Harness Wirelist CSV (`wirelist.csv`) with ASTM B258 copper resistance & ampacity.
pub fn export_harness_wirelist_csv(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(512);
    let _ = writeln!(
        out,
        "Harness,WireID,FromConnector,FromPin,ToConnector,ToPin,Net,AWG,Color,Length_mm,Resistance_mOhm,Ampacity_A,TwistedPair,Shielded"
    );
    for h in &circuit.harnesses {
        let shielded = if h.shielded {
            h.shield_net.as_deref().unwrap_or("YES")
        } else {
            "NO"
        };
        for w in &h.wires {
            let r_mohm = HarnessSpec::wire_resistance_ohms(w.awg, h.length_mm) * 1000.0;
            let amp = HarnessSpec::wire_ampacity_a(w.awg);
            let tp = w.twisted_pair_group.as_deref().unwrap_or("");
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{},{},{},{:.1},{:.2},{:.2},{},{}",
                h.id,
                w.id,
                w.from_connector,
                w.from_pin,
                w.to_connector,
                w.to_pin,
                w.net,
                w.awg,
                w.color,
                h.length_mm,
                r_mohm,
                amp,
                tp,
                shielded
            );
        }
    }
    out
}

/// Generates an ICT Bed-of-Nails / Flying-Probe Testpoint Fixture CSV (`testpoints.csv`).
pub fn export_testpoints_csv(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(512);
    let _ = writeln!(out, "ID,Net,X_mm,Y_mm,Diameter_mm,Side,Kind,Label");
    for tp in &circuit.board.testpoints {
        let side = match tp.side {
            TestpointSide::Top => "Top",
            TestpointSide::Bottom => "Bottom",
        };
        let kind = match tp.kind {
            TestpointKind::IctNail => "ict_nail",
            TestpointKind::DsoProbe => "dso_probe",
            TestpointKind::PogoPin => "pogo_pin",
            TestpointKind::GndClip => "gnd_clip",
        };
        let _ = writeln!(
            out,
            "{},{},{:.3},{:.3},{:.2},{},{},\"{}\"",
            tp.id,
            tp.net,
            tp.position_mm.x,
            -tp.position_mm.y,
            tp.diameter_mm,
            side,
            kind,
            tp.label.replace('"', "'")
        );
    }
    out
}

/// Builds the complete 9-file manufacturing CAM package (Full Gerbers + Mask + Silk + Paste + Drill + CPL + optional ICT Testpoints CSV).
pub fn generate_cam_package(circuit: &Circuit) -> CamPackage {
    generate_cam_package_resolved(circuit, &resolve_pours(circuit))
}

/// The CAM package plus, for a board whose copper must not be ordered, a plain-text warning file saying why.
pub(crate) fn generate_cam_package_for_release(circuit: &Circuit) -> CamPackage {
    let copper = resolve_pours(circuit);
    let mut pkg = generate_cam_package_resolved(circuit, &copper);
    let audit = audit_resolved_copper(circuit, &copper);
    if audit.blocks_fabrication() {
        let mut text = format!(
            "DO NOT FABRICATE: {}\n\nThe copper in these files is not safe to order: {}.\n\n",
            circuit.name,
            audit.summary()
        );
        for f in &audit.findings {
            let _ = writeln!(text, "- {}", f.detail);
        }
        pkg.files.push(CamFile {
            filename: format!("{}.DO_NOT_FABRICATE.txt", circuit.id.replace(' ', "_")),
            format: "Text".into(),
            layer_role: "Copper Check".into(),
            line_count: text.lines().count(),
            content: text,
        });
    }
    pkg
}

fn generate_cam_package_resolved(circuit: &Circuit, copper: &ResolvedCopper) -> CamPackage {
    let gtl = export_gerber_copper_resolved(circuit, CopperLayer::Top, copper);
    let gbl = export_gerber_copper_resolved(circuit, CopperLayer::Bottom, copper);
    let gts = export_gerber_soldermask(circuit, CopperLayer::Top);
    let gbs = export_gerber_soldermask(circuit, CopperLayer::Bottom);
    let gto = export_gerber_silkscreen(circuit);
    let gtp = export_gerber_paste(circuit);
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

    let mut files = vec![
        make_file("gtl", "RS-274X", "Top Copper", gtl),
    ];
    let has_inner = circuit.board.layer_count >= 4
        || circuit
            .traces
            .iter()
            .any(|t| matches!(t.layer, CopperLayer::Inner1 | CopperLayer::Inner2))
        || !copper.pours.iter().all(|p| matches!(p.layer, CopperLayer::Top | CopperLayer::Bottom));
    if has_inner {
        let g1l = export_gerber_copper_resolved(circuit, CopperLayer::Inner1, copper);
        let g2l = export_gerber_copper_resolved(circuit, CopperLayer::Inner2, copper);
        files.push(make_file("g1l", "RS-274X", "Inner 1 Copper", g1l));
        files.push(make_file("g2l", "RS-274X", "Inner 2 Copper", g2l));
    }
    files.extend([
        make_file("gbl", "RS-274X", "Bottom Copper", gbl),
        make_file("gts", "RS-274X", "Top Solder Mask", gts),
        make_file("gbs", "RS-274X", "Bottom Solder Mask", gbs),
        make_file("gto", "RS-274X", "Top Silkscreen", gto),
        make_file("gtp", "RS-274X", "Top Solder Paste", gtp),
        make_file("gko", "RS-274X", "Board Outline", gko),
        make_file("drl", "Excellon NC", "Plated Drill Holes", drl),
        make_file("cpl.csv", "SMT Centroid CSV", "Pick & Place Assembly", cpl),
    ]);
    if !circuit.board.testpoints.is_empty() {
        let tp_csv = export_testpoints_csv(circuit);
        files.push(make_file("testpoints.csv", "ICT Fixture CSV", "DFT Testpoints", tp_csv));
    }
    if !circuit.harnesses.is_empty() {
        let wl_csv = export_harness_wirelist_csv(circuit);
        files.push(make_file("wirelist.csv", "Harness Wirelist CSV", "Cable Harness Interconnects", wl_csv));
    }

    CamPackage {
        circuit_id: circuit.id.clone(),
        board_width_mm: circuit.board.width_mm,
        board_height_mm: circuit.board.height_mm,
        layer_count: circuit.board.layer_count,
        total_pads,
        total_vias: circuit.vias.len(),
        total_drill_hits,
        files,
    }
}

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut b = 0;
        while b < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
            b += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

#[inline]
fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = CRC32_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// Pure-Rust zero-dependency PKZIP (Store mode) archive builder over deterministic `(path, bytes)` entries.
pub fn build_zip_from_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let est_bytes: usize = entries.iter().map(|(n, d)| n.len() * 2 + d.len() + 96).sum();
    let mut out = Vec::with_capacity(est_bytes.max(1024));
    let mut central: Vec<u8> = Vec::with_capacity(entries.len() * 96 + 64);
    let mut count = 0u16;

    for &(path, data) in entries {
        let name = path.as_bytes();
        let crc = crc32_ieee(data);
        let offset = out.len() as u32;

        // Local file header (PK\x03\x04)
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method: STORE
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name);
        out.extend_from_slice(data);

        // Central directory header (PK\x01\x02)
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // STORE
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
        count = count.saturating_add(1);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of central directory record (PK\x05\x06)
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// Pure-Rust zero-dependency PKZIP (Store mode) archive builder bundling all manufacturing CAM files
/// ready for direct upload to JLCPCB / PCBWay / OSH Park.
///
/// When the copper audit finds the board unsafe to order, the archive also carries `*.DO_NOT_FABRICATE.txt`.
pub fn build_fab_zip_bytes(circuit: &Circuit) -> Vec<u8> {
    let pkg = generate_cam_package_for_release(circuit);
    let entries: Vec<(&str, &[u8])> = pkg
        .files
        .iter()
        .map(|f| (f.filename.as_str(), f.content.as_bytes()))
        .collect();
    build_zip_from_entries(&entries)
}

/// Exports the assembled 3D PCB board + component mechanical envelopes in Wavefront `.obj` format (mm)
/// for direct import into Blender, Fusion 360, Onshape, or SolidWorks enclosure checks.
pub fn export_board_obj(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(4096);
    let _ = writeln!(out, "# OpenCircuit 3D Mechanical Assembly Export (units: millimeters)");
    let _ = writeln!(out, "# Board: {} ({:.1}x{:.1}x{:.2} mm)", circuit.name, circuit.board.width_mm, circuit.board.height_mm, circuit.board.thickness_mm);

    let mut v_off = 1usize;
    let mut emit_box = |name: &str, cx: f64, cy: f64, cz: f64, hx: f64, hy: f64, hz: f64, rot_deg: f64| {
        let _ = writeln!(out, "o {}", name);
        let (s, c) = (-rot_deg.to_radians()).sin_cos();
        let corners = [
            (-hx, -hy, -hz), (hx, -hy, -hz), (hx, hy, -hz), (-hx, hy, -hz),
            (-hx, -hy,  hz), (hx, -hy,  hz), (hx, hy,  hz), (-hx, hy,  hz),
        ];
        for (lx, ly, lz) in corners {
            let wx = cx + lx * c - lz * s;
            let wz = cz + lx * s + lz * c;
            let _ = writeln!(out, "v {:.4} {:.4} {:.4}", wx, cy + ly, wz);
        }
        let faces = [
            (0, 1, 2, 3), (4, 7, 6, 5), (0, 4, 5, 1),
            (2, 6, 7, 3), (0, 3, 7, 4), (1, 5, 6, 2),
        ];
        for (a, b, c_i, d) in faces {
            let _ = writeln!(out, "f {} {} {} {}", v_off + a, v_off + b, v_off + c_i, v_off + d);
        }
        v_off += 8;
    };

    let bt = circuit.board.thickness_mm;
    emit_box(
        "PCB_SUBSTRATE",
        0.0,
        0.0,
        0.0,
        circuit.board.width_mm * 0.5,
        bt * 0.5,
        circuit.board.height_mm * 0.5,
        0.0,
    );

    for comp in &circuit.components {
        let (hx, hz) = crate::layout::component_courtyard_half(comp);
        let h_mm = match comp.footprint {
            PackageFootprint::To220 => 14.5,
            PackageFootprint::ElectrolyticRadial => 11.0,
            PackageFootprint::Led5mm => 9.0,
            PackageFootprint::Terminal2P => 8.5,
            PackageFootprint::InductorShielded => 6.0,
            PackageFootprint::AxialTht => 4.2,
            PackageFootprint::Soic8 | PackageFootprint::Dip8 | PackageFootprint::Qfp32 => 3.2,
            _ => 1.8,
        };
        let label = format!("{}_{:?}", comp.id, comp.footprint);
        emit_box(
            &label,
            comp.position_mm.x,
            bt * 0.5 + h_mm * 0.5,
            comp.position_mm.y,
            (hx * 0.78).max(1.0),
            h_mm * 0.5,
            (hz * 0.78).max(1.0),
            comp.rotation_deg,
        );
    }

    out
}

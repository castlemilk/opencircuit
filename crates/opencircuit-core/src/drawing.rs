//! Pure-Rust deterministic ISO-7200 Production Assembly & Fabrication Drawing SVG Print Pack.
//! Generates a crisp, print-ready Altium Draftsman-style vector sheet complete with:
//! - ISO zone frame (A-D / 1-6) & scale bar
//! - Dimensioned board outline, cutouts, keepouts, copper zones, multi-layer traces & vias
//! - Rotated component courtyards, Pin-1 orientation dots, DNP hatching, ENIG testpoints, connectors & mounting holes
//! - Compact BOM table, layer legend, and RFC-8785 cryptographic provenance title block.

use crate::canonical::build_canonical_snapshot;
use crate::export::generate_bom;
use crate::layout::component_courtyard_half;
use crate::model::*;
use std::fmt::Write;

fn svg_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn layer_stroke_color(layer: CopperLayer) -> &'static str {
    match layer {
        CopperLayer::Top => "#dc2626",
        CopperLayer::Inner1 => "#d97706",
        CopperLayer::Inner2 => "#7c3aed",
        CopperLayer::Bottom => "#2563eb",
    }
}

fn is_dnp(comp: &Component) -> bool {
    comp.metadata
        .get("dnp")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

/// Exports a deterministic, print-ready ISO-7200 vector Assembly & Fabrication Drawing (`.svg`)
/// for any OpenCircuit PCB.
pub fn export_assembly_drawing_svg(circuit: &Circuit) -> String {
    let snap = build_canonical_snapshot(circuit);
    export_assembly_drawing_svg_with_snapshot(circuit, &snap)
}

pub(crate) fn export_assembly_drawing_svg_with_snapshot(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    let sheet_w = 1188.0_f64;
    let sheet_h = 840.0_f64;
    let margin = 24.0_f64;
    let panel_w = 304.0_f64;

    // Drawing viewport box on the left side of the ISO sheet
    let vp_x = margin + 36.0;
    let vp_y = margin + 44.0;
    let vp_w = sheet_w - margin * 2.0 - panel_w - 52.0;
    let vp_h = sheet_h - margin * 2.0 - 76.0;

    let bw = circuit.board.width_mm.max(10.0);
    let bh = circuit.board.height_mm.max(10.0);
    let scale = (vp_w / (bw * 1.18)).min(vp_h / (bh * 1.18)).clamp(1.2, 16.0);

    let cx_px = vp_x + vp_w * 0.5;
    let cy_px = vp_y + vp_h * 0.5;
    let tx = |x_mm: f64| cx_px + x_mm * scale;
    let ty = |y_mm: f64| cy_px + y_mm * scale;

    let bom = generate_bom(circuit);
    let src_hash_short = &snap.source_sha256[..16.min(snap.source_sha256.len())];
    let sim_hash_short = &snap.sim_semantic_sha256[..16.min(snap.sim_semantic_sha256.len())];

    let mut svg = String::with_capacity(24 * 1024);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {sheet_w:.0} {sheet_h:.0}" width="{sheet_w:.0}" height="{sheet_h:.0}" font-family="'JetBrains Mono', 'SF Mono', ui-monospace, Menlo, monospace">"#
    );

    // Defs: cross-hatch pattern for cutouts & keepouts
    svg.push_str(
        r##"  <defs>
    <pattern id="oc-hatch-red" width="6" height="6" patternTransform="rotate(45)" patternUnits="userSpaceOnUse">
      <line x1="0" y1="0" x2="0" y2="6" stroke="#ef4444" stroke-width="1" stroke-opacity="0.45"/>
    </pattern>
    <pattern id="oc-hatch-cut" width="6" height="6" patternTransform="rotate(-45)" patternUnits="userSpaceOnUse">
      <line x1="0" y1="0" x2="0" y2="6" stroke="#475569" stroke-width="1" stroke-opacity="0.55"/>
    </pattern>
    <marker id="oc-arrow" viewBox="0 0 8 8" refX="4" refY="4" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
      <path d="M 0 1 L 8 4 L 0 7 z" fill="#334155"/>
    </marker>
  </defs>
"##,
    );

    // Sheet background + ISO outer & inner frame
    let _ = writeln!(
        svg,
        r##"  <rect x="0" y="0" width="{sheet_w:.0}" height="{sheet_h:.0}" fill="#f8fafc"/>
  <rect x="{m:.0}" y="{m:.0}" width="{iw:.0}" height="{ih:.0}" fill="#ffffff" stroke="#0f172a" stroke-width="2"/>
  <rect x="{m2:.0}" y="{m2:.0}" width="{iw2:.0}" height="{ih2:.0}" fill="none" stroke="#334155" stroke-width="0.8"/>"##,
        m = margin,
        iw = sheet_w - margin * 2.0,
        ih = sheet_h - margin * 2.0,
        m2 = margin + 12.0,
        iw2 = sheet_w - (margin + 12.0) * 2.0,
        ih2 = sheet_h - (margin + 12.0) * 2.0,
    );

    // ISO Zone indices (1..6 horizontal, A..D vertical)
    for col in 0..6 {
        let zx = margin + 12.0 + (sheet_w - (margin + 12.0) * 2.0) * (col as f64 + 0.5) / 6.0;
        let _ = writeln!(
            svg,
            r##"  <text x="{zx:.1}" y="{yt:.1}" text-anchor="middle" font-size="8" fill="#475569">{num}</text>
  <text x="{zx:.1}" y="{yb:.1}" text-anchor="middle" font-size="8" fill="#475569">{num}</text>"##,
            yt = margin + 9.0,
            yb = sheet_h - margin - 3.0,
            num = col + 1
        );
    }
    let rows = ["A", "B", "C", "D"];
    for (r, label) in rows.iter().enumerate() {
        let zy = margin + 12.0 + (sheet_h - (margin + 12.0) * 2.0) * (r as f64 + 0.5) / 4.0;
        let _ = writeln!(
            svg,
            r##"  <text x="{xl:.1}" y="{zy:.1}" text-anchor="middle" dominant-baseline="middle" font-size="8" fill="#475569">{label}</text>
  <text x="{xr:.1}" y="{zy:.1}" text-anchor="middle" dominant-baseline="middle" font-size="8" fill="#475569">{label}</text>"##,
            xl = margin + 6.0,
            xr = sheet_w - margin - 6.0,
        );
    }

    // Divider separating PCB view from right Engineering Panel
    let panel_x = sheet_w - margin - 12.0 - panel_w;
    let _ = writeln!(
        svg,
        r##"  <line x1="{panel_x:.1}" y1="{y1:.1}" x2="{panel_x:.1}" y2="{y2:.1}" stroke="#0f172a" stroke-width="1.4"/>"##,
        y1 = margin + 12.0,
        y2 = sheet_h - margin - 12.0
    );

    // Subtle 10mm reference grid inside drawing viewport
    svg.push_str("  <g id=\"grid\" stroke=\"#e2e8f0\" stroke-width=\"0.6\">\n");
    let step_mm = 10.0;
    let gx_min = (-bw * 0.5 / step_mm).floor() as i32 - 1;
    let gx_max = (bw * 0.5 / step_mm).ceil() as i32 + 1;
    let gy_min = (-bh * 0.5 / step_mm).floor() as i32 - 1;
    let gy_max = (bh * 0.5 / step_mm).ceil() as i32 + 1;
    for gx in gx_min..=gx_max {
        let px = tx(gx as f64 * step_mm);
        if px > vp_x && px < panel_x - 10.0 {
            let _ = writeln!(
                svg,
                r#"    <line x1="{px:.1}" y1="{y1:.1}" x2="{px:.1}" y2="{y2:.1}"/>"#,
                y1 = vp_y,
                y2 = vp_y + vp_h
            );
        }
    }
    for gy in gy_min..=gy_max {
        let py = ty(gy as f64 * step_mm);
        if py > vp_y && py < vp_y + vp_h {
            let _ = writeln!(
                svg,
                r#"    <line x1="{x1:.1}" y1="{py:.1}" x2="{x2:.1}" y2="{py:.1}"/>"#,
                x1 = vp_x,
                x2 = panel_x - 12.0
            );
        }
    }
    svg.push_str("  </g>\n");

    // Board Outline (custom polygon if >= 3 vertices, else rectangle)
    let bx0 = tx(-bw * 0.5);
    let by0 = ty(-bh * 0.5);
    let bw_px = bw * scale;
    let bh_px = bh * scale;
    svg.push_str("  <g id=\"board-outline\">\n");
    if circuit.board.outline.len() >= 3 {
        let pts: Vec<String> = circuit
            .board
            .outline
            .iter()
            .map(|p| format!("{:.2},{:.2}", tx(p[0]), ty(p[1])))
            .collect();
        let _ = writeln!(
            svg,
            r##"    <polygon points="{}" fill="#f1f5f9" stroke="#0f172a" stroke-width="2.0"/>"##,
            pts.join(" ")
        );
    } else {
        let _ = writeln!(
            svg,
            r##"    <rect x="{bx0:.2}" y="{by0:.2}" width="{bw_px:.2}" height="{bh_px:.2}" rx="3" fill="#f1f5f9" stroke="#0f172a" stroke-width="2.0"/>"##
        );
    }
    svg.push_str("  </g>\n");

    // Dimension Callouts (Top width + Left height)
    let dim_top_y = by0 - 18.0;
    let dim_left_x = bx0 - 18.0;
    let _ = writeln!(
        svg,
        r##"  <g id="dimensions" stroke="#334155" stroke-width="0.9" fill="#0f172a" font-size="10">
    <line x1="{bx0:.1}" y1="{by0:.1}" x2="{bx0:.1}" y2="{ext_t:.1}" stroke-dasharray="2,2"/>
    <line x1="{bx1:.1}" y1="{by0:.1}" x2="{bx1:.1}" y2="{ext_t:.1}" stroke-dasharray="2,2"/>
    <line x1="{bx0:.1}" y1="{dim_top_y:.1}" x2="{bx1:.1}" y2="{dim_top_y:.1}" marker-start="url(#oc-arrow)" marker-end="url(#oc-arrow)"/>
    <rect x="{mid_x_bg:.1}" y="{mid_y_bg:.1}" width="64" height="14" fill="#ffffff" stroke="none"/>
    <text x="{cx_px:.1}" y="{dim_top_lbl:.1}" text-anchor="middle" stroke="none" font-weight="600">{bw:.1} mm</text>
    <line x1="{bx0:.1}" y1="{by0:.1}" x2="{ext_l:.1}" y2="{by0:.1}" stroke-dasharray="2,2"/>
    <line x1="{bx0:.1}" y1="{by1:.1}" x2="{ext_l:.1}" y2="{by1:.1}" stroke-dasharray="2,2"/>
    <line x1="{dim_left_x:.1}" y1="{by0:.1}" x2="{dim_left_x:.1}" y2="{by1:.1}" marker-start="url(#oc-arrow)" marker-end="url(#oc-arrow)"/>
    <text x="{dim_left_lbl:.1}" y="{cy_px:.1}" text-anchor="middle" stroke="none" font-weight="600" transform="rotate(-90 {dim_left_lbl:.1} {cy_px:.1})">{bh:.1} mm</text>
  </g>"##,
        bx1 = bx0 + bw_px,
        by1 = by0 + bh_px,
        ext_t = dim_top_y - 5.0,
        ext_l = dim_left_x - 5.0,
        mid_x_bg = cx_px - 32.0,
        mid_y_bg = dim_top_y - 8.0,
        dim_top_lbl = dim_top_y + 3.0,
        dim_left_lbl = dim_left_x - 6.0,
    );

    // Copper Pour Zones
    if !circuit.board.zones.is_empty() {
        svg.push_str("  <g id=\"copper-zones\">\n");
        for z in &circuit.board.zones {
            if z.outline.len() < 3 {
                continue;
            }
            let pts: Vec<String> = z
                .outline
                .iter()
                .map(|p| format!("{:.2},{:.2}", tx(p[0]), ty(p[1])))
                .collect();
            let col = layer_stroke_color(z.layer);
            let _ = writeln!(
                svg,
                r#"    <polygon points="{}" fill="{col}" fill-opacity="0.08" stroke="{col}" stroke-opacity="0.45" stroke-width="0.9" stroke-dasharray="4,2"/>"#,
                pts.join(" ")
            );
        }
        svg.push_str("  </g>\n");
    }

    // Internal Board Cutouts
    if !circuit.board.cutouts.is_empty() {
        svg.push_str("  <g id=\"cutouts\">\n");
        for cut in &circuit.board.cutouts {
            let x = tx(cut.center_mm.x - cut.width_mm * 0.5);
            let y = ty(cut.center_mm.y - cut.height_mm * 0.5);
            let w = cut.width_mm * scale;
            let h = cut.height_mm * scale;
            let _ = writeln!(
                svg,
                r##"    <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="url(#oc-hatch-cut)" stroke="#334155" stroke-width="1.3"/>"##
            );
        }
        svg.push_str("  </g>\n");
    }

    // Keepout Zones
    if !circuit.board.keepouts.is_empty() {
        svg.push_str("  <g id=\"keepouts\">\n");
        for ko in &circuit.board.keepouts {
            let x = tx(ko.center_mm.x - ko.width_mm * 0.5);
            let y = ty(ko.center_mm.y - ko.height_mm * 0.5);
            let w = ko.width_mm * scale;
            let h = ko.height_mm * scale;
            let _ = writeln!(
                svg,
                r##"    <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="url(#oc-hatch-red)" stroke="#dc2626" stroke-width="1.1" stroke-dasharray="4,2"/>
    <text x="{lx:.1}" y="{ly:.1}" font-size="7.5" fill="#b91c1c" font-weight="600">{lbl}</text>"##,
                lx = x + 3.0,
                ly = y + 9.0,
                lbl = svg_escape(&ko.id)
            );
        }
        svg.push_str("  </g>\n");
    }

    // Copper Traces (Bottom -> Inner2 -> Inner1 -> Top painter order)
    svg.push_str("  <g id=\"copper-traces\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    let layer_order = [
        CopperLayer::Bottom,
        CopperLayer::Inner2,
        CopperLayer::Inner1,
        CopperLayer::Top,
    ];
    for layer in layer_order {
        let col = layer_stroke_color(layer);
        for tr in circuit.traces.iter().filter(|t| t.layer == layer) {
            if tr.points_mm.len() < 2 {
                continue;
            }
            let pts: Vec<String> = tr
                .points_mm
                .iter()
                .map(|p| format!("{:.2},{:.2}", tx(p.x), ty(p.y)))
                .collect();
            let sw = (tr.width_mm * scale).clamp(0.8, 6.0);
            let _ = writeln!(
                svg,
                r#"    <polyline points="{}" stroke="{col}" stroke-width="{sw:.2}" stroke-opacity="0.72"/>"#,
                pts.join(" ")
            );
        }
    }
    svg.push_str("  </g>\n");

    // Vias
    if !circuit.vias.is_empty() {
        svg.push_str("  <g id=\"vias\">\n");
        for via in &circuit.vias {
            let vx = tx(via.position_mm.x);
            let vy = ty(via.position_mm.y);
            let ro = (via.outer_diameter_mm * 0.5 * scale).clamp(1.6, 5.0);
            let ri = (via.drill_diameter_mm * 0.5 * scale).clamp(0.7, ro * 0.65);
            let _ = writeln!(
                svg,
                r##"    <circle cx="{vx:.2}" cy="{vy:.2}" r="{ro:.2}" fill="#0f766e" stroke="#0f172a" stroke-width="0.5"/>
    <circle cx="{vx:.2}" cy="{vy:.2}" r="{ri:.2}" fill="#ffffff"/>"##
            );
        }
        svg.push_str("  </g>\n");
    }

    // Mounting Holes
    if !circuit.board.mounting_holes.is_empty() {
        svg.push_str("  <g id=\"mounting-holes\">\n");
        for mh in &circuit.board.mounting_holes {
            let mx = tx(mh.position_mm.x);
            let my = ty(mh.position_mm.y);
            let r_pad = (mh.pad_mm * 0.5 * scale).max(4.0);
            let r_drill = (mh.drill_mm * 0.5 * scale).max(2.2);
            let pad_fill = if mh.plated { "#eab308" } else { "#cbd5e1" };
            let _ = writeln!(
                svg,
                r##"    <circle cx="{mx:.2}" cy="{my:.2}" r="{r_pad:.2}" fill="{pad_fill}" fill-opacity="0.4" stroke="#475569" stroke-width="0.9"/>
    <circle cx="{mx:.2}" cy="{my:.2}" r="{r_drill:.2}" fill="#ffffff" stroke="#0f172a" stroke-width="1.1"/>
    <line x1="{x1:.2}" y1="{my:.2}" x2="{x2:.2}" y2="{my:.2}" stroke="#475569" stroke-width="0.6"/>
    <line x1="{mx:.2}" y1="{y1:.2}" x2="{mx:.2}" y2="{y2:.2}" stroke="#475569" stroke-width="0.6"/>
    <text x="{txl:.1}" y="{tyl:.1}" font-size="7" fill="#334155">{id} Ø{d:.1}</text>"##,
                x1 = mx - r_pad - 2.0,
                x2 = mx + r_pad + 2.0,
                y1 = my - r_pad - 2.0,
                y2 = my + r_pad + 2.0,
                txl = mx + r_pad + 2.5,
                tyl = my + 2.5,
                id = svg_escape(&mh.id),
                d = mh.drill_mm,
            );
        }
        svg.push_str("  </g>\n");
    }

    // Components (Courtyard, Pins, Pin-1 Dot, RefDes, Value, DNP mark)
    svg.push_str("  <g id=\"components\">\n");
    for comp in &circuit.components {
        let px = tx(comp.position_mm.x);
        let py = ty(comp.position_mm.y);
        let (hx_mm, hy_mm) = component_courtyard_half(comp);
        let hw = (hx_mm * scale).max(5.5);
        let hh = (hy_mm * scale).max(4.0);
        let dnp = is_dnp(comp);
        let fill = if dnp { "#fef2f2" } else { "#ffffff" };
        let stroke = if dnp { "#dc2626" } else { "#0f172a" };
        let dash = if dnp { r#" stroke-dasharray="3,2""# } else { "" };

        // Pads in world space
        for pin in &comp.pins {
            let wp = pin
                .local_position_mm
                .rotate_deg(comp.rotation_deg)
                .add(comp.position_mm);
            let ppx = tx(wp.x);
            let ppy = ty(wp.y);
            let _ = writeln!(
                svg,
                r##"    <circle cx="{ppx:.2}" cy="{ppy:.2}" r="2.2" fill="#d97706" stroke="#78350f" stroke-width="0.5"/>"##
            );
        }

        let _ = writeln!(
            svg,
            r##"    <g transform="translate({px:.2},{py:.2}) rotate({rot:.1})">
      <rect x="{nx:.2}" y="{ny:.2}" width="{w:.2}" height="{h:.2}" rx="1.5" fill="{fill}" fill-opacity="0.92" stroke="{stroke}" stroke-width="1.2"{dash}/>
      <circle cx="{p1x:.2}" cy="{p1y:.2}" r="1.4" fill="#0f172a"/>"##,
            rot = comp.rotation_deg,
            nx = -hw,
            ny = -hh,
            w = hw * 2.0,
            h = hh * 2.0,
            p1x = -hw + 3.0,
            p1y = -hh + 3.0,
        );
        if dnp {
            let _ = writeln!(
                svg,
                r##"      <line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}" stroke="#dc2626" stroke-width="0.9"/>
      <line x1="{x1:.2}" y1="{y2:.2}" x2="{x2:.2}" y2="{y1:.2}" stroke="#dc2626" stroke-width="0.9"/>"##,
                x1 = -hw,
                y1 = -hh,
                x2 = hw,
                y2 = hh,
            );
        }
        svg.push_str("    </g>\n");

        let ref_text = if dnp {
            format!("{} [DNP]", comp.id)
        } else {
            comp.id.clone()
        };
        let _ = writeln!(
            svg,
            r##"    <text x="{px:.1}" y="{ry:.1}" text-anchor="middle" font-size="8.2" font-weight="700" fill="{stroke}">{ref_lbl}</text>
    <text x="{px:.1}" y="{vy:.1}" text-anchor="middle" font-size="6.8" fill="#475569">{val_lbl}</text>"##,
            ry = py + 2.5,
            vy = py + hh + 8.5,
            ref_lbl = svg_escape(&ref_text),
            val_lbl = svg_escape(&comp.label),
        );
    }
    svg.push_str("  </g>\n");

    // Shrouded Connectors
    if !circuit.connectors.is_empty() {
        svg.push_str("  <g id=\"connectors\">\n");
        for conn in &circuit.connectors {
            let cx = tx(conn.position_mm.x);
            let cy = ty(conn.position_mm.y);
            let n = conn.pins.len().max(2) as f64;
            let pitch_px = (conn.family.pitch_mm() * scale).max(4.0);
            // The pins run along Y at rotation 0, as in the copper, drill and 3D exports.
            let h = n * pitch_px + 6.0;
            let w = (4.8 * scale).clamp(11.0, 26.0);
            let _ = writeln!(
                svg,
                r##"    <g transform="translate({cx:.2},{cy:.2}) rotate({rot:.1})">
      <rect x="{nx:.2}" y="{ny:.2}" width="{w:.2}" height="{h:.2}" rx="2" fill="#e0f2fe" stroke="#0369a1" stroke-width="1.5"/>"##,
                rot = conn.rotation_deg,
                nx = -w * 0.5,
                ny = -h * 0.5,
            );
            for (i, _pin) in conn.pins.iter().enumerate() {
                let py_local = -((conn.pins.len() as f64 - 1.0) * 0.5) * pitch_px + i as f64 * pitch_px;
                let _ = writeln!(
                    svg,
                    r##"      <circle cx="0" cy="{py_local:.2}" r="1.9" fill="#0284c7" stroke="#0c4a6e" stroke-width="0.5"/>"##
                );
            }
            svg.push_str("    </g>\n");
            let _ = writeln!(
                svg,
                r##"    <text x="{cx:.1}" y="{ly:.1}" text-anchor="middle" font-size="8" font-weight="700" fill="#0369a1">{id} ({cnt}P)</text>"##,
                ly = cy - h * 0.5 - 4.0,
                id = svg_escape(&conn.id),
                cnt = conn.pins.len()
            );
        }
        svg.push_str("  </g>\n");
    }

    // DFT Testpoints (ENIG Gold Pads)
    if !circuit.board.testpoints.is_empty() {
        svg.push_str("  <g id=\"testpoints\">\n");
        for tp in &circuit.board.testpoints {
            let px = tx(tp.position_mm.x);
            let py = ty(tp.position_mm.y);
            let r = (tp.diameter_mm * 0.5 * scale).clamp(2.8, 7.0);
            let _ = writeln!(
                svg,
                r##"    <circle cx="{px:.2}" cy="{py:.2}" r="{r:.2}" fill="#fef08a" stroke="#a16207" stroke-width="1.1"/>
    <circle cx="{px:.2}" cy="{py:.2}" r="{ri:.2}" fill="#ca8a04"/>
    <text x="{lx:.1}" y="{ly:.1}" font-size="7" font-weight="600" fill="#854d0e">{id}</text>"##,
                ri = r * 0.42,
                lx = px + r + 2.5,
                ly = py + 2.5,
                id = svg_escape(&tp.id),
            );
        }
        svg.push_str("  </g>\n");
    }

    // Viewport Scale & View Note at bottom-left of PCB pane
    let _ = writeln!(
        svg,
        r##"  <text x="{vx:.1}" y="{vy:.1}" font-size="9" fill="#475569">TOP ASSEMBLY VIEW · SCALE {sc:.2} px/mm · ORIGIN (0,0) AT BOARD CENTER · UNITS: MILLIMETERS</text>"##,
        vx = vp_x,
        vy = sheet_h - margin - 20.0,
        sc = scale
    );

    // ===== RIGHT ENGINEERING PANEL: LEGEND + COMPACT BOM + ISO TITLE BLOCK =====
    let px_in = panel_x + 12.0;
    let mut py_cur = margin + 28.0;

    // 1. Layer & Symbol Legend
    let _ = writeln!(
        svg,
        r##"  <g id="legend">
    <text x="{px_in:.1}" y="{py_cur:.1}" font-size="9.5" font-weight="700" fill="#0f172a">LAYER &amp; SYMBOL LEGEND</text>"##
    );
    py_cur += 14.0;
    let legend_items = [
        ("#dc2626", "Top Copper (L1)"),
        ("#d97706", "Inner1 Plane / Sig"),
        ("#7c3aed", "Inner2 Plane / Sig"),
        ("#2563eb", "Bottom Copper (L4)"),
        ("#0369a1", "Board Connector"),
        ("#ca8a04", "ENIG DFT Testpoint"),
    ];
    for (idx, (col, lbl)) in legend_items.iter().enumerate() {
        let col_x = px_in + (idx % 2) as f64 * 140.0;
        let row_y = py_cur + (idx / 2) as f64 * 15.0;
        let _ = writeln!(
            svg,
            r##"    <rect x="{col_x:.1}" y="{ry:.1}" width="10" height="6" rx="1" fill="{col}"/>
    <text x="{txl:.1}" y="{tyl:.1}" font-size="7.8" fill="#334155">{lbl}</text>"##,
            ry = row_y - 5.0,
            txl = col_x + 14.0,
            tyl = row_y + 1.0,
        );
    }
    svg.push_str("  </g>\n");
    py_cur += 54.0;

    // Divider
    let _ = writeln!(
        svg,
        r##"  <line x1="{panel_x:.1}" y1="{py_cur:.1}" x2="{x2:.1}" y2="{py_cur:.1}" stroke="#cbd5e1" stroke-width="1"/>"##,
        x2 = sheet_w - margin - 12.0
    );
    py_cur += 16.0;

    // 2. Compact Bill of Materials Table (top 14 grouped lines)
    let _ = writeln!(
        svg,
        r##"  <g id="bom-table">
    <text x="{px_in:.1}" y="{py_cur:.1}" font-size="9.5" font-weight="700" fill="#0f172a">ASSEMBLY BOM ({fitted} FITTED / {lines} LINES)</text>"##,
        fitted = bom.total_components,
        lines = bom.lines.len()
    );
    py_cur += 14.0;
    let _ = writeln!(
        svg,
        r##"    <rect x="{px_in:.1}" y="{ry:.1}" width="280" height="14" fill="#e2e8f0"/>
    <text x="{c1:.1}" y="{ty:.1}" font-size="7.5" font-weight="700" fill="#0f172a">QTY</text>
    <text x="{c2:.1}" y="{ty:.1}" font-size="7.5" font-weight="700" fill="#0f172a">REFDES</text>
    <text x="{c3:.1}" y="{ty:.1}" font-size="7.5" font-weight="700" fill="#0f172a">VALUE / MPN</text>
    <text x="{c4:.1}" y="{ty:.1}" font-size="7.5" font-weight="700" fill="#0f172a">PKG</text>"##,
        ry = py_cur - 10.0,
        ty = py_cur,
        c1 = px_in + 4.0,
        c2 = px_in + 30.0,
        c3 = px_in + 106.0,
        c4 = px_in + 224.0,
    );
    py_cur += 15.0;
    for (i, line) in bom.lines.iter().take(18).enumerate() {
        let refs = line.designators.join(",");
        let refs_trunc: String = refs.chars().take(12).collect();
        let val_trunc: String = line.value.chars().take(18).collect();
        let pkg_trunc: String = line.footprint.chars().take(10).collect();
        if i % 2 == 1 {
            let _ = writeln!(
                svg,
                r##"    <rect x="{px_in:.1}" y="{ry:.1}" width="280" height="13.5" fill="#f8fafc"/>"##,
                ry = py_cur - 9.5
            );
        }
        let _ = writeln!(
            svg,
            r##"    <text x="{c1:.1}" y="{py_cur:.1}" font-size="7.3" fill="#0f172a">{qty}</text>
    <text x="{c2:.1}" y="{py_cur:.1}" font-size="7.3" fill="#1e293b">{refs}</text>
    <text x="{c3:.1}" y="{py_cur:.1}" font-size="7.3" fill="#334155">{val}</text>
    <text x="{c4:.1}" y="{py_cur:.1}" font-size="7.0" fill="#64748b">{pkg}</text>"##,
            c1 = px_in + 4.0,
            c2 = px_in + 30.0,
            c3 = px_in + 106.0,
            c4 = px_in + 224.0,
            qty = line.quantity,
            refs = svg_escape(&refs_trunc),
            val = svg_escape(&val_trunc),
            pkg = svg_escape(&pkg_trunc),
        );
        py_cur += 14.0;
    }
    if bom.lines.len() > 18 {
        let _ = writeln!(
            svg,
            r##"    <text x="{px_in:.1}" y="{py_cur:.1}" font-size="7.2" fill="#64748b">… +{} more BOM lines (see bom.csv)</text>"##,
            bom.lines.len() - 18
        );
    }
    svg.push_str("  </g>\n");

    // 3. ISO-7200 Title Block pinned at bottom-right
    let tb_h = 204.0;
    let tb_y = sheet_h - margin - 12.0 - tb_h;
    let tb_x2 = sheet_w - margin - 12.0;
    let title_trunc: String = circuit.name.chars().take(34).collect();
    let _ = writeln!(
        svg,
        r##"  <g id="title-block">
    <rect x="{panel_x:.1}" y="{tb_y:.1}" width="{panel_w:.1}" height="{tb_h:.1}" fill="#f8fafc" stroke="#0f172a" stroke-width="1.5"/>
    <rect x="{panel_x:.1}" y="{tb_y:.1}" width="{panel_w:.1}" height="28" fill="#0f172a"/>
    <text x="{px_in:.1}" y="{hdr_y:.1}" font-size="9.5" font-weight="700" fill="#ffffff">OPENCIRCUIT · ASSEMBLY PRINT PACK</text>
    <text x="{px_in:.1}" y="{y1:.1}" font-size="7" fill="#64748b">TITLE / BOARD</text>
    <text x="{px_in:.1}" y="{y2:.1}" font-size="11" font-weight="700" fill="#0f172a">{title}</text>
    <text x="{px_in:.1}" y="{y3:.1}" font-size="7.8" fill="#334155">ID: {cid} · {silk}</text>
    <line x1="{panel_x:.1}" y1="{d1:.1}" x2="{tb_x2:.1}" y2="{d1:.1}" stroke="#0f172a" stroke-width="0.9"/>
    <text x="{px_in:.1}" y="{y4:.1}" font-size="7.8" fill="#0f172a">BOARD: {bw:.1} × {bh:.1} × {bt:.2} mm ({layers}L {style})</text>
    <text x="{px_in:.1}" y="{y5:.1}" font-size="7.8" fill="#334155">MASK: {mask} · AMB: {amb:.0}°C</text>
    <line x1="{panel_x:.1}" y1="{d2:.1}" x2="{tb_x2:.1}" y2="{d2:.1}" stroke="#0f172a" stroke-width="0.9"/>
    <text x="{px_in:.1}" y="{y6:.1}" font-size="7.6" fill="#0f172a">PARTS: {parts} · NETS: {nets} · TRACES: {traces} · VIAS: {vias}</text>
    <text x="{px_in:.1}" y="{y7:.1}" font-size="7.6" fill="#334155">CONNS: {conns} · TESTPOINTS: {tps} · MTG HOLES: {mhs}</text>
    <line x1="{panel_x:.1}" y1="{d3:.1}" x2="{tb_x2:.1}" y2="{d3:.1}" stroke="#0f172a" stroke-width="0.9"/>
    <text x="{px_in:.1}" y="{y8:.1}" font-size="7.1" fill="#475569">RFC-8785 source_sha256: {src_hash_short}…</text>
    <text x="{px_in:.1}" y="{y9:.1}" font-size="7.1" fill="#475569">sim_semantic_sha256:    {sim_hash_short}…</text>
    <text x="{px_in:.1}" y="{y10:.1}" font-size="7.1" font-weight="700" fill="#0f172a">SHEET 1 OF 1 · ISO A3 LANDSCAPE · PROJECTION 3RD ANGLE</text>
  </g>
</svg>
"##,
        hdr_y = tb_y + 18.0,
        y1 = tb_y + 42.0,
        y2 = tb_y + 56.0,
        y3 = tb_y + 70.0,
        d1 = tb_y + 78.0,
        y4 = tb_y + 93.0,
        y5 = tb_y + 107.0,
        d2 = tb_y + 116.0,
        y6 = tb_y + 131.0,
        y7 = tb_y + 145.0,
        d3 = tb_y + 154.0,
        y8 = tb_y + 169.0,
        y9 = tb_y + 182.0,
        y10 = tb_y + 196.0,
        title = svg_escape(&title_trunc),
        cid = svg_escape(&circuit.id),
        silk = svg_escape(&circuit.board.silkscreen_title),
        bt = circuit.board.thickness_mm,
        layers = circuit.board.layer_count,
        style = svg_escape(circuit.board.style.display_name()),
        mask = svg_escape(circuit.board.solder_mask.display_name()),
        amb = circuit.board.ambient_temp_c,
        parts = circuit.components.len(),
        nets = circuit.nets.len(),
        traces = circuit.traces.len(),
        vias = circuit.vias.len(),
        conns = circuit.connectors.len(),
        tps = circuit.board.testpoints.len(),
        mhs = circuit.board.mounting_holes.len(),
    );

    svg
}

fn schematic_net_color(net: &Net) -> &'static str {
    if net.is_ground {
        "#0f172a"
    } else if net.is_power_rail {
        "#dc2626"
    } else {
        let up = net.name.to_ascii_uppercase();
        if up.contains("CLK") || up.contains("PWM") || up.contains("GATE") {
            "#7c3aed"
        } else {
            "#0369a1"
        }
    }
}

fn render_schematic_symbol(svg: &mut String, comp: &Component, cx: f64, cy: f64) {
    let dnp = is_dnp(comp);
    let stroke = if dnp { "#dc2626" } else { "#0f172a" };
    let dash = if dnp { r#" stroke-dasharray="3,2""# } else { "" };

    let _ = writeln!(
        svg,
        r#"    <g id="sym-{id}" transform="translate({cx:.1},{cy:.1})" stroke="{stroke}" stroke-width="1.5" fill="none" stroke-linecap="round" stroke-linejoin="round"{dash}>"#,
        id = svg_escape(&comp.id)
    );

    match comp.kind {
        ComponentKind::Resistor => {
            svg.push_str(
                r#"      <polyline points="-22,0 -14,0 -11,-6 -6,6 -1,-6 4,6 9,-6 12,0 22,0"/>
"#,
            );
        }
        ComponentKind::Capacitor => {
            svg.push_str(
                r##"      <line x1="-22" y1="0" x2="-4" y2="0"/>
      <line x1="-4" y1="-11" x2="-4" y2="11" stroke-width="2.0"/>
      <line x1="4" y1="-11" x2="4" y2="11" stroke-width="2.0"/>
      <line x1="4" y1="0" x2="22" y2="0"/>
      <text x="-10" y="-8" stroke="none" fill="#475569" font-size="8">+</text>
"##,
            );
        }
        ComponentKind::Inductor => {
            svg.push_str(
                r#"      <path d="M -22,0 L -14,0 A 4.5,5 0 0,1 -5,0 A 4.5,5 0 0,1 4,0 A 4.5,5 0 0,1 13,0 L 22,0"/>
"#,
            );
        }
        ComponentKind::Diode | ComponentKind::Led => {
            svg.push_str(
                r##"      <line x1="-22" y1="0" x2="-8" y2="0"/>
      <polygon points="-8,-8 -8,8 8,0" fill="#ffffff"/>
      <line x1="8" y1="-8" x2="8" y2="8" stroke-width="2.0"/>
      <line x1="8" y1="0" x2="22" y2="0"/>
"##,
            );
            if comp.kind == ComponentKind::Led {
                svg.push_str(
                    r##"      <line x1="-1" y1="-11" x2="6" y2="-18" stroke="#0284c7" stroke-width="1.2"/>
      <polyline points="2,-18 6,-18 6,-14" stroke="#0284c7" stroke-width="1.2"/>
      <line x1="5" y1="-9" x2="12" y2="-16" stroke="#0284c7" stroke-width="1.2"/>
      <polyline points="8,-16 12,-16 12,-12" stroke="#0284c7" stroke-width="1.2"/>
"##,
                );
            }
        }
        ComponentKind::VoltageSource | ComponentKind::Clock => {
            svg.push_str(
                r##"      <circle cx="0" cy="0" r="14" fill="#ffffff"/>
      <line x1="-24" y1="0" x2="-14" y2="0"/>
      <line x1="14" y1="0" x2="24" y2="0"/>
"##,
            );
            if comp.kind == ComponentKind::Clock
                || matches!(
                    comp.params.waveform,
                    WaveformKind::Pwm | WaveformKind::Square | WaveformKind::Pulse
                )
            {
                svg.push_str(
                    r##"      <polyline points="-7,4 -7,-4 0,-4 0,4 7,4 7,-4" stroke="#7c3aed" stroke-width="1.4"/>
"##,
                );
            } else if comp.params.waveform == WaveformKind::Sine {
                svg.push_str(
                    r##"      <path d="M -8,0 Q -4,-9 0,0 T 8,0" stroke="#0369a1" stroke-width="1.4"/>
"##,
                );
            } else {
                svg.push_str(
                    r##"      <text x="-6" y="3" stroke="none" fill="#dc2626" font-size="10" font-weight="700">+</text>
      <text x="4" y="3" stroke="none" fill="#334155" font-size="10" font-weight="700">−</text>
"##,
                );
            }
        }
        ComponentKind::CurrentSource => {
            svg.push_str(
                r##"      <circle cx="0" cy="0" r="14" fill="#ffffff"/>
      <line x1="-24" y1="0" x2="-14" y2="0"/>
      <line x1="14" y1="0" x2="24" y2="0"/>
      <line x1="-7" y1="0" x2="7" y2="0"/>
      <polyline points="3,-4 7,0 3,4"/>
"##,
            );
        }
        ComponentKind::MosfetN | ComponentKind::MosfetP => {
            svg.push_str(
                r##"      <circle cx="2" cy="0" r="15" fill="#ffffff" stroke="#cbd5e1" stroke-width="0.9"/>
      <line x1="-22" y1="0" x2="-7" y2="0"/>
      <line x1="-7" y1="-10" x2="-7" y2="10" stroke-width="1.8"/>
      <line x1="-3" y1="-10" x2="-3" y2="-4" stroke-width="1.8"/>
      <line x1="-3" y1="-2" x2="-3" y2="3" stroke-width="1.8"/>
      <line x1="-3" y1="5" x2="-3" y2="11" stroke-width="1.8"/>
      <polyline points="-3,-7 10,-7 10,-18"/>
      <polyline points="-3,8 10,8 10,18"/>
      <line x1="-3" y1="0" x2="10" y2="0"/>
      <line x1="10" y1="0" x2="10" y2="8"/>
"##,
            );
            if comp.kind == ComponentKind::MosfetN {
                svg.push_str(r##"      <polygon points="-2,0 3,-3 3,3" fill="#0f172a" stroke="none"/>
"##);
            } else {
                svg.push_str(r##"      <polygon points="5,0 0,-3 0,3" fill="#0f172a" stroke="none"/>
"##);
            }
        }
        ComponentKind::BjtNpn => {
            svg.push_str(
                r##"      <circle cx="2" cy="0" r="15" fill="#ffffff" stroke="#cbd5e1" stroke-width="0.9"/>
      <line x1="-22" y1="0" x2="-5" y2="0"/>
      <line x1="-5" y1="-11" x2="-5" y2="11" stroke-width="2.0"/>
      <line x1="-5" y1="-5" x2="10" y2="-16"/>
      <line x1="-5" y1="5" x2="10" y2="16"/>
      <polygon points="10,16 3,14 6,9" fill="#0f172a" stroke="none"/>
"##,
            );
        }
        ComponentKind::OpAmp => {
            svg.push_str(
                r##"      <polygon points="-16,-15 -16,15 16,0" fill="#ffffff"/>
      <line x1="-24" y1="-7" x2="-16" y2="-7"/>
      <line x1="-24" y1="7" x2="-16" y2="7"/>
      <line x1="16" y1="0" x2="24" y2="0"/>
      <text x="-13" y="-4" stroke="none" fill="#0f172a" font-size="8.5" font-weight="700">+</text>
      <text x="-13" y="10" stroke="none" fill="#0f172a" font-size="8.5" font-weight="700">−</text>
"##,
            );
        }
        ComponentKind::Switch => {
            let blade_y = if comp.params.state_active { -1.5 } else { -10.0 };
            let _ = writeln!(
                svg,
                r##"      <line x1="-22" y1="0" x2="-9" y2="0"/>
      <line x1="9" y1="0" x2="22" y2="0"/>
      <circle cx="-9" cy="0" r="2.2" fill="#ffffff"/>
      <circle cx="9" cy="0" r="2.2" fill="#ffffff"/>
      <line x1="-7" y1="-1" x2="9" y2="{blade_y:.1}" stroke-width="1.8"/>"##
            );
        }
        ComponentKind::LogicAnd
        | ComponentKind::LogicNand
        | ComponentKind::LogicOr
        | ComponentKind::LogicXor
        | ComponentKind::LogicNot => {
            svg.push_str(
                r##"      <rect x="-15" y="-12" width="28" height="24" rx="4" fill="#f8fafc"/>
      <line x1="-23" y1="-6" x2="-15" y2="-6"/>
      <line x1="-23" y1="6" x2="-15" y2="6"/>
      <line x1="13" y1="0" x2="23" y2="0"/>
"##,
            );
            let sym = match comp.kind {
                ComponentKind::LogicAnd => "&amp;",
                ComponentKind::LogicNand => "&amp;̄",
                ComponentKind::LogicOr => "≥1",
                ComponentKind::LogicXor => "=1",
                ComponentKind::LogicNot => "1",
                _ => "U",
            };
            let _ = writeln!(
                svg,
                r##"      <text x="-1" y="3.5" text-anchor="middle" stroke="none" fill="#0f172a" font-size="9" font-weight="700">{sym}</text>"##
            );
            if matches!(comp.kind, ComponentKind::LogicNand | ComponentKind::LogicNot) {
                svg.push_str(r##"      <circle cx="15.5" cy="0" r="2.4" fill="#ffffff"/>
"##);
            }
        }
        ComponentKind::Ground => {
            svg.push_str(
                r#"      <line x1="0" y1="-12" x2="0" y2="0"/>
      <line x1="-10" y1="0" x2="10" y2="0"/>
      <line x1="-6.5" y1="4.5" x2="6.5" y2="4.5"/>
      <line x1="-3" y1="9" x2="3" y2="9"/>
"#,
            );
        }
        ComponentKind::Probe => {
            svg.push_str(
                r##"      <polygon points="0,-9 9,0 0,9 -9,0" fill="#fef08a" stroke="#a16207"/>
"##,
            );
        }
    }

    svg.push_str("    </g>\n");

    let ref_txt = if dnp {
        format!("{} [DNP]", comp.id)
    } else {
        comp.id.clone()
    };
    let _ = writeln!(
        svg,
        r##"    <text x="{cx:.1}" y="{ry:.1}" text-anchor="middle" font-size="9.5" font-weight="700" fill="{stroke}">{ref_lbl}</text>
    <text x="{cx:.1}" y="{vy:.1}" text-anchor="middle" font-size="8" fill="#475569">{val_lbl}</text>"##,
        ry = cy - 19.0,
        vy = cy + 25.0,
        ref_lbl = svg_escape(&ref_txt),
        val_lbl = svg_escape(&comp.label),
    );
}

fn schematic_pin_anchor(comp: &Component, pin_idx: usize, cx: f64, cy: f64) -> (f64, f64) {
    let pin_name = comp
        .pins
        .get(pin_idx)
        .map(|p| p.name.as_str())
        .unwrap_or("");
    match comp.kind {
        ComponentKind::MosfetN | ComponentKind::MosfetP => match pin_name {
            "G" | "g" => (cx - 22.0, cy),
            "D" | "d" => (cx + 10.0, cy - 18.0),
            _ => (cx + 10.0, cy + 18.0),
        },
        ComponentKind::BjtNpn => match pin_name {
            "B" | "b" => (cx - 22.0, cy),
            "C" | "c" => (cx + 10.0, cy - 16.0),
            _ => (cx + 10.0, cy + 16.0),
        },
        ComponentKind::OpAmp
        | ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => match pin_name {
            "IN+" | "A" => (cx - 24.0, cy - 7.0),
            "IN-" | "B" => (cx - 24.0, cy + 7.0),
            _ => (cx + 24.0, cy),
        },
        ComponentKind::Ground => (cx, cy - 12.0),
        ComponentKind::Probe => (cx, cy),
        _ => {
            if pin_idx == 0 {
                (cx - 22.0, cy)
            } else {
                (cx + 22.0, cy)
            }
        }
    }
}

/// Exports a deterministic ISO-7200 IEEE/IEC 2D Electrical Schematic Print Sheet (`.svg`)
/// with crisp circuit symbols, orthogonal net wiring, GND earth symbols, connector J-blocks,
/// net directory, and an RFC-8785 cryptographic provenance title block.
pub fn export_schematic_drawing_svg(circuit: &Circuit) -> String {
    let snap = build_canonical_snapshot(circuit);
    export_schematic_drawing_svg_with_snapshot(circuit, &snap)
}

pub(crate) fn export_schematic_drawing_svg_with_snapshot(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    let sheet_w = 1188.0_f64;
    let sheet_h = 840.0_f64;
    let margin = 24.0_f64;
    let panel_w = 304.0_f64;
    let panel_x = sheet_w - margin - 12.0 - panel_w;

    let vp_x = margin + 36.0;
    let vp_y = margin + 40.0;
    let vp_w = panel_x - vp_x - 24.0;
    let vp_h = sheet_h - margin * 2.0 - 76.0;

    let src_hash_short = &snap.source_sha256[..16.min(snap.source_sha256.len())];
    let sim_hash_short = &snap.sim_semantic_sha256[..16.min(snap.sim_semantic_sha256.len())];

    // Map board coordinates into well-spaced schematic sheet coordinates
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for c in &circuit.components {
        min_x = min_x.min(c.position_mm.x);
        max_x = max_x.max(c.position_mm.x);
        min_y = min_y.min(c.position_mm.y);
        max_y = max_y.max(c.position_mm.y);
    }
    for conn in &circuit.connectors {
        min_x = min_x.min(conn.position_mm.x);
        max_x = max_x.max(conn.position_mm.x);
        min_y = min_y.min(conn.position_mm.y);
        max_y = max_y.max(conn.position_mm.y);
    }
    if !min_x.is_finite() {
        min_x = -40.0;
        max_x = 40.0;
        min_y = -25.0;
        max_y = 25.0;
    }
    let span_x = (max_x - min_x).max(24.0);
    let span_y = (max_y - min_y).max(20.0);
    let pad_x = 74.0;
    let pad_y = 66.0;
    let sx = |x: f64| vp_x + pad_x + ((x - min_x) / span_x) * (vp_w - pad_x * 2.0);
    let sy = |y: f64| vp_y + pad_y + ((y - min_y) / span_y) * (vp_h - pad_y * 2.0);

    let mut svg = String::with_capacity(28 * 1024);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {sheet_w:.0} {sheet_h:.0}" width="{sheet_w:.0}" height="{sheet_h:.0}" font-family="'JetBrains Mono', 'SF Mono', ui-monospace, Menlo, monospace">"#
    );

    // Subtle schematic dot grid pattern
    svg.push_str(
        r##"  <defs>
    <pattern id="sch-grid" width="20" height="20" patternUnits="userSpaceOnUse">
      <circle cx="10" cy="10" r="0.85" fill="#cbd5e1"/>
    </pattern>
  </defs>
"##,
    );

    // Outer ISO sheet frame + zone labels
    let _ = writeln!(
        svg,
        r##"  <rect x="0" y="0" width="{sheet_w:.0}" height="{sheet_h:.0}" fill="#f8fafc"/>
  <rect x="{m:.0}" y="{m:.0}" width="{iw:.0}" height="{ih:.0}" fill="#ffffff" stroke="#0f172a" stroke-width="2"/>
  <rect x="{m2:.0}" y="{m2:.0}" width="{iw2:.0}" height="{ih2:.0}" fill="none" stroke="#334155" stroke-width="0.8"/>
  <rect x="{m2:.0}" y="{m2:.0}" width="{canvas_w:.1}" height="{ih2:.0}" fill="url(#sch-grid)"/>
  <line x1="{panel_x:.1}" y1="{m2:.1}" x2="{panel_x:.1}" y2="{y2:.1}" stroke="#0f172a" stroke-width="1.4"/>"##,
        m = margin,
        iw = sheet_w - margin * 2.0,
        ih = sheet_h - margin * 2.0,
        m2 = margin + 12.0,
        iw2 = sheet_w - (margin + 12.0) * 2.0,
        ih2 = sheet_h - (margin + 12.0) * 2.0,
        canvas_w = panel_x - (margin + 12.0),
        y2 = sheet_h - margin - 12.0,
    );

    for col in 0..6 {
        let zx = margin + 12.0 + (sheet_w - (margin + 12.0) * 2.0) * (col as f64 + 0.5) / 6.0;
        let _ = writeln!(
            svg,
            r##"  <text x="{zx:.1}" y="{yt:.1}" text-anchor="middle" font-size="8" fill="#475569">{num}</text>
  <text x="{zx:.1}" y="{yb:.1}" text-anchor="middle" font-size="8" fill="#475569">{num}</text>"##,
            yt = margin + 9.0,
            yb = sheet_h - margin - 3.0,
            num = col + 1
        );
    }
    for (r, label) in ["A", "B", "C", "D"].iter().enumerate() {
        let zy = margin + 12.0 + (sheet_h - (margin + 12.0) * 2.0) * (r as f64 + 0.5) / 4.0;
        let _ = writeln!(
            svg,
            r##"  <text x="{xl:.1}" y="{zy:.1}" text-anchor="middle" dominant-baseline="middle" font-size="8" fill="#475569">{label}</text>
  <text x="{xr:.1}" y="{zy:.1}" text-anchor="middle" dominant-baseline="middle" font-size="8" fill="#475569">{label}</text>"##,
            xl = margin + 6.0,
            xr = sheet_w - margin - 6.0,
        );
    }

    // Collect pin anchor coordinates grouped by net name
    let mut net_points: std::collections::BTreeMap<String, Vec<(f64, f64)>> =
        std::collections::BTreeMap::new();
    for comp in &circuit.components {
        let cx = sx(comp.position_mm.x);
        let cy = sy(comp.position_mm.y);
        for (i, pin) in comp.pins.iter().enumerate() {
            if !pin.net_name.trim().is_empty() {
                let pt = schematic_pin_anchor(comp, i, cx, cy);
                net_points.entry(pin.net_name.clone()).or_default().push(pt);
            }
        }
    }
    for conn in &circuit.connectors {
        let cx = sx(conn.position_mm.x);
        let cy = sy(conn.position_mm.y);
        for (i, pin) in conn.pins.iter().enumerate() {
            if !pin.net.trim().is_empty() {
                let py = cy - ((conn.pins.len().saturating_sub(1)) as f64 * 7.5) + i as f64 * 15.0;
                net_points
                    .entry(pin.net.clone())
                    .or_default()
                    .push((cx - 24.0, py));
            }
        }
    }

    // 1. Draw Orthogonal Manhattan Net Wires (skipping GND spiderwebs; draw clean local GND forks instead)
    svg.push_str("  <g id=\"schematic-wires\" fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n");
    for net in &circuit.nets {
        let Some(pts) = net_points.get(&net.name) else {
            continue;
        };
        if net.is_ground {
            for (gx, gy) in pts {
                let _ = writeln!(
                    svg,
                    r##"    <g stroke="#0f172a" stroke-width="1.2">
      <line x1="{gx:.1}" y1="{gy:.1}" x2="{gx:.1}" y2="{y1:.1}"/>
      <line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y1:.1}"/>
      <line x1="{x3:.1}" y1="{y2:.1}" x2="{x4:.1}" y2="{y2:.1}"/>
      <line x1="{x5:.1}" y1="{y3:.1}" x2="{x6:.1}" y2="{y3:.1}"/>
    </g>"##,
                    y1 = gy + 11.0,
                    y2 = gy + 14.5,
                    y3 = gy + 18.0,
                    x1 = gx - 7.5,
                    x2 = gx + 7.5,
                    x3 = gx - 4.8,
                    x4 = gx + 4.8,
                    x5 = gx - 2.2,
                    x6 = gx + 2.2,
                );
            }
            continue;
        }
        let col = schematic_net_color(net);
        let sw = if net.is_power_rail { 2.0 } else { 1.4 };
        // Connect in X-sorted chain using Manhattan L-segments
        let mut sorted = pts.clone();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        for pair in sorted.windows(2) {
            let (x1, y1) = pair[0];
            let (x2, y2) = pair[1];
            let mid_x = (x1 + x2) * 0.5;
            let _ = writeln!(
                svg,
                r#"    <polyline points="{x1:.1},{y1:.1} {mid_x:.1},{y1:.1} {mid_x:.1},{y2:.1} {x2:.1},{y2:.1}" stroke="{col}" stroke-width="{sw:.1}" stroke-opacity="0.88"/>"#
            );
        }
        // Wire junction dots for >= 3-pin nets
        if sorted.len() >= 3 {
            for &(jx, jy) in sorted.iter().skip(1).take(sorted.len() - 2) {
                let _ = writeln!(
                    svg,
                    r#"    <circle cx="{jx:.1}" cy="{jy:.1}" r="2.7" fill="{col}" stroke="none"/>"#
                );
            }
        }
        // Net label flag on first anchor
        if let Some(&(lx, ly)) = sorted.first() {
            let lbl_trunc: String = net.name.chars().take(16).collect();
            let _ = writeln!(
                svg,
                r##"    <rect x="{rx:.1}" y="{ry:.1}" width="{rw:.1}" height="12" rx="2" fill="#ffffff" fill-opacity="0.92" stroke="{col}" stroke-width="0.7"/>
    <text x="{txl:.1}" y="{tyl:.1}" font-size="7.2" font-weight="700" fill="{col}" stroke="none">{lbl}</text>"##,
                rx = lx - 4.0,
                ry = ly - 15.0,
                rw = (lbl_trunc.len() as f64 * 4.8 + 8.0).max(26.0),
                txl = lx,
                tyl = ly - 6.5,
                lbl = svg_escape(&lbl_trunc),
            );
        }
    }
    svg.push_str("  </g>\n");

    // 2. Render IEEE/IEC Circuit Symbols
    svg.push_str("  <g id=\"schematic-symbols\">\n");
    for comp in &circuit.components {
        let cx = sx(comp.position_mm.x);
        let cy = sy(comp.position_mm.y);
        render_schematic_symbol(&mut svg, comp, cx, cy);
    }
    svg.push_str("  </g>\n");

    // 3. Render Connector J-Blocks
    if !circuit.connectors.is_empty() {
        svg.push_str("  <g id=\"schematic-connectors\">\n");
        for conn in &circuit.connectors {
            let cx = sx(conn.position_mm.x);
            let cy = sy(conn.position_mm.y);
            let n = conn.pins.len().max(1);
            let h = (n as f64 * 15.0 + 14.0).max(28.0);
            let y0 = cy - h * 0.5;
            let _ = writeln!(
                svg,
                r##"    <rect x="{x0:.1}" y="{y0:.1}" width="54" height="{h:.1}" rx="3" fill="#e0f2fe" stroke="#0369a1" stroke-width="1.5"/>
    <text x="{cx:.1}" y="{hdr:.1}" text-anchor="middle" font-size="8.5" font-weight="700" fill="#0c4a6e">{id}</text>"##,
                x0 = cx - 16.0,
                hdr = y0 - 4.0,
                id = svg_escape(&conn.id),
            );
            for (i, pin) in conn.pins.iter().enumerate() {
                let py = cy - ((n.saturating_sub(1)) as f64 * 7.5) + i as f64 * 15.0;
                let _ = writeln!(
                    svg,
                    r##"    <line x1="{x1:.1}" y1="{py:.1}" x2="{x2:.1}" y2="{py:.1}" stroke="#0369a1" stroke-width="1.4"/>
    <circle cx="{x1:.1}" cy="{py:.1}" r="2.2" fill="#0284c7"/>
    <text x="{txl:.1}" y="{tyl:.1}" font-size="7.2" fill="#0f172a">{pnum}: {pnet}</text>"##,
                    x1 = cx - 24.0,
                    x2 = cx - 16.0,
                    txl = cx - 12.0,
                    tyl = py + 2.5,
                    pnum = pin.pin,
                    pnet = svg_escape(&pin.net.chars().take(10).collect::<String>()),
                );
            }
        }
        svg.push_str("  </g>\n");
    }

    // 4. Render DFT Testpoint Diamonds
    if !circuit.board.testpoints.is_empty() {
        svg.push_str("  <g id=\"schematic-testpoints\">\n");
        for tp in &circuit.board.testpoints {
            let px = sx(tp.position_mm.x);
            let py = sy(tp.position_mm.y);
            let _ = writeln!(
                svg,
                r##"    <polygon points="{px:.1},{t:.1} {r:.1},{py:.1} {px:.1},{b:.1} {l:.1},{py:.1}" fill="#fef08a" stroke="#a16207" stroke-width="1.2"/>
    <text x="{lx:.1}" y="{ly:.1}" font-size="7.5" font-weight="700" fill="#854d0e">{id} ({net})</text>"##,
                t = py - 5.5,
                r = px + 5.5,
                b = py + 5.5,
                l = px - 5.5,
                lx = px + 8.0,
                ly = py + 2.5,
                id = svg_escape(&tp.id),
                net = svg_escape(&tp.net),
            );
        }
        svg.push_str("  </g>\n");
    }

    let _ = writeln!(
        svg,
        r##"  <text x="{vp_x:.1}" y="{vy:.1}" font-size="9" fill="#475569">ELECTRICAL SCHEMATIC · IEEE/IEC SYMBOLS · ORTHOGONAL NET ROUTING · SHEET 1 OF 2</text>"##,
        vy = sheet_h - margin - 20.0
    );

    // ===== RIGHT PANEL: NET DIRECTORY + ISO-7200 TITLE BLOCK =====
    let px_in = panel_x + 12.0;
    let mut py_cur = margin + 28.0;

    let _ = writeln!(
        svg,
        r##"  <g id="net-directory">
    <text x="{px_in:.1}" y="{py_cur:.1}" font-size="9.5" font-weight="700" fill="#0f172a">NETLIST DIRECTORY ({cnt} NETS)</text>"##,
        cnt = circuit.nets.len()
    );
    py_cur += 14.0;
    let _ = writeln!(
        svg,
        r##"    <rect x="{px_in:.1}" y="{ry:.1}" width="280" height="14" fill="#e2e8f0"/>
    <text x="{c1:.1}" y="{py_cur:.1}" font-size="7.5" font-weight="700" fill="#0f172a">CLASS</text>
    <text x="{c2:.1}" y="{py_cur:.1}" font-size="7.5" font-weight="700" fill="#0f172a">NET NAME</text>
    <text x="{c3:.1}" y="{py_cur:.1}" font-size="7.5" font-weight="700" fill="#0f172a">PINS</text>"##,
        ry = py_cur - 10.0,
        c1 = px_in + 4.0,
        c2 = px_in + 46.0,
        c3 = px_in + 244.0,
    );
    py_cur += 15.0;
    for (i, net) in circuit.nets.iter().take(24).enumerate() {
        let cls = if net.is_ground {
            "GND"
        } else if net.is_power_rail {
            "PWR"
        } else {
            "SIG"
        };
        let col = schematic_net_color(net);
        let name_trunc: String = net.name.chars().take(28).collect();
        if i % 2 == 1 {
            let _ = writeln!(
                svg,
                r##"    <rect x="{px_in:.1}" y="{ry:.1}" width="280" height="13.5" fill="#f8fafc"/>"##,
                ry = py_cur - 9.5
            );
        }
        let _ = writeln!(
            svg,
            r##"    <text x="{c1:.1}" y="{py_cur:.1}" font-size="7.3" font-weight="700" fill="{col}">{cls}</text>
    <text x="{c2:.1}" y="{py_cur:.1}" font-size="7.3" fill="#0f172a">{name}</text>
    <text x="{c3:.1}" y="{py_cur:.1}" font-size="7.3" fill="#475569">{pins}</text>"##,
            c1 = px_in + 4.0,
            c2 = px_in + 46.0,
            c3 = px_in + 248.0,
            name = svg_escape(&name_trunc),
            pins = net.connections.len(),
        );
        py_cur += 14.0;
    }
    svg.push_str("  </g>\n");

    // ISO-7200 Schematic Title Block
    let tb_h = 204.0;
    let tb_y = sheet_h - margin - 12.0 - tb_h;
    let tb_x2 = sheet_w - margin - 12.0;
    let title_trunc: String = circuit.name.chars().take(34).collect();
    let _ = writeln!(
        svg,
        r##"  <g id="schematic-title-block">
    <rect x="{panel_x:.1}" y="{tb_y:.1}" width="{panel_w:.1}" height="{tb_h:.1}" fill="#f8fafc" stroke="#0f172a" stroke-width="1.5"/>
    <rect x="{panel_x:.1}" y="{tb_y:.1}" width="{panel_w:.1}" height="28" fill="#0c4a6e"/>
    <text x="{px_in:.1}" y="{hdr_y:.1}" font-size="9.5" font-weight="700" fill="#ffffff">OPENCIRCUIT · SCHEMATIC PRINT SHEET</text>
    <text x="{px_in:.1}" y="{y1:.1}" font-size="7" fill="#64748b">SCHEMATIC TITLE</text>
    <text x="{px_in:.1}" y="{y2:.1}" font-size="11" font-weight="700" fill="#0f172a">{title}</text>
    <text x="{px_in:.1}" y="{y3:.1}" font-size="7.8" fill="#334155">ID: {cid} · {silk}</text>
    <line x1="{panel_x:.1}" y1="{d1:.1}" x2="{tb_x2:.1}" y2="{d1:.1}" stroke="#0f172a" stroke-width="0.9"/>
    <text x="{px_in:.1}" y="{y4:.1}" font-size="7.8" fill="#0f172a">COMPONENTS: {parts} · NETS: {nets} · BRIDGES: {bridges}</text>
    <text x="{px_in:.1}" y="{y5:.1}" font-size="7.8" fill="#334155">CONNS: {conns} · TESTPOINTS: {tps} · DOMAINS: {doms}</text>
    <line x1="{panel_x:.1}" y1="{d2:.1}" x2="{tb_x2:.1}" y2="{d2:.1}" stroke="#0f172a" stroke-width="0.9"/>
    <text x="{px_in:.1}" y="{y6:.1}" font-size="7.6" fill="#0f172a">TARGET PCB: {bw:.1} × {bh:.1} mm ({layers}L {style})</text>
    <text x="{px_in:.1}" y="{y7:.1}" font-size="7.6" fill="#334155">AMBIENT: {amb:.0}°C · ASSERTIONS: {asserts}</text>
    <line x1="{panel_x:.1}" y1="{d3:.1}" x2="{tb_x2:.1}" y2="{d3:.1}" stroke="#0f172a" stroke-width="0.9"/>
    <text x="{px_in:.1}" y="{y8:.1}" font-size="7.1" fill="#475569">RFC-8785 source_sha256: {src_hash_short}…</text>
    <text x="{px_in:.1}" y="{y9:.1}" font-size="7.1" fill="#475569">sim_semantic_sha256:    {sim_hash_short}…</text>
    <text x="{px_in:.1}" y="{y10:.1}" font-size="7.1" font-weight="700" fill="#0f172a">SHEET 1 OF 2 · IEEE/IEC SCHEMATIC · ISO A3 LANDSCAPE</text>
  </g>
</svg>
"##,
        hdr_y = tb_y + 18.0,
        y1 = tb_y + 42.0,
        y2 = tb_y + 56.0,
        y3 = tb_y + 70.0,
        d1 = tb_y + 78.0,
        y4 = tb_y + 93.0,
        y5 = tb_y + 107.0,
        d2 = tb_y + 116.0,
        y6 = tb_y + 131.0,
        y7 = tb_y + 145.0,
        d3 = tb_y + 154.0,
        y8 = tb_y + 169.0,
        y9 = tb_y + 182.0,
        y10 = tb_y + 196.0,
        title = svg_escape(&title_trunc),
        cid = svg_escape(&circuit.id),
        silk = svg_escape(&circuit.board.silkscreen_title),
        parts = circuit.components.len(),
        nets = circuit.nets.len(),
        bridges = circuit.bridges.len(),
        conns = circuit.connectors.len(),
        tps = circuit.board.testpoints.len(),
        doms = circuit.net_domains.len(),
        bw = circuit.board.width_mm,
        bh = circuit.board.height_mm,
        layers = circuit.board.layer_count,
        style = svg_escape(circuit.board.style.display_name()),
        amb = circuit.board.ambient_temp_c,
        asserts = circuit.assertions.len(),
    );

    svg
}

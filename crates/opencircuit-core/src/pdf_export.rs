//! Zero-Dependency Deterministic ISO-32000 PDF 1.4 3-Page Vector Engineering Print Pack.
//! Generates a print-ready, factory-grade multi-page PDF document containing:
//! - Page 1: ISO-7200 IEEE/IEC Electrical Schematic (symbols, orthogonal nets, GND forks, connectors, net directory)
//! - Page 2: ISO-7200 PCB Assembly & Fabrication Drawing (outline, dimensions, traces, vias, courtyards, DNP, TPs)
//! - Page 3: Executive Distributor BOM, Board Fabrication Stackup & RFC-8785 Cryptographic Provenance Sheet.
//!
//! 100% deterministic (identical circuit -> byte-identical PDF & SHA-256) with standard PDF Type1 fonts
//! (`Helvetica`, `Helvetica-Bold`, `Courier`, `Courier-Bold`) requiring zero external crates.

use crate::canonical::build_canonical_snapshot;
use crate::export::generate_bom;
use crate::layout::component_courtyard_half;
use crate::model::*;
use std::collections::BTreeMap;
use std::fmt::Write;

const PAGE_W: f64 = 842.0; // ISO A4 Landscape width in pt (297mm)
const PAGE_H: f64 = 595.0; // ISO A4 Landscape height in pt (210mm)

fn pdf_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            'Ω' | 'Ω' => out.push_str("Ohm"),
            'µ' | 'μ' => out.push('u'),
            '°' => out.push_str(" deg"),
            '×' => out.push('x'),
            '·' | '•' => out.push('|'),
            '—' | '–' | '−' => out.push('-'),
            'Ø' => out.push_str("DIA "),
            '≥' => out.push_str(">="),
            '≤' => out.push_str("<="),
            '…' => out.push_str("..."),
            '✓' => out.push_str("OK"),
            '✕' => out.push('X'),
            c if c.is_ascii() && (c as u32) >= 32 && (c as u32) <= 126 => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

struct PdfCanvas {
    ops: String,
}

impl PdfCanvas {
    fn new() -> Self {
        Self {
            ops: String::with_capacity(16 * 1024),
        }
    }

    #[inline]
    fn py(y: f64) -> f64 {
        PAGE_H - y
    }

    fn set_stroke_rgb(&mut self, r: f64, g: f64, b: f64) {
        let _ = writeln!(self.ops, "{r:.3} {g:.3} {b:.3} RG");
    }

    fn set_fill_rgb(&mut self, r: f64, g: f64, b: f64) {
        let _ = writeln!(self.ops, "{r:.3} {g:.3} {b:.3} rg");
    }

    fn set_line_width(&mut self, w: f64) {
        let _ = writeln!(self.ops, "{w:.2} w");
    }

    fn set_dash(&mut self, on: f64, off: f64) {
        if on <= 0.0 {
            self.ops.push_str("[] 0 d\n");
        } else {
            let _ = writeln!(self.ops, "[{on:.1} {off:.1}] 0 d");
        }
    }

    fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        let _ = writeln!(
            self.ops,
            "{x1:.2} {:.2} m {x2:.2} {:.2} l S",
            Self::py(y1),
            Self::py(y2)
        );
    }

    fn polyline(&mut self, pts: &[(f64, f64)]) {
        if pts.len() < 2 {
            return;
        }
        let _ = write!(self.ops, "{:.2} {:.2} m", pts[0].0, Self::py(pts[0].1));
        for &(x, y) in pts.iter().skip(1) {
            let _ = write!(self.ops, " {x:.2} {:.2} l", Self::py(y));
        }
        self.ops.push_str(" S\n");
    }

    fn polygon(&mut self, pts: &[(f64, f64)], fill: bool, stroke: bool) {
        if pts.len() < 3 {
            return;
        }
        let _ = write!(self.ops, "{:.2} {:.2} m", pts[0].0, Self::py(pts[0].1));
        for &(x, y) in pts.iter().skip(1) {
            let _ = write!(self.ops, " {x:.2} {:.2} l", Self::py(y));
        }
        let op = match (fill, stroke) {
            (true, true) => "h B",
            (true, false) => "h f",
            (false, true) => "h S",
            (false, false) => "h n",
        };
        let _ = writeln!(self.ops, " {op}");
    }

    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: bool, stroke: bool) {
        let y_bot = Self::py(y + h);
        let op = match (fill, stroke) {
            (true, true) => "B",
            (true, false) => "f",
            (false, true) => "S",
            (false, false) => "n",
        };
        let _ = writeln!(self.ops, "{x:.2} {y_bot:.2} {w:.2} {h:.2} re {op}");
    }

    /// Draws an approximated circle using 4 cubic Bezier quadrants (k = 0.55228475).
    fn circle(&mut self, cx: f64, cy: f64, r: f64, fill: bool, stroke: bool) {
        let k = 0.55228475 * r;
        let py = Self::py(cy);
        let _ = writeln!(
            self.ops,
            "{:.2} {:.2} m {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {}",
            cx + r, py,
            cx + r, py + k, cx + k, py + r, cx, py + r,
            cx - k, py + r, cx - r, py + k, cx - r, py,
            cx - r, py - k, cx - k, py - r, cx, py - r,
            cx + k, py - r, cx + r, py - k, cx + r, py,
            match (fill, stroke) {
                (true, true) => "B",
                (true, false) => "f",
                (false, true) => "S",
                (false, false) => "n",
            }
        );
    }

    /// `font`: `"F1"` (Helvetica), `"F2"` (Helvetica-Bold), `"F3"` (Courier), `"F4"` (Courier-Bold)
    fn text(&mut self, font: &str, size: f64, x: f64, y: f64, s: &str) {
        let esc = pdf_ascii(s);
        let _ = writeln!(
            self.ops,
            "BT /{font} {size:.1} Tf 1 0 0 1 {x:.2} {:.2} Tm ({esc}) Tj ET",
            Self::py(y)
        );
    }

    fn text_centered(&mut self, font: &str, size: f64, cx: f64, y: f64, s: &str) {
        let est_w = s.chars().count() as f64 * size * 0.54;
        self.text(font, size, cx - est_w * 0.5, y, s);
    }
}

fn is_dnp(comp: &Component) -> bool {
    comp.metadata
        .get("dnp")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

fn layer_rgb(layer: CopperLayer) -> (f64, f64, f64) {
    match layer {
        CopperLayer::Top => (0.86, 0.15, 0.15),
        CopperLayer::Inner1 => (0.85, 0.47, 0.02),
        CopperLayer::Inner2 => (0.49, 0.23, 0.93),
        CopperLayer::Bottom => (0.15, 0.39, 0.92),
    }
}

fn net_rgb(net: &Net) -> (f64, f64, f64) {
    if net.is_ground {
        (0.06, 0.09, 0.16)
    } else if net.is_power_rail {
        (0.86, 0.15, 0.15)
    } else {
        let up = net.name.to_ascii_uppercase();
        if up.contains("CLK") || up.contains("PWM") || up.contains("GATE") {
            (0.49, 0.23, 0.93)
        } else {
            (0.01, 0.41, 0.63)
        }
    }
}

fn draw_iso_frame_and_title_block(
    cv: &mut PdfCanvas,
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
    sheet_title: &str,
    sheet_num: u8,
    accent_rgb: (f64, f64, f64),
    include_right_panel: bool,
) -> (f64, f64, f64, f64, f64) {
    let m = 18.0;
    let m2 = 28.0;
    // Outer sheet background + borders
    cv.set_fill_rgb(1.0, 1.0, 1.0);
    cv.set_stroke_rgb(0.06, 0.09, 0.16);
    cv.set_line_width(1.6);
    cv.rect(m, m, PAGE_W - m * 2.0, PAGE_H - m * 2.0, true, true);
    cv.set_line_width(0.6);
    cv.set_stroke_rgb(0.25, 0.33, 0.43);
    cv.rect(m2, m2, PAGE_W - m2 * 2.0, PAGE_H - m2 * 2.0, false, true);

    // ISO Zone indices (1..6, A..D)
    cv.set_fill_rgb(0.35, 0.43, 0.53);
    for col in 0..6 {
        let zx = m2 + (PAGE_W - m2 * 2.0) * (col as f64 + 0.5) / 6.0;
        let lbl = (col + 1).to_string();
        cv.text_centered("F3", 6.5, zx, m + 7.5, &lbl);
        cv.text_centered("F3", 6.5, zx, PAGE_H - m - 2.5, &lbl);
    }
    for (r, row_lbl) in ["A", "B", "C", "D"].iter().enumerate() {
        let zy = m2 + (PAGE_H - m2 * 2.0) * (r as f64 + 0.5) / 4.0 + 2.0;
        cv.text_centered("F3", 6.5, m + 5.0, zy, row_lbl);
        cv.text_centered("F3", 6.5, PAGE_W - m - 5.0, zy, row_lbl);
    }

    let panel_w = if include_right_panel { 218.0 } else { 0.0 };
    let panel_x = PAGE_W - m2 - panel_w;

    if include_right_panel {
        cv.set_stroke_rgb(0.06, 0.09, 0.16);
        cv.set_line_width(1.1);
        cv.line(panel_x, m2, panel_x, PAGE_H - m2);

        // ISO-7200 Title Block at bottom right
        let src_short = &snap.source_sha256[..16.min(snap.source_sha256.len())];
        let sim_short = &snap.sim_semantic_sha256[..16.min(snap.sim_semantic_sha256.len())];
        let tb_h = 150.0;
        let tb_y = PAGE_H - m2 - tb_h;
        cv.set_fill_rgb(0.97, 0.98, 0.99);
        cv.set_stroke_rgb(0.06, 0.09, 0.16);
        cv.set_line_width(1.1);
        cv.rect(panel_x, tb_y, panel_w, tb_h, true, true);

        cv.set_fill_rgb(accent_rgb.0, accent_rgb.1, accent_rgb.2);
        cv.rect(panel_x, tb_y, panel_w, 21.0, true, false);
        cv.set_fill_rgb(1.0, 1.0, 1.0);
        cv.text("F4", 7.8, panel_x + 8.0, tb_y + 13.5, sheet_title);

        let tx = panel_x + 8.0;
        let title_trunc: String = circuit.name.chars().take(30).collect();
        cv.set_fill_rgb(0.40, 0.46, 0.54);
        cv.text("F3", 6.0, tx, tb_y + 32.0, "BOARD / DESIGN TITLE");
        cv.set_fill_rgb(0.06, 0.09, 0.16);
        cv.text("F2", 9.0, tx, tb_y + 44.0, &title_trunc);
        cv.set_fill_rgb(0.25, 0.33, 0.43);
        cv.text(
            "F3",
            6.6,
            tx,
            tb_y + 55.0,
            &format!("ID: {} | {}", circuit.id, circuit.board.silkscreen_title),
        );

        cv.set_line_width(0.6);
        cv.set_stroke_rgb(0.15, 0.23, 0.32);
        cv.line(panel_x, tb_y + 62.0, PAGE_W - m2, tb_y + 62.0);
        cv.set_fill_rgb(0.06, 0.09, 0.16);
        cv.text(
            "F3",
            6.5,
            tx,
            tb_y + 74.0,
            &format!(
                "PCB: {:.1}x{:.1}x{:.2}mm ({}L {})",
                circuit.board.width_mm,
                circuit.board.height_mm,
                circuit.board.thickness_mm,
                circuit.board.layer_count,
                circuit.board.style.display_name()
            ),
        );
        cv.text(
            "F3",
            6.5,
            tx,
            tb_y + 85.0,
            &format!(
                "PARTS: {} | NETS: {} | TRACES: {} | VIAS: {}",
                circuit.components.len(),
                circuit.nets.len(),
                circuit.traces.len(),
                circuit.vias.len()
            ),
        );
        cv.text(
            "F3",
            6.5,
            tx,
            tb_y + 96.0,
            &format!(
                "CONNS: {} | TPs: {} | MTG: {} | AMB: {:.0}C",
                circuit.connectors.len(),
                circuit.board.testpoints.len(),
                circuit.board.mounting_holes.len(),
                circuit.board.ambient_temp_c
            ),
        );

        cv.line(panel_x, tb_y + 104.0, PAGE_W - m2, tb_y + 104.0);
        cv.set_fill_rgb(0.30, 0.38, 0.48);
        cv.text(
            "F3",
            6.0,
            tx,
            tb_y + 116.0,
            &format!("source_sha256:       {src_short}..."),
        );
        cv.text(
            "F3",
            6.0,
            tx,
            tb_y + 127.0,
            &format!("sim_semantic_sha256: {sim_short}..."),
        );
        cv.set_fill_rgb(0.06, 0.09, 0.16);
        cv.text(
            "F4",
            6.5,
            tx,
            tb_y + 141.0,
            &format!("SHEET {sheet_num} OF 3 | ISO A4 LANDSCAPE | OPENCIRCUIT"),
        );
    }

    (
        m2 + 12.0,
        m2 + 12.0,
        panel_x - (m2 + 24.0),
        PAGE_H - m2 * 2.0 - 24.0,
        panel_x,
    )
}

fn pdf_schematic_pin_anchor(comp: &Component, pin_idx: usize, cx: f64, cy: f64) -> (f64, f64) {
    let pname = comp.pins.get(pin_idx).map(|p| p.name.as_str()).unwrap_or("");
    match comp.kind {
        ComponentKind::MosfetN | ComponentKind::MosfetP => match pname {
            "G" | "g" => (cx - 16.0, cy),
            "D" | "d" => (cx + 7.0, cy - 13.0),
            _ => (cx + 7.0, cy + 13.0),
        },
        ComponentKind::BjtNpn => match pname {
            "B" | "b" => (cx - 16.0, cy),
            "C" | "c" => (cx + 7.0, cy - 12.0),
            _ => (cx + 7.0, cy + 12.0),
        },
        ComponentKind::OpAmp
        | ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => match pname {
            "IN+" | "A" => (cx - 17.0, cy - 5.0),
            "IN-" | "B" => (cx - 17.0, cy + 5.0),
            _ => (cx + 17.0, cy),
        },
        ComponentKind::Ground => (cx, cy - 9.0),
        ComponentKind::Probe => (cx, cy),
        _ => {
            if pin_idx == 0 {
                (cx - 16.0, cy)
            } else {
                (cx + 16.0, cy)
            }
        }
    }
}

fn render_pdf_schematic_page(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    let mut cv = PdfCanvas::new();
    let (vx, vy, vw, vh, panel_x) = draw_iso_frame_and_title_block(
        &mut cv,
        circuit,
        snap,
        "OPENCIRCUIT | ELECTRICAL SCHEMATIC",
        1,
        (0.05, 0.29, 0.43),
        true,
    );

    // Coordinate mapping into schematic viewport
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
    let pad_x = 48.0;
    let pad_y = 44.0;
    let sx = |x: f64| vx + pad_x + ((x - min_x) / span_x) * (vw - pad_x * 2.0);
    let sy = |y: f64| vy + pad_y + ((y - min_y) / span_y) * (vh - pad_y * 2.0);

    // Collect pin anchors by net
    let mut net_pts: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    for comp in &circuit.components {
        let cx = sx(comp.position_mm.x);
        let cy = sy(comp.position_mm.y);
        for (i, pin) in comp.pins.iter().enumerate() {
            if !pin.net_name.trim().is_empty() {
                net_pts
                    .entry(pin.net_name.clone())
                    .or_default()
                    .push(pdf_schematic_pin_anchor(comp, i, cx, cy));
            }
        }
    }
    for conn in &circuit.connectors {
        let cx = sx(conn.position_mm.x);
        let cy = sy(conn.position_mm.y);
        let n = conn.pins.len();
        for (i, pin) in conn.pins.iter().enumerate() {
            if !pin.net.trim().is_empty() {
                let py = cy - ((n.saturating_sub(1)) as f64 * 5.5) + i as f64 * 11.0;
                net_pts.entry(pin.net.clone()).or_default().push((cx - 18.0, py));
            }
        }
    }

    // Orthogonal Manhattan wires + GND forks
    for net in &circuit.nets {
        let Some(pts) = net_pts.get(&net.name) else {
            continue;
        };
        if net.is_ground {
            cv.set_stroke_rgb(0.06, 0.09, 0.16);
            cv.set_line_width(0.9);
            for &(gx, gy) in pts {
                cv.line(gx, gy, gx, gy + 8.0);
                cv.line(gx - 5.5, gy + 8.0, gx + 5.5, gy + 8.0);
                cv.line(gx - 3.5, gy + 10.5, gx + 3.5, gy + 10.5);
                cv.line(gx - 1.5, gy + 13.0, gx + 1.5, gy + 13.0);
            }
            continue;
        }
        let (r, g, b) = net_rgb(net);
        cv.set_stroke_rgb(r, g, b);
        cv.set_fill_rgb(r, g, b);
        cv.set_line_width(if net.is_power_rail { 1.4 } else { 0.95 });
        let mut sorted = pts.clone();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        for pair in sorted.windows(2) {
            let (x1, y1) = pair[0];
            let (x2, y2) = pair[1];
            let mx = (x1 + x2) * 0.5;
            cv.polyline(&[(x1, y1), (mx, y1), (mx, y2), (x2, y2)]);
        }
        if sorted.len() >= 3 {
            for &(jx, jy) in sorted.iter().skip(1).take(sorted.len() - 2) {
                cv.circle(jx, jy, 2.0, true, false);
            }
        }
        if let Some(&(lx, ly)) = sorted.first() {
            let lbl: String = net.name.chars().take(14).collect();
            cv.text("F4", 5.8, lx + 2.0, ly - 5.0, &lbl);
        }
    }

    // Circuit symbols
    for comp in &circuit.components {
        let cx = sx(comp.position_mm.x);
        let cy = sy(comp.position_mm.y);
        let dnp = is_dnp(comp);
        if dnp {
            cv.set_stroke_rgb(0.86, 0.15, 0.15);
            cv.set_dash(2.5, 1.5);
        } else {
            cv.set_stroke_rgb(0.06, 0.09, 0.16);
            cv.set_dash(0.0, 0.0);
        }
        cv.set_line_width(1.1);
        cv.set_fill_rgb(1.0, 1.0, 1.0);

        match comp.kind {
            ComponentKind::Resistor => {
                cv.polyline(&[
                    (cx - 16.0, cy),
                    (cx - 10.0, cy),
                    (cx - 8.0, cy - 4.5),
                    (cx - 4.0, cy + 4.5),
                    (cx, cy - 4.5),
                    (cx + 4.0, cy + 4.5),
                    (cx + 8.0, cy - 4.5),
                    (cx + 10.0, cy),
                    (cx + 16.0, cy),
                ]);
            }
            ComponentKind::Capacitor => {
                cv.line(cx - 16.0, cy, cx - 3.0, cy);
                cv.line(cx - 3.0, cy - 8.0, cx - 3.0, cy + 8.0);
                cv.line(cx + 3.0, cy - 8.0, cx + 3.0, cy + 8.0);
                cv.line(cx + 3.0, cy, cx + 16.0, cy);
            }
            ComponentKind::Inductor => {
                cv.line(cx - 16.0, cy, cx - 9.0, cy);
                for k in 0..3 {
                    let bx = cx - 6.0 + k as f64 * 6.0;
                    cv.circle(bx, cy - 2.0, 3.0, false, true);
                }
                cv.line(cx + 9.0, cy, cx + 16.0, cy);
            }
            ComponentKind::Diode | ComponentKind::Led => {
                cv.line(cx - 16.0, cy, cx - 6.0, cy);
                cv.polygon(&[(cx - 6.0, cy - 6.0), (cx - 6.0, cy + 6.0), (cx + 6.0, cy)], true, true);
                cv.line(cx + 6.0, cy - 6.0, cx + 6.0, cy + 6.0);
                cv.line(cx + 6.0, cy, cx + 16.0, cy);
                if comp.kind == ComponentKind::Led {
                    cv.set_stroke_rgb(0.01, 0.52, 0.78);
                    cv.line(cx, cy - 8.0, cx + 5.0, cy - 13.0);
                    cv.line(cx + 4.0, cy - 6.0, cx + 9.0, cy - 11.0);
                }
            }
            ComponentKind::VoltageSource | ComponentKind::Clock | ComponentKind::CurrentSource => {
                cv.line(cx - 16.0, cy, cx - 10.0, cy);
                cv.line(cx + 10.0, cy, cx + 16.0, cy);
                cv.circle(cx, cy, 10.0, true, true);
                cv.set_fill_rgb(0.86, 0.15, 0.15);
                cv.text_centered("F4", 7.0, cx, cy + 2.5, if comp.kind == ComponentKind::Clock { "CLK" } else { "+/-" });
            }
            ComponentKind::MosfetN | ComponentKind::MosfetP | ComponentKind::BjtNpn => {
                cv.circle(cx + 1.0, cy, 11.0, true, true);
                cv.line(cx - 16.0, cy, cx - 4.0, cy);
                cv.line(cx - 4.0, cy - 7.5, cx - 4.0, cy + 7.5);
                cv.line(cx - 4.0, cy - 4.0, cx + 7.0, cy - 12.5);
                cv.line(cx - 4.0, cy + 4.0, cx + 7.0, cy + 12.5);
            }
            ComponentKind::OpAmp => {
                cv.polygon(
                    &[(cx - 11.0, cy - 11.0), (cx - 11.0, cy + 11.0), (cx + 12.0, cy)],
                    true,
                    true,
                );
                cv.line(cx - 17.0, cy - 5.0, cx - 11.0, cy - 5.0);
                cv.line(cx - 17.0, cy + 5.0, cx - 11.0, cy + 5.0);
                cv.line(cx + 12.0, cy, cx + 17.0, cy);
            }
            ComponentKind::Switch => {
                cv.line(cx - 16.0, cy, cx - 6.0, cy);
                cv.line(cx + 6.0, cy, cx + 16.0, cy);
                cv.circle(cx - 6.0, cy, 1.8, true, true);
                cv.circle(cx + 6.0, cy, 1.8, true, true);
                let by = if comp.params.state_active { cy - 1.0 } else { cy - 7.0 };
                cv.line(cx - 5.0, cy - 1.0, cx + 6.0, by);
            }
            ComponentKind::Ground => {
                cv.line(cx, cy - 9.0, cx, cy);
                cv.line(cx - 7.0, cy, cx + 7.0, cy);
                cv.line(cx - 4.0, cy + 3.0, cx + 4.0, cy + 3.0);
            }
            _ => {
                cv.rect(cx - 11.0, cy - 9.0, 22.0, 18.0, true, true);
                cv.line(cx - 17.0, cy - 5.0, cx - 11.0, cy - 5.0);
                cv.line(cx - 17.0, cy + 5.0, cx - 11.0, cy + 5.0);
                cv.line(cx + 11.0, cy, cx + 17.0, cy);
            }
        }
        cv.set_dash(0.0, 0.0);

        let ref_lbl = if dnp {
            format!("{} [DNP]", comp.id)
        } else {
            comp.id.clone()
        };
        if dnp {
            cv.set_fill_rgb(0.86, 0.15, 0.15);
        } else {
            cv.set_fill_rgb(0.06, 0.09, 0.16);
        }
        cv.text_centered("F4", 6.8, cx, cy - 13.5, &ref_lbl);
        cv.set_fill_rgb(0.30, 0.38, 0.48);
        cv.text_centered("F3", 5.8, cx, cy + 18.5, &comp.label);
    }

    // Connector J-blocks
    for conn in &circuit.connectors {
        let cx = sx(conn.position_mm.x);
        let cy = sy(conn.position_mm.y);
        let n = conn.pins.len().max(1);
        let h = (n as f64 * 11.0 + 10.0).max(20.0);
        let y0 = cy - h * 0.5;
        cv.set_fill_rgb(0.88, 0.95, 0.99);
        cv.set_stroke_rgb(0.01, 0.41, 0.63);
        cv.set_line_width(1.1);
        cv.rect(cx - 12.0, y0, 40.0, h, true, true);
        cv.set_fill_rgb(0.05, 0.29, 0.43);
        cv.text_centered("F4", 6.5, cx + 8.0, y0 - 3.5, &conn.id);
        for (i, pin) in conn.pins.iter().enumerate() {
            let py = cy - ((n.saturating_sub(1)) as f64 * 5.5) + i as f64 * 11.0;
            cv.line(cx - 18.0, py, cx - 12.0, py);
            let ptxt = format!("{}:{}", pin.pin, pin.net.chars().take(8).collect::<String>());
            cv.text("F3", 5.4, cx - 9.0, py + 2.0, &ptxt);
        }
    }

    // Right panel: Netlist Directory
    let px = panel_x + 8.0;
    let mut py = 44.0;
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text("F4", 7.5, px, py, &format!("NETLIST DIRECTORY ({} NETS)", circuit.nets.len()));
    py += 12.0;
    cv.set_fill_rgb(0.89, 0.91, 0.94);
    cv.rect(px, py - 8.5, 202.0, 11.5, true, false);
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text("F4", 6.0, px + 3.0, py, "CLS");
    cv.text("F4", 6.0, px + 32.0, py, "NET NAME");
    cv.text("F4", 6.0, px + 174.0, py, "PINS");
    py += 12.5;
    for (i, net) in circuit.nets.iter().take(26).enumerate() {
        let cls = if net.is_ground {
            "GND"
        } else if net.is_power_rail {
            "PWR"
        } else {
            "SIG"
        };
        let (r, g, b) = net_rgb(net);
        if i % 2 == 1 {
            cv.set_fill_rgb(0.97, 0.98, 0.99);
            cv.rect(px, py - 8.0, 202.0, 10.5, true, false);
        }
        cv.set_fill_rgb(r, g, b);
        cv.text("F4", 6.0, px + 3.0, py, cls);
        cv.set_fill_rgb(0.06, 0.09, 0.16);
        let n_trunc: String = net.name.chars().take(26).collect();
        cv.text("F3", 6.0, px + 32.0, py, &n_trunc);
        cv.set_fill_rgb(0.35, 0.43, 0.53);
        cv.text("F3", 6.0, px + 178.0, py, &net.connections.len().to_string());
        py += 11.0;
    }

    cv.ops
}

fn render_pdf_assembly_page(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    let mut cv = PdfCanvas::new();
    let (vx, vy, vw, vh, panel_x) = draw_iso_frame_and_title_block(
        &mut cv,
        circuit,
        snap,
        "OPENCIRCUIT | PCB ASSEMBLY DRAWING",
        2,
        (0.06, 0.09, 0.16),
        true,
    );

    let bw = circuit.board.width_mm.max(10.0);
    let bh = circuit.board.height_mm.max(10.0);
    let scale = (vw / (bw * 1.24)).min(vh / (bh * 1.24)).clamp(1.0, 11.0);
    let cx_pt = vx + vw * 0.5;
    let cy_pt = vy + vh * 0.5;
    let tx = |x_mm: f64| cx_pt + x_mm * scale;
    let ty = |y_mm: f64| cy_pt + y_mm * scale;

    // Board outline
    let bx0 = tx(-bw * 0.5);
    let by0 = ty(-bh * 0.5);
    let bw_pt = bw * scale;
    let bh_pt = bh * scale;
    cv.set_fill_rgb(0.95, 0.96, 0.98);
    cv.set_stroke_rgb(0.06, 0.09, 0.16);
    cv.set_line_width(1.6);
    if circuit.board.outline.len() >= 3 {
        let pts: Vec<(f64, f64)> = circuit
            .board
            .outline
            .iter()
            .map(|p| (tx(p[0]), ty(p[1])))
            .collect();
        cv.polygon(&pts, true, true);
    } else {
        cv.rect(bx0, by0, bw_pt, bh_pt, true, true);
    }

    // Dimension callouts
    cv.set_stroke_rgb(0.25, 0.33, 0.43);
    cv.set_line_width(0.6);
    let dt_y = by0 - 14.0;
    cv.line(bx0, dt_y, bx0 + bw_pt, dt_y);
    cv.line(bx0, by0, bx0, dt_y - 3.0);
    cv.line(bx0 + bw_pt, by0, bx0 + bw_pt, dt_y - 3.0);
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text_centered("F4", 7.2, cx_pt, dt_y - 3.0, &format!("{bw:.1} mm"));

    let dl_x = bx0 - 14.0;
    cv.line(dl_x, by0, dl_x, by0 + bh_pt);
    cv.line(bx0, by0, dl_x - 3.0, by0);
    cv.line(bx0, by0 + bh_pt, dl_x - 3.0, by0 + bh_pt);
    cv.text("F4", 6.8, (dl_x - 24.0).max(vx), cy_pt + 2.0, &format!("{bh:.1}mm"));

    // Cutouts & Keepouts
    for cut in &circuit.board.cutouts {
        cv.set_fill_rgb(0.88, 0.90, 0.93);
        cv.set_stroke_rgb(0.25, 0.33, 0.43);
        cv.set_line_width(0.9);
        cv.rect(
            tx(cut.center_mm.x - cut.width_mm * 0.5),
            ty(cut.center_mm.y - cut.height_mm * 0.5),
            cut.width_mm * scale,
            cut.height_mm * scale,
            true,
            true,
        );
    }
    for ko in &circuit.board.keepouts {
        cv.set_stroke_rgb(0.86, 0.15, 0.15);
        cv.set_dash(3.0, 2.0);
        cv.set_line_width(0.8);
        cv.rect(
            tx(ko.center_mm.x - ko.width_mm * 0.5),
            ty(ko.center_mm.y - ko.height_mm * 0.5),
            ko.width_mm * scale,
            ko.height_mm * scale,
            false,
            true,
        );
        cv.set_dash(0.0, 0.0);
    }

    // Copper traces (Bottom -> Inner2 -> Inner1 -> Top)
    for layer in [
        CopperLayer::Bottom,
        CopperLayer::Inner2,
        CopperLayer::Inner1,
        CopperLayer::Top,
    ] {
        let (r, g, b) = layer_rgb(layer);
        cv.set_stroke_rgb(r, g, b);
        for tr in circuit.traces.iter().filter(|t| t.layer == layer) {
            if tr.points_mm.len() < 2 {
                continue;
            }
            cv.set_line_width((tr.width_mm * scale).clamp(0.65, 4.0));
            let pts: Vec<(f64, f64)> = tr.points_mm.iter().map(|p| (tx(p.x), ty(p.y))).collect();
            cv.polyline(&pts);
        }
    }

    // Vias
    for via in &circuit.vias {
        let vx_p = tx(via.position_mm.x);
        let vy_p = ty(via.position_mm.y);
        let ro = (via.outer_diameter_mm * 0.5 * scale).clamp(1.3, 3.6);
        let ri = (via.drill_diameter_mm * 0.5 * scale).clamp(0.6, ro * 0.6);
        cv.set_fill_rgb(0.06, 0.46, 0.43);
        cv.circle(vx_p, vy_p, ro, true, false);
        cv.set_fill_rgb(1.0, 1.0, 1.0);
        cv.circle(vx_p, vy_p, ri, true, false);
    }

    // Mounting holes
    for mh in &circuit.board.mounting_holes {
        let mx = tx(mh.position_mm.x);
        let my = ty(mh.position_mm.y);
        let rp = (mh.pad_mm * 0.5 * scale).max(3.2);
        let rd = (mh.drill_mm * 0.5 * scale).max(1.8);
        cv.set_fill_rgb(0.92, 0.70, 0.03);
        cv.set_stroke_rgb(0.30, 0.38, 0.48);
        cv.set_line_width(0.7);
        cv.circle(mx, my, rp, true, true);
        cv.set_fill_rgb(1.0, 1.0, 1.0);
        cv.set_stroke_rgb(0.06, 0.09, 0.16);
        cv.circle(mx, my, rd, true, true);
    }

    // Components (courtyards + Pin-1 dot + RefDes + DNP mark)
    for comp in &circuit.components {
        let px = tx(comp.position_mm.x);
        let py = ty(comp.position_mm.y);
        let (hx_mm, hy_mm) = component_courtyard_half(comp);
        let hw = (hx_mm * scale).max(4.5);
        let hh = (hy_mm * scale).max(3.4);
        let dnp = is_dnp(comp);

        let rot = comp.rotation_deg.to_radians();
        let (sr, cr) = rot.sin_cos();
        let corners_local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
        let corners: Vec<(f64, f64)> = corners_local
            .iter()
            .map(|&(lx, ly)| (px + lx * cr - ly * sr, py + lx * sr + ly * cr))
            .collect();

        if dnp {
            cv.set_fill_rgb(1.0, 0.95, 0.95);
            cv.set_stroke_rgb(0.86, 0.15, 0.15);
            cv.set_dash(2.0, 1.5);
        } else {
            cv.set_fill_rgb(1.0, 1.0, 1.0);
            cv.set_stroke_rgb(0.06, 0.09, 0.16);
            cv.set_dash(0.0, 0.0);
        }
        cv.set_line_width(0.9);
        cv.polygon(&corners, true, true);
        cv.set_dash(0.0, 0.0);

        if dnp {
            cv.line(corners[0].0, corners[0].1, corners[2].0, corners[2].1);
            cv.line(corners[1].0, corners[1].1, corners[3].0, corners[3].1);
        }

        // Pin-1 dot
        let p1x = px + (-hw + 2.2) * cr - (-hh + 2.2) * sr;
        let p1y = py + (-hw + 2.2) * sr + (-hh + 2.2) * cr;
        cv.set_fill_rgb(0.06, 0.09, 0.16);
        cv.circle(p1x, p1y, 1.1, true, false);

        if dnp {
            cv.set_fill_rgb(0.86, 0.15, 0.15);
        } else {
            cv.set_fill_rgb(0.06, 0.09, 0.16);
        }
        cv.text_centered("F4", 6.2, px, py + 2.0, &comp.id);
    }

    // Connectors
    for conn in &circuit.connectors {
        let cx = tx(conn.position_mm.x);
        let cy = ty(conn.position_mm.y);
        let n = conn.pins.len().max(2) as f64;
        let pitch_pt = (conn.family.pitch_mm() * scale).max(3.2);
        // The pins run along Y at rotation 0, as in the copper, drill and 3D exports.
        let (row, across) = (n * pitch_pt + 4.0, (4.5 * scale).clamp(8.0, 20.0));
        let quarter_turn = (conn.rotation_deg.rem_euclid(180.0) - 90.0).abs() < 45.0;
        let (w, h) = if quarter_turn { (row, across) } else { (across, row) };
        cv.set_fill_rgb(0.88, 0.95, 0.99);
        cv.set_stroke_rgb(0.01, 0.41, 0.63);
        cv.set_line_width(1.1);
        cv.rect(cx - w * 0.5, cy - h * 0.5, w, h, true, true);
        cv.set_fill_rgb(0.01, 0.41, 0.63);
        cv.text_centered("F4", 6.0, cx, cy - h * 0.5 - 3.0, &conn.id);
    }

    // DFT Testpoints
    for tp in &circuit.board.testpoints {
        let px = tx(tp.position_mm.x);
        let py = ty(tp.position_mm.y);
        let r = (tp.diameter_mm * 0.5 * scale).clamp(2.2, 5.2);
        cv.set_fill_rgb(0.99, 0.94, 0.54);
        cv.set_stroke_rgb(0.63, 0.38, 0.03);
        cv.set_line_width(0.85);
        cv.circle(px, py, r, true, true);
        cv.set_fill_rgb(0.52, 0.30, 0.05);
        cv.text("F4", 5.5, px + r + 2.0, py + 2.0, &tp.id);
    }

    // Right panel: Layer Legend & Quick Assembly Summary
    let px = panel_x + 8.0;
    let mut py = 44.0;
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text("F4", 7.5, px, py, "COPPER & SYMBOL LEGEND");
    py += 14.0;
    let legend = [
        ((0.86, 0.15, 0.15), "Top Copper (L1)"),
        ((0.85, 0.47, 0.02), "Inner1 Plane / Signal"),
        ((0.49, 0.23, 0.93), "Inner2 Plane / Signal"),
        ((0.15, 0.39, 0.92), "Bottom Copper (L4)"),
        ((0.01, 0.41, 0.63), "Shrouded Board Connector"),
        ((0.79, 0.54, 0.02), "ENIG DFT Testpoint Pad"),
    ];
    for ((r, g, b), lbl) in legend {
        cv.set_fill_rgb(r, g, b);
        cv.rect(px, py - 5.5, 11.0, 6.0, true, false);
        cv.set_fill_rgb(0.20, 0.27, 0.35);
        cv.text("F3", 6.5, px + 16.0, py, lbl);
        py += 13.0;
    }

    py += 10.0;
    cv.set_stroke_rgb(0.80, 0.84, 0.89);
    cv.set_line_width(0.6);
    cv.line(panel_x, py, PAGE_W - 28.0, py);
    py += 16.0;
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text("F4", 7.5, px, py, "FABRICATION NOTES");
    py += 13.0;
    let notes = [
        format!("1. Board: {:.1} x {:.1} x {:.2} mm", bw, bh, circuit.board.thickness_mm),
        format!("2. Layers: {}L ({})", circuit.board.layer_count, circuit.board.style.display_name()),
        format!("3. Solder Mask: {}", circuit.board.solder_mask.display_name()),
        "4. Surface Finish: ENIG (2u\" Au / 120u\" Ni)".into(),
        "5. Origin (0,0) at mechanical board center.".into(),
        "6. Parts marked [DNP] are Do Not Populate.".into(),
        format!("7. Scale: {:.2} pt/mm (3rd Angle Projection)", scale),
    ];
    cv.set_fill_rgb(0.25, 0.33, 0.43);
    for note in notes {
        cv.text("F3", 6.2, px, py, &note);
        py += 11.5;
    }

    cv.ops
}

fn render_pdf_bom_and_provenance_page(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    let mut cv = PdfCanvas::new();
    let _ = draw_iso_frame_and_title_block(
        &mut cv,
        circuit,
        snap,
        "OPENCIRCUIT | BOM & PROVENANCE",
        3,
        (0.06, 0.09, 0.16),
        false,
    );

    let x0 = 40.0;
    let content_w = PAGE_W - 80.0;
    let bom = generate_bom(circuit);

    // Header banner
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.rect(x0, 38.0, content_w, 26.0, true, false);
    cv.set_fill_rgb(1.0, 1.0, 1.0);
    cv.text(
        "F4",
        9.5,
        x0 + 10.0,
        54.5,
        &format!(
            "OPENCIRCUIT MANUFACTURING BOM & CRYPTOGRAPHIC PROVENANCE  |  {} ({})",
            circuit.name, circuit.id
        ),
    );

    // Summary metrics bar
    cv.set_fill_rgb(0.95, 0.96, 0.98);
    cv.set_stroke_rgb(0.80, 0.84, 0.89);
    cv.set_line_width(0.6);
    cv.rect(x0, 70.0, content_w, 24.0, true, true);
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text(
        "F3",
        7.5,
        x0 + 10.0,
        85.0,
        &format!(
            "FITTED PARTS: {}   |   UNIQUE SKUs: {}   |   EST. BOM (1x): ${:.2}   |   EST. BOM (100x): ${:.2}   |   5pc PCB FAB: ${:.2}",
            bom.total_components,
            bom.unique_lines,
            bom.estimated_bom_cost_usd,
            bom.estimated_100pc_unit_usd,
            bom.pcb_fab_5pc_usd
        ),
    );

    // BOM Table Header
    let mut y = 112.0;
    cv.set_fill_rgb(0.88, 0.91, 0.95);
    cv.rect(x0, y - 10.0, content_w, 15.0, true, false);
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    let cols = [
        (x0 + 6.0, "QTY"),
        (x0 + 36.0, "DESIGNATORS"),
        (x0 + 152.0, "PART NUMBER"),
        (x0 + 270.0, "VALUE"),
        (x0 + 365.0, "FOOTPRINT"),
        (x0 + 465.0, "LCSC"),
        (x0 + 538.0, "DIGIKEY"),
        (x0 + 660.0, "UNIT 1x"),
        (x0 + 716.0, "EXT USD"),
    ];
    for (cx, hdr) in cols {
        cv.text("F4", 6.8, cx, y, hdr);
    }
    y += 15.0;

    for (idx, line) in bom.lines.iter().take(24).enumerate() {
        if idx % 2 == 1 {
            cv.set_fill_rgb(0.97, 0.98, 0.99);
            cv.rect(x0, y - 9.0, content_w, 13.0, true, false);
        }
        cv.set_fill_rgb(0.06, 0.09, 0.16);
        let refs: String = line.designators.join(" ").chars().take(22).collect();
        let mpn: String = line.part_number.chars().take(22).collect();
        let val: String = line.value.chars().take(18).collect();
        let fp: String = line.footprint.chars().take(18).collect();
        let lcsc: String = line.lcsc_part.chars().take(12).collect();
        let dk: String = line.digikey_part.chars().take(22).collect();
        cv.text("F3", 6.6, x0 + 6.0, y, &line.quantity.to_string());
        cv.text("F3", 6.6, x0 + 36.0, y, &refs);
        cv.text("F3", 6.6, x0 + 152.0, y, &mpn);
        cv.text("F3", 6.6, x0 + 270.0, y, &val);
        cv.text("F3", 6.6, x0 + 365.0, y, &fp);
        cv.text("F3", 6.6, x0 + 465.0, y, &lcsc);
        cv.text("F3", 6.6, x0 + 538.0, y, &dk);
        cv.text("F3", 6.6, x0 + 660.0, y, &format!("${:.3}", line.unit_cost_usd));
        cv.text("F3", 6.6, x0 + 716.0, y, &format!("${:.2}", line.extended_cost_usd));
        y += 13.0;
    }

    // Provenance & Stackup Sign-Off Box at bottom
    let box_y = 448.0;
    cv.set_fill_rgb(0.97, 0.98, 0.99);
    cv.set_stroke_rgb(0.06, 0.09, 0.16);
    cv.set_line_width(1.0);
    cv.rect(x0, box_y, content_w, 108.0, true, true);
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text("F4", 7.8, x0 + 10.0, box_y + 16.0, "RFC-8785 CANONICAL DESIGN PROVENANCE & FABRICATION SPECIFICATION");
    cv.set_line_width(0.5);
    cv.line(x0, box_y + 22.0, x0 + content_w, box_y + 22.0);
    cv.set_fill_rgb(0.18, 0.25, 0.34);
    cv.text("F3", 7.0, x0 + 10.0, box_y + 37.0, &format!("Canonical Schema:    {}", snap.schema));
    cv.text("F3", 7.0, x0 + 10.0, box_y + 50.0, &format!("source_sha256:       {}", snap.source_sha256));
    cv.text("F3", 7.0, x0 + 10.0, box_y + 63.0, &format!("sim_semantic_sha256: {}", snap.sim_semantic_sha256));
    cv.text(
        "F3",
        7.0,
        x0 + 10.0,
        box_y + 78.0,
        &format!(
            "Board Stackup:       {:.1} x {:.1} x {:.2} mm | {} Layers | {} | Mask: {} | Connectors: {} | Testpoints: {}",
            circuit.board.width_mm,
            circuit.board.height_mm,
            circuit.board.thickness_mm,
            circuit.board.layer_count,
            circuit.board.style.display_name(),
            circuit.board.solder_mask.display_name(),
            circuit.connectors.len(),
            circuit.board.testpoints.len()
        ),
    );
    cv.set_fill_rgb(0.06, 0.09, 0.16);
    cv.text(
        "F4",
        6.8,
        x0 + 10.0,
        box_y + 96.0,
        "SHEET 3 OF 3  |  GENERATED BY OPENCIRCUIT ENGINE  |  DETERMINISTIC ISO-32000 PDF 1.4 VECTOR PRINT PACK",
    );

    cv.ops
}

/// Generates a deterministic, self-contained 3-page ISO-32000 PDF 1.4 vector Print Pack:
/// - Page 1: IEEE/IEC Electrical Schematic
/// - Page 2: PCB Assembly & Fabrication Drawing
/// - Page 3: Executive Distributor BOM & RFC-8785 Provenance Sheet
pub fn export_print_pack_pdf(circuit: &Circuit) -> Vec<u8> {
    let snap = build_canonical_snapshot(circuit);
    export_print_pack_pdf_with_snapshot(circuit, &snap)
}

pub(crate) fn export_print_pack_pdf_with_snapshot(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> Vec<u8> {
    let streams = [
        render_pdf_schematic_page(circuit, snap),
        render_pdf_assembly_page(circuit, snap),
        render_pdf_bom_and_provenance_page(circuit, snap),
    ];

    // Object numbering:
    // 1: Catalog
    // 2: Pages
    // 3..=6: Type1 Fonts (F1=Helvetica, F2=Helvetica-Bold, F3=Courier, F4=Courier-Bold)
    // 7, 9, 11: Page 1..3
    // 8, 10, 12: Content Stream 1..3
    let mut objects: Vec<Vec<u8>> = Vec::with_capacity(12);
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(b"<< /Type /Pages /Kids [7 0 R 9 0 R 11 0 R] /Count 3 >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec());
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier-Bold >>".to_vec());

    for (idx, content) in streams.iter().enumerate() {
        let stream_obj_num = 8 + idx * 2;
        let page_dict = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W:.0} {PAGE_H:.0}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> >> /Contents {stream_obj_num} 0 R >>"
        );
        objects.push(page_dict.into_bytes());

        let mut stream_obj = Vec::with_capacity(content.len() + 64);
        let hdr = format!("<< /Length {} >>\nstream\n", content.len());
        stream_obj.extend_from_slice(hdr.as_bytes());
        stream_obj.extend_from_slice(content.as_bytes());
        stream_obj.extend_from_slice(b"endstream");
        objects.push(stream_obj);
    }

    let mut pdf: Vec<u8> = Vec::with_capacity(48 * 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets: Vec<usize> = Vec::with_capacity(objects.len() + 1);
    offsets.push(0);
    for (i, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        let obj_hdr = format!("{} 0 obj\n", i + 1);
        pdf.extend_from_slice(obj_hdr.as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    }

    let xref_offset = pdf.len();
    let xref_hdr = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    pdf.extend_from_slice(xref_hdr.as_bytes());
    for &off in offsets.iter().skip(1) {
        let entry = format!("{off:010} 00000 n \n");
        pdf.extend_from_slice(entry.as_bytes());
    }

    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    );
    pdf.extend_from_slice(trailer.as_bytes());
    pdf
}

use crate::theme;
use crate::tokens::*;
use egui::{Color32, Pos2, Rect, Stroke, Vec2 as EguiVec2};
use opencircuit_core::*;

/// The board drawn flat: copper in its layer's metal, brighter as its voltage rises, with a symbol on each part.
pub fn draw_schematic_canvas(
    ui: &mut egui::Ui,
    circuit: &Circuit,
    frame: &SimulationFrame,
    selected_id: &mut Option<String>,
) {
    let available = ui.available_size();
    let (rect, response) = ui.allocate_exact_size(available, egui::Sense::click());
    let painter = ui.painter_at(rect);

    // Crisp blueprint/dark CAD schematic canvas background
    painter.rect_filled(rect, 0.0, VOID);

    let bw = circuit.board.width_mm.max(40.0) as f32;
    let bh = circuit.board.height_mm.max(30.0) as f32;
    let scale = ((rect.width() - 60.0) / bw).min((rect.height() - 60.0) / bh).clamp(2.5, 16.0);
    let origin = rect.center();

    let to_screen = |mm: Vec2| -> Pos2 {
        Pos2::new(origin.x + mm.x as f32 * scale, origin.y + mm.y as f32 * scale)
    };

    // Subtle schematic grid (5mm pitch)
    let step = 5.0 * scale;
    if step >= 10.0 {
        let grid_col = PANEL;
        let mut gx = origin.x % step;
        while gx < rect.right() {
            if gx >= rect.left() {
                painter.line_segment([Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())], Stroke::new(1.0_f32, grid_col));
            }
            gx += step;
        }
        let mut gy = origin.y % step;
        while gy < rect.bottom() {
            if gy >= rect.top() {
                painter.line_segment([Pos2::new(rect.left(), gy), Pos2::new(rect.right(), gy)], Stroke::new(1.0_f32, grid_col));
            }
            gy += step;
        }
    }

    // Board boundary outline
    let b_min = to_screen(Vec2::new(-circuit.board.width_mm * 0.5, -circuit.board.height_mm * 0.5));
    let b_max = to_screen(Vec2::new(circuit.board.width_mm * 0.5, circuit.board.height_mm * 0.5));
    painter.rect_stroke(
        Rect::from_two_pos(b_min, b_max),
        4.0,
        Stroke::new(1.2_f32, EDGE),
        egui::StrokeKind::Middle,
    );

    // Draw routed traces colored by live node voltage!
    for trace in &circuit.traces {
        let v = frame
            .node_voltages_v
            .get(&trace.net_name)
            .copied()
            .unwrap_or(0.0);
        let level = 0.38 + 0.62 * (v.abs() / 12.0).clamp(0.0, 1.0) as f32;
        let wire_col = layer_colour(trace.layer).gamma_multiply(level);
        let width = if trace.layer == CopperLayer::Bottom { 1.6_f32 } else { 2.2_f32 };
        for seg in trace.points_mm.windows(2) {
            painter.line_segment(
                [to_screen(seg[0]), to_screen(seg[1])],
                Stroke::new(width, wire_col),
            );
        }
    }

    // Draw schematic symbols & handle click selection
    let clicked_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    let mut named: Vec<Rect> = Vec::new();
    for comp in &circuit.components {
        let center = to_screen(comp.position_mm);
        let is_selected = selected_id.as_deref() == Some(comp.id.as_str());
        let st = frame.component_states.get(&comp.id);
        let hit_r = (5.2 * scale).clamp(18.0, 42.0);
        let comp_rect = Rect::from_center_size(center, EguiVec2::splat(hit_r * 1.4));

        if let Some(pos) = clicked_pos {
            if comp_rect.contains(pos) {
                *selected_id = Some(comp.id.clone());
            }
        }

        // Pin junction dots
        for pin in &comp.pins {
            let wp = pin
                .local_position_mm
                .rotate_deg(comp.rotation_deg)
                .add(comp.position_mm);
            let sp = to_screen(wp);
            let v = frame.node_voltages_v.get(&pin.net_name).copied().unwrap_or(0.0);
            painter.circle_filled(sp, 3.2, if pin.net_name.eq_ignore_ascii_case("GND") || v.abs() < 0.05 { INK_3 } else { TIN });
        }

        let sym_col = if is_selected {
            INK
        } else {
            INK_2
        };
        let stroke = Stroke::new(if is_selected { 2.2_f32 } else { 1.6_f32 }, sym_col);
        let r = (3.0 * scale).clamp(9.0, 26.0);

        match comp.kind {
            ComponentKind::Resistor => {
                // Classic IEEE zig-zag resistor symbol
                let pts = [
                    Pos2::new(center.x - r, center.y),
                    Pos2::new(center.x - r * 0.65, center.y - r * 0.35),
                    Pos2::new(center.x - r * 0.35, center.y + r * 0.35),
                    Pos2::new(center.x, center.y - r * 0.35),
                    Pos2::new(center.x + r * 0.35, center.y + r * 0.35),
                    Pos2::new(center.x + r * 0.65, center.y - r * 0.35),
                    Pos2::new(center.x + r, center.y),
                ];
                painter.add(egui::Shape::line(pts.to_vec(), stroke));
            }
            ComponentKind::Capacitor => {
                let gap = r * 0.18;
                painter.line_segment([Pos2::new(center.x - r, center.y), Pos2::new(center.x - gap, center.y)], stroke);
                painter.line_segment([Pos2::new(center.x + gap, center.y), Pos2::new(center.x + r, center.y)], stroke);
                painter.line_segment([Pos2::new(center.x - gap, center.y - r * 0.55), Pos2::new(center.x - gap, center.y + r * 0.55)], stroke);
                painter.line_segment([Pos2::new(center.x + gap, center.y - r * 0.55), Pos2::new(center.x + gap, center.y + r * 0.55)], stroke);
            }
            ComponentKind::Inductor => {
                for i in 0..4 {
                    let cx = center.x - r * 0.75 + i as f32 * (r * 0.5);
                    painter.circle_stroke(Pos2::new(cx, center.y), r * 0.24, stroke);
                }
            }
            ComponentKind::Diode | ComponentKind::Led => {
                let tri = vec![
                    Pos2::new(center.x - r * 0.45, center.y - r * 0.45),
                    Pos2::new(center.x - r * 0.45, center.y + r * 0.45),
                    Pos2::new(center.x + r * 0.45, center.y),
                ];
                if comp.kind == ComponentKind::Led {
                    let lum = st.map(|s| s.luminance as f32).unwrap_or(0.0).clamp(0.0, 1.5);
                    let ec = comp.params.emission_color;
                    let fill = Color32::from_rgba_unmultiplied(
                        (ec.r * 255.0) as u8,
                        (ec.g * 255.0) as u8,
                        (ec.b * 255.0) as u8,
                        (45.0 + lum * 145.0).clamp(40.0, 235.0) as u8,
                    );
                    if lum > 0.1 {
                        painter.circle_filled(
                            center,
                            r * (0.85 + lum * 0.45),
                            Color32::from_rgba_unmultiplied(
                                (ec.r * 255.0) as u8,
                                (ec.g * 255.0) as u8,
                                (ec.b * 255.0) as u8,
                                (lum * 65.0).min(110.0) as u8,
                            ),
                        );
                    }
                    painter.add(egui::Shape::convex_polygon(tri.clone(), fill, stroke));
                } else {
                    painter.add(egui::Shape::convex_polygon(tri, PANEL, stroke));
                }
                painter.line_segment(
                    [
                        Pos2::new(center.x + r * 0.45, center.y - r * 0.45),
                        Pos2::new(center.x + r * 0.45, center.y + r * 0.45),
                    ],
                    stroke,
                );
            }
            ComponentKind::VoltageSource | ComponentKind::CurrentSource | ComponentKind::Clock => {
                painter.circle_filled(center, r * 0.72, PANEL);
                painter.circle_stroke(center, r * 0.72, stroke);
                let glyph = if comp.kind == ComponentKind::Clock {
                    "CLK"
                } else if comp.params.waveform == WaveformKind::Sine {
                    "~"
                } else {
                    "+/-"
                };
                painter.text(center, egui::Align2::CENTER_CENTER, glyph, theme::figures(TEXT_MICRO), sym_col);
            }
            ComponentKind::OpAmp => {
                let tri = vec![
                    Pos2::new(center.x - r * 0.75, center.y - r * 0.75),
                    Pos2::new(center.x - r * 0.75, center.y + r * 0.75),
                    Pos2::new(center.x + r * 0.85, center.y),
                ];
                painter.add(egui::Shape::convex_polygon(tri, PANEL, stroke));
                painter.text(
                    Pos2::new(center.x - r * 0.55, center.y - r * 0.3),
                    egui::Align2::LEFT_CENTER,
                    "+",
                    theme::figures(TEXT_MICRO),
                    sym_col,
                );
                painter.text(
                    Pos2::new(center.x - r * 0.55, center.y + r * 0.3),
                    egui::Align2::LEFT_CENTER,
                    "-",
                    theme::figures(TEXT_MICRO),
                    sym_col,
                );
            }
            _ => {
                let box_r = Rect::from_center_size(center, EguiVec2::new(r * 1.45, r * 1.15));
                painter.rect_filled(box_r, 0.0, PANEL);
                painter.rect_stroke(box_r, 0.0, stroke, egui::StrokeKind::Middle);
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    comp.kind.designator_prefix(),
                    theme::figures(TEXT_MICRO),
                    sym_col,
                );
            }
        }

        // The name, and the current through it once there is room. A name that would cover another is left out.
        let current = st.map_or(0.0, |s| s.current_a.abs() * 1000.0);
        let words = if is_selected || scale > 7.0 { format!("{}  {current:.0} mA", comp.id) } else { comp.id.clone() };
        let ink = if is_selected { INK } else { INK_2 };
        let galley = painter.layout_no_wrap(words, theme::figures(TEXT_MICRO), ink);
        let spot = Rect::from_center_size(Pos2::new(center.x, center.y - r * 0.92 - 10.0), galley.size());
        if is_selected || !named.iter().any(|n| n.intersects(spot)) {
            named.push(spot.expand(1.0));
            painter.galley(spot.min, galley, ink);
        }

        if is_selected {
            painter.rect_stroke(
                comp_rect,
                4.0,
                Stroke::new(1.5_f32, INK),
                egui::StrokeKind::Middle,
            );
        }
    }
}

fn layer_colour(layer: CopperLayer) -> Color32 {
    match layer {
        CopperLayer::Top => COPPER,
        CopperLayer::Inner1 => BRASS,
        CopperLayer::Inner2 => VERDIGRIS,
        CopperLayer::Bottom => COBALT,
    }
}

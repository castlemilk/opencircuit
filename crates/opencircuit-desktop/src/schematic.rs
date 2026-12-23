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

        painter.rect_filled(rect, 0.0, VOID);

    let bw = circuit.board.width_mm.max(40.0) as f32;
    let bh = circuit.board.height_mm.max(30.0) as f32;
    let scale = ((rect.width() - 60.0) / bw).min((rect.height() - 60.0) / bh).clamp(2.5, 16.0);
    let origin = rect.center();

    let to_screen = |mm: Vec2| -> Pos2 {
        Pos2::new(origin.x + mm.x as f32 * scale, origin.y + mm.y as f32 * scale)
    };

    // A dot every 5 mm.
    let step = 5.0 * scale;
    let (nx, ny) = ((rect.width() * 0.5 / step) as i32, (rect.height() * 0.5 / step) as i32);
    for x in -nx..=nx {
        for y in -ny..=ny {
            painter.rect_filled(Rect::from_center_size(origin + EguiVec2::new(x as f32, y as f32) * step, EguiVec2::splat(1.5)), 0.0, LINE);
        }
    }

    // Board boundary outline
    let b_min = to_screen(Vec2::new(-circuit.board.width_mm * 0.5, -circuit.board.height_mm * 0.5));
    let b_max = to_screen(Vec2::new(circuit.board.width_mm * 0.5, circuit.board.height_mm * 0.5));
    painter.add(egui::Shape::closed_line(theme::pin1(Rect::from_two_pos(b_min, b_max), 14.0), Stroke::new(1.0_f32, EDGE)));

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

        let ink = if is_selected { INK } else { INK_2 };
        let stroke = Stroke::new(if is_selected { 2.0_f32 } else { 1.5_f32 }, ink);
        let r = (3.0 * scale).clamp(9.0, 26.0);

        // A symbol lies along the line between its first two pins, so its leads meet the copper.
        let place = |i: usize| comp.pins.get(i).map(|p| to_screen(p.local_position_mm.rotate_deg(comp.rotation_deg).add(comp.position_mm)));
        let along = match (comp.pins.len(), place(0), place(1)) {
            (2, Some(a), Some(b)) if a.distance(b) > 1.0 => (b - a).normalized(),
            _ => EguiVec2::X,
        };
        let across = along.rot90();
        let at = |x: f32, y: f32| center + along * (x * r) + across * (y * r);
        let line = |pts: &[(f32, f32)]| {
            painter.add(egui::Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
        };
        let solid = |pts: &[(f32, f32)], fill: Color32| {
            painter.add(egui::Shape::convex_polygon(pts.iter().map(|&(x, y)| at(x, y)).collect(), fill, stroke));
        };
        // Clear the copper from behind the body, then run a lead from each pin to its edge.
        let clear = |half: f32, tall: f32| {
            let body = [(-half, -tall), (half, -tall), (half, tall), (-half, tall)].map(|(x, y)| at(x, y)).to_vec();
            painter.add(egui::Shape::convex_polygon(body, VOID, Stroke::NONE));
            if comp.pins.len() == 2 {
                for (pin, x) in [(place(0), -half), (place(1), half)] {
                    if let Some(p) = pin {
                        painter.line_segment([p, at(x, 0.0)], stroke);
                    }
                }
            }
        };

        match comp.kind {
            ComponentKind::Resistor => {
                clear(0.8, 0.42);
                line(&[(-0.8, 0.0), (-0.67, -0.36), (-0.4, 0.36), (-0.13, -0.36), (0.13, 0.36), (0.4, -0.36), (0.67, 0.36), (0.8, 0.0)]);
            }
            ComponentKind::Capacitor => {
                clear(0.16, 0.6);
                line(&[(-0.16, -0.6), (-0.16, 0.6)]);
                line(&[(0.16, -0.6), (0.16, 0.6)]);
            }
            ComponentKind::Inductor => {
                clear(0.8, 0.45);
                let turns: Vec<(f32, f32)> = (0..=32)
                    .map(|i| {
                        let q = i as f32 / 8.0;
                        let (n, a) = (q.floor().min(3.0), (q - q.floor().min(3.0)) * std::f32::consts::PI);
                        (-0.6 + n * 0.4 - 0.2 * a.cos(), -0.36 * a.sin())
                    })
                    .collect();
                line(&turns);
            }
            ComponentKind::Diode | ComponentKind::Led => {
                let e = comp.params.emission_color;
                let light = |a: f32| Color32::from_rgba_unmultiplied((e.r * 255.0) as u8, (e.g * 255.0) as u8, (e.b * 255.0) as u8, (a.clamp(0.0, 1.0) * 255.0) as u8);
                let lit = if comp.kind == ComponentKind::Led { st.map_or(0.0, |s| s.luminance as f32).clamp(0.0, 1.0) } else { 0.0 };
                clear(0.45, 0.5);
                if lit > 0.05 {
                    // A soft glow that fades out, not a disc.
                    let mut glow = egui::Mesh::default();
                    let far = r * (1.5 + lit);
                    glow.colored_vertex(center, light(0.42 * lit));
                    for i in 0..=40 {
                        glow.colored_vertex(center + EguiVec2::angled(i as f32 / 40.0 * std::f32::consts::TAU) * far, Color32::TRANSPARENT);
                    }
                    for i in 1..=40 {
                        glow.add_triangle(0, i, i + 1);
                    }
                    painter.add(egui::Shape::mesh(glow));
                }
                let fill = if comp.kind == ComponentKind::Led { light(0.22 + 0.78 * lit) } else { VOID };
                solid(&[(-0.45, -0.48), (0.45, 0.0), (-0.45, 0.48)], fill);
                line(&[(0.45, -0.48), (0.45, 0.48)]);
                if comp.kind == ComponentKind::Led {
                    for x in [-0.05, 0.3] {
                        line(&[(x, -0.55), (x + 0.32, -0.92)]);
                        line(&[(x + 0.12, -0.9), (x + 0.32, -0.92), (x + 0.32, -0.7)]);
                    }
                }
            }
            ComponentKind::VoltageSource | ComponentKind::CurrentSource | ComponentKind::Clock => {
                clear(0.72, 0.4);
                painter.circle(center, r * 0.72, VOID, stroke);
                let up = |pts: &[(f32, f32)]| {
                    painter.add(egui::Shape::line(pts.iter().map(|&(x, y)| center + EguiVec2::new(x, y) * r).collect(), stroke));
                };
                if comp.kind == ComponentKind::Clock {
                    up(&[(-0.42, 0.2), (-0.21, 0.2), (-0.21, -0.2), (0.07, -0.2), (0.07, 0.2), (0.28, 0.2), (0.28, -0.2), (0.42, -0.2)]);
                } else if comp.params.waveform == WaveformKind::Sine {
                    up(&(0..=16).map(|i| { let q = i as f32 / 16.0; (-0.4 + 0.8 * q, -0.24 * (q * std::f32::consts::TAU).sin()) }).collect::<Vec<_>>());
                } else {
                    up(&[(-0.18, -0.28), (0.18, -0.28)]);
                    up(&[(0.0, -0.46), (0.0, -0.1)]);
                    up(&[(-0.18, 0.32), (0.18, 0.32)]);
                }
            }
            ComponentKind::MosfetN | ComponentKind::MosfetP => {
                painter.circle(center, r * 0.95, VOID, stroke);
                line(&[(-0.95, 0.0), (-0.42, 0.0)]);
                line(&[(-0.42, -0.42), (-0.42, 0.42)]);
                for y in [-0.42, 0.0, 0.42] {
                    line(&[(-0.24, y - 0.16), (-0.24, y + 0.16)]);
                }
                line(&[(-0.24, -0.42), (0.3, -0.42), (0.3, -0.9)]);
                line(&[(-0.24, 0.42), (0.3, 0.42), (0.3, 0.9)]);
                line(&[(-0.24, 0.0), (0.3, 0.0), (0.3, 0.42)]);
                let tip = if comp.kind == ComponentKind::MosfetN { -0.18 } else { 0.24 };
                let tail = if comp.kind == ComponentKind::MosfetN { 0.08 } else { -0.02 };
                painter.add(egui::Shape::convex_polygon(vec![at(tip, 0.0), at(tail, -0.15), at(tail, 0.15)], ink, Stroke::NONE));
            }
            ComponentKind::BjtNpn => {
                painter.circle(center, r * 0.95, VOID, stroke);
                line(&[(-0.95, 0.0), (-0.3, 0.0)]);
                line(&[(-0.3, -0.45), (-0.3, 0.45)]);
                line(&[(-0.3, -0.18), (0.3, -0.5), (0.3, -0.9)]);
                line(&[(-0.3, 0.18), (0.3, 0.5), (0.3, 0.9)]);
                painter.add(egui::Shape::convex_polygon(vec![at(0.3, 0.5), at(0.02, 0.48), at(0.14, 0.24)], ink, Stroke::NONE));
            }
            ComponentKind::OpAmp => {
                solid(&[(-0.75, -0.8), (0.85, 0.0), (-0.75, 0.8)], VOID);
                line(&[(-0.6, -0.36), (-0.36, -0.36)]);
                line(&[(-0.48, -0.48), (-0.48, -0.24)]);
                line(&[(-0.6, 0.36), (-0.36, 0.36)]);
            }
            _ => {
                // Everything else is a block with pin 1 cut from its corner and its own icon inside.
                let block = Rect::from_center_size(center, EguiVec2::new(r * 1.7, r * 1.4));
                theme::fill_pin1(&painter, block, r * 0.3, VOID);
                painter.add(egui::Shape::closed_line(theme::pin1(block, r * 0.3), stroke));
                theme::draw_icon(&painter, theme::icon_for(comp.kind), Rect::from_center_size(center, EguiVec2::splat((r * 1.0).max(12.0))), ink);
            }
        }

        // The name, and the current through it once there is room. A name that would cover another is left out.
        let current = st.map_or(0.0, |s| s.current_a.abs() * 1000.0);
        let words = if is_selected || scale > 7.0 { format!("{}  {current:.0} mA", comp.id) } else { comp.id.clone() };
        let ink = if is_selected { INK } else { INK_2 };
        let galley = painter.layout_no_wrap(words, theme::figures(TEXT_MICRO), ink);
        let spot = Rect::from_center_size(Pos2::new(center.x, center.y - r * if is_selected { 1.45 } else { 1.05 } - 11.0), galley.size());
        if is_selected || !named.iter().any(|n| n.intersects(spot)) {
            named.push(spot.expand(1.0));
            // The name stands clear of any copper that runs under it.
            painter.rect_filled(spot.expand2(EguiVec2::new(4.0, 1.0)), 0.0, VOID.gamma_multiply(0.88));
            painter.galley(spot.min, galley, ink);
        }

        if is_selected {
            // Corner marks, so the box doesn't read as part of the circuit.
            let b = Rect::from_center_size(center, EguiVec2::splat(r * 2.9));
            for (c, x, y) in [(b.left_top(), 1.0, 1.0), (b.right_top(), -1.0, 1.0), (b.left_bottom(), 1.0, -1.0), (b.right_bottom(), -1.0, -1.0)] {
                painter.add(egui::Shape::line(vec![c + EguiVec2::new(9.0 * x, 0.0), c, c + EguiVec2::new(0.0, 9.0 * y)], Stroke::new(1.5_f32, INK)));
            }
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

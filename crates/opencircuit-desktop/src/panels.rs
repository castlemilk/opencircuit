//! Every bar and panel around the board. The state and the engine calls live in the parent module.
use super::*;
use crate::icons;
use crate::theme::{self, Cell, Weight};
use egui::{pos2, vec2, Align, Align2, Layout, Margin, Ui};

const EDGE_PAD: i8 = 14;

/// "Voltage Source" reads better as "Voltage source"; "LED" and "NPN BJT" stay as they are.
pub(super) fn sentence(name: &str) -> String {
    let mut words = name.split(' ');
    let first = words.next().unwrap_or("").to_string();
    words.fold(first, |line, w| {
        let shout = w.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase);
        format!("{line} {}", if shout { w.to_string() } else { w.to_lowercase() })
    })
}

fn amps(a: f64) -> String {
    let a = a.abs();
    if a >= 1.0 {
        format!("{a:.2} A")
    } else if a >= 1e-3 {
        format!("{:.1} mA", a * 1e3)
    } else {
        format!("{:.0} µA", a * 1e6)
    }
}

fn bar(fill: Color32, pad: i8) -> egui::Frame {
    egui::Frame::NONE.fill(fill).inner_margin(Margin::symmetric(pad, 0))
}

pub(super) enum BoardFile {
    SchematicSheet,
    AssemblySheet,
    PrintPack,
    KicadSchematic,
    KicadBoard,
    SpiceBlock,
    PartsList,
}

pub(super) enum SystemFile {
    Step,
    Spice,
    SignOff,
    Release,
}

impl OpenCircuitApp {
    /// The colour a net wears everywhere: its scope trace, its swatch in the list and its readout.
    pub(super) fn channel_colour(&self, net: &str) -> Option<Color32> {
        self.probed_nets.iter().position(|n| n == net).map(|i| NETS[i % NETS.len()])
    }

    pub(super) fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar").exact_height(BAR).frame(bar(GROUND, EDGE_PAD)).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_1;
                let (mark, r) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                let closed = ui.ctx().animate_bool_with_time(r.id, self.running || r.hovered(), 0.32);
                theme::draw_mark(ui.painter(), mark, INK, closed);
                ui.add_space(SPACE_2);
                ui.label(RichText::new("OpenCircuit").font(theme::strong(TEXT_BODY)).color(INK));
                ui.add_space(SPACE_4);

                let presets = list_presets();
                let open = presets.iter().find(|p| p.id == self.active_preset).map_or(self.circuit.name.as_str(), |p| p.name).replace(" → ", " to ");
                egui::ComboBox::from_id_salt("board_menu").selected_text(open).width(268.0).truncate().show_ui(ui, |ui| {
                    for p in &presets {
                        if ui.selectable_label(self.active_preset == p.id, p.name.replace(" → ", " to ")).clicked() {
                            if let Some(c) = load_preset(p.id) {
                                self.load_new_circuit(c, Some(p.id));
                            }
                        }
                    }
                });
                ui.add_space(SPACE_3);

                let (icon, says) = if self.running { (icons::PAUSE, "Pause") } else { (icons::PLAY, "Run") };
                if theme::icon_button(ui, icon, says, self.running).clicked() {
                    self.running = !self.running;
                }
                if theme::icon_button(ui, icons::STEP, "Step once", false).clicked() {
                    let f = self.simulator.step(self.sim_config.time_step_s);
                    self.push_scope_sample(&f);
                    self.mesh_dirty = true;
                }
                if theme::icon_button(ui, icons::RESET, "Start again from zero", false).clicked() {
                    self.simulator.reset();
                    let _ = self.simulator.solve_dc_operating_point();
                    self.scope_history.clear();
                    self.mesh_dirty = true;
                }
                ui.add(egui::DragValue::new(&mut self.sim_speed).range(0.1..=3.0).speed(0.02).max_decimals(1).min_decimals(1).suffix("×")).on_hover_text("Speed. Drag to change it.");

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_2;
                    if theme::button(ui, None, "Check board", Weight::Main).clicked() {
                        self.bottom_tab = BottomTab::DrcErc;
                    }
                    if theme::button(ui, Some(icons::ROUTE), "Route", Weight::Plain).on_hover_text("Draw every connection again").clicked() {
                        autoroute_board(&mut self.circuit);
                        self.simulator.update_circuit(self.circuit.clone());
                        self.mesh_dirty = true;
                        self.status_toast = format!("Routed: {} traces and {} vias. Check the board before you use them.", self.circuit.traces.len(), self.circuit.vias.len());
                    }
                    if theme::button(ui, Some(icons::ALIGN), "Place", Weight::Plain).on_hover_text("Move parts closer to what they connect to, then route again").clicked() {
                        self.place_parts();
                    }
                    let room = ui.available_width();
                    if room > 230.0 {
                        ui.add_space(SPACE_4);
                        let f = self.simulator.last_frame();
                        let hot = f.peak_temperature_c;
                        let heat = if hot > 85.0 { FAULT } else if hot > 60.0 { CAUTION } else { INK };
                        let figures = [("Hottest", format!("{hot:.1}"), "°C", heat), ("Power", format!("{:.2}", f.total_power_w), "W", INK), ("Time", format!("{:.2}", f.time_s), "s", INK)];
                        for (i, (label, value, unit, colour)) in figures.into_iter().enumerate() {
                            if i == 2 && room < 310.0 {
                                continue;
                            }
                            theme::readout(ui, 78.0, label, &value, unit, colour);
                        }
                    }
                });
            });
        });
    }

    fn place_parts(&mut self) {
        let frame = self.simulator.last_frame().clone();
        let m = optimize_placement(&mut self.circuit, PlacementStrategy::SignalFlow, Some(&frame));
        self.simulator.update_circuit(self.circuit.clone());
        self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
        self.mesh_dirty = true;
        self.status_toast = format!(
            "Placed: wire length went from {:.0} to {:.0} mm, with {} overlaps and {} traces",
            m.wirelength_before_mm, m.wirelength_after_mm, m.overlaps_after, m.trace_count
        );
    }

    pub(super) fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar").exact_height(26.0).frame(bar(GROUND, EDGE_PAD)).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new(&self.status_toast).font(theme::face(TEXT_SMALL)).color(INK_2));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_4;
                    theme::note(ui, &self.server_status);
                    let b = &self.circuit.board;
                    for t in [format!("{:.0} × {:.0} mm", b.width_mm, b.height_mm), format!("{} nets", self.circuit.nets.len()), format!("{} parts", self.circuit.components.len())] {
                        ui.label(RichText::new(t).font(theme::figures(TEXT_MICRO)).color(INK_3));
                    }
                });
            });
        });
    }

    pub(super) fn left_rail(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("left_rail").default_width(272.0).width_range(232.0..=380.0).frame(bar(PANEL, EDGE_PAD)).show(ctx, |ui| {
            ui.add_space(SPACE_1);
            theme::head(ui, "Add a part", None);
            let kinds = ComponentKind::all_placeable();
            let across = ((ui.available_width() + 1.0) / 31.0).floor().max(4.0) as usize;
            let mut add = None;
            for line in kinds.chunks(across) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for &kind in line {
                        if theme::icon_button(ui, theme::icon_for(kind), &sentence(kind.display_name()), false).clicked() {
                            add = Some(kind);
                        }
                    }
                });
            }
            if let Some(kind) = add {
                self.add_new_component(kind);
            }
            theme::rule(ui);

            theme::head(ui, "Parts", Some(self.circuit.components.len()));
            let frame = self.simulator.last_frame().clone();
            let share = ui.available_height() * 0.56;
            let mut pick = None;
            egui::ScrollArea::vertical().id_salt("parts_scroll").max_height(share).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for c in &self.circuit.components {
                    let on = self.selected_component.as_deref() == Some(c.id.as_str());
                    let state = frame.component_states.get(&c.id);
                    let hot = state.is_some_and(|s| s.thermal_warning);
                    let (current, heat) = state.map(|s| (amps(s.current_a), format!("{:.0}°", s.temperature_c))).unwrap_or_default();
                    let value: String = c.label.chars().take(11).collect();
                    let r = theme::row(
                        ui,
                        on,
                        &format!("{} {}", c.id, c.label),
                        &[
                            Cell { x: 0.0, right: false, text: &c.id, colour: INK, figures: true },
                            Cell { x: 0.24, right: false, text: &value, colour: INK_2, figures: true },
                            Cell { x: 0.83, right: true, text: &current, colour: INK_2, figures: true },
                            Cell { x: 1.0, right: true, text: &heat, colour: if hot { CAUTION } else { INK_3 }, figures: true },
                        ],
                    );
                    let r = if hot { r.on_hover_text("Close to its temperature limit") } else { r };
                    if r.clicked() {
                        pick = Some(c.id.clone());
                    }
                }
            });
            if pick.is_some() {
                self.selected_component = pick;
                self.mesh_dirty = true;
            }
            theme::rule(ui);

            let nets: Vec<String> = self.circuit.nets.iter().filter(|n| !n.is_ground).map(|n| n.name.clone()).collect();
            theme::head(ui, "Nets", Some(nets.len()));
            egui::ScrollArea::vertical().id_salt("nets_scroll").auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for net in &nets {
                    let volts = frame.node_voltages_v.get(net).copied().unwrap_or(0.0);
                    let lit = self.render_settings.highlighted_net.as_deref() == Some(net.as_str());
                    let colour = self.channel_colour(net);
                    let figure = format!("{volts:+.2} V");
                    let r = theme::row(
                        ui,
                        lit,
                        net,
                        &[
                            Cell { x: 0.11, right: false, text: net, colour: if colour.is_some() { INK } else { INK_2 }, figures: true },
                            Cell { x: 1.0, right: true, text: &figure, colour: INK_2, figures: true },
                        ],
                    )
                    .on_hover_text("Light this net on the board");
                    let spot = Rect::from_center_size(pos2(r.rect.left() + 7.0, r.rect.center().y), vec2(20.0, 22.0));
                    let probe = ui.interact(spot, r.id.with("probe"), egui::Sense::click()).on_hover_text(if colour.is_some() { "Take it off the scope" } else { "Show it on the scope" });
                    let sw = Rect::from_center_size(spot.center(), vec2(10.0, 10.0));
                    match colour {
                        Some(c) => drop(ui.painter().rect_filled(sw, 0.0, c)),
                        None => drop(ui.painter().rect_stroke(sw, 0.0, Stroke::new(1.0_f32, if lit { ON_INK } else if probe.hovered() { INK } else { EDGE }), egui::StrokeKind::Inside)),
                    }
                    if probe.clicked() {
                        if !self.probed_nets.remove(net) {
                            self.probed_nets.insert(net.clone());
                        }
                    } else if r.clicked() {
                        self.render_settings.highlighted_net = (!lit).then(|| net.clone());
                        self.mesh_dirty = true;
                    }
                }
            });
        });
    }

    pub(super) fn inspector(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("inspector").default_width(300.0).width_range(268.0..=400.0).frame(bar(PANEL, 0)).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::NONE.inner_margin(Margin::symmetric(EDGE_PAD, 4)).show(ui, |ui| {
                    self.part_editor(ui);
                    theme::rule(ui);
                    self.board_look(ui);
                });
            });
        });
    }

    fn part_editor(&mut self, ui: &mut Ui) {
        let mut edited = false;
        let mut remove = None;
        let Some(id) = self.selected_component.clone() else {
            theme::head(ui, "No part selected", None);
            theme::note(ui, "Click a part on the board, or pick one from the list.");
            return;
        };
        let state = self.simulator.last_frame().component_states.get(&id).cloned();
        if let Some(c) = self.circuit.component_mut(&id) {
            ui.add_space(SPACE_2);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&c.id).font(theme::strong(20.0)).color(INK));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), egui::Sense::hover());
                    theme::draw_icon(ui.painter(), theme::icon_for(c.kind), rect, INK_2);
                });
            });
            let of = c.metadata.get("module_instance").map(|m| format!(", in {m}")).unwrap_or_default();
            ui.label(RichText::new(format!("{}, {}{of}", sentence(c.kind.display_name()), c.part_number)).font(theme::face(TEXT_SMALL)).color(INK_2));

            if let Some(s) = state {
                ui.add_space(SPACE_2);
                let width = (ui.available_width() - SPACE_2) * 0.5;
                let mut figures = vec![
                    ("Across it", format!("{:+.3}", s.voltage_drop_v), "V", INK),
                    ("Through it", format!("{:+.2}", s.current_a * 1000.0), "mA", INK),
                    ("Power", format!("{:.1}", s.power_w * 1000.0), "mW", INK),
                    ("Temperature", format!("{:.1}", s.temperature_c), "°C", if s.thermal_warning { CAUTION } else { INK }),
                ];
                if c.kind == ComponentKind::Led {
                    figures.push(("Brightness", format!("{:.0}", s.luminance * 100.0), "%", INK));
                }
                if s.logic_output != LogicLevel::Undefined {
                    figures.push(("Output", format!("{:?}", s.logic_output), "", INK));
                }
                for pair in figures.chunks(2) {
                    ui.horizontal(|ui| {
                        for (label, value, unit, colour) in pair {
                            theme::readout(ui, width, label, value, unit, *colour);
                        }
                    });
                }
                if s.thermal_warning {
                    ui.label(RichText::new("Close to its temperature limit").font(theme::face(TEXT_SMALL)).color(CAUTION));
                }
            }

            ui.add_space(SPACE_2);
            edited |= theme::field(ui, "Label", |ui| theme::text_field(ui, &mut c.label, 0.0).changed());
            let unit = c.kind.primary_unit();
            if !unit.is_empty() {
                let speed = (c.params.primary_value.abs() * 0.02).max(0.01);
                let name = match unit {
                    "Vf" => "Forward drop",
                    "Vth" => "Threshold",
                    "R_on" => "On resistance",
                    "Vdd" => "Supply",
                    "β" | "Av" => "Gain",
                    _ => "Value",
                };
                let tail = match unit {
                    "Vf" | "Vth" | "Vdd" => " V",
                    "R_on" => " Ω",
                    "β" | "Av" => "",
                    "Ω" => " Ω",
                    "F" => " F",
                    "H" => " H",
                    "A" => " A",
                    _ => " V",
                };
                edited |= theme::field(ui, name, |ui| ui.add(egui::DragValue::new(&mut c.params.primary_value).speed(speed).suffix(tail)).changed());
            }
            if matches!(c.kind, ComponentKind::VoltageSource | ComponentKind::Clock) {
                edited |= theme::field(ui, "Frequency", |ui| ui.add(egui::DragValue::new(&mut c.params.secondary_value).range(0.0..=100_000.0).speed(0.2).suffix(" Hz")).changed());
                let mut duty = c.params.duty_cycle as f32;
                if theme::fader(ui, &mut duty, 0.05..=0.95, "On for") {
                    c.params.duty_cycle = duty as _;
                    edited = true;
                }
            }
            if c.kind == ComponentKind::Switch {
                edited |= theme::switch(ui, &mut c.params.state_active, "Closed", "", None);
            }
            if c.kind == ComponentKind::Led {
                let e = c.params.emission_color;
                let mut rgb = [e.r, e.g, e.b];
                if theme::field(ui, "Light", |ui| ui.color_edit_button_rgb(&mut rgb).changed()) {
                    c.params.emission_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                    edited = true;
                }
            }
            edited |= theme::field(ui, "Position", |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_1;
                let mut moved = ui.add(egui::DragValue::new(&mut c.position_mm.x).speed(0.5).max_decimals(2).prefix("x ")).changed();
                moved |= ui.add(egui::DragValue::new(&mut c.position_mm.y).speed(0.5).max_decimals(2).prefix("y ")).changed();
                if theme::icon_button(ui, icons::ROTATE, "Turn a quarter", false).clicked() {
                    c.rotation_deg = (c.rotation_deg + 90.0) % 360.0;
                    moved = true;
                }
                moved
            });

            ui.add_space(SPACE_1);
            theme::head(ui, "Pins", Some(c.pins.len()));
            for pin in &mut c.pins {
                edited |= theme::field(ui, &pin.name, |ui| theme::text_field(ui, &mut pin.net_name, 0.0).changed());
            }
            ui.add_space(SPACE_1);
            if theme::button(ui, Some(icons::CLOSE), "Remove this part", Weight::Bare).clicked() {
                remove = Some(id.clone());
            }
        }
        if let Some(gone) = remove {
            self.circuit.components.retain(|c| c.id != gone);
            self.selected_component = None;
            edited = true;
        }
        if edited {
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
            self.mesh_dirty = true;
        }
    }

    fn board_look(&mut self, ui: &mut Ui) {
        theme::head(ui, "Copper", None);
        let b = &self.circuit.board;
        let count = |l: CopperLayer| self.circuit.traces.iter().filter(|t| t.layer == l).count();
        let plane = |l: CopperLayer, spare: &str| b.layer_stackup.iter().find(|x| x.name == l).and_then(|x| x.net.clone()).unwrap_or_else(|| spare.to_string());
        let rows = [
            ("Top copper".to_string(), count(CopperLayer::Top), COPPER),
            (format!("Inner 1, {}", plane(CopperLayer::Inner1, "GND")), count(CopperLayer::Inner1), BRASS),
            (format!("Inner 2, {}", plane(CopperLayer::Inner2, "PWR")), count(CopperLayer::Inner2), VERDIGRIS),
            ("Bottom copper".to_string(), count(CopperLayer::Bottom), COBALT),
        ];
        let s = &mut self.render_settings;
        let mut changed = false;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let on = [&mut s.show_top_copper, &mut s.show_inner1_copper, &mut s.show_inner2_copper, &mut s.show_bottom_copper];
            for (flag, (words, n, metal)) in on.into_iter().zip(&rows) {
                changed |= theme::switch(ui, flag, words, &n.to_string(), Some(*metal));
            }
            changed |= theme::fader(ui, &mut s.layer_explode, 0.0..=1.0, "Pull apart");
        });

        theme::rule(ui);
        theme::head(ui, "Look", None);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            changed |= theme::switch(ui, &mut s.show_components, "Parts", "", None);
            theme::switch(ui, &mut self.show_3d_labels, "Names on the board", "", None);
            theme::switch(ui, &mut s.show_grid, "Floor grid", "", None);
            theme::switch(ui, &mut s.show_current_flow, "Moving current", "", None);
            theme::fader(ui, &mut s.current_flow_intensity, 0.0..=2.5, "Flow");
            theme::switch(ui, &mut s.show_thermal_overlay, "Heat over the board", "", None);
            theme::fader(ui, &mut s.thermal_blend, 0.0..=1.0, "Heat");
            theme::fader(ui, &mut s.bloom_intensity, 0.0..=2.0, "Glow");
            theme::fader(ui, &mut s.exposure, 0.5..=2.2, "Exposure");
            let mut gallery = s.stage == RenderStage::Gallery;
            if theme::switch(ui, &mut gallery, "White room", "", None) {
                s.stage = if gallery { RenderStage::Gallery } else { RenderStage::Obsidian };
            }
        });
        ui.add_space(SPACE_2);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_1;
            for &mask in SolderMaskColor::all() {
                let [r, g, b] = mask.albedo_rgb().map(|v| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8);
                let on = self.circuit.board.solder_mask == mask;
                let (rect, resp) = ui.allocate_exact_size(vec2(CONTROL, CONTROL), egui::Sense::click());
                theme::fill_pin1(ui.painter(), rect.shrink(3.0), 5.0, Color32::from_rgb(r, g, b));
                let edge = if on { INK } else if resp.hovered() { INK_3 } else { EDGE };
                ui.painter().add(egui::Shape::closed_line(theme::pin1(rect.shrink(if on { 1.0 } else { 3.0 }), 6.0), Stroke::new(if on { 2.0_f32 } else { 1.0_f32 }, edge)));
                if resp.on_hover_text(sentence(mask.display_name())).clicked() {
                    self.circuit.board.solder_mask = mask;
                    changed = true;
                }
            }
        });
        self.mesh_dirty |= changed;

        theme::rule(ui);
        theme::head(ui, "Server", None);
        theme::note(ui, "Shares this board and its lab notes with the web studio.");
        theme::text_field(ui, &mut self.server_url, 0.0);
        if theme::button(ui, Some(icons::EXPORT), "Send this board", Weight::Plain).clicked() {
            self.sync_push_to_connect_server();
        }
        ui.add_space(SPACE_4);
    }

    pub(super) fn view_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("view_bar").exact_height(44.0).frame(bar(VOID, 10)).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                self.fit_camera |= theme::segments(
                    ui,
                    &mut self.viewport_tab,
                    &[
                        (ViewportTab::Hardware3D, icons::BOARD, "Board"),
                        (ViewportTab::Schematic2D, icons::SCHEMATIC, "Schematic"),
                        (ViewportTab::Split, icons::SPLIT, "Both"),
                    ],
                    ui.available_width() < 620.0,
                );
                if self.viewport_tab == ViewportTab::Schematic2D {
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if theme::icon_button(ui, icons::SPOT, "Low angle", false).clicked() {
                        self.look_from(OrbitCamera::preset_low_hero());
                    }
                    if theme::icon_button(ui, icons::GRID, "From above", false).clicked() {
                        self.look_from(OrbitCamera::preset_top());
                    }
                    if theme::icon_button(ui, icons::FIT, "Fit the board", false).clicked() {
                        self.fit_camera = true;
                    }
                    ui.add_space(SPACE_2);
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), CONTROL), Layout::right_to_left(Align::Center), |ui| {
                        theme::segments(
                            ui,
                            &mut self.render_settings.mode,
                            &[
                                (RenderMode::StudioPbr, icons::SUN, "Studio"),
                                (RenderMode::XrayCopper, icons::LAYERS, "Copper"),
                                (RenderMode::ThermalVision, icons::HEAT, "Heat"),
                                (RenderMode::TechnicalBlueprint, icons::DRAWING, "Drawing"),
                                (RenderMode::MonographStipple, icons::STIPPLE, "Stipple"),
                            ],
                            true,
                        );
                    });
                });
            });
        });
    }

    fn look_from(&mut self, mut camera: OrbitCamera) {
        let fit = OrbitCamera::fit_board(self.circuit.board.width_mm as f32, self.circuit.board.height_mm as f32, self.view_aspect, 1.6);
        camera.distance = fit.distance * 1.12;
        camera.target = fit.target;
        self.camera = camera;
    }

    pub(super) fn dock(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("dock").resizable(true).default_height(232.0).height_range(150.0..=560.0).frame(bar(PANEL, 0)).show(ctx, |ui| {
            ui.set_min_height(ui.available_height());
            egui::Frame::NONE.inner_margin(Margin::symmetric(4, 0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::tabs(
                        ui,
                        &mut self.bottom_tab,
                        &[
                            (BottomTab::Oscilloscope, icons::SCOPE, "Scope"),
                            (BottomTab::BodeAnalyzer, icons::NOISE, "Frequency"),
                            (BottomTab::DrcErc, icons::CHECK, "Checks"),
                            (BottomTab::BomExport, icons::EXPORT, "Parts list and files"),
                            (BottomTab::YamlCode, icons::CODE, "Board file"),
                            (BottomTab::LabNotebook, icons::FILE, "Lab notes"),
                        ],
                        ui.available_width() < 820.0,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_space(SPACE_1);
                        self.dock_acts(ui);
                    });
                });
            });
            let y = ui.cursor().top() - ui.spacing().item_spacing.y;
            ui.painter().hline(ui.max_rect().x_range(), y, theme::hairline());
            egui::Frame::NONE.inner_margin(Margin { left: EDGE_PAD, right: EDGE_PAD, top: 4, bottom: 8 }).show(ui, |ui| self.dock_body(ui));
        });
    }

    fn dock_acts(&mut self, ui: &mut Ui) {
        match self.bottom_tab {
            BottomTab::BodeAnalyzer => {
                if theme::button(ui, Some(icons::RESET), "Sweep again", Weight::Bare).clicked() {
                    self.ac_results = run_ac_sweep(&self.circuit, &self.sim_config);
                }
            }
            BottomTab::YamlCode => {
                if theme::button(ui, Some(icons::PLAY), "Build from this file", Weight::Plain).clicked() {
                    self.build_from_file();
                }
            }
            BottomTab::LabNotebook => {
                if !self.lab_loaded_once {
                    self.lab_loaded_once = true;
                    self.refresh_lab_notebook();
                }
                if theme::button(ui, None, "Record this run", Weight::Plain).clicked() {
                    self.record_lab_run();
                }
                let mut save = None;
                ui.menu_button("More", |ui| {
                    ui.set_min_width(230.0);
                    let item = |ui: &mut Ui, words: &str| {
                        let hit = ui.button(words).clicked();
                        if hit {
                            ui.close_menu();
                        }
                        hit
                    };
                    if item(ui, "Read the notes again") {
                        self.refresh_lab_notebook();
                    }
                    if item(ui, "Save a checkpoint") {
                        self.save_lab_revision();
                    }
                    if item(ui, "Test hot, cold and tolerances") {
                        self.run_pillar8_analyses();
                    }
                    ui.separator();
                    if item(ui, "Check the two board example") {
                        self.run_pillar10_system_verify();
                    }
                    if item(ui, if self.system_3d_mode { "Go back to one board" } else { "Show the two board example" }) {
                        self.system_3d_mode = !self.system_3d_mode;
                        if self.system_3d_mode {
                            self.run_pillar10_system_verify();
                        }
                        self.mesh_dirty = true;
                    }
                    for (words, file) in [
                        ("Save its STEP model", SystemFile::Step),
                        ("Save its SPICE netlist", SystemFile::Spice),
                        ("Save its sign-off report", SystemFile::SignOff),
                        ("Save its release pack", SystemFile::Release),
                    ] {
                        if item(ui, words) {
                            save = Some(file);
                        }
                    }
                });
                if let Some(file) = save {
                    self.save_system_file(file);
                }
            }
            _ => {}
        }
    }

    fn build_from_file(&mut self) {
        match compile_yaml(&self.yaml_buffer) {
            Ok((c, notes)) => {
                self.load_new_circuit(c, None);
                self.active_preset.clear();
                self.yaml_status = match notes.len() {
                    0 => "Built, with nothing to report".into(),
                    1 => format!("Built, with one note: {}", notes[0]),
                    n => format!("Built, with {n} notes. The first: {}", notes[0]),
                };
            }
            Err(e) => self.yaml_status = format!("Didn't build: {e}"),
        }
    }

    fn save_system_file(&mut self, file: SystemFile) {
        let src = if self.system_3d_stacked { opencircuit_core::sample_stacked_mezzanine_system_yaml() } else { opencircuit_core::sample_dual_board_system_yaml() };
        let Ok(m) = opencircuit_core::parse_system_manifest(src) else { return };
        let made: Option<(String, Vec<u8>)> = match file {
            SystemFile::Step => opencircuit_core::export_system_step_ap214(&m).ok().map(|s| (format!("{}.assembly.step", m.id), s.into_bytes())),
            SystemFile::Spice => opencircuit_core::export_system_spice_netlist(&m).ok().map(|s| (format!("{}.system.cir", m.id), s.into_bytes())),
            SystemFile::SignOff => opencircuit_core::compile_and_verify_system(&m)
                .ok()
                .map(|r| (format!("{}.signoff.md", m.id), opencircuit_core::export_system_signoff_markdown(&r).into_bytes())),
            SystemFile::Release => opencircuit_core::build_system_release_zip_bytes(&m, Some(src), None).ok().map(|(z, _)| (format!("{}.release.zip", m.id), z)),
        };
        match made {
            Some((name, bytes)) => self.write_file(&name, &bytes),
            None => self.status_toast = "That file couldn't be made from the two board example".into(),
        }
    }

    fn save_board_file(&mut self, file: BoardFile) {
        use opencircuit_core as core;
        let (c, id) = (&self.circuit, &self.circuit.id);
        let (name, bytes) = match file {
            BoardFile::SchematicSheet => (format!("{id}.schematic.svg"), core::export_schematic_drawing_svg(c).into_bytes()),
            BoardFile::AssemblySheet => (format!("{id}.assembly.svg"), core::export_assembly_drawing_svg(c).into_bytes()),
            BoardFile::PrintPack => (format!("{id}.printpack.pdf"), core::export_print_pack_pdf(c).to_vec()),
            BoardFile::KicadSchematic => (format!("{id}.kicad_sch"), core::export_kicad_sch(c).into_bytes()),
            BoardFile::KicadBoard => (format!("{id}.kicad_pcb"), core::export_kicad_pcb(c).into_bytes()),
            BoardFile::SpiceBlock => (format!("{id}.subckt.cir"), core::export_spice_subckt(c).into_bytes()),
            BoardFile::PartsList => (format!("{id}_bom.csv"), core::export_bom_csv(c).into_bytes()),
        };
        self.write_file(&name, &bytes);
    }

    /// Writes beside where the app was started, and says so only once the file is there.
    fn write_file(&mut self, name: &str, bytes: &[u8]) {
        self.status_toast = match std::fs::write(name, bytes) {
            Ok(()) => {
                let place = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
                format!("Saved {name}, {:.1} KB, in {place}", bytes.len() as f64 / 1024.0)
            }
            Err(e) => format!("Couldn't save {name}: {e}"),
        };
    }

    fn readout_strip(&self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_4;
            let f = self.simulator.last_frame();
            for net in &self.probed_nets {
                let v = f.node_voltages_v.get(net).copied().unwrap_or(0.0);
                let volts = format!("{v:+.2} V");
                let ink = |t: &str, c| ui.painter().layout_no_wrap(t.to_string(), theme::figures(TEXT_SMALL), c);
                let (name, volts) = (ink(net, INK_2), ink(&volts, INK));
                let (r, _) = ui.allocate_exact_size(vec2(18.0 + name.size().x + 6.0 + volts.size().x, 18.0), egui::Sense::hover());
                let (y, x) = (r.center().y, r.left() + 18.0);
                ui.painter().hline(r.left()..=r.left() + 12.0, y, Stroke::new(2.5_f32, self.channel_colour(net).unwrap_or(INK)));
                let after = x + name.size().x + 6.0;
                ui.painter().galley(pos2(x, y - name.size().y * 0.5), name, INK_2);
                ui.painter().galley(pos2(after, y - volts.size().y * 0.5), volts, INK);
            }
        });
    }

    pub(super) fn scope(&mut self, ui: &mut Ui) {
        if self.probed_nets.is_empty() {
            theme::note(ui, "Nothing on the scope yet. Click the square beside a net to show it here.");
            return;
        }
        self.readout_strip(ui);
        plot(ui, "scope_plot", |v| format!("{v:.2} s"), |v| format!("{v} V")).include_y(0.0).show(ui, |p| {
            for net in &self.probed_nets {
                if let Some(points) = self.scope_history.get(net) {
                    let pts: PlotPoints = points.iter().copied().collect();
                    p.line(Line::new(pts).name(net).color(self.channel_colour(net).unwrap_or(INK)).width(1.75_f32));
                }
            }
        });
    }

    pub(super) fn frequency(&mut self, ui: &mut Ui) {
        self.readout_strip(ui);
        let hertz = |v: f64| {
            let f = 10f64.powf(v);
            if f >= 1e6 {
                format!("{:.0} MHz", f / 1e6)
            } else if f >= 1e3 {
                format!("{:.0} kHz", f / 1e3)
            } else {
                format!("{f:.0} Hz")
            }
        };
        plot(ui, "frequency_plot", hertz, |v| format!("{v} dB")).show(ui, |p| {
            for net in &self.probed_nets {
                let pts: PlotPoints = self.ac_results.iter().filter_map(|a| a.magnitude_db.get(net).map(|&db| [a.frequency_hz.log10(), db])).collect();
                p.line(Line::new(pts).name(net).color(self.channel_colour(net).unwrap_or(INK)).width(1.75_f32));
            }
        });
    }

    pub(super) fn checks(&mut self, ui: &mut Ui) {
        let report = run_drc_erc(&self.circuit, Some(self.simulator.last_frame()));
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), egui::Sense::hover());
            theme::draw_mark(ui.painter(), rect, if report.passed { INK } else { FAULT }, if report.passed { 1.0 } else { 0.0 });
            let words = match report.error_count {
                0 => "No rule is broken".to_string(),
                1 => "One rule is broken".to_string(),
                n => format!("{n} rules are broken"),
            };
            ui.label(RichText::new(words).font(theme::strong(TEXT_BODY)).color(if report.passed { INK } else { FAULT }));
            if report.warning_count > 0 {
                ui.label(RichText::new(format!("{} to look at", report.warning_count)).font(theme::face(TEXT_SMALL)).color(CAUTION));
            }
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for v in &report.violations {
                let (colour, kind) = match v.severity {
                    RuleSeverity::Error => (FAULT, "Broken"),
                    RuleSeverity::Warning => (CAUTION, "Look"),
                    RuleSeverity::Info => (INK_3, "Note"),
                };
                let r = theme::row(
                    ui,
                    false,
                    &v.message,
                    &[
                        Cell { x: 0.0, right: false, text: kind, colour, figures: false },
                        Cell { x: 0.07, right: false, text: &v.code, colour: INK_3, figures: true },
                        Cell { x: 0.17, right: false, text: &v.message, colour: INK, figures: false },
                    ],
                );
                if r.clicked() {
                    if let Some(id) = &v.component_id {
                        self.selected_component = Some(id.clone());
                        self.mesh_dirty = true;
                    }
                }
            }
        });
    }

    pub(super) fn parts_and_files(&mut self, ui: &mut Ui) {
        let mut save = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(SPACE_1, SPACE_1);
            for (words, file) in [
                ("Parts list, CSV", BoardFile::PartsList),
                ("KiCad board", BoardFile::KicadBoard),
                ("KiCad schematic", BoardFile::KicadSchematic),
                ("Print pack, PDF", BoardFile::PrintPack),
                ("Schematic sheet, SVG", BoardFile::SchematicSheet),
                ("Assembly sheet, SVG", BoardFile::AssemblySheet),
                ("SPICE block", BoardFile::SpiceBlock),
            ] {
                if theme::button(ui, None, words, Weight::Plain).clicked() {
                    save = Some(file);
                }
            }
            if theme::button(ui, Some(icons::IMPORT), "Open the SPICE example", Weight::Bare).clicked() {
                if let Ok(i) = opencircuit_core::import_spice_subckt_to_circuit(opencircuit_core::sample_spice_subckt()) {
                    let said = format!("Opened {}: {} parts and {} ports", i.name, i.component_count, i.ports.len());
                    self.load_new_circuit(i.circuit, None);
                    self.active_preset.clear();
                    self.status_toast = said;
                }
            }
        });
        if let Some(file) = save {
            self.save_board_file(file);
        }
        ui.add_space(SPACE_1);
        let bom = generate_bom(&self.circuit);
        ui.label(
            RichText::new(format!("{} parts, {} different, about US${:.2} a board", bom.total_components, bom.unique_lines, bom.estimated_bom_cost_usd))
                .font(theme::strong(TEXT_UI))
                .color(INK),
        );
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for l in &bom.lines {
                let (n, cost, who) = (format!("{}×", l.quantity), format!("{:.2}", l.extended_cost_usd), l.designators.join(", "));
                theme::row(
                    ui,
                    false,
                    &l.part_number,
                    &[
                        Cell { x: 0.0, right: false, text: &n, colour: INK_3, figures: true },
                        Cell { x: 0.05, right: false, text: &l.part_number, colour: INK, figures: true },
                        Cell { x: 0.27, right: false, text: &l.value, colour: INK_2, figures: true },
                        Cell { x: 0.42, right: false, text: &l.footprint, colour: INK_3, figures: true },
                        Cell { x: 0.62, right: false, text: &who, colour: INK_2, figures: true },
                        Cell { x: 1.0, right: true, text: &cost, colour: INK, figures: true },
                    ],
                );
            }
        });
    }

    /// Names over the parts. The selected one goes first, and a name that would cover another waits its turn.
    pub(super) fn part_names(&self, ui: &Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        let aspect = rect.width() / rect.height().max(1.0);
        let picked = self.selected_component.as_deref();
        let mut order: Vec<_> = self.circuit.components.iter().collect();
        order.sort_by_key(|c| Some(c.id.as_str()) != picked);
        let mut taken: Vec<Rect> = Vec::new();
        for c in order {
            let world = Vec3::new(c.position_mm.x as f32, 6.2, c.position_mm.y as f32);
            let Some((u, v)) = self.camera.project_to_uv(world, aspect) else { continue };
            if !(0.02..=0.98).contains(&u) || !(0.02..=0.98).contains(&v) {
                continue;
            }
            let on = picked == Some(c.id.as_str());
            let at = rect.min + vec2(u * rect.width(), v * rect.height());
            let words = if on { format!("{}  {:.0} °C", c.id, self.simulator.last_frame().component_states.get(&c.id).map_or(25.0, |s| s.temperature_c)) } else { c.id.clone() };
            let (ground, ink) = if on { (INK, ON_INK) } else { (GROUND.gamma_multiply(0.78), INK_2) };
            let g = painter.layout_no_wrap(words, theme::figures(TEXT_MICRO), ink);
            let pill = Rect::from_center_size(at, g.size() + vec2(10.0, 5.0));
            if taken.iter().any(|t| t.intersects(pill)) {
                continue;
            }
            taken.push(pill.expand(2.0));
            theme::fill_pin1(&painter, pill, if on { 5.0 } else { 0.0 }, ground);
            painter.galley(pill.min + vec2(5.0, 2.5), g, ink);
        }
    }

    pub(super) fn stage_words(&self, ui: &Ui, rect: Rect) {
        let p = ui.painter_at(rect);
        let dark = self.render_settings.stage != RenderStage::Gallery;
        let (a, b) = if dark { (INK, INK_3) } else { (ON_INK, EDGE) };
        let r = p.text(rect.left_bottom() + vec2(14.0, -30.0), Align2::LEFT_BOTTOM, &self.circuit.name, theme::strong(TEXT_BODY), a);
        let way = if self.running { "Drag to turn, right drag to slide, scroll to zoom" } else { "Paused" };
        p.text(pos2(r.left(), rect.bottom() - 12.0), Align2::LEFT_BOTTOM, way, theme::face(TEXT_SMALL), b);
    }
}

fn plot<'a>(ui: &mut Ui, id: &str, x: impl Fn(f64) -> String + 'a, y: impl Fn(f64) -> String + 'a) -> Plot<'a> {
    let style = ui.style_mut();
    style.text_styles.insert(egui::TextStyle::Body, theme::figures(TEXT_MICRO));
    style.text_styles.insert(egui::TextStyle::Small, theme::figures(TEXT_MICRO));
    Plot::new(id.to_string())
        .height((ui.available_height() - 2.0).max(60.0))
        .show_background(false)
        .allow_scroll(false)
        .set_margin_fraction(vec2(0.0, 0.12))
        .label_formatter(|name, v| if name.is_empty() { String::new() } else { format!("{name}\n{:.3}", v.y) })
        .x_axis_formatter(move |m, _| x(m.value))
        .y_axis_formatter(move |m, _| y((m.value * 1000.0).round() / 1000.0))
}

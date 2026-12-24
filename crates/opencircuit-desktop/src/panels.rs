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
    InteractiveList,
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
        egui::TopBottomPanel::top("top_bar").exact_height(52.0).frame(bar(VOID, 0)).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_1;
                let (home, r) = ui.allocate_exact_size(vec2(60.0, 52.0), egui::Sense::hover());
                let closed = ui.ctx().animate_bool_with_time(r.id, self.running || r.hovered(), 0.32);
                theme::draw_mark(ui.painter(), Rect::from_center_size(home.center() + vec2(2.0, 0.0), vec2(22.0, 22.0)), INK, closed);

                let presets = list_presets();
                let open = presets.iter().find(|p| p.id == self.active_preset).map_or(self.circuit.name.as_str(), |p| p.name).replace('→', " to ").replace("  ", " ");
                egui::ComboBox::from_id_salt("board_menu").selected_text(RichText::new(open).font(theme::strong(TEXT_UI)).color(INK)).width(268.0).truncate().show_ui(ui, |ui| {
                    for p in &presets {
                        if ui.selectable_label(self.active_preset == p.id, p.name.replace('→', " to ").replace("  ", " ")).clicked() {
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
                    ui.add_space(SPACE_1);
                    if theme::button(ui, Some(icons::PACKAGE), "Make", Weight::Main).on_hover_text("Parts list and the files a factory needs").clicked() {
                        self.go(Place::Make);
                    }
                    if theme::button(ui, Some(icons::ROUTE), "Route", Weight::Plain).on_hover_text("Draw every connection again").clicked() {
                        let routing = autoroute_board(&mut self.circuit);
                        self.simulator.update_circuit(self.circuit.clone());
                        self.mesh_dirty = true;
                        self.status_toast = format!("Router: {}", routing.summary());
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

    /// Take the board, the tray and the side panels to where a job is done.
    pub(super) fn go(&mut self, place: Place) {
        self.place = place;
        match place {
            Place::Draw => {
                self.viewport_tab = ViewportTab::Schematic2D;
                self.left_tab = LeftTab::Library;
                self.show_left = true;
            }
            Place::Board => {
                self.viewport_tab = ViewportTab::Hardware3D;
                self.left_tab = LeftTab::Parts;
                self.fit_camera = true;
            }
            Place::Run => self.bottom_tab = BottomTab::Oscilloscope,
            Place::Check => self.bottom_tab = BottomTab::DrcErc,
            Place::Make => self.bottom_tab = BottomTab::BomExport,
            Place::File => self.bottom_tab = BottomTab::YamlCode,
            Place::Notes => self.bottom_tab = BottomTab::LabNotebook,
        }
    }

    pub(super) fn rail(&mut self, ctx: &egui::Context) {
        // Counting faults means running every check, so do it when the board has settled, not on every frame.
        let now = ctx.input(|i| i.time);
        if now - self.faults_at > 1.0 {
            self.faults_at = now;
            self.faults = run_drc_erc(&self.circuit, Some(self.simulator.last_frame())).error_count;
        }
        const HIGH: [(Place, theme::Glyph, &str); 5] = [
            (Place::Draw, icons::SCHEMATIC, "Draw"),
            (Place::Board, icons::BOARD, "Board"),
            (Place::Run, icons::SCOPE, "Run"),
            (Place::Check, icons::CHECK, "Check"),
            (Place::Make, icons::PACKAGE, "Make"),
        ];
        const LOW: [(Place, theme::Glyph, &str); 2] = [(Place::File, icons::CODE, "File"), (Place::Notes, icons::COMMENT, "Notes")];
        egui::SidePanel::left("rail").exact_width(60.0).resizable(false).show_separator_line(false).frame(bar(VOID, 0)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let at = HIGH.iter().chain(&LOW).position(|p| p.0 == self.place).unwrap_or(0);
            let mut to = None;
            for (i, (p, icon, words)) in HIGH.into_iter().enumerate() {
                let bad = if p == Place::Check { self.faults } else { 0 };
                if theme::place(ui, icon, words, i == at, i < at, bad).clicked() {
                    to = Some(p);
                }
            }
            let gap = ui.available_height() - 54.0 * LOW.len() as f32;
            let (rect, _) = ui.allocate_exact_size(vec2(60.0, gap.max(0.0)), egui::Sense::hover());
            let lit = at >= HIGH.len();
            ui.painter().vline(rect.left() + 5.75, rect.y_range(), Stroke::new(1.5_f32, if lit { COPPER } else { EDGE.gamma_multiply(0.75) }));
            for (i, (p, icon, words)) in LOW.into_iter().enumerate() {
                let i = i + HIGH.len();
                if theme::place(ui, icon, words, i == at, i < at, 0).clicked() {
                    to = Some(p);
                }
            }
            if let Some(p) = to {
                self.go(p);
            }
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
        egui::TopBottomPanel::bottom("status_bar").exact_height(26.0).frame(bar(VOID, EDGE_PAD)).show_separator_line(false).show(ctx, |ui| {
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

    pub(super) fn left_dock(&mut self, ctx: &egui::Context) {
        if !self.show_left {
            return;
        }
        egui::SidePanel::left("left_dock").default_width(284.0).width_range(240.0..=400.0).show_separator_line(false).frame(bar(VOID, 2)).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            theme::plate(ui, 304.0, vec2(EDGE_PAD as f32, 2.0), |ui| self.layers(ui));
            let rest = ui.available_height() - 2.0;
            theme::plate(ui, rest, vec2(EDGE_PAD as f32, 0.0), |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(36.0);
                    theme::words(ui, &mut self.left_tab, &[(LeftTab::Parts, "Parts", Some(self.circuit.components.len())), (LeftTab::Nets, "Nets", Some(self.circuit.nets.len())), (LeftTab::Library, "Add", None)]);
                });
                ui.add_space(SPACE_1);
                match self.left_tab {
                    LeftTab::Parts => self.parts_list(ui),
                    LeftTab::Nets => self.nets_list(ui),
                    LeftTab::Library => self.library(ui),
                }
            });
        });
    }

    fn library(&mut self, ui: &mut Ui) {
        let mut add = None;
        egui::ScrollArea::vertical().id_salt("library_scroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            theme::note(ui, "Click one to put it on the board.");
            ui.add_space(SPACE_1);
            for &kind in ComponentKind::all_placeable() {
                let name = sentence(kind.display_name());
                let r = theme::row(ui, false, &name, &[Cell { x: 0.12, right: false, text: &name, colour: INK_2, figures: false }]);
                theme::draw_icon(ui.painter(), theme::icon_for(kind), Rect::from_center_size(pos2(r.rect.left() + 9.0, r.rect.center().y), vec2(16.0, 16.0)), if r.hovered() { INK } else { INK_3 });
                if r.clicked() {
                    add = Some(kind);
                }
            }
        });
        if let Some(kind) = add {
            self.add_new_component(kind);
        }
    }

    fn parts_list(&mut self, ui: &mut Ui) {
            let frame = self.simulator.last_frame().clone();
            let mut pick = None;
            egui::ScrollArea::vertical().id_salt("parts_scroll").auto_shrink([false, false]).show(ui, |ui| {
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
    }

    fn nets_list(&mut self, ui: &mut Ui) {
            let frame = self.simulator.last_frame().clone();
            let nets: Vec<String> = self.circuit.nets.iter().filter(|n| !n.is_ground).map(|n| n.name.clone()).collect();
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
                        None => drop(ui.painter().rect_stroke(sw, 0.0, Stroke::new(1.0_f32, if probe.hovered() { INK } else { EDGE }), egui::StrokeKind::Inside)),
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
    }

    pub(super) fn inspector(&mut self, ctx: &egui::Context) {
        if !self.show_right {
            return;
        }
        egui::SidePanel::right("inspector").default_width(320.0).width_range(284.0..=420.0).show_separator_line(false).frame(egui::Frame::NONE.fill(VOID).inner_margin(Margin { left: 2, right: 6, top: 0, bottom: 0 })).show(ctx, |ui| {
            let h = ui.available_height() - 2.0;
            theme::plate(ui, h, vec2(EDGE_PAD as f32, 0.0), |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(36.0);
                    theme::words(ui, &mut self.right_tab, &[(RightTab::Part, "Part", None), (RightTab::Look, "Look", None), (RightTab::Share, "Share", None)]);
                });
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.right_tab {
                    RightTab::Part => self.part_editor(ui),
                    RightTab::Look => self.board_look(ui),
                    RightTab::Share => self.share(ui),
                });
            });
        });
    }

    fn part_editor(&mut self, ui: &mut Ui) {
        let mut edited = false;
        let mut needs_routing = false;
        let mut remove = None;
        let Some(id) = self.selected_component.clone() else {
            ui.add_space(SPACE_5);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::hover());
                theme::draw_icon(ui.painter(), icons::SELECT, rect, INK_2);
                ui.label(RichText::new("Nothing picked").font(theme::strong(TEXT_BODY)).color(INK));
                theme::note(ui, "Click a part on the board, or in the list.");
            });
            return;
        };
        let state = self.simulator.last_frame().component_states.get(&id).cloned();
        if let Some(c) = self.circuit.component_mut(&id) {
            let before = c.clone();
            ui.add_space(SPACE_3);
            let of = c.metadata.get("module_instance").map(|m| format!(", in {m}")).unwrap_or_default();
            let (card, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), egui::Sense::hover());
            let hole = Rect::from_min_size(card.min, vec2(56.0, 56.0));
            theme::well(ui.painter(), hole);
            theme::draw_icon(ui.painter(), theme::icon_for(c.kind), Rect::from_center_size(hole.center(), vec2(30.0, 30.0)), INK);
            let p = ui.painter().with_clip_rect(card);
            p.text(pos2(hole.right() + 14.0, card.top() + 5.0), Align2::LEFT_TOP, &c.id, theme::strong(22.0), INK);
            p.text(pos2(hole.right() + 14.0, card.bottom() - 6.0), Align2::LEFT_BOTTOM, format!("{}, {}{of}", sentence(c.kind.display_name()), c.part_number), theme::face(TEXT_SMALL), INK_3);
            ui.add_space(SPACE_1);
            theme::rule(ui);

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
                theme::rule(ui);
                ui.add_space(SPACE_1);
                theme::meter(ui, "Heat", &format!("{:.0} of {:.0} °C", s.temperature_c, c.params.thermal.max_temp_c), ((s.temperature_c - 25.0) / (c.params.thermal.max_temp_c - 25.0).max(1.0)) as f32);
                theme::rule(ui);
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

            theme::rule(ui);
            theme::head(ui, "Pins", Some(c.pins.len()));
            for pin in &mut c.pins {
                edited |= theme::field(ui, &pin.name, |ui| theme::text_field(ui, &mut pin.net_name, 0.0).changed());
            }
            ui.add_space(SPACE_1);
            if theme::button(ui, Some(icons::CLOSE), "Remove this part", Weight::Bare).clicked() {
                remove = Some(id.clone());
            }
            needs_routing = !c.routes_like(&before);
        }
        if let Some(gone) = remove {
            self.circuit.components.retain(|c| c.id != gone);
            self.selected_component = None;
            edited = true;
            needs_routing = true;
        }
        if edited {
            if needs_routing {
                autoroute_board(&mut self.circuit);
            }
            self.simulator.update_circuit(self.circuit.clone());
            self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
            self.mesh_dirty = true;
        }
    }

    fn layers(&mut self, ui: &mut Ui) {
        let b = &self.circuit.board;
        let count = |l: CopperLayer| self.circuit.traces.iter().filter(|t| t.layer == l).count();
        let plane = |l: CopperLayer, spare: &str| b.layer_stackup.iter().find(|x| x.name == l).and_then(|x| x.net.clone()).unwrap_or_else(|| spare.to_string());
        let rows = [
            ("Top copper".to_string(), count(CopperLayer::Top), COPPER),
            (format!("Inner 1, {}", plane(CopperLayer::Inner1, "GND")), count(CopperLayer::Inner1), BRASS),
            (format!("Inner 2, {}", plane(CopperLayer::Inner2, "PWR")), count(CopperLayer::Inner2), VERDIGRIS),
            ("Bottom copper".to_string(), count(CopperLayer::Bottom), COBALT),
        ];
        theme::head(ui, "Layers", Some(4));
        let s = &mut self.render_settings;
        let mut changed = false;
        let shown = [s.show_top_copper, s.show_inner1_copper, s.show_inner2_copper, s.show_bottom_copper];
        let (near, hit) = theme::layer_stack(ui, shown, self.layer_up);
        if let Some(i) = near {
            self.layer_up = i;
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let on = [&mut s.show_top_copper, &mut s.show_inner1_copper, &mut s.show_inner2_copper, &mut s.show_bottom_copper];
            for (i, (flag, (words, n, metal))) in on.into_iter().zip(&rows).enumerate() {
                if hit == Some(i) {
                    *flag = !*flag;
                    changed = true;
                }
                changed |= theme::switch(ui, flag, words, &n.to_string(), Some(*metal));
            }
            changed |= theme::fader(ui, &mut s.layer_explode, 0.0..=1.0, "Pull apart");
        });

        theme::rule(ui);
        theme::head(ui, "Copper pours", Some(self.circuit.board.zones.len()));
        let mut zone_changed = false;
        let mut remove_idx: Option<usize> = None;
        for (zi, z) in self.circuit.board.zones.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} · {} · {:?}", z.id, z.net, z.layer))
                        .font(theme::figures(TEXT_MICRO))
                        .color(INK_2),
                );
                if ui.small_button("×").clicked() {
                    remove_idx = Some(zi);
                }
            });
            let mut gap = z.clearance_mm as f32;
            if theme::fader(ui, &mut gap, 0.15..=2.0, "Gap mm") {
                z.clearance_mm = (gap as f64 * 100.0).round() / 100.0;
                zone_changed = true;
            }
            let spk_lbl = if z.thermal_spokes { "Spokes" } else { "Solid" };
            if theme::switch(ui, &mut z.thermal_spokes, "Thermal spokes", spk_lbl, None) {
                zone_changed = true;
            }
        }
        if let Some(ri) = remove_idx {
            self.circuit.board.zones.remove(ri);
            zone_changed = true;
        }
        if theme::button(ui, None, "Add GND pour (Inner 1)", Weight::Plain).clicked() {
            let mut idx = 1usize;
            let id = loop {
                let cand = format!("ZONE{idx}");
                if !self.circuit.board.zones.iter().any(|z| z.id == cand) {
                    break cand;
                }
                idx += 1;
            };
            let hw = (self.circuit.board.width_mm * 0.5 - 3.0).max(8.0);
            let hh = (self.circuit.board.height_mm * 0.5 - 3.0).max(8.0);
            self.circuit.board.zones.push(CopperZone {
                id,
                net: "GND".into(),
                layer: CopperLayer::Inner1,
                outline: vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]],
                clearance_mm: 0.30,
                thermal_spokes: true,
                priority: self.circuit.board.zones.len() as u32 + 1,
            });
            zone_changed = true;
        }
        if zone_changed {
            self.circuit.revision += 1;
            self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_else(|_| self.yaml_buffer.clone());
            changed = true;
        }
        self.mesh_dirty |= changed;
    }

    fn board_look(&mut self, ui: &mut Ui) {
        let s = &mut self.render_settings;
        let mut changed = false;
        ui.add_space(SPACE_3);
        // The same choice as above the board, here too because a narrow window has no room for it there.
        theme::field(ui, "Drawn as", |ui| {
            let modes = [
                (RenderMode::StudioPbr, "Studio"),
                (RenderMode::XrayCopper, "Copper"),
                (RenderMode::ThermalVision, "Heat"),
                (RenderMode::TechnicalBlueprint, "Drawing"),
                (RenderMode::MonographStipple, "Stipple"),
            ];
            let open = modes.iter().find(|m| m.0 == s.mode).map_or("Studio", |m| m.1);
            egui::ComboBox::from_id_salt("render_mode").selected_text(open).width(ui.available_width()).show_ui(ui, |ui| {
                for (mode, words) in modes {
                    ui.selectable_value(&mut s.mode, mode, words);
                }
            });
        });
        ui.add_space(SPACE_1);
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
        theme::rule(ui);
        theme::head(ui, "Solder mask", None);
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
    }

    fn share(&mut self, ui: &mut Ui) {
        ui.add_space(SPACE_2);
        theme::note(ui, "Shares this board and its lab notes with the web studio.");
        theme::text_field(ui, &mut self.server_url, 0.0);
        if theme::button(ui, Some(icons::EXPORT), "Send this board", Weight::Plain).clicked() {
            self.sync_push_to_connect_server();
        }
        ui.add_space(SPACE_4);
    }

    pub(super) fn view_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("view_bar").exact_height(38.0).frame(bar(VOID, 2)).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let narrow = ui.available_width() < 660.0;
                if theme::icon_button(ui, icons::LEFT_SIDE, if self.show_left { "Hide the left panels" } else { "Show the left panels" }, false).clicked() {
                    self.show_left = !self.show_left;
                }
                self.fit_camera |= theme::folders(
                    ui,
                    &mut self.viewport_tab,
                    &[
                        (ViewportTab::Hardware3D, icons::BOARD, "Board"),
                        (ViewportTab::Schematic2D, icons::SCHEMATIC, "Schematic"),
                        (ViewportTab::Split, icons::SPLIT, "Both"),
                    ],
                    narrow,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if theme::icon_button(ui, icons::RIGHT_SIDE, if self.show_right { "Hide the right panel" } else { "Show the right panel" }, false).clicked() {
                        self.show_right = !self.show_right;
                    }
                    if self.viewport_tab == ViewportTab::Schematic2D {
                        return;
                    }
                    if ui.available_width() > 130.0 {
                        if theme::icon_button(ui, icons::SPOT, "Low angle", false).clicked() {
                            self.look_from(OrbitCamera::preset_low_hero());
                        }
                        if theme::icon_button(ui, icons::GRID, "From above", false).clicked() {
                            self.look_from(OrbitCamera::preset_top());
                        }
                    }
                    if theme::icon_button(ui, icons::FIT, "Fit the board", false).clicked() {
                        self.fit_camera = true;
                    }
                    if ui.available_width() < 270.0 {
                        return;
                    }
                    ui.add_space(SPACE_2);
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
    }

    fn look_from(&mut self, mut camera: OrbitCamera) {
        let fit = OrbitCamera::fit_board(self.circuit.board.width_mm as f32, self.circuit.board.height_mm as f32, self.view_aspect, 1.6);
        camera.distance = fit.distance * 1.12;
        camera.target = fit.target;
        self.camera = camera;
    }

    pub(super) fn dock(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("dock").resizable(true).default_height(232.0).height_range(150.0..=560.0).show_separator_line(false).frame(egui::Frame::NONE.fill(VOID).inner_margin(Margin { left: 2, right: 2, top: 4, bottom: 2 })).show(ctx, |ui| {
            let all = ui.available_rect_before_wrap();
            theme::draw_plate(ui.painter(), all);
            ui.set_clip_rect(all.shrink(1.0).intersect(ui.clip_rect()));
            ui.set_min_height(ui.available_height());
            egui::Frame::NONE.inner_margin(Margin::symmetric(4, 0)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let was = self.bottom_tab;
                    let tight = ui.available_width() < if was == BottomTab::LabNotebook { 940.0 } else { 780.0 };
                    theme::tabs(
                        ui,
                        &mut self.bottom_tab,
                        &[
                            (BottomTab::Oscilloscope, icons::SCOPE, "Scope"),
                            (BottomTab::BodeAnalyzer, icons::NOISE, "Frequency"),
                            (BottomTab::DrcErc, icons::CHECK, "Checks"),
                            (BottomTab::BomExport, icons::EXPORT, "Parts list and files"),
                            (BottomTab::EcoDiff, icons::FILE, "Compare"),
                            (BottomTab::YamlCode, icons::CODE, "Board file"),
                            (BottomTab::LabNotebook, icons::FILE, "Lab notes"),
                        ],
                        tight,
                    );
                    if was != self.bottom_tab {
                        // The rail says where you are, so it follows a tab picked here.
                        self.place = match self.bottom_tab {
                            BottomTab::Oscilloscope | BottomTab::BodeAnalyzer => Place::Run,
                            BottomTab::DrcErc | BottomTab::EcoDiff => Place::Check,
                            BottomTab::BomExport => Place::Make,
                            BottomTab::YamlCode => Place::File,
                            BottomTab::LabNotebook => Place::Notes,
                        };
                    }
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
            BottomTab::EcoDiff => {
                if theme::button(ui, None, "Save .md", Weight::Bare).clicked() {
                    let base_ref = if self.eco_compare_target == "baseline" {
                        self.baseline_circuit.clone()
                    } else {
                        load_preset(&self.eco_compare_target)
                            .unwrap_or_else(|| self.baseline_circuit.clone())
                    };
                    let full = compute_full_eco_diff(&base_ref, &self.circuit);
                    let md = format_eco_diff_markdown(&full);
                    let _ = std::fs::create_dir_all("exports");
                    let path = format!("exports/{}_eco_diff.md", self.circuit.id);
                    if std::fs::write(&path, md).is_ok() {
                        self.status_toast = format!("Saved comparison Markdown to {path}");
                    }
                }
                if theme::button(ui, None, "Save .json", Weight::Bare).clicked() {
                    let base_ref = if self.eco_compare_target == "baseline" {
                        self.baseline_circuit.clone()
                    } else {
                        load_preset(&self.eco_compare_target)
                            .unwrap_or_else(|| self.baseline_circuit.clone())
                    };
                    let full = compute_full_eco_diff(&base_ref, &self.circuit);
                    if let Ok(js) = serde_json::to_string_pretty(&full) {
                        let _ = std::fs::create_dir_all("exports");
                        let path = format!("exports/{}_eco_diff.json", self.circuit.id);
                        if std::fs::write(&path, js).is_ok() {
                            self.status_toast = format!("Saved comparison JSON to {path}");
                        }
                    }
                }
                if theme::button(ui, Some(icons::RESET), "Revert", Weight::Bare).clicked() {
                    self.circuit = self.baseline_circuit.clone();
                    self.simulator.update_circuit(self.circuit.clone());
                    self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
                    self.mesh_dirty = true;
                    self.status_toast = "Reverted board to baseline snapshot".into();
                }
                if theme::button(ui, None, "Set as baseline", Weight::Plain).clicked() {
                    self.baseline_circuit = self.circuit.clone();
                    self.eco_compare_target = "baseline".to_string();
                    self.status_toast = "Saved current board as comparison baseline".into();
                }
                egui::ComboBox::from_id_salt("desktop_eco_target")
                    .width(170.0)
                    .selected_text(if self.eco_compare_target == "baseline" {
                        "Baseline snapshot".to_string()
                    } else {
                        self.eco_compare_target.clone()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.eco_compare_target,
                            "baseline".to_string(),
                            "Baseline snapshot",
                        );
                        for p in list_presets() {
                            ui.selectable_value(
                                &mut self.eco_compare_target,
                                p.id.to_string(),
                                format!("{} ({})", p.name, p.id),
                            );
                        }
                    });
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
            BoardFile::InteractiveList => (format!("{id}.ibom.html"), core::export_interactive_bom_html(c).into_bytes()),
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

        // Compute current time span & optional dual-cursor T1 / T2 readout
        let primary_net = self.probed_nets.iter().next().cloned();
        let (t_min, t_max) = primary_net
            .as_deref()
            .and_then(|n| self.scope_history.get(n))
            .and_then(|pts| Some((pts.front()?[0], pts.back()?[0])))
            .unwrap_or((0.0, 1.0));
        let span = (t_max - t_min).max(1e-6);
        let t1 = t_min + span * self.scope_t1 as f64;
        let t2 = t_min + span * self.scope_t2 as f64;
        let sample_at = |pts: &VecDeque<[f64; 2]>, target_t: f64| -> f64 {
            pts.iter()
                .min_by(|a, b| (a[0] - target_t).abs().total_cmp(&(b[0] - target_t).abs()))
                .map(|p| p[1])
                .unwrap_or(0.0)
        };

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_2;
            let lbl = if self.scope_cursors_on { "Cursors on" } else { "Cursors" };
            if theme::button(ui, None, lbl, if self.scope_cursors_on { Weight::Main } else { Weight::Plain }).clicked() {
                self.scope_cursors_on = !self.scope_cursors_on;
            }
            if self.scope_cursors_on {
                ui.add(egui::Slider::new(&mut self.scope_t1, 0.0..=1.0).text("T1").show_value(false));
                ui.add(egui::Slider::new(&mut self.scope_t2, 0.0..=1.0).text("T2").show_value(false));
                let dt = (t2 - t1).abs();
                let freq = if dt > 1e-9 { format!("{:.1} Hz", 1.0 / dt) } else { "—".into() };
                let dv = primary_net
                    .as_deref()
                    .and_then(|n| self.scope_history.get(n))
                    .map(|pts| sample_at(pts, t2) - sample_at(pts, t1))
                    .unwrap_or(0.0);
                ui.label(
                    RichText::new(format!("Δt {:.2} ms  ·  f {freq}  ·  ΔV {:+.3} V", dt * 1e3, dv))
                        .font(theme::figures(TEXT_MICRO))
                        .color(INK),
                );
            }
        });

        let cursors_on = self.scope_cursors_on;
        plot(ui, "scope_plot", |v| format!("{v:.2} s"), |v| format!("{v} V")).include_y(0.0).show(ui, |p| {
            for net in &self.probed_nets {
                if let Some(points) = self.scope_history.get(net) {
                    let pts: PlotPoints = points.iter().copied().collect();
                    p.line(Line::new(pts).name(net).color(self.channel_colour(net).unwrap_or(INK)).width(1.75_f32));
                }
            }
            if cursors_on {
                p.vline(VLine::new(t1).color(COPPER).width(1.25_f32));
                p.vline(VLine::new(t2).color(BRASS).width(1.25_f32));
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
                ("Interactive list, HTML", BoardFile::InteractiveList),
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
        let dnp_count = self
            .circuit
            .components
            .iter()
            .filter(|c| c.metadata.get("dnp").map(|v| v == "true").unwrap_or(false))
            .count();
        ui.label(
            RichText::new(format!(
                "{} fitted{}, {} lines, about US${:.2} a board",
                bom.total_components,
                if dnp_count > 0 { format!(" · {dnp_count} DNP") } else { String::new() },
                bom.unique_lines,
                bom.estimated_bom_cost_usd
            ))
            .font(theme::strong(TEXT_UI))
            .color(INK),
        );
        let mut bom_mutated = false;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for comp in &mut self.circuit.components {
                let is_dnp = comp.metadata.get("dnp").map(|v| v == "true").unwrap_or(false);
                let unit = comp.kind.primary_unit();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{:<6}", comp.id))
                            .font(theme::figures(TEXT_MICRO))
                            .color(if is_dnp { INK_3 } else { INK }),
                    );
                    ui.label(
                        RichText::new(format!("{:<18}", comp.part_number))
                            .font(theme::figures(TEXT_MICRO))
                            .color(if is_dnp { INK_3 } else { INK_2 }),
                    );
                    if !unit.is_empty() {
                        let mut val = comp.params.primary_value;
                        let step = (val.abs() * 0.05).max(1e-9);
                        if ui
                            .add(egui::DragValue::new(&mut val).speed(step).suffix(format!(" {unit}")))
                            .changed()
                        {
                            comp.params.primary_value = val.max(0.0);
                            bom_mutated = true;
                        }
                    } else {
                        ui.label(
                            RichText::new(&comp.label)
                                .font(theme::figures(TEXT_MICRO))
                                .color(INK_3),
                        );
                    }
                    let btn_txt = if is_dnp { "Fit" } else { "DNP" };
                    if ui.small_button(btn_txt).clicked() {
                        if is_dnp {
                            comp.metadata.remove("dnp");
                        } else {
                            comp.metadata.insert("dnp".into(), "true".into());
                        }
                        bom_mutated = true;
                    }
                });
            }
        });
        if bom_mutated {
            self.circuit.revision += 1;
            self.simulator.update_circuit(self.circuit.clone());
            self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_else(|_| self.yaml_buffer.clone());
            self.mesh_dirty = true;
        }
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
        let r = p.text(rect.left_bottom() + vec2(14.0, -30.0), Align2::LEFT_BOTTOM, self.circuit.name.replace('→', " to ").replace("  ", " "), theme::strong(TEXT_BODY), a);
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

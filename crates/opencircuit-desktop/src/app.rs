use crate::schematic::draw_schematic_canvas;
use eframe::egui;
use egui::{Color32, FontId, Pos2, Rect, RichText, Stroke};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use glam::Vec3;
use opencircuit_core::*;
use opencircuit_render::{HardwareRenderer, OrbitCamera};
use opencircuit_sim::{run_ac_sweep, LiveSimulator};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const MAX_SCOPE_POINTS: usize = 320;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ViewportTab {
    Hardware3D,
    Schematic2D,
    Split,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BottomTab {
    Oscilloscope,
    BodeAnalyzer,
    DrcErc,
    BomExport,
    YamlCode,
}

pub struct OpenCircuitApp {
    circuit: Circuit,
    active_preset: String,
    simulator: LiveSimulator,
    sim_config: SimulationConfig,
    running: bool,
    sim_speed: f32,
    anim_time: f32,

    renderer: HardwareRenderer,
    viewport_tex_id: Option<egui::TextureId>,
    camera: OrbitCamera,
    render_settings: RenderSettings,
    show_3d_labels: bool,
    mesh_dirty: bool,

    viewport_tab: ViewportTab,
    bottom_tab: BottomTab,
    selected_component: Option<String>,
    probed_nets: BTreeSet<String>,

    scope_history: BTreeMap<String, VecDeque<[f64; 2]>>,
    ac_results: Vec<AcFrequencyPoint>,

    yaml_buffer: String,
    yaml_status: String,
    server_url: String,
    server_status: String,
    status_toast: String,
}

impl OpenCircuitApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_studio_theme(&cc.egui_ctx);

        let rs = cc
            .wgpu_render_state
            .as_ref()
            .expect("OpenCircuit Desktop requires the eframe wgpu backend");

        let preset_id = "mosfet_led_driver".to_string();
        let circuit = load_preset(&preset_id).expect("default preset missing");
        let sim_config = SimulationConfig::default();
        let mut simulator = LiveSimulator::new(circuit.clone(), sim_config.clone());
        let _ = simulator.solve_dc_operating_point();
        let _ = simulator.step(0.004);

        let mut renderer = HardwareRenderer::new(&rs.device, 1280, 720);
        let render_settings = RenderSettings::default();
        renderer.upload_scene(
            &rs.device,
            &circuit,
            Some(simulator.last_frame()),
            None,
            &render_settings,
        );

        let tex_id = rs.renderer.write().register_native_texture(
            &rs.device,
            renderer.output_view(),
            wgpu::FilterMode::Linear,
        );

        let probed_nets = default_probed_nets(&circuit);
        let yaml_buffer = export_yaml(&circuit).unwrap_or_default();
        let ac_results = run_ac_sweep(&circuit, &sim_config);

        Self {
            circuit,
            active_preset: preset_id,
            simulator,
            sim_config,
            running: true,
            sim_speed: 1.0,
            anim_time: 0.0,
            renderer,
            viewport_tex_id: Some(tex_id),
            camera: OrbitCamera::preset_iso(),
            render_settings,
            show_3d_labels: true,
            mesh_dirty: false,
            viewport_tab: ViewportTab::Hardware3D,
            bottom_tab: BottomTab::Oscilloscope,
            selected_component: Some("Q1".to_string()),
            probed_nets,
            scope_history: BTreeMap::new(),
            ac_results,
            yaml_buffer,
            yaml_status: "Synced with active board".into(),
            server_url: "http://127.0.0.1:8080".into(),
            server_status: "Local Embedded Engine".into(),
            status_toast: "Ready — Drag to Orbit | Right-Drag to Pan | Scroll to Zoom | Click component to Inspect".into(),
        }
    }

    fn load_new_circuit(&mut self, circuit: Circuit, preset_id: Option<&str>) {
        if let Some(pid) = preset_id {
            self.active_preset = pid.to_string();
        }
        self.circuit = circuit;
        self.probed_nets = default_probed_nets(&self.circuit);
        self.selected_component = self.circuit.components.first().map(|c| c.id.clone());
        self.simulator = LiveSimulator::new(self.circuit.clone(), self.sim_config.clone());
        let _ = self.simulator.solve_dc_operating_point();
        self.scope_history.clear();
        self.ac_results = run_ac_sweep(&self.circuit, &self.sim_config);
        self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
        self.yaml_status = "Loaded cleanly".into();
        self.mesh_dirty = true;
    }

    fn push_scope_sample(&mut self, frame: &SimulationFrame) {
        let t = frame.time_s;
        for (net, &v) in &frame.node_voltages_v {
            let entry = self.scope_history.entry(net.clone()).or_default();
            entry.push_back([t, v]);
            while entry.len() > MAX_SCOPE_POINTS {
                entry.pop_front();
            }
        }
    }

    fn sync_push_to_connect_server(&mut self) {
        let url = format!(
            "{}/opencircuit.v1.CircuitService/CompileYaml",
            self.server_url.trim_end_matches('/')
        );
        let yaml = export_yaml(&self.circuit).unwrap_or_default();
        let payload = serde_json::json!({
            "yamlSource": yaml,
            "persist": true,
        });
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build();
        match client.and_then(|c| c.post(&url).json(&payload).send()) {
            Ok(resp) if resp.status().is_success() => {
                self.server_status = format!("Synced ✓ ({})", self.server_url);
                self.status_toast = "Pushed circuit to Connect-Go server via Protobuf/JSON RPC".into();
            }
            Ok(resp) => {
                self.server_status = format!("Server HTTP {}", resp.status());
                self.status_toast = format!("Connect-Go server returned {}", resp.status());
            }
            Err(e) => {
                self.server_status = "Server offline (using local Rust core)".into();
                self.status_toast = format!("Connect-Go server unreachable: {e}");
            }
        }
    }

    fn add_new_component(&mut self, kind: ComponentKind) {
        let prefix = kind.designator_prefix();
        let mut idx = 1usize;
        while self.circuit.component(&format!("{prefix}{idx}")).is_some() {
            idx += 1;
        }
        let id = format!("{prefix}{idx}");
        let angle = (self.circuit.components.len() as f64) * 1.1;
        let pos = Vec2::new(angle.cos() * 14.0, angle.sin() * 10.0);
        let comp = make_component(&id, kind, pos);
        self.circuit.components.push(comp);
        autoroute_board(&mut self.circuit);
        self.simulator.update_circuit(self.circuit.clone());
        self.selected_component = Some(id.clone());
        self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
        self.mesh_dirty = true;
        self.status_toast = format!("Added {id} ({}) onto PCB", kind.display_name());
    }
}

impl eframe::App for OpenCircuitApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let dt_wall = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

        if self.running {
            self.anim_time += dt_wall * self.sim_speed;
            let substeps = 2;
            let dt_sim = (self.sim_config.time_step_s * self.sim_speed as f64).clamp(1e-5, 0.02);
            let mut last = None;
            for _ in 0..substeps {
                last = Some(self.simulator.step(dt_sim / substeps as f64));
            }
            if let Some(f) = last {
                self.push_scope_sample(&f);
            }
            self.mesh_dirty = true;
            ctx.request_repaint();
        }

        // === TOP STUDIO TOOLBAR ===
        egui::TopBottomPanel::top("top_toolbar")
            .exact_height(44.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new("◈ OPENCIRCUIT")
                            .strong()
                            .size(14.5)
                            .color(Color32::from_rgb(34, 211, 238)),
                    );
                    ui.separator();

                    // Preset selector
                    let presets = list_presets();
                    let active_label = presets
                        .iter()
                        .find(|p| p.id == self.active_preset)
                        .map(|p| p.name)
                        .unwrap_or("Custom Circuit");
                    egui::ComboBox::from_id_salt("preset_selector")
                        .selected_text(active_label)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            for p in &presets {
                                if ui
                                    .selectable_label(self.active_preset == p.id, p.name)
                                    .clicked()
                                {
                                    if let Some(c) = load_preset(p.id) {
                                        self.load_new_circuit(c, Some(p.id));
                                    }
                                }
                            }
                        });

                    ui.separator();

                    // Simulation transport controls
                    let play_txt = if self.running { "⏸ Pause" } else { "▶ Run" };
                    if ui.button(play_txt).clicked() {
                        self.running = !self.running;
                    }
                    if ui.button("⏭ Step").clicked() {
                        let f = self.simulator.step(self.sim_config.time_step_s);
                        self.push_scope_sample(&f);
                        self.mesh_dirty = true;
                    }
                    if ui.button("↺ Reset").clicked() {
                        self.simulator.reset();
                        let _ = self.simulator.solve_dc_operating_point();
                        self.scope_history.clear();
                        self.mesh_dirty = true;
                    }
                    ui.add(
                        egui::Slider::new(&mut self.sim_speed, 0.1..=3.0)
                            .max_decimals(1)
                            .suffix("x")
                            .show_value(true),
                    );

                    ui.separator();

                    // Render mode pills
                    for &mode in RenderMode::all() {
                        let active = self.render_settings.mode == mode;
                        if ui.selectable_label(active, mode.display_name()).clicked() {
                            self.render_settings.mode = mode;
                        }
                    }

                    ui.separator();

                    // Viewport tab switcher
                    ui.selectable_value(&mut self.viewport_tab, ViewportTab::Hardware3D, "3D PCB");
                    ui.selectable_value(&mut self.viewport_tab, ViewportTab::Schematic2D, "2D Schem");
                    ui.selectable_value(&mut self.viewport_tab, ViewportTab::Split, "Split");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("☁ Sync Connect-Go")
                            .on_hover_text("Push active board to Connect-Go API Server")
                            .clicked()
                        {
                            self.sync_push_to_connect_server();
                        }
                        if ui
                            .button("⚙ Optimize PCB")
                            .on_hover_text("Run Force-Directed Placement Optimizer & Autorouter")
                            .clicked()
                        {
                            let lf = self.simulator.last_frame().clone();
                            let m = optimize_placement(
                                &mut self.circuit,
                                PlacementStrategy::SignalFlow,
                                Some(&lf),
                            );
                            self.simulator.update_circuit(self.circuit.clone());
                            self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
                            self.mesh_dirty = true;
                            self.status_toast = format!(
                                "Placement optimized: HPWL {:.0}→{:.0}mm ({:+.0}%), {} overlaps, {} traces",
                                m.wirelength_before_mm,
                                m.wirelength_after_mm,
                                -m.wirelength_reduction_pct,
                                m.overlaps_after,
                                m.trace_count
                            );
                        }
                        if ui.button("⚡ Autoroute").clicked() {
                            autoroute_board(&mut self.circuit);
                            self.simulator.update_circuit(self.circuit.clone());
                            self.mesh_dirty = true;
                            self.status_toast = format!(
                                "Autorouted {} traces & {} vias",
                                self.circuit.traces.len(),
                                self.circuit.vias.len()
                            );
                        }

                        // Live Telemetry Pill
                        let lf = self.simulator.last_frame();
                        let hot = lf.peak_temperature_c > 85.0;
                        let temp_col = if hot {
                            Color32::from_rgb(251, 113, 133)
                        } else {
                            Color32::from_rgb(245, 158, 11)
                        };
                        ui.label(
                            RichText::new(format!(
                                "t={:.2}s  |  {:.2}W  |  {:.1}°C",
                                lf.time_s, lf.total_power_w, lf.peak_temperature_c
                            ))
                            .monospace()
                            .size(12.0)
                            .color(temp_col),
                        );
                    });
                });
            });

        // === BOTTOM STATUS BAR ===
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(24.0)
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new(&self.status_toast)
                            .size(11.0)
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(&self.server_status)
                                .monospace()
                                .size(11.0)
                                .color(Color32::from_rgb(56, 189, 248)),
                        );
                    });
                });
            });

        // === LEFT PANEL: OUTLINER & COMPONENT PALETTE ===
        egui::SidePanel::left("left_outliner")
            .default_width(250.0)
            .min_width(210.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("COMPONENT PALETTE").strong().size(11.5).color(Color32::from_rgb(148, 163, 184)));
                ui.add_space(4.0);
                egui::Grid::new("palette_grid").num_columns(3).spacing([4.0, 4.0]).show(ui, |ui| {
                    for (idx, &kind) in ComponentKind::all_placeable().iter().enumerate() {
                        if ui.small_button(format!("+ {}", kind.designator_prefix())).on_hover_text(kind.display_name()).clicked() {
                            self.add_new_component(kind);
                        }
                        if (idx + 1) % 3 == 0 {
                            ui.end_row();
                        }
                    }
                });

                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("HARDWARE OUTLINER").strong().size(11.5).color(Color32::from_rgb(148, 163, 184)));

                let lf = self.simulator.last_frame().clone();
                egui::ScrollArea::vertical()
                    .id_salt("outliner_scroll")
                    .max_height(ui.available_height() * 0.54)
                    .show(ui, |ui| {
                        for comp in &self.circuit.components {
                            let is_sel = self.selected_component.as_deref() == Some(comp.id.as_str());
                            let st = lf.component_states.get(&comp.id);
                            let temp_badge = st.map(|s| format!("{:.0}°C", s.temperature_c)).unwrap_or_default();
                            let curr_badge = st.map(|s| format!("{:.1}mA", s.current_a.abs() * 1000.0)).unwrap_or_default();
                            let warn = st.map(|s| s.thermal_warning).unwrap_or(false);

                            let mod_tag = comp
                                .metadata
                                .get("module_instance")
                                .map(|m| format!("[{m}] "))
                                .unwrap_or_default();
                            let text = format!(
                                "{}{}{:<5} {:<8} {} {}",
                                if warn { "🔥 " } else { "" },
                                mod_tag,
                                comp.id,
                                comp.label,
                                curr_badge,
                                temp_badge
                            );
                            if ui
                                .selectable_label(
                                    is_sel,
                                    RichText::new(text).monospace().size(11.0).color(if warn {
                                        Color32::from_rgb(251, 113, 133)
                                    } else if is_sel {
                                        Color32::from_rgb(34, 211, 238)
                                    } else {
                                        Color32::from_rgb(214, 222, 235)
                                    }),
                                )
                                .clicked()
                            {
                                self.selected_component = Some(comp.id.clone());
                                self.mesh_dirty = true;
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.separator();
                ui.label(RichText::new("NETS & SCOPE PROBES").strong().size(11.5).color(Color32::from_rgb(148, 163, 184)));
                egui::ScrollArea::vertical().id_salt("nets_scroll").show(ui, |ui| {
                    for net in &self.circuit.nets {
                        if net.is_ground {
                            continue;
                        }
                        let v = lf.node_voltages_v.get(&net.name).copied().unwrap_or(0.0);
                        let mut probed = self.probed_nets.contains(&net.name);
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut probed, "").changed() {
                                if probed {
                                    self.probed_nets.insert(net.name.clone());
                                } else {
                                    self.probed_nets.remove(&net.name);
                                }
                            }
                            let is_hl = self.render_settings.highlighted_net.as_deref() == Some(net.name.as_str());
                            if ui
                                .selectable_label(is_hl, RichText::new(&net.name).monospace().size(11.0))
                                .on_hover_text("Click to cross-probe and highlight net on 3D PCB")
                                .clicked()
                            {
                                self.render_settings.highlighted_net = if is_hl {
                                    None
                                } else {
                                    Some(net.name.clone())
                                };
                                self.mesh_dirty = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{v:+.2}V"))
                                        .monospace()
                                        .size(11.0)
                                        .color(Color32::from_rgb(56, 189, 248)),
                                );
                            });
                        });
                    }
                });
            });

        // === RIGHT PANEL: INSPECTOR & SHADER STUDIO ===
        egui::SidePanel::right("right_inspector")
            .default_width(285.0)
            .min_width(240.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("COMPONENT INSPECTOR").strong().size(11.5).color(Color32::from_rgb(148, 163, 184)));
                    ui.add_space(4.0);

                    let mut edited_circuit = false;
                    let mut delete_id: Option<String> = None;

                    if let Some(sel_id) = self.selected_component.clone() {
                        let st = self.simulator.last_frame().component_states.get(&sel_id).cloned();
                        if let Some(comp) = self.circuit.component_mut(&sel_id) {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&comp.id).strong().size(15.0).color(Color32::from_rgb(34, 211, 238)));
                                ui.label(RichText::new(comp.kind.display_name()).color(Color32::from_rgb(148, 163, 184)));
                            });
                            ui.label(RichText::new(format!("PN: {}", comp.part_number)).monospace().size(11.0));
                            if let (Some(inst), Some(mname)) = (
                                comp.metadata.get("module_instance"),
                                comp.metadata.get("module"),
                            ) {
                                ui.label(
                                    RichText::new(format!("Module: {inst} ({mname})"))
                                        .monospace()
                                        .size(11.0)
                                        .color(Color32::from_rgb(129, 140, 248)),
                                );
                            }

                            // Live Physics Readout Card
                            if let Some(s) = st {
                                egui::Frame::group(ui.style())
                                    .fill(Color32::from_rgb(20, 26, 36))
                                    .show(ui, |ui| {
                                        egui::Grid::new("live_comp_stats").num_columns(2).show(ui, |ui| {
                                            ui.label("Voltage:");
                                            ui.label(RichText::new(format!("{:+.3} V", s.voltage_drop_v)).monospace());
                                            ui.end_row();
                                            ui.label("Current:");
                                            ui.label(RichText::new(format!("{:+.2} mA", s.current_a * 1000.0)).monospace());
                                            ui.end_row();
                                            ui.label("Power:");
                                            ui.label(RichText::new(format!("{:.1} mW", s.power_w * 1000.0)).monospace());
                                            ui.end_row();
                                            ui.label("Junction Temp:");
                                            let tc = if s.thermal_warning {
                                                Color32::from_rgb(251, 113, 133)
                                            } else {
                                                Color32::from_rgb(245, 158, 11)
                                            };
                                            ui.label(RichText::new(format!("{:.1} °C", s.temperature_c)).monospace().color(tc));
                                            ui.end_row();
                                            if comp.kind == ComponentKind::Led {
                                                ui.label("Luminance:");
                                                ui.label(RichText::new(format!("{:.0}%", s.luminance * 100.0)).monospace());
                                                ui.end_row();
                                            }
                                            if s.logic_output != LogicLevel::Undefined {
                                                ui.label("Logic State:");
                                                ui.label(RichText::new(format!("{:?}", s.logic_output)).monospace().color(Color32::from_rgb(74, 222, 128)));
                                                ui.end_row();
                                            }
                                        });
                                    });
                            }

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label("Label:");
                                if ui.text_edit_singleline(&mut comp.label).changed() {
                                    edited_circuit = true;
                                }
                            });

                            // Electrical parameter editors
                            let unit = comp.kind.primary_unit();
                            if !unit.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.label(format!("Value ({unit}):"));
                                    let speed = (comp.params.primary_value.abs() * 0.02).max(0.01);
                                    if ui
                                        .add(egui::DragValue::new(&mut comp.params.primary_value).speed(speed))
                                        .changed()
                                    {
                                        edited_circuit = true;
                                    }
                                });
                            }

                            if matches!(comp.kind, ComponentKind::VoltageSource | ComponentKind::Clock) {
                                ui.horizontal(|ui| {
                                    ui.label("Freq (Hz):");
                                    if ui
                                        .add(egui::DragValue::new(&mut comp.params.secondary_value).range(0.0..=100_000.0).speed(0.2))
                                        .changed()
                                    {
                                        edited_circuit = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Duty:");
                                    if ui.add(egui::Slider::new(&mut comp.params.duty_cycle, 0.05..=0.95)).changed() {
                                        edited_circuit = true;
                                    }
                                });
                            }

                            if comp.kind == ComponentKind::Switch {
                                if ui.checkbox(&mut comp.params.state_active, "Switch Closed").changed() {
                                    edited_circuit = true;
                                }
                            }

                            if comp.kind == ComponentKind::Led {
                                let mut rgb = [
                                    comp.params.emission_color.r,
                                    comp.params.emission_color.g,
                                    comp.params.emission_color.b,
                                ];
                                ui.horizontal(|ui| {
                                    ui.label("LED Color:");
                                    if ui.color_edit_button_rgb(&mut rgb).changed() {
                                        comp.params.emission_color = ColorRgba::rgb(rgb[0], rgb[1], rgb[2]);
                                        edited_circuit = true;
                                    }
                                });
                            }

                            // Placement controls
                            ui.add_space(4.0);
                            ui.label(RichText::new("PCB Placement (mm)").strong().size(11.0));
                            ui.horizontal(|ui| {
                                ui.label("X:");
                                if ui.add(egui::DragValue::new(&mut comp.position_mm.x).speed(0.5)).changed() {
                                    edited_circuit = true;
                                }
                                ui.label("Y:");
                                if ui.add(egui::DragValue::new(&mut comp.position_mm.y).speed(0.5)).changed() {
                                    edited_circuit = true;
                                }
                                if ui.small_button("↻ 90°").clicked() {
                                    comp.rotation_deg = (comp.rotation_deg + 90.0) % 360.0;
                                    edited_circuit = true;
                                }
                            });

                            // Pin-to-Net wiring
                            ui.add_space(4.0);
                            ui.label(RichText::new("Pin Nets").strong().size(11.0));
                            for pin in &mut comp.pins {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{:<4}", pin.name)).monospace());
                                    if ui.text_edit_singleline(&mut pin.net_name).changed() {
                                        edited_circuit = true;
                                    }
                                });
                            }

                            ui.add_space(4.0);
                            if ui.button("🗑 Remove Component").clicked() {
                                delete_id = Some(sel_id.clone());
                            }
                        }
                    } else {
                        ui.label("Click any component in the 3D viewport or Outliner to inspect.");
                    }

                    if let Some(del) = delete_id {
                        self.circuit.components.retain(|c| c.id != del);
                        self.selected_component = None;
                        edited_circuit = true;
                    }

                    if edited_circuit {
                        autoroute_board(&mut self.circuit);
                        self.simulator.update_circuit(self.circuit.clone());
                        self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
                        self.mesh_dirty = true;
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(RichText::new("BOARD & RENDER STUDIO").strong().size(11.5).color(Color32::from_rgb(148, 163, 184)));
                    ui.add_space(4.0);

                    // Solder mask swatches
                    ui.label("PCB Solder Mask:");
                    ui.horizontal_wrapped(|ui| {
                        for &mask in SolderMaskColor::all() {
                            let rgb = mask.albedo_rgb();
                            let c32 = Color32::from_rgb(
                                (rgb[0] * 255.0) as u8,
                                (rgb[1] * 255.0) as u8,
                                (rgb[2] * 255.0) as u8,
                            );
                            let selected = self.circuit.board.solder_mask == mask;
                            let btn = egui::Button::new("  ")
                                .fill(c32)
                                .stroke(Stroke::new(
                                    if selected { 2.0_f32 } else { 1.0_f32 },
                                    if selected { Color32::from_rgb(34, 211, 238) } else { Color32::GRAY },
                                ));
                            if ui.add(btn).on_hover_text(mask.display_name()).clicked() {
                                self.circuit.board.solder_mask = mask;
                                self.mesh_dirty = true;
                            }
                        }
                    });

                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("4-LAYER COPPER STACKUP")
                            .strong()
                            .size(11.0)
                            .color(Color32::from_rgb(148, 163, 184)),
                    );
                    let cnt_for = |layer: CopperLayer| -> usize {
                        self.circuit.traces.iter().filter(|t| t.layer == layer).count()
                    };
                    let in1_net = self
                        .circuit
                        .board
                        .layer_stackup
                        .iter()
                        .find(|l| l.name == CopperLayer::Inner1)
                        .and_then(|l| l.net.as_deref())
                        .unwrap_or("GND");
                    let in2_net = self
                        .circuit
                        .board
                        .layer_stackup
                        .iter()
                        .find(|l| l.name == CopperLayer::Inner2)
                        .and_then(|l| l.net.as_deref())
                        .unwrap_or("PWR");
                    let mut layer_changed = false;
                    layer_changed |= ui
                        .checkbox(
                            &mut self.render_settings.show_top_copper,
                            format!("L1 · Top Copper ({})", cnt_for(CopperLayer::Top)),
                        )
                        .changed();
                    layer_changed |= ui
                        .checkbox(
                            &mut self.render_settings.show_inner1_copper,
                            format!("L2 · Inner 1 [{in1_net}] ({})", cnt_for(CopperLayer::Inner1)),
                        )
                        .changed();
                    layer_changed |= ui
                        .checkbox(
                            &mut self.render_settings.show_inner2_copper,
                            format!("L3 · Inner 2 [{in2_net}] ({})", cnt_for(CopperLayer::Inner2)),
                        )
                        .changed();
                    layer_changed |= ui
                        .checkbox(
                            &mut self.render_settings.show_bottom_copper,
                            format!("L4 · Bottom Copper ({})", cnt_for(CopperLayer::Bottom)),
                        )
                        .changed();
                    layer_changed |= ui
                        .checkbox(&mut self.render_settings.show_components, "3D Components")
                        .changed();
                    layer_changed |= ui
                        .add(
                            egui::Slider::new(&mut self.render_settings.layer_explode, 0.0..=1.0)
                                .text("Stackup Explode"),
                        )
                        .changed();
                    if layer_changed {
                        self.mesh_dirty = true;
                    }

                    ui.add_space(4.0);
                    ui.checkbox(&mut self.render_settings.show_current_flow, "Animated Current Flow");
                    ui.add(egui::Slider::new(&mut self.render_settings.current_flow_intensity, 0.0..=2.5).text("Flow Glow"));
                    ui.checkbox(&mut self.render_settings.show_thermal_overlay, "Thermal Heatmap Overlay");
                    ui.add(egui::Slider::new(&mut self.render_settings.thermal_blend, 0.0..=1.0).text("Heat Blend"));
                    ui.add(egui::Slider::new(&mut self.render_settings.bloom_intensity, 0.0..=2.0).text("HDR Bloom"));
                    ui.add(egui::Slider::new(&mut self.render_settings.exposure, 0.5..=2.2).text("Exposure"));
                    ui.checkbox(&mut self.render_settings.show_grid, "Studio CAD Grid");
                    ui.checkbox(&mut self.show_3d_labels, "3D Callout Tags");

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.small_button("Iso Cam").clicked() {
                            self.camera = OrbitCamera::preset_iso();
                        }
                        if ui.small_button("Top Cam").clicked() {
                            self.camera = OrbitCamera::preset_top();
                        }
                        if ui.small_button("Hero Cam").clicked() {
                            self.camera = OrbitCamera::preset_low_hero();
                        }
                    });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(RichText::new("CONNECT-GO GATEWAY").strong().size(11.0).color(Color32::from_rgb(148, 163, 184)));
                    ui.text_edit_singleline(&mut self.server_url);
                });
            });

        // === BOTTOM DOCK: OSCILLOSCOPE, BODE PLOTTER & LIVE YAML ===
        egui::TopBottomPanel::bottom("bottom_dock")
            .resizable(true)
            .default_height(210.0)
            .min_height(130.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.bottom_tab, BottomTab::Oscilloscope, "📈 Oscilloscope");
                    ui.selectable_value(&mut self.bottom_tab, BottomTab::BodeAnalyzer, "〰 AC Bode Plot");
                    ui.selectable_value(&mut self.bottom_tab, BottomTab::DrcErc, "🛡 DRC / ERC");
                    ui.selectable_value(&mut self.bottom_tab, BottomTab::BomExport, "📦 BOM & SPICE");
                    ui.selectable_value(&mut self.bottom_tab, BottomTab::YamlCode, "📄 YAML Code");

                    if self.bottom_tab == BottomTab::BodeAnalyzer {
                        if ui.small_button("⟳ Sweep AC").clicked() {
                            self.ac_results = run_ac_sweep(&self.circuit, &self.sim_config);
                        }
                    } else if self.bottom_tab == BottomTab::YamlCode {
                        if ui.small_button("▶ Compile & Apply YAML").clicked() {
                            match compile_yaml(&self.yaml_buffer) {
                                Ok((c, diags)) => {
                                    self.load_new_circuit(c, None);
                                    self.yaml_status = if diags.is_empty() {
                                        "Compiled cleanly ✓".into()
                                    } else {
                                        format!("Compiled with {} notice(s): {}", diags.len(), diags[0])
                                    };
                                }
                                Err(e) => {
                                    self.yaml_status = format!("Error: {e}");
                                }
                            }
                        }
                        ui.label(RichText::new(&self.yaml_status).size(11.0).color(Color32::from_rgb(148, 163, 184)));
                    }
                });
                ui.separator();

                match self.bottom_tab {
                    BottomTab::Oscilloscope => {
                        let palette = [
                            Color32::from_rgb(34, 211, 238),
                            Color32::from_rgb(245, 158, 11),
                            Color32::from_rgb(74, 222, 128),
                            Color32::from_rgb(244, 114, 182),
                            Color32::from_rgb(167, 139, 250),
                            Color32::from_rgb(251, 146, 60),
                        ];
                        Plot::new("oscilloscope_plot")
                            .legend(Legend::default())
                            .x_axis_label("Time (s)")
                            .y_axis_label("Voltage (V)")
                            .show(ui, |plot_ui| {
                                for (idx, net) in self.probed_nets.iter().enumerate() {
                                    if let Some(buf) = self.scope_history.get(net) {
                                        let pts: PlotPoints = buf.iter().copied().collect();
                                        let col = palette[idx % palette.len()];
                                        plot_ui.line(Line::new(pts).name(net).color(col).width(2.0_f32));
                                    }
                                }
                            });
                    }
                    BottomTab::BodeAnalyzer => {
                        Plot::new("bode_plot")
                            .legend(Legend::default())
                            .x_axis_label("log10(Frequency Hz)")
                            .y_axis_label("Magnitude (dB)")
                            .show(ui, |plot_ui| {
                                for net in &self.probed_nets {
                                    let pts: PlotPoints = self
                                        .ac_results
                                        .iter()
                                        .filter_map(|p| {
                                            p.magnitude_db
                                                .get(net)
                                                .map(|&db| [p.frequency_hz.log10(), db])
                                        })
                                        .collect();
                                    plot_ui.line(Line::new(pts).name(net).width(2.0_f32));
                                }
                            });
                    }
                    BottomTab::DrcErc => {
                        let report = run_drc_erc(&self.circuit, Some(self.simulator.last_frame()));
                        ui.horizontal(|ui| {
                            let badge = if report.passed {
                                RichText::new("✓ DRC/ERC PASSED").strong().color(Color32::from_rgb(74, 222, 128))
                            } else {
                                RichText::new(format!("✕ {} ERRORS", report.error_count))
                                    .strong()
                                    .color(Color32::from_rgb(251, 113, 133))
                            };
                            ui.label(badge);
                            ui.label(format!("{} warnings", report.warning_count));
                        });
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for v in &report.violations {
                                let col = match v.severity {
                                    RuleSeverity::Error => Color32::from_rgb(251, 113, 133),
                                    RuleSeverity::Warning => Color32::from_rgb(245, 158, 11),
                                    RuleSeverity::Info => Color32::from_rgb(56, 189, 248),
                                };
                                if ui
                                    .selectable_label(
                                        false,
                                        RichText::new(format!("[{}] {}", v.code, v.message))
                                            .monospace()
                                            .size(11.0)
                                            .color(col),
                                    )
                                    .clicked()
                                {
                                    if let Some(cid) = &v.component_id {
                                        self.selected_component = Some(cid.clone());
                                        self.mesh_dirty = true;
                                    }
                                }
                            }
                        });
                    }
                    BottomTab::BomExport => {
                        let bom = generate_bom(&self.circuit);
                        ui.label(
                            RichText::new(format!(
                                "BOM: {} components ({} unique parts)  •  Est. Unit Cost: ${:.2}",
                                bom.total_components, bom.unique_lines, bom.estimated_bom_cost_usd
                            ))
                            .monospace(),
                        );
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for line in &bom.lines {
                                ui.label(
                                    RichText::new(format!(
                                        "{:>2}x  {:<14}  {:<12}  {:<16}  {}  (${:.2})",
                                        line.quantity,
                                        line.part_number,
                                        line.value,
                                        line.footprint,
                                        line.designators.join(", "),
                                        line.extended_cost_usd
                                    ))
                                    .monospace()
                                    .size(11.0),
                                );
                            }
                        });
                    }
                    BottomTab::YamlCode => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.yaml_buffer)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(10),
                            );
                        });
                    }
                }
            });

        // === CENTRAL WORKSPACE VIEWPORT (3D WGPU / 2D SCHEMATIC / SPLIT) ===
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(10, 13, 18)))
            .show(ctx, |ui| match self.viewport_tab {
                ViewportTab::Hardware3D => self.draw_3d_viewport(ui, frame),
                ViewportTab::Schematic2D => {
                    let lf = self.simulator.last_frame().clone();
                    draw_schematic_canvas(ui, &self.circuit, &lf, &mut self.selected_component);
                }
                ViewportTab::Split => {
                    let total = ui.available_size();
                    ui.horizontal(|ui| {
                        ui.allocate_ui(egui::vec2(total.x * 0.56, total.y), |ui| {
                            self.draw_3d_viewport(ui, frame);
                        });
                        ui.allocate_ui(egui::vec2(total.x * 0.44, total.y), |ui| {
                            let lf = self.simulator.last_frame().clone();
                            draw_schematic_canvas(ui, &self.circuit, &lf, &mut self.selected_component);
                        });
                    });
                }
            });
    }
}

impl OpenCircuitApp {
    fn draw_3d_viewport(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let avail = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());

        let ppp = ui.ctx().pixels_per_point();
        let target_w = ((rect.width() * ppp).round() as u32).clamp(128, 3840);
        let target_h = ((rect.height() * ppp).round() as u32).clamp(128, 2160);

        // Camera orbit / pan / zoom / raycast click pick
        if response.dragged_by(egui::PointerButton::Primary) {
            let delta = response.drag_delta();
            if ui.input(|i| i.modifiers.shift) {
                self.camera.pan(delta.x, delta.y);
            } else {
                self.camera.orbit(delta.x, delta.y);
            }
        }
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let delta = response.drag_delta();
            self.camera.pan(delta.x, delta.y);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.camera.zoom(scroll * 0.012);
            }
        }
        if response.clicked() {
            if let Some(pos) = response.interact_pointer_pos() {
                let uv_x = (pos.x - rect.left()) / rect.width().max(1.0);
                let uv_y = (pos.y - rect.top()) / rect.height().max(1.0);
                if let Some(hit) = self.renderer.pick_component(&self.camera, uv_x, uv_y) {
                    self.selected_component = Some(hit);
                    self.mesh_dirty = true;
                }
            }
        }

        // Render via wgpu offscreen pipeline and present to egui texture!
        if let Some(rs) = frame.wgpu_render_state() {
            let resized = self.renderer.resize(&rs.device, target_w, target_h);
            if resized {
                if let Some(tex_id) = self.viewport_tex_id {
                    rs.renderer.write().update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        self.renderer.output_view(),
                        wgpu::FilterMode::Linear,
                        tex_id,
                    );
                }
            }

            if self.mesh_dirty {
                self.renderer.upload_scene(
                    &rs.device,
                    &self.circuit,
                    Some(self.simulator.last_frame()),
                    self.selected_component.as_deref(),
                    &self.render_settings,
                );
                self.mesh_dirty = false;
            }

            self.renderer.render(
                &rs.device,
                &rs.queue,
                &self.camera,
                &self.render_settings,
                self.anim_time,
            );

            if let Some(tex_id) = self.viewport_tex_id {
                ui.painter().image(
                    tex_id,
                    rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
        }

        // Crisp 3D projected component callout badges over viewport
        if self.show_3d_labels {
            let aspect = rect.width() / rect.height().max(1.0);
            let painter = ui.painter_at(rect);
            let lf = self.simulator.last_frame();
            for comp in &self.circuit.components {
                let world = Vec3::new(comp.position_mm.x as f32, 6.2, comp.position_mm.y as f32);
                if let Some((u, v)) = self.camera.project_to_uv(world, aspect) {
                    if (0.02..=0.98).contains(&u) && (0.02..=0.98).contains(&v) {
                        let sp = Pos2::new(rect.left() + u * rect.width(), rect.top() + v * rect.height());
                        let is_sel = self.selected_component.as_deref() == Some(comp.id.as_str());
                        let temp = lf
                            .component_states
                            .get(&comp.id)
                            .map(|s| s.temperature_c)
                            .unwrap_or(25.0);
                        let label = if is_sel {
                            format!("{} · {:.0}°C", comp.id, temp)
                        } else {
                            comp.id.clone()
                        };
                        let bg = if is_sel {
                            Color32::from_rgba_unmultiplied(14, 116, 144, 215)
                        } else {
                            Color32::from_rgba_unmultiplied(12, 16, 24, 165)
                        };
                        let galley = painter.layout_no_wrap(
                            label,
                            FontId::monospace(10.0),
                            if is_sel { Color32::WHITE } else { Color32::from_rgb(203, 213, 225) },
                        );
                        let pill = Rect::from_center_size(sp, galley.size() + egui::vec2(8.0, 4.0));
                        painter.rect_filled(pill, 3.0, bg);
                        painter.galley(pill.min + egui::vec2(4.0, 2.0), galley, Color32::WHITE);
                    }
                }
            }
        }

        // Top-left floating viewport badge
        let hud_pos = rect.left_top() + egui::vec2(12.0, 10.0);
        let hud_text = format!(
            "{}  •  {}  •  {} parts",
            self.circuit.name,
            self.render_settings.mode.display_name(),
            self.circuit.components.len()
        );
        ui.painter().text(
            hud_pos,
            egui::Align2::LEFT_TOP,
            hud_text,
            FontId::monospace(11.0),
            Color32::from_rgba_unmultiplied(226, 232, 240, 200),
        );
    }
}

fn default_probed_nets(circuit: &Circuit) -> BTreeSet<String> {
    circuit
        .nets
        .iter()
        .filter(|n| !n.is_ground)
        .take(4)
        .map(|n| n.name.clone())
        .collect()
}

fn apply_studio_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(17, 21, 29);
    visuals.window_fill = Color32::from_rgb(19, 24, 34);
    visuals.extreme_bg_color = Color32::from_rgb(11, 14, 20);
    visuals.selection.bg_fill = Color32::from_rgb(14, 116, 144);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(34, 211, 238));
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(36, 45, 62));
    ctx.set_visuals(visuals);
}

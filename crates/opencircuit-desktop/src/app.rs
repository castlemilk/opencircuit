use crate::schematic::draw_schematic_canvas;
use eframe::egui;
use egui::{Color32, FontId, Pos2, Rect, RichText, Stroke};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use glam::Vec3;
use opencircuit_core::*;
use opencircuit_render::{HardwareRenderer, OrbitCamera};
use opencircuit_sim::{run_ac_sweep, run_declared_analyses, LiveSimulator};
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
    LabNotebook,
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

    // Shared embedded SQLite WAL Lab Notebook (synced via Connect-Go /api/v1/state/*)
    lab_loaded_once: bool,
    lab_status: String,
    lab_stats_summary: String,
    lab_runs: Vec<serde_json::Value>,
    lab_revisions: Vec<serde_json::Value>,
    lab_notes: Vec<serde_json::Value>,
    lab_events: Vec<serde_json::Value>,
    lab_note_input: String,
    lab_selected_run_idx: Option<usize>,
    lab_analyses_summary: String,
    lab_analyses_report: Option<opencircuit_sim::DeclaredAnalysesReport>,
    lab_system_summary: String,
    system_3d_mode: bool,
    system_3d_stacked: bool,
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
            lab_loaded_once: false,
            lab_status: "Click Refresh SQLite to load shared WAL ledger".into(),
            lab_stats_summary: "SQLite WAL · idle".into(),
            lab_runs: Vec::new(),
            lab_revisions: Vec::new(),
            lab_notes: Vec::new(),
            lab_events: Vec::new(),
            lab_note_input: String::new(),
            lab_selected_run_idx: None,
            lab_analyses_summary: String::new(),
            lab_analyses_report: None,
            lab_system_summary: String::new(),
            system_3d_mode: false,
            system_3d_stacked: true,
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
        self.system_3d_mode = false;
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

    fn lab_http_client(&self) -> Result<reqwest::blocking::Client, reqwest::Error> {
        reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()
    }

    fn refresh_lab_notebook(&mut self) {
        let base = self.server_url.trim_end_matches('/').to_string();
        let client = match self.lab_http_client() {
            Ok(c) => c,
            Err(e) => {
                self.lab_status = format!("HTTP client error: {e}");
                return;
            }
        };

        // 1. Live SQLite WAL health & row counts
        match client.get(format!("{base}/api/v1/state/stats")).send() {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(val) = resp.json::<serde_json::Value>() {
                    if val.get("sqlite").and_then(|v| v.as_bool()).unwrap_or(false) {
                        if let Some(st) = val.get("stats") {
                            let mode = st.get("journalMode").and_then(|v| v.as_str()).unwrap_or("wal");
                            let proj = st.get("projectsCount").and_then(|v| v.as_i64()).unwrap_or(0);
                            let runs = st.get("simRunsCount").and_then(|v| v.as_i64()).unwrap_or(0);
                            let notes = st.get("annotationsCount").and_then(|v| v.as_i64()).unwrap_or(0);
                            let kb = st.get("sizeBytes").and_then(|v| v.as_i64()).unwrap_or(0) as f64 / 1024.0;
                            self.lab_stats_summary = format!(
                                "SQLite ({mode}) · {proj} projects · {runs} runs · {notes} notes · {kb:.1} KB"
                            );
                            self.lab_status = "Connected to shared SQLite WAL ✓".into();
                        }
                    } else {
                        self.lab_stats_summary = "Gateway active (non-SQLite driver)".into();
                        self.lab_status = "Start server with -storage-driver sqlite".into();
                    }
                }
            }
            Ok(resp) => {
                self.lab_status = format!("Gateway HTTP {}", resp.status());
                return;
            }
            Err(_) => {
                self.lab_stats_summary = "SQLite gateway offline".into();
                self.lab_status = format!("Start gateway at {base} to share SQLite Lab with Browser Studio");
                return;
            }
        }

        // 2. Shared Simulation Runs Ledger
        if let Ok(resp) = client.get(format!("{base}/api/v1/state/runs")).send() {
            if let Ok(val) = resp.json::<serde_json::Value>() {
                if let Some(arr) = val.get("runs").and_then(|v| v.as_array()) {
                    self.lab_runs = arr.clone();
                    if self.lab_selected_run_idx.map(|i| i >= self.lab_runs.len()).unwrap_or(false) {
                        self.lab_selected_run_idx = None;
                    }
                }
            }
        }

        // 3. Engineering Annotations
        if let Ok(resp) = client.get(format!("{base}/api/v1/state/annotations")).send() {
            if let Ok(val) = resp.json::<serde_json::Value>() {
                if let Some(arr) = val.get("annotations").and_then(|v| v.as_array()) {
                    self.lab_notes = arr.clone();
                }
            }
        }

        // 4. Workspace Audit Events
        if let Ok(resp) = client.get(format!("{base}/api/v1/state/events")).send() {
            if let Ok(val) = resp.json::<serde_json::Value>() {
                if let Some(arr) = val.get("events").and_then(|v| v.as_array()) {
                    self.lab_events = arr.clone();
                }
            }
        }

        // 5. Provenance Revision Checkpoints (YAML restorable across Studio & Desktop)
        if let Ok(resp) = client.get(format!("{base}/api/v1/state/revisions")).send() {
            if let Ok(val) = resp.json::<serde_json::Value>() {
                if let Some(arr) = val.get("revisions").and_then(|v| v.as_array()) {
                    self.lab_revisions = arr.clone();
                }
            }
        }
    }

    fn save_lab_revision(&mut self) {
        let base = self.server_url.trim_end_matches('/').to_string();
        let client = match self.lab_http_client() {
            Ok(c) => c,
            Err(e) => {
                self.lab_status = format!("HTTP client error: {e}");
                return;
            }
        };
        let drc = run_drc_erc(&self.circuit, Some(self.simulator.last_frame()));
        let snap = build_canonical_snapshot(&self.circuit);
        let yaml = export_yaml(&self.circuit).unwrap_or_default();
        let payload = serde_json::json!({
            "projectId": format!("desktop-{}", self.active_preset),
            "circuitId": self.circuit.id,
            "label": format!("Desktop Checkpoint · {}", self.circuit.name),
            "note": format!("{} parts, {} nets, {} DRC errors", self.circuit.components.len(), self.circuit.nets.len(), drc.error_count),
            "sourceSha256": snap.source_sha256,
            "simSemanticSha256": snap.sim_semantic_sha256,
            "partsCount": self.circuit.components.len(),
            "netsCount": self.circuit.nets.len(),
            "drcErrors": drc.error_count,
            "yaml": yaml,
            "author": "desktop",
        });
        match client.post(format!("{base}/api/v1/state/revisions")).json(&payload).send() {
            Ok(resp) if resp.status().is_success() => {
                self.status_toast = "Saved restorable YAML checkpoint to SQLite WAL".into();
                self.refresh_lab_notebook();
            }
            Ok(resp) => self.lab_status = format!("Revision save failed: HTTP {}", resp.status()),
            Err(e) => self.lab_status = format!("SQLite gateway unreachable: {e}"),
        }
    }

    fn run_pillar8_analyses(&mut self) {
        let rep = run_declared_analyses(&self.circuit);
        if !rep.has_analyses {
            self.lab_analyses_summary =
                "No analyses: declared (load 'Mixed-Signal Schmitt Sensor + PVT/DFT Suite')".into();
            return;
        }
        let cpk_txt = rep
            .monte_carlo
            .as_ref()
            .and_then(|m| m.cpk)
            .map(|c| format!(" · Cpk={c:.2}"))
            .unwrap_or_default();
        let bw_txt = rep
            .ac_sweep
            .as_ref()
            .and_then(|a| a.bandwidth_3db_hz)
            .map(|hz| format!(" · BW={:.1}kHz", hz / 1000.0))
            .unwrap_or_default();
        self.lab_analyses_summary = format!(
            "Pillar 8/9: {} {}/{} ({:.1}ms · {} corners{}{})",
            if rep.all_passed { "✓ PASS" } else { "✕ FAIL" },
            rep.passed_checks,
            rep.total_checks,
            rep.wall_time_ms,
            rep.corners.len(),
            cpk_txt,
            bw_txt
        );
        self.lab_analyses_report = Some(rep);
        self.status_toast = self.lab_analyses_summary.clone();
    }

    fn run_pillar10_system_verify(&mut self) {
        match opencircuit_core::parse_system_manifest(
            opencircuit_core::sample_dual_board_system_yaml(),
        )
        .and_then(|m| opencircuit_core::compile_and_verify_system(&m))
        {
            Ok(rep) => {
                self.lab_system_summary = format!(
                    "Pillar 10 System: {} · {} PCBs · {}W · ΔVmax={:.1}mV · Loss={:.1}mW · {} BOM SKUs · sha={}…",
                    if rep.passed { "✓ PASS" } else { "✕ FAIL" },
                    rep.board_count,
                    rep.total_wires,
                    rep.worst_vdrop_mv,
                    rep.total_harness_loss_mw,
                    rep.bom.len(),
                    &rep.system_sha256[..10]
                );
                self.status_toast = self.lab_system_summary.clone();
            }
            Err(e) => {
                self.lab_system_summary = format!("System verify error: {e}");
            }
        }
    }

    fn record_lab_run(&mut self) {
        let base = self.server_url.trim_end_matches('/').to_string();
        let client = match self.lab_http_client() {
            Ok(c) => c,
            Err(e) => {
                self.lab_status = format!("HTTP client error: {e}");
                return;
            }
        };
        let frame = self.simulator.last_frame();
        let drc = run_drc_erc(&self.circuit, Some(frame));
        let assertions = evaluate_circuit_assertions(&self.circuit, Some(frame), &drc);
        let snap = build_canonical_snapshot(&self.circuit);
        let payload = serde_json::json!({
            "projectId": format!("desktop-{}", self.active_preset),
            "circuitId": self.circuit.id,
            "circuitName": self.circuit.name,
            "kind": "mna_verify",
            "sourceSha256": snap.source_sha256,
            "simSemanticSha256": snap.sim_semantic_sha256,
            "activeVariant": self.circuit.active_variant.clone().unwrap_or_default(),
            "peakTempC": frame.peak_temperature_c,
            "totalPowerW": frame.total_power_w,
            "drcErrors": drc.error_count,
            "drcWarnings": drc.warning_count,
            "assertionsPassed": assertions.passed,
            "assertionsTotal": assertions.total,
            "noiseEmitters": self.circuit.spatial_noise_probes.iter().filter(|p| p.enabled).count(),
            "label": format!("Desktop · {}", self.circuit.name),
            "notes": format!("Recorded from Native Rust Desktop (t={:.3}s)", frame.time_s),
        });
        match client
            .post(format!("{base}/api/v1/state/runs"))
            .json(&payload)
            .send()
        {
            Ok(resp) if resp.status().is_success() => {
                self.status_toast = format!(
                    "Recorded run in SQLite WAL (sim_sha256: {})",
                    &snap.sim_semantic_sha256[..10.min(snap.sim_semantic_sha256.len())]
                );
                self.refresh_lab_notebook();
                self.lab_selected_run_idx = if self.lab_runs.is_empty() { None } else { Some(0) };
            }
            Ok(resp) => {
                self.lab_status = format!("Failed to record run: HTTP {}", resp.status());
            }
            Err(e) => {
                self.lab_status = format!("SQLite gateway unreachable: {e}");
            }
        }
    }

    fn pin_lab_note(&mut self) {
        let body = self.lab_note_input.trim().to_string();
        if body.is_empty() {
            return;
        }
        let base = self.server_url.trim_end_matches('/').to_string();
        let client = match self.lab_http_client() {
            Ok(c) => c,
            Err(e) => {
                self.lab_status = format!("HTTP client error: {e}");
                return;
            }
        };
        let (target_type, target_id) = match &self.selected_component {
            Some(cid) => ("component", cid.clone()),
            None => ("board", self.circuit.id.clone()),
        };
        let payload = serde_json::json!({
            "projectId": format!("desktop-{}", self.active_preset),
            "circuitId": self.circuit.id,
            "targetType": target_type,
            "targetId": target_id,
            "body": body,
            "status": "open",
            "author": "desktop",
        });
        match client
            .post(format!("{base}/api/v1/state/annotations"))
            .json(&payload)
            .send()
        {
            Ok(resp) if resp.status().is_success() => {
                self.lab_note_input.clear();
                self.status_toast = format!("Pinned note to {target_type} {target_id} in SQLite WAL");
                self.refresh_lab_notebook();
            }
            Ok(resp) => {
                self.lab_status = format!("Failed to pin note: HTTP {}", resp.status());
            }
            Err(e) => {
                self.lab_status = format!("SQLite gateway unreachable: {e}");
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
                    ui.selectable_value(&mut self.bottom_tab, BottomTab::LabNotebook, "🗄 SQLite Lab");

                    if self.bottom_tab == BottomTab::BodeAnalyzer {
                        if ui.small_button("⟳ Sweep AC").clicked() {
                            self.ac_results = run_ac_sweep(&self.circuit, &self.sim_config);
                        }
                    } else if self.bottom_tab == BottomTab::LabNotebook {
                        if !self.lab_loaded_once {
                            self.lab_loaded_once = true;
                            self.refresh_lab_notebook();
                        }
                        if ui.small_button("⟳ Refresh SQLite").clicked() {
                            self.refresh_lab_notebook();
                        }
                        if ui.small_button("● Record Run").clicked() {
                            self.record_lab_run();
                        }
                        if ui.small_button("💾 Save Checkpoint").clicked() {
                            self.save_lab_revision();
                        }
                        if ui.small_button("▶ Run PVT/Cpk").clicked() {
                            self.run_pillar8_analyses();
                        }
                        if ui.small_button("🔗 2-Board System").clicked() {
                            self.run_pillar10_system_verify();
                        }
                        let sys_3d_lbl = if self.system_3d_mode {
                            "✕ Exit 3D System"
                        } else {
                            "🧊 3D Stacked System"
                        };
                        if ui.small_button(sys_3d_lbl).clicked() {
                            self.system_3d_mode = !self.system_3d_mode;
                            if self.system_3d_mode {
                                self.run_pillar10_system_verify();
                            }
                            self.mesh_dirty = true;
                        }
                        if ui.small_button("📐 System .STEP").clicked() {
                            let src = if self.system_3d_stacked {
                                opencircuit_core::sample_stacked_mezzanine_system_yaml()
                            } else {
                                opencircuit_core::sample_dual_board_system_yaml()
                            };
                            if let Ok(m) = opencircuit_core::parse_system_manifest(src) {
                                if let Ok(step) = opencircuit_core::export_system_step_ap214(&m) {
                                    let path = format!("{}.assembly.step", m.id);
                                    let _ = std::fs::write(&path, &step);
                                    let solids = step.matches("MANIFOLD_SOLID_BREP").count();
                                    self.status_toast = format!(
                                        "Exported multi-board STEP AP214 -> {path} ({solids} solids, {:.1} KB)",
                                        step.len() as f64 / 1024.0
                                    );
                                }
                            }
                        }
                        if ui.small_button("⚡ System .CIR").clicked() {
                            let src = if self.system_3d_stacked {
                                opencircuit_core::sample_stacked_mezzanine_system_yaml()
                            } else {
                                opencircuit_core::sample_dual_board_system_yaml()
                            };
                            if let Ok(m) = opencircuit_core::parse_system_manifest(src) {
                                if let Ok(cir) = opencircuit_core::export_system_spice_netlist(&m) {
                                    let path = format!("{}.system.cir", m.id);
                                    let _ = std::fs::write(&path, &cir);
                                    self.status_toast = format!(
                                        "Exported multi-board hierarchical SPICE -> {path} ({:.1} KB)",
                                        cir.len() as f64 / 1024.0
                                    );
                                }
                            }
                        }
                        if ui.small_button("📋 System Dossier").clicked() {
                            let src = if self.system_3d_stacked {
                                opencircuit_core::sample_stacked_mezzanine_system_yaml()
                            } else {
                                opencircuit_core::sample_dual_board_system_yaml()
                            };
                            if let Ok(m) = opencircuit_core::parse_system_manifest(src) {
                                if let Ok(rep) = opencircuit_core::compile_and_verify_system(&m) {
                                    let md = opencircuit_core::export_system_signoff_markdown(&rep);
                                    let path = format!("{}.signoff.md", m.id);
                                    let _ = std::fs::write(&path, &md);
                                    self.status_toast = format!(
                                        "Exported 5-gate System Sign-Off Dossier -> {path} ({:.1} KB)",
                                        md.len() as f64 / 1024.0
                                    );
                                }
                            }
                        }
                        if ui.small_button("📦 Release .ZIP").clicked() {
                            let src = if self.system_3d_stacked {
                                opencircuit_core::sample_stacked_mezzanine_system_yaml()
                            } else {
                                opencircuit_core::sample_dual_board_system_yaml()
                            };
                            if let Ok(m) = opencircuit_core::parse_system_manifest(src) {
                                if let Ok((zip_bytes, sum)) =
                                    opencircuit_core::build_system_release_zip_bytes(&m, Some(src), None)
                                {
                                    let path = format!("{}.release.zip", m.id);
                                    let _ = std::fs::write(&path, &zip_bytes);
                                    self.status_toast = format!(
                                        "Exported System Release .ZIP -> {path} ({} files, {:.1} KB, sha={}…)",
                                        sum.file_count,
                                        zip_bytes.len() as f64 / 1024.0,
                                        &sum.zip_sha256[..10]
                                    );
                                }
                            }
                        }
                        ui.label(
                            RichText::new(&self.lab_stats_summary)
                                .monospace()
                                .size(11.0)
                                .color(Color32::from_rgb(34, 211, 238)),
                        );
                        ui.label(
                            RichText::new(&self.lab_status)
                                .size(11.0)
                                .color(Color32::from_rgb(148, 163, 184)),
                        );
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
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("📄 Schematic .SVG").clicked() {
                                let svg = opencircuit_core::export_schematic_drawing_svg(&self.circuit);
                                let path = format!("{}.schematic.svg", self.circuit.id);
                                let _ = std::fs::write(&path, &svg);
                                self.status_toast = format!(
                                    "Exported ISO-7200 Schematic Print Sheet -> {path} ({:.1} KB)",
                                    svg.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("📐 Assembly .SVG").clicked() {
                                let svg = opencircuit_core::export_assembly_drawing_svg(&self.circuit);
                                let path = format!("{}.assembly.svg", self.circuit.id);
                                let _ = std::fs::write(&path, &svg);
                                self.status_toast = format!(
                                    "Exported ISO-7200 Assembly Drawing -> {path} ({:.1} KB)",
                                    svg.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("📕 Print Pack .PDF").clicked() {
                                let pdf = opencircuit_core::export_print_pack_pdf(&self.circuit);
                                let path = format!("{}.printpack.pdf", self.circuit.id);
                                let _ = std::fs::write(&path, &pdf);
                                self.status_toast = format!(
                                    "Exported 3-page ISO-32000 Print Pack -> {path} ({:.1} KB)",
                                    pdf.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("🧩 KiCad .SCH").clicked() {
                                let sch = opencircuit_core::export_kicad_sch(&self.circuit);
                                let path = format!("{}.kicad_sch", self.circuit.id);
                                let _ = std::fs::write(&path, &sch);
                                self.status_toast = format!(
                                    "Exported KiCad 8/9 Schematic -> {path} ({:.1} KB)",
                                    sch.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("🟢 KiCad .PCB").clicked() {
                                let pcb = opencircuit_core::export_kicad_pcb(&self.circuit);
                                let path = format!("{}.kicad_pcb", self.circuit.id);
                                let _ = std::fs::write(&path, &pcb);
                                self.status_toast = format!(
                                    "Exported KiCad 8/9 PCB Layout -> {path} ({:.1} KB)",
                                    pcb.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("⚡ SPICE .SUBCKT").clicked() {
                                let sub = opencircuit_core::export_spice_subckt(&self.circuit);
                                let path = format!("{}.subckt.cir", self.circuit.id);
                                let _ = std::fs::write(&path, &sub);
                                self.status_toast = format!(
                                    "Exported hierarchical SPICE .SUBCKT -> {path} ({:.1} KB)",
                                    sub.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("📥 Import Sample .SUBCKT").clicked() {
                                if let Ok(imp) = opencircuit_core::import_spice_subckt_to_circuit(
                                    opencircuit_core::sample_spice_subckt(),
                                ) {
                                    let msg = format!(
                                        "Imported SPICE .SUBCKT {} ({} elements, {} ports)",
                                        imp.name, imp.component_count, imp.ports.len()
                                    );
                                    self.load_new_circuit(imp.circuit, None);
                                    self.status_toast = msg;
                                }
                            }
                            if ui.small_button("📦 BOM .CSV").clicked() {
                                let csv = opencircuit_core::export_bom_csv(&self.circuit);
                                let path = format!("{}_bom.csv", self.circuit.id);
                                let _ = std::fs::write(&path, &csv);
                                self.status_toast = format!(
                                    "Exported Distributor BOM CSV -> {path} ({:.1} KB)",
                                    csv.len() as f64 / 1024.0
                                );
                            }
                            if ui.small_button("📋 iBOM .HTML").clicked() {
                                let html = opencircuit_core::export_interactive_bom_html(&self.circuit);
                                let path = format!("{}.ibom.html", self.circuit.id);
                                let _ = std::fs::write(&path, &html);
                                self.status_toast = format!(
                                    "Exported Interactive HTML BOM -> {path} ({:.1} KB)",
                                    html.len() as f64 / 1024.0
                                );
                            }
                        });
                        ui.separator();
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
                    BottomTab::LabNotebook => {
                        let avail = ui.available_size();
                        let (live_peak_temp, live_total_power, live_drc_errors, live_sim_sha) = {
                            let lf = self.simulator.last_frame();
                            let drc = run_drc_erc(&self.circuit, Some(lf));
                            let snap = build_canonical_snapshot(&self.circuit);
                            (
                                lf.peak_temperature_c,
                                lf.total_power_w,
                                drc.error_count as i64,
                                snap.sim_semantic_sha256,
                            )
                        };
                        ui.horizontal_top(|ui| {
                            // Left column: Shared SQLite WAL Run Ledger + Live Delta Compare
                            ui.allocate_ui(egui::vec2((avail.x * 0.56).max(260.0), avail.y), |ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(format!("RECORDED SIMULATION RUNS ({})", self.lab_runs.len()))
                                            .strong()
                                            .size(11.0)
                                            .color(Color32::from_rgb(148, 163, 184)),
                                    );
                                    if let Some(sel_idx) = self.lab_selected_run_idx {
                                        if let Some(run) = self.lab_runs.get(sel_idx) {
                                            let r_temp = run.get("peakTempC").and_then(|v| v.as_f64()).unwrap_or(25.0);
                                            let r_pwr = run.get("totalPowerW").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                            let r_drc = run.get("drcErrors").and_then(|v| v.as_i64()).unwrap_or(0);
                                            let r_sha = run.get("simSemanticSha256").and_then(|v| v.as_str()).unwrap_or("");
                                            let d_temp = live_peak_temp - r_temp;
                                            let d_pwr = live_total_power - r_pwr;
                                            let d_drc = live_drc_errors - r_drc;
                                            let sha_badge = if !r_sha.is_empty() && r_sha == live_sim_sha {
                                                "sim_sha256 MATCH ✓"
                                            } else {
                                                "sim_sha256 CHANGED"
                                            };
                                            ui.label(
                                                RichText::new(format!(
                                                    "Δ vs Live: Temp {:+.1}°C | Power {:+.3}W | DRC {:+} | {sha_badge}",
                                                    d_temp, d_pwr, d_drc
                                                ))
                                                .monospace()
                                                .size(11.0)
                                                .color(Color32::from_rgb(245, 158, 11)),
                                            );
                                        }
                                    }
                                    egui::ScrollArea::vertical().id_salt("lab_runs_scroll").show(ui, |ui| {
                                        if self.lab_runs.is_empty() {
                                            ui.label(
                                                RichText::new("No recorded runs yet — click '● Record Run' to commit a snapshot with SHA-256 receipts to opencircuit.db.")
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                        }
                                        for (idx, run) in self.lab_runs.iter().enumerate() {
                                            let lbl = run.get("label").and_then(|v| v.as_str())
                                                .filter(|s| !s.is_empty())
                                                .or_else(|| run.get("circuitName").and_then(|v| v.as_str()))
                                                .unwrap_or("Run");
                                            let temp = run.get("peakTempC").and_then(|v| v.as_f64()).unwrap_or(25.0);
                                            let pwr = run.get("totalPowerW").and_then(|v| v.as_f64()).unwrap_or(0.0);
                                            let errs = run.get("drcErrors").and_then(|v| v.as_i64()).unwrap_or(0);
                                            let ap = run.get("assertionsPassed").and_then(|v| v.as_i64()).unwrap_or(0);
                                            let at = run.get("assertionsTotal").and_then(|v| v.as_i64()).unwrap_or(0);
                                            let sha = run.get("simSemanticSha256").and_then(|v| v.as_str()).unwrap_or("--------");
                                            let short_sha = &sha[..8.min(sha.len())];
                                            let col = if errs == 0 {
                                                Color32::from_rgb(74, 222, 128)
                                            } else {
                                                Color32::from_rgb(251, 113, 133)
                                            };
                                            let line = format!(
                                                "{lbl:<24}  {temp:>5.1}°C  {pwr:>6.3}W  DRC:{errs}  TDD:{ap}/{at}  #{short_sha}"
                                            );
                                            let selected = self.lab_selected_run_idx == Some(idx);
                                            if ui
                                                .selectable_label(selected, RichText::new(line).monospace().size(11.0).color(col))
                                                .clicked()
                                            {
                                                self.lab_selected_run_idx = Some(idx);
                                            }
                                        }
                                    });
                                });
                            });

                            ui.separator();

                            // Right column: Pinned Review Annotations + Audit Events
                            ui.vertical(|ui| {
                                let target_hint = self
                                    .selected_component
                                    .as_deref()
                                    .unwrap_or("board");
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("NOTES ({}) · Target: {target_hint}", self.lab_notes.len()))
                                            .strong()
                                            .size(11.0)
                                            .color(Color32::from_rgb(148, 163, 184)),
                                    );
                                });
                                let mut pin_clicked = false;
                                ui.horizontal(|ui| {
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut self.lab_note_input)
                                            .hint_text("Pin review note to SQLite WAL...")
                                            .desired_width((avail.x * 0.30).max(160.0)),
                                    );
                                    if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                        pin_clicked = true;
                                    }
                                    if ui.small_button("+ Pin Note").clicked() {
                                        pin_clicked = true;
                                    }
                                });
                                if pin_clicked {
                                    self.pin_lab_note();
                                }
                                egui::ScrollArea::vertical().id_salt("lab_notes_events_scroll").show(ui, |ui| {
                                    for note in self.lab_notes.iter().take(12) {
                                        let target = note.get("targetId").and_then(|v| v.as_str()).unwrap_or("board");
                                        let author = note.get("author").and_then(|v| v.as_str()).unwrap_or("eng");
                                        let body = note.get("body").and_then(|v| v.as_str()).unwrap_or("");
                                        ui.label(
                                            RichText::new(format!("[{target} · {author}] {body}"))
                                                .size(11.0)
                                                .color(Color32::from_rgb(226, 232, 240)),
                                        );
                                    }
                                    if !self.lab_analyses_summary.is_empty() {
                                        ui.label(
                                            RichText::new(&self.lab_analyses_summary)
                                                .monospace()
                                                .size(11.0)
                                                .color(Color32::from_rgb(74, 222, 128)),
                                        );
                                    }
                                    if let Some(rep) = &self.lab_analyses_report {
                                        if let Some(mc) = &rep.monte_carlo {
                                            let bars: String = mc
                                                .histogram
                                                .iter()
                                                .map(|b| match b.count {
                                                    0 => '▁',
                                                    1 => '▂',
                                                    2 => '▃',
                                                    3 => '▄',
                                                    4..=5 => '▆',
                                                    _ => '█',
                                                })
                                                .collect();
                                            ui.label(
                                                RichText::new(format!(
                                                    "MC({}t · {:.1}% yield · Cpk={:.2}): [{}]",
                                                    mc.trials,
                                                    mc.yield_pct,
                                                    mc.cpk.unwrap_or(0.0),
                                                    bars
                                                ))
                                                .monospace()
                                                .size(10.5)
                                                .color(Color32::from_rgb(56, 189, 248)),
                                            );
                                        }
                                        for c in &rep.corners {
                                            ui.label(
                                                RichText::new(format!(
                                                    "  {} {:>4.0}°C Vdd={:>3.0}% Peak={:.1}°C {}",
                                                    c.name,
                                                    c.ambient_temp_c,
                                                    c.supply_scale * 100.0,
                                                    c.peak_temperature_c,
                                                    if c.passed { "✓" } else { "✕" }
                                                ))
                                                .monospace()
                                                .size(10.0)
                                                .color(if c.passed {
                                                    Color32::from_rgb(148, 163, 184)
                                                } else {
                                                    Color32::from_rgb(248, 113, 113)
                                                }),
                                            );
                                        }
                                    }
                                    if !self.lab_system_summary.is_empty() {
                                        ui.label(
                                            RichText::new(&self.lab_system_summary)
                                                .monospace()
                                                .size(10.5)
                                                .color(Color32::from_rgb(250, 204, 21)),
                                        );
                                    }
                                    let mut restore_yaml: Option<String> = None;
                                    if !self.lab_revisions.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(format!("RESTORABLE CHECKPOINTS ({})", self.lab_revisions.len()))
                                                .strong()
                                                .size(10.5)
                                                .color(Color32::from_rgb(148, 163, 184)),
                                        );
                                        for rev in self.lab_revisions.iter().take(6) {
                                            let lbl = rev.get("label").and_then(|v| v.as_str()).unwrap_or("Checkpoint");
                                            let author = rev.get("author").and_then(|v| v.as_str()).unwrap_or("studio");
                                            let yaml_opt = rev.get("yaml").and_then(|v| v.as_str());
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("{lbl} ({author})"))
                                                        .size(10.5)
                                                        .color(Color32::from_rgb(203, 213, 225)),
                                                );
                                                if let Some(y) = yaml_opt {
                                                    if !y.trim().is_empty() && ui.small_button("Restore").clicked() {
                                                        restore_yaml = Some(y.to_string());
                                                    }
                                                }
                                            });
                                        }
                                    }
                                    if let Some(yaml) = restore_yaml {
                                        if let Ok((c, _)) = compile_yaml(&yaml) {
                                            self.load_new_circuit(c, None);
                                            self.status_toast = "Restored circuit revision checkpoint from SQLite WAL ✓".into();
                                        }
                                    }
                                    if !self.lab_events.is_empty() {
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(format!("AUDIT TIMELINE ({})", self.lab_events.len()))
                                                .strong()
                                                .size(10.5)
                                                .color(Color32::from_rgb(148, 163, 184)),
                                        );
                                        for ev in self.lab_events.iter().take(8) {
                                            let actor = ev.get("actor").and_then(|v| v.as_str()).unwrap_or("sys");
                                            let action = ev.get("action").and_then(|v| v.as_str()).unwrap_or("");
                                            let summary = ev.get("summary").and_then(|v| v.as_str()).unwrap_or("");
                                            ui.label(
                                                RichText::new(format!("• {actor}:{action} — {summary}"))
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(Color32::from_rgb(148, 163, 184)),
                                            );
                                        }
                                    }
                                });
                            });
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
                if self.system_3d_mode {
                    let src = if self.system_3d_stacked {
                        opencircuit_core::sample_stacked_mezzanine_system_yaml()
                    } else {
                        opencircuit_core::sample_dual_board_system_yaml()
                    };
                    if let (Ok(manifest), Ok(raw_boards)) = (
                        opencircuit_core::parse_system_manifest(src),
                        opencircuit_core::parse_system_manifest(src)
                            .and_then(|m| opencircuit_core::compile_system_boards(&m)),
                    ) {
                        if let Ok(rep) = opencircuit_core::compile_and_verify_system(&manifest) {
                            let with_sim: Vec<_> = raw_boards
                                .into_iter()
                                .map(|(n, c)| {
                                    let mut sim = LiveSimulator::new(c.clone(), self.sim_config.clone());
                                    let fr = sim.solve_dc_operating_point();
                                    (n, c, Some(fr))
                                })
                                .collect();
                            let built = opencircuit_render::build_system_assembly_scene(
                                &manifest,
                                &with_sim,
                                &rep,
                                &self.render_settings,
                            );
                            self.renderer.upload_built_scene(
                                &rs.device,
                                Some(&rs.queue),
                                built,
                                &self.render_settings,
                            );
                        }
                    }
                } else {
                    self.renderer.upload_scene(
                        &rs.device,
                        &self.circuit,
                        Some(self.simulator.last_frame()),
                        self.selected_component.as_deref(),
                        &self.render_settings,
                    );
                }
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

use crate::schematic::draw_schematic_canvas;
use crate::tokens::*;
use eframe::egui;
use egui::{Color32, Pos2, Rect, RichText, Stroke};
use egui_plot::{Line, Plot, PlotPoints, VLine};
use glam::Vec3;
use opencircuit_core::*;
use opencircuit_render::{HardwareRenderer, OrbitCamera};
use opencircuit_sim::{run_ac_sweep, run_declared_analyses, LiveSimulator};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[path = "panels.rs"]
mod panels;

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
    EcoDiff,
    YamlCode,
    LabNotebook,
}

/// Where you are on the rail: one job at a time, in the order a board gets made.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Draw,
    Board,
    Run,
    Check,
    Make,
    File,
    Notes,
}

#[derive(Clone, Copy, PartialEq)]
enum LeftTab {
    Parts,
    Nets,
    Library,
}

#[derive(Clone, Copy, PartialEq)]
enum RightTab {
    Part,
    Look,
    Share,
}

pub struct OpenCircuitApp {
    circuit: Circuit,
    baseline_circuit: Circuit,
    eco_compare_target: String,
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
    place: Place,
    left_tab: LeftTab,
    right_tab: RightTab,
    layer_up: usize,
    show_left: bool,
    show_right: bool,
    faults: usize,
    faults_at: f64,
    selected_component: Option<String>,
    probed_nets: BTreeSet<String>,

    scope_history: BTreeMap<String, VecDeque<[f64; 2]>>,
    scope_cursors_on: bool,
    scope_t1: f32,
    scope_t2: f32,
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
    /// Frame the whole board the next time it is drawn.
    fit_camera: bool,
    view_aspect: f32,
}

impl OpenCircuitApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::apply(&cc.egui_ctx);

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
            &renderer.linear_view(),
            wgpu::FilterMode::Linear,
        );

        let probed_nets = default_probed_nets(&circuit);
        let yaml_buffer = export_yaml(&circuit).unwrap_or_default();
        let ac_results = run_ac_sweep(&circuit, &sim_config);
        let baseline_circuit = circuit.clone();

        Self {
            circuit,
            baseline_circuit,
            eco_compare_target: "baseline".to_string(),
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
            place: Place::Board,
            left_tab: LeftTab::Parts,
            right_tab: RightTab::Part,
            layer_up: 0,
            show_left: true,
            show_right: true,
            faults: 0,
            faults_at: -9.0,
            selected_component: Some("Q1".to_string()),
            probed_nets,
            scope_history: BTreeMap::new(),
            scope_cursors_on: false,
            scope_t1: 0.25,
            scope_t2: 0.75,
            ac_results,
            yaml_buffer,
            yaml_status: "Matches the board".into(),
            server_url: "http://127.0.0.1:8080".into(),
            server_status: "Running on this computer".into(),
            status_toast: "Ready".into(),
            lab_loaded_once: false,
            lab_status: "Not read yet".into(),
            lab_stats_summary: "".into(),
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
            fit_camera: true,
            view_aspect: 1.6,
        }
    }

    fn load_new_circuit(&mut self, circuit: Circuit, preset_id: Option<&str>) {
        if let Some(pid) = preset_id {
            self.active_preset = pid.to_string();
        }
        self.baseline_circuit = circuit.clone();
        self.eco_compare_target = "baseline".to_string();
        self.circuit = circuit;
        self.probed_nets = default_probed_nets(&self.circuit);
        self.selected_component = self.circuit.components.first().map(|c| c.id.clone());
        self.simulator = LiveSimulator::new(self.circuit.clone(), self.sim_config.clone());
        let _ = self.simulator.solve_dc_operating_point();
        self.scope_history.clear();
        self.ac_results = run_ac_sweep(&self.circuit, &self.sim_config);
        self.yaml_buffer = export_yaml(&self.circuit).unwrap_or_default();
        self.yaml_status = "Matches the board".into();
        self.system_3d_mode = false;
        self.fit_camera = true;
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
                self.server_status = format!("Shared with {}", self.server_url);
                self.status_toast = "Sent the board to the server".into();
            }
            Ok(resp) => {
                self.server_status = format!("The server answered {}", resp.status());
                self.status_toast = format!("The server didn't take the board. It answered {}.", resp.status());
            }
            Err(e) => {
                self.server_status = "No server. Running on this computer.".into();
                self.status_toast = format!("Couldn't reach the server: {e}");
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
                self.lab_status = format!("Couldn't start a connection: {e}");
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
                            self.lab_status = "Shared with the web studio".into();
                        }
                    } else {
                        self.lab_stats_summary = "Gateway active (non-SQLite driver)".into();
                        self.lab_status = "This server keeps no notes. Start it with -storage-driver sqlite.".into();
                    }
                }
            }
            Ok(resp) => {
                self.lab_status = format!("The server answered {}", resp.status());
                return;
            }
            Err(_) => {
                self.lab_stats_summary = "SQLite gateway offline".into();
                self.lab_status = format!("No server at {base}. Start one to keep notes and share them.");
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
                self.lab_status = format!("Couldn't start a connection: {e}");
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
                self.status_toast = "Saved a checkpoint you can go back to".into();
                self.refresh_lab_notebook();
            }
            Ok(resp) => self.lab_status = format!("The checkpoint wasn't saved. The server answered {}.", resp.status()),
            Err(e) => self.lab_status = format!("Couldn't reach the server: {e}"),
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
                self.lab_status = format!("Couldn't start a connection: {e}");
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
                self.lab_status = format!("The run wasn't recorded. The server answered {}.", resp.status());
            }
            Err(e) => {
                self.lab_status = format!("Couldn't reach the server: {e}");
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
                self.lab_status = format!("Couldn't start a connection: {e}");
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
                self.status_toast = format!("Pinned your note to {target_type} {target_id}");
                self.refresh_lab_notebook();
            }
            Ok(resp) => {
                self.lab_status = format!("The note wasn't saved. The server answered {}.", resp.status());
            }
            Err(e) => {
                self.lab_status = format!("Couldn't reach the server: {e}");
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
        self.status_toast = format!("Added {id}, a {}", panels::sentence(kind.display_name()).to_lowercase());
    }
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let hovered = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovered {
            let rect = ctx.screen_rect();
            let p = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_file_overlay"),
            ));
            p.rect_filled(rect, 0.0, VOID.gamma_multiply(0.75));
            let card = Rect::from_center_size(rect.center(), egui::vec2(340.0, 84.0));
            p.rect_filled(card, 0.0, PANEL);
            p.rect_stroke(card, 0.0, Stroke::new(1.0_f32, INK), egui::StrokeKind::Inside);
            p.text(
                card.center() - egui::vec2(0.0, 10.0),
                egui::Align2::CENTER_CENTER,
                "Drop a board file to open",
                crate::theme::strong(TEXT_BODY),
                INK,
            );
            p.text(
                card.center() + egui::vec2(0.0, 12.0),
                egui::Align2::CENTER_CENTER,
                ".oc.yaml · .kicad_pcb · .kicad_sch · .PcbDoc · .subckt",
                crate::theme::figures(TEXT_MICRO),
                INK_3,
            );
        }

        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        let Some(file) = dropped.into_iter().next() else {
            return;
        };
        let (name, text_res) = if let Some(path) = file.path {
            let n = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("dropped")
                .to_string();
            (n, std::fs::read_to_string(&path).map_err(|e| e.to_string()))
        } else if let Some(bytes) = file.bytes {
            let n = if file.name.is_empty() {
                "dropped".to_string()
            } else {
                file.name
            };
            (
                n,
                String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string()),
            )
        } else {
            return;
        };
        let Ok(src) = text_res else {
            self.status_toast = format!("Could not read {name}");
            return;
        };
        let low = name.to_ascii_lowercase();
        let trimmed = src.trim_start();
        let loaded: Result<Circuit, String> = if low.ends_with(".yaml") || low.ends_with(".yml") {
            compile_yaml(&src).map(|(c, _)| c).map_err(|e| e.to_string())
        } else if low.ends_with(".pcbdoc") || src.contains("|RECORD=") {
            import_altium_ascii(&src)
        } else if low.ends_with(".kicad_sch") || trimmed.starts_with("(kicad_sch") {
            import_kicad_sch(&src)
        } else if low.ends_with(".subckt") || low.ends_with(".cir") || src.to_ascii_uppercase().contains(".SUBCKT") {
            import_spice_subckt_to_circuit(&src).map(|p| p.circuit)
        } else {
            import_kicad_pcb(&src)
        };
        match loaded {
            Ok(c) => {
                let parts = c.components.len();
                let cname = c.name.clone();
                self.load_new_circuit(c, None);
                self.active_preset.clear();
                self.status_toast = format!("Opened {name} ({cname}, {parts} parts)");
            }
            Err(e) => {
                self.status_toast = format!("Could not open {name}: {e}");
            }
        }
    }
}

impl eframe::App for OpenCircuitApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.handle_dropped_files(ctx);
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

        self.top_bar(ctx);
        self.status_bar(ctx);
        self.rail(ctx);
        self.left_dock(ctx);
        self.inspector(ctx);
        self.dock(ctx);
        self.view_bar(ctx);

        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(VOID)).show(ctx, |ui| match self.viewport_tab {
            ViewportTab::Hardware3D => self.draw_3d_viewport(ui, frame),
            ViewportTab::Schematic2D => {
                let lf = self.simulator.last_frame().clone();
                draw_schematic_canvas(ui, &self.circuit, &lf, &mut self.selected_component);
            }
            ViewportTab::Split => {
                let all = ui.available_rect_before_wrap();
                let (left, right) = all.split_left_right_at_fraction(0.56);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left), |ui| self.draw_3d_viewport(ui, frame));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right), |ui| {
                    let lf = self.simulator.last_frame().clone();
                    draw_schematic_canvas(ui, &self.circuit, &lf, &mut self.selected_component);
                });
                ui.painter().vline(right.left(), all.y_range(), crate::theme::hairline());
            }
        });
    }
}

impl OpenCircuitApp {
    fn dock_body(&mut self, ui: &mut egui::Ui) {
        match self.bottom_tab {
            BottomTab::Oscilloscope => self.scope(ui),
            BottomTab::BodeAnalyzer => self.frequency(ui),
            BottomTab::DrcErc => self.checks(ui),
            BottomTab::BomExport => self.parts_and_files(ui),
            BottomTab::EcoDiff => self.eco_diff_panel(ui),
            BottomTab::YamlCode => {
                crate::theme::note(ui, &self.yaml_status);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.yaml_buffer)
                            .font(egui::TextStyle::Monospace)
                            .background_color(GROUND)
                            .margin(egui::Margin::same(10))
                            .desired_width(f32::INFINITY)
                            .desired_rows(12),
                    );
                });
            }
            BottomTab::LabNotebook => {
                crate::theme::note(ui, &self.lab_status);
                self.lab_notes_panel(ui);
            }
        }
    }

    fn eco_diff_panel(&mut self, ui: &mut egui::Ui) {
        let base_ref = if self.eco_compare_target == "baseline" {
            self.baseline_circuit.clone()
        } else {
            load_preset(&self.eco_compare_target).unwrap_or_else(|| self.baseline_circuit.clone())
        };
        let full = compute_full_eco_diff(&base_ref, &self.circuit);
        let (badge_txt, badge_col) = match full.impact_class.as_str() {
            "IDENTICAL" => ("The same", INK),
            "LAYOUT_OR_METADATA_ONLY" => ("Layout only", INK_2),
            _ => ("Circuit changed", CAUTION),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(badge_txt)
                    .monospace()
                    .strong()
                    .size(TEXT_SMALL)
                    .color(badge_col),
            );
            ui.label(
                RichText::new(format!(
                    "Parts +{} ~{} -{}  ·  Nets {}  ·  Copper {:+.1} mm  ·  Vias {:+}  ·  BOM ${:+.2}  ·  Checks {} → {} ({:+})",
                    full.eco.components_added,
                    full.eco.components_modified,
                    full.eco.components_removed,
                    full.eco.nets_changed,
                    full.eco.copper_delta_mm,
                    full.eco.via_delta,
                    full.eco.bom_cost_delta_usd,
                    full.base.drc_errors,
                    full.head.drc_errors,
                    full.drc_error_delta
                ))
                .monospace()
                .size(TEXT_MICRO)
                .color(INK_2),
            );
        });
        ui.label(
            RichText::new(format!(
                "File hash {} → {}  ·  Circuit hash {} → {} ({})",
                &full.base.source_sha256[..12],
                &full.head.source_sha256[..12],
                &full.base.sim_semantic_sha256[..12],
                &full.head.sim_semantic_sha256[..12],
                if full.sim_semantic_changed { "changed" } else { "unchanged" }
            ))
            .monospace()
            .size(TEXT_MICRO)
            .color(INK_3),
        );
        ui.add_space(SPACE_1);
        egui::ScrollArea::vertical()
            .id_salt("eco_diff_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if full.eco.changes.is_empty() {
                    ui.label(
                        RichText::new("No differences against the chosen baseline.")
                            .size(TEXT_SMALL)
                            .color(INK_2),
                    );
                }
                for ch in &full.eco.changes {
                    let (sym, col) = match ch.kind.as_str() {
                        "added" => ("+", VERDIGRIS),
                        "removed" => ("-", FAULT),
                        _ => ("~", CAUTION),
                    };
                    let line = format!("{sym} {:<10} {:<12} {}", ch.domain, ch.target, ch.detail);
                    if ui
                        .selectable_label(false, RichText::new(line).monospace().size(TEXT_MICRO).color(col))
                        .clicked()
                    {
                        if ch.domain == "component" {
                            self.selected_component = Some(ch.target.clone());
                            self.mesh_dirty = true;
                        } else if ch.domain == "net" {
                            self.render_settings.highlighted_net = Some(ch.target.clone());
                            self.mesh_dirty = true;
                        }
                    }
                }
            });
    }

    fn lab_notes_panel(&mut self, ui: &mut egui::Ui) {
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
                    RichText::new(format!("Recorded runs  {}", self.lab_runs.len()))
                        .strong()
                        .size(11.0)
                        .color(INK_3),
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
                            "Same design as now"
                        } else {
                            "The design has changed since"
                        };
                        ui.label(
                            RichText::new(format!(
                                "Now against then: {:+.1} °C, {:+.3} W, {:+} broken rules. {sha_badge}.",
                                d_temp, d_pwr, d_drc
                            ))
                            .monospace()
                            .size(11.0)
                            .color(CAUTION),
                        );
                    }
                }
                egui::ScrollArea::vertical().id_salt("lab_runs_scroll").show(ui, |ui| {
                    if self.lab_runs.is_empty() {
                        ui.label(
                            RichText::new("No runs yet. Record one to compare it with the board as it is now.")
                                .size(11.0)
                                .color(INK_3),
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
                            INK_2
                        } else {
                            FAULT
                        };
                        let line = format!(
                            "{lbl:<24}  {temp:>5.1} °C  {pwr:>6.3} W  {errs} broken  {ap} of {at} tests  {short_sha}"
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
                    RichText::new(format!("Notes  {}", self.lab_notes.len()))
                        .strong()
                        .size(11.0)
                        .color(INK_3),
                );
            });
            let mut pin_clicked = false;
            ui.horizontal(|ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.lab_note_input)
                        .hint_text(&format!("Write a note about {target_hint}"))
                        .desired_width((avail.x * 0.30).max(160.0)),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    pin_clicked = true;
                }
                if ui.small_button("Pin it").clicked() {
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
                        RichText::new(format!("{target}, {author}: {body}"))
                            .size(11.0)
                            .color(INK),
                    );
                }
                if !self.lab_analyses_summary.is_empty() {
                    ui.label(
                        RichText::new(&self.lab_analyses_summary)
                            .monospace()
                            .size(11.0)
                            .color(INK_2),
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
                                "{} boards with random tolerances: {:.1}% pass, Cpk {:.2}  {}",
                                mc.trials,
                                mc.yield_pct,
                                mc.cpk.unwrap_or(0.0),
                                bars
                            ))
                            .monospace()
                            .size(10.5)
                            .color(INK_2),
                        );
                    }
                    for c in &rep.corners {
                        ui.label(
                            RichText::new(format!(
                                "{}: {:>4.0} °C, supply at {:>3.0}%, hottest {:.1} °C, {}",
                                c.name,
                                c.ambient_temp_c,
                                c.supply_scale * 100.0,
                                c.peak_temperature_c,
                                if c.passed { "passes" } else { "fails" }
                            ))
                            .monospace()
                            .size(10.0)
                            .color(if c.passed {
                                INK_3
                            } else {
                                FAULT
                            }),
                        );
                    }
                }
                if !self.lab_system_summary.is_empty() {
                    ui.label(
                        RichText::new(&self.lab_system_summary)
                            .monospace()
                            .size(10.5)
                            .color(INK_2),
                    );
                }
                let mut restore_yaml: Option<String> = None;
                if !self.lab_revisions.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Checkpoints  {}", self.lab_revisions.len()))
                            .strong()
                            .size(10.5)
                            .color(INK_3),
                    );
                    for rev in self.lab_revisions.iter().take(6) {
                        let lbl = rev.get("label").and_then(|v| v.as_str()).unwrap_or("Checkpoint");
                        let author = rev.get("author").and_then(|v| v.as_str()).unwrap_or("studio");
                        let yaml_opt = rev.get("yaml").and_then(|v| v.as_str());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{lbl} ({author})"))
                                    .size(10.5)
                                    .color(INK_2),
                            );
                            if let Some(y) = yaml_opt {
                                if !y.trim().is_empty() && ui.small_button("Go back to this").clicked() {
                                    restore_yaml = Some(y.to_string());
                                }
                            }
                        });
                    }
                }
                if let Some(yaml) = restore_yaml {
                    if let Ok((c, _)) = compile_yaml(&yaml) {
                        self.load_new_circuit(c, None);
                        self.status_toast = "Went back to that checkpoint".into();
                    }
                }
                if !self.lab_events.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("What happened  {}", self.lab_events.len()))
                            .strong()
                            .size(10.5)
                            .color(INK_3),
                    );
                    for ev in self.lab_events.iter().take(8) {
                        let actor = ev.get("actor").and_then(|v| v.as_str()).unwrap_or("sys");
                        let action = ev.get("action").and_then(|v| v.as_str()).unwrap_or("");
                        let summary = ev.get("summary").and_then(|v| v.as_str()).unwrap_or("");
                        ui.label(
                            RichText::new(format!("{actor}, {action}: {summary}"))
                                .monospace()
                                .size(10.5)
                                .color(INK_3),
                        );
                    }
                }
            });
        });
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
        self.view_aspect = rect.width() / rect.height().max(1.0);
        if std::mem::take(&mut self.fit_camera) {
            let b = &self.circuit.board;
            self.camera = OrbitCamera::fit_board(b.width_mm as f32, b.height_mm as f32, self.view_aspect, 1.6);
            self.camera.distance *= 1.12;
        }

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
                        &self.renderer.linear_view(),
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
                    Color32::WHITE, // not-look: the picture as it is, with no tint
                );
            }
        }

        if self.show_3d_labels && !self.system_3d_mode {
            self.part_names(ui, rect);
        }
        self.stage_words(ui, rect);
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

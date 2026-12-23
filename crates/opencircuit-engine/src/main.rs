mod bench;
mod mcp;

use anyhow::Result;
use clap::{Parser, Subcommand};
use opencircuit_core as core;
use opencircuit_proto as pb;
use opencircuit_proto::circuit_service_server::{CircuitService, CircuitServiceServer};
use opencircuit_proto::render_service_server::{RenderService, RenderServiceServer};
use opencircuit_proto::simulation_service_server::{SimulationService, SimulationServiceServer};
use opencircuit_render::{HeadlessRenderer, OrbitCamera};
use opencircuit_sim::{run_simulation, LiveSimulator};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{transport::Server, Request, Response, Status};
use tracing::info;

#[derive(Parser)]
#[command(
    name = "opencircuit-engine",
    about = "OpenCircuit Rust Core Engine Daemon & CLI (Simulation + Stylized wgpu Renderer)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the gRPC core engine daemon (consumed by the Connect-Go API server).
    Serve {
        #[arg(long, default_value = "127.0.0.1:50051")]
        addr: SocketAddr,
    },
    /// Compile and simulate a YAML circuit or built-in preset and print JSON summary.
    Simulate {
        /// Path to a .yaml circuit file or preset id (e.g., mosfet_led_driver).
        target: String,
        #[arg(long, default_value = "transient")]
        mode: String,
        #[arg(long, default_value_t = 0.2)]
        duration_s: f64,
        #[arg(long, default_value_t = 0.002)]
        step_s: f64,
    },
    /// Render a stylized 3D hardware PNG snapshot using the wgpu engine.
    Render {
        /// Path to a .yaml circuit file or preset id (e.g., mosfet_led_driver).
        target: String,
        #[arg(short, long, default_value = "render.png")]
        out: PathBuf,
        /// studio | thermal | xray | blueprint | stipple
        #[arg(long, default_value = "studio")]
        mode: String,
        /// obsidian (near-black room) | gallery (white paper)
        #[arg(long, default_value = "obsidian")]
        stage: String,
        #[arg(long, default_value_t = 1280)]
        width: u32,
        #[arg(long, default_value_t = 720)]
        height: u32,
        #[arg(long, default_value_t = 0.08)]
        sim_time_s: f64,
        #[arg(long)]
        thermal_overlay: bool,
    },
    /// Run statistical benchmarks across MNA sim, 3D mesh gen, layout, DRC & CAM exports.
    Bench {
        #[arg(long, default_value = "run")]
        label: String,
        #[arg(long)]
        save_baseline: Option<PathBuf>,
        #[arg(long)]
        compare_baseline: Option<PathBuf>,
        #[arg(long)]
        markdown_out: Option<PathBuf>,
        /// Fail with exit code != 0 if any benchmark regresses above this percentage (e.g. 25.0) or critical anomalies occur.
        #[arg(long)]
        fail_on_regression: Option<f64>,
        #[arg(long)]
        json: bool,
    },
    /// Profile live simulation + scene frame times and emit a Perfetto / Chrome Trace JSON.
    Profile {
        /// Preset id (e.g. mosfet_led_driver, breadboard_logic_switches), stress_52, or YAML path.
        #[arg(default_value = "breadboard_logic_switches")]
        target: String,
        #[arg(long, default_value_t = 180)]
        frames: usize,
        #[arg(long)]
        trace_out: Option<PathBuf>,
    },
    /// Declarative YAML/JSON component specs (`ocspec/v1`): auto-ingest datasheets, validate & export catalog.
    Spec {
        #[command(subcommand)]
        action: SpecCommands,
    },
    /// Start the OpenCircuit Model Context Protocol (MCP) JSON-RPC 2.0 server over stdio.
    Mcp,
    /// Generate a complete Engineering Design Sign-Off Dossier (Markdown or JSON) for a circuit or preset.
    Review {
        /// Path to a .yaml circuit file or preset id (e.g., mosfet_led_driver).
        target: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Multi-Board System Assemblies (`opencircuit_system: v1`): CI verification (`SYS-501..504`), AP214 STEP, 5-gate dossier & deterministic `.release.zip`.
    System {
        #[command(subcommand)]
        action: SystemCommands,
    },
    /// Export any single-board circuit/preset to PDF print pack, iBOM HTML, SVG drawings, KiCad 8/9, SPICE, STEP, IPC-2581, BOM, CAM ZIP, or Canonical v2 JSON.
    Export {
        /// Path to a `.yaml`/`.kicad_pcb`/`.kicad_sch`/`.cir` circuit file or preset id (e.g. `mixed_signal_pvt_dft`, `mosfet_led_driver`).
        target: String,
        /// Format: `pdf` | `ibom` | `schematic-svg` | `assembly-svg` | `kicad-sch` | `kicad-pcb` | `spice` | `spice-subckt` | `step` | `ipc2581` | `bom` | `cam-zip` | `canonical-v2`.
        #[arg(short, long, default_value = "pdf")]
        format: String,
        /// Output file path (defaults to `<circuit_id>.<ext>`).
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Structural Hardware ECO Diff & Dual RFC-8785 Hash Impact Report between two revisions (YAML, KiCad, SPICE, or preset).
    Diff {
        /// Baseline circuit file or preset id.
        base: String,
        /// Head/candidate circuit file or preset id.
        head: String,
        /// Output GitHub/Cuttlefish PR-ready Markdown table.
        #[arg(long)]
        markdown: bool,
        /// Output structured JSON report.
        #[arg(long)]
        json: bool,
        /// Optional output file path (omit for stdout).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Exit non-zero if `head` introduces more DRC/ERC errors than `base`.
        #[arg(long)]
        fail_on_drc_regression: bool,
    },
}

#[derive(Subcommand)]
enum SystemCommands {
    /// Compile & verify a multi-board system manifest against SYS-501..504 + MNA coupled thermal physics.
    Verify {
        /// Path to `.yaml`/`.json` system manifest, or built-in sample (`stacked` | `dual`).
        #[arg(default_value = "stacked")]
        manifest: String,
        /// Output full structured JSON report instead of human-readable scorecard.
        #[arg(long)]
        json: bool,
        /// Also fail if any constituent board has PCB DRC errors.
        #[arg(long)]
        strict: bool,
    },
    /// Export the combined multi-board ISO-10303-21 STEP AP214 mechanical assembly (`.step`).
    Step {
        /// Path to `.yaml`/`.json` system manifest, or built-in sample (`stacked` | `dual`).
        #[arg(default_value = "stacked")]
        manifest: String,
        /// Output `.step` file path (use `-` for stdout; defaults to `<system_id>.assembly.step`).
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Generate the 5-gate Multi-Board Hardware Sign-Off Dossier (`.md`).
    Dossier {
        /// Path to `.yaml`/`.json` system manifest, or built-in sample (`stacked` | `dual`).
        #[arg(default_value = "stacked")]
        manifest: String,
        /// Output `.md` file path (omit for stdout).
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Build a deterministic multi-board Release `.zip` archive (per-board CAM Gerbers + Assembly SVG + SPICE + STEP + Dossier + BOM + Wirelist + SHA256SUMS.txt).
    ReleaseZip {
        /// Path to `.yaml`/`.json` system manifest, or built-in sample (`stacked` | `dual`).
        #[arg(default_value = "stacked")]
        manifest: String,
        /// Output `.zip` file path (defaults to `<system_id>.release.zip`).
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Abort with non-zero exit code if any SYS-501..504 gate fails.
        #[arg(long)]
        require_pass: bool,
    },
    /// Export the hierarchical multi-board SPICE `.cir` netlist (`.SUBCKT` per board + ASTM B258 harness resistors).
    Spice {
        /// Path to `.yaml`/`.json` system manifest, or built-in sample (`stacked` | `dual`).
        #[arg(default_value = "stacked")]
        manifest: String,
        /// Output `.cir` file path (omit for stdout).
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Emit a ready-to-edit `opencircuit_system: v1` starter manifest (`stacked` or `dual`).
    Sample {
        #[arg(long, default_value = "stacked")]
        layout: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SpecCommands {
    /// Auto-process raw datasheet text or vendor JSON/YAML dataspec into a validated OpenCircuit `ocspec/v1` spec.
    Ingest {
        /// Path to datasheet text / vendor JSON / YAML file, or built-in sample id (e.g. esp32_c6_wroom_1).
        input: String,
        /// Output format: yaml | json
        #[arg(long, default_value = "yaml")]
        format: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// Strictly validate a YAML or JSON `ocspec/v1` component specification file.
    Validate {
        file: PathBuf,
    },
    /// Export all 100 built-in catalog components as individual validated `ocspec/v1` YAML/JSON files.
    ExportCatalog {
        dir: PathBuf,
        #[arg(long, default_value = "yaml")]
        format: String,
    },
}

struct EngineState {
    circuits: RwLock<BTreeMap<String, core::Circuit>>,
    renderer: Mutex<Option<HeadlessRenderer>>,
}

impl EngineState {
    fn new() -> Self {
        let mut map = BTreeMap::new();
        for preset in core::list_presets() {
            if let Some(c) = core::load_preset(preset.id) {
                map.insert(c.id.clone(), c);
            }
        }
        Self {
            circuits: RwLock::new(map),
            renderer: Mutex::new(None),
        }
    }

    fn resolve_circuit(
        &self,
        circuit_id: &str,
        inline: Option<pb::Circuit>,
    ) -> Result<core::Circuit, Status> {
        if let Some(pb_c) = inline {
            let mut c: core::Circuit = pb_c.into();
            if c.traces.is_empty() {
                core::autoroute_board(&mut c);
            }
            return Ok(c);
        }
        if circuit_id.is_empty() {
            return Err(Status::invalid_argument(
                "either circuit_id or inline_circuit must be provided",
            ));
        }
        let guard = self
            .circuits
            .read()
            .map_err(|_| Status::internal("lock poisoned"))?;
        if let Some(c) = guard.get(circuit_id) {
            return Ok(c.clone());
        }
        drop(guard);
        if let Some(preset) = core::load_preset(circuit_id) {
            return Ok(preset);
        }
        Err(Status::not_found(format!(
            "circuit '{circuit_id}' not found"
        )))
    }
}

#[derive(Clone)]
struct EngineService {
    state: Arc<EngineState>,
}

#[tonic::async_trait]
impl CircuitService for EngineService {
    async fn create_circuit(
        &self,
        request: Request<pb::CreateCircuitRequest>,
    ) -> Result<Response<pb::CreateCircuitResponse>, Status> {
        let req = request.into_inner();
        let pb_c = req
            .circuit
            .ok_or_else(|| Status::invalid_argument("circuit is required"))?;
        let mut c: core::Circuit = pb_c.into();
        if c.id.is_empty() {
            c.id = format!("oc-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        }
        if c.traces.is_empty() {
            core::autoroute_board(&mut c);
        } else {
            c.rebuild_nets_from_pins();
        }
        let mut guard = self
            .state
            .circuits
            .write()
            .map_err(|_| Status::internal("lock poisoned"))?;
        guard.insert(c.id.clone(), c.clone());
        Ok(Response::new(pb::CreateCircuitResponse {
            circuit: Some(c.into()),
        }))
    }

    async fn get_circuit(
        &self,
        request: Request<pb::GetCircuitRequest>,
    ) -> Result<Response<pb::GetCircuitResponse>, Status> {
        let id = request.into_inner().circuit_id;
        let c = self.state.resolve_circuit(&id, None)?;
        Ok(Response::new(pb::GetCircuitResponse {
            circuit: Some(c.into()),
        }))
    }

    async fn list_circuits(
        &self,
        _request: Request<pb::ListCircuitsRequest>,
    ) -> Result<Response<pb::ListCircuitsResponse>, Status> {
        let guard = self
            .state
            .circuits
            .read()
            .map_err(|_| Status::internal("lock poisoned"))?;
        let circuits = guard
            .values()
            .map(|c| pb::CircuitSummary {
                id: c.id.clone(),
                name: c.name.clone(),
                description: c.description.clone(),
                component_count: c.components.len() as u32,
                net_count: c.nets.len() as u32,
                revision: c.revision,
            })
            .collect();
        Ok(Response::new(pb::ListCircuitsResponse { circuits }))
    }

    async fn update_circuit(
        &self,
        request: Request<pb::UpdateCircuitRequest>,
    ) -> Result<Response<pb::UpdateCircuitResponse>, Status> {
        let pb_c = request
            .into_inner()
            .circuit
            .ok_or_else(|| Status::invalid_argument("circuit is required"))?;
        let mut c: core::Circuit = pb_c.into();
        if c.id.is_empty() {
            return Err(Status::invalid_argument("circuit.id is required"));
        }
        c.rebuild_nets_from_pins();
        if c.traces.is_empty() {
            core::autoroute_board(&mut c);
        }
        c.revision += 1;
        let mut guard = self
            .state
            .circuits
            .write()
            .map_err(|_| Status::internal("lock poisoned"))?;
        guard.insert(c.id.clone(), c.clone());
        Ok(Response::new(pb::UpdateCircuitResponse {
            circuit: Some(c.into()),
        }))
    }

    async fn delete_circuit(
        &self,
        request: Request<pb::DeleteCircuitRequest>,
    ) -> Result<Response<pb::DeleteCircuitResponse>, Status> {
        let id = request.into_inner().circuit_id;
        let mut guard = self
            .state
            .circuits
            .write()
            .map_err(|_| Status::internal("lock poisoned"))?;
        let deleted = guard.remove(&id).is_some();
        Ok(Response::new(pb::DeleteCircuitResponse { deleted }))
    }

    async fn upsert_component(
        &self,
        request: Request<pb::UpsertComponentRequest>,
    ) -> Result<Response<pb::UpsertComponentResponse>, Status> {
        let req = request.into_inner();
        let pb_comp = req
            .component
            .ok_or_else(|| Status::invalid_argument("component is required"))?;
        let comp: core::Component = pb_comp.into();

        let mut guard = self
            .state
            .circuits
            .write()
            .map_err(|_| Status::internal("lock poisoned"))?;
        let circuit = guard
            .get_mut(&req.circuit_id)
            .ok_or_else(|| Status::not_found(format!("circuit '{}' not found", req.circuit_id)))?;

        if let Some(existing) = circuit.component_mut(&comp.id) {
            *existing = comp;
        } else {
            circuit.components.push(comp);
        }
        core::autoroute_board(circuit);
        Ok(Response::new(pb::UpsertComponentResponse {
            circuit: Some(circuit.clone().into()),
        }))
    }

    async fn auto_route_board(
        &self,
        request: Request<pb::AutoRouteBoardRequest>,
    ) -> Result<Response<pb::AutoRouteBoardResponse>, Status> {
        let id = request.into_inner().circuit_id;
        let mut guard = self
            .state
            .circuits
            .write()
            .map_err(|_| Status::internal("lock poisoned"))?;
        let circuit = guard
            .get_mut(&id)
            .ok_or_else(|| Status::not_found(format!("circuit '{id}' not found")))?;
        core::autoroute_board(circuit);
        Ok(Response::new(pb::AutoRouteBoardResponse {
            circuit: Some(circuit.clone().into()),
        }))
    }

    async fn compile_yaml(
        &self,
        request: Request<pb::CompileYamlRequest>,
    ) -> Result<Response<pb::CompileYamlResponse>, Status> {
        let req = request.into_inner();
        let (circuit, diagnostics) = core::compile_yaml(&req.yaml_source)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        if req.persist {
            let mut guard = self
                .state
                .circuits
                .write()
                .map_err(|_| Status::internal("lock poisoned"))?;
            guard.insert(circuit.id.clone(), circuit.clone());
        }
        Ok(Response::new(pb::CompileYamlResponse {
            circuit: Some(circuit.into()),
            diagnostics,
        }))
    }

    async fn export_yaml(
        &self,
        request: Request<pb::ExportYamlRequest>,
    ) -> Result<Response<pb::ExportYamlResponse>, Status> {
        let id = request.into_inner().circuit_id;
        let circuit = self.state.resolve_circuit(&id, None)?;
        let yaml_source = core::export_yaml(&circuit)
            .map_err(|e| Status::internal(format!("yaml export failed: {e}")))?;
        Ok(Response::new(pb::ExportYamlResponse { yaml_source }))
    }

    async fn list_presets(
        &self,
        _request: Request<pb::ListPresetsRequest>,
    ) -> Result<Response<pb::ListPresetsResponse>, Status> {
        let presets = core::list_presets()
            .into_iter()
            .map(|p| pb::PresetInfo {
                id: p.id.to_string(),
                name: p.name.to_string(),
                description: p.description.to_string(),
                category: p.category.to_string(),
            })
            .collect();
        Ok(Response::new(pb::ListPresetsResponse { presets }))
    }

    async fn load_preset(
        &self,
        request: Request<pb::LoadPresetRequest>,
    ) -> Result<Response<pb::LoadPresetResponse>, Status> {
        let preset_id = request.into_inner().preset_id;
        let circuit = core::load_preset(&preset_id)
            .ok_or_else(|| Status::not_found(format!("preset '{preset_id}' not found")))?;
        let mut guard = self
            .state
            .circuits
            .write()
            .map_err(|_| Status::internal("lock poisoned"))?;
        guard.insert(circuit.id.clone(), circuit.clone());
        Ok(Response::new(pb::LoadPresetResponse {
            circuit: Some(circuit.into()),
        }))
    }
}

#[tonic::async_trait]
impl SimulationService for EngineService {
    type StreamSimulationStream = ReceiverStream<Result<pb::StreamSimulationResponse, Status>>;

    async fn run_simulation(
        &self,
        request: Request<pb::RunSimulationRequest>,
    ) -> Result<Response<pb::RunSimulationResponse>, Status> {
        let req = request.into_inner();
        let circuit = self
            .state
            .resolve_circuit(&req.circuit_id, req.inline_circuit)?;
        let config: core::SimulationConfig = req.config.map(Into::into).unwrap_or_default();
        let result = tokio::task::spawn_blocking(move || run_simulation(&circuit, &config))
            .await
            .map_err(|e| Status::internal(format!("simulation task failed: {e}")))?;
        Ok(Response::new(pb::RunSimulationResponse {
            result: Some(result.into()),
        }))
    }

    async fn stream_simulation(
        &self,
        request: Request<pb::StreamSimulationRequest>,
    ) -> Result<Response<Self::StreamSimulationStream>, Status> {
        let req = request.into_inner();
        let circuit = self
            .state
            .resolve_circuit(&req.circuit_id, req.inline_circuit)?;
        let config: core::SimulationConfig = req.config.map(Into::into).unwrap_or_default();
        let frame_count = if req.frame_count == 0 {
            120
        } else {
            req.frame_count.min(2000)
        };
        let target_fps = req.target_fps;

        let (tx, rx) = mpsc::channel(32);
        tokio::spawn(async move {
            let mut sim = LiveSimulator::new(circuit, config.clone());
            let dt = config.time_step_s.clamp(1e-6, 0.05);
            let _ = sim.solve_dc_operating_point();

            for idx in 0..frame_count {
                let frame = sim.step(dt);
                let msg = pb::StreamSimulationResponse {
                    frame: Some(frame.into()),
                    frame_index: idx,
                };
                if tx.send(Ok(msg)).await.is_err() {
                    break;
                }
                if target_fps > 0.0 {
                    let sleep_s = (1.0 / target_fps).clamp(0.001, 1.0);
                    tokio::time::sleep(Duration::from_secs_f64(sleep_s)).await;
                }
            }
        });

        Ok(Response::new(ReceiverStream::new(rx)))
    }

    async fn evaluate_operating_point(
        &self,
        request: Request<pb::EvaluateOperatingPointRequest>,
    ) -> Result<Response<pb::EvaluateOperatingPointResponse>, Status> {
        let req = request.into_inner();
        let circuit = self
            .state
            .resolve_circuit(&req.circuit_id, req.inline_circuit)?;
        let mut cfg = core::SimulationConfig {
            mode: core::AnalysisMode::DcOperatingPoint,
            ..Default::default()
        };
        if req.ambient_temp_c > -50.0 && req.ambient_temp_c != 0.0 {
            cfg.ambient_temp_c = req.ambient_temp_c;
        }
        let mut sim = LiveSimulator::new(circuit, cfg);
        let frame = sim.solve_dc_operating_point();
        Ok(Response::new(pb::EvaluateOperatingPointResponse {
            frame: Some(frame.into()),
        }))
    }
}

#[tonic::async_trait]
impl RenderService for EngineService {
    async fn render_snapshot(
        &self,
        request: Request<pb::RenderSnapshotRequest>,
    ) -> Result<Response<pb::RenderSnapshotResponse>, Status> {
        let req = request.into_inner();
        let circuit = self
            .state
            .resolve_circuit(&req.circuit_id, req.inline_circuit)?;
        let camera_state: core::CameraState = req.camera.map(Into::into).unwrap_or_default();
        let mut settings: core::RenderSettings = req.settings.map(Into::into).unwrap_or_default();
        settings.width_px = if settings.width_px == 0 {
            1280
        } else {
            settings.width_px.clamp(64, 3840)
        };
        settings.height_px = if settings.height_px == 0 {
            720
        } else {
            settings.height_px.clamp(64, 2160)
        };
        let sim_frame: Option<core::SimulationFrame> = req.sim_frame.map(Into::into);
        let state = self.state.clone();

        let (png_bytes, w, h) = tokio::task::spawn_blocking(move || -> Result<(Vec<u8>, u32, u32)> {
            // If no sim frame provided, run a quick DC + short transient warm-up so LEDs & currents shine!
            let frame = match sim_frame {
                Some(f) => f,
                None => {
                    let mut sim = LiveSimulator::new(circuit.clone(), core::SimulationConfig::default());
                    let _ = sim.solve_dc_operating_point();
                    let mut last = sim.step(0.005);
                    for _ in 0..16 {
                        last = sim.step(0.005);
                    }
                    last
                }
            };
            let cam = OrbitCamera::from_state(camera_state);
            let mut guard = state
                .renderer
                .lock()
                .map_err(|_| anyhow::anyhow!("renderer lock poisoned"))?;
            if guard.is_none() {
                *guard = Some(HeadlessRenderer::new(settings.width_px, settings.height_px)?);
            }
            let renderer = guard.as_mut().unwrap();
            let png = renderer.render_png(&circuit, Some(&frame), &cam, &settings, frame.time_s as f32)?;
            Ok((png, settings.width_px, settings.height_px))
        })
        .await
        .map_err(|e| Status::internal(format!("render task panicked: {e}")))?
        .map_err(|e| Status::internal(format!("render failed: {e}")))?;

        Ok(Response::new(pb::RenderSnapshotResponse {
            png_bytes,
            width_px: w,
            height_px: h,
        }))
    }
}

fn load_target_circuit(target: &str) -> Result<core::Circuit> {
    if let Some(preset) = core::load_preset(target) {
        return Ok(preset);
    }
    let src = std::fs::read_to_string(target)?;
    let low = target.to_ascii_lowercase();
    let trimmed = src.trim_start();
    if low.ends_with(".kicad_sch") || trimmed.starts_with("(kicad_sch") {
        return core::import_kicad_sch(&src).map_err(|e| anyhow::anyhow!(e));
    }
    if low.ends_with(".kicad_pcb") || trimmed.starts_with("(kicad_pcb") {
        return core::import_kicad_pcb(&src).map_err(|e| anyhow::anyhow!(e));
    }
    if low.ends_with(".pcbdoc") || src.contains("|RECORD=") {
        return core::import_altium_ascii(&src).map_err(|e| anyhow::anyhow!(e));
    }
    if low.ends_with(".cir") || low.ends_with(".subckt") || src.to_ascii_uppercase().contains(".SUBCKT") {
        return core::import_spice_subckt_to_circuit(&src)
            .map(|p| p.circuit)
            .map_err(|e| anyhow::anyhow!(e));
    }
    let (circuit, diags) = core::compile_yaml(&src)?;
    for d in diags {
        eprintln!("warning: {d}");
    }
    Ok(circuit)
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "opencircuit_engine=info,info".into()),
        )
        .init();

    let cli = Cli::parse();
    match cli.command.unwrap_or(Commands::Serve {
        addr: "127.0.0.1:50051".parse()?,
    }) {
        Commands::Serve { addr } => {
            let service = EngineService {
                state: Arc::new(EngineState::new()),
            };
            info!("OpenCircuit Rust Engine gRPC daemon listening on {addr}");
            Server::builder()
                .add_service(CircuitServiceServer::new(service.clone()))
                .add_service(SimulationServiceServer::new(service.clone()))
                .add_service(RenderServiceServer::new(service))
                .serve(addr)
                .await?;
        }
        Commands::Simulate {
            target,
            mode,
            duration_s,
            step_s,
        } => {
            let circuit = load_target_circuit(&target)?;
            let analysis = match mode.to_ascii_lowercase().as_str() {
                "dc" => core::AnalysisMode::DcOperatingPoint,
                "ac" => core::AnalysisMode::AcSweep,
                _ => core::AnalysisMode::Transient,
            };
            let cfg = core::SimulationConfig {
                mode: analysis,
                time_step_s: step_s,
                duration_s,
                ..Default::default()
            };
            let result = run_simulation(&circuit, &cfg);
            println!("{}", serde_json::to_string_pretty(&result)?);
        }
        Commands::Render {
            target,
            out,
            mode,
            stage,
            width,
            height,
            sim_time_s,
            thermal_overlay,
        } => {
            let circuit = load_target_circuit(&target)?;
            let mut sim = LiveSimulator::new(circuit.clone(), core::SimulationConfig::default());
            let mut frame = sim.solve_dc_operating_point();
            let steps = ((sim_time_s / 0.004).ceil() as usize).max(1);
            for _ in 0..steps {
                frame = sim.step(0.004);
            }

            let render_mode = match mode.to_ascii_lowercase().as_str() {
                "thermal" => core::RenderMode::ThermalVision,
                "xray" => core::RenderMode::XrayCopper,
                "blueprint" => core::RenderMode::TechnicalBlueprint,
                "stipple" | "monograph" => core::RenderMode::MonographStipple,
                _ => core::RenderMode::StudioPbr,
            };

            let settings = core::RenderSettings {
                mode: render_mode,
                stage: match stage.to_ascii_lowercase().as_str() {
                    "gallery" | "light" => core::RenderStage::Gallery,
                    _ => core::RenderStage::Obsidian,
                },
                show_thermal_overlay: thermal_overlay,
                width_px: width,
                height_px: height,
                ..Default::default()
            };
            let cam = OrbitCamera::fit_board(
                circuit.board.width_mm as f32,
                circuit.board.height_mm as f32,
                width as f32 / height.max(1) as f32,
                circuit.board.thickness_mm as f32,
            );
            let mut renderer = HeadlessRenderer::new(width, height)?;
            let png = renderer.render_png(&circuit, Some(&frame), &cam, &settings, sim_time_s as f32)?;
            if let Some(parent) = out.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            std::fs::write(&out, png)?;
            println!(
                "Rendered {} ({}x{}, mode={:?}, peak_temp={:.1}°C, power={:.2}W) -> {}",
                circuit.name,
                width,
                height,
                render_mode,
                frame.peak_temperature_c,
                frame.total_power_w,
                out.display()
            );
        }
        Commands::Bench {
            label,
            save_baseline,
            compare_baseline,
            markdown_out,
            fail_on_regression,
            json,
        } => {
            bench::run_benchmark_suite(
                label,
                save_baseline,
                compare_baseline,
                markdown_out,
                fail_on_regression,
                json,
            )?;
        }
        Commands::Profile {
            target,
            frames,
            trace_out,
        } => {
            bench::run_profile_session(&target, frames, trace_out)?;
        }
        Commands::Spec { action } => match action {
            SpecCommands::Ingest { input, format, out } => {
                let raw = if let Some(sample) = core::sample_datasheet_presets()
                    .into_iter()
                    .find(|s| s.id.eq_ignore_ascii_case(&input))
                {
                    sample.raw_content
                } else {
                    std::fs::read_to_string(&input)?
                };
                let res = core::auto_process_datasheet_to_spec(&raw);
                let text = if format.eq_ignore_ascii_case("json") {
                    res.json.clone()
                } else {
                    res.yaml.clone()
                };
                if let Some(path) = out {
                    if let Some(parent) = path.parent() {
                        if !parent.as_os_str().is_empty() {
                            std::fs::create_dir_all(parent)?;
                        }
                    }
                    std::fs::write(&path, &text)?;
                    eprintln!(
                        "✓ Auto-processed ({}) -> {} ({}/{} checks · {}% compliant) -> {}",
                        res.source_format,
                        res.spec.mpn,
                        res.validation.checks_passed,
                        res.validation.checks_total,
                        res.validation.compliance_score_pct,
                        path.display()
                    );
                } else {
                    println!("{text}");
                }
            }
            SpecCommands::Validate { file } => {
                let raw = std::fs::read_to_string(&file)?;
                let spec = core::parse_component_spec(&raw)
                    .map_err(|e| anyhow::anyhow!("Spec parse error: {e}"))?;
                let rep = core::validate_component_spec(&spec);
                println!("{}", serde_json::to_string_pretty(&rep)?);
                if !rep.valid {
                    anyhow::bail!(
                        "Component spec '{}' failed compliance ({}/{} checks)",
                        spec.mpn,
                        rep.checks_passed,
                        rep.checks_total
                    );
                }
            }
            SpecCommands::ExportCatalog { dir, format } => {
                std::fs::create_dir_all(&dir)?;
                let is_json = format.eq_ignore_ascii_case("json");
                let ext = if is_json { "ocspec.json" } else { "ocspec.yaml" };
                let cat = core::component_catalog();
                for part in &cat {
                    let spec = core::ComponentSpec::from_catalog_part(part);
                    let rep = core::validate_component_spec(&spec);
                    if !rep.valid {
                        anyhow::bail!("built-in part {} failed validation", part.part_id);
                    }
                    let body = if is_json {
                        spec.to_json_pretty().map_err(|e| anyhow::anyhow!(e))?
                    } else {
                        spec.to_yaml().map_err(|e| anyhow::anyhow!(e))?
                    };
                    std::fs::write(dir.join(format!("{}.{ext}", spec.part_id)), body)?;
                }
                println!(
                    "✓ Exported {} validated ocspec/v1 {} files to {}",
                    cat.len(),
                    format.to_uppercase(),
                    dir.display()
                );
            }
        },
        Commands::Mcp => {
            let mut server = mcp::McpServer::new();
            server.run_stdio()?;
        }
        Commands::Review { target, out, json } => {
            let circuit = load_target_circuit(&target)?;
            let dossier = opencircuit_sim::generate_design_review_report(
                &circuit,
                &core::SimulationConfig::default(),
                &core::DesignRules::default(),
            );
            let output = if json {
                serde_json::to_string_pretty(&dossier)?
            } else {
                dossier.markdown_report.clone()
            };
            if let Some(path) = out {
                std::fs::write(&path, &output)?;
                eprintln!(
                    "✓ Design Sign-Off Dossier ({}, {}/{} gates, score {}/100) -> {}",
                    dossier.sign_off_status,
                    dossier.passed_gates,
                    dossier.total_gates,
                    dossier.readiness_score,
                    path.display()
                );
            } else {
                println!("{output}");
            }
        }
        Commands::System { action } => {
            run_system_cli(action)?;
        }
        Commands::Export {
            target,
            format,
            out,
        } => {
            run_export_cli(&target, &format, out)?;
        }
        Commands::Diff {
            base,
            head,
            markdown,
            json,
            out,
            fail_on_drc_regression,
        } => {
            run_diff_cli(&base, &head, markdown, json, out, fail_on_drc_regression)?;
        }
    }

    Ok(())
}

fn run_export_cli(target: &str, format: &str, out: Option<PathBuf>) -> Result<()> {
    let circuit = load_target_circuit(target)?;
    let slug = circuit.id.replace(' ', "_");
    let (default_ext, bytes): (&str, Vec<u8>) = match format.trim().to_ascii_lowercase().as_str() {
        "pdf" | "printpack-pdf" | "printpack" => {
            ("printpack.pdf", core::export_print_pack_pdf(&circuit))
        }
        "ibom" | "ibom-html" => (
            "ibom.html",
            core::export_interactive_bom_html(&circuit).into_bytes(),
        ),
        "schematic-svg" | "sch-svg" => (
            "schematic.svg",
            core::export_schematic_drawing_svg(&circuit).into_bytes(),
        ),
        "assembly-svg" | "asm-svg" => (
            "assembly.svg",
            core::export_assembly_drawing_svg(&circuit).into_bytes(),
        ),
        "kicad-sch" | "kicad_sch" => (
            "kicad_sch",
            core::export_kicad_sch(&circuit).into_bytes(),
        ),
        "kicad-pcb" | "kicad_pcb" => (
            "kicad_pcb",
            core::export_kicad_pcb(&circuit).into_bytes(),
        ),
        "spice" | "cir" => ("cir", core::export_spice_netlist(&circuit).into_bytes()),
        "spice-subckt" | "subckt" => (
            "subckt.cir",
            core::export_spice_subckt(&circuit).into_bytes(),
        ),
        "step" | "ap214" => (
            "step",
            core::export_board_step_ap214(&circuit).into_bytes(),
        ),
        "ipc2581" | "xml" => (
            "ipc2581.xml",
            core::export_ipc2581_xml(&circuit).into_bytes(),
        ),
        "bom" | "bom-csv" => ("bom.csv", core::export_bom_csv(&circuit).into_bytes()),
        "cam-zip" | "gerber-zip" | "fab-zip" => (
            "fab_cam.zip",
            core::build_fab_zip_bytes(&circuit),
        ),
        "canonical-v2" | "canonical" => {
            let snap = core::build_canonical_snapshot(&circuit);
            let val = serde_json::to_value(&snap)?;
            ("canonical.v2.json", core::to_canonical_json(&val).into_bytes())
        }
        other => anyhow::bail!(
            "Unknown export format '{other}'. Expected one of: pdf, schematic-svg, assembly-svg, kicad-sch, kicad-pcb, spice, spice-subckt, step, ipc2581, bom, cam-zip, canonical-v2"
        ),
    };
    let path = out.unwrap_or_else(|| PathBuf::from(format!("{slug}.{default_ext}")));
    let digest = core::sha256_hex(&bytes);
    std::fs::write(&path, &bytes)?;
    println!(
        "✓ Exported {} ({:.1} KB, sha256={}…) -> {}",
        format,
        bytes.len() as f64 / 1024.0,
        &digest[..12],
        path.display()
    );
    Ok(())
}

fn run_diff_cli(
    base_spec: &str,
    head_spec: &str,
    markdown: bool,
    json: bool,
    out: Option<PathBuf>,
    fail_on_drc_regression: bool,
) -> Result<()> {
    let base = load_target_circuit(base_spec)?;
    let head = load_target_circuit(head_spec)?;

    let eco = core::compute_circuit_eco_diff(&base, &head);
    let snap_base = core::build_canonical_snapshot(&base);
    let snap_head = core::build_canonical_snapshot(&head);
    let drc_base = core::run_drc_erc(&base, None);
    let drc_head = core::run_drc_erc(&head, None);

    let source_changed = snap_base.source_sha256 != snap_head.source_sha256;
    let sim_changed = snap_base.sim_semantic_sha256 != snap_head.sim_semantic_sha256;
    let impact_class = if !source_changed {
        "IDENTICAL"
    } else if !sim_changed {
        "LAYOUT_OR_METADATA_ONLY"
    } else {
        "ELECTRICAL_CHANGE"
    };
    let drc_delta = drc_head.error_count as i64 - drc_base.error_count as i64;

    let rendered = if json {
        serde_json::to_string_pretty(&serde_json::json!({
            "base": {
                "id": base.id,
                "name": base.name,
                "source_sha256": snap_base.source_sha256,
                "sim_semantic_sha256": snap_base.sim_semantic_sha256,
                "drc_errors": drc_base.error_count,
            },
            "head": {
                "id": head.id,
                "name": head.name,
                "source_sha256": snap_head.source_sha256,
                "sim_semantic_sha256": snap_head.sim_semantic_sha256,
                "drc_errors": drc_head.error_count,
            },
            "impact_class": impact_class,
            "source_changed": source_changed,
            "sim_semantic_changed": sim_changed,
            "drc_error_delta": drc_delta,
            "eco": eco,
        }))?
    } else if markdown {
        use std::fmt::Write;
        let mut md = String::with_capacity(2048);
        let _ = writeln!(md, "## OpenCircuit Hardware ECO Diff");
        let _ = writeln!(md);
        let _ = writeln!(md, "- **Base**: `{}` ({}) · `src={}`", base.id, base.name, &snap_base.source_sha256[..12]);
        let _ = writeln!(md, "- **Head**: `{}` ({}) · `src={}`", head.id, head.name, &snap_head.source_sha256[..12]);
        let _ = writeln!(md, "- **Impact Classification**: **`{impact_class}`** (`sim_semantic_sha256`: {})", if sim_changed { "CHANGED — re-verify simulation" } else { "INVARIANT — electrical behavior preserved" });
        let _ = writeln!(md, "- **Summary**: `+{}` / `-{}` / `~{}` components · `{}` net changes · `ΔCopper {:+.1} mm` · `ΔVias {:+}` · `ΔBOM ${:+.2}` · `ΔDRC {:+}` ({} → {})",
            eco.components_added, eco.components_removed, eco.components_modified, eco.nets_changed,
            eco.copper_delta_mm, eco.via_delta, eco.bom_cost_delta_usd, drc_delta, drc_base.error_count, drc_head.error_count);
        if !eco.changes.is_empty() {
            let _ = writeln!(md);
            let _ = writeln!(md, "| Kind | Domain | Target | Detail |");
            let _ = writeln!(md, "|---|---|---|---|");
            for ch in &eco.changes {
                let _ = writeln!(md, "| `{}` | `{}` | `{}` | {} |", ch.kind, ch.domain, ch.target, ch.detail);
            }
        }
        md
    } else {
        use std::fmt::Write;
        let mut s = String::with_capacity(1024);
        let _ = writeln!(s, "◈ OpenCircuit Hardware ECO Diff ({} → {})", base.id, head.id);
        let _ = writeln!(s, "  Impact: {impact_class} | source_sha256: {} | sim_semantic_sha256: {}",
            if source_changed { "CHANGED" } else { "SAME" },
            if sim_changed { "CHANGED" } else { "INVARIANT ✓" });
        let _ = writeln!(s, "  Parts: +{} -{} ~{} | Nets: {} | ΔCopper: {:+.1} mm | ΔVias: {:+} | ΔBOM: ${:+.2} | DRC: {} → {} ({:+})",
            eco.components_added, eco.components_removed, eco.components_modified, eco.nets_changed,
            eco.copper_delta_mm, eco.via_delta, eco.bom_cost_delta_usd, drc_base.error_count, drc_head.error_count, drc_delta);
        for ch in &eco.changes {
            let _ = writeln!(s, "  [{} · {}] {}: {}", ch.kind.to_uppercase(), ch.domain, ch.target, ch.detail);
        }
        s
    };

    if let Some(path) = out {
        std::fs::write(&path, &rendered)?;
        eprintln!("✓ Wrote Hardware ECO Diff ({impact_class}, {} changes) -> {}", eco.total_changes, path.display());
    } else {
        print!("{rendered}");
    }

    if fail_on_drc_regression && drc_delta > 0 {
        anyhow::bail!(
            "DRC regression detected: errors increased from {} to {} (+{})",
            drc_base.error_count,
            drc_head.error_count,
            drc_delta
        );
    }
    Ok(())
}

fn load_system_manifest_source(spec: &str) -> Result<(String, core::SystemManifest)> {
    let raw = match spec.trim() {
        "" | "stacked" | "mezzanine" => core::sample_stacked_mezzanine_system_yaml().to_string(),
        "dual" | "side-by-side" | "side" => core::sample_dual_board_system_yaml().to_string(),
        path => std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("Failed to read system manifest '{path}': {e}"))?,
    };
    let manifest = core::parse_system_manifest(&raw).map_err(|e| anyhow::anyhow!(e))?;
    Ok((raw, manifest))
}

fn compute_system_mna_thermal(
    manifest: &core::SystemManifest,
) -> std::collections::HashMap<String, (f64, f64)> {
    let mut sim_thermal = std::collections::HashMap::new();
    if let Ok(raw_boards) = core::compile_system_boards(manifest) {
        let sim_cfg = core::SimulationConfig {
            include_thermal: true,
            ..Default::default()
        };
        for (node, circuit) in raw_boards {
            let amb = circuit.board.ambient_temp_c;
            let mut sim = LiveSimulator::new(circuit, sim_cfg.clone());
            let fr = sim.solve_dc_operating_point();
            sim_thermal.insert(
                node.id,
                (fr.total_power_w, (fr.peak_temperature_c - amb).max(0.0)),
            );
        }
    }
    sim_thermal
}

fn run_system_cli(action: SystemCommands) -> Result<()> {
    match action {
        SystemCommands::Sample { layout, out } => {
            let yaml = if layout.eq_ignore_ascii_case("dual") || layout.eq_ignore_ascii_case("side") {
                core::sample_dual_board_system_yaml()
            } else {
                core::sample_stacked_mezzanine_system_yaml()
            };
            if let Some(p) = out {
                std::fs::write(&p, yaml)?;
                eprintln!("✓ Wrote sample opencircuit_system: v1 manifest -> {}", p.display());
            } else {
                print!("{yaml}");
            }
        }
        SystemCommands::Verify {
            manifest: spec,
            json,
            strict,
        } => {
            let (_raw, manifest) = load_system_manifest_source(&spec)?;
            let sim_thermal = compute_system_mna_thermal(&manifest);
            let report = core::compile_and_verify_system_with_powers(&manifest, Some(&sim_thermal))
                .map_err(|e| anyhow::anyhow!(e))?;
            let board_drc_errors: usize = report.boards.iter().map(|b| b.drc_errors).sum();
            let ok = report.passed && (!strict || board_drc_errors == 0);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "◈ OpenCircuit System Verification ({}) — {}",
                    report.system_id,
                    if ok { "PASS ✓" } else { "FAIL ✕" }
                );
                println!(
                    "  Boards: {} | Interconnects: {} ({} wires) | Worst ΔV: {:.2} mV | Max Amp: {:.1}% | Loss: {:.1} mW",
                    report.board_count,
                    report.interconnect_count,
                    report.total_wires,
                    report.worst_vdrop_mv,
                    report.worst_ampacity_pct,
                    report.total_harness_loss_mw
                );
                if let Some(enc) = &report.enclosure {
                    println!(
                        "  Enclosure [SYS-503]: {} ({:.0}×{:.0}×{:.0} mm) — {} (min margin {:.2} mm, {} collisions)",
                        enc.name,
                        enc.inner_mm[0],
                        enc.inner_mm[1],
                        enc.inner_mm[2],
                        if enc.passed { "FIT ✓" } else { "COLLISION ✕" },
                        enc.min_margin_mm,
                        enc.collision_count
                    );
                }
                if let Some(th) = &report.thermal {
                    println!(
                        "  Thermal   [SYS-504]: {} — Cavity {:.1}°C (+{:.1}°C) | Peak Tj {:.1}°C | {:.2} W @ {:.1} CFM ({})",
                        if th.passed { "OK ✓" } else { "OVERTEMP ✕" },
                        th.cavity_temp_c,
                        th.cavity_rise_c,
                        th.peak_junction_c,
                        th.total_power_w,
                        th.airflow_cfm,
                        th.enclosure_material
                    );
                }
                println!(
                    "  BOM: {} SKUs | Board DRC Errors: {} | system_sha256: {}",
                    report.bom.len(),
                    board_drc_errors,
                    report.system_sha256
                );
                for issue in &report.issues {
                    println!(
                        "  [{} · {}] {}: {}",
                        issue.code,
                        issue.severity.to_uppercase(),
                        issue.scope,
                        issue.message
                    );
                }
            }
            if !ok {
                anyhow::bail!(
                    "System '{}' failed verification ({} system errors, {} board DRC errors)",
                    report.system_id,
                    report.error_count,
                    board_drc_errors
                );
            }
        }
        SystemCommands::Step {
            manifest: spec,
            out,
        } => {
            let (_raw, manifest) = load_system_manifest_source(&spec)?;
            let step = core::export_system_step_ap214(&manifest).map_err(|e| anyhow::anyhow!(e))?;
            let solids = step.matches("MANIFOLD_SOLID_BREP").count();
            if out.as_deref() == Some(std::path::Path::new("-")) {
                print!("{step}");
            } else {
                let path = out.unwrap_or_else(|| PathBuf::from(format!("{}.assembly.step", manifest.id)));
                std::fs::write(&path, &step)?;
                println!(
                    "✓ Exported multi-board STEP AP214 ({solids} solids, {:.1} KB) -> {}",
                    step.len() as f64 / 1024.0,
                    path.display()
                );
            }
        }
        SystemCommands::Dossier {
            manifest: spec,
            out,
        } => {
            let (_raw, manifest) = load_system_manifest_source(&spec)?;
            let sim_thermal = compute_system_mna_thermal(&manifest);
            let report = core::compile_and_verify_system_with_powers(&manifest, Some(&sim_thermal))
                .map_err(|e| anyhow::anyhow!(e))?;
            let md = core::export_system_signoff_markdown(&report);
            if let Some(path) = out {
                std::fs::write(&path, &md)?;
                println!(
                    "✓ Exported 5-gate System Sign-Off Dossier ({:.1} KB, sha={}…) -> {}",
                    md.len() as f64 / 1024.0,
                    &report.system_sha256[..12],
                    path.display()
                );
            } else {
                print!("{md}");
            }
        }
        SystemCommands::ReleaseZip {
            manifest: spec,
            out,
            require_pass,
        } => {
            let (raw, manifest) = load_system_manifest_source(&spec)?;
            let sim_thermal = compute_system_mna_thermal(&manifest);
            if require_pass {
                let rep = core::compile_and_verify_system_with_powers(&manifest, Some(&sim_thermal))
                    .map_err(|e| anyhow::anyhow!(e))?;
                if !rep.passed {
                    anyhow::bail!(
                        "Refusing to emit release bundle: '{}' failed verification ({} errors)",
                        rep.system_id,
                        rep.error_count
                    );
                }
            }
            let (zip_bytes, sum) =
                core::build_system_release_zip_bytes(&manifest, Some(&raw), Some(&sim_thermal))
                    .map_err(|e| anyhow::anyhow!(e))?;
            let path = out.unwrap_or_else(|| PathBuf::from(format!("{}.release.zip", manifest.id)));
            std::fs::write(&path, &zip_bytes)?;
            println!(
                "✓ Built deterministic System Release .ZIP ({} files, {:.1} KB) -> {}\n  zip_sha256:    {}\n  system_sha256: {}",
                sum.file_count,
                zip_bytes.len() as f64 / 1024.0,
                path.display(),
                sum.zip_sha256,
                sum.system_sha256
            );
        }
        SystemCommands::Spice {
            manifest: spec,
            out,
        } => {
            let (_raw, manifest) = load_system_manifest_source(&spec)?;
            let cir = core::export_system_spice_netlist(&manifest)
                .map_err(|e| anyhow::anyhow!(e))?;
            if let Some(path) = out {
                std::fs::write(&path, &cir)?;
                println!(
                    "✓ Exported multi-board hierarchical SPICE netlist ({:.1} KB) -> {}",
                    cir.len() as f64 / 1024.0,
                    path.display()
                );
            } else {
                print!("{cir}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod grpc_e2e_tests {
    use super::*;
    use tokio_stream::StreamExt;

    #[tokio::test]
    async fn grpc_circuit_and_simulation_service_e2e() {
        let svc = EngineService {
            state: Arc::new(EngineState::new()),
        };

        // 1. ListPresets & LoadPreset
        let presets = svc
            .list_presets(Request::new(pb::ListPresetsRequest {}))
            .await
            .expect("list_presets")
            .into_inner();
        assert!(presets.presets.len() >= 8);

        let loaded = svc
            .load_preset(Request::new(pb::LoadPresetRequest {
                preset_id: "mosfet_led_driver".into(),
            }))
            .await
            .expect("load_preset")
            .into_inner();
        assert!(loaded.circuit.is_some());

        // 2. CompileYaml (with Spec v2 bridges) + ExportYaml roundtrip + ListCircuits
        let yaml = r#"
opencircuit: v1
name: gRPC E2E Schmitt Divider
components:
  V1: { type: voltage_source, value: 3.3V }
  R1: { type: resistor, value: 5k }
  R2: { type: resistor, value: 10k }
  R3: { type: resistor, value: 10k }
nets:
  VCC: [V1.+, R1.1]
  SENSE: [R1.2, R2.1]
  DIG_OUT: [R3.1]
  GND: [V1.-, R2.2, R3.2]
domains:
  SENSE: { kind: analog, voltage_nom_v: 3.3 }
  DIG_OUT: { kind: digital, voltage_nom_v: 5.0 }
bridges:
  - id: BR1
    kind: schmitt_comparator
    from_net: SENSE
    to_net: DIG_OUT
    v_il_v: 1.0
    v_ih_v: 2.0
"#;
        let compiled = svc
            .compile_yaml(Request::new(pb::CompileYamlRequest {
                yaml_source: yaml.into(),
                persist: true,
            }))
            .await
            .expect("compile_yaml")
            .into_inner();
        let circ = compiled.circuit.expect("compiled circuit");
        let cid = circ.id.clone();

        let exported = svc
            .export_yaml(Request::new(pb::ExportYamlRequest {
                circuit_id: cid.clone(),
            }))
            .await
            .expect("export_yaml")
            .into_inner();
        assert!(exported.yaml_source.contains("BR1"));

        // 3. EvaluateOperatingPoint (DC) -> verifies active bridge drives ~5.0V on DIG_OUT over gRPC!
        let dc = svc
            .evaluate_operating_point(Request::new(pb::EvaluateOperatingPointRequest {
                circuit_id: cid.clone(),
                inline_circuit: None,
                ambient_temp_c: 25.0,
            }))
            .await
            .expect("evaluate_operating_point")
            .into_inner();
        let dc_frame = dc.frame.expect("dc frame");
        let v_dig = *dc_frame.node_voltages_v.get("DIG_OUT").unwrap_or(&0.0);
        assert!(
            (v_dig - 5.0).abs() < 0.25,
            "expected gRPC DC op active bridge DIG_OUT≈5.0V, got {v_dig}"
        );

        // 4. RunSimulation (Transient + AC Sweep)
        let sim_res = svc
            .run_simulation(Request::new(pb::RunSimulationRequest {
                circuit_id: cid.clone(),
                inline_circuit: None,
                config: Some(pb::SimulationConfig {
                    mode: pb::AnalysisMode::Transient as i32,
                    time_step_s: 0.005,
                    duration_s: 0.03,
                    ambient_temp_c: 25.0,
                    include_parasitics: true,
                    include_thermal: true,
                    ..Default::default()
                }),
            }))
            .await
            .expect("run_simulation")
            .into_inner()
            .result
            .expect("sim result");
        assert!(sim_res.frames.len() >= 5);

        // 5. StreamSimulation (Server streaming RPC)
        let mut stream = svc
            .stream_simulation(Request::new(pb::StreamSimulationRequest {
                circuit_id: cid.clone(),
                inline_circuit: None,
                config: None,
                frame_count: 6,
                target_fps: 0.0,
            }))
            .await
            .expect("stream_simulation")
            .into_inner();
        let mut streamed_frames = 0usize;
        while let Some(item) = stream.next().await {
            let msg = item.expect("stream frame ok");
            assert!(msg.frame.is_some());
            streamed_frames += 1;
        }
        assert_eq!(streamed_frames, 6);

        // 6. AutoRouteBoard, DeleteCircuit, and Error Path Validation
        let routed = svc
            .auto_route_board(Request::new(pb::AutoRouteBoardRequest {
                circuit_id: cid.clone(),
            }))
            .await
            .expect("auto_route_board")
            .into_inner();
        assert!(routed.circuit.is_some());

        let del = svc
            .delete_circuit(Request::new(pb::DeleteCircuitRequest {
                circuit_id: cid.clone(),
            }))
            .await
            .expect("delete_circuit")
            .into_inner();
        assert!(del.deleted);

        // Deleted circuit must return NotFound
        let missing = svc
            .get_circuit(Request::new(pb::GetCircuitRequest { circuit_id: cid }))
            .await;
        assert_eq!(missing.unwrap_err().code(), tonic::Code::NotFound);

        // Malformed YAML must return InvalidArgument (never panic)
        let bad_yaml = svc
            .compile_yaml(Request::new(pb::CompileYamlRequest {
                yaml_source: ":::not valid yaml[[[".into(),
                persist: false,
            }))
            .await;
        assert_eq!(bad_yaml.unwrap_err().code(), tonic::Code::InvalidArgument);
    }

    #[test]
    fn cli_system_commands_verify_step_dossier_and_release_zip_e2e() {
        let dir = std::env::temp_dir().join(format!("oc_sys_cli_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest_path = dir.join("stacked.yaml");
        let step_path = dir.join("stacked.step");
        let dossier_path = dir.join("stacked.md");
        let zip_path = dir.join("stacked.release.zip");

        run_system_cli(SystemCommands::Sample {
            layout: "stacked".into(),
            out: Some(manifest_path.clone()),
        })
        .unwrap();
        assert!(manifest_path.exists());

        run_system_cli(SystemCommands::Verify {
            manifest: manifest_path.to_string_lossy().into_owned(),
            json: false,
            strict: false,
        })
        .unwrap();

        run_system_cli(SystemCommands::Step {
            manifest: manifest_path.to_string_lossy().into_owned(),
            out: Some(step_path.clone()),
        })
        .unwrap();
        let step = std::fs::read_to_string(&step_path).unwrap();
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.contains("remote_sensor_M3_STANDOFF_1"));

        run_system_cli(SystemCommands::Dossier {
            manifest: manifest_path.to_string_lossy().into_owned(),
            out: Some(dossier_path.clone()),
        })
        .unwrap();
        let md = std::fs::read_to_string(&dossier_path).unwrap();
        assert!(md.contains("READY FOR SYSTEM RELEASE"));
        assert!(md.contains("SYS-504"));

        run_system_cli(SystemCommands::ReleaseZip {
            manifest: manifest_path.to_string_lossy().into_owned(),
            out: Some(zip_path.clone()),
            require_pass: true,
        })
        .unwrap();
        let zip = std::fs::read(&zip_path).unwrap();
        assert_eq!(&zip[0..4], b"PK\x03\x04");
        assert!(zip.len() > 100_000);

        let spice_path = dir.join("stacked.system.cir");
        run_system_cli(SystemCommands::Spice {
            manifest: manifest_path.to_string_lossy().into_owned(),
            out: Some(spice_path.clone()),
        })
        .unwrap();
        let cir = std::fs::read_to_string(&spice_path).unwrap();
        assert!(cir.contains(".SUBCKT OC_BRD_CARRIER_MAIN"));
        assert!(cir.contains("R_H_"));

        // Verify unified single-board `export` CLI across PDF, KiCad SCH/PCB & SPICE SUBCKT
        let pdf_out = dir.join("board.printpack.pdf");
        run_export_cli("mixed_signal_pvt_dft", "pdf", Some(pdf_out.clone())).unwrap();
        assert!(std::fs::read(&pdf_out).unwrap().starts_with(b"%PDF-1.4\n"));

        let ksch_out = dir.join("board.kicad_sch");
        run_export_cli("mixed_signal_pvt_dft", "kicad-sch", Some(ksch_out.clone())).unwrap();
        assert!(std::fs::read_to_string(&ksch_out).unwrap().starts_with("(kicad_sch\n"));

        let kpcb_out = dir.join("board.kicad_pcb");
        run_export_cli("mixed_signal_pvt_dft", "kicad-pcb", Some(kpcb_out.clone())).unwrap();
        assert!(std::fs::read_to_string(&kpcb_out).unwrap().starts_with("(kicad_pcb\n"));

        let ibom_out = dir.join("board.ibom.html");
        run_export_cli("mixed_signal_pvt_dft", "ibom", Some(ibom_out.clone())).unwrap();
        assert!(std::fs::read_to_string(&ibom_out).unwrap().starts_with("<!DOCTYPE html>"));

        // Verify structural Hardware ECO `diff` CLI (Markdown & JSON)
        let diff_md = dir.join("eco.md");
        run_diff_cli(
            "mosfet_led_driver",
            "mixed_signal_pvt_dft",
            true,
            false,
            Some(diff_md.clone()),
            false,
        )
        .unwrap();
        let diff_txt = std::fs::read_to_string(&diff_md).unwrap();
        assert!(diff_txt.contains("OpenCircuit Hardware ECO Diff"));
        assert!(diff_txt.contains("ELECTRICAL_CHANGE"));

        let diff_same = dir.join("eco_same.json");
        run_diff_cli(
            "mixed_signal_pvt_dft",
            "mixed_signal_pvt_dft",
            false,
            true,
            Some(diff_same.clone()),
            true,
        )
        .unwrap();
        assert!(std::fs::read_to_string(&diff_same).unwrap().contains("\"IDENTICAL\""));

        let _ = std::fs::remove_dir_all(&dir);
    }
}

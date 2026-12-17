//! OpenCircuit Browser WASM Engine
//!
//! Runs the exact same Rust core domain model, PCB autorouter, YAML compiler,
//! MNA mixed-signal + thermal physics simulator, and stylized wgpu WGSL renderer
//! natively in the browser via WebGPU (with automatic WebGL2 fallback).

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code, unused_imports))]

#[cfg(target_arch = "wasm32")]
mod browser {
    use glam::Vec3;
    use opencircuit_core::*;
    use opencircuit_render::{HardwareRenderer, OrbitCamera};
    use opencircuit_sim::{run_ac_sweep, run_monte_carlo, run_parametric_sweep, LiveSimulator};
    use serde::{Deserialize, Serialize};
    use wasm_bindgen::prelude::*;
    use web_sys::HtmlCanvasElement;

    #[derive(Serialize)]
    struct PresetDto {
        id: &'static str,
        name: &'static str,
        description: &'static str,
        category: &'static str,
        component_count: usize,
        net_count: usize,
        solder_mask: SolderMaskColor,
        width_mm: f64,
        height_mm: f64,
        layer_count: u32,
    }

    #[derive(Serialize)]
    struct ProjectedLabel {
        id: String,
        label: String,
        u: f32,
        v: f32,
        temp_c: f64,
        selected: bool,
        warning: bool,
    }

    #[derive(Deserialize)]
    struct RenderPatch {
        mode: Option<RenderMode>,
        show_current_flow: Option<bool>,
        current_flow_intensity: Option<f32>,
        flow_speed: Option<f32>,
        flow_density: Option<f32>,
        layer_explode: Option<f32>,
        show_top_copper: Option<bool>,
        show_bottom_copper: Option<bool>,
        show_components: Option<bool>,
        highlighted_net: Option<String>,
        show_thermal_overlay: Option<bool>,
        thermal_blend: Option<f32>,
        show_grid: Option<bool>,
        show_silkscreen: Option<bool>,
        bloom_intensity: Option<f32>,
        exposure: Option<f32>,
    }

    #[derive(Deserialize)]
    struct ComponentPatch {
        label: Option<String>,
        primary_value: Option<f64>,
        secondary_value: Option<f64>,
        duty_cycle: Option<f64>,
        offset_value: Option<f64>,
        state_active: Option<bool>,
        x: Option<f64>,
        y: Option<f64>,
        rotation_deg: Option<f64>,
        emission_rgb: Option<[f32; 3]>,
        pin_nets: Option<std::collections::BTreeMap<String, String>>,
        esr_ohms: Option<f64>,
        tolerance_ratio: Option<f64>,
        r_theta_ja: Option<f64>,
        rated_power_w: Option<f64>,
    }

    #[wasm_bindgen]
    pub struct OpenCircuitBrowserEngine {
        surface: wgpu::Surface<'static>,
        surface_config: wgpu::SurfaceConfiguration,
        device: wgpu::Device,
        queue: wgpu::Queue,
        renderer: HardwareRenderer,
        backend_label: String,

        circuit: Circuit,
        simulator: LiveSimulator,
        sim_config: SimulationConfig,
        camera: OrbitCamera,
        camera_goal: Option<OrbitCamera>,
        render_settings: RenderSettings,
        selected_id: Option<String>,
        mesh_dirty: bool,
    }

    #[wasm_bindgen]
    impl OpenCircuitBrowserEngine {
        /// Initializes the Rust wgpu hardware renderer on an HTML `<canvas>` element.
        /// Prefers WebGPU (full HDR Rgba16Float bloom) and automatically falls back to WebGL2.
        pub async fn create(canvas: HtmlCanvasElement) -> Result<OpenCircuitBrowserEngine, JsValue> {
            console_error_panic_hook::set_once();

            let width = canvas.width().max(640);
            let height = canvas.height().max(400);

            // Try WebGPU first, then automatically fall back to WebGL2
            let (surface, adapter, is_webgpu) = match try_init_backend(&canvas, true).await {
                Ok((s, a)) => (s, a, true),
                Err(_) => {
                    let (s, a) = try_init_backend(&canvas, false)
                        .await
                        .map_err(|e| JsValue::from_str(&format!("GPU initialization failed (WebGPU & WebGL2): {e}")))?;
                    (s, a, false)
                }
            };

            let info = adapter.get_info();
            let backend_label = match (is_webgpu, info.name.trim().is_empty()) {
                (true, true) => "WebGPU".to_string(),
                (true, false) => format!("WebGPU · {}", info.name.trim()),
                (false, true) => "WebGL2".to_string(),
                (false, false) => format!("WebGL2 · {}", info.name.trim()),
            };

            let limits = if is_webgpu {
                wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits())
            } else {
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
            };

            let (device, queue) = adapter
                .request_device(
                    &wgpu::DeviceDescriptor {
                        label: Some("opencircuit_browser_device"),
                        required_features: wgpu::Features::empty(),
                        required_limits: limits,
                        memory_hints: Default::default(),
                    },
                    None,
                )
                .await
                .map_err(|e| JsValue::from_str(&format!("request_device failed: {e}")))?;

            let caps = surface.get_capabilities(&adapter);
            // Prefer non-sRGB output because POST_SHADER_WGSL already applies ACES + gamma encoding
            let surface_format = caps
                .formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .or_else(|| caps.formats.first().copied())
                .unwrap_or(wgpu::TextureFormat::Rgba8Unorm);

            let surface_config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: surface_format,
                width,
                height,
                present_mode: wgpu::PresentMode::AutoVsync,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            };
            surface.configure(&device, &surface_config);

            // Use HDR Rgba16Float when filterable & renderable (WebGPU); Rgba8Unorm on WebGL2 fallback
            let hdr_features = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
            let can_hdr = is_webgpu
                && hdr_features
                    .allowed_usages
                    .contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
                && hdr_features.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE);
            let hdr_format = if can_hdr {
                wgpu::TextureFormat::Rgba16Float
            } else {
                wgpu::TextureFormat::Rgba8Unorm
            };

            let circuit = load_preset("mosfet_led_driver")
                .ok_or_else(|| JsValue::from_str("missing default preset"))?;
            let sim_config = SimulationConfig::default();
            let mut simulator = LiveSimulator::new(circuit.clone(), sim_config.clone());
            let _ = simulator.solve_dc_operating_point();
            let _ = simulator.step(0.004);

            let mut render_settings = RenderSettings::default();
            render_settings.width_px = width;
            render_settings.height_px = height;

            let mut renderer = HardwareRenderer::new_with_formats(
                &device,
                width,
                height,
                hdr_format,
                surface_format,
            );
            renderer.upload_scene(
                &device,
                &circuit,
                Some(simulator.last_frame()),
                None,
                &render_settings,
            );

            Ok(Self {
                surface,
                surface_config,
                device,
                queue,
                renderer,
                backend_label,
                circuit,
                simulator,
                sim_config,
                camera: OrbitCamera::preset_iso(),
                camera_goal: None,
                render_settings,
                selected_id: None,
                mesh_dirty: false,
            })
        }

        pub fn backend_info(&self) -> String {
            self.backend_label.clone()
        }

        pub fn resize(&mut self, width: u32, height: u32) {
            let max_dim = self.device.limits().max_texture_dimension_2d.min(2048);
            let w = width.clamp(64, max_dim);
            let h = height.clamp(64, max_dim);
            if self.surface_config.width == w && self.surface_config.height == h {
                return;
            }
            self.surface_config.width = w;
            self.surface_config.height = h;
            self.surface.configure(&self.device, &self.surface_config);
            self.renderer.resize(&self.device, w, h);
            self.render_settings.width_px = w;
            self.render_settings.height_px = h;
        }

        pub fn list_presets_json(&self) -> String {
            let list: Vec<PresetDto> = list_presets()
                .into_iter()
                .filter_map(|p| {
                    let c = load_preset(p.id)?;
                    Some(PresetDto {
                        id: p.id,
                        name: p.name,
                        description: p.description,
                        category: p.category,
                        component_count: c.components.len(),
                        net_count: c.nets.len(),
                        solder_mask: c.board.solder_mask,
                        width_mm: c.board.width_mm,
                        height_mm: c.board.height_mm,
                        layer_count: c.board.layer_count,
                    })
                })
                .collect();
            serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
        }

        pub fn load_preset(&mut self, preset_id: &str) -> Result<String, JsValue> {
            let circuit = load_preset(preset_id)
                .ok_or_else(|| JsValue::from_str(&format!("unknown preset '{preset_id}'")))?;
            self.set_circuit_internal(circuit);
            Ok(self.get_circuit_json())
        }

        pub fn compile_yaml(&mut self, yaml_src: &str) -> Result<String, JsValue> {
            let (circuit, diagnostics) = compile_yaml(yaml_src)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            self.set_circuit_internal(circuit);
            let payload = serde_json::json!({
                "circuit": &self.circuit,
                "diagnostics": diagnostics,
            });
            Ok(payload.to_string())
        }

        pub fn export_yaml(&self) -> Result<String, JsValue> {
            export_yaml(&self.circuit).map_err(|e| JsValue::from_str(&e.to_string()))
        }

        pub fn get_circuit_json(&self) -> String {
            serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into())
        }

        pub fn get_render_settings_json(&self) -> String {
            serde_json::to_string(&self.render_settings).unwrap_or_else(|_| "{}".into())
        }

        pub fn set_render_settings_json(&mut self, patch_json: &str) -> Result<(), JsValue> {
            let patch: RenderPatch = serde_json::from_str(patch_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            if let Some(m) = patch.mode {
                self.render_settings.mode = m;
            }
            if let Some(v) = patch.show_current_flow {
                self.render_settings.show_current_flow = v;
            }
            if let Some(v) = patch.current_flow_intensity {
                self.render_settings.current_flow_intensity = v;
            }
            if let Some(v) = patch.flow_speed {
                self.render_settings.flow_speed = v.clamp(0.05, 8.0);
            }
            if let Some(v) = patch.flow_density {
                self.render_settings.flow_density = v.clamp(0.2, 4.0);
            }
            if let Some(v) = patch.layer_explode {
                self.render_settings.layer_explode = v.clamp(0.0, 1.0);
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.show_top_copper {
                self.render_settings.show_top_copper = v;
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.show_bottom_copper {
                self.render_settings.show_bottom_copper = v;
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.show_components {
                self.render_settings.show_components = v;
                self.mesh_dirty = true;
            }
            if let Some(net) = patch.highlighted_net {
                self.render_settings.highlighted_net = if net.trim().is_empty() { None } else { Some(net) };
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.show_thermal_overlay {
                self.render_settings.show_thermal_overlay = v;
            }
            if let Some(v) = patch.thermal_blend {
                self.render_settings.thermal_blend = v;
            }
            if let Some(v) = patch.show_grid {
                self.render_settings.show_grid = v;
            }
            if let Some(v) = patch.show_silkscreen {
                self.render_settings.show_silkscreen = v;
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.bloom_intensity {
                self.render_settings.bloom_intensity = v;
            }
            if let Some(v) = patch.exposure {
                self.render_settings.exposure = v;
            }
            Ok(())
        }

        pub fn set_solder_mask(&mut self, mask_name: &str) {
            let mask = match mask_name {
                "emerald" => SolderMaskColor::Emerald,
                "cobalt" => SolderMaskColor::Cobalt,
                "crimson" => SolderMaskColor::Crimson,
                "arctic_white" => SolderMaskColor::ArcticWhite,
                "amber_polyimide" => SolderMaskColor::AmberPolyimide,
                _ => SolderMaskColor::MatteObsidian,
            };
            self.circuit.board.solder_mask = mask;
            self.mesh_dirty = true;
        }

        pub fn update_component_json(&mut self, id: &str, patch_json: &str) -> Result<String, JsValue> {
            let patch: ComponentPatch = serde_json::from_str(patch_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let comp = self
                .circuit
                .component_mut(id)
                .ok_or_else(|| JsValue::from_str(&format!("component '{id}' not found")))?;

            if let Some(l) = patch.label {
                comp.label = l;
            }
            if let Some(v) = patch.primary_value {
                comp.params.primary_value = v;
            }
            if let Some(v) = patch.secondary_value {
                comp.params.secondary_value = v;
            }
            if let Some(v) = patch.duty_cycle {
                comp.params.duty_cycle = v.clamp(0.02, 0.98);
            }
            if let Some(v) = patch.offset_value {
                comp.params.offset_value = v;
            }
            if let Some(v) = patch.state_active {
                comp.params.state_active = v;
            }
            if let Some(x) = patch.x {
                comp.position_mm.x = x;
            }
            if let Some(y) = patch.y {
                comp.position_mm.y = y;
            }
            if let Some(rot) = patch.rotation_deg {
                comp.rotation_deg = rot % 360.0;
            }
            if let Some([r, g, b]) = patch.emission_rgb {
                comp.params.emission_color = ColorRgba::rgb(r, g, b);
            }
            if let Some(pin_nets) = patch.pin_nets {
                for pin in &mut comp.pins {
                    if let Some(net) = pin_nets.get(&pin.name) {
                        pin.net_name = net.clone();
                    }
                }
            }
            if let Some(esr) = patch.esr_ohms {
                comp.params.parasitics.esr_ohms = esr.max(0.0);
            }
            if let Some(tol) = patch.tolerance_ratio {
                comp.params.parasitics.tolerance_ratio = tol.clamp(0.0, 0.5);
            }
            if let Some(rth) = patch.r_theta_ja {
                comp.params.thermal.r_theta_ja = rth.max(1.0);
            }
            if let Some(rp) = patch.rated_power_w {
                comp.params.thermal.rated_power_w = rp.max(0.01);
            }

            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        pub fn optimize_placement_json(&mut self, strategy_name: &str) -> String {
            let strategy = match strategy_name {
                "min_wirelength" => PlacementStrategy::MinWirelength,
                "thermal_spread" => PlacementStrategy::ThermalSpread,
                "compact_grid" => PlacementStrategy::CompactGrid,
                _ => PlacementStrategy::SignalFlow,
            };
            let last_frame = self.simulator.last_frame().clone();
            let metrics = optimize_placement(&mut self.circuit, strategy, Some(&last_frame));
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::to_string(&metrics).unwrap_or_else(|_| "{}".into())
        }

        pub fn scramble_placement_json(&mut self, seed: u32) -> String {
            scramble_placement(&mut self.circuit, seed as u64);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            let info = serde_json::json!({
                "hpwl_mm": compute_hpwl_mm(&self.circuit),
                "overlaps": count_courtyard_overlaps(&self.circuit),
                "trace_length_mm": compute_total_trace_length_mm(&self.circuit),
            });
            info.to_string()
        }

        pub fn run_drc_erc_json(&self) -> String {
            let report = run_drc_erc(&self.circuit, Some(self.simulator.last_frame()));
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        pub fn get_bom_json(&self) -> String {
            let bom = generate_bom(&self.circuit);
            serde_json::to_string(&bom).unwrap_or_else(|_| "{}".into())
        }

        pub fn export_bom_csv(&self) -> String {
            export_bom_csv(&self.circuit)
        }

        pub fn export_spice_netlist(&self) -> String {
            export_spice_netlist(&self.circuit)
        }

        /// Returns RS-274X Gerber copper/outline + Excellon NC Drill + SMT Pick-and-Place CPL files.
        pub fn get_cam_package_json(&self) -> String {
            let pkg = generate_cam_package(&self.circuit);
            serde_json::to_string(&pkg).unwrap_or_else(|_| "{}".into())
        }

        /// Returns multi-layer PCB stackup & per-net IPC-2221 ampacity / microstrip Z0 / IR drop analysis.
        pub fn get_stackup_analysis_json(&self) -> String {
            let report = analyze_stackup_and_nets(&self.circuit, Some(self.simulator.last_frame()));
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        /// Live-moves a component during interactive 3D/2D drag; set `autoroute_now=true` on release.
        pub fn move_component_live(
            &mut self,
            id: &str,
            x_mm: f64,
            y_mm: f64,
            autoroute_now: bool,
        ) -> Result<String, JsValue> {
            let hw = (self.circuit.board.width_mm * 0.5 - 4.0).max(5.0);
            let hh = (self.circuit.board.height_mm * 0.5 - 4.0).max(5.0);
            let snapped_x = (x_mm.clamp(-hw, hw) * 2.0).round() * 0.5;
            let snapped_y = (y_mm.clamp(-hh, hh) * 2.0).round() * 0.5;
            let comp = self
                .circuit
                .component_mut(id)
                .ok_or_else(|| JsValue::from_str(&format!("component '{id}' not found")))?;
            comp.position_mm.x = snapped_x;
            comp.position_mm.y = snapped_y;
            if autoroute_now {
                autoroute_board(&mut self.circuit);
                self.simulator.update_circuit(self.circuit.clone());
            }
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Updates frequency (Hz) and/or duty cycle (0.05..0.95) for a dynamic source without full board reroute.
        pub fn set_source_excitation_json(
            &mut self,
            comp_id: &str,
            freq_hz: Option<f64>,
            duty_cycle: Option<f64>,
            amplitude_v: Option<f64>,
        ) -> Result<String, JsValue> {
            let comp = self
                .circuit
                .component_mut(comp_id)
                .ok_or_else(|| JsValue::from_str(&format!("source '{comp_id}' not found")))?;
            if let Some(f) = freq_hz {
                comp.params.secondary_value = f.clamp(0.1, 100_000.0);
            }
            if let Some(d) = duty_cycle {
                comp.params.duty_cycle = d.clamp(0.05, 0.95);
            }
            if let Some(v) = amplitude_v {
                comp.params.primary_value = v.clamp(0.1, 60.0);
            }
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Intersects a normalized viewport UV ray with the top PCB plane (y = top_y) for 3D drag-move.
        pub fn screen_uv_to_board_mm_json(&self, uv_x: f32, uv_y: f32) -> String {
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let (orig, dir) = self.camera.screen_ray(uv_x, uv_y, aspect);
            let plane_y = (self.circuit.board.thickness_mm as f32) * 0.5
                + self.render_settings.layer_explode.clamp(0.0, 1.0) * 11.2;
            if dir.y.abs() < 1e-4 {
                return "null".into();
            }
            let t = (plane_y - orig.y) / dir.y;
            if t <= 0.0 {
                return "null".into();
            }
            let hit = orig + dir * t;
            serde_json::json!({ "x": hit.x, "y": hit.z }).to_string()
        }

        /// Non-focusing hit test for checking which component lies under the pointer before dragging.
        pub fn hit_test_component(&self, uv_x: f32, uv_y: f32) -> Option<String> {
            self.renderer.pick_component(&self.camera, uv_x, uv_y)
        }

        pub fn run_parametric_sweep_json(
            &self,
            component_id: &str,
            start_value: f64,
            stop_value: f64,
            steps: u32,
        ) -> String {
            let res = run_parametric_sweep(
                &self.circuit,
                component_id,
                start_value,
                stop_value,
                steps as usize,
            );
            serde_json::to_string(&res).unwrap_or_else(|_| "{}".into())
        }

        pub fn run_monte_carlo_json(&self, trials: u32, seed: u32) -> String {
            let res = run_monte_carlo(&self.circuit, trials as usize, seed as u64);
            serde_json::to_string(&res).unwrap_or_else(|_| "{}".into())
        }

        pub fn warmup_history_json(&mut self, frames: u32, dt_s: f64) -> String {
            let count = frames.clamp(1, 240);
            let dt = dt_s.clamp(1e-4, 0.02);
            let mut out = Vec::with_capacity(count as usize);
            for _ in 0..count {
                out.push(self.simulator.step(dt));
            }
            self.mesh_dirty = true;
            serde_json::to_string(&out).unwrap_or_else(|_| "[]".into())
        }

        pub fn add_component(&mut self, kind_name: &str) -> Result<String, JsValue> {
            let kind: ComponentKind = serde_json::from_str(&format!("\"{kind_name}\""))
                .map_err(|e| JsValue::from_str(&format!("invalid kind '{kind_name}': {e}")))?;
            let prefix = kind.designator_prefix();
            let mut idx = 1usize;
            while self.circuit.component(&format!("{prefix}{idx}")).is_some() {
                idx += 1;
            }
            let id = format!("{prefix}{idx}");
            let angle = (self.circuit.components.len() as f64) * 1.15;
            let pos = Vec2::new(angle.cos() * 14.0, angle.sin() * 10.0);
            let comp = make_component(&id, kind, pos);
            self.circuit.components.push(comp);
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.selected_id = Some(id.clone());
            self.mesh_dirty = true;
            Ok(id)
        }

        pub fn remove_component(&mut self, id: &str) {
            self.circuit.components.retain(|c| c.id != id);
            if self.selected_id.as_deref() == Some(id) {
                self.selected_id = None;
            }
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
        }

        pub fn autoroute(&mut self) {
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
        }

        pub fn reset_simulation(&mut self) {
            self.simulator.reset();
            let _ = self.simulator.solve_dc_operating_point();
            self.mesh_dirty = true;
        }

        pub fn step_once(&mut self, dt_s: f64) -> String {
            let frame = self.simulator.step(dt_s);
            self.mesh_dirty = true;
            serde_json::to_string(&frame).unwrap_or_else(|_| "{}".into())
        }

        /// Advances simulation (when `running` is true), glides camera toward focus target,
        /// updates dynamic GPU buffers, renders one 3D frame, and returns live JSON telemetry.
        pub fn step_and_render(&mut self, dt_sim: f64, anim_time_s: f32, running: bool) -> String {
            // Smooth exponential ease-out camera focus glide
            if let Some(goal) = self.camera_goal {
                let k = 0.14f32;
                self.camera.target = self.camera.target.lerp(goal.target, k);
                self.camera.distance += (goal.distance - self.camera.distance) * k;
                self.camera.pitch += (goal.pitch - self.camera.pitch) * k;
                self.camera.yaw += (goal.yaw - self.camera.yaw) * k;
                let err = self.camera.target.distance(goal.target)
                    + (self.camera.distance - goal.distance).abs() * 0.25
                    + (self.camera.pitch - goal.pitch).abs() * 10.0;
                if err < 0.08 {
                    self.camera_goal = None;
                }
            }

            if running {
                let dt = dt_sim.clamp(1e-5, 0.02);
                let _ = self.simulator.step(dt * 0.5);
                let _ = self.simulator.step(dt * 0.5);
                self.mesh_dirty = true;
            }

            if self.mesh_dirty {
                self.renderer.upload_scene(
                    &self.device,
                    &self.circuit,
                    Some(self.simulator.last_frame()),
                    self.selected_id.as_deref(),
                    &self.render_settings,
                );
                self.mesh_dirty = false;
            }

            if let Ok(output) = self.surface.get_current_texture() {
                let view = output
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                self.renderer.render_to_view(
                    &self.device,
                    &self.queue,
                    &view,
                    &self.camera,
                    &self.render_settings,
                    anim_time_s,
                );
                output.present();
            }

            serde_json::to_string(self.simulator.last_frame()).unwrap_or_else(|_| "{}".into())
        }

        pub fn run_ac_sweep_json(&self) -> String {
            let pts = run_ac_sweep(&self.circuit, &self.sim_config);
            serde_json::to_string(&pts).unwrap_or_else(|_| "[]".into())
        }

        pub fn orbit(&mut self, dx: f32, dy: f32) {
            self.camera_goal = None;
            self.camera.orbit(dx, dy);
        }

        pub fn pan(&mut self, dx: f32, dy: f32) {
            self.camera_goal = None;
            self.camera.pan(dx, dy);
        }

        pub fn zoom(&mut self, delta: f32) {
            self.camera_goal = None;
            self.camera.zoom(delta);
        }

        pub fn set_camera_preset(&mut self, name: &str) {
            self.camera_goal = Some(match name {
                "top" => OrbitCamera::preset_top(),
                "hero" => OrbitCamera::preset_low_hero(),
                _ => OrbitCamera::preset_iso(),
            });
        }

        /// Smoothly glides the 3D camera to frame the selected component in focus (or resets to hero board view).
        pub fn focus_component(&mut self, id: Option<String>) {
            self.selected_id = id.clone();
            self.mesh_dirty = true;
            if let Some(cid) = id {
                if let Some(comp) = self.circuit.component(&cid) {
                    let mut goal = self.camera;
                    goal.target = Vec3::new(comp.position_mm.x as f32, 2.2, comp.position_mm.y as f32);
                    goal.distance = 62.0;
                    goal.pitch = 0.62;
                    self.camera_goal = Some(goal);
                }
            } else {
                self.camera_goal = Some(OrbitCamera::preset_iso());
            }
        }

        pub fn pick_component(&mut self, uv_x: f32, uv_y: f32) -> Option<String> {
            let hit = self.renderer.pick_component(&self.camera, uv_x, uv_y);
            if hit.is_some() {
                self.focus_component(hit.clone());
            }
            hit
        }

        pub fn select_component(&mut self, id: Option<String>) {
            self.focus_component(id);
        }

        /// Projects the currently selected component's 3D anchor into normalized viewport UV `[u, v]` for SVG leader lines.
        pub fn selected_anchor_uv_json(&self) -> String {
            let Some(sel_id) = self.selected_id.as_deref() else {
                return "null".into();
            };
            let Some(comp) = self.circuit.component(sel_id) else {
                return "null".into();
            };
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let world = Vec3::new(comp.position_mm.x as f32, 3.6, comp.position_mm.y as f32);
            if let Some((u, v)) = self.camera.project_to_uv(world, aspect) {
                serde_json::json!({ "id": sel_id, "u": u, "v": v }).to_string()
            } else {
                "null".into()
            }
        }

        pub fn selected_component(&self) -> Option<String> {
            self.selected_id.clone()
        }

        pub fn project_labels_json(&self) -> String {
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let lf = self.simulator.last_frame();
            let labels: Vec<ProjectedLabel> = self
                .circuit
                .components
                .iter()
                .filter_map(|comp| {
                    let world = Vec3::new(comp.position_mm.x as f32, 6.4, comp.position_mm.y as f32);
                    let (u, v) = self.camera.project_to_uv(world, aspect)?;
                    if !(0.02..=0.98).contains(&u) || !(0.02..=0.98).contains(&v) {
                        return None;
                    }
                    let st = lf.component_states.get(&comp.id);
                    Some(ProjectedLabel {
                        id: comp.id.clone(),
                        label: comp.label.clone(),
                        u,
                        v,
                        temp_c: st.map(|s| s.temperature_c).unwrap_or(25.0),
                        selected: self.selected_id.as_deref() == Some(comp.id.as_str()),
                        warning: st.map(|s| s.thermal_warning).unwrap_or(false),
                    })
                })
                .collect();
            serde_json::to_string(&labels).unwrap_or_else(|_| "[]".into())
        }

        fn set_circuit_internal(&mut self, circuit: Circuit) {
            self.selected_id = None;
            self.render_settings.highlighted_net = None;
            self.camera_goal = Some(OrbitCamera::preset_iso());
            self.circuit = circuit;
            self.simulator = LiveSimulator::new(self.circuit.clone(), self.sim_config.clone());
            let _ = self.simulator.solve_dc_operating_point();
            let _ = self.simulator.step(0.004);
            self.mesh_dirty = true;
        }
    }

    async fn try_init_backend(
        canvas: &HtmlCanvasElement,
        prefer_webgpu: bool,
    ) -> Result<(wgpu::Surface<'static>, wgpu::Adapter), String> {
        let backends = if prefer_webgpu {
            wgpu::Backends::BROWSER_WEBGPU
        } else {
            wgpu::Backends::GL
        };
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|e| format!("create_surface failed: {e}"))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| "no adapter found".to_string())?;
        Ok((surface, adapter))
    }
}

#[cfg(target_arch = "wasm32")]
pub use browser::OpenCircuitBrowserEngine;

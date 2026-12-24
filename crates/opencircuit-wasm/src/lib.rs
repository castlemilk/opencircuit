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
    use opencircuit_sim::{
        analyze_circuit_performance, generate_design_review_report, run_ac_sweep,
        run_declared_analyses, run_monte_carlo, run_parametric_sweep, run_sparameter_sweep,
        run_tdr_analysis, simulate_eye_diagram, solve_board_thermal_pdn_fem, LiveSimulator,
    };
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
        stage: Option<RenderStage>,
        show_current_flow: Option<bool>,
        current_flow_intensity: Option<f32>,
        flow_speed: Option<f32>,
        flow_density: Option<f32>,
        layer_explode: Option<f32>,
        show_top_copper: Option<bool>,
        show_inner1_copper: Option<bool>,
        show_inner2_copper: Option<bool>,
        show_bottom_copper: Option<bool>,
        show_components: Option<bool>,
        highlighted_net: Option<String>,
        show_ratsnest: Option<bool>,
        show_courtyards: Option<bool>,
        surface_heatmap_mode: Option<String>,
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
        part_number: Option<String>,
        dnp: Option<bool>,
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
        baseline_circuit: Circuit,
        simulator: LiveSimulator,
        sim_config: SimulationConfig,
        camera: OrbitCamera,
        camera_goal: Option<OrbitCamera>,
        render_settings: RenderSettings,
        design_rules: DesignRules,
        selected_id: Option<String>,
        mesh_dirty: bool,
        telemetry_dirty: bool,
        frame_dirty: bool,
        viewport_visible: bool,
        view_epoch: u32,
        profiler: PerfProfiler,
        undo_stack: Vec<Circuit>,
        redo_stack: Vec<Circuit>,
        custom_specs: Vec<ComponentSpec>,
        system_mode: bool,
        system_yaml_active: Option<String>,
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
            renderer.upload_scene_reuse(
                &device,
                &queue,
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
                baseline_circuit: circuit.clone(),
                circuit,
                simulator,
                sim_config,
                camera: OrbitCamera::preset_iso(),
                camera_goal: None,
                render_settings,
                design_rules: DesignRules::default(),
                selected_id: None,
                mesh_dirty: false,
                telemetry_dirty: false,
                frame_dirty: true,
                viewport_visible: true,
                view_epoch: 1,
                profiler: PerfProfiler::new(),
                undo_stack: Vec::new(),
                redo_stack: Vec::new(),
                custom_specs: Vec::new(),
                system_mode: false,
                system_yaml_active: None,
            })
        }

        pub fn backend_info(&self) -> String {
            self.backend_label.clone()
        }

        /// Monotonic counter incremented whenever camera, viewport dimensions, selection, or board geometry changes.
        /// Allows JS HUD overlays (3D labels, probe leader, zoom badge, measure overlay) to skip WASM calls when static.
        pub fn view_epoch(&self) -> u32 {
            self.view_epoch
        }

        /// Forces the next `step_and_render` call to present a fresh 3D frame (e.g. before PNG canvas readback).
        pub fn mark_frame_dirty(&mut self) {
            self.frame_dirty = true;
        }

        /// Toggles whether the 3D WebGPU/WebGL2 viewport is visible (false in 2D-only schematic mode).
        /// When hidden, `step_and_render` skips all 3D GPU passes while keeping MNA physics simulation live.
        pub fn set_viewport_visible(&mut self, visible: bool) {
            if self.viewport_visible == visible {
                return;
            }
            self.viewport_visible = visible;
            if visible {
                self.bump_view();
            }
        }

        fn bump_view(&mut self) {
            self.frame_dirty = true;
            self.view_epoch = self.view_epoch.wrapping_add(1);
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
            self.bump_view();
        }

        pub fn list_presets_json(&self) -> String {
            let list: Vec<PresetDto> = list_presets()
                .into_iter()
                .filter_map(|p| {
                    let c = load_preset_unrouted(p.id)?;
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

        /// Creates a clean blank PCB, Breadboard, Perfboard, or Flex FPC workspace
        /// seeded with a 5V rail supply (V1 on VCC_5V / GND) ready for interactive wiring.
        pub fn new_blank_board_json(
            &mut self,
            name: &str,
            style_name: &str,
            width_mm: f64,
            height_mm: f64,
        ) -> String {
            let style = match style_name {
                "breadboard" => BoardStyle::Breadboard,
                "perfboard" => BoardStyle::Perfboard,
                "flex_fpc" => BoardStyle::FlexFpc,
                _ => BoardStyle::Pcb,
            };
            let w = width_mm.clamp(50.0, 220.0);
            let h = height_mm.clamp(40.0, 160.0);
            let clean_name = if name.trim().is_empty() {
                match style {
                    BoardStyle::Breadboard => "Untitled Breadboard",
                    BoardStyle::Perfboard => "Untitled Perfboard",
                    BoardStyle::FlexFpc => "Untitled Flex FPC",
                    BoardStyle::Pcb => "Untitled Hardware Board",
                }
            } else {
                name.trim()
            };
            let slug: String = clean_name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect();
            let mut circuit = Circuit::new(
                if slug.is_empty() { "custom_board".into() } else { slug },
                clean_name.to_string(),
            );
            circuit.description =
                "Custom blank hardware canvas seeded with 5V supply rail (V1 · VCC_5V / GND).".into();
            circuit.board = BoardConfig {
                width_mm: w,
                height_mm: h,
                thickness_mm: if style == BoardStyle::FlexFpc { 0.35 } else { 1.6 },
                layer_count: if style == BoardStyle::Pcb { 4 } else { 2 },
                solder_mask: SolderMaskColor::MatteObsidian,
                style,
                ambient_temp_c: 25.0,
                silkscreen_title: clean_name.to_uppercase(),
                gnd_copper_pour: style == BoardStyle::Pcb,
                ..Default::default()
            };

            let mut v1_x: f64 = (-w * 0.36).max(-w * 0.5 + 10.0);
            let mut v1_y: f64 = 0.0;
            if matches!(style, BoardStyle::Breadboard | BoardStyle::Perfboard) {
                v1_x = (v1_x / 2.54).round() * 2.54;
                v1_y = (v1_y / 2.54).round() * 2.54;
            }
            let mut v1 = make_component("V1", ComponentKind::VoltageSource, Vec2::new(v1_x, v1_y));
            v1.label = "5V Bench Rail".into();
            v1.params.primary_value = 5.0;
            v1.pins[0].net_name = "VCC_5V".into();
            v1.pins[1].net_name = "GND".into();
            circuit.components.push(v1);

            let mut r1_x = v1_x + 17.78;
            let mut led_x = r1_x + 15.24;
            if matches!(style, BoardStyle::Breadboard | BoardStyle::Perfboard) {
                r1_x = (r1_x / 2.54).round() * 2.54;
                led_x = (led_x / 2.54).round() * 2.54;
            }
            let mut r1 = make_component("R1", ComponentKind::Resistor, Vec2::new(r1_x, v1_y));
            r1.label = "PWR Limit".into();
            r1.params.primary_value = 220.0;
            r1.pins[0].net_name = "VCC_5V".into();
            r1.pins[1].net_name = "PWR_LED_A".into();
            circuit.components.push(r1);

            let mut led1 = make_component("LED1", ComponentKind::Led, Vec2::new(led_x, v1_y));
            led1.label = "Power Pilot".into();
            led1.params.emission_color = ColorRgba { r: 0.12, g: 0.92, b: 0.48, a: 1.0 };
            led1.pins[0].net_name = "PWR_LED_A".into();
            led1.pins[1].net_name = "GND".into();
            circuit.components.push(led1);

            autoroute_board(&mut circuit);
            self.set_circuit_internal(circuit);
            self.get_circuit_json()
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
            if let Some(v) = patch.stage {
                self.render_settings.stage = v;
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
            if let Some(v) = patch.show_inner1_copper {
                self.render_settings.show_inner1_copper = v;
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.show_inner2_copper {
                self.render_settings.show_inner2_copper = v;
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
            if let Some(v) = patch.show_ratsnest {
                self.render_settings.show_ratsnest = v;
                self.mesh_dirty = true;
            }
            if let Some(v) = patch.show_courtyards {
                self.render_settings.show_courtyards = v;
                self.mesh_dirty = true;
            }
            if let Some(hm) = patch.surface_heatmap_mode {
                self.render_settings.surface_heatmap_mode = hm;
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
            self.frame_dirty = true;
            if patch.layer_explode.is_some() || self.mesh_dirty {
                self.view_epoch = self.view_epoch.wrapping_add(1);
            }
            Ok(())
        }

        pub fn set_solder_mask(&mut self, mask_name: &str) {
            self.push_undo_internal();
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

        pub fn set_gnd_copper_pour(&mut self, enabled: bool) -> String {
            self.push_undo_internal();
            self.circuit.board.gnd_copper_pour = enabled;
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Returns active physical noise / EMI / rail-ripple / brownout-sag configuration JSON.
        pub fn get_noise_config_json(&self) -> String {
            serde_json::to_string(self.simulator.noise_config()).unwrap_or_else(|_| "{}".into())
        }

        /// Live-updates physical thermal noise, radiated EMI/RFI, power-rail ripple & brownout sag.
        pub fn set_noise_config_json(&mut self, patch_json: &str) -> Result<String, JsValue> {
            #[derive(Deserialize, Default)]
            struct NoisePatch {
                thermal_noise_mv_rms: Option<f64>,
                emi_amplitude_v: Option<f64>,
                emi_freq_hz: Option<f64>,
                rail_ripple_vpp: Option<f64>,
                supply_sag_pct: Option<f64>,
                seed: Option<u64>,
            }
            let p: NoisePatch = serde_json::from_str(patch_json)
                .map_err(|e| JsValue::from_str(&format!("invalid noise config patch: {e}")))?;
            let mut cfg = self.simulator.noise_config().clone();
            if let Some(v) = p.thermal_noise_mv_rms {
                cfg.thermal_noise_mv_rms = v.clamp(0.0, 500.0);
            }
            if let Some(v) = p.emi_amplitude_v {
                cfg.emi_amplitude_v = v.clamp(0.0, 8.0);
            }
            if let Some(v) = p.emi_freq_hz {
                cfg.emi_freq_hz = v.clamp(1.0, 20_000.0);
            }
            if let Some(v) = p.rail_ripple_vpp {
                cfg.rail_ripple_vpp = v.clamp(0.0, 6.0);
            }
            if let Some(v) = p.supply_sag_pct {
                cfg.supply_sag_pct = v.clamp(0.0, 60.0);
            }
            if let Some(v) = p.seed {
                cfg.seed = v;
            }
            self.sim_config.noise = cfg.clone();
            self.simulator.set_noise_config(cfg);
            Ok(self.get_noise_config_json())
        }

        /// Fires a real IEC 61000-4-2 damped oscillatory ESD / EFT spike onto `target_net`
        /// (or auto-selects the primary signal net if empty).
        pub fn inject_esd_pulse_json(
            &mut self,
            target_net: &str,
            amplitude_v: f64,
            duration_ms: f64,
        ) -> String {
            let net_opt = if target_net.trim().is_empty() {
                None
            } else {
                Some(target_net.trim())
            };
            let hit = self
                .simulator
                .inject_esd_pulse(net_opt, amplitude_v, duration_ms);
            serde_json::json!({
                "net": hit,
                "amplitude_v": amplitude_v,
                "duration_ms": duration_ms,
            })
            .to_string()
        }

        /// Switches physical hardware platform (pcb | breadboard | perfboard | flex_fpc).
        pub fn set_board_style_json(&mut self, style_name: &str) -> String {
            self.push_undo_internal();
            let style = match style_name {
                "breadboard" => BoardStyle::Breadboard,
                "perfboard" => BoardStyle::Perfboard,
                "flex_fpc" => BoardStyle::FlexFpc,
                _ => BoardStyle::Pcb,
            };
            let wired = |s| matches!(s, BoardStyle::Breadboard | BoardStyle::Perfboard);
            let reroute = style != self.circuit.board.style && (wired(style) || wired(self.circuit.board.style));
            self.circuit.board.style = style;
            if reroute {
                // Jumper wires may cross and tracks may not, so neither can stand in for the other.
                autoroute_board(&mut self.circuit);
                self.simulator.update_circuit(self.circuit.clone());
            }
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Snaps all components to a standard prototyping pitch (e.g. 2.54mm for Breadboard/Perfboard) and re-routes.
        pub fn snap_to_grid_json(&mut self, pitch_mm: f64) -> String {
            self.push_undo_internal();
            snap_components_to_pitch(&mut self.circuit, pitch_mm);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Ultra-fast live switch toggle without re-routing copper, settling MNA & CMOS logic immediately.
        pub fn toggle_switch_json(&mut self, comp_id: &str) -> Result<String, JsValue> {
            let comp = self
                .circuit
                .component_mut(comp_id)
                .ok_or_else(|| JsValue::from_str(&format!("switch '{comp_id}' not found")))?;
            comp.params.state_active = !comp.params.state_active;
            let active = comp.params.state_active;
            self.simulator.update_circuit(self.circuit.clone());
            let frame = self.simulator.solve_dc_operating_point();
            self.mesh_dirty = true;
            Ok(serde_json::json!({
                "id": comp_id,
                "state_active": active,
                "circuit": &self.circuit,
                "frame": frame,
            })
            .to_string())
        }

        /// Resizes the board dimensions and layer stackup live, clamping components inside board edges.
        pub fn set_board_dimensions_json(
            &mut self,
            width_mm: f64,
            height_mm: f64,
            layer_count: u32,
        ) -> String {
            self.push_undo_internal();
            self.circuit.board.width_mm = width_mm.clamp(50.0, 220.0);
            self.circuit.board.height_mm = height_mm.clamp(40.0, 160.0);
            self.circuit.board.layer_count = match layer_count {
                2 | 4 | 6 => layer_count,
                _ => 4,
            };
            let max_x = (self.circuit.board.width_mm * 0.5 - 5.0).max(5.0);
            let max_y = (self.circuit.board.height_mm * 0.5 - 5.0).max(5.0);
            for c in &mut self.circuit.components {
                c.position_mm.x = c.position_mm.x.clamp(-max_x, max_x);
                c.position_mm.y = c.position_mm.y.clamp(-max_y, max_y);
            }
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Duplicates an existing component OR spatial noise emitter (Cmd+D) with auto-incremented designator & offset placement.
        pub fn duplicate_component_json(&mut self, comp_id: &str) -> Result<String, JsValue> {
            if let Some(orig_p) = self
                .circuit
                .spatial_noise_probes
                .iter()
                .find(|p| p.id == comp_id)
                .cloned()
            {
                self.push_undo_internal();
                let prefix = orig_p.kind.designator_prefix();
                let mut idx = 1usize;
                while self
                    .circuit
                    .spatial_noise_probes
                    .iter()
                    .any(|p| p.id == format!("{prefix}{idx}"))
                {
                    idx += 1;
                }
                let new_id = format!("{prefix}{idx}");
                let max_x = (self.circuit.board.width_mm * 0.5 - 4.0).max(5.0);
                let max_y = (self.circuit.board.height_mm * 0.5 - 4.0).max(5.0);
                let mut dup = orig_p;
                dup.id = new_id.clone();
                dup.position_mm.x = (dup.position_mm.x + 8.0).clamp(-max_x, max_x);
                dup.position_mm.y = (dup.position_mm.y + 6.0).clamp(-max_y, max_y);
                dup.label = format!("{} ({:.0}, {:.0})mm", dup.kind.display_name(), dup.position_mm.x, dup.position_mm.y);
                self.circuit.spatial_noise_probes.push(dup);
                self.simulator.update_circuit(self.circuit.clone());
                self.selected_id = Some(new_id.clone());
                self.mesh_dirty = true;
                return Ok(serde_json::json!({
                    "new_id": new_id,
                    "circuit": &self.circuit,
                })
                .to_string());
            }
            let orig = self
                .circuit
                .component(comp_id)
                .cloned()
                .ok_or_else(|| JsValue::from_str(&format!("component '{comp_id}' not found")))?;
            self.push_undo_internal();
            let prefix = orig.kind.designator_prefix();
            let mut idx = 1usize;
            while self.circuit.component(&format!("{prefix}{idx}")).is_some() {
                idx += 1;
            }
            let new_id = format!("{prefix}{idx}");
            let mut dup = orig;
            dup.id = new_id.clone();
            let pitch = self.circuit.board.style.grid_pitch_mm();
            let step = if pitch > 1.0 { pitch * 3.0 } else { 6.0 };
            let max_x = (self.circuit.board.width_mm * 0.5 - 5.0).max(5.0);
            let max_y = (self.circuit.board.height_mm * 0.5 - 5.0).max(5.0);
            dup.position_mm.x = (dup.position_mm.x + step).clamp(-max_x, max_x);
            dup.position_mm.y = (dup.position_mm.y + step).clamp(-max_y, max_y);
            for pin in &mut dup.pins {
                if !pin.net_name.eq_ignore_ascii_case("GND")
                    && !pin.net_name.to_ascii_uppercase().starts_with("VCC")
                    && !pin.net_name.to_ascii_uppercase().starts_with("VDD")
                {
                    pin.net_name = format!("NC_{new_id}_{}", pin.name);
                }
            }
            self.circuit.components.push(dup);
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.selected_id = Some(new_id.clone());
            self.mesh_dirty = true;
            Ok(serde_json::json!({
                "new_id": new_id,
                "circuit": &self.circuit,
            })
            .to_string())
        }

        pub fn push_undo_checkpoint(&mut self) {
            self.push_undo_internal();
        }

        pub fn history_state_json(&self) -> String {
            serde_json::json!({
                "can_undo": !self.undo_stack.is_empty(),
                "can_redo": !self.redo_stack.is_empty(),
                "undo_count": self.undo_stack.len(),
                "redo_count": self.redo_stack.len(),
            })
            .to_string()
        }

        pub fn undo_json(&mut self) -> String {
            if let Some(prev) = self.undo_stack.pop() {
                self.redo_stack.push(self.circuit.clone());
                self.circuit = prev;
                self.simulator.update_circuit(self.circuit.clone());
                self.mesh_dirty = true;
            }
            self.get_circuit_json()
        }

        pub fn redo_json(&mut self) -> String {
            if let Some(next) = self.redo_stack.pop() {
                self.undo_stack.push(self.circuit.clone());
                self.circuit = next;
                self.simulator.update_circuit(self.circuit.clone());
                self.mesh_dirty = true;
            }
            self.get_circuit_json()
        }

        pub fn update_component_json(&mut self, id: &str, patch_json: &str) -> Result<String, JsValue> {
            self.push_undo_internal();
            let patch: ComponentPatch = serde_json::from_str(patch_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let comp = self
                .circuit
                .component_mut(id)
                .ok_or_else(|| JsValue::from_str(&format!("component '{id}' not found")))?;
            let before = comp.clone();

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
            if let Some(pn) = patch.part_number {
                let trimmed = pn.trim();
                if !trimmed.is_empty() {
                    comp.part_number = trimmed.to_string();
                }
            }
            if let Some(is_dnp) = patch.dnp {
                if is_dnp {
                    comp.metadata.insert("dnp".into(), "true".into());
                } else {
                    comp.metadata.remove("dnp");
                }
            }

            if comp.routes_like(&before) {
                self.circuit.revision += 1;
            } else {
                autoroute_board(&mut self.circuit);
            }
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        pub fn optimize_placement_json(&mut self, strategy_name: &str) -> String {
            self.push_undo_internal();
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
            self.push_undo_internal();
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
            let report =
                run_drc_erc_with_rules(&self.circuit, Some(self.simulator.last_frame()), &self.design_rules);
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        pub fn get_design_rules_json(&self) -> String {
            serde_json::to_string(&self.design_rules).unwrap_or_else(|_| "{}".into())
        }

        pub fn set_design_rules_json(&mut self, rules_json: &str) -> Result<String, JsValue> {
            let rules: DesignRules = serde_json::from_str(rules_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            self.design_rules = rules;
            Ok(self.run_drc_erc_json())
        }

        /// Routes an edge-coupled differential pair (`net_p` / `net_n`) targeting `target_zdiff_ohms`.
        pub fn route_diff_pair_json(
            &mut self,
            net_p: &str,
            net_n: &str,
            target_zdiff_ohms: f64,
        ) -> Result<String, JsValue> {
            self.push_undo_internal();
            let rep = route_differential_pair(&mut self.circuit, net_p, net_n, target_zdiff_ohms)
                .map_err(|e| JsValue::from_str(&e))?;
            self.mesh_dirty = true;
            serde_json::to_string(&rep).map_err(|e| JsValue::from_str(&e.to_string()))
        }

        /// Inserts 45° serpentine length-matching meander trombones on `net_name` to hit `target_mm`.
        pub fn tune_net_length_json(
            &mut self,
            net_name: &str,
            target_mm: f64,
        ) -> Result<String, JsValue> {
            self.push_undo_internal();
            let rep = apply_length_tuning_trombone(&mut self.circuit, net_name, target_mm)
                .map_err(|e| JsValue::from_str(&e))?;
            self.mesh_dirty = true;
            serde_json::to_string(&rep).map_err(|e| JsValue::from_str(&e.to_string()))
        }

        /// Runs obstacle-aware push-and-shove clearance detours across traces using active clearance rule.
        pub fn shove_clear_traces_json(&mut self) -> String {
            self.push_undo_internal();
            let rep = shove_clear_trace_obstacles(&mut self.circuit, self.design_rules.min_clearance_mm);
            self.mesh_dirty = true;
            serde_json::to_string(&rep).unwrap_or_else(|_| "{}".into())
        }

        /// Lists built-in authentic vendor SPICE `.MODEL` cards for quick substitution.
        pub fn list_spice_presets_json(&self) -> String {
            let items: Vec<_> = builtin_spice_model_presets()
                .into_iter()
                .map(|(name, desc, card)| serde_json::json!({ "name": name, "description": desc, "card": card }))
                .collect();
            serde_json::to_string(&items).unwrap_or_else(|_| "[]".into())
        }

        /// Parses and applies a SPICE `.MODEL` / `.SUBCKT` card onto a circuit device and refreshes simulation.
        pub fn apply_spice_model_json(
            &mut self,
            spice_src: &str,
            target_comp_id: Option<String>,
        ) -> Result<String, JsValue> {
            self.push_undo_internal();
            let (applied_id, parsed) = apply_spice_model_to_circuit(
                &mut self.circuit,
                spice_src,
                target_comp_id.as_deref(),
            )
            .map_err(|e| JsValue::from_str(&e))?;
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(serde_json::json!({
                "component_id": applied_id,
                "model": parsed,
            })
            .to_string())
        }

        /// Lists reusable hierarchical sub-circuit blocks (multi-sheet instancing).
        pub fn list_subcircuit_blocks_json(&self) -> String {
            let blocks = list_subcircuit_blocks();
            serde_json::to_string(&blocks).unwrap_or_else(|_| "[]".into())
        }

        /// Stamps a reusable hierarchical sub-circuit block onto the board with port net bindings.
        pub fn instantiate_block_json(
            &mut self,
            block_id: &str,
            bindings_json: &str,
        ) -> Result<String, JsValue> {
            let bindings: std::collections::BTreeMap<String, String> =
                serde_json::from_str(bindings_json).unwrap_or_default();
            self.push_undo_internal();
            let rep = instantiate_subcircuit_block(&mut self.circuit, block_id, &bindings)
                .map_err(|e| JsValue::from_str(&e))?;
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::to_string(&rep).map_err(|e| JsValue::from_str(&e.to_string()))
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

        /// Returns a ready-to-upload PKZIP fabrication archive bundling all 9 Gerber/Drill/CPL files.
        pub fn export_fab_zip_bytes(&self) -> Vec<u8> {
            build_fab_zip_bytes(&self.circuit)
        }

        /// Net-by-net check of the exported copper: shorts, open nets, unresolved pours and tight gaps.
        pub fn audit_copper_json(&self) -> String {
            serde_json::to_string(&audit_copper(&self.circuit)).unwrap_or_else(|_| "{}".into())
        }

        /// Exports the 3D PCB + component mechanical assembly as Wavefront `.obj` (millimeters).
        pub fn export_board_obj(&self) -> String {
            export_board_obj(&self.circuit)
        }

        /// Exports the 3D PCB + component mechanical assembly as ISO-10303-21 STEP AP214 `.step`.
        pub fn export_board_step_ap214(&self) -> String {
            export_board_step_ap214(&self.circuit)
        }

        /// Exports the unified IPC-2581 Rev B single-file fabrication & assembly XML.
        pub fn export_ipc2581_xml(&self) -> String {
            export_ipc2581_xml(&self.circuit)
        }

        /// Solves 2D steady-state board FEM thermal conduction and PDN power-plane IR-drop PDEs.
        pub fn solve_thermal_pdn_fem_json(&self) -> String {
            let fem = solve_board_thermal_pdn_fem(&self.circuit, self.simulator.last_frame());
            serde_json::to_string(&fem).unwrap_or_else(|_| "{}".into())
        }

        /// Runs a 1 MHz–5 GHz lossy microstrip 2-port S-parameter (S11/S21/VSWR) sweep on `net_name`.
        pub fn run_sparameter_sweep_json(&self, net_name: &str, z_ref_ohms: f64) -> String {
            let sp = run_sparameter_sweep(&self.circuit, net_name, z_ref_ohms);
            serde_json::to_string(&sp).unwrap_or_else(|_| "{}".into())
        }

        /// Runs a 50ps-edge Time-Domain Reflectometry (TDR) impedance profile Z(x) along `net_name`.
        pub fn run_tdr_analysis_json(&self, net_name: &str) -> String {
            let tdr = run_tdr_analysis(&self.circuit, net_name);
            serde_json::to_string(&tdr).unwrap_or_else(|_| "{}".into())
        }

        /// Simulates a PRBS-7 high-speed digital Eye Diagram with ISI, jitter, and compliance mask check.
        pub fn simulate_eye_diagram_json(&self, net_name: &str, bit_rate_gbps: f64) -> String {
            let eye = simulate_eye_diagram(&self.circuit, net_name, bit_rate_gbps);
            serde_json::to_string(&eye).unwrap_or_else(|_| "{}".into())
        }

        /// Configures the 3D mechanical enclosure shell and runs real-time ceiling & wall interference checks.
        pub fn set_enclosure_spec_json(&mut self, spec_json: &str) -> Result<String, JsValue> {
            let spec: EnclosureSpec = serde_json::from_str(spec_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            self.render_settings.enclosure = spec;
            self.mesh_dirty = true;
            Ok(self.get_enclosure_fit_json())
        }

        pub fn get_enclosure_fit_json(&self) -> String {
            let rep = check_enclosure_fit(&self.circuit, &self.render_settings.enclosure);
            serde_json::to_string(&rep).unwrap_or_else(|_| "{}".into())
        }

        /// Sets current circuit revision as the Hardware ECO baseline snapshot.
        pub fn set_eco_baseline(&mut self) {
            self.baseline_circuit = self.circuit.clone();
        }

        /// Reverts the active circuit cleanly back to the stored ECO baseline snapshot.
        pub fn revert_to_eco_baseline_json(&mut self) -> String {
            self.push_undo_internal();
            self.circuit = self.baseline_circuit.clone();
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Returns structural Hardware ECO Diff (components, nets, copper length, vias, BOM delta).
        pub fn get_eco_diff_json(&self) -> String {
            let diff = compute_circuit_eco_diff(&self.baseline_circuit, &self.circuit);
            serde_json::to_string(&diff).unwrap_or_else(|_| "{}".into())
        }

        /// Returns full Hardware ECO Diff with dual RFC-8785 hashes (`source_sha256`, `sim_semantic_sha256`),
        /// impact classification, DRC delta, and PR-ready Markdown report vs the stored baseline.
        pub fn get_full_eco_diff_json(&self) -> String {
            let full = compute_full_eco_diff(&self.baseline_circuit, &self.circuit);
            let md = format_eco_diff_markdown(&full);
            let mut val = serde_json::to_value(&full).unwrap_or_else(|_| serde_json::json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("markdown".into(), serde_json::json!(md));
            }
            val.to_string()
        }

        /// Compares the active board against any baseline target:
        /// `target_kind`: `"baseline"` | `"preset"` | `"source"` (YAML, KiCad `.kicad_sch`/`.kicad_pcb`, or SPICE `.SUBCKT`).
        pub fn diff_current_against_json(
            &self,
            target_kind: &str,
            target_value: &str,
        ) -> Result<String, JsValue> {
            let base = match target_kind.trim().to_ascii_lowercase().as_str() {
                "" | "baseline" => self.baseline_circuit.clone(),
                "preset" => load_preset(target_value.trim())
                    .ok_or_else(|| JsValue::from_str(&format!("Unknown preset '{target_value}'")))?,
                "source" => {
                    let src = target_value.trim();
                    if src.is_empty() {
                        return Err(JsValue::from_str("Comparison source is empty"));
                    }
                    if src.starts_with("(kicad_sch") {
                        import_kicad_sch(src).map_err(|e| JsValue::from_str(&e))?
                    } else if src.starts_with("(kicad_pcb") {
                        import_kicad_pcb(src).map_err(|e| JsValue::from_str(&e))?
                    } else if src.contains("|RECORD=") {
                        import_altium_ascii(src).map_err(|e| JsValue::from_str(&e))?
                    } else if src.to_ascii_uppercase().contains(".SUBCKT") {
                        import_spice_subckt_to_circuit(src)
                            .map(|p| p.circuit)
                            .map_err(|e| JsValue::from_str(&e))?
                    } else {
                        compile_yaml(src)
                            .map(|(c, _)| c)
                            .map_err(|e| JsValue::from_str(&e.to_string()))?
                    }
                }
                other => {
                    return Err(JsValue::from_str(&format!(
                        "Unsupported diff target kind '{other}' (expected baseline, preset, or source)"
                    )))
                }
            };
            let full = compute_full_eco_diff(&base, &self.circuit);
            let md = format_eco_diff_markdown(&full);
            let mut val = serde_json::to_value(&full).unwrap_or_else(|_| serde_json::json!({}));
            if let Some(obj) = val.as_object_mut() {
                obj.insert("markdown".into(), serde_json::json!(md));
            }
            Ok(val.to_string())
        }

        /// Imports an Altium Designer ASCII `.PcbDoc`/`.SchDoc` pipe-delimited file.
        pub fn import_altium_ascii_str(&mut self, src: &str) -> Result<String, JsValue> {
            let circuit = import_altium_ascii(src).map_err(|e| JsValue::from_str(&e))?;
            self.set_circuit_internal(circuit);
            Ok(self.get_circuit_json())
        }

        pub fn sample_altium_ascii_str(&self) -> String {
            sample_altium_ascii().to_string()
        }

        /// Imports a KiCad 6/7/8 `.kicad_pcb` S-expression board file directly into the studio.
        pub fn import_kicad_pcb_str(&mut self, kicad_src: &str) -> Result<String, JsValue> {
            let circuit = import_kicad_pcb(kicad_src)
                .map_err(|e| JsValue::from_str(&e))?;
            self.set_circuit_internal(circuit);
            Ok(self.get_circuit_json())
        }

        /// Returns a built-in KiCad 8 `.kicad_pcb` board string for instant import testing.
        pub fn sample_kicad_pcb_str(&self) -> String {
            sample_kicad_pcb().to_string()
        }

        /// Finds the nearest component pin pad within `max_dist_mm` of `(x_mm, y_mm)` on the board.
        pub fn nearest_pin_at_board_mm_json(&self, x_mm: f64, y_mm: f64, max_dist_mm: f64) -> String {
            let target = Vec2::new(x_mm, y_mm);
            let mut best: Option<(f64, &Component, &Pin, Vec2)> = None;
            for comp in &self.circuit.components {
                for pin in &comp.pins {
                    let wp = pin
                        .local_position_mm
                        .rotate_deg(comp.rotation_deg)
                        .add(comp.position_mm);
                    let d = wp.dist(target);
                    if d <= max_dist_mm && best.as_ref().map(|b| d < b.0).unwrap_or(true) {
                        best = Some((d, comp, pin, wp));
                    }
                }
            }
            if let Some((_, comp, pin, wp)) = best {
                serde_json::json!({
                    "comp_id": comp.id,
                    "pin_name": pin.name,
                    "net_name": pin.net_name,
                    "x": wp.x,
                    "y": wp.y,
                })
                .to_string()
            } else {
                "null".into()
            }
        }

        /// Commits a manually routed 45° copper trace + optional mid-route vias onto the PCB.
        pub fn add_manual_trace_json(
            &mut self,
            net_name: &str,
            segments_json: &str,
            vias_json: &str,
        ) -> Result<String, JsValue> {
            #[derive(Deserialize)]
            struct ManualSeg {
                layer: String,
                width_mm: f64,
                points: Vec<[f64; 2]>,
            }
            #[derive(Deserialize)]
            struct ManualVia {
                x: f64,
                y: f64,
            }
            let segs: Vec<ManualSeg> = serde_json::from_str(segments_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            let vias: Vec<ManualVia> = serde_json::from_str(vias_json)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            if segs.is_empty() {
                return Ok(self.get_circuit_json());
            }
            self.push_undo_internal();
            for s in segs {
                if s.points.len() < 2 {
                    continue;
                }
                let layer = if s.layer == "bottom" {
                    CopperLayer::Bottom
                } else {
                    CopperLayer::Top
                };
                self.circuit.traces.push(TraceSegment {
                    net_name: net_name.to_string(),
                    layer,
                    width_mm: s.width_mm.clamp(0.25, 2.0),
                    points_mm: s.points.into_iter().map(|p| Vec2::new(p[0], p[1])).collect(),
                });
            }
            for v in vias {
                self.circuit.vias.push(Via {
                    net_name: net_name.to_string(),
                    position_mm: Vec2::new(v.x, v.y),
                    outer_diameter_mm: 0.9,
                    drill_diameter_mm: 0.35,
                });
            }
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Connects two schematic/PCB pins onto a shared net and autoroutes the updated copper.
        pub fn connect_pins_json(
            &mut self,
            comp_a: &str,
            pin_a: &str,
            comp_b: &str,
            pin_b: &str,
        ) -> Result<String, JsValue> {
            if comp_a == comp_b && pin_a == pin_b {
                return Ok(self.get_circuit_json());
            }
            let net_a = self
                .circuit
                .component(comp_a)
                .and_then(|c| c.pins.iter().find(|p| p.name == pin_a))
                .map(|p| p.net_name.clone())
                .ok_or_else(|| JsValue::from_str("pin A not found"))?;
            let net_b = self
                .circuit
                .component(comp_b)
                .and_then(|c| c.pins.iter().find(|p| p.name == pin_b))
                .map(|p| p.net_name.clone())
                .ok_or_else(|| JsValue::from_str("pin B not found"))?;

            let target_net = if !net_a.is_empty() && !net_a.starts_with("NC_") {
                net_a
            } else if !net_b.is_empty() && !net_b.starts_with("NC_") {
                net_b
            } else {
                format!("NET_{}", self.circuit.nets.len() + 1)
            };

            self.push_undo_internal();
            if let Some(c) = self.circuit.component_mut(comp_a) {
                if let Some(p) = c.pins.iter_mut().find(|p| p.name == pin_a) {
                    p.net_name = target_net.clone();
                }
            }
            if let Some(c) = self.circuit.component_mut(comp_b) {
                if let Some(p) = c.pins.iter_mut().find(|p| p.name == pin_b) {
                    p.net_name = target_net;
                }
            }
            self.circuit.rebuild_nets_from_pins();
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Connects two pins onto an optional custom net name and optionally commits explicit
        /// user-placed bend waypoints onto the chosen copper layer, locking that net's copper.
        pub fn connect_pins_routed_json(
            &mut self,
            comp_a: &str,
            pin_a: &str,
            comp_b: &str,
            pin_b: &str,
            custom_net: &str,
            waypoints_json: &str,
            layer_str: &str,
        ) -> Result<String, JsValue> {
            if comp_a == comp_b && pin_a == pin_b {
                return Ok(self.get_circuit_json());
            }
            let (net_a, pos_a) = self
                .circuit
                .component(comp_a)
                .and_then(|c| {
                    let p = c.pins.iter().find(|p| p.name == pin_a)?;
                    let wp = c.pin_world_position(pin_a)?;
                    Some((p.net_name.clone(), wp))
                })
                .ok_or_else(|| JsValue::from_str("pin A not found"))?;
            let (net_b, pos_b) = self
                .circuit
                .component(comp_b)
                .and_then(|c| {
                    let p = c.pins.iter().find(|p| p.name == pin_b)?;
                    let wp = c.pin_world_position(pin_b)?;
                    Some((p.net_name.clone(), wp))
                })
                .ok_or_else(|| JsValue::from_str("pin B not found"))?;

            let trimmed_custom = custom_net.trim();
            let target_net = if !trimmed_custom.is_empty() {
                trimmed_custom.to_string()
            } else if !net_a.is_empty() && !net_a.starts_with("NC_") {
                net_a
            } else if !net_b.is_empty() && !net_b.starts_with("NC_") {
                net_b
            } else {
                format!("NET_{}", self.circuit.nets.len() + 1)
            };

            let bends: Vec<[f64; 2]> = if waypoints_json.trim().is_empty() {
                Vec::new()
            } else {
                serde_json::from_str(waypoints_json)
                    .map_err(|e| JsValue::from_str(&e.to_string()))?
            };

            self.push_undo_internal();
            if let Some(c) = self.circuit.component_mut(comp_a) {
                if let Some(p) = c.pins.iter_mut().find(|p| p.name == pin_a) {
                    p.net_name = target_net.clone();
                }
            }
            if let Some(c) = self.circuit.component_mut(comp_b) {
                if let Some(p) = c.pins.iter_mut().find(|p| p.name == pin_b) {
                    p.net_name = target_net.clone();
                }
            }
            self.circuit.rebuild_nets_from_pins();

            if !bends.is_empty() {
                let layer = match layer_str.trim().to_ascii_lowercase().as_str() {
                    "inner1" | "l2" => CopperLayer::Inner1,
                    "inner2" | "l3" => CopperLayer::Inner2,
                    "bottom" | "l4" => CopperLayer::Bottom,
                    _ => CopperLayer::Top,
                };
                let mut pts = Vec::with_capacity(bends.len() + 2);
                pts.push(pos_a);
                for b in bends {
                    pts.push(Vec2::new(b[0], b[1]));
                }
                pts.push(pos_b);
                self.circuit.traces.push(TraceSegment {
                    net_name: target_net.clone(),
                    layer,
                    width_mm: 0.42,
                    points_mm: pts,
                });
                if !self
                    .circuit
                    .routing
                    .locked_nets
                    .iter()
                    .any(|n| n.eq_ignore_ascii_case(&target_net))
                {
                    self.circuit.routing.locked_nets.push(target_net);
                }
            } else {
                autoroute_board(&mut self.circuit);
            }
            self.circuit.revision += 1;
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Edits or rips up an existing trace segment by index (layer move, vertex reshape, or delete).
        /// Editing geometry or layer locks the trace's net so autoroute preserves the hand-edited copper.
        pub fn edit_trace_json(
            &mut self,
            trace_index: usize,
            layer_str: &str,
            points_json: &str,
            delete_trace: bool,
        ) -> Result<String, JsValue> {
            if trace_index >= self.circuit.traces.len() {
                return Err(JsValue::from_str("trace index out of bounds"));
            }
            self.push_undo_internal();
            if delete_trace {
                self.circuit.traces.remove(trace_index);
                self.circuit.revision += 1;
                self.mesh_dirty = true;
                return Ok(self.get_circuit_json());
            }
            let net_name = self.circuit.traces[trace_index].net_name.clone();
            if !layer_str.trim().is_empty() {
                self.circuit.traces[trace_index].layer =
                    match layer_str.trim().to_ascii_lowercase().as_str() {
                        "inner1" | "l2" => CopperLayer::Inner1,
                        "inner2" | "l3" => CopperLayer::Inner2,
                        "bottom" | "l4" => CopperLayer::Bottom,
                        _ => CopperLayer::Top,
                    };
            }
            if !points_json.trim().is_empty() {
                let pts: Vec<[f64; 2]> = serde_json::from_str(points_json)
                    .map_err(|e| JsValue::from_str(&e.to_string()))?;
                if pts.len() >= 2 {
                    self.circuit.traces[trace_index].points_mm =
                        pts.into_iter().map(|p| Vec2::new(p[0], p[1])).collect();
                }
            }
            if !self
                .circuit
                .routing
                .locked_nets
                .iter()
                .any(|n| n.eq_ignore_ascii_case(&net_name))
            {
                self.circuit.routing.locked_nets.push(net_name);
            }
            self.circuit.revision += 1;
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Returns multi-layer PCB stackup & per-net IPC-2221 ampacity / microstrip Z0 / IR drop analysis.
        pub fn get_stackup_analysis_json(&self) -> String {
            let report = analyze_stackup_and_nets(&self.circuit, Some(self.simulator.last_frame()));
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        /// Nudges a selected component OR spatial noise emitter by `(dx_mm, dy_mm)` snapped to the board's grid pitch.
        pub fn nudge_component_json(
            &mut self,
            id: &str,
            dx_mm: f64,
            dy_mm: f64,
        ) -> Result<String, JsValue> {
            let hw = (self.circuit.board.width_mm * 0.5 - 4.0).max(5.0);
            let hh = (self.circuit.board.height_mm * 0.5 - 4.0).max(5.0);
            let pitch = self.circuit.board.style.grid_pitch_mm();
            if self.circuit.spatial_noise_probes.iter().any(|p| p.id == id) {
                self.push_undo_internal();
                if let Some(p) = self.circuit.spatial_noise_probes.iter_mut().find(|p| p.id == id) {
                    let nx = (p.position_mm.x + dx_mm).clamp(-hw, hw);
                    let ny = (p.position_mm.y + dy_mm).clamp(-hh, hh);
                    p.position_mm.x = (nx / pitch).round() * pitch;
                    p.position_mm.y = (ny / pitch).round() * pitch;
                    p.label = format!("{} ({:.0}, {:.0})mm", p.kind.display_name(), p.position_mm.x, p.position_mm.y);
                }
                self.simulator.update_circuit(self.circuit.clone());
                self.mesh_dirty = true;
                return Ok(self.get_circuit_json());
            }
            if self.circuit.component(id).is_none() {
                return Err(JsValue::from_str(&format!("component '{id}' not found")));
            }
            self.push_undo_internal();
            if let Some(comp) = self.circuit.component_mut(id) {
                let nx = (comp.position_mm.x + dx_mm).clamp(-hw, hw);
                let ny = (comp.position_mm.y + dy_mm).clamp(-hh, hh);
                comp.position_mm.x = (nx / pitch).round() * pitch;
                comp.position_mm.y = (ny / pitch).round() * pitch;
            }
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(self.get_circuit_json())
        }

        /// Live-moves a component OR spatial noise emitter during interactive 3D/2D drag; set `autoroute_now=true` on release.
        pub fn move_component_live(
            &mut self,
            id: &str,
            x_mm: f64,
            y_mm: f64,
            autoroute_now: bool,
        ) -> Result<String, JsValue> {
            let hw = (self.circuit.board.width_mm * 0.5 - 3.0).max(5.0);
            let hh = (self.circuit.board.height_mm * 0.5 - 3.0).max(5.0);
            let pitch = self.circuit.board.style.grid_pitch_mm();
            let snapped_x = (x_mm.clamp(-hw, hw) / pitch).round() * pitch;
            let snapped_y = (y_mm.clamp(-hh, hh) / pitch).round() * pitch;
            if let Some(probe) = self.circuit.spatial_noise_probes.iter_mut().find(|p| p.id == id) {
                probe.position_mm.x = snapped_x;
                probe.position_mm.y = snapped_y;
                probe.label = format!("{} ({:.0}, {:.0})mm", probe.kind.display_name(), snapped_x, snapped_y);
                // Live-update simulator on every drag frame so trace noise responds smoothly as you move the emitter!
                self.simulator.update_circuit(self.circuit.clone());
                self.mesh_dirty = true;
                return Ok(self.get_circuit_json());
            }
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
            let explode_scale = if self.circuit.board.style == BoardStyle::Pcb { 11.2 } else { 5.04 };
            let plane_y = (self.circuit.board.surface_y_mm() as f32)
                + self.render_settings.layer_explode.clamp(0.0, 1.0) * explode_scale;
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

        /// Returns the full 100-component normalized OpenCircuit Hardware Vault + any registered custom YAML/JSON specs.
        pub fn list_component_catalog_json(&self) -> String {
            let mut list: Vec<CatalogPart> = self
                .custom_specs
                .iter()
                .map(ComponentSpec::to_catalog_part)
                .collect();
            let custom_ids: std::collections::HashSet<String> = list
                .iter()
                .map(|p| p.part_id.to_ascii_lowercase())
                .collect();
            for p in component_catalog() {
                if !custom_ids.contains(&p.part_id.to_ascii_lowercase()) {
                    list.push(p);
                }
            }
            serde_json::to_string(&list).unwrap_or_else(|_| "[]".into())
        }

        pub fn list_custom_spec_ids_json(&self) -> String {
            let ids: Vec<&str> = self.custom_specs.iter().map(|s| s.part_id.as_str()).collect();
            serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into())
        }

        /// Returns the full `ocspec/v1` specification (struct + YAML + JSON + 12-check validation report)
        /// for any built-in catalog component or custom registered spec.
        pub fn get_catalog_part_spec_json(&self, part_id: &str) -> Result<String, JsValue> {
            let (spec, is_custom) = if let Some(cs) = self
                .custom_specs
                .iter()
                .find(|s| s.part_id.eq_ignore_ascii_case(part_id) || s.mpn.eq_ignore_ascii_case(part_id))
            {
                (cs.clone(), true)
            } else {
                let part = find_catalog_part(part_id)
                    .ok_or_else(|| JsValue::from_str(&format!("catalog part '{part_id}' not found")))?;
                (ComponentSpec::from_catalog_part(&part), false)
            };
            let validation = validate_component_spec(&spec);
            let yaml = spec.to_yaml().unwrap_or_default();
            let json = spec.to_json_pretty().unwrap_or_default();
            Ok(serde_json::json!({
                "is_custom": is_custom,
                "spec": spec,
                "validation": validation,
                "yaml": yaml,
                "json": json,
            })
            .to_string())
        }

        /// Parses a YAML or JSON `ocspec/v1` component definition and strictly validates all properties.
        pub fn validate_component_spec_str(&self, spec_src: &str) -> String {
            match parse_component_spec(spec_src) {
                Ok(spec) => {
                    let validation = validate_component_spec(&spec);
                    let yaml = spec.to_yaml().unwrap_or_default();
                    let json = spec.to_json_pretty().unwrap_or_default();
                    serde_json::json!({
                        "ok": true,
                        "error": serde_json::Value::Null,
                        "spec": spec,
                        "validation": validation,
                        "yaml": yaml,
                        "json": json,
                    })
                    .to_string()
                }
                Err(err) => serde_json::json!({
                    "ok": false,
                    "error": err,
                    "spec": serde_json::Value::Null,
                    "validation": {
                        "valid": false,
                        "compliance_score_pct": 0,
                        "checks_passed": 0,
                        "checks_total": 12,
                        "issues": [{
                            "severity": "error",
                            "field": "syntax",
                            "message": err,
                            "remediation": "Fix YAML/JSON syntax or use Auto-Process Datasheet to generate a compliant ocspec/v1 spec."
                        }]
                    },
                    "yaml": "",
                    "json": "",
                })
                .to_string(),
            }
        }

        /// Auto-processes raw datasheet text (PDF copy-paste) or vendor JSON/YAML dataspecs into a
        /// normalized, validated OpenCircuit `ocspec/v1` specification with extraction provenance traces.
        pub fn auto_process_datasheet_json(&self, raw_input: &str) -> String {
            let res = auto_process_datasheet_to_spec(raw_input);
            serde_json::to_string(&res).unwrap_or_else(|_| "{}".into())
        }

        /// Returns 5 built-in real-world sample datasheets and vendor JSON dataspecs for quick testing.
        pub fn list_sample_datasheets_json(&self) -> String {
            serde_json::to_string(&sample_datasheet_presets()).unwrap_or_else(|_| "[]".into())
        }

        /// Strictly validates a YAML/JSON `ocspec/v1` component spec, registers it into the live Hardware Vault,
        /// and optionally places & renders its exact parametric 3D model directly onto the active board.
        pub fn register_component_spec_json(
            &mut self,
            spec_src: &str,
            place_on_board: bool,
            x_mm: f64,
            y_mm: f64,
        ) -> Result<String, JsValue> {
            let spec = parse_component_spec(spec_src).map_err(|e| JsValue::from_str(&e))?;
            let validation = validate_component_spec(&spec);
            if !validation.valid {
                let first_err = validation
                    .issues
                    .iter()
                    .find(|i| i.severity == SpecIssueSeverity::Error)
                    .map(|i| format!("{}: {}", i.field, i.message))
                    .unwrap_or_else(|| "spec failed validation".into());
                return Err(JsValue::from_str(&format!(
                    "Spec compliance failed ({}/{} checks): {first_err}",
                    validation.checks_passed, validation.checks_total
                )));
            }

            // Upsert into live custom spec registry
            self.custom_specs
                .retain(|s| !s.part_id.eq_ignore_ascii_case(&spec.part_id));
            self.custom_specs.insert(0, spec.clone());

            let placed_id = if place_on_board {
                Some(self.place_spec_internal(&spec, x_mm, y_mm))
            } else {
                None
            };

            Ok(serde_json::json!({
                "id": placed_id,
                "part_id": spec.part_id,
                "mpn": spec.mpn,
                "validation": validation,
                "catalog_part": spec.to_catalog_part(),
                "circuit": &self.circuit,
            })
            .to_string())
        }

        /// Returns a normalized OpenCircuit v1 `.oc.yaml` definition for a specific catalog part.
        pub fn get_catalog_part_yaml(&self, part_id: &str) -> Result<String, JsValue> {
            if let Some(cs) = self
                .custom_specs
                .iter()
                .find(|s| s.part_id.eq_ignore_ascii_case(part_id) || s.mpn.eq_ignore_ascii_case(part_id))
            {
                return cs.to_yaml().map_err(|e| JsValue::from_str(&e));
            }
            let part = find_catalog_part(part_id)
                .ok_or_else(|| JsValue::from_str(&format!("catalog part '{part_id}' not found")))?;
            Ok(part.to_opencircuit_yaml())
        }

        fn place_spec_internal(&mut self, spec: &ComponentSpec, x_mm: f64, y_mm: f64) -> String {
            self.push_undo_internal();

            let prefix = if spec.category == "MCUs & Wireless"
                || spec.category == "Power & PMIC"
                || spec.category == "Sensors & MEMS"
            {
                "U"
            } else {
                spec.simulation.kind.designator_prefix()
            };
            let mut idx = 1usize;
            while self.circuit.component(&format!("{prefix}{idx}")).is_some() {
                idx += 1;
            }
            let new_id = format!("{prefix}{idx}");

            let max_x = (self.circuit.board.width_mm * 0.5 - 9.0).max(6.0);
            let max_y = (self.circuit.board.height_mm * 0.5 - 9.0).max(6.0);
            let pitch = self.circuit.board.style.grid_pitch_mm();

            let mut pos = if x_mm.is_finite() && y_mm.is_finite() {
                Vec2::new(x_mm.clamp(-max_x, max_x), y_mm.clamp(-max_y, max_y))
            } else {
                let n = self.circuit.components.len();
                let mut best = Vec2::new(0.0, 0.0);
                for slot in 0..32 {
                    let k = n + slot;
                    let col = (k % 5) as f64 - 2.0;
                    let row = ((k / 5) % 4) as f64 - 1.5;
                    let cand = Vec2::new(
                        (col * 17.0).clamp(-max_x, max_x),
                        (row * 15.0).clamp(-max_y, max_y),
                    );
                    let clear = self
                        .circuit
                        .components
                        .iter()
                        .all(|c| c.position_mm.dist(cand) > 12.0);
                    if clear {
                        best = cand;
                        break;
                    }
                    best = cand;
                }
                best
            };
            pos.x = (pos.x / pitch).round() * pitch;
            pos.y = (pos.y / pitch).round() * pitch;

            let mut comp = spec.to_opencircuit_component(&new_id, pos);
            if matches!(
                comp.kind,
                ComponentKind::VoltageSource | ComponentKind::Clock | ComponentKind::CurrentSource
            ) {
                if let Some(pos_pin) = comp.pins.iter_mut().find(|p| p.name == "+") {
                    if pos_pin.net_name.is_empty() {
                        pos_pin.net_name = if comp.kind == ComponentKind::Clock {
                            format!("{new_id}_PWM")
                        } else {
                            format!("{new_id}_OUT")
                        };
                    }
                }
                if let Some(neg) = comp.pins.iter_mut().find(|p| p.name == "-") {
                    neg.net_name = "GND".into();
                }
            }

            self.circuit.components.push(comp);
            self.circuit.rebuild_nets_from_pins();
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            let _ = self.simulator.solve_dc_operating_point();
            self.selected_id = Some(new_id.clone());
            self.mesh_dirty = true;
            new_id
        }

        /// Normalizes and places a real-world component from the 100-part Hardware Vault (or custom specs) onto the board.
        /// Pass `x_mm` / `y_mm` as finite coordinates to drop at a specific point, or NaN for automatic clear placement.
        pub fn place_catalog_part_json(
            &mut self,
            part_id: &str,
            x_mm: f64,
            y_mm: f64,
        ) -> Result<String, JsValue> {
            let spec = if let Some(cs) = self
                .custom_specs
                .iter()
                .find(|s| s.part_id.eq_ignore_ascii_case(part_id) || s.mpn.eq_ignore_ascii_case(part_id))
            {
                cs.clone()
            } else {
                let part = find_catalog_part(part_id)
                    .ok_or_else(|| JsValue::from_str(&format!("catalog part '{part_id}' not found")))?;
                ComponentSpec::from_catalog_part(&part)
            };

            let new_id = self.place_spec_internal(&spec, x_mm, y_mm);
            Ok(serde_json::json!({
                "id": new_id,
                "part_id": spec.part_id,
                "mpn": spec.mpn,
                "circuit": &self.circuit,
            })
            .to_string())
        }

        /// Places a localized spatial noise / EMI / thermal / ground-bounce / ESD disturbance
        /// at arbitrary board coordinates `(x_mm, y_mm)` and immediately updates MNA & 3D beacons.
        pub fn add_spatial_noise_probe_json(
            &mut self,
            kind_str: &str,
            x_mm: f64,
            y_mm: f64,
            radius_mm: f64,
            amplitude_v: f64,
            frequency_hz: f64,
        ) -> String {
            self.push_undo_internal();
            let kind = match kind_str {
                "thermal_hotspot" => NoiseSourceKind::ThermalHotspot,
                "ground_bounce" => NoiseSourceKind::GroundBounce,
                "esd_zap" => NoiseSourceKind::EsdZap,
                _ => NoiseSourceKind::EmiRadiator,
            };
            let prefix = kind.designator_prefix();
            let mut idx = 1usize;
            while self
                .circuit
                .spatial_noise_probes
                .iter()
                .any(|p| p.id == format!("{prefix}{idx}"))
            {
                idx += 1;
            }
            let id = format!("{prefix}{idx}");
            let max_x = (self.circuit.board.width_mm * 0.5 - 3.0).max(4.0);
            let max_y = (self.circuit.board.height_mm * 0.5 - 3.0).max(4.0);
            let pitch = self.circuit.board.style.grid_pitch_mm();
            let (raw_x, raw_y) = if x_mm.is_finite() && y_mm.is_finite() {
                (x_mm, y_mm)
            } else {
                // Auto-place cleanly near the active circuit area when added from the Component Palette
                let n = self.circuit.spatial_noise_probes.len();
                let ang = (n as f64) * 1.45 + 0.55;
                (ang.cos() * 16.0, ang.sin() * 11.0)
            };
            let cx = (raw_x.clamp(-max_x, max_x) / pitch).round() * pitch;
            let cy = (raw_y.clamp(-max_y, max_y) / pitch).round() * pitch;
            let probe = SpatialNoiseSource {
                id: id.clone(),
                label: format!("{} ({:.0}, {:.0})mm", kind.display_name(), cx, cy),
                kind,
                position_mm: Vec2::new(cx, cy),
                radius_mm: radius_mm.clamp(4.0, 48.0),
                amplitude_v: amplitude_v.clamp(0.05, 12.0),
                frequency_hz: frequency_hz.clamp(1.0, 20_000.0),
                enabled: true,
            };
            self.circuit.spatial_noise_probes.push(probe.clone());
            self.selected_id = Some(id);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::json!({
                "probe": probe,
                "probes": &self.circuit.spatial_noise_probes,
                "circuit": &self.circuit,
            })
            .to_string()
        }

        /// Live-updates any property of a placed spatial noise component (`label`, `kind`, `x`, `y`, `radius_mm`, `amplitude_v`, `frequency_hz`, `enabled`).
        pub fn update_spatial_noise_probe_json(
            &mut self,
            id: &str,
            patch_json: &str,
        ) -> Result<String, JsValue> {
            #[derive(Deserialize, Default)]
            struct SpatialProbePatch {
                label: Option<String>,
                kind: Option<String>,
                x: Option<f64>,
                y: Option<f64>,
                radius_mm: Option<f64>,
                amplitude_v: Option<f64>,
                frequency_hz: Option<f64>,
                enabled: Option<bool>,
            }
            let p: SpatialProbePatch = serde_json::from_str(patch_json)
                .map_err(|e| JsValue::from_str(&format!("invalid noise probe patch: {e}")))?;
            let max_x = (self.circuit.board.width_mm * 0.5 - 3.0).max(4.0);
            let max_y = (self.circuit.board.height_mm * 0.5 - 3.0).max(4.0);
            let probe = self
                .circuit
                .spatial_noise_probes
                .iter_mut()
                .find(|sp| sp.id == id)
                .ok_or_else(|| JsValue::from_str(&format!("noise component '{id}' not found")))?;

            if let Some(lbl) = p.label {
                probe.label = lbl;
            }
            if let Some(k) = p.kind {
                probe.kind = match k.as_str() {
                    "thermal_hotspot" => NoiseSourceKind::ThermalHotspot,
                    "ground_bounce" => NoiseSourceKind::GroundBounce,
                    "esd_zap" => NoiseSourceKind::EsdZap,
                    _ => NoiseSourceKind::EmiRadiator,
                };
            }
            if let Some(x) = p.x {
                probe.position_mm.x = x.clamp(-max_x, max_x);
            }
            if let Some(y) = p.y {
                probe.position_mm.y = y.clamp(-max_y, max_y);
            }
            if let Some(r) = p.radius_mm {
                probe.radius_mm = r.clamp(4.0, 48.0);
            }
            if let Some(a) = p.amplitude_v {
                probe.amplitude_v = a.clamp(0.05, 12.0);
            }
            if let Some(f) = p.frequency_hz {
                probe.frequency_hz = f.clamp(0.5, 20_000.0);
            }
            if let Some(en) = p.enabled {
                probe.enabled = en;
            }
            let updated = probe.clone();
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(serde_json::json!({
                "probe": updated,
                "probes": &self.circuit.spatial_noise_probes,
                "circuit": &self.circuit,
            })
            .to_string())
        }

        /// Scatters `count` randomized spatial noise probes across random board locations
        /// (EMI near-field, thermal hotspot, ground bounce) so engineers can stress-test
        /// arbitrary regions of the PCB/breadboard in one click!
        pub fn scatter_random_noise_probes_json(
            &mut self,
            count: u32,
            seed: u32,
            amplitude_v: f64,
            radius_mm: f64,
        ) -> String {
            self.push_undo_internal();
            let n = count.clamp(1, 8) as usize;
            let mut rng: u64 = (seed as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA5A5_5A5A_F00D_1234;
            let mut next_f = || -> f64 {
                rng = rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = rng;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                ((z ^ (z >> 31)) >> 11) as f64 / ((1u64 << 53) as f64)
            };

            let max_x = (self.circuit.board.width_mm * 0.42).max(8.0);
            let max_y = (self.circuit.board.height_mm * 0.40).max(6.0);
            let kinds = [
                NoiseSourceKind::EmiRadiator,
                NoiseSourceKind::ThermalHotspot,
                NoiseSourceKind::GroundBounce,
                NoiseSourceKind::EsdZap,
            ];
            let freqs = [60.0, 120.0, 400.0, 4.0];

            for i in 0..n {
                let kind = kinds[(i + (seed as usize)) % kinds.len()];
                let prefix = kind.designator_prefix();
                let mut idx = 1usize;
                while self
                    .circuit
                    .spatial_noise_probes
                    .iter()
                    .any(|p| p.id == format!("{prefix}{idx}"))
                {
                    idx += 1;
                }
                // Mix random board spots with near-component spots so both traces and open board get tested
                let (cx, cy) = if !self.circuit.components.is_empty() && i % 2 == 0 {
                    let ci = ((next_f() * self.circuit.components.len() as f64) as usize)
                        .min(self.circuit.components.len() - 1);
                    let base = self.circuit.components[ci].position_mm;
                    let jx = (next_f() - 0.5) * 14.0;
                    let jy = (next_f() - 0.5) * 12.0;
                    ((base.x + jx).clamp(-max_x, max_x), (base.y + jy).clamp(-max_y, max_y))
                } else {
                    ((next_f() * 2.0 - 1.0) * max_x, (next_f() * 2.0 - 1.0) * max_y)
                };
                let r = (radius_mm * (0.82 + 0.36 * next_f())).clamp(6.0, 32.0);
                let amp = (amplitude_v * (0.75 + 0.50 * next_f())).clamp(0.2, 8.0);
                let freq = freqs[(i + (seed as usize)) % freqs.len()];
                self.circuit.spatial_noise_probes.push(SpatialNoiseSource {
                    id: format!("{prefix}{idx}"),
                    label: format!("{} ({:.0}, {:.0})mm", kind.display_name(), cx, cy),
                    kind,
                    position_mm: Vec2::new((cx * 2.0).round() * 0.5, (cy * 2.0).round() * 0.5),
                    radius_mm: (r * 2.0).round() * 0.5,
                    amplitude_v: (amp * 100.0).round() * 0.01,
                    frequency_hz: freq,
                    enabled: true,
                });
            }

            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::json!({
                "probes": &self.circuit.spatial_noise_probes,
                "circuit": &self.circuit,
            })
            .to_string()
        }

        pub fn remove_spatial_noise_probe_json(&mut self, id: &str) -> String {
            self.push_undo_internal();
            self.circuit.spatial_noise_probes.retain(|p| p.id != id);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::json!({
                "probes": &self.circuit.spatial_noise_probes,
                "circuit": &self.circuit,
            })
            .to_string()
        }

        pub fn clear_spatial_noise_probes_json(&mut self) -> String {
            if !self.circuit.spatial_noise_probes.is_empty() {
                self.push_undo_internal();
                self.circuit.spatial_noise_probes.clear();
                self.simulator.update_circuit(self.circuit.clone());
                self.mesh_dirty = true;
            }
            serde_json::json!({
                "probes": &self.circuit.spatial_noise_probes,
                "circuit": &self.circuit,
            })
            .to_string()
        }

        pub fn add_component(&mut self, kind_name: &str) -> Result<String, JsValue> {
            self.push_undo_internal();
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
            self.push_undo_internal();
            let prev_probes = self.circuit.spatial_noise_probes.len();
            self.circuit.spatial_noise_probes.retain(|p| p.id != id);
            if self.circuit.spatial_noise_probes.len() != prev_probes {
                if self.selected_id.as_deref() == Some(id) {
                    self.selected_id = None;
                }
                self.simulator.update_circuit(self.circuit.clone());
                self.mesh_dirty = true;
                return;
            }
            self.circuit.components.retain(|c| c.id != id);
            if self.selected_id.as_deref() == Some(id) {
                self.selected_id = None;
            }
            autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
        }

        /// Re-routes the board and returns a `RoutingReport`: links needed, and any left open with the reason.
        pub fn autoroute(&mut self) -> String {
            let report = autoroute_board(&mut self.circuit);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        /// Pin-to-pin links the netlist asks for that no copper makes, whoever drew the copper.
        pub fn open_connections_json(&self) -> String {
            serde_json::to_string(&open_connections(&self.circuit)).unwrap_or_else(|_| "[]".into())
        }

        pub fn reset_simulation(&mut self) {
            self.simulator.reset();
            let _ = self.simulator.solve_dc_operating_point();
            self.mesh_dirty = true;
        }

        pub fn step_once(&mut self, dt_s: f64) -> String {
            let frame = self.simulator.step(dt_s);
            self.telemetry_dirty = true;
            serde_json::to_string(&frame).unwrap_or_else(|_| "{}".into())
        }

        /// Returns rolling live performance telemetry (FPS, P50/P95/P99 ms, per-stage µs, geometry & anomalies).
        pub fn get_perf_telemetry_json(&self) -> String {
            serde_json::to_string(&self.profiler.snapshot()).unwrap_or_else(|_| "{}".into())
        }

        /// Returns exact WASM linear memory, GPU buffer capacities, and undo/scene footprint for browser leak auditing.
        pub fn get_browser_memory_stats_json(&self) -> String {
            let wasm_pages = core::arch::wasm32::memory_size(0);
            let wasm_linear_memory_bytes = wasm_pages * 65_536;
            let (verts, tris, vb_used, full_r, fast_p, gpu_allocs) = self.renderer.perf_stats();
            let (vb_cap, ib_cap, pick_boxes) = self.renderer.memory_caps();
            serde_json::json!({
                "wasm_pages": wasm_pages,
                "wasm_linear_memory_bytes": wasm_linear_memory_bytes,
                "vertex_count": verts,
                "triangle_count": tris,
                "vertex_buffer_used_bytes": vb_used,
                "vertex_buffer_cap_bytes": vb_cap,
                "index_buffer_cap_bytes": ib_cap,
                "pick_box_count": pick_boxes,
                "undo_stack_len": self.undo_stack.len(),
                "redo_stack_len": self.redo_stack.len(),
                "gpu_buffer_allocs": gpu_allocs,
                "full_mesh_rebuilds": full_r,
                "fast_telemetry_patches": fast_p,
            })
            .to_string()
        }

        /// Exports captured engine spans in Perfetto / Chrome Trace Event Format (`ui.perfetto.dev`).
        pub fn export_chrome_trace_json(&self) -> String {
            self.profiler.export_chrome_trace_json()
        }

        pub fn reset_perf_profiler(&mut self) {
            self.profiler.reset_counters();
        }

        /// Advances simulation (when `running` is true), glides camera toward focus target,
        /// updates dynamic GPU buffers via fast telemetry patching (or full rebuild on geometry edits),
        /// renders one 3D frame, records microsecond profiler spans, and returns live JSON telemetry.
        pub fn step_and_render(&mut self, dt_sim: f64, anim_time_s: f32, running: bool) -> String {
            let frame_start_us = self.profiler.now_us();
            let t_total = web_time::Instant::now();

            // Smooth exponential ease-out camera focus glide
            let mut camera_moved = false;
            if let Some(goal) = self.camera_goal {
                let k = 0.18f32;
                self.camera.target = self.camera.target.lerp(goal.target, k);
                self.camera.distance += (goal.distance - self.camera.distance) * k;
                self.camera.pitch += (goal.pitch - self.camera.pitch) * k;
                self.camera.yaw += (goal.yaw - self.camera.yaw) * k;
                camera_moved = true;
                self.bump_view();
                let err = self.camera.target.distance(goal.target)
                    + (self.camera.distance - goal.distance).abs() * 0.25
                    + (self.camera.pitch - goal.pitch).abs() * 10.0;
                if err < 0.08 {
                    self.camera_goal = None;
                }
            }

            let t_sim = web_time::Instant::now();
            if running {
                let dt = dt_sim.clamp(1e-5, 0.02);
                let _ = self.simulator.step(dt * 0.5);
                let _ = self.simulator.step(dt * 0.5);
                self.telemetry_dirty = true;
            }
            let sim_us = t_sim.elapsed().as_micros() as u32;

            // Fast-path when 3D canvas is hidden (2D-only schematic mode): keep MNA physics live, skip all 3D GPU passes.
            if !self.viewport_visible {
                let total_us = t_total.elapsed().as_micros() as u32;
                let lf = self.simulator.last_frame();
                self.profiler.record_frame(
                    frame_start_us,
                    sim_us,
                    0,
                    0,
                    total_us,
                    lf.solver_iterations,
                    lf.converged,
                    false,
                    false,
                );
                if !running {
                    return String::new();
                }
                return serde_json::to_string(lf).unwrap_or_else(|_| "{}".into());
            }

            let needs_gpu = running || self.frame_dirty || self.mesh_dirty || self.telemetry_dirty || camera_moved;

            let t_mesh = web_time::Instant::now();
            let mut full_rebuilt = false;
            let mut fast_patched = false;
            if self.system_mode {
                if self.mesh_dirty {
                    if let Some(yaml) = self.system_yaml_active.clone() {
                        let _ = self.rebuild_system_3d_scene_internal(&yaml, false);
                    }
                    self.mesh_dirty = false;
                    self.telemetry_dirty = false;
                    self.bump_view();
                    full_rebuilt = true;
                }
            } else if self.mesh_dirty {
                self.renderer.upload_scene_reuse(
                    &self.device,
                    &self.queue,
                    &self.circuit,
                    Some(self.simulator.last_frame()),
                    self.selected_id.as_deref(),
                    &self.render_settings,
                );
                self.mesh_dirty = false;
                self.telemetry_dirty = false;
                self.bump_view();
                full_rebuilt = true;
            } else if self.telemetry_dirty {
                if self.renderer.patch_telemetry(
                    &self.queue,
                    &self.circuit,
                    self.simulator.last_frame(),
                ) {
                    fast_patched = true;
                    self.telemetry_dirty = false;
                } else {
                    self.renderer.upload_scene_reuse(
                        &self.device,
                        &self.queue,
                        &self.circuit,
                        Some(self.simulator.last_frame()),
                        self.selected_id.as_deref(),
                        &self.render_settings,
                    );
                    full_rebuilt = true;
                    self.telemetry_dirty = false;
                }
            }
            let mesh_us = t_mesh.elapsed().as_micros() as u32;

            let t_gpu = web_time::Instant::now();
            if needs_gpu {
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
                    self.frame_dirty = false;
                }
            }
            let gpu_us = t_gpu.elapsed().as_micros() as u32;
            let total_us = t_total.elapsed().as_micros() as u32;

            let (verts, tris, vb_bytes, full_r, fast_p, gpu_allocs) = self.renderer.perf_stats();
            self.profiler.vertex_count = verts;
            self.profiler.triangle_count = tris;
            self.profiler.vertex_buffer_bytes = vb_bytes;
            self.profiler.full_mesh_rebuilds = full_r;
            self.profiler.fast_telemetry_patches = fast_p;
            self.profiler.gpu_buffer_allocs = gpu_allocs;

            let lf = self.simulator.last_frame();
            self.profiler.record_frame(
                frame_start_us,
                sim_us,
                mesh_us,
                gpu_us,
                total_us,
                lf.solver_iterations,
                lf.converged,
                fast_patched,
                full_rebuilt,
            );

            // When simulation is paused and no circuit/telemetry change occurred, return an empty string
            // to avoid allocating + parsing JSON across the WASM-JS boundary 60 times/sec.
            if !running && !full_rebuilt && !fast_patched {
                return String::new();
            }

            serde_json::to_string(lf).unwrap_or_else(|_| "{}".into())
        }

        pub fn run_ac_sweep_json(&self) -> String {
            let pts = run_ac_sweep(&self.circuit, &self.sim_config);
            serde_json::to_string(&pts).unwrap_or_else(|_| "[]".into())
        }

        pub fn orbit(&mut self, dx: f32, dy: f32) {
            self.camera_goal = None;
            self.camera.orbit(dx, dy);
            self.bump_view();
        }

        pub fn pan(&mut self, dx: f32, dy: f32) {
            self.camera_goal = None;
            self.camera.pan(dx, dy);
            self.bump_view();
        }

        /// 1:1 Ray-plane anchored board drag panning from normalized `(uv0)` to `(uv1)`.
        pub fn pan_drag(&mut self, uv0_x: f32, uv0_y: f32, uv1_x: f32, uv1_y: f32) {
            self.camera_goal = None;
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let plane_y = self.circuit.board.surface_y_mm() as f32;
            self.camera
                .pan_by_uv_drag(uv0_x, uv0_y, uv1_x, uv1_y, aspect, plane_y);
            self.bump_view();
        }

        pub fn get_camera_state_json(&self) -> String {
            serde_json::json!({
                "target": [self.camera.target.x, self.camera.target.y, self.camera.target.z],
                "yaw": self.camera.yaw,
                "pitch": self.camera.pitch,
                "distance": self.camera.distance,
            })
            .to_string()
        }

        fn fit_reference_distance(&self) -> f32 {
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            OrbitCamera::fit_board(
                self.circuit.board.width_mm as f32,
                self.circuit.board.height_mm as f32,
                aspect,
                self.circuit.board.surface_y_mm() as f32,
            )
            .distance
        }

        pub fn zoom(&mut self, delta: f32) -> u32 {
            self.camera_goal = None;
            self.camera.zoom(delta);
            self.bump_view();
            self.camera_zoom_pct()
        }

        /// Cursor-anchored exponential zoom (for macOS pinch-to-zoom, mouse wheel & touch pinch).
        pub fn zoom_at(&mut self, delta: f32, uv_x: f32, uv_y: f32) -> u32 {
            self.camera_goal = None;
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let explode_scale = if self.circuit.board.style == BoardStyle::Pcb { 11.2 } else { 5.04 };
            let plane_y = (self.circuit.board.surface_y_mm() as f32)
                + self.render_settings.layer_explode.clamp(0.0, 1.0) * explode_scale;
            self.camera.zoom_at_uv(delta, uv_x, uv_y, aspect, plane_y);
            self.bump_view();
            self.camera_zoom_pct()
        }

        /// Relative viewport zoom percentage where 100% equals the current board's fitted view.
        pub fn camera_zoom_pct(&self) -> u32 {
            let ref_d = self.fit_reference_distance();
            ((ref_d / self.camera.distance.max(1.0)) * 100.0)
                .round()
                .clamp(15.0, 2400.0) as u32
        }

        /// Smoothly fits the active board cleanly within the current canvas aspect ratio.
        pub fn fit_to_board(&mut self) -> u32 {
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let goal = OrbitCamera::fit_board(
                self.circuit.board.width_mm as f32,
                self.circuit.board.height_mm as f32,
                aspect,
                self.circuit.board.surface_y_mm() as f32,
            );
            self.camera_goal = Some(goal);
            self.bump_view();
            100
        }

        pub fn set_camera_preset(&mut self, name: &str) {
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let surf_y = self.circuit.board.surface_y_mm() as f32;
            self.camera_goal = Some(match name {
                "top" => {
                    let mut top = OrbitCamera::preset_top();
                    let fit = OrbitCamera::fit_board(
                        self.circuit.board.width_mm as f32,
                        self.circuit.board.height_mm as f32,
                        aspect,
                        surf_y,
                    );
                    top.distance = (fit.distance * 1.08).clamp(52.0, 300.0);
                    top
                }
                "hero" => OrbitCamera::preset_low_hero(),
                _ => OrbitCamera::fit_board(
                    self.circuit.board.width_mm as f32,
                    self.circuit.board.height_mm as f32,
                    aspect,
                    surf_y,
                ),
            });
            self.bump_view();
        }

        /// Smoothly glides the 3D camera to frame the selected component OR noise emitter in focus (or resets to hero board view).
        pub fn focus_component(&mut self, id: Option<String>) {
            self.selected_id = id.clone();
            self.mesh_dirty = true;
            self.bump_view();
            if let Some(cid) = id {
                let pos_opt = self
                    .circuit
                    .component(&cid)
                    .map(|c| c.position_mm)
                    .or_else(|| {
                        self.circuit
                            .spatial_noise_probes
                            .iter()
                            .find(|p| p.id == cid)
                            .map(|p| p.position_mm)
                    });
                if let Some(pos) = pos_opt {
                    let mut goal = self.camera;
                    let surf_y = self.circuit.board.surface_y_mm() as f32;
                    goal.target = Vec3::new(pos.x as f32, surf_y + 1.6, pos.y as f32);
                    goal.distance = 62.0;
                    goal.pitch = 0.62;
                    self.camera_goal = Some(goal);
                }
            } else {
                let mut iso = OrbitCamera::preset_iso();
                iso.target.y = (self.circuit.board.surface_y_mm() as f32 - 0.8).max(0.0);
                self.camera_goal = Some(iso);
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

        /// Projects the currently selected component or noise emitter's 3D anchor into normalized viewport UV `[u, v]` for SVG leader lines.
        pub fn selected_anchor_uv_json(&self) -> String {
            let Some(sel_id) = self.selected_id.as_deref() else {
                return "null".into();
            };
            let Some(pos) = self
                .circuit
                .component(sel_id)
                .map(|c| c.position_mm)
                .or_else(|| {
                    self.circuit
                        .spatial_noise_probes
                        .iter()
                        .find(|p| p.id == sel_id)
                        .map(|p| p.position_mm)
                })
            else {
                return "null".into();
            };
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let surf_y = self.circuit.board.surface_y_mm() as f32;
            let world = Vec3::new(pos.x as f32, surf_y + 2.8, pos.y as f32);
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
            let surf_y = self.circuit.board.surface_y_mm() as f32;
            let mut labels: Vec<ProjectedLabel> = self
                .circuit
                .components
                .iter()
                .filter_map(|comp| {
                    let world = Vec3::new(comp.position_mm.x as f32, surf_y + 5.6, comp.position_mm.y as f32);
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
            for probe in &self.circuit.spatial_noise_probes {
                let world = Vec3::new(probe.position_mm.x as f32, surf_y + 5.2, probe.position_mm.y as f32);
                if let Some((u, v)) = self.camera.project_to_uv(world, aspect) {
                    if (0.02..=0.98).contains(&u) && (0.02..=0.98).contains(&v) {
                        labels.push(ProjectedLabel {
                            id: probe.id.clone(),
                            label: format!("{:.1}V r{:.0}", probe.amplitude_v, probe.radius_mm),
                            u,
                            v,
                            temp_c: 25.0,
                            selected: self.selected_id.as_deref() == Some(probe.id.as_str()),
                            warning: probe.enabled,
                        });
                    }
                }
            }
            serde_json::to_string(&labels).unwrap_or_else(|_| "[]".into())
        }

        /// Projects a 2D board coordinate `(x_mm, y_mm)` into normalized viewport UV for route preview overlay.
        pub fn board_mm_to_uv_json(&self, x_mm: f32, y_mm: f32) -> String {
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            let plane_y = (self.circuit.board.surface_y_mm() as f32)
                + self.render_settings.layer_explode.clamp(0.0, 1.0) * 5.8
                + 0.15;
            if let Some((u, v)) = self.camera.project_to_uv(Vec3::new(x_mm, plane_y, y_mm), aspect) {
                serde_json::json!({ "u": u, "v": v }).to_string()
            } else {
                "null".into()
            }
        }

        /// Runs holistic circuit performance & characterization analysis (power/thermal budget,
        /// efficiency, per-net SNR/ripple, AC Bode response, EMC/DFM health scorecards & insights).
        pub fn analyze_performance_json(&self, bode_net: &str) -> String {
            let pref = if bode_net.trim().is_empty() {
                None
            } else {
                Some(bode_net.trim())
            };
            let report = analyze_circuit_performance(&self.circuit, &self.sim_config, pref);
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        /// Interactive Altium-grade IPC-2141 Microstrip/Stripline & IPC-2221 ampacity calculator.
        pub fn calculate_impedance_json(&self, input_json: &str) -> String {
            let inp: ImpedanceCalcInput = serde_json::from_str(input_json).unwrap_or(ImpedanceCalcInput {
                topology: "microstrip".into(),
                width_mm: 0.35,
                spacing_mm: 0.20,
                dielectric_h_mm: 0.20,
                copper_oz: 1.0,
                epsilon_r: 4.2,
            });
            let res = calculate_ipc2141_impedance(&inp);
            serde_json::to_string(&res).unwrap_or_else(|_| "{}".into())
        }

        /// Altium precision multi-component alignment, distribution, grid-snap, and batch rotation.
        pub fn align_components_json(&mut self, ids_json: &str, mode: &str) -> Result<String, JsValue> {
            let ids: Vec<String> = serde_json::from_str(ids_json)
                .map_err(|e| JsValue::from_str(&format!("invalid ids json: {e}")))?;
            if ids.is_empty() {
                return Ok(serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into()));
            }
            self.push_undo_internal();

            // Gather positions of matching components AND spatial noise probes
            let mut coords: Vec<(String, f64, f64)> = Vec::new();
            for id in &ids {
                if let Some(c) = self.circuit.components.iter().find(|c| c.id == *id) {
                    coords.push((id.clone(), c.position_mm.x, c.position_mm.y));
                } else if let Some(p) = self.circuit.spatial_noise_probes.iter().find(|p| p.id == *id) {
                    coords.push((id.clone(), p.position_mm.x, p.position_mm.y));
                }
            }
            if coords.is_empty() {
                return Ok(serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into()));
            }

            let min_x = coords.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
            let max_x = coords.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max);
            let min_y = coords.iter().map(|c| c.2).fold(f64::INFINITY, f64::min);
            let max_y = coords.iter().map(|c| c.2).fold(f64::NEG_INFINITY, f64::max);
            let avg_x = coords.iter().map(|c| c.1).sum::<f64>() / coords.len() as f64;
            let avg_y = coords.iter().map(|c| c.2).sum::<f64>() / coords.len() as f64;

            let mut target_pos: std::collections::HashMap<String, (f64, f64)> =
                std::collections::HashMap::new();

            match mode {
                "align_left" => {
                    for (id, _, y) in &coords {
                        target_pos.insert(id.clone(), (min_x, *y));
                    }
                }
                "align_right" => {
                    for (id, _, y) in &coords {
                        target_pos.insert(id.clone(), (max_x, *y));
                    }
                }
                "align_center_x" => {
                    for (id, _, y) in &coords {
                        target_pos.insert(id.clone(), ((avg_x * 2.0).round() * 0.5, *y));
                    }
                }
                "align_top" => {
                    for (id, x, _) in &coords {
                        target_pos.insert(id.clone(), (*x, min_y));
                    }
                }
                "align_bottom" => {
                    for (id, x, _) in &coords {
                        target_pos.insert(id.clone(), (*x, max_y));
                    }
                }
                "align_center_y" => {
                    for (id, x, _) in &coords {
                        target_pos.insert(id.clone(), (*x, (avg_y * 2.0).round() * 0.5));
                    }
                }
                "distribute_h" if coords.len() >= 3 => {
                    let mut sorted = coords.clone();
                    sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
                    let step = (max_x - min_x) / (sorted.len() - 1) as f64;
                    for (i, (id, _, y)) in sorted.iter().enumerate() {
                        let nx = ((min_x + step * i as f64) * 2.0).round() * 0.5;
                        target_pos.insert(id.clone(), (nx, *y));
                    }
                }
                "distribute_v" if coords.len() >= 3 => {
                    let mut sorted = coords.clone();
                    sorted.sort_by(|a, b| a.2.total_cmp(&b.2));
                    let step = (max_y - min_y) / (sorted.len() - 1) as f64;
                    for (i, (id, x, _)) in sorted.iter().enumerate() {
                        let ny = ((min_y + step * i as f64) * 2.0).round() * 0.5;
                        target_pos.insert(id.clone(), (*x, ny));
                    }
                }
                "snap_grid" => {
                    let pitch = if matches!(
                        self.circuit.board.style,
                        BoardStyle::Breadboard | BoardStyle::Perfboard
                    ) {
                        2.54
                    } else {
                        2.0
                    };
                    for (id, x, y) in &coords {
                        target_pos.insert(
                            id.clone(),
                            ((x / pitch).round() * pitch, (y / pitch).round() * pitch),
                        );
                    }
                }
                "rotate_90" => {
                    for comp in &mut self.circuit.components {
                        if ids.iter().any(|id| id == &comp.id) {
                            comp.rotation_deg = (comp.rotation_deg + 90.0) % 360.0;
                        }
                    }
                }
                _ => {}
            }

            let hx = (self.circuit.board.width_mm * 0.5 - 3.0).max(8.0);
            let hy = (self.circuit.board.height_mm * 0.5 - 3.0).max(8.0);
            let mut moved_elec = false;
            for (id, (nx, ny)) in target_pos {
                let cx = nx.clamp(-hx, hx);
                let cy = ny.clamp(-hy, hy);
                if let Some(comp) = self.circuit.components.iter_mut().find(|c| c.id == id) {
                    comp.position_mm = Vec2::new(cx, cy);
                    moved_elec = true;
                } else if let Some(p) = self.circuit.spatial_noise_probes.iter_mut().find(|p| p.id == id) {
                    p.position_mm = Vec2::new(cx, cy);
                }
            }
            if moved_elec || mode == "rotate_90" {
                autoroute_board(&mut self.circuit);
            }
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            Ok(serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into()))
        }

        /// Restores a full circuit JSON snapshot (used by Experiment Lab Baseline A Restore).
        pub fn restore_circuit_json(&mut self, circuit_json: &str) -> Result<String, JsValue> {
            let circuit: Circuit = serde_json::from_str(circuit_json)
                .map_err(|e| JsValue::from_str(&format!("invalid circuit snapshot: {e}")))?;
            self.push_undo_internal();
            self.circuit = circuit;
            self.simulator.update_circuit(self.circuit.clone());
            let _ = self.simulator.solve_dc_operating_point();
            self.mesh_dirty = true;
            Ok(serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into()))
        }

        /// Updates the list of Altium Shift+Click multi-selected IDs so cobalt 3D reticles illuminate every part.
        pub fn set_multi_selected_json(&mut self, ids_json: &str) {
            let ids: Vec<String> = serde_json::from_str(ids_json).unwrap_or_default();
            self.render_settings.multi_selected_ids = ids;
            self.mesh_dirty = true;
        }

        /// Runs the Altium-style Smart DRC Auto-Fixer (edge keepouts, courtyard collisions, power trace widths, vias).
        pub fn auto_fix_drc_json(&mut self) -> String {
            self.push_undo_internal();
            let frame = self.simulator.last_frame();
            let report = auto_fix_drc_with_rules(&mut self.circuit, Some(&frame), &self.design_rules);
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::json!({
                "fix": report,
                "circuit": self.circuit
            })
            .to_string()
        }

        /// Injects or clears an FMEA hardware failure mode (`normal` | `open` | `short`) on any component.
        pub fn set_component_fault_json(&mut self, comp_id: &str, fault_mode: &str) -> Result<String, JsValue> {
            self.push_undo_internal();
            let comp = self
                .circuit
                .components
                .iter_mut()
                .find(|c| c.id == comp_id)
                .ok_or_else(|| JsValue::from_str(&format!("component '{comp_id}' not found")))?;
            let norm = fault_mode.trim().to_ascii_lowercase();
            if norm == "open" || norm == "open_circuit" {
                comp.metadata.insert("fault".into(), "open".into());
            } else if norm == "short" || norm == "short_circuit" {
                comp.metadata.insert("fault".into(), "short".into());
            } else {
                comp.metadata.remove("fault");
            }
            self.simulator.update_circuit(self.circuit.clone());
            let _ = self.simulator.step(0.002);
            self.mesh_dirty = true;
            Ok(serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into()))
        }

        /// Generates the Altium 365-style Engineering Design Sign-Off Dossier (6 gates + Markdown report).
        pub fn generate_design_review_json(&self) -> String {
            let report = generate_design_review_report(&self.circuit, &self.sim_config, &self.design_rules);
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        /// Assigns an Altium Net Class (`power` | `high_speed_50` | `diff_90` | `signal`) to a net,
        /// updating trace widths across that net to satisfy controlled impedance or ampacity rules.
        pub fn set_net_class_json(&mut self, net_name: &str, net_class: &str) -> String {
            self.push_undo_internal();
            let target_w = match net_class {
                "power" => self.design_rules.power_net_min_width_mm.max(0.75),
                "high_speed_50" => 0.36,
                "diff_90" => 0.24,
                _ => 0.42,
            };
            if let Some(net) = self.circuit.nets.iter_mut().find(|n| n.name == net_name) {
                net.is_power_rail = net_class == "power";
            }
            for tr in &mut self.circuit.traces {
                if tr.net_name == net_name {
                    tr.width_mm = target_w;
                }
            }
            self.simulator.update_circuit(self.circuit.clone());
            self.mesh_dirty = true;
            serde_json::json!({
                "net_name": net_name,
                "net_class": net_class,
                "width_mm": target_w,
                "circuit": self.circuit
            })
            .to_string()
        }

        /// Adds an Altium-style RF Antenna, Copper, or Courtyard Keepout Zone onto the active PCB.
        pub fn add_keepout_zone_json(
            &mut self,
            kind: &str,
            label: &str,
            x_mm: f64,
            y_mm: f64,
            width_mm: f64,
            height_mm: f64,
        ) -> String {
            self.push_undo_internal();
            let ko_kind = KeepoutKind::parse_str(kind);
            let mut idx = 1usize;
            let ko_id = loop {
                let cand = format!("KO{idx}");
                if !self.circuit.board.keepouts.iter().any(|k| k.id == cand) {
                    break cand;
                }
                idx += 1;
            };
            let clean_label = if label.trim().is_empty() {
                ko_kind.display_name().to_string()
            } else {
                label.trim().to_string()
            };
            self.circuit.board.keepouts.push(KeepoutZone {
                id: ko_id,
                label: clean_label,
                kind: ko_kind,
                center_mm: Vec2::new(x_mm, y_mm),
                width_mm: width_mm.clamp(3.0, 80.0),
                height_mm: height_mm.clamp(3.0, 80.0),
            });
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Removes a Keepout Zone by ID.
        pub fn remove_keepout_zone_json(&mut self, id: &str) -> String {
            self.push_undo_internal();
            self.circuit.board.keepouts.retain(|k| k.id != id);
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Adds 4 symmetric plated corner mounting holes (`M2`, `M2.5`, or `M3`).
        pub fn add_corner_mounting_holes_json(&mut self, metric: &str) -> String {
            self.push_undo_internal();
            self.circuit.board.add_corner_mounting_holes(metric);
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Removes a Mounting Hole by ID.
        pub fn remove_mounting_hole_json(&mut self, id: &str) -> String {
            self.push_undo_internal();
            self.circuit.board.mounting_holes.retain(|h| h.id != id);
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Clears all explicit Keepout Zones & Mounting Holes from the active board.
        pub fn clear_board_mechanics_json(&mut self) -> String {
            self.push_undo_internal();
            self.circuit.board.keepouts.clear();
            self.circuit.board.mounting_holes.clear();
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Applies a live-synced YAML update from an MCP agent or collaborator WITHOUT resetting the user's 3D camera.
        pub fn apply_synced_yaml_json(&mut self, yaml_src: &str) -> Result<String, JsValue> {
            let (circuit, diagnostics) = compile_yaml(yaml_src)
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            self.push_undo_internal();
            self.circuit = circuit;
            self.simulator = LiveSimulator::new(self.circuit.clone(), self.sim_config.clone());
            let _ = self.simulator.solve_dc_operating_point();
            let _ = self.simulator.step(0.004);
            self.mesh_dirty = true;
            Ok(serde_json::json!({
                "circuit": &self.circuit,
                "diagnostics": diagnostics,
            })
            .to_string())
        }

        /// Compiles `opencircuit: v1` YAML with an optional named assembly SKU `variant` (DNP exclusions & overrides).
        pub fn compile_yaml_variant_json(
            &mut self,
            yaml_src: &str,
            variant: Option<String>,
        ) -> Result<String, JsValue> {
            let (circuit, diagnostics) = compile_yaml_with_variant(yaml_src, variant.as_deref())
                .map_err(|e| JsValue::from_str(&e.to_string()))?;
            self.set_circuit_internal(circuit);
            Ok(serde_json::json!({
                "circuit": &self.circuit,
                "active_variant": &self.circuit.active_variant,
                "diagnostics": diagnostics,
            })
            .to_string())
        }

        /// Evaluates declarative `assertions:` contracts (Hardware TDD) against live MNA + DRC and returns Spec v2 summary.
        pub fn evaluate_assertions_json(&self) -> String {
            let frame = self.simulator.last_frame();
            let drc = run_drc_erc(&self.circuit, Some(frame));
            let report = evaluate_circuit_assertions(&self.circuit, Some(frame), &drc);
            let snap = build_canonical_snapshot(&self.circuit);
            serde_json::json!({
                "assertions": report,
                "drc_errors": drc.error_count,
                "drc_warnings": drc.warning_count,
                "active_variant": self.circuit.active_variant,
                "domains_count": self.circuit.net_domains.len(),
                "bridges_count": self.circuit.bridges.len(),
                "cutouts_count": self.circuit.board.cutouts.len(),
                "zones_count": self.circuit.board.zones.len(),
                "outline_vertices": self.circuit.board.outline.len(),
                "locked_nets": self.circuit.routing.locked_nets,
                "canonical": {
                    "schema": snap.schema,
                    "source_sha256": snap.source_sha256,
                    "sim_semantic_sha256": snap.sim_semantic_sha256,
                }
            })
            .to_string()
        }

        /// Exports the deterministic RFC-8785 `opencircuit.design/v2` canonical snapshot with dual SHA-256 receipts.
        pub fn export_canonical_snapshot_json(&self) -> String {
            let snap = build_canonical_snapshot(&self.circuit);
            let val = serde_json::to_value(&snap).unwrap_or(serde_json::Value::Null);
            let canonical_json = to_canonical_json(&val);
            serde_json::json!({
                "schema": snap.schema,
                "source_sha256": snap.source_sha256,
                "sim_semantic_sha256": snap.sim_semantic_sha256,
                "bytes": canonical_json.len(),
                "locked_nets": snap.locked_nets,
                "canonical_json": canonical_json,
            })
            .to_string()
        }

        /// Adds an internal PCB milling cutout / isolation slot (`board.cutouts[]`) and updates 3D & DRC.
        pub fn add_board_cutout_json(
            &mut self,
            label: &str,
            x_mm: f64,
            y_mm: f64,
            width_mm: f64,
            height_mm: f64,
            plated: bool,
        ) -> String {
            self.push_undo_internal();
            let mut idx = 1usize;
            let id = loop {
                let cand = format!("SLOT{idx}");
                if !self.circuit.board.cutouts.iter().any(|c| c.id == cand) {
                    break cand;
                }
                idx += 1;
            };
            self.circuit.board.cutouts.push(BoardCutout {
                id: id.clone(),
                label: if label.trim().is_empty() { format!("Isolation Slot {id}") } else { label.trim().into() },
                center_mm: Vec2::new(x_mm, y_mm),
                width_mm: width_mm.clamp(1.0, 60.0),
                height_mm: height_mm.clamp(1.0, 40.0),
                plated,
            });
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Adds a net-bound polygon copper pour zone (`board.zones[]`) on Top/Inner1/Inner2/Bottom.
        pub fn add_copper_zone_json(
            &mut self,
            net: &str,
            layer_str: &str,
            x_min: f64,
            y_min: f64,
            x_max: f64,
            y_max: f64,
            clearance_mm: f64,
        ) -> String {
            self.push_undo_internal();
            let mut idx = 1usize;
            let id = loop {
                let cand = format!("ZONE{idx}");
                if !self.circuit.board.zones.iter().any(|z| z.id == cand) {
                    break cand;
                }
                idx += 1;
            };
            let layer = match layer_str.trim().to_ascii_lowercase().as_str() {
                "inner1" | "l2" => CopperLayer::Inner1,
                "inner2" | "l3" => CopperLayer::Inner2,
                "bottom" | "l4" => CopperLayer::Bottom,
                _ => CopperLayer::Top,
            };
            self.circuit.board.zones.push(CopperZone {
                id,
                net: if net.trim().is_empty() { "GND".into() } else { net.trim().into() },
                layer,
                outline: vec![[x_min, y_min], [x_max, y_min], [x_max, y_max], [x_min, y_max]],
                clearance_mm: clearance_mm.clamp(0.15, 2.0),
                thermal_spokes: true,
                priority: self.circuit.board.zones.len() as u32 + 1,
            });
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Creates or updates a copper pour zone with configurable net, layer, gap clearance and thermal spokes.
        pub fn set_copper_zone_json(
            &mut self,
            zone_id: &str,
            net: &str,
            layer_str: &str,
            clearance_mm: f64,
            thermal_spokes: bool,
        ) -> String {
            self.push_undo_internal();
            let layer = match layer_str.trim().to_ascii_lowercase().as_str() {
                "inner1" | "l2" => CopperLayer::Inner1,
                "inner2" | "l3" => CopperLayer::Inner2,
                "bottom" | "l4" => CopperLayer::Bottom,
                _ => CopperLayer::Top,
            };
            let clean_net = if net.trim().is_empty() {
                "GND".to_string()
            } else {
                net.trim().to_string()
            };
            let gap = clearance_mm.clamp(0.15, 2.0);
            if let Some(existing) = self
                .circuit
                .board
                .zones
                .iter_mut()
                .find(|z| !zone_id.is_empty() && z.id == zone_id)
            {
                existing.net = clean_net;
                existing.layer = layer;
                existing.clearance_mm = gap;
                existing.thermal_spokes = thermal_spokes;
            } else {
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
                    net: clean_net,
                    layer,
                    outline: vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]],
                    clearance_mm: gap,
                    thermal_spokes,
                    priority: self.circuit.board.zones.len() as u32 + 1,
                });
            }
            self.circuit.revision += 1;
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Removes a copper pour zone by ID.
        pub fn remove_copper_zone_json(&mut self, zone_id: &str) -> String {
            self.push_undo_internal();
            self.circuit.board.zones.retain(|z| z.id != zone_id);
            self.circuit.revision += 1;
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Toggles manual copper locking (`routing.locked_nets`) for `net_name`.
        pub fn toggle_locked_net_json(&mut self, net_name: &str) -> String {
            self.push_undo_internal();
            if let Some(pos) = self
                .circuit
                .routing
                .locked_nets
                .iter()
                .position(|n| n.eq_ignore_ascii_case(net_name))
            {
                self.circuit.routing.locked_nets.remove(pos);
            } else {
                self.circuit.routing.locked_nets.push(net_name.to_string());
            }
            self.get_circuit_json()
        }

        /// Executes the circuit's declarative Pillar 8 `analyses:` plan (PVT corners, Monte Carlo Cpk,
        /// AC Bode bandwidth/peaking, and parametric sweeps) and returns structured JSON.
        pub fn run_declared_analyses_json(&self) -> String {
            let report = run_declared_analyses(&self.circuit);
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".into())
        }

        /// Adds a first-class ENIG gold DFT / ICT / Lab DSO testpoint pad onto the board (`board.testpoints[]`).
        pub fn add_testpoint_json(
            &mut self,
            net: &str,
            x_mm: f64,
            y_mm: f64,
            diameter_mm: f64,
            side_str: &str,
            kind_str: &str,
        ) -> String {
            self.push_undo_internal();
            let mut idx = 1usize;
            let id = loop {
                let cand = format!("TP{idx}");
                if !self.circuit.board.testpoints.iter().any(|t| t.id == cand) {
                    break cand;
                }
                idx += 1;
            };
            let side = if side_str.eq_ignore_ascii_case("bottom") {
                TestpointSide::Bottom
            } else {
                TestpointSide::Top
            };
            let kind = match kind_str.trim().to_ascii_lowercase().as_str() {
                "dso_probe" => TestpointKind::DsoProbe,
                "pogo_pin" => TestpointKind::PogoPin,
                "gnd_clip" => TestpointKind::GndClip,
                _ => TestpointKind::IctNail,
            };
            let target_net = if net.trim().is_empty() {
                self.circuit
                    .nets
                    .iter()
                    .find(|n| !n.is_ground)
                    .map(|n| n.name.clone())
                    .unwrap_or_else(|| "GND".into())
            } else {
                net.trim().to_string()
            };
            self.circuit.board.testpoints.push(TestpointSpec {
                id: id.clone(),
                net: target_net.clone(),
                position_mm: Vec2::new(x_mm, y_mm),
                diameter_mm: diameter_mm.clamp(0.4, 5.0),
                side,
                kind,
                label: format!("{target_net} Probe"),
            });
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Adds a mated board-edge connector pair & 2-wire shielded cable harness (`connectors[]`, `harnesses[]` — Pillar 9).
        pub fn add_harness_connector_json(
            &mut self,
            family_str: &str,
            net_a: &str,
            net_b: &str,
            length_mm: f64,
        ) -> String {
            self.push_undo_internal();
            let family = match family_str.trim().to_ascii_lowercase().as_str() {
                "molex_micro_fit" => ConnectorFamily::MolexMicroFit,
                "pin_header" => ConnectorFamily::PinHeader,
                "usb_c" => ConnectorFamily::UsbC,
                "xt60" => ConnectorFamily::Xt60,
                "terminal_block" => ConnectorFamily::TerminalBlock,
                "sma_rf" => ConnectorFamily::SmaRf,
                _ => ConnectorFamily::JstXh,
            };
            let idx = self.circuit.connectors.len() + 1;
            let hw = self.circuit.board.width_mm * 0.5;
            let y_slot = (-16.0 + ((idx as f64 - 1.0) * 11.0))
                .clamp(-(self.circuit.board.height_mm * 0.5 - 6.0), self.circuit.board.height_mm * 0.5 - 6.0);
            let n1 = if net_a.trim().is_empty() {
                self.circuit
                    .nets
                    .iter()
                    .find(|n| !n.is_ground)
                    .map(|n| n.name.clone())
                    .unwrap_or_else(|| "VCC".into())
            } else {
                net_a.trim().to_string()
            };
            let n2 = if net_b.trim().is_empty() {
                "GND".to_string()
            } else {
                net_b.trim().to_string()
            };

            let j_a = format!("J{idx}_A");
            let j_b = format!("J{idx}_B");
            self.circuit.connectors.push(ConnectorSpec {
                id: j_a.clone(),
                label: format!("{} Left", family.label()),
                family,
                mpn: "B2B-XH-A".into(),
                position_mm: Vec2::new(-(hw - 4.0).max(10.0), y_slot),
                rotation_deg: 0.0,
                side: ConnectorSide::Edge,
                pins: vec![
                    ConnectorPinSpec { pin: 1, name: "P1".into(), net: n1.clone(), max_current_a: 2.0 },
                    ConnectorPinSpec { pin: 2, name: "P2".into(), net: n2.clone(), max_current_a: 2.0 },
                ],
            });
            self.circuit.connectors.push(ConnectorSpec {
                id: j_b.clone(),
                label: format!("{} Right", family.label()),
                family,
                mpn: "B2B-XH-A".into(),
                position_mm: Vec2::new((hw - 4.0).max(10.0), y_slot),
                rotation_deg: 0.0,
                side: ConnectorSide::Edge,
                pins: vec![
                    ConnectorPinSpec { pin: 1, name: "P1".into(), net: n1.clone(), max_current_a: 2.0 },
                    ConnectorPinSpec { pin: 2, name: "P2".into(), net: n2.clone(), max_current_a: 2.0 },
                ],
            });
            let h_id = format!("H{}", self.circuit.harnesses.len() + 1);
            self.circuit.harnesses.push(HarnessSpec {
                id: h_id.clone(),
                name: format!("{:.0}mm Shielded Loom", length_mm.clamp(20.0, 5000.0)),
                length_mm: length_mm.clamp(20.0, 5000.0),
                shielded: true,
                shield_net: Some(n2.clone()),
                jacket: "Silicone-24AWG".into(),
                wires: vec![
                    WireSpec {
                        id: format!("{h_id}_W1"),
                        from_connector: j_a.clone(),
                        from_pin: 1,
                        to_connector: j_b.clone(),
                        to_pin: 1,
                        net: n1,
                        awg: 24,
                        color: "RD".into(),
                        twisted_pair_group: Some("TP1".into()),
                    },
                    WireSpec {
                        id: format!("{h_id}_W2"),
                        from_connector: j_a,
                        from_pin: 2,
                        to_connector: j_b,
                        to_pin: 2,
                        net: n2,
                        awg: 24,
                        color: "BK".into(),
                        twisted_pair_group: Some("TP1".into()),
                    },
                ],
            });
            self.mesh_dirty = true;
            self.get_circuit_json()
        }

        /// Exports the From-To Cable Harness Wirelist CSV (`wirelist.csv`).
        pub fn export_wirelist_csv(&self) -> String {
            opencircuit_core::export_harness_wirelist_csv(&self.circuit)
        }

        /// Returns the built-in 2-board `opencircuit_system: v1` showcase manifest YAML (Pillar 10).
        pub fn sample_system_manifest_yaml(&self) -> String {
            opencircuit_core::sample_dual_board_system_yaml().to_string()
        }

        /// Returns the built-in 2-board Stacked Mezzanine `opencircuit_system: v1` manifest YAML (brass M3 standoffs at Z=26mm).
        pub fn sample_stacked_system_manifest_yaml(&self) -> String {
            opencircuit_core::sample_stacked_mezzanine_system_yaml().to_string()
        }

        /// Compiles and verifies a multi-board `opencircuit_system: v1` manifest (SYS-501/502, thermal IR drop, unified BOM & system_sha256).
        pub fn verify_system_assembly_json(&self, system_yaml: &str) -> Result<String, JsValue> {
            let src = if system_yaml.trim().is_empty() {
                opencircuit_core::sample_dual_board_system_yaml()
            } else {
                system_yaml
            };
            let manifest = opencircuit_core::parse_system_manifest(src)
                .map_err(|e| JsValue::from_str(&e))?;
            let mut sim_thermal = std::collections::HashMap::new();
            if let Ok(raw_boards) = opencircuit_core::compile_system_boards(&manifest) {
                for (node, circuit) in raw_boards {
                    let amb = circuit.board.ambient_temp_c;
                    let mut sim = LiveSimulator::new(circuit, self.sim_config.clone());
                    let fr = sim.solve_dc_operating_point();
                    sim_thermal.insert(
                        node.id,
                        (fr.total_power_w, (fr.peak_temperature_c - amb).max(0.0)),
                    );
                }
            }
            let report =
                opencircuit_core::compile_and_verify_system_with_powers(&manifest, Some(&sim_thermal))
                    .map_err(|e| JsValue::from_str(&e))?;
            serde_json::to_string(&report).map_err(|e| JsValue::from_str(&e.to_string()))
        }

        /// Enters live 3D Multi-Board System Assembly view: compiles & DC-simulates every board,
        /// composes all PCBs at `position_3d_mm` / `rotation_deg` with brass standoffs and 3D color-coded
        /// cable harnesses, uploads the merged scene to WebGPU, and returns the `SystemVerificationReport` JSON.
        pub fn enter_system_3d_mode_json(&mut self, system_yaml: &str) -> Result<String, JsValue> {
            let src = if system_yaml.trim().is_empty() {
                opencircuit_core::sample_dual_board_system_yaml().to_string()
            } else {
                system_yaml.to_string()
            };
            let report = self
                .rebuild_system_3d_scene_internal(&src, true)
                .map_err(|e| JsValue::from_str(&e))?;
            self.system_mode = true;
            self.system_yaml_active = Some(src);
            self.mesh_dirty = false;
            self.telemetry_dirty = false;
            serde_json::to_string(&report).map_err(|e| JsValue::from_str(&e.to_string()))
        }

        /// Exits 3D Multi-Board System Assembly view and restores the active single-board PCB scene.
        pub fn exit_system_3d_mode(&mut self) {
            if !self.system_mode {
                return;
            }
            self.system_mode = false;
            self.system_yaml_active = None;
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            self.camera_goal = Some(OrbitCamera::fit_board(
                self.circuit.board.width_mm as f32,
                self.circuit.board.height_mm as f32,
                aspect,
                self.circuit.board.surface_y_mm() as f32,
            ));
            self.mesh_dirty = true;
            self.bump_view();
        }

        pub fn is_system_3d_mode(&self) -> bool {
            self.system_mode
        }

        /// Raycast-picks any component, connector, cable wire, or PCB inside the active 3D Multi-Board System View.
        pub fn pick_system_entity_json(&self, uv_x: f32, uv_y: f32) -> String {
            if !self.system_mode {
                return "null".into();
            }
            let Some(raw_id) = self.renderer.pick_component(&self.camera, uv_x, uv_y) else {
                return "null".into();
            };
            if let Some(rest) = raw_id.strip_prefix("WIRE::") {
                let mut parts = rest.splitn(2, "::");
                let ic_id = parts.next().unwrap_or("");
                let wire_id = parts.next().unwrap_or("");
                return serde_json::json!({
                    "kind": "wire",
                    "id": raw_id,
                    "interconnect_id": ic_id,
                    "wire_id": wire_id,
                    "label": format!("{ic_id}.{wire_id}"),
                })
                .to_string();
            }
            if let Some(board_id) = raw_id.strip_prefix("BOARD::") {
                return serde_json::json!({
                    "kind": "board",
                    "id": raw_id,
                    "board_id": board_id,
                    "label": format!("PCB {board_id}"),
                })
                .to_string();
            }
            if let Some((board_id, conn_id)) = raw_id.split_once("::CONN::") {
                return serde_json::json!({
                    "kind": "connector",
                    "id": raw_id,
                    "board_id": board_id,
                    "connector_id": conn_id,
                    "label": format!("{board_id}.{conn_id}"),
                })
                .to_string();
            }
            if let Some((board_id, comp_id)) = raw_id.split_once("::") {
                return serde_json::json!({
                    "kind": "component",
                    "id": raw_id,
                    "board_id": board_id,
                    "component_id": comp_id,
                    "label": format!("{board_id}.{comp_id}"),
                })
                .to_string();
            }
            serde_json::json!({ "kind": "unknown", "id": raw_id, "label": raw_id }).to_string()
        }

        /// Compiles a constituent board from the active multi-board `SystemManifest`, exits 3D System View,
        /// and opens that board directly in single-board Studio mode for full schematic/PCB editing & DSO probing.
        pub fn open_system_board_json(&mut self, board_id: &str) -> Result<String, JsValue> {
            let src = self
                .system_yaml_active
                .clone()
                .unwrap_or_else(|| opencircuit_core::sample_stacked_mezzanine_system_yaml().to_string());
            let manifest = opencircuit_core::parse_system_manifest(&src)
                .map_err(|e| JsValue::from_str(&e))?;
            let boards = opencircuit_core::compile_system_boards(&manifest)
                .map_err(|e| JsValue::from_str(&e))?;
            let (_, circuit) = boards
                .into_iter()
                .find(|(n, _)| n.id == board_id)
                .ok_or_else(|| JsValue::from_str(&format!("Board '{board_id}' not found in system")))?;
            self.set_circuit_internal(circuit);
            Ok(self.get_circuit_json())
        }

        /// Exports the active multi-board `opencircuit_system: v1` manifest as a combined ISO-10303-21 STEP AP214 mechanical assembly.
        pub fn export_system_step_ap214(&self, system_yaml: &str) -> Result<String, JsValue> {
            let src = if system_yaml.trim().is_empty() {
                self.system_yaml_active
                    .as_deref()
                    .unwrap_or_else(|| opencircuit_core::sample_stacked_mezzanine_system_yaml())
            } else {
                system_yaml
            };
            let manifest = opencircuit_core::parse_system_manifest(src)
                .map_err(|e| JsValue::from_str(&e))?;
            opencircuit_core::export_system_step_ap214(&manifest)
                .map_err(|e| JsValue::from_str(&e))
        }

        /// Exports the 5-gate Multi-Board System Sign-Off Dossier in Markdown (`system_signoff.md`) with live MNA thermal coupling.
        pub fn export_system_signoff_markdown(&self, system_yaml: &str) -> Result<String, JsValue> {
            let src = if system_yaml.trim().is_empty() {
                self.system_yaml_active
                    .as_deref()
                    .unwrap_or_else(|| opencircuit_core::sample_stacked_mezzanine_system_yaml())
            } else {
                system_yaml
            };
            let manifest = opencircuit_core::parse_system_manifest(src)
                .map_err(|e| JsValue::from_str(&e))?;
            let mut sim_thermal = std::collections::HashMap::new();
            if let Ok(raw_boards) = opencircuit_core::compile_system_boards(&manifest) {
                for (node, circuit) in raw_boards {
                    let amb = circuit.board.ambient_temp_c;
                    let mut sim = LiveSimulator::new(circuit, self.sim_config.clone());
                    let fr = sim.solve_dc_operating_point();
                    sim_thermal.insert(
                        node.id,
                        (fr.total_power_w, (fr.peak_temperature_c - amb).max(0.0)),
                    );
                }
            }
            let report = opencircuit_core::compile_and_verify_system_with_powers(
                &manifest,
                Some(&sim_thermal),
            )
            .map_err(|e| JsValue::from_str(&e))?;
            Ok(opencircuit_core::export_system_signoff_markdown(&report))
        }

        /// Packages the entire multi-board system (per-board CAM packs, combined STEP AP214,
        /// 5-gate dossier, BOM, wirelist, canonical receipts, and SHA256SUMS.txt) into a deterministic PKZIP byte array.
        pub fn export_system_release_zip_bytes(&self, system_yaml: &str) -> Result<Vec<u8>, JsValue> {
            let src = if system_yaml.trim().is_empty() {
                self.system_yaml_active
                    .as_deref()
                    .unwrap_or_else(|| opencircuit_core::sample_stacked_mezzanine_system_yaml())
            } else {
                system_yaml
            };
            let manifest = opencircuit_core::parse_system_manifest(src)
                .map_err(|e| JsValue::from_str(&e))?;
            let mut sim_thermal = std::collections::HashMap::new();
            if let Ok(raw_boards) = opencircuit_core::compile_system_boards(&manifest) {
                for (node, circuit) in raw_boards {
                    let amb = circuit.board.ambient_temp_c;
                    let mut sim = LiveSimulator::new(circuit, self.sim_config.clone());
                    let fr = sim.solve_dc_operating_point();
                    sim_thermal.insert(
                        node.id,
                        (fr.total_power_w, (fr.peak_temperature_c - amb).max(0.0)),
                    );
                }
            }
            let (zip_bytes, _summary) = opencircuit_core::build_system_release_zip_bytes(
                &manifest,
                Some(src),
                Some(&sim_thermal),
            )
            .map_err(|e| JsValue::from_str(&e))?;
            Ok(zip_bytes)
        }

        /// Exports the active board as a hierarchical LTspice/ngspice `.SUBCKT ... .ENDS` module.
        pub fn export_spice_subckt(&self) -> String {
            opencircuit_core::export_spice_subckt(&self.circuit)
        }

        /// Returns a ready-to-import hierarchical SPICE `.SUBCKT` starter block.
        pub fn sample_spice_subckt(&self) -> String {
            opencircuit_core::sample_spice_subckt().to_string()
        }

        /// Imports a full SPICE `.SUBCKT` (or flat `.cir` netlist) into the live 3D PCB Studio & simulator.
        pub fn import_spice_subckt_json(&mut self, spice_src: &str) -> Result<String, JsValue> {
            let parsed = opencircuit_core::import_spice_subckt_to_circuit(spice_src)
                .map_err(|e| JsValue::from_str(&e))?;
            let summary = serde_json::json!({
                "name": parsed.name,
                "ports": parsed.ports,
                "component_count": parsed.component_count,
                "net_count": parsed.net_count,
                "warnings": parsed.warnings,
            });
            self.set_circuit_internal(parsed.circuit);
            Ok(summary.to_string())
        }

        /// Exports a deterministic ISO-7200 vector Production Assembly & Fabrication Drawing (`.svg`).
        pub fn export_assembly_drawing_svg(&self) -> String {
            opencircuit_core::export_assembly_drawing_svg(&self.circuit)
        }

        /// Exports a deterministic ISO-7200 IEEE/IEC 2D Electrical Schematic Print Sheet (`.svg`).
        pub fn export_schematic_drawing_svg(&self) -> String {
            opencircuit_core::export_schematic_drawing_svg(&self.circuit)
        }

        /// Exports a deterministic 3-page ISO-32000 PDF 1.4 vector Print Pack (Schematic + Assembly + BOM/Provenance).
        pub fn export_print_pack_pdf_bytes(&self) -> Vec<u8> {
            opencircuit_core::export_print_pack_pdf(&self.circuit)
        }

        /// Exports a standalone offline Interactive HTML BOM (`.ibom.html`) for bench soldering & inspection.
        pub fn export_interactive_bom_html(&self) -> String {
            opencircuit_core::export_interactive_bom_html(&self.circuit)
        }

        /// Exports a deterministic KiCad 8/9 `.kicad_sch` S-expression schematic.
        pub fn export_kicad_sch(&self) -> String {
            opencircuit_core::export_kicad_sch(&self.circuit)
        }

        /// Exports a deterministic KiCad 8/9 `.kicad_pcb` S-expression board layout.
        pub fn export_kicad_pcb(&self) -> String {
            opencircuit_core::export_kicad_pcb(&self.circuit)
        }

        /// Imports a KiCad 7/8/9 `.kicad_sch` S-expression schematic into the live 3D Studio.
        pub fn import_kicad_sch_str(&mut self, kicad_src: &str) -> Result<String, JsValue> {
            let circuit = opencircuit_core::import_kicad_sch(kicad_src)
                .map_err(|e| JsValue::from_str(&e))?;
            self.set_circuit_internal(circuit);
            Ok(serde_json::to_string(&self.circuit).unwrap_or_else(|_| "{}".into()))
        }

        /// Exports an entire multi-board `opencircuit_system: v1` assembly as a hierarchical SPICE `.cir`
        /// netlist with per-board `.SUBCKT`s and ASTM B258 harness cable resistances.
        pub fn export_system_spice_netlist(&self, system_yaml: &str) -> Result<String, JsValue> {
            let src = if system_yaml.trim().is_empty() {
                self.system_yaml_active
                    .as_deref()
                    .unwrap_or_else(|| opencircuit_core::sample_stacked_mezzanine_system_yaml())
            } else {
                system_yaml
            };
            let manifest = opencircuit_core::parse_system_manifest(src)
                .map_err(|e| JsValue::from_str(&e))?;
            opencircuit_core::export_system_spice_netlist(&manifest)
                .map_err(|e| JsValue::from_str(&e))
        }

        fn rebuild_system_3d_scene_internal(
            &mut self,
            system_yaml: &str,
            refit_camera: bool,
        ) -> Result<opencircuit_core::SystemVerificationReport, String> {
            let manifest = opencircuit_core::parse_system_manifest(system_yaml)?;
            let raw_boards = opencircuit_core::compile_system_boards(&manifest)?;

            // Pass 1: MNA DC solve per board for exact electrical dissipation -> coupled SYS-504 cavity temp
            let mut sim_thermal = std::collections::HashMap::new();
            let mut first_frames = Vec::with_capacity(raw_boards.len());
            for (node, circuit) in &raw_boards {
                let amb = circuit.board.ambient_temp_c;
                let mut sim = LiveSimulator::new(circuit.clone(), self.sim_config.clone());
                let fr = sim.solve_dc_operating_point();
                sim_thermal.insert(
                    node.id.clone(),
                    (fr.total_power_w, (fr.peak_temperature_c - amb).max(0.0)),
                );
                first_frames.push(fr);
            }
            let report = opencircuit_core::verify_compiled_system(
                &manifest,
                &raw_boards,
                Some(&sim_thermal),
            )?;
            let coupled_ambient = report
                .thermal
                .as_ref()
                .map(|t| t.cavity_temp_c)
                .unwrap_or(manifest.ambient_temp_c);

            let mut min_p = glam::Vec3::splat(f32::INFINITY);
            let mut max_p = glam::Vec3::splat(f32::NEG_INFINITY);
            let mut boards_with_sim = Vec::with_capacity(raw_boards.len());
            for ((node, mut circuit), first_fr) in raw_boards.into_iter().zip(first_frames) {
                let frame = if (coupled_ambient - circuit.board.ambient_temp_c).abs() > 0.5 {
                    circuit.board.ambient_temp_c = coupled_ambient;
                    let mut sim = LiveSimulator::new(circuit.clone(), self.sim_config.clone());
                    sim.solve_dc_operating_point()
                } else {
                    first_fr
                };
                let cx = node.position_3d_mm[0] as f32;
                let cy = node.position_3d_mm[2] as f32;
                let cz = node.position_3d_mm[1] as f32;
                let hw = circuit.board.width_mm as f32 * 0.5;
                let hh = circuit.board.height_mm as f32 * 0.5;
                min_p = min_p.min(glam::Vec3::new(cx - hw, cy - 2.0, cz - hh));
                max_p = max_p.max(glam::Vec3::new(cx + hw, cy + 16.0, cz + hh));
                boards_with_sim.push((node, circuit, Some(frame)));
            }

            let built = opencircuit_render::build_system_assembly_scene(
                &manifest,
                &boards_with_sim,
                &report,
                &self.render_settings,
            );
            self.renderer
                .upload_built_scene(&self.device, Some(&self.queue), built, &self.render_settings);

            if refit_camera && min_p.x.is_finite() && max_p.x.is_finite() {
                let center = (min_p + max_p) * 0.5;
                let span = (max_p - min_p).max(glam::Vec3::splat(40.0));
                let (w, h) = self.renderer.size();
                let aspect = w as f32 / h.max(1) as f32;
                let mut goal = OrbitCamera::fit_board(
                    span.x.max(span.y * 1.4),
                    span.z.max(span.y * 1.2),
                    aspect,
                    center.y,
                );
                goal.target = center;
                self.camera_goal = Some(goal);
            }
            self.bump_view();
            Ok(report)
        }

        fn push_undo_internal(&mut self) {
            self.undo_stack.push(self.circuit.clone());
            if self.undo_stack.len() > 25 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }

        fn set_circuit_internal(&mut self, circuit: Circuit) {
            self.system_mode = false;
            self.system_yaml_active = None;
            self.selected_id = None;
            self.render_settings.highlighted_net = None;
            self.undo_stack.clear();
            self.undo_stack.shrink_to_fit();
            self.redo_stack.clear();
            self.redo_stack.shrink_to_fit();
            let (w, h) = self.renderer.size();
            let aspect = w as f32 / h.max(1) as f32;
            self.camera_goal = Some(OrbitCamera::fit_board(
                circuit.board.width_mm as f32,
                circuit.board.height_mm as f32,
                aspect,
                circuit.board.surface_y_mm() as f32,
            ));
            self.baseline_circuit = circuit.clone();
            self.circuit = circuit;
            self.simulator = LiveSimulator::new(self.circuit.clone(), self.sim_config.clone());
            let _ = self.simulator.solve_dc_operating_point();
            let _ = self.simulator.step(0.004);
            self.mesh_dirty = true;
            self.bump_view();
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

use crate::camera::OrbitCamera;
use crate::mesh_gen::{
    build_circuit_scene, update_scene_telemetry_uniforms, BuiltScene, HardwareVertex, PickBox,
    TelemetryUniforms, MAX_HEAT_SOURCES,
};
use crate::shaders::{GRID_SHADER_WGSL, HARDWARE_SHADER_WGSL, POST_SHADER_WGSL};
#[cfg(not(target_arch = "wasm32"))]
use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use opencircuit_core::{Circuit, RenderMode, RenderSettings, RenderStage, SimulationFrame};
use std::mem::size_of;
use wgpu::util::DeviceExt;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SceneUniforms {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
    params2: [f32; 4],
    params3: [f32; 4],
    heat_sources: [[f32; 4]; MAX_HEAT_SOURCES],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct PostUniforms {
    params: [f32; 4],
}

/// Stylized Multi-Pass HDR wgpu Hardware Renderer
/// Works natively (Metal/Vulkan/DX12 via eframe or Headless) AND in browsers (WebGPU + WebGL2)!
pub struct HardwareRenderer {
    width: u32,
    height: u32,
    hdr_format: wgpu::TextureFormat,
    output_format: wgpu::TextureFormat,

    hdr_texture: wgpu::Texture,
    hdr_view: wgpu::TextureView,
    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,

    scene_uniform_buf: wgpu::Buffer,
    telemetry_uniform_buf: wgpu::Buffer,
    telemetry_pending: std::cell::Cell<bool>,
    scene_bind_group: wgpu::BindGroup,
    post_uniform_buf: wgpu::Buffer,
    post_bind_group_layout: wgpu::BindGroupLayout,
    post_bind_group: wgpu::BindGroup,
    hdr_sampler: wgpu::Sampler,

    grid_pipeline: wgpu::RenderPipeline,
    hardware_pipeline: wgpu::RenderPipeline,
    post_pipeline: wgpu::RenderPipeline,

    vertex_buffer: Option<wgpu::Buffer>,
    vertex_buffer_cap: usize,
    index_buffer: Option<wgpu::Buffer>,
    index_buffer_cap: usize,
    index_count: u32,
    vertex_count: u32,
    cached_scene: Option<BuiltScene>,
    full_rebuilds: u64,
    fast_patches: u64,
    gpu_buffer_allocs: u64,
    heat_sources: [[f32; 4]; MAX_HEAT_SOURCES],
    heat_source_count: u32,
    has_selection: bool,
    pick_boxes: Vec<PickBox>,
}

impl HardwareRenderer {
    /// Creates a renderer using full HDR `Rgba16Float` intermediate buffer and `Rgba8Unorm` output.
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        Self::new_with_formats(
            device,
            width,
            height,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureFormat::Rgba8Unorm,
        )
    }

    /// Creates a renderer with explicit intermediate & output formats (used on WebGPU / WebGL2 surfaces).
    pub fn new_with_formats(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        hdr_format: wgpu::TextureFormat,
        output_format: wgpu::TextureFormat,
    ) -> Self {
        let width = width.max(64);
        let height = height.max(64);

        let (hdr_texture, hdr_view) = create_hdr_target(device, width, height, hdr_format);
        let (depth_texture, depth_view) = create_depth_target(device, width, height);
        let (output_texture, output_view) = create_output_target(device, width, height, output_format);

        let scene_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("opencircuit_scene_uniforms"),
            size: size_of::<SceneUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let telemetry_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("opencircuit_telemetry_uniforms"),
            size: size_of::<TelemetryUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let scene_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("opencircuit_scene_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::VERTEX,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });

        let scene_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("opencircuit_scene_bg"),
            layout: &scene_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: scene_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: telemetry_uniform_buf.as_entire_binding(),
                },
            ],
        });

        let hdr_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("opencircuit_hdr_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let post_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("opencircuit_post_uniforms"),
            size: size_of::<PostUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let post_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("opencircuit_post_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });

        let post_bind_group = create_post_bind_group(
            device,
            &post_bind_group_layout,
            &hdr_view,
            &hdr_sampler,
            &post_uniform_buf,
        );

        let scene_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("opencircuit_scene_pl"),
                bind_group_layouts: &[&scene_bind_group_layout],
                push_constant_ranges: &[],
            });

        let grid_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("opencircuit_grid_shader"),
            source: wgpu::ShaderSource::Wgsl(GRID_SHADER_WGSL.into()),
        });

        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("opencircuit_grid_pipeline"),
            layout: Some(&scene_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &grid_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &grid_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let hw_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("opencircuit_hardware_shader"),
            source: wgpu::ShaderSource::Wgsl(HARDWARE_SHADER_WGSL.into()),
        });

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<HardwareVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 80,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };

        let hardware_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("opencircuit_hardware_pipeline"),
            layout: Some(&scene_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &hw_shader,
                entry_point: Some("vs_main"),
                buffers: &[vertex_layout],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &hw_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let post_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("opencircuit_post_pl"),
                bind_group_layouts: &[&post_bind_group_layout],
                push_constant_ranges: &[],
            });

        let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("opencircuit_post_shader"),
            source: wgpu::ShaderSource::Wgsl(POST_SHADER_WGSL.into()),
        });

        let post_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("opencircuit_post_pipeline"),
            layout: Some(&post_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &post_shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &post_shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: output_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Self {
            width,
            height,
            hdr_format,
            output_format,
            hdr_texture,
            hdr_view,
            depth_texture,
            depth_view,
            output_texture,
            output_view,
            scene_uniform_buf,
            telemetry_uniform_buf,
            telemetry_pending: std::cell::Cell::new(false),
            scene_bind_group,
            post_uniform_buf,
            post_bind_group_layout,
            post_bind_group,
            hdr_sampler,
            grid_pipeline,
            hardware_pipeline,
            post_pipeline,
            vertex_buffer: None,
            vertex_buffer_cap: 0,
            index_buffer: None,
            index_buffer_cap: 0,
            index_count: 0,
            vertex_count: 0,
            cached_scene: None,
            full_rebuilds: 0,
            fast_patches: 0,
            gpu_buffer_allocs: 0,
            heat_sources: [[0.0; 4]; MAX_HEAT_SOURCES],
            heat_source_count: 0,
            has_selection: false,
            pick_boxes: Vec::new(),
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn output_view(&self) -> &wgpu::TextureView {
        &self.output_view
    }

    /// The output read as sRGB, for a compositor that blends in linear light.
    pub fn linear_view(&self) -> wgpu::TextureView {
        self.output_texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.output_format.add_srgb_suffix()),
            ..Default::default()
        })
    }

    pub fn output_texture(&self) -> &wgpu::Texture {
        &self.output_texture
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) -> bool {
        let width = width.clamp(64, 4096);
        let height = height.clamp(64, 4096);
        if self.width == width && self.height == height {
            return false;
        }
        self.width = width;
        self.height = height;
        let (ht, hv) = create_hdr_target(device, width, height, self.hdr_format);
        let (dt, dv) = create_depth_target(device, width, height);
        let (ot, ov) = create_output_target(device, width, height, self.output_format);
        // Explicitly destroy previous GPU textures immediately so browser WebGPU VRAM
        // is reclaimed deterministically on viewport resizes without waiting on JS GC.
        self.hdr_texture.destroy();
        self.depth_texture.destroy();
        self.output_texture.destroy();
        self.hdr_texture = ht;
        self.hdr_view = hv;
        self.depth_texture = dt;
        self.depth_view = dv;
        self.output_texture = ot;
        self.output_view = ov;
        self.post_bind_group = create_post_bind_group(
            device,
            &self.post_bind_group_layout,
            &self.hdr_view,
            &self.hdr_sampler,
            &self.post_uniform_buf,
        );
        true
    }

    /// Rebuilds the 3D hardware mesh from circuit + live simulation frame (creates reusable COPY_DST buffers).
    pub fn upload_scene(
        &mut self,
        device: &wgpu::Device,
        circuit: &Circuit,
        sim_frame: Option<&SimulationFrame>,
        selected_id: Option<&str>,
        settings: &RenderSettings,
    ) {
        let built = build_circuit_scene(circuit, sim_frame, selected_id, settings);
        self.commit_built_scene(device, None, built, selected_id, settings);
    }

    /// Rebuilds the 3D mesh while reusing existing GPU vertex/index buffers via `queue.write_buffer` when capacity fits.
    pub fn upload_scene_reuse(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        circuit: &Circuit,
        sim_frame: Option<&SimulationFrame>,
        selected_id: Option<&str>,
        settings: &RenderSettings,
    ) {
        let built = build_circuit_scene(circuit, sim_frame, selected_id, settings);
        self.commit_built_scene(device, Some(queue), built, selected_id, settings);
    }

    /// Uploads a pre-built `BuiltScene` directly (used by Pillar 10 multi-board 3D system assemblies).
    pub fn upload_built_scene(
        &mut self,
        device: &wgpu::Device,
        queue: Option<&wgpu::Queue>,
        built: BuiltScene,
        settings: &RenderSettings,
    ) {
        self.commit_built_scene(device, queue, built, None, settings);
    }

    fn commit_built_scene(
        &mut self,
        device: &wgpu::Device,
        queue: Option<&wgpu::Queue>,
        built: BuiltScene,
        selected_id: Option<&str>,
        settings: &RenderSettings,
    ) {
        self.full_rebuilds += 1;
        self.heat_sources = built.heat_sources;
        self.heat_source_count = built.heat_source_count;
        self.has_selection = selected_id.is_some() || settings.highlighted_net.is_some();
        self.pick_boxes = built.pick_boxes.clone();

        if built.vertices.is_empty() || built.indices.is_empty() {
            if let Some(old_vb) = self.vertex_buffer.take() {
                old_vb.destroy();
            }
            self.vertex_buffer_cap = 0;
            if let Some(old_ib) = self.index_buffer.take() {
                old_ib.destroy();
            }
            self.index_buffer_cap = 0;
            self.index_count = 0;
            self.vertex_count = 0;
            self.cached_scene = None;
            return;
        }

        let vb_bytes: &[u8] = bytemuck::cast_slice(&built.vertices);
        let ib_bytes: &[u8] = bytemuck::cast_slice(&built.indices);

        if let (Some(q), Some(vb)) = (queue, self.vertex_buffer.as_ref()) {
            if vb_bytes.len() <= self.vertex_buffer_cap {
                q.write_buffer(vb, 0, vb_bytes);
            } else {
                let cap = ((vb_bytes.len() as f64) * 1.25) as usize;
                let cap_aligned = (cap + 255) & !255;
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("opencircuit_scene_vb"),
                    size: cap_aligned as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                q.write_buffer(&buf, 0, vb_bytes);
                if let Some(old_vb) = self.vertex_buffer.replace(buf) {
                    old_vb.destroy();
                }
                self.vertex_buffer_cap = cap_aligned;
                self.gpu_buffer_allocs += 1;
            }
        } else {
            let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("opencircuit_scene_vb"),
                contents: vb_bytes,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
            if let Some(old_vb) = self.vertex_buffer.replace(vb) {
                old_vb.destroy();
            }
            self.vertex_buffer_cap = vb_bytes.len();
            self.gpu_buffer_allocs += 1;
        }

        if let (Some(q), Some(ib)) = (queue, self.index_buffer.as_ref()) {
            if ib_bytes.len() <= self.index_buffer_cap {
                q.write_buffer(ib, 0, ib_bytes);
            } else {
                let cap = ((ib_bytes.len() as f64) * 1.25) as usize;
                let cap_aligned = (cap + 255) & !255;
                let buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("opencircuit_scene_ib"),
                    size: cap_aligned as u64,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                q.write_buffer(&buf, 0, ib_bytes);
                if let Some(old_ib) = self.index_buffer.replace(buf) {
                    old_ib.destroy();
                }
                self.index_buffer_cap = cap_aligned;
                self.gpu_buffer_allocs += 1;
            }
        } else {
            let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("opencircuit_scene_ib"),
                contents: ib_bytes,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            });
            if let Some(old_ib) = self.index_buffer.replace(ib) {
                old_ib.destroy();
            }
            self.index_buffer_cap = ib_bytes.len();
            self.gpu_buffer_allocs += 1;
        }

        if let Some(q) = queue {
            q.write_buffer(
                &self.telemetry_uniform_buf,
                0,
                bytemuck::bytes_of(&built.telemetry),
            );
            self.telemetry_pending.set(false);
        } else {
            self.telemetry_pending.set(true);
        }

        self.vertex_count = built.vertices.len() as u32;
        self.index_count = built.indices.len() as u32;
        self.cached_scene = Some(built);
    }

    /// Ultra-fast GPU-driven telemetry update: uploads ONLY a 4 KB uniform buffer (ZERO vertex writes,
    /// ZERO vertex iteration, ZERO GPU buffer allocation during live 60/120Hz simulation!).
    pub fn patch_telemetry(
        &mut self,
        queue: &wgpu::Queue,
        circuit: &Circuit,
        sim_frame: &SimulationFrame,
    ) -> bool {
        let Some(scene) = self.cached_scene.as_mut() else {
            return false;
        };
        update_scene_telemetry_uniforms(scene, circuit, sim_frame);
        self.heat_sources = scene.heat_sources;
        self.heat_source_count = scene.heat_source_count;
        queue.write_buffer(
            &self.telemetry_uniform_buf,
            0,
            bytemuck::bytes_of(&scene.telemetry),
        );
        self.telemetry_pending.set(false);
        self.fast_patches += 1;
        true
    }

    /// Returns `(vertex_count, triangle_count, vb_bytes, full_rebuilds, fast_patches, gpu_buffer_allocs)`.
    pub fn perf_stats(&self) -> (u32, u32, usize, u64, u64, u64) {
        (
            self.vertex_count,
            self.index_count / 3,
            self.vertex_count as usize * size_of::<HardwareVertex>(),
            self.full_rebuilds,
            self.fast_patches,
            self.gpu_buffer_allocs,
        )
    }

    /// Returns `(vertex_buffer_cap_bytes, index_buffer_cap_bytes, pick_box_count)` for browser memory telemetry.
    pub fn memory_caps(&self) -> (usize, usize, usize) {
        (
            self.vertex_buffer_cap,
            self.index_buffer_cap,
            self.pick_boxes.len(),
        )
    }

    /// Raycasts a normalized viewport UV click against component 3D bounding boxes.
    pub fn pick_component(&self, camera: &OrbitCamera, uv_x: f32, uv_y: f32) -> Option<String> {
        let aspect = self.width as f32 / self.height.max(1) as f32;
        let (orig, dir) = camera.screen_ray(uv_x, uv_y, aspect);
        let mut best_t = f32::INFINITY;
        let mut best_id = None;

        for pb in &self.pick_boxes {
            if let Some(t) = ray_aabb(orig, dir, pb.min, pb.max) {
                if t < best_t {
                    best_t = t;
                    best_id = Some(pb.component_id.clone());
                }
            }
        }
        best_id
    }

    /// Renders into the internal offscreen `output_texture` (for eframe or PNG readback).
    pub fn render(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        camera: &OrbitCamera,
        settings: &RenderSettings,
        anim_time_s: f32,
    ) {
        self.render_to_view(
            device,
            queue,
            &self.output_view,
            camera,
            settings,
            anim_time_s,
        );
    }

    /// Renders the multi-pass HDR + Bloom + ACES pipeline directly into any target TextureView
    /// (zero-copy direct presentation on WebGPU / WebGL2 `<canvas>` swapchains!).
    pub fn render_to_view(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        camera: &OrbitCamera,
        settings: &RenderSettings,
        anim_time_s: f32,
    ) {
        let aspect = self.width as f32 / self.height.max(1) as f32;
        let vp = camera.view_proj(aspect);
        let inv_vp = vp.inverse();
        let eye = camera.eye_position();
        let mode_f = match settings.mode {
            RenderMode::StudioPbr => 0.0,
            RenderMode::ThermalVision => 1.0,
            RenderMode::XrayCopper => 2.0,
            RenderMode::TechnicalBlueprint => 3.0,
            RenderMode::MonographStipple => 4.0,
        };

        let scene_u = SceneUniforms {
            view_proj: vp.to_cols_array_2d(),
            inv_view_proj: inv_vp.to_cols_array_2d(),
            camera_pos: [eye.x, eye.y, eye.z, 1.0],
            params0: [
                anim_time_s,
                mode_f,
                settings.current_flow_intensity,
                settings.thermal_blend,
            ],
            params1: [
                if settings.show_current_flow { 1.0 } else { 0.0 },
                if settings.show_thermal_overlay { 1.0 } else { 0.0 },
                if settings.show_grid { 1.0 } else { 0.0 },
                self.heat_source_count as f32,
            ],
            params2: [
                settings.bloom_intensity,
                settings.exposure,
                aspect,
                if self.has_selection { 1.0 } else { 0.0 },
            ],
            params3: [
                settings.flow_speed.clamp(0.05, 8.0),
                settings.flow_density.clamp(0.2, 4.0),
                settings.layer_explode.clamp(0.0, 1.0),
                if settings.stage == RenderStage::Obsidian { 1.0 } else { 0.0 },
            ],
            heat_sources: self.heat_sources,
        };
        queue.write_buffer(&self.scene_uniform_buf, 0, bytemuck::bytes_of(&scene_u));
        if self.telemetry_pending.replace(false) {
            if let Some(scene) = self.cached_scene.as_ref() {
                queue.write_buffer(
                    &self.telemetry_uniform_buf,
                    0,
                    bytemuck::bytes_of(&scene.telemetry),
                );
            }
        }

        let post_u = PostUniforms {
            params: [
                settings.bloom_intensity,
                settings.exposure,
                1.0 / self.width as f32,
                1.0 / self.height as f32,
            ],
        };
        queue.write_buffer(&self.post_uniform_buf, 0, bytemuck::bytes_of(&post_u));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("opencircuit_render_encoder"),
        });

        // Pass 1 + Pass 2: Backdrop/Grid + 3D Stylized Hardware Geometry
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("opencircuit_hdr_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.02,
                            g: 0.025,
                            b: 0.035,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            rpass.set_bind_group(0, &self.scene_bind_group, &[]);
            rpass.set_pipeline(&self.grid_pipeline);
            rpass.draw(0..3, 0..1);

            if let (Some(vb), Some(ib)) = (&self.vertex_buffer, &self.index_buffer) {
                if self.index_count > 0 {
                    rpass.set_pipeline(&self.hardware_pipeline);
                    rpass.set_vertex_buffer(0, vb.slice(..));
                    rpass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    rpass.draw_indexed(0..self.index_count, 0, 0..1);
                }
            }
        }

        // Pass 3: Bloom + ACES Filmic Tone-Mapping -> Target View
        {
            let mut ppass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("opencircuit_post_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            ppass.set_pipeline(&self.post_pipeline);
            ppass.set_bind_group(0, &self.post_bind_group, &[]);
            ppass.draw(0..3, 0..1);
        }

        queue.submit(std::iter::once(encoder.finish()));
    }

    /// Reads back the rendered output texture into an encoded PNG byte buffer (native only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn readback_png(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Vec<u8>> {
        let bytes_per_pixel = 4u32;
        let unpadded_row = self.width * bytes_per_pixel;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row = ((unpadded_row + align - 1) / align) * align;
        let buf_size = (padded_row * self.height) as u64;

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("opencircuit_readback"),
            size: buf_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("opencircuit_readback_encoder"),
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(std::iter::once(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().context("GPU map_async channel dropped")??;

        let mapped = slice.get_mapped_range();
        let mut rgba = Vec::with_capacity((self.width * self.height * 4) as usize);
        for row in 0..self.height {
            let start = (row * padded_row) as usize;
            let end = start + unpadded_row as usize;
            rgba.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        staging.unmap();

        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header()?;
            writer.write_image_data(&rgba)?;
        }
        Ok(out)
    }
}

/// Self-contained Headless GPU Renderer for server-side RenderService snapshots & CLI renders.
#[cfg(not(target_arch = "wasm32"))]
pub struct HeadlessRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    inner: HardwareRenderer,
}

#[cfg(not(target_arch = "wasm32"))]
impl HeadlessRenderer {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .context("No suitable GPU adapter found for OpenCircuit wgpu renderer")?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("opencircuit_headless_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: Default::default(),
            },
            None,
        ))
        .context("Failed to request wgpu device")?;

        let inner = HardwareRenderer::new(&device, width, height);
        Ok(Self {
            device,
            queue,
            inner,
        })
    }

    pub fn render_png(
        &mut self,
        circuit: &Circuit,
        sim_frame: Option<&SimulationFrame>,
        camera: &OrbitCamera,
        settings: &RenderSettings,
        anim_time_s: f32,
    ) -> Result<Vec<u8>> {
        self.inner
            .resize(&self.device, settings.width_px, settings.height_px);
        self.inner.upload_scene_reuse(
            &self.device,
            &self.queue,
            circuit,
            sim_frame,
            None,
            settings,
        );
        self.inner
            .render(&self.device, &self.queue, camera, settings, anim_time_s);
        self.inner.readback_png(&self.device, &self.queue)
    }
}

fn create_hdr_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("opencircuit_hdr_color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_depth_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("opencircuit_depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_output_target(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    // The picture is already gamma encoded. A second, sRGB reading of the same pixels lets a
    // compositor that works in linear light, such as egui, show it without encoding it twice.
    let srgb = [format.add_srgb_suffix()];
    let view_formats: &[wgpu::TextureFormat] = if cfg!(target_arch = "wasm32") { &[] } else { &srgb };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("opencircuit_output_rgba8"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats,
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn create_post_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    hdr_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("opencircuit_post_bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(hdr_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buf.as_entire_binding(),
            },
        ],
    })
}

fn ray_aabb(orig: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let inv = Vec3::new(
        if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { 1e6 },
        if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { 1e6 },
        if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { 1e6 },
    );
    let t1 = (min - orig) * inv;
    let t2 = (max - orig) * inv;
    let tmin = t1.min(t2).max_element();
    let tmax = t1.max(t2).min_element();
    if tmax >= tmin.max(0.0) {
        Some(tmin.max(0.0))
    } else {
        None
    }
}

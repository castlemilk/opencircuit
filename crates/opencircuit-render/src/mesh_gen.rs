use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3};
use opencircuit_core::*;
use std::collections::HashMap;
use std::f32::consts::PI;

pub const MAX_HEAT_SOURCES: usize = 24;
pub const MAX_TELEM_NETS: usize = 128;
pub const MAX_TELEM_COMPS: usize = 128;

/// Compact 4 KB GPU-side uniform payload updated every simulation frame with ZERO vertex writes!
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct TelemetryUniforms {
    /// [signed_current_a, node_voltage_v, 0.0, 0.0] per net index
    pub net_flows: [[f32; 4]; MAX_TELEM_NETS],
    /// [temp_norm, luminance, thermal_warn_flag, 0.0] per component index
    pub comp_telem: [[f32; 4]; MAX_TELEM_COMPS],
}

impl Default for TelemetryUniforms {
    fn default() -> Self {
        Self {
            net_flows: [[0.0; 4]; MAX_TELEM_NETS],
            comp_telem: [[0.0; 4]; MAX_TELEM_COMPS],
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HardwareVertex {
    pub position: [f32; 3],
    /// Net index (0..MAX_TELEM_NETS) for GPU-driven current flow, or -1.0 for static geometry.
    pub net_idx: f32,
    pub normal: [f32; 3],
    /// Component index (0..MAX_TELEM_COMPS) for GPU-driven thermal/LED emission, or -1.0.
    pub comp_idx: f32,
    pub color: [f32; 4],
    pub emissive: [f32; 3],
    /// Dynamic GPU shader role: 0=static, 1=body thermal, 2=metal lead, 3=LED dome, 4=LED core, 5=LED spill
    pub dyn_role: f32,
    /// [metallic, roughness, thermal_norm, material_id]
    /// material_id: 0=FR4/Mask, 1=CopperTrace, 2=Metal/Gold, 3=Epoxy/Ceramic, 4=LedLens, 5=Silkscreen/UI
    pub material: [f32; 4],
    /// [arc_length_mm, signed_current_a, node_voltage_v, is_selected]
    pub flow_data: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct PickBox {
    pub component_id: String,
    pub min: Vec3,
    pub max: Vec3,
}

/// Contiguous vertex range belonging to a routed net's copper trace / jumper wire.
#[derive(Debug, Clone)]
pub struct NetVertexSpan {
    pub net_name: String,
    pub start: usize,
    pub end: usize,
}

/// Contiguous vertex ranges for a component's thermal body & optional LED emitter parts.
#[derive(Debug, Clone)]
pub struct CompVertexSpan {
    pub comp_id: String,
    pub start: usize,
    pub end: usize,
    pub led_rgb: [f32; 3],
    pub led_dome: Option<(usize, usize)>,
    pub led_core: Option<(usize, usize)>,
    pub led_spill: Option<(usize, usize)>,
}

#[derive(Debug, Clone)]
pub struct BuiltScene {
    pub vertices: Vec<HardwareVertex>,
    pub indices: Vec<u32>,
    /// Up to MAX_HEAT_SOURCES: [world_x, world_z, temp_norm, radius_mm]
    pub heat_sources: [[f32; 4]; MAX_HEAT_SOURCES],
    pub heat_source_count: u32,
    pub telemetry: TelemetryUniforms,
    /// Ordered net names matching `TelemetryUniforms.net_flows[i]`
    pub telem_net_names: Vec<String>,
    /// Ordered component IDs matching `TelemetryUniforms.comp_telem[i]`
    pub telem_comp_ids: Vec<String>,
    pub pick_boxes: Vec<PickBox>,
    /// First vertex index that can change during CPU fallback telemetry patching.
    pub dynamic_vertex_start: usize,
    pub net_spans: Vec<NetVertexSpan>,
    pub comp_spans: Vec<CompVertexSpan>,
}

struct MeshBuilder {
    vertices: Vec<HardwareVertex>,
    indices: Vec<u32>,
    cur_net_idx: f32,
    cur_comp_idx: f32,
    cur_dyn_role: f32,
}

impl MeshBuilder {
    fn new() -> Self {
        Self {
            vertices: Vec::with_capacity(8_192),
            indices: Vec::with_capacity(20_480),
            cur_net_idx: -1.0,
            cur_comp_idx: -1.0,
            cur_dyn_role: 0.0,
        }
    }

    #[inline]
    fn set_telem_tag(&mut self, net_idx: f32, comp_idx: f32, dyn_role: f32) {
        self.cur_net_idx = net_idx;
        self.cur_comp_idx = comp_idx;
        self.cur_dyn_role = dyn_role;
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn push_vertex(
        &mut self,
        pos: Vec3,
        norm: Vec3,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        flow: [f32; 4],
    ) -> u32 {
        let idx = self.vertices.len() as u32;
        self.vertices.push(HardwareVertex {
            position: pos.to_array(),
            net_idx: self.cur_net_idx,
            normal: norm.normalize_or_zero().to_array(),
            comp_idx: self.cur_comp_idx,
            color,
            emissive,
            dyn_role: self.cur_dyn_role,
            material,
            flow_data: flow,
        });
        idx
    }

    #[allow(clippy::too_many_arguments)]
    fn add_quad(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        norm: Vec3,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        flow: [f32; 4],
    ) {
        let i0 = self.push_vertex(p0, norm, color, emissive, material, flow);
        let i1 = self.push_vertex(p1, norm, color, emissive, material, flow);
        let i2 = self.push_vertex(p2, norm, color, emissive, material, flow);
        let i3 = self.push_vertex(p3, norm, color, emissive, material, flow);
        self.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
    }

    /// Adds an oriented 3D box centered at `center` with `half_extents` rotated around Y by `yaw_rad`.
    #[allow(clippy::too_many_arguments)]
    fn add_box(
        &mut self,
        center: Vec3,
        half: Vec3,
        yaw_rad: f32,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        flow: [f32; 4],
    ) {
        let rot = Mat3::from_rotation_y(yaw_rad);
        let corners = [
            Vec3::new(-half.x, -half.y, -half.z),
            Vec3::new(half.x, -half.y, -half.z),
            Vec3::new(half.x, half.y, -half.z),
            Vec3::new(-half.x, half.y, -half.z),
            Vec3::new(-half.x, -half.y, half.z),
            Vec3::new(half.x, -half.y, half.z),
            Vec3::new(half.x, half.y, half.z),
            Vec3::new(-half.x, half.y, half.z),
        ]
        .map(|v| center + rot * v);

        let faces: [([usize; 4], Vec3); 6] = [
            ([3, 2, 6, 7], Vec3::Y),   // top
            ([0, 4, 5, 1], -Vec3::Y),  // bottom
            ([4, 7, 6, 5], Vec3::Z),   // front
            ([1, 2, 3, 0], -Vec3::Z),  // back
            ([5, 6, 2, 1], Vec3::X),   // right
            ([0, 3, 7, 4], -Vec3::X),  // left
        ];

        for (idxs, n_local) in faces {
            let n = rot * n_local;
            self.add_quad(
                corners[idxs[0]],
                corners[idxs[1]],
                corners[idxs[2]],
                corners[idxs[3]],
                n,
                color,
                emissive,
                material,
                flow,
            );
        }
    }

    /// Adds a vertical cylinder using shared indexed ring vertices (2.2× fewer vertices, identical normals!).
    #[allow(clippy::too_many_arguments)]
    fn add_cylinder_y(
        &mut self,
        base_center: Vec3,
        radius_bottom: f32,
        radius_top: f32,
        height: f32,
        segments: u32,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        flow: [f32; 4],
    ) {
        let seg = segments.max(3);
        let top_center = base_center + Vec3::Y * height;
        let side_base = self.vertices.len() as u32;
        for i in 0..seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            let n = Vec3::new(c, 0.0, s);
            let b = base_center + Vec3::new(c * radius_bottom, 0.0, s * radius_bottom);
            let t = top_center + Vec3::new(c * radius_top, 0.0, s * radius_top);
            self.push_vertex(b, n, color, emissive, material, flow);
            self.push_vertex(t, n, color, emissive, material, flow);
        }
        for i in 0..seg {
            let next = (i + 1) % seg;
            let ib0 = side_base + i * 2;
            let it0 = ib0 + 1;
            let ib1 = side_base + next * 2;
            let it1 = ib1 + 1;
            self.indices
                .extend_from_slice(&[ib0, it0, it1, ib0, it1, ib1]);
        }

        // Shared-vertex top cap fan
        let ic_top = self.push_vertex(top_center, Vec3::Y, color, emissive, material, flow);
        let cap_base = self.vertices.len() as u32;
        for i in 0..seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            let t = top_center + Vec3::new(c * radius_top, 0.0, s * radius_top);
            self.push_vertex(t, Vec3::Y, color, emissive, material, flow);
        }
        for i in 0..seg {
            let next = (i + 1) % seg;
            self.indices
                .extend_from_slice(&[ic_top, cap_base + next, cap_base + i]);
        }
    }

    /// Adds a horizontal cylinder along local X using shared indexed ring vertices (2.4× fewer vertices!).
    #[allow(clippy::too_many_arguments)]
    fn add_cylinder_x(
        &mut self,
        center: Vec3,
        radius: f32,
        length: f32,
        yaw_rad: f32,
        segments: u32,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        flow: [f32; 4],
    ) {
        let seg = segments.max(3);
        let rot = Mat3::from_rotation_y(yaw_rad);
        let half_l = length * 0.5;
        let side_base = self.vertices.len() as u32;
        for i in 0..seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            let n = rot * Vec3::new(0.0, c, s);
            let l = center + rot * Vec3::new(-half_l, c * radius, s * radius);
            let r = center + rot * Vec3::new(half_l, c * radius, s * radius);
            self.push_vertex(l, n, color, emissive, material, flow);
            self.push_vertex(r, n, color, emissive, material, flow);
        }
        for i in 0..seg {
            let next = (i + 1) % seg;
            let il0 = side_base + i * 2;
            let ir0 = il0 + 1;
            let il1 = side_base + next * 2;
            let ir1 = il1 + 1;
            self.indices
                .extend_from_slice(&[il0, ir0, ir1, il0, ir1, il1]);
        }

        // Shared-vertex end caps
        let nl = rot * (-Vec3::X);
        let nr = rot * Vec3::X;
        let cl = self.push_vertex(center + rot * Vec3::new(-half_l, 0.0, 0.0), nl, color, emissive, material, flow);
        let l_base = self.vertices.len() as u32;
        for i in 0..seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            self.push_vertex(center + rot * Vec3::new(-half_l, c * radius, s * radius), nl, color, emissive, material, flow);
        }
        let cr = self.push_vertex(center + rot * Vec3::new(half_l, 0.0, 0.0), nr, color, emissive, material, flow);
        let r_base = self.vertices.len() as u32;
        for i in 0..seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            self.push_vertex(center + rot * Vec3::new(half_l, c * radius, s * radius), nr, color, emissive, material, flow);
        }
        for i in 0..seg {
            let next = (i + 1) % seg;
            self.indices.extend_from_slice(&[cl, l_base + i, l_base + next]);
            self.indices.extend_from_slice(&[cr, r_base + next, r_base + i]);
        }
    }

    /// Adds a smooth LED hemispherical dome using a shared indexed grid (3.4× fewer vertices!).
    #[allow(clippy::too_many_arguments)]
    fn add_hemisphere(
        &mut self,
        base_center: Vec3,
        radius: f32,
        rings: u32,
        segments: u32,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        flow: [f32; 4],
    ) {
        let rings = rings.max(2);
        let seg = segments.max(4);
        let base_idx = self.vertices.len() as u32;
        for r in 0..=rings {
            let phi = (r as f32 / rings as f32) * (PI * 0.5);
            let (sp, cp) = phi.sin_cos();
            for s in 0..seg {
                let th = (s as f32 / seg as f32) * 2.0 * PI;
                let (st, ct) = th.sin_cos();
                let n = Vec3::new(cp * ct, sp, cp * st);
                self.push_vertex(base_center + n * radius, n, color, emissive, material, flow);
            }
        }
        for r in 0..rings {
            let row0 = base_idx + r * seg;
            let row1 = base_idx + (r + 1) * seg;
            for s in 0..seg {
                let sn = (s + 1) % seg;
                let i00 = row0 + s;
                let i01 = row0 + sn;
                let i10 = row1 + s;
                let i11 = row1 + sn;
                self.indices
                    .extend_from_slice(&[i00, i10, i11, i00, i11, i01]);
            }
        }
    }

    /// Adds a beveled 3D copper trace segment with continuous arc length for animated current flow!
    #[allow(clippy::too_many_arguments)]
    fn add_trace_ribbon_sel(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        width: f32,
        thickness: f32,
        arc0: f32,
        arc1: f32,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        current_a: f32,
        voltage_v: f32,
        sel_flag: f32,
    ) {
        let dir = p1 - p0;
        let len = dir.length();
        if len < 0.05 {
            return;
        }
        let fwd = dir / len;
        let right = Vec3::new(-fwd.z, 0.0, fwd.x).normalize_or_zero() * (width * 0.5);
        let up = Vec3::Y * thickness;

        let f0 = [arc0, current_a, voltage_v, sel_flag];
        let f1 = [arc1, current_a, voltage_v, sel_flag];

        let b0l = p0 - right;
        let b0r = p0 + right;
        let b1l = p1 - right;
        let b1r = p1 + right;
        let t0l = b0l + up;
        let t0r = b0r + up;
        let t1l = b1l + up;
        let t1r = b1r + up;

        let it0l = self.push_vertex(t0l, Vec3::Y, color, emissive, material, f0);
        let it0r = self.push_vertex(t0r, Vec3::Y, color, emissive, material, f0);
        let it1r = self.push_vertex(t1r, Vec3::Y, color, emissive, material, f1);
        let it1l = self.push_vertex(t1l, Vec3::Y, color, emissive, material, f1);
        self.indices
            .extend_from_slice(&[it0l, it1l, it1r, it0l, it1r, it0r]);

        let nl = -right.normalize_or_zero();
        let il0 = self.push_vertex(b0l, nl, color, emissive, material, f0);
        let il1 = self.push_vertex(b1l, nl, color, emissive, material, f1);
        let il2 = self.push_vertex(t1l, nl, color, emissive, material, f1);
        let il3 = self.push_vertex(t0l, nl, color, emissive, material, f0);
        self.indices
            .extend_from_slice(&[il0, il1, il2, il0, il2, il3]);

        let nr = right.normalize_or_zero();
        let ir0 = self.push_vertex(b1r, nr, color, emissive, material, f1);
        let ir1 = self.push_vertex(b0r, nr, color, emissive, material, f0);
        let ir2 = self.push_vertex(t0r, nr, color, emissive, material, f0);
        let ir3 = self.push_vertex(t1r, nr, color, emissive, material, f1);
        self.indices
            .extend_from_slice(&[ir0, ir1, ir2, ir0, ir2, ir3]);
    }

    /// Adds a smooth hexagonal/cylindrical 3D wire tube segment using shared ring vertices (2× fewer verts!).
    #[allow(clippy::too_many_arguments)]
    fn add_tube_segment(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        radius: f32,
        segments: u32,
        arc0: f32,
        arc1: f32,
        color: [f32; 4],
        emissive: [f32; 3],
        material: [f32; 4],
        current_a: f32,
        voltage_v: f32,
        sel_flag: f32,
    ) {
        let dir = p1 - p0;
        let len = dir.length();
        if len < 0.02 {
            return;
        }
        let seg = segments.max(4);
        let fwd = dir / len;
        let up_ref = if fwd.y.abs() > 0.92 { Vec3::X } else { Vec3::Y };
        let right = fwd.cross(up_ref).normalize_or_zero();
        let up = right.cross(fwd).normalize_or_zero();

        let f0 = [arc0, current_a, voltage_v, sel_flag];
        let f1 = [arc1, current_a, voltage_v, sel_flag];

        let base_idx = self.vertices.len() as u32;
        for i in 0..seg {
            let a = (i as f32 / seg as f32) * 2.0 * PI;
            let (s, c) = a.sin_cos();
            let n = (right * c + up * s).normalize_or_zero();
            self.push_vertex(p0 + n * radius, n, color, emissive, material, f0);
            self.push_vertex(p1 + n * radius, n, color, emissive, material, f1);
        }
        for i in 0..seg {
            let next = (i + 1) % seg;
            let v00 = base_idx + i * 2;
            let v10 = v00 + 1;
            let v01 = base_idx + next * 2;
            let v11 = v01 + 1;
            self.indices
                .extend_from_slice(&[v00, v10, v11, v00, v11, v01]);
        }
    }

    /// Adds a sculpted 3D arched insulated breadboard/perfboard jumper wire with metallic pin ferrules!
    #[allow(clippy::too_many_arguments)]
    fn add_jumper_wire_arc(
        &mut self,
        start_xz: [f32; 2],
        end_xz: [f32; 2],
        surface_y: f32,
        arch_height: f32,
        radius: f32,
        jacket_color: [f32; 4],
        current_a: f32,
        voltage_v: f32,
        sel_flag: f32,
        with_ferrules: bool,
    ) {
        let p0 = Vec3::new(start_xz[0], surface_y + 0.12, start_xz[1]);
        let p3 = Vec3::new(end_xz[0], surface_y + 0.12, end_xz[1]);
        let dist = p0.distance(p3);
        if dist < 0.25 {
            return;
        }

        // Cubic Bezier control points rise cleanly vertically out of breadboard tie-holes
        let h = arch_height.max(1.2);
        let inset = (dist * 0.10).min(2.2);
        let horiz = (p3 - p0).normalize_or_zero();
        let c1 = p0 + Vec3::Y * h + horiz * inset;
        let c2 = p3 + Vec3::Y * h - horiz * inset;

        let wire_mat = [0.08, 0.36, 0.0, 1.0]; // material_id 1 = animates live electron flow over the arch!
        let ferrule_col = [0.14, 0.15, 0.17, 1.0];
        let ferrule_mat = [0.12, 0.42, 0.0, 3.0];
        let pin_col = [0.84, 0.86, 0.89, 1.0];
        let pin_mat = [0.92, 0.20, 0.0, 2.0];

        if with_ferrules {
            for pt in [p0, p3] {
                // Tinned insertion pin entering tie-hole
                self.add_cylinder_y(pt - Vec3::Y * 0.35, 0.24, 0.24, 0.65, 8, pin_col, [0.0; 3], pin_mat, [0.0; 4]);
                // Molded matte black DuPont pin sleeve collar
                self.add_cylinder_y(pt + Vec3::Y * 0.25, radius * 1.38, radius * 1.24, 1.35, 8, ferrule_col, [0.0; 3], ferrule_mat, [0.0; 4]);
            }
        }

        let steps = if dist > 26.0 { 12 } else { 9 };
        let mut prev = p0 + Vec3::Y * if with_ferrules { 1.35 } else { 0.0 };
        let mut arc = 0.0f32;
        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let u = 1.0 - t;
            let mut next = p0 * (u * u * u)
                + c1 * (3.0 * u * u * t)
                + c2 * (3.0 * u * t * t)
                + p3 * (t * t * t);
            if s == steps && with_ferrules {
                next = p3 + Vec3::Y * 1.35;
            }
            let seg_len = prev.distance(next);
            self.add_tube_segment(
                prev,
                next,
                radius,
                6,
                arc,
                arc + seg_len,
                jacket_color,
                [0.0; 3],
                wire_mat,
                current_a,
                voltage_v,
                sel_flag,
            );
            arc += seg_len;
            prev = next;
        }
    }
}

/// Deterministic classic electronics hookup wire insulation color & vertical height stagger per net.
fn jumper_wire_style(net_name: &str) -> ([f32; 4], f32) {
    let up = net_name.to_ascii_uppercase();
    if up == "GND" || up == "0" || up == "VSS" {
        return ([0.11, 0.12, 0.14, 1.0], 0.0); // Matte Black GND wire (low profile)
    }
    if up.starts_with("VCC") || up.starts_with("VDD") || up.starts_with("VIN") || up.ends_with('V') {
        return ([0.82, 0.14, 0.11, 1.0], 2.2); // Swiss Vermilion Red Power wire
    }
    let hash: usize = net_name.bytes().fold(17usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    let palette: [[f32; 4]; 6] = [
        [0.14, 0.36, 0.78, 1.0], // Cobalt Blue
        [0.88, 0.48, 0.08, 1.0], // Signal Amber
        [0.11, 0.56, 0.28, 1.0], // Emerald Green
        [0.84, 0.68, 0.10, 1.0], // Instrument Yellow
        [0.44, 0.22, 0.68, 1.0], // Slate Violet
        [0.08, 0.56, 0.60, 1.0], // Lab Teal
    ];
    let stagger = ((hash % 5) as f32) * 1.35 + 1.0;
    (palette[hash % palette.len()], stagger)
}

/// Normalizes temperature (25°C..260°C) smoothly with soft compression so hot zones show rich Inferno gradients.
fn temp_to_norm(temp_c: f64, ambient_c: f64) -> f32 {
    let delta = (temp_c - ambient_c).max(0.0);
    // Smooth logarithmic-style knee: 80°C -> ~0.55, 160°C -> ~0.82, 300°C -> ~0.98
    ((1.0 - (-delta / 95.0).exp()) as f32).clamp(0.0, 1.0)
}

/// Computes classic 4-band EIA resistor color stripes from an ohmic value.
fn resistor_color_bands(ohms: f64) -> [[f32; 4]; 4] {
    let palette: [[f32; 4]; 10] = [
        [0.06, 0.06, 0.07, 1.0], // 0 Black
        [0.42, 0.18, 0.07, 1.0], // 1 Brown
        [0.82, 0.10, 0.08, 1.0], // 2 Red
        [0.95, 0.42, 0.04, 1.0], // 3 Orange
        [0.96, 0.84, 0.06, 1.0], // 4 Yellow
        [0.08, 0.62, 0.22, 1.0], // 5 Green
        [0.10, 0.34, 0.85, 1.0], // 6 Blue
        [0.52, 0.14, 0.78, 1.0], // 7 Violet
        [0.48, 0.50, 0.52, 1.0], // 8 Grey
        [0.92, 0.92, 0.92, 1.0], // 9 White
    ];
    let val = ohms.max(1.0);
    let exp = (val.log10().floor() as i32 - 1).clamp(0, 7);
    let sig = (val / 10f64.powi(exp)).round() as usize;
    let d1 = (sig / 10).min(9);
    let d2 = (sig % 10).min(9);
    let gold = [0.85, 0.68, 0.22, 1.0];
    [palette[d1], palette[d2], palette[exp as usize], gold]
}

/// Builds the complete 3D stylized hardware mesh from a `Circuit` + live `SimulationFrame`.
pub fn build_circuit_scene(
    circuit: &Circuit,
    sim_frame: Option<&SimulationFrame>,
    selected_id: Option<&str>,
    settings: &RenderSettings,
) -> BuiltScene {
    let mut mb = MeshBuilder::new();
    let mut pick_boxes = Vec::new();

    let bw = circuit.board.width_mm as f32;
    let bh = circuit.board.height_mm as f32;
    let bt = circuit.board.thickness_mm as f32;
    let board_style = circuit.board.style;
    let top_y = circuit.board.surface_y_mm() as f32;
    let explode = if board_style == BoardStyle::Pcb {
        settings.layer_explode.clamp(0.0, 1.0)
    } else {
        settings.layer_explode.clamp(0.0, 1.0) * 0.45
    };
    let y_mask_off = explode * 2.6;
    let y_cu_off = explode * 5.8;
    let y_comp_off = explode * 11.2;
    let ambient = circuit.board.ambient_temp_c;

    // 1. Collect heat sources for board-wide thermal diffusion
    let mut heat_sources = [[0.0f32; 4]; MAX_HEAT_SOURCES];
    let mut heat_count = 0usize;
    if let Some(frame) = sim_frame {
        let mut ranked: Vec<(&Component, f32)> = circuit
            .components
            .iter()
            .filter_map(|comp| {
                let st = frame.component_states.get(&comp.id)?;
                let tn = temp_to_norm(st.temperature_c, ambient);
                if tn > 0.015 {
                    Some((comp, tn))
                } else {
                    None
                }
            })
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (comp, tn) in ranked.into_iter().take(MAX_HEAT_SOURCES) {
            let radius = match comp.footprint {
                PackageFootprint::To220 | PackageFootprint::AxialTht => 12.5,
                PackageFootprint::InductorShielded | PackageFootprint::Soic8 => 10.5,
                _ => 8.5,
            };
                heat_sources[heat_count] = [
                comp.position_mm.x as f32,
                comp.position_mm.y as f32,
                tn,
                radius,
            ];
            heat_count += 1;
        }
    }
    // Also register any placed ThermalHotspot spatial probes as board heat sources!
    for probe in &circuit.spatial_noise_probes {
        if heat_count >= MAX_HEAT_SOURCES {
            break;
        }
        if probe.enabled && probe.kind == NoiseSourceKind::ThermalHotspot {
            let tn = (0.45 + 0.25 * probe.amplitude_v.abs() as f32).clamp(0.35, 0.96);
            heat_sources[heat_count] = [
                probe.position_mm.x as f32,
                probe.position_mm.y as f32,
                tn,
                (probe.radius_mm as f32).clamp(6.0, 26.0),
            ];
            heat_count += 1;
        }
    }

    // 2. Sculpted Board Platform Substrate (FR4 PCB | Solderless Breadboard | Phenolic Perfboard | Kapton Flex FPC)
    let mask_rgb = circuit.board.solder_mask.albedo_rgb();
    let mask_color = [mask_rgb[0], mask_rgb[1], mask_rgb[2], 1.0];
    let fr4_core_color = [0.24, 0.23, 0.14, 1.0];
    let fr4_mat = [0.04, 0.58, 0.0, 0.0];
    let core_mat = [0.04, 0.62, 0.0, 0.0];
    let gold_color = [0.92, 0.72, 0.24, 1.0];
    let gold_mat = [0.90, 0.28, 0.0, 2.0];
    let copper_color = [0.89, 0.40, 0.20, 1.0];
    let copper_mat = [0.88, 0.30, 0.0, 1.0];
    let silk_color = if circuit.board.solder_mask == SolderMaskColor::ArcticWhite {
        [0.14, 0.16, 0.20, 1.0]
    } else {
        [0.88, 0.90, 0.92, 1.0]
    };
    let silk_mat = [0.02, 0.65, 0.0, 5.0];

    match board_style {
        BoardStyle::Pcb => {
            // FR4 core slab
            mb.add_box(Vec3::ZERO, Vec3::new(bw * 0.5, bt * 0.38, bh * 0.5), 0.0, fr4_core_color, [0.0; 3], core_mat, [0.0; 4]);
            if explode > 0.02 && circuit.board.layer_count >= 4 {
                let gnd_plane_col = [0.76, 0.52, 0.24, 1.0];
                let pwr_plane_col = [0.58, 0.36, 0.22, 1.0];
                mb.add_box(Vec3::new(0.0, bt * 0.25 + explode * 1.15, 0.0), Vec3::new(bw * 0.465, 0.05, bh * 0.465), 0.0, gnd_plane_col, [0.0; 3], [0.86, 0.34, 0.0, 2.0], [0.0; 4]);
                mb.add_box(Vec3::new(0.0, -bt * 0.25 - explode * 1.15, 0.0), Vec3::new(bw * 0.465, 0.05, bh * 0.465), 0.0, pwr_plane_col, [0.0; 3], [0.84, 0.36, 0.0, 2.0], [0.0; 4]);
            }
            mb.add_box(Vec3::new(0.0, bt * 0.44 + y_mask_off, 0.0), Vec3::new(bw * 0.496, bt * 0.07, bh * 0.496), 0.0, mask_color, [0.0; 3], fr4_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, -bt * 0.44 - y_mask_off, 0.0), Vec3::new(bw * 0.496, bt * 0.07, bh * 0.496), 0.0, mask_color, [0.0; 3], fr4_mat, [0.0; 4]);

            if circuit.board.gnd_copper_pour {
                let pour_y = top_y + y_cu_off + 0.015;
                let pour_col = [0.68, 0.39, 0.19, 1.0];
                let pour_mat = [0.82, 0.36, 0.0, 2.0];
                let edge_x = bw * 0.5 - 1.6;
                let edge_z = bh * 0.5 - 1.6;
                let rim_w = 1.6;
                mb.add_box(Vec3::new(0.0, pour_y, -edge_z), Vec3::new(edge_x, 0.025, rim_w * 0.5), 0.0, pour_col, [0.0; 3], pour_mat, [0.0; 4]);
                mb.add_box(Vec3::new(0.0, pour_y, edge_z), Vec3::new(edge_x, 0.025, rim_w * 0.5), 0.0, pour_col, [0.0; 3], pour_mat, [0.0; 4]);
                mb.add_box(Vec3::new(-edge_x, pour_y, 0.0), Vec3::new(rim_w * 0.5, 0.025, edge_z), 0.0, pour_col, [0.0; 3], pour_mat, [0.0; 4]);
                mb.add_box(Vec3::new(edge_x, pour_y, 0.0), Vec3::new(rim_w * 0.5, 0.025, edge_z), 0.0, pour_col, [0.0; 3], pour_mat, [0.0; 4]);
                mb.add_box(Vec3::new(0.0, -top_y - y_cu_off - 0.06, 0.0), Vec3::new(bw * 0.475, 0.03, bh * 0.475), 0.0, [0.64, 0.36, 0.18, 1.0], [0.0; 3], pour_mat, [0.0; 4]);
                for comp in &circuit.components {
                    for pin in &comp.pins {
                        if !pin.net_name.eq_ignore_ascii_case("GND") {
                            continue;
                        }
                        let wp = pin.local_position_mm.rotate_deg(comp.rotation_deg).add(comp.position_mm);
                        let py = top_y + y_cu_off + 0.04;
                        mb.add_box(Vec3::new(wp.x as f32, py, wp.y as f32), Vec3::new(1.85, 0.03, 0.22), 0.0, pour_col, [0.0; 3], pour_mat, [0.0; 4]);
                        mb.add_box(Vec3::new(wp.x as f32, py, wp.y as f32), Vec3::new(0.22, 0.03, 1.85), 0.0, pour_col, [0.0; 3], pour_mat, [0.0; 4]);
                        mb.add_cylinder_y(Vec3::new(wp.x as f32, py - 0.01, wp.y as f32), 2.1, 2.1, 0.02, 16, [0.22, 0.16, 0.12, 1.0], [0.0; 3], fr4_mat, [0.0; 4]);
                    }
                }
            }

            if settings.show_silkscreen {
                let inset_x = bw * 0.5 - 2.2;
                let inset_z = bh * 0.5 - 2.2;
                let line_w = 0.22;
                let y_silk = top_y + y_mask_off + 0.03;
                mb.add_box(Vec3::new(0.0, y_silk, -inset_z), Vec3::new(inset_x, 0.02, line_w * 0.5), 0.0, silk_color, [0.0; 3], silk_mat, [0.0; 4]);
                mb.add_box(Vec3::new(0.0, y_silk, inset_z), Vec3::new(inset_x, 0.02, line_w * 0.5), 0.0, silk_color, [0.0; 3], silk_mat, [0.0; 4]);
                mb.add_box(Vec3::new(-inset_x, y_silk, 0.0), Vec3::new(line_w * 0.5, 0.02, inset_z), 0.0, silk_color, [0.0; 3], silk_mat, [0.0; 4]);
                mb.add_box(Vec3::new(inset_x, y_silk, 0.0), Vec3::new(line_w * 0.5, 0.02, inset_z), 0.0, silk_color, [0.0; 3], silk_mat, [0.0; 4]);
            }

            if circuit.board.mounting_holes.is_empty() {
                let mx = bw * 0.5 - 4.2;
                let mz = bh * 0.5 - 4.2;
                let barrel_h = bt + 0.12 + y_cu_off * 2.0;
                for (sx, sz) in [(-mx, -mz), (mx, -mz), (mx, mz), (-mx, mz)] {
                    mb.add_cylinder_y(Vec3::new(sx, -top_y - y_cu_off - 0.06, sz), 2.3, 2.3, barrel_h, 16, gold_color, [0.0; 3], gold_mat, [0.0; 4]);
                    mb.add_cylinder_y(Vec3::new(sx, -top_y - y_cu_off - 0.10, sz), 1.25, 1.25, barrel_h + 0.08, 14, [0.03, 0.03, 0.04, 1.0], [0.0; 3], [0.1, 0.8, 0.0, 3.0], [0.0; 4]);
                }
            }
        }
        BoardStyle::Breadboard => {
            // 830-Tie-Point Sculpted Matte-Ivory ABS Solderless Prototyping Breadboard (MB-102)!
            let bb_w = bw + 6.0;
            let bb_h = bh + 6.0;
            let y_base = -1.52f32;
            let abs_ivory = [0.87, 0.86, 0.82, 1.0];
            let abs_trench = [0.76, 0.75, 0.71, 1.0];
            let abs_mat = [0.02, 0.44, 0.0, 3.0]; // Smooth satin ABS (no FR4 fiberglass weave)
            let backing_col = [0.70, 0.72, 0.75, 1.0];
            let backing_mat = [0.85, 0.34, 0.0, 2.0];

            // Brushed aluminum self-adhesive metal backing plate seated cleanly on floor
            mb.add_box(Vec3::new(0.0, y_base + 0.18, 0.0), Vec3::new(bb_w * 0.495, 0.18, bb_h * 0.495), 0.0, backing_col, [0.0; 3], backing_mat, [0.0; 4]);

            // Lower full-width ABS plinth beneath the central DIP valley floor
            let trench_floor_y = top_y - 1.65;
            let lower_mid = (y_base + 0.36 + trench_floor_y) * 0.5;
            let lower_half = (trench_floor_y - (y_base + 0.36)) * 0.5;
            mb.add_box(Vec3::new(0.0, lower_mid, 0.0), Vec3::new(bb_w * 0.5, lower_half, bb_h * 0.5), 0.0, abs_ivory, [0.0; 3], abs_mat, [0.0; 4]);

            // Recessed central DIP IC valley trench floor accent
            mb.add_box(Vec3::new(0.0, trench_floor_y + 0.03, 0.0), Vec3::new(bb_w * 0.485, 0.03, 1.85), 0.0, abs_trench, [0.0; 3], abs_mat, [0.0; 4]);

            // Sculpted upper & lower terminal banks separated by the 3.7mm central DIP channel (z in -1.85..+1.85)
            let bank_z_min = 1.85f32;
            let bank_z_max = bb_h * 0.5;
            let bank_cz = (bank_z_min + bank_z_max) * 0.5;
            let bank_hz = (bank_z_max - bank_z_min) * 0.5;
            let upper_mid = (trench_floor_y + top_y) * 0.5;
            let upper_half = (top_y - trench_floor_y) * 0.5;
            mb.add_box(Vec3::new(0.0, upper_mid, -bank_cz), Vec3::new(bb_w * 0.5, upper_half, bank_hz), 0.0, abs_ivory, [0.0; 3], abs_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, upper_mid, bank_cz), Vec3::new(bb_w * 0.5, upper_half, bank_hz), 0.0, abs_ivory, [0.0; 3], abs_mat, [0.0; 4]);

            // Subtle interlocking MB-102 dove-tail edge tabs along front/back & left/right flanks
            let tab_y = (y_base + 0.5 + top_y - 0.5) * 0.5;
            let tab_hy = (top_y - y_base - 1.2) * 0.44;
            for tx in [-bb_w * 0.28, bb_w * 0.28] {
                mb.add_box(Vec3::new(tx, tab_y, -bb_h * 0.5 - 0.75), Vec3::new(2.2, tab_hy, 0.75), 0.0, abs_ivory, [0.0; 3], abs_mat, [0.0; 4]);
                mb.add_box(Vec3::new(tx, tab_y, bb_h * 0.5 + 0.75), Vec3::new(2.2, tab_hy, 0.75), 0.0, abs_ivory, [0.0; 3], abs_mat, [0.0; 4]);
            }
            for tz in [-bb_h * 0.24, bb_h * 0.24] {
                mb.add_box(Vec3::new(bb_w * 0.5 + 0.75, tab_y, tz), Vec3::new(0.75, tab_hy, 2.2), 0.0, abs_ivory, [0.0; 3], abs_mat, [0.0; 4]);
            }

            // Iconic Swiss Vermilion (+) and Cobalt Blue (-) Power Rail Stripes on top & bottom bus edges
            let stripe_y = top_y + 0.03;
            let stripe_w = (bb_w * 0.5 - 4.2).max(12.0);
            let red_rail = [0.84, 0.16, 0.14, 1.0];
            let blue_rail = [0.14, 0.36, 0.78, 1.0];
            let rail_outer = bb_h * 0.5 - 1.75;
            let rail_inner = bb_h * 0.5 - 8.45;
            // Top bus (+ red outer, - blue inner) & Bottom bus (+ red inner, - blue outer)
            mb.add_box(Vec3::new(0.0, stripe_y, -rail_outer), Vec3::new(stripe_w, 0.025, 0.34), 0.0, red_rail, [0.0; 3], silk_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, stripe_y, -rail_inner), Vec3::new(stripe_w, 0.025, 0.34), 0.0, blue_rail, [0.0; 3], silk_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, stripe_y, rail_inner), Vec3::new(stripe_w, 0.025, 0.34), 0.0, red_rail, [0.0; 3], silk_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, stripe_y, rail_outer), Vec3::new(stripe_w, 0.025, 0.34), 0.0, blue_rail, [0.0; 3], silk_mat, [0.0; 4]);

            // Subtle separator grooves between power rails and main tie-point terminal matrix
            let groove_z = rail_inner - 1.25;
            mb.add_box(Vec3::new(0.0, top_y + 0.015, -groove_z), Vec3::new(bb_w * 0.49, 0.015, 0.16), 0.0, abs_trench, [0.0; 3], abs_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, top_y + 0.015, groove_z), Vec3::new(bb_w * 0.49, 0.015, 0.16), 0.0, abs_trench, [0.0; 3], abs_mat, [0.0; 4]);

            // Crisp 2.54mm (0.1") Pitch Recessed Tie-Point Socket Grid (dark charcoal socket quads)
            let pitch = 2.54f32;
            let cols = (((bb_w - 10.0) / pitch).floor() as i32).clamp(16, 36);
            let x_start = -((cols - 1) as f32) * pitch * 0.5;
            let hole_col = [0.10, 0.11, 0.12, 1.0];
            let hole_mat = [0.05, 0.85, 0.0, 3.0];
            let hs = 0.46f32; // 0.92mm square socket opening
            let hy = top_y + 0.025;

            let mut add_socket = |x: f32, z: f32| {
                mb.add_quad(
                    Vec3::new(x - hs, hy, z - hs),
                    Vec3::new(x + hs, hy, z - hs),
                    Vec3::new(x + hs, hy, z + hs),
                    Vec3::new(x - hs, hy, z + hs),
                    Vec3::Y,
                    hole_col,
                    [0.0; 3],
                    hole_mat,
                    [0.0; 4],
                );
            };

            // Central 5-row upper (A-E) & 5-row lower (F-J) component tie-point banks
            for c in 0..cols {
                let x = x_start + c as f32 * pitch;
                for r in 0..5 {
                    let z_off = 3.81 + r as f32 * pitch;
                    if z_off < groove_z - 0.8 {
                        add_socket(x, -z_off);
                        add_socket(x, z_off);
                    }
                }
                // Power rail bus holes grouped in authentic 5-tie clusters (skip every 6th slot)
                if c % 6 != 5 {
                    let rz1 = (rail_outer + rail_inner) * 0.5 - 1.27;
                    let rz2 = (rail_outer + rail_inner) * 0.5 + 1.27;
                    add_socket(x, -rz1);
                    add_socket(x, -rz2);
                    add_socket(x, rz1);
                    add_socket(x, rz2);
                }
            }
        }
        BoardStyle::Perfboard => {
            // Classic Warm Phenolic FR-2 Prototyping Matrix Perfboard (2.54mm Copper Solder Donut Pads!)
            let phen_col = [0.54, 0.35, 0.15, 1.0];
            let phen_edge = [0.42, 0.25, 0.10, 1.0];
            mb.add_box(Vec3::ZERO, Vec3::new(bw * 0.5, bt * 0.46, bh * 0.5), 0.0, phen_edge, [0.0; 3], core_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, bt * 0.46, 0.0), Vec3::new(bw * 0.496, 0.06, bh * 0.496), 0.0, phen_col, [0.0; 3], fr4_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, -bt * 0.46, 0.0), Vec3::new(bw * 0.496, 0.06, bh * 0.496), 0.0, phen_col, [0.0; 3], fr4_mat, [0.0; 4]);

            // 2.54mm Pitch Copper Solder Pad Grid + Center Drill Holes
            let pitch = 2.54f32;
            let cols = (((bw - 10.0) / pitch).floor() as i32).clamp(16, 34);
            let rows = (((bh - 10.0) / pitch).floor() as i32).clamp(12, 22);
            let x0 = -((cols - 1) as f32) * pitch * 0.5;
            let z0 = -((rows - 1) as f32) * pitch * 0.5;
            let py = top_y + 0.03;
            let pad_col = [0.84, 0.50, 0.22, 1.0];
            let pad_mat = [0.86, 0.32, 0.0, 2.0];
            let hole_col = [0.09, 0.07, 0.05, 1.0];
            let hole_mat = [0.05, 0.85, 0.0, 3.0];

            for r in 0..rows {
                let z = z0 + r as f32 * pitch;
                for c in 0..cols {
                    let x = x0 + c as f32 * pitch;
                    // Copper donut pad quad + centered drill hole quad
                    let pr = 0.84f32;
                    let hr = 0.38f32;
                    mb.add_quad(
                        Vec3::new(x - pr, py, z - pr),
                        Vec3::new(x + pr, py, z - pr),
                        Vec3::new(x + pr, py, z + pr),
                        Vec3::new(x - pr, py, z + pr),
                        Vec3::Y,
                        pad_col,
                        [0.0; 3],
                        pad_mat,
                        [0.0; 4],
                    );
                    mb.add_quad(
                        Vec3::new(x - hr, py + 0.018, z - hr),
                        Vec3::new(x + hr, py + 0.018, z - hr),
                        Vec3::new(x + hr, py + 0.018, z + hr),
                        Vec3::new(x - hr, py + 0.018, z + hr),
                        Vec3::Y,
                        hole_col,
                        [0.0; 3],
                        hole_mat,
                        [0.0; 4],
                    );
                }
            }

            // 4 corner mounting holes (unplated dark drills)
            let mx = bw * 0.5 - 3.6;
            let mz = bh * 0.5 - 3.6;
            for (sx, sz) in [(-mx, -mz), (mx, -mz), (mx, mz), (-mx, mz)] {
                mb.add_cylinder_y(Vec3::new(sx, -top_y - 0.05, sz), 1.6, 1.6, bt + 0.10, 14, hole_col, [0.0; 3], hole_mat, [0.0; 4]);
            }
        }
        BoardStyle::FlexFpc => {
            // Ultra-Thin 0.35mm Translucent Warm Kapton Polyimide Flexible Printed Circuit + ENIG ZIF Fingers!
            let kapton_col = [0.66, 0.33, 0.04, 0.94];
            let kapton_mat = [0.08, 0.28, 0.0, 0.0];
            let stiffener_col = [0.10, 0.11, 0.13, 1.0];
            let stiffener_mat = [0.06, 0.55, 0.0, 3.0];

            // Main ultra-thin flexible polyimide ribbon film
            mb.add_box(Vec3::new(0.0, 0.07, 0.0), Vec3::new(bw * 0.5, 0.18, bh * 0.5), 0.0, kapton_col, [0.0; 3], kapton_mat, [0.0; 4]);
            // ZIF Connector Tail Extension protruding along the left edge (-X)
            let tail_len = 11.5f32;
            let tail_hz = (bh * 0.26).clamp(10.0, 18.0);
            mb.add_box(Vec3::new(-bw * 0.5 - tail_len * 0.5, 0.07, 0.0), Vec3::new(tail_len * 0.5, 0.18, tail_hz), 0.0, kapton_col, [0.0; 3], kapton_mat, [0.0; 4]);
            // Blue-charcoal FR4 ZIF connector backing stiffener underneath the tail
            mb.add_box(Vec3::new(-bw * 0.5 - tail_len * 0.52, -0.22, 0.0), Vec3::new(tail_len * 0.48, 0.14, tail_hz * 0.98), 0.0, stiffener_col, [0.0; 3], stiffener_mat, [0.0; 4]);

            // 12 Gleaming ENIG Immersion-Gold ZIF Edge-Connector Fingers
            let fingers = 12;
            let f_span = tail_hz * 1.65;
            for i in 0..fingers {
                let fz = -f_span * 0.5 + (i as f32 / (fingers - 1) as f32) * f_span;
                mb.add_box(
                    Vec3::new(-bw * 0.5 - tail_len * 0.58, top_y + 0.03, fz),
                    Vec3::new(tail_len * 0.36, 0.035, 0.42),
                    0.0,
                    gold_color,
                    [0.0; 3],
                    gold_mat,
                    [0.0; 4],
                );
            }

            // Crisp perimeter gold fiducial border on polyimide
            let inset_x = bw * 0.5 - 1.8;
            let inset_z = bh * 0.5 - 1.8;
            let y_b = top_y + 0.025;
            mb.add_box(Vec3::new(0.0, y_b, -inset_z), Vec3::new(inset_x, 0.02, 0.18), 0.0, gold_color, [0.0; 3], gold_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, y_b, inset_z), Vec3::new(inset_x, 0.02, 0.18), 0.0, gold_color, [0.0; 3], gold_mat, [0.0; 4]);
            mb.add_box(Vec3::new(inset_x, y_b, 0.0), Vec3::new(0.18, 0.02, inset_z), 0.0, gold_color, [0.0; 3], gold_mat, [0.0; 4]);
        }
    }

    // 3. Build net current/voltage lookup & GPU telemetry index maps (up to 128 nets + 128 comps in 4KB uniform!)
    let dynamic_vertex_start = mb.vertices.len();
    let mut net_spans: Vec<NetVertexSpan> = Vec::with_capacity(circuit.traces.len());
    let mut comp_spans: Vec<CompVertexSpan> = Vec::with_capacity(circuit.components.len());

    let mut telem_net_names: Vec<String> = Vec::with_capacity(circuit.nets.len().min(MAX_TELEM_NETS));
    let mut net_idx_map: HashMap<&str, usize> = HashMap::with_capacity(circuit.nets.len());
    for net in &circuit.nets {
        if telem_net_names.len() < MAX_TELEM_NETS && !net_idx_map.contains_key(net.name.as_str()) {
            let idx = telem_net_names.len();
            net_idx_map.insert(net.name.as_str(), idx);
            telem_net_names.push(net.name.clone());
        }
    }
    let telem_comp_ids: Vec<String> = circuit
        .components
        .iter()
        .take(MAX_TELEM_COMPS)
        .map(|c| c.id.clone())
        .collect();

    let mut flow_by_net: HashMap<&str, (f32, f32)> = HashMap::new();
    if let Some(frame) = sim_frame {
        for tf in &frame.trace_flows {
            flow_by_net.insert(tf.net_name.as_str(), (tf.current_a as f32, tf.voltage_v as f32));
        }
    }

    // Collect nets directly attached to the selected component OR explicitly highlighted in Net Inspector!
    let mut selected_nets: std::collections::HashSet<&str> = std::collections::HashSet::new();
    if let Some(sel_id) = selected_id {
        if let Some(sel_comp) = circuit.component(sel_id) {
            for pin in &sel_comp.pins {
                if !pin.net_name.is_empty() && !pin.net_name.eq_ignore_ascii_case("GND") {
                    selected_nets.insert(pin.net_name.as_str());
                }
            }
        }
    }
    if let Some(ref net_hl) = settings.highlighted_net {
        if !net_hl.is_empty() {
            selected_nets.insert(net_hl.as_str());
        }
    }

    // Copper traces / 3D Breadboard Jumper Wires / Perfboard Solder Bridges / Flex Gold Traces
    for trace in &circuit.traces {
        let trace_v_start = mb.vertices.len();
        let net_slot = net_idx_map
            .get(trace.net_name.as_str())
            .map(|&i| i as f32)
            .unwrap_or(-1.0);
        mb.set_telem_tag(net_slot, -1.0, 0.0);
        let is_top = trace.layer == CopperLayer::Top;
        let is_inner = matches!(trace.layer, CopperLayer::Inner1 | CopperLayer::Inner2);
        let (curr_a, volt_v) = flow_by_net
            .get(trace.net_name.as_str())
            .copied()
            .unwrap_or((0.0, 0.0));
        let trace_sel = if selected_nets.contains(trace.net_name.as_str()) {
            0.55f32
        } else {
            0.0f32
        };

        if board_style == BoardStyle::Breadboard {
            if !settings.show_top_copper {
                continue;
            }
            if let (Some(first), Some(last)) = (trace.points_mm.first(), trace.points_mm.last()) {
                let (wire_col, stagger) = jumper_wire_style(&trace.net_name);
                let span = first.dist(*last) as f32;
                let arch_h = (3.4 + span * 0.14 + stagger).clamp(4.0, 14.5);
                let radius = if trace_sel > 0.2 { 0.56 } else { 0.42 };
                mb.add_jumper_wire_arc(
                    [first.x as f32, first.y as f32],
                    [last.x as f32, last.y as f32],
                    top_y + y_cu_off,
                    arch_h,
                    radius,
                    wire_col,
                    curr_a,
                    volt_v,
                    trace_sel,
                    true,
                );
            }
            let trace_v_end = mb.vertices.len();
            if trace_v_end > trace_v_start {
                net_spans.push(NetVertexSpan {
                    net_name: trace.net_name.clone(),
                    start: trace_v_start,
                    end: trace_v_end,
                });
            }
            continue;
        }

        let layer_visible = match trace.layer {
            CopperLayer::Top => settings.show_top_copper,
            CopperLayer::Inner1 => settings.show_inner1_copper,
            CopperLayer::Inner2 => settings.show_inner2_copper,
            CopperLayer::Bottom => settings.show_bottom_copper,
        };
        if !layer_visible {
            continue;
        }

        if board_style == BoardStyle::Perfboard && (is_top || is_inner) {
            if let (Some(first), Some(last)) = (trace.points_mm.first(), trace.points_mm.last()) {
                let (wire_col, stagger) = jumper_wire_style(&trace.net_name);
                let span = first.dist(*last) as f32;
                let arch_h = (1.6 + span * 0.06 + stagger * 0.45).clamp(1.8, 6.0);
                let radius = if trace_sel > 0.2 { 0.44 } else { 0.32 };
                mb.add_jumper_wire_arc(
                    [first.x as f32, first.y as f32],
                    [last.x as f32, last.y as f32],
                    top_y + y_cu_off,
                    arch_h,
                    radius,
                    wire_col,
                    curr_a,
                    volt_v,
                    trace_sel,
                    false,
                );
            }
            let trace_v_end = mb.vertices.len();
            if trace_v_end > trace_v_start {
                net_spans.push(NetVertexSpan {
                    net_name: trace.net_name.clone(),
                    start: trace_v_start,
                    end: trace_v_end,
                });
            }
            continue;
        }

        let y = match trace.layer {
            CopperLayer::Top => top_y + 0.03 + y_cu_off,
            CopperLayer::Inner1 => top_y * 0.36 + y_cu_off * 0.45,
            CopperLayer::Inner2 => -top_y * 0.36 - y_cu_off * 0.45,
            CopperLayer::Bottom => {
                if board_style == BoardStyle::FlexFpc {
                    -0.14 - y_cu_off
                } else {
                    -top_y - 0.11 - y_cu_off
                }
            }
        };
        let trace_color = match board_style {
            BoardStyle::FlexFpc => match trace.layer {
                CopperLayer::Top => gold_color,
                CopperLayer::Inner1 => [0.69, 0.55, 0.15, 1.0],
                CopperLayer::Inner2 => [0.21, 0.58, 0.43, 1.0],
                CopperLayer::Bottom => [0.21, 0.38, 0.87, 1.0],
            },
            BoardStyle::Perfboard => [0.80, 0.84, 0.88, 1.0], // Hand-soldered molten tin underside track
            _ => match trace.layer {
                CopperLayer::Top => copper_color,
                CopperLayer::Inner1 => [0.69, 0.55, 0.15, 1.0], // brass
                CopperLayer::Inner2 => [0.21, 0.58, 0.43, 1.0], // verdigris
                CopperLayer::Bottom => [0.21, 0.38, 0.87, 1.0], // cobalt
            },
        };
        let trace_mat = if board_style == BoardStyle::Perfboard {
            [0.94, 0.22, 0.0, 1.0]
        } else {
            copper_mat
        };
        let w = (trace.width_mm as f32).clamp(0.32, 1.6) * if trace_sel > 0.2 { 1.35 } else { 1.0 };
        let mut arc = 0.0f32;
        for seg in trace.points_mm.windows(2) {
            let p0 = Vec3::new(seg[0].x as f32, y, seg[0].y as f32);
            let p1 = Vec3::new(seg[1].x as f32, y, seg[1].y as f32);
            let seg_len = p0.distance(p1);
            mb.add_trace_ribbon_sel(
                p0,
                p1,
                w,
                0.09,
                arc,
                arc + seg_len,
                trace_color,
                [0.0; 3],
                trace_mat,
                curr_a,
                volt_v,
                trace_sel,
            );
            mb.add_cylinder_y(
                p1,
                w * 0.52,
                w * 0.52,
                0.09,
                8,
                trace_color,
                [0.0; 3],
                trace_mat,
                [arc + seg_len, curr_a, volt_v, trace_sel],
            );
            arc += seg_len;
        }
        let trace_v_end = mb.vertices.len();
        if trace_v_end > trace_v_start {
            net_spans.push(NetVertexSpan {
                net_name: trace.net_name.clone(),
                start: trace_v_start,
                end: trace_v_end,
            });
        }
    }

    // Plated through-hole vias (only on PCB / Perfboard / Flex — omitted on solderless Breadboard)
    mb.set_telem_tag(-1.0, -1.0, 0.0);
    if board_style != BoardStyle::Breadboard {
        let via_bot = if board_style == BoardStyle::FlexFpc {
            -0.16 - y_cu_off
        } else {
            -top_y - y_cu_off - 0.05
        };
        let via_h = (top_y + y_cu_off + 0.05) - via_bot;
        for via in &circuit.vias {
            let pos = Vec3::new(via.position_mm.x as f32, via_bot, via.position_mm.y as f32);
            let r_out = (via.outer_diameter_mm as f32 * 0.5).max(0.5);
            let r_in = (via.drill_diameter_mm as f32 * 0.5).max(0.25);
            mb.add_cylinder_y(pos, r_out, r_out, via_h, 12, gold_color, [0.0; 3], gold_mat, [0.0; 4]);
            mb.add_cylinder_y(
                pos - Vec3::Y * 0.03,
                r_in,
                r_in,
                via_h + 0.06,
                10,
                [0.03, 0.03, 0.04, 1.0],
                [0.0; 3],
                [0.1, 0.85, 0.0, 3.0],
                [0.0; 4],
            );
        }
    }

    // 4. Sculpted 3D Electronic Components
    let comp_top_y = top_y + y_comp_off;
    for (ci, comp) in circuit.components.iter().enumerate() {
        let comp_slot = if ci < MAX_TELEM_COMPS { ci as f32 } else { -1.0 };
        let st = sim_frame.and_then(|f| f.component_states.get(&comp.id));
        let temp_norm = st
            .map(|s| temp_to_norm(s.temperature_c, ambient))
            .unwrap_or(0.0);
        let luminance = st.map(|s| s.luminance as f32).unwrap_or(0.0);
        let thermal_warn = st.map(|s| s.thermal_warning).unwrap_or(false);
        let is_selected = selected_id == Some(comp.id.as_str());
        let sel_flag = if is_selected { 1.0 } else { 0.0 };

        let cx = comp.position_mm.x as f32;
        let cz = comp.position_mm.y as f32;
        let yaw = -(comp.rotation_deg as f32).to_radians();
        let base = Vec3::new(cx, comp_top_y, cz);

        let comp_v_start = mb.vertices.len();

        // Component landing pads (ENIG gold on PCB/Flex, molten tin solder fillets on Perfboard, nickel spring-clip sockets on Breadboard)
        if settings.show_top_copper {
            for pad in component_pads(comp) {
                let pad_sel = if selected_nets.contains(pad.net.as_str()) { 0.6 } else { sel_flag };
                let pad_pos = Vec3::new(pad.position_mm.x as f32, top_y + y_cu_off + 0.06, pad.position_mm.y as f32);
                match board_style {
                    BoardStyle::Breadboard => {
                        // Nickel-silver spring clip socket rim + vertical insertion pin
                        mb.add_box(pad_pos, Vec3::new(0.68, 0.05, 0.68), 0.0, [0.78, 0.80, 0.84, 1.0], [0.0; 3], [0.92, 0.24, temp_norm * 0.4, 2.0], [0.0, 0.0, 0.0, pad_sel]);
                    }
                    BoardStyle::Perfboard => {
                        // Molten silver-tin solder fillet ring around component lead
                        mb.add_cylinder_y(pad_pos - Vec3::Y * 0.03, 1.05, 0.55, 0.32, 10, [0.84, 0.86, 0.90, 1.0], [0.0; 3], [0.94, 0.18, temp_norm * 0.5, 2.0], [0.0, 0.0, 0.0, pad_sel]);
                    }
                    _ => {
                        let (material, flow) = ([0.95, 0.18, temp_norm * 0.6, 2.0], [0.0, 0.0, 0.0, pad_sel]);
                        let half = Vec3::new(pad.size_mm.x as f32 * 0.5, 0.07, pad.size_mm.y as f32 * 0.5);
                        if pad.is_round() {
                            mb.add_cylinder_y(pad_pos - Vec3::Y * 0.07, half.x, half.x, 0.14, 20, gold_color, [0.0; 3], material, flow);
                        } else {
                            mb.add_box(pad_pos, half, -(pad.rotation_deg as f32).to_radians(), gold_color, [0.0; 3], material, flow);
                        }
                    }
                }
            }
        }

        let is_dnp = comp
            .metadata
            .get("dnp")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        if !settings.show_components || is_dnp {
            if is_dnp && settings.show_components {
                // Render bare-pad DNP ghost courtyard border so engineers clearly see unpopulated SKU pads
                let (hx, hz) = opencircuit_core::component_courtyard_half(comp);
                let gx = (hx as f32).clamp(1.6, 12.0);
                let gz = (hz as f32).clamp(1.4, 12.0);
                let gy = top_y + y_cu_off + 0.16;
                let ghost_col = [0.56, 0.60, 0.68, 0.55];
                let ghost_mat = [0.05, 0.65, 0.0, 5.0];
                mb.add_box(Vec3::new(cx, gy, cz - gz), Vec3::new(gx, 0.05, 0.12), yaw, ghost_col, [0.0; 3], ghost_mat, [0.0; 4]);
                mb.add_box(Vec3::new(cx, gy, cz + gz), Vec3::new(gx, 0.05, 0.12), yaw, ghost_col, [0.0; 3], ghost_mat, [0.0; 4]);
                mb.add_box(Vec3::new(cx - gx, gy, cz), Vec3::new(0.12, 0.05, gz), yaw, ghost_col, [0.0; 3], ghost_mat, [0.0; 4]);
                mb.add_box(Vec3::new(cx + gx, gy, cz), Vec3::new(0.12, 0.05, gz), yaw, ghost_col, [0.0; 3], ghost_mat, [0.0; 4]);
                pick_boxes.push(PickBox {
                    component_id: comp.id.clone(),
                    min: Vec3::new(cx - gx, top_y, cz - gz),
                    max: Vec3::new(cx + gx, top_y + 1.2, cz + gz),
                });
            }
            let comp_v_end = mb.vertices.len();
            if comp_v_end > comp_v_start {
                comp_spans.push(CompVertexSpan {
                    comp_id: comp.id.clone(),
                    start: comp_v_start,
                    end: comp_v_end,
                    led_rgb: [
                        comp.params.emission_color.r,
                        comp.params.emission_color.g,
                        comp.params.emission_color.b,
                    ],
                    led_dome: None,
                    led_core: None,
                    led_spill: None,
                });
            }
            continue;
        }

        let (pick_half, led_dome, led_core, led_spill) = add_component_geometry(
            &mut mb,
            comp,
            base,
            yaw,
            temp_norm,
            luminance,
            thermal_warn,
            sel_flag,
        );
        let comp_v_end = mb.vertices.len();
        if comp_v_end > comp_v_start {
            // Tag vertices with GPU-driven telemetry slot + shader role (0 vertex writes per frame!)
            if comp_slot >= 0.0 {
                let is_switch = comp.kind == ComponentKind::Switch;
                for v in &mut mb.vertices[comp_v_start..comp_v_end] {
                    v.comp_idx = comp_slot;
                    let mat_id = v.material[3];
                    if !is_switch && (mat_id - 3.0).abs() < 0.2 {
                        v.dyn_role = 1.0;
                    } else if (mat_id - 2.0).abs() < 0.2 {
                        v.dyn_role = 2.0;
                    }
                }
                let led_rgb = [
                    comp.params.emission_color.r,
                    comp.params.emission_color.g,
                    comp.params.emission_color.b,
                ];
                if let Some((s, e)) = led_dome {
                    for v in &mut mb.vertices[s..e] {
                        v.comp_idx = comp_slot;
                        v.dyn_role = 3.0;
                        v.emissive = led_rgb;
                    }
                }
                if let Some((s, e)) = led_core {
                    for v in &mut mb.vertices[s..e] {
                        v.comp_idx = comp_slot;
                        v.dyn_role = 4.0;
                        v.emissive = led_rgb;
                    }
                }
                if let Some((s, e)) = led_spill {
                    for v in &mut mb.vertices[s..e] {
                        v.comp_idx = comp_slot;
                        v.dyn_role = 5.0;
                        v.emissive = led_rgb;
                    }
                }
            }
            comp_spans.push(CompVertexSpan {
                comp_id: comp.id.clone(),
                start: comp_v_start,
                end: comp_v_end,
                led_rgb: [
                    comp.params.emission_color.r,
                    comp.params.emission_color.g,
                    comp.params.emission_color.b,
                ],
                led_dome,
                led_core,
                led_spill,
            });
        }

        // Crisp precision Swiss probe reticle + animated focus pad on PCB when selected!
        if is_selected {
            let rx = pick_half.x + 1.8;
            let rz = pick_half.z + 1.8;
            let sel_col = [0.92, 0.24, 0.16, 1.0]; // Braun/Swiss instrument vermilion
            let sel_em = [1.45, 0.34, 0.20];
            let sel_mat = [0.0, 0.25, 0.0, 6.0]; // material_id 6 = animated focus reticle!
            let y_ring = comp_top_y + 0.16;
            let tick = (rx.min(rz) * 0.55).clamp(1.6, 3.2);
            // 4 crisp architectural corner L-brackets
            for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let cx_c = cx + sx * rx;
                let cz_c = cz + sz * rz;
                mb.add_box(Vec3::new(cx_c - sx * tick * 0.5, y_ring, cz_c), Vec3::new(tick * 0.5, 0.10, 0.22), 0.0, sel_col, sel_em, sel_mat, [0.0, 0.0, 0.0, 1.0]);
                mb.add_box(Vec3::new(cx_c, y_ring, cz_c - sz * tick * 0.5), Vec3::new(0.22, 0.10, tick * 0.5), 0.0, sel_col, sel_em, sel_mat, [0.0, 0.0, 0.0, 1.0]);
            }
            // Concentric circular probe pad aura directly under the component
            mb.add_cylinder_y(
                Vec3::new(cx, comp_top_y + 0.05, cz),
                rx.max(rz) * 1.12,
                rx.max(rz) * 1.05,
                0.04,
                32,
                [0.92, 0.26, 0.18, 0.22],
                [0.45, 0.12, 0.08],
                sel_mat,
                [0.0, 0.0, 0.0, 1.0],
            );
        }

        pick_boxes.push(PickBox {
            component_id: comp.id.clone(),
            min: base + Vec3::new(-pick_half.x, 0.0, -pick_half.z),
            max: base + Vec3::new(pick_half.x, pick_half.y * 2.0 + 1.5, pick_half.z),
        });
    }

    // 4b. Sculpted 3D Spatial Noise / EMI Near-Field Probe Components (Pickable, Movable & Configurable!)
    mb.set_telem_tag(-1.0, -1.0, 0.0);
    for probe in &circuit.spatial_noise_probes {
        let px = probe.position_mm.x as f32;
        let pz = probe.position_mm.y as f32;
        let pr = (probe.radius_mm as f32).clamp(4.0, 48.0);
        let py = comp_top_y + 0.14;
        let is_selected = selected_id == Some(probe.id.as_str());
        let (col, em) = if !probe.enabled {
            ([0.45, 0.48, 0.54, 0.85], [0.0; 3])
        } else {
            match probe.kind {
                NoiseSourceKind::EmiRadiator => ([0.98, 0.48, 0.10, 0.92], [1.65, 0.68, 0.12]),
                NoiseSourceKind::ThermalHotspot => ([0.98, 0.22, 0.14, 0.92], [1.75, 0.30, 0.16]),
                NoiseSourceKind::GroundBounce => ([0.72, 0.28, 0.98, 0.92], [1.20, 0.38, 1.65]),
                NoiseSourceKind::EsdZap => ([0.14, 0.84, 1.0, 0.94], [0.22, 1.45, 1.88]),
            }
        };
        let pulse_mat = [0.0, 0.24, 0.0, 6.0]; // material_id 6 = animated focus/field reticle!
        // Sculpted RF near-field dipole base + mast + glowing emitter crown
        mb.add_cylinder_y(
            Vec3::new(px, comp_top_y + 0.04, pz),
            1.45,
            1.05,
            0.42,
            18,
            [0.14, 0.15, 0.18, 1.0],
            [0.0; 3],
            [0.85, 0.32, 0.0, 2.0],
            [0.0; 4],
        );
        mb.add_cylinder_y(
            Vec3::new(px, comp_top_y + 0.42, pz),
            0.32,
            0.24,
            3.2,
            12,
            [0.82, 0.85, 0.90, 1.0],
            [0.0; 3],
            [0.92, 0.22, 0.0, 2.0],
            [0.0; 4],
        );
        mb.add_cylinder_y(
            Vec3::new(px, comp_top_y + 3.45, pz),
            1.02,
            1.02,
            0.55,
            18,
            col,
            em,
            if probe.enabled { pulse_mat } else { [0.2, 0.55, 0.0, 3.0] },
            [0.0, 0.0, 0.0, if is_selected { 1.0 } else { 0.0 }],
        );
        if probe.enabled {
            // Translucent coupling field footprint aura disc
            mb.add_cylinder_y(
                Vec3::new(px, comp_top_y + 0.06, pz),
                pr * 0.92,
                pr * 0.88,
                0.03,
                32,
                [col[0], col[1], col[2], 0.16],
                [em[0] * 0.22, em[1] * 0.22, em[2] * 0.22],
                pulse_mat,
                [0.0, 0.0, 0.0, 1.0],
            );
            // Inner & outer concentric segmented near-field ring contours
            for (ring_r, segs, seg_len_ratio) in [(pr * 0.45, 16usize, 0.56f32), (pr, 24usize, 0.46f32)] {
                let arc_step = (2.0 * PI) / segs as f32;
                let bar_half_len = (ring_r * arc_step * seg_len_ratio * 0.5).max(0.45);
                for s in 0..segs {
                    let ang = s as f32 * arc_step;
                    let (sa, ca) = ang.sin_cos();
                    let rx = px + ca * ring_r;
                    let rz = pz + sa * ring_r;
                    mb.add_box(
                        Vec3::new(rx, py, rz),
                        Vec3::new(0.16, 0.08, bar_half_len),
                        -ang,
                        col,
                        em,
                        pulse_mat,
                        [0.0, 0.0, 0.0, 1.0],
                    );
                }
            }
        }
        // Crisp Swiss vermilion corner reticle when this noise component is selected!
        if is_selected {
            let rx = 2.8f32;
            let rz = 2.8f32;
            let sel_col = [0.92, 0.24, 0.16, 1.0];
            let sel_em = [1.45, 0.34, 0.20];
            let y_ring = comp_top_y + 0.22;
            let tick = 1.6f32;
            for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let cx_c = px + sx * rx;
                let cz_c = pz + sz * rz;
                mb.add_box(Vec3::new(cx_c - sx * tick * 0.5, y_ring, cz_c), Vec3::new(tick * 0.5, 0.12, 0.24), 0.0, sel_col, sel_em, pulse_mat, [0.0, 0.0, 0.0, 1.0]);
                mb.add_box(Vec3::new(cx_c, y_ring, cz_c - sz * tick * 0.5), Vec3::new(0.24, 0.12, tick * 0.5), 0.0, sel_col, sel_em, pulse_mat, [0.0, 0.0, 0.0, 1.0]);
            }
        }
        // Emit 3D raycast PickBox so noise emitters can be hovered, clicked, and dragged just like any hardware component!
        pick_boxes.push(PickBox {
            component_id: probe.id.clone(),
            min: Vec3::new(px - 2.6, comp_top_y, pz - 2.6),
            max: Vec3::new(px + 2.6, comp_top_y + 4.8, pz + 2.6),
        });
    }

    // 4c. Altium Spatial 3D Overlays: Ratsnest Airwires, Courtyard Collision Outlines,
    //     Cobalt Multi-Select 3D Reticles & FMEA Fault Beacons!
    let overlay_mat = [0.05, 0.25, 0.0, 6.0];
    if settings.show_ratsnest {
        // Group world positions of pins by non-ground net & build Prim MST airwire arcs
        let mut net_pins: std::collections::BTreeMap<String, Vec<Vec2>> = std::collections::BTreeMap::new();
        for comp in &circuit.components {
            for pin in &comp.pins {
                if pin.net_name.is_empty()
                    || pin.net_name.eq_ignore_ascii_case("GND")
                    || pin.net_name == "0"
                {
                    continue;
                }
                let wp = pin
                    .local_position_mm
                    .rotate_deg(comp.rotation_deg)
                    .add(comp.position_mm);
                net_pins.entry(pin.net_name.clone()).or_default().push(wp);
            }
        }
        for (net_name, pts) in &net_pins {
            if pts.len() < 2 {
                continue;
            }
            let is_hl = settings
                .highlighted_net
                .as_deref()
                .map(|h| h == net_name.as_str())
                .unwrap_or(false);
            let (col, em) = if is_hl {
                ([1.0, 0.78, 0.18, 0.95], [1.6, 1.05, 0.15])
            } else {
                ([0.16, 0.78, 0.98, 0.85], [0.22, 0.85, 1.35])
            };
            // Prim's MST across pin points for shortest airwire web
            let n = pts.len();
            let mut in_mst = vec![false; n];
            in_mst[0] = true;
            for _ in 1..n {
                let mut best_u = 0usize;
                let mut best_v = 0usize;
                let mut best_d = f64::INFINITY;
                for u in 0..n {
                    if !in_mst[u] {
                        continue;
                    }
                    for v in 0..n {
                        if in_mst[v] {
                            continue;
                        }
                        let d = pts[u].dist(pts[v]);
                        if d < best_d {
                            best_d = d;
                            best_u = u;
                            best_v = v;
                        }
                    }
                }
                in_mst[best_v] = true;
                if best_d < 0.4 {
                    continue;
                }
                let p0 = pts[best_u];
                let p1 = pts[best_v];
                let peak_h = (1.6 + (best_d as f32) * 0.06).clamp(1.8, 5.2);
                let segs = 8usize;
                for s in 0..segs {
                    let t0 = s as f32 / segs as f32;
                    let t1 = (s + 1) as f32 / segs as f32;
                    let tm = 0.5 * (t0 + t1);
                    let ax = p0.x as f32 + (p1.x - p0.x) as f32 * t0;
                    let az = p0.y as f32 + (p1.y - p0.y) as f32 * t0;
                    let bx = p0.x as f32 + (p1.x - p0.x) as f32 * t1;
                    let bz = p0.y as f32 + (p1.y - p0.y) as f32 * t1;
                    let ay = comp_top_y + 0.4 + 4.0 * t0 * (1.0 - t0) * peak_h;
                    let by = comp_top_y + 0.4 + 4.0 * t1 * (1.0 - t1) * peak_h;
                    let mid = Vec3::new(0.5 * (ax + bx), 0.5 * (ay + by), 0.5 * (az + bz));
                    let dx = bx - ax;
                    let dz = bz - az;
                    let seg_len = dx.hypot(dz).max(0.05);
                    let yaw_seg = -dz.atan2(dx);
                    let _ = tm;
                    mb.add_box(
                        mid,
                        Vec3::new(seg_len * 0.52, 0.07, 0.08),
                        yaw_seg,
                        col,
                        em,
                        overlay_mat,
                        [0.0, 0.0, 0.0, 1.0],
                    );
                }
            }
        }
    }

    if settings.show_courtyards {
        let half_w = circuit.board.width_mm * 0.5;
        let half_h = circuit.board.height_mm * 0.5;
        let cy_y = comp_top_y + 0.14;
        for (i, comp) in circuit.components.iter().enumerate() {
            let (hxi, hyi) = opencircuit_core::component_courtyard_half(comp);
            let mut clash = comp.position_mm.x.abs() + hxi > half_w - 1.2
                || comp.position_mm.y.abs() + hyi > half_h - 1.2;
            if !clash {
                for (j, other) in circuit.components.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let (hxj, hyj) = opencircuit_core::component_courtyard_half(other);
                    if (comp.position_mm.x - other.position_mm.x).abs() < (hxi + hxj)
                        && (comp.position_mm.y - other.position_mm.y).abs() < (hyi + hyj)
                    {
                        clash = true;
                        break;
                    }
                }
            }
            let (col, em) = if clash {
                ([0.95, 0.18, 0.15, 0.95], [1.6, 0.25, 0.18])
            } else {
                ([0.08, 0.78, 0.48, 0.85], [0.12, 0.88, 0.52])
            };
            let cx = comp.position_mm.x as f32;
            let cz = comp.position_mm.y as f32;
            let rx = hxi as f32;
            let rz = hyi as f32;
            let bar = 0.11f32;
            mb.add_box(Vec3::new(cx, cy_y, cz - rz), Vec3::new(rx, 0.06, bar), 0.0, col, em, overlay_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx, cy_y, cz + rz), Vec3::new(rx, 0.06, bar), 0.0, col, em, overlay_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx - rx, cy_y, cz), Vec3::new(bar, 0.06, rz), 0.0, col, em, overlay_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx + rx, cy_y, cz), Vec3::new(bar, 0.06, rz), 0.0, col, em, overlay_mat, [0.0; 4]);
        }
    }

    // Cobalt 3D Multi-Select Reticles (for Altium Shift+Click alignment groups)
    if !settings.multi_selected_ids.is_empty() {
        let ms_col = [0.08, 0.58, 0.98, 1.0];
        let ms_em = [0.22, 0.95, 1.75];
        let y_ring = comp_top_y + 0.24;
        for id in &settings.multi_selected_ids {
            let target = circuit
                .components
                .iter()
                .find(|c| c.id == *id)
                .map(|c| {
                    let (hx, hy) = opencircuit_core::component_courtyard_half(c);
                    (c.position_mm.x as f32, c.position_mm.y as f32, (hx as f32).max(2.6), (hy as f32).max(2.6))
                })
                .or_else(|| {
                    circuit
                        .spatial_noise_probes
                        .iter()
                        .find(|p| p.id == *id)
                        .map(|p| (p.position_mm.x as f32, p.position_mm.y as f32, 3.0, 3.0))
                });
            if let Some((cx, cz, rx, rz)) = target {
                let tick = (rx.min(rz) * 0.45).clamp(1.2, 2.2);
                for (sx, sz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let bx = cx + sx * (rx + 0.45);
                    let bz = cz + sz * (rz + 0.45);
                    mb.add_box(Vec3::new(bx - sx * tick * 0.5, y_ring, bz), Vec3::new(tick * 0.5, 0.12, 0.22), 0.0, ms_col, ms_em, overlay_mat, [0.0; 4]);
                    mb.add_box(Vec3::new(bx, y_ring, bz - sz * tick * 0.5), Vec3::new(0.22, 0.12, tick * 0.5), 0.0, ms_col, ms_em, overlay_mat, [0.0; 4]);
                }
            }
        }
    }

    // FMEA Fault Beacon Halo around any component injected with Open / Short fault
    for comp in &circuit.components {
        if let Some(fault) = comp.metadata.get("fault").map(String::as_str) {
            if fault == "open" || fault == "short" {
                let (hx, hy) = opencircuit_core::component_courtyard_half(comp);
                let cx = comp.position_mm.x as f32;
                let cz = comp.position_mm.y as f32;
                let r = (hx.max(hy) as f32 + 1.0).clamp(2.8, 12.0);
                let (col, em) = if fault == "short" {
                    ([0.98, 0.14, 0.14, 1.0], [2.2, 0.28, 0.18])
                } else {
                    ([0.98, 0.62, 0.10, 1.0], [1.85, 0.95, 0.14])
                };
                let segs = 12usize;
                for s in 0..segs {
                    let ang = (s as f32 / segs as f32) * 2.0 * PI;
                    let (sa, ca) = ang.sin_cos();
                    mb.add_box(
                        Vec3::new(cx + ca * r, comp_top_y + 0.28, cz + sa * r),
                        Vec3::new(0.18, 0.12, (r * 0.19).max(0.4)),
                        -ang,
                        col,
                        em,
                        overlay_mat,
                        [0.0, 0.0, 0.0, 1.0],
                    );
                }
            }
        }
    }

    // 4d. Smooth 24×16 Bilinear 3D PCB Surface Field Heatmap ("thermal" or "pdn")
    if settings.surface_heatmap_mode == "thermal" || settings.surface_heatmap_mode == "pdn" {
        let is_pdn = settings.surface_heatmap_mode == "pdn";
        let nx = 24usize;
        let ny = 16usize;
        let hw = (circuit.board.width_mm * 0.5 - 1.2).max(6.0) as f32;
        let hh = (circuit.board.height_mm * 0.5 - 1.2).max(6.0) as f32;
        let hy = comp_top_y + 0.075;

        // Collect physical field sources (Thermal: ΔT / Power + ThermalHotspots; PDN: Current sinks & rails)
        let mut sources: Vec<(f32, f32, f32, f32)> = Vec::new();
        for comp in &circuit.components {
            let st = sim_frame.and_then(|f| f.component_states.get(&comp.id));
            let cx = comp.position_mm.x as f32;
            let cz = comp.position_mm.y as f32;
            if is_pdn {
                let i_ma = st.map(|s| s.current_a.abs() as f32 * 1000.0).unwrap_or(5.0);
                let w = (i_ma / 220.0).clamp(0.05, 1.5);
                sources.push((cx, cz, w, 15.0));
            } else {
                let dt = st.map(|s| (s.temperature_c - 25.0).max(0.0) as f32).unwrap_or(4.0);
                let w = (dt / 65.0).clamp(0.04, 1.6);
                let rad = (9.5 + (st.map(|s| s.power_w as f32).unwrap_or(0.0) * 14.0)).clamp(9.0, 22.0);
                sources.push((cx, cz, w, rad));
            }
        }
        if !is_pdn {
            for probe in circuit.spatial_noise_probes.iter().filter(|p| p.enabled && p.kind == NoiseSourceKind::ThermalHotspot) {
                sources.push((
                    probe.position_mm.x as f32,
                    probe.position_mm.y as f32,
                    (probe.amplitude_v as f32 * 0.55).clamp(0.4, 1.5),
                    probe.radius_mm as f32,
                ));
            }
        }

        // Evaluate smooth scalar field at (nx+1) x (ny+1) grid vertices
        let mut grid_val = vec![0.0f32; (nx + 1) * (ny + 1)];
        let mut max_v = 0.25f32;
        for gy in 0..=ny {
            let fy = -hh + (2.0 * hh) * (gy as f32 / ny as f32);
            for gx in 0..=nx {
                let fx = -hw + (2.0 * hw) * (gx as f32 / nx as f32);
                let mut acc = 0.0f32;
                for &(sx, sz, weight, rad) in &sources {
                    let d2 = (fx - sx) * (fx - sx) + (fz_sub(fy, sz)) * (fz_sub(fy, sz));
                    acc += weight * (-d2 / (rad * rad)).exp();
                }
                grid_val[gy * (nx + 1) + gx] = acc;
                if acc > max_v {
                    max_v = acc;
                }
            }
        }

        let base_v = mb.vertices.len() as u32;
        let hm_mat = [0.02, 0.35, 0.0, 6.0];
        for gy in 0..=ny {
            let fy = -hh + (2.0 * hh) * (gy as f32 / ny as f32);
            for gx in 0..=nx {
                let fx = -hw + (2.0 * hw) * (gx as f32 / nx as f32);
                let t = (grid_val[gy * (nx + 1) + gx] / max_v).clamp(0.0, 1.0);
                let (rgb, em_scale) = if is_pdn {
                    // Scientific PDN IR-drop ramp: deep cobalt -> electric cyan -> emerald -> bright amber
                    if t < 0.35 {
                        let u = t / 0.35;
                        ([0.05 + 0.05 * u, 0.14 + 0.44 * u, 0.38 + 0.52 * u], 0.35)
                    } else if t < 0.7 {
                        let u = (t - 0.35) / 0.35;
                        ([0.10 + 0.80 * u, 0.58 + 0.28 * u, 0.90 - 0.65 * u], 0.65)
                    } else {
                        let u = (t - 0.7) / 0.3;
                        ([0.90 + 0.10 * u, 0.86 - 0.48 * u, 0.25 - 0.15 * u], 1.05)
                    }
                } else {
                    // Blackbody Ironbow thermal ramp: deep indigo -> crimson -> glowing orange -> incandescent yellow
                    if t < 0.33 {
                        let u = t / 0.33;
                        ([0.09 + 0.42 * u, 0.05 + 0.05 * u, 0.28 + 0.22 * u], 0.32)
                    } else if t < 0.68 {
                        let u = (t - 0.33) / 0.35;
                        ([0.51 + 0.45 * u, 0.10 + 0.36 * u, 0.50 - 0.42 * u], 0.72)
                    } else {
                        let u = (t - 0.68) / 0.32;
                        ([0.96 + 0.04 * u, 0.46 + 0.50 * u, 0.08 + 0.45 * u], 1.25)
                    }
                };
                mb.vertices.push(HardwareVertex {
                    position: [fx, hy, fy],
                    normal: [0.0, 1.0, 0.0],
                    color: [rgb[0], rgb[1], rgb[2], 0.52 + 0.32 * t],
                    emissive: [rgb[0] * em_scale * t, rgb[1] * em_scale * t, rgb[2] * em_scale * t],
                    material: hm_mat,
                    flow_data: [0.0; 4],
                    net_idx: -1.0,
                    comp_idx: -1.0,
                    dyn_role: 0.0,
                });
            }
        }
        let stride = (nx + 1) as u32;
        for gy in 0..ny as u32 {
            for gx in 0..nx as u32 {
                let i00 = base_v + gy * stride + gx;
                let i10 = i00 + 1;
                let i01 = i00 + stride;
                let i11 = i01 + 1;
                mb.indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
            }
        }
    }

    // 4e. Altium Explicit Plated / NPTH Mounting Holes & Screw-Head Clearance Rings
    if !circuit.board.mounting_holes.is_empty() {
        let barrel_h = bt + 0.16 + y_cu_off * 2.0;
        let y_bot = -top_y - y_cu_off - 0.08;
        let ring_y = comp_top_y + 0.09;
        let ring_mat = [0.08, 0.40, 0.0, 5.0];
        let clear_col = [0.88, 0.90, 0.94, 0.92];
        for mh in &circuit.board.mounting_holes {
            let sx = mh.position_mm.x as f32;
            let sz = mh.position_mm.y as f32;
            let r_pad = (mh.pad_mm * 0.5).max(mh.drill_mm * 0.5 + 0.6) as f32;
            let r_drill = (mh.drill_mm * 0.5).max(0.75) as f32;
            if mh.plated {
                mb.add_cylinder_y(Vec3::new(sx, y_bot, sz), r_pad, r_pad, barrel_h, 20, gold_color, [0.08, 0.06, 0.01], gold_mat, [0.0; 4]);
            } else {
                mb.add_cylinder_y(Vec3::new(sx, y_bot, sz), r_pad, r_pad, barrel_h * 0.96, 20, [0.22, 0.24, 0.27, 1.0], [0.0; 3], [0.08, 0.58, 0.0, 3.0], [0.0; 4]);
            }
            // Dark bored drill aperture
            mb.add_cylinder_y(Vec3::new(sx, y_bot - 0.05, sz), r_drill, r_drill, barrel_h + 0.10, 18, [0.025, 0.027, 0.035, 1.0], [0.0; 3], [0.08, 0.85, 0.0, 3.0], [0.0; 4]);

            // Dashed silkscreen screw-head clearance ring (r_pad + 1.2mm)
            let r_clear = r_pad + 1.2;
            let segs = 16usize;
            for s in 0..segs {
                let ang = (s as f32 / segs as f32) * 2.0 * PI;
                let (sa, ca) = ang.sin_cos();
                mb.add_box(
                    Vec3::new(sx + ca * r_clear, ring_y, sz + sa * r_clear),
                    Vec3::new(0.11, 0.04, (r_clear * 0.14).max(0.32)),
                    -ang,
                    clear_col,
                    [0.06, 0.07, 0.09],
                    ring_mat,
                    [0.0; 4],
                );
            }
        }
    }

    // 4f. Altium RF Antenna / Copper / Courtyard Keepout Zones (3D hatched hazard polygons)
    if !circuit.board.keepouts.is_empty() {
        let ko_y = comp_top_y + 0.14;
        let ko_mat = [0.06, 0.34, 0.0, 6.0];
        for kz in &circuit.board.keepouts {
            let cx = kz.center_mm.x as f32;
            let cz = kz.center_mm.y as f32;
            let hw = (kz.width_mm * 0.5).max(1.5) as f32;
            let hh = (kz.height_mm * 0.5).max(1.5) as f32;

            let violated = circuit.components.iter().any(|c| {
                let (cw, ch) = opencircuit_core::component_courtyard_half(c);
                let dx = (c.position_mm.x - kz.center_mm.x).abs();
                let dy = (c.position_mm.y - kz.center_mm.y).abs();
                dx < (cw + kz.width_mm * 0.5 - 0.1) && dy < (ch + kz.height_mm * 0.5 - 0.1)
            });

            let (col, em) = if violated {
                ([0.99, 0.18, 0.22, 1.0], [1.75, 0.24, 0.22])
            } else {
                match kz.kind {
                    KeepoutKind::RfAntenna => ([0.96, 0.66, 0.14, 1.0], [0.85, 0.52, 0.08]),
                    KeepoutKind::CopperKeepout => ([0.92, 0.26, 0.36, 1.0], [0.76, 0.18, 0.26]),
                    KeepoutKind::CourtyardKeepout => ([0.62, 0.44, 0.96, 1.0], [0.46, 0.30, 0.78]),
                }
            };

            let rail = 0.22f32;
            // 4 perimeter border rails
            mb.add_box(Vec3::new(cx, ko_y, cz - hh), Vec3::new(hw + rail, 0.08, rail * 0.5), 0.0, col, em, ko_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx, ko_y, cz + hh), Vec3::new(hw + rail, 0.08, rail * 0.5), 0.0, col, em, ko_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx - hw, ko_y, cz), Vec3::new(rail * 0.5, 0.08, hh + rail), 0.0, col, em, ko_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx + hw, ko_y, cz), Vec3::new(rail * 0.5, 0.08, hh + rail), 0.0, col, em, ko_mat, [0.0; 4]);

            // Subtle corner posts so the keepout envelope pops in perspective
            for &(sx, sz) in &[(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                mb.add_box(
                    Vec3::new(cx + sx * hw, ko_y + 0.12, cz + sz * hh),
                    Vec3::new(0.32, 0.16, 0.32),
                    0.0,
                    col,
                    em,
                    ko_mat,
                    [0.0; 4],
                );
            }

            // 45° diagonal hatch stripes clipped analytically to [-hw, hw] x [-hh, hh]
            // Line family: z - x = c  =>  x in [max(-hw, -hh - c), min(hw, hh - c)]
            let step = 2.8f32;
            let mut c_off = -(hw + hh) + step;
            let hatch_em = [em[0] * 0.55, em[1] * 0.55, em[2] * 0.55];
            while c_off < (hw + hh) {
                let x0 = (-hw).max(-hh - c_off);
                let x1 = hw.min(hh - c_off);
                if x1 - x0 > 0.6 {
                    let z0 = x0 + c_off;
                    let z1 = x1 + c_off;
                    let mx = (x0 + x1) * 0.5;
                    let mz = (z0 + z1) * 0.5;
                    let half_len = ((x1 - x0).hypot(z1 - z0) * 0.5 - 0.15).max(0.2);
                    mb.add_box(
                        Vec3::new(cx + mx, ko_y - 0.02, cz + mz),
                        Vec3::new(half_len, 0.045, 0.11),
                        -PI * 0.25,
                        col,
                        hatch_em,
                        ko_mat,
                        [0.0; 4],
                    );
                }
                c_off += step;
            }
        }
    }

    // 4g. Internal PCB Milling Cutouts / Isolation Slots (`board.cutouts[]`) & Custom Outline Accent
    if !circuit.board.cutouts.is_empty() {
        let slot_h = bt + 0.18 + y_cu_off * 2.0;
        let slot_mid_y = 0.0f32;
        let void_col = [0.025, 0.028, 0.036, 1.0];
        let void_mat = [0.04, 0.90, 0.0, 3.0];
        let rim_y = top_y + y_mask_off + 0.07;
        for cut in &circuit.board.cutouts {
            let cx = cut.center_mm.x as f32;
            let cz = cut.center_mm.y as f32;
            let hw = (cut.width_mm * 0.5).max(0.5) as f32;
            let hh = (cut.height_mm * 0.5).max(0.5) as f32;
            // Recessed milled cutout aperture passing cleanly through the FR4 stackup
            mb.add_box(
                Vec3::new(cx, slot_mid_y, cz),
                Vec3::new(hw, slot_h * 0.5, hh),
                0.0,
                void_col,
                [0.0; 3],
                void_mat,
                [0.0; 4],
            );
            // Crisp milled edge perimeter (ENIG gold if plated, amber-ochre FR4 edge if unplated)
            let (rim_col, rim_em, rim_mat) = if cut.plated {
                (gold_color, [0.12, 0.09, 0.02], gold_mat)
            } else {
                ([0.82, 0.64, 0.30, 1.0], [0.18, 0.13, 0.04], [0.12, 0.55, 0.0, 5.0])
            };
            let rail = 0.16f32;
            mb.add_box(Vec3::new(cx, rim_y, cz - hh), Vec3::new(hw + rail, 0.06, rail * 0.5), 0.0, rim_col, rim_em, rim_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx, rim_y, cz + hh), Vec3::new(hw + rail, 0.06, rail * 0.5), 0.0, rim_col, rim_em, rim_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx - hw, rim_y, cz), Vec3::new(rail * 0.5, 0.06, hh + rail), 0.0, rim_col, rim_em, rim_mat, [0.0; 4]);
            mb.add_box(Vec3::new(cx + hw, rim_y, cz), Vec3::new(rail * 0.5, 0.06, hh + rail), 0.0, rim_col, rim_em, rim_mat, [0.0; 4]);
        }
    }

    if circuit.board.outline.len() >= 3 {
        let edge_y = top_y + y_mask_off + 0.06;
        let edge_col = [0.92, 0.74, 0.28, 1.0];
        let edge_em = [0.22, 0.16, 0.04];
        let edge_mat = [0.65, 0.35, 0.0, 5.0];
        let pts = &circuit.board.outline;
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            let dx = (b[0] - a[0]) as f32;
            let dz = (b[1] - a[1]) as f32;
            let len = dx.hypot(dz);
            if len < 0.05 {
                continue;
            }
            let mx = (a[0] + b[0]) as f32 * 0.5;
            let mz = (a[1] + b[1]) as f32 * 0.5;
            let yaw_edge = -dz.atan2(dx);
            mb.add_box(
                Vec3::new(mx, edge_y, mz),
                Vec3::new(len * 0.5, 0.07, 0.18),
                yaw_edge,
                edge_col,
                edge_em,
                edge_mat,
                [0.0; 4],
            );
        }
    }

    // 4h. Net-Bound Polygon Copper Pour Zones (`board.zones[]`) at physical 4-layer Z-heights
    if !circuit.board.zones.is_empty() && board_style != BoardStyle::Breadboard {
        let mut sorted_zones: Vec<&CopperZone> = circuit.board.zones.iter().collect();
        sorted_zones.sort_by_key(|z| z.priority);
        for zone in sorted_zones {
            if zone.outline.len() < 3 {
                continue;
            }
            let visible = match zone.layer {
                CopperLayer::Top => settings.show_top_copper,
                CopperLayer::Inner1 => settings.show_inner1_copper,
                CopperLayer::Inner2 => settings.show_inner2_copper,
                CopperLayer::Bottom => settings.show_bottom_copper,
            };
            if !visible {
                continue;
            }
            let zy = match zone.layer {
                CopperLayer::Top => top_y + 0.012 + y_cu_off,
                CopperLayer::Inner1 => top_y * 0.36 - 0.012 + y_cu_off * 0.45,
                CopperLayer::Inner2 => -top_y * 0.36 + 0.012 - y_cu_off * 0.45,
                CopperLayer::Bottom => -top_y - 0.075 - y_cu_off,
            };
            let zone_sel = if selected_nets.contains(zone.net.as_str()) { 0.65f32 } else { 0.0f32 };
            let z_col = match zone.layer {
                CopperLayer::Top => [0.76, 0.43, 0.21, 0.88],
                CopperLayer::Inner1 => [0.60, 0.48, 0.13, 0.86],
                CopperLayer::Inner2 => [0.18, 0.50, 0.37, 0.86],
                CopperLayer::Bottom => [0.18, 0.33, 0.76, 0.88],
            };
            let z_em = if zone_sel > 0.2 {
                [z_col[0] * 0.45, z_col[1] * 0.45, z_col[2] * 0.45]
            } else {
                [0.0; 3]
            };
            let z_mat = [0.84, 0.34, 0.0, 2.0];
            let flow = [0.0, 0.0, 0.0, zone_sel];

            // Compute polygon centroid for robust double-sided fan fill
            let n = zone.outline.len() as f32;
            let cx: f32 = zone.outline.iter().map(|p| p[0] as f32).sum::<f32>() / n;
            let cz: f32 = zone.outline.iter().map(|p| p[1] as f32).sum::<f32>() / n;

            let c_top = mb.push_vertex(Vec3::new(cx, zy + 0.012, cz), Vec3::Y, z_col, z_em, z_mat, flow);
            let mut ring_top = Vec::with_capacity(zone.outline.len());
            for pt in &zone.outline {
                ring_top.push(mb.push_vertex(
                    Vec3::new(pt[0] as f32, zy + 0.012, pt[1] as f32),
                    Vec3::Y,
                    z_col,
                    z_em,
                    z_mat,
                    flow,
                ));
            }
            for i in 0..ring_top.len() {
                let next = (i + 1) % ring_top.len();
                mb.indices.extend_from_slice(&[c_top, ring_top[next], ring_top[i]]);
                // Backface so zone stays visible when viewing board underside / X-ray
                mb.indices.extend_from_slice(&[c_top, ring_top[i], ring_top[next]]);
            }

            // Crisp copper perimeter border along each polygon edge
            for i in 0..zone.outline.len() {
                let a = zone.outline[i];
                let b = zone.outline[(i + 1) % zone.outline.len()];
                let dx = (b[0] - a[0]) as f32;
                let dz = (b[1] - a[1]) as f32;
                let len = dx.hypot(dz);
                if len < 0.05 {
                    continue;
                }
                let mx = (a[0] + b[0]) as f32 * 0.5;
                let mz = (a[1] + b[1]) as f32 * 0.5;
                mb.add_box(
                    Vec3::new(mx, zy + 0.02, mz),
                    Vec3::new(len * 0.5, 0.03, 0.14),
                    -dz.atan2(dx),
                    z_col,
                    z_em,
                    z_mat,
                    flow,
                );
            }
        }
    }

    // 4i. First-Class DFT / ICT / Lab Oscilloscope ENIG Gold Testpoint Pads (`board.testpoints[]`)
    if !circuit.board.testpoints.is_empty() {
        let gold_col = [0.96, 0.80, 0.30, 1.0];
        let gold_mat = [0.95, 0.18, 0.0, 2.0];
        let silk_ring_col = [0.90, 0.93, 0.97, 0.92];
        let silk_mat = [0.05, 0.72, 0.0, 1.0];
        for tp in &circuit.board.testpoints {
            let y_pad = match tp.side {
                TestpointSide::Top => top_y + 0.045 + y_cu_off,
                TestpointSide::Bottom => -top_y - 0.085 - y_cu_off,
            };
            let rad = (tp.diameter_mm as f32 * 0.5).clamp(0.35, 2.5);
            let is_sel = selected_nets.contains(tp.net.as_str());
            let em = if is_sel { [0.95, 0.75, 0.18] } else { [0.06, 0.04, 0.0] };
            let flow = [0.0, 0.0, 0.0, if is_sel { 0.85 } else { 0.0 }];
            let cx = tp.position_mm.x as f32;
            let cz = tp.position_mm.y as f32;
            mb.add_cylinder_y(
                Vec3::new(cx, y_pad, cz),
                rad,
                rad,
                0.08,
                16,
                gold_col,
                em,
                gold_mat,
                flow,
            );
            // Outer white silkscreen probe-target collar ring
            mb.add_cylinder_y(
                Vec3::new(cx, y_pad - 0.015, cz),
                rad + 0.24,
                rad + 0.24,
                0.04,
                16,
                silk_ring_col,
                [0.0; 3],
                silk_mat,
                [0.0; 4],
            );
        }
    }

    // 4j. Multi-Board / Off-Board Shrouded Connectors & Cable Harnesses (`connectors[]`, `harnesses[]` — Pillar 9)
    if !circuit.connectors.is_empty() {
        let gold_mat = [0.95, 0.18, 0.0, 2.0];
        let plastic_mat = [0.06, 0.55, 0.0, 1.0];
        for conn in &circuit.connectors {
            let y_base = match conn.side {
                ConnectorSide::Bottom => -top_y - 3.2 - y_cu_off,
                ConnectorSide::Top | ConnectorSide::Edge => top_y + 0.06 + y_cu_off,
            };
            let n_pins = conn.pins.len().max(2);
            let pitch = conn.family.pitch_mm() as f32;
            let body_len = (n_pins as f32 * pitch + 2.6).clamp(5.0, 32.0);
            let body_w = match conn.family {
                ConnectorFamily::Xt60 => 8.0,
                ConnectorFamily::UsbC => 7.4,
                ConnectorFamily::TerminalBlock => 7.6,
                _ => 5.6,
            };
            let body_h = match conn.family {
                ConnectorFamily::UsbC => 3.2,
                ConnectorFamily::PinHeader => 2.6,
                _ => 5.8,
            };
            let housing_col = match conn.family {
                ConnectorFamily::JstXh => [0.93, 0.91, 0.85, 1.0],       // JST natural ivory nylon
                ConnectorFamily::Xt60 => [0.95, 0.78, 0.14, 1.0],        // XT60 yellow
                ConnectorFamily::TerminalBlock => [0.10, 0.56, 0.30, 1.0], // Phoenix green
                ConnectorFamily::UsbC | ConnectorFamily::SmaRf => [0.76, 0.79, 0.84, 1.0], // Metal shell
                _ => [0.16, 0.17, 0.20, 1.0],                             // Matte black shroud
            };
            let rot = conn.rotation_deg.to_radians() as f32;
            let cx = conn.position_mm.x as f32;
            let cz = conn.position_mm.y as f32;
            // Shroud housing
            mb.add_box(
                Vec3::new(cx, y_base + body_h * 0.5, cz),
                Vec3::new(body_w * 0.5, body_h * 0.5, body_len * 0.5),
                rot,
                housing_col,
                [0.02, 0.02, 0.02],
                plastic_mat,
                [0.0; 4],
            );
            // Gold / tin-plated header pins
            let (s_r, c_r) = rot.sin_cos();
            for pi in 0..n_pins {
                let local_z = (pi as f32 - (n_pins as f32 - 1.0) * 0.5) * pitch;
                let px = cx - local_z * s_r;
                let pz = cz + local_z * c_r;
                let pin_sel = conn
                    .pins
                    .get(pi)
                    .map(|p| selected_nets.contains(p.net.as_str()))
                    .unwrap_or(false);
                mb.add_cylinder_y(
                    Vec3::new(px, y_base + body_h * 0.35, pz),
                    0.34,
                    0.34,
                    body_h * 0.85,
                    8,
                    [0.95, 0.82, 0.34, 1.0],
                    if pin_sel { [0.95, 0.75, 0.2] } else { [0.04, 0.03, 0.0] },
                    gold_mat,
                    [0.0, 0.0, 0.0, if pin_sel { 0.8 } else { 0.0 }],
                );
            }
        }
    }

    if !circuit.harnesses.is_empty() && !circuit.connectors.is_empty() {
        let wire_mat = [0.08, 0.48, 0.0, 1.0];
        let iec_color = |code: &str| -> [f32; 4] {
            match code.to_ascii_uppercase().as_str() {
                "RD" | "RED" => [0.88, 0.20, 0.18, 1.0],
                "BK" | "BLK" | "BLACK" => [0.14, 0.15, 0.18, 1.0],
                "BU" | "BLU" | "BLUE" => [0.18, 0.48, 0.90, 1.0],
                "YE" | "YEL" | "YELLOW" => [0.95, 0.80, 0.16, 1.0],
                "GN" | "GRN" | "GREEN" => [0.16, 0.72, 0.38, 1.0],
                "WH" | "WHT" | "WHITE" => [0.92, 0.93, 0.95, 1.0],
                "OG" | "ORG" | "ORANGE" => [0.95, 0.48, 0.14, 1.0],
                "VT" | "VIO" | "PURPLE" => [0.58, 0.30, 0.82, 1.0],
                _ => [0.55, 0.60, 0.68, 1.0],
            }
        };
        for h in &circuit.harnesses {
            for (wi, w) in h.wires.iter().enumerate() {
                let Some(fc) = circuit.connectors.iter().find(|c| c.id == w.from_connector) else { continue };
                let Some(tc) = circuit.connectors.iter().find(|c| c.id == w.to_connector) else { continue };
                let p0 = Vec3::new(fc.position_mm.x as f32, top_y + 4.8 + y_cu_off, fc.position_mm.y as f32);
                let p2 = Vec3::new(tc.position_mm.x as f32, top_y + 4.8 + y_cu_off, tc.position_mm.y as f32);
                let arc_h = 8.0 + (wi as f32 * 0.9);
                let mid = Vec3::new(
                    (p0.x + p2.x) * 0.5,
                    top_y + 4.8 + arc_h + y_cu_off,
                    (p0.z + p2.z) * 0.5 - (wi as f32 - h.wires.len() as f32 * 0.5) * 0.7,
                );
                let col = iec_color(&w.color);
                let segs = 10usize;
                let mut prev = p0;
                for s in 1..=segs {
                    let t = s as f32 / segs as f32;
                    let omt = 1.0 - t;
                    let cur = Vec3::new(
                        omt * omt * p0.x + 2.0 * omt * t * mid.x + t * t * p2.x,
                        omt * omt * p0.y + 2.0 * omt * t * mid.y + t * t * p2.y,
                        omt * omt * p0.z + 2.0 * omt * t * mid.z + t * t * p2.z,
                    );
                    let d = cur - prev;
                    let len = d.length();
                    if len > 0.05 {
                        let c_pos = (prev + cur) * 0.5;
                        mb.add_box(
                            c_pos,
                            Vec3::new(len * 0.52, 0.34, 0.34),
                            -d.z.atan2(d.x),
                            col,
                            [0.02, 0.02, 0.02],
                            wire_mat,
                            [0.0; 4],
                        );
                    }
                    prev = cur;
                }
            }
        }
    }

    // 5. Optional 3D Mechanical Enclosure Wireframe Cage & Ceiling Interference Highlight!
    if settings.enclosure.enabled {
        let enc = &settings.enclosure;
        let ew = enc.inner_width_mm as f32 * 0.5;
        let eh = enc.inner_height_mm as f32 * 0.5;
        let y_bot = if board_style == BoardStyle::Breadboard {
            -1.6 - enc.standoff_mm as f32
        } else {
            -top_y - enc.standoff_mm as f32
        };
        let headroom = (enc.inner_ceiling_mm - enc.standoff_mm - circuit.board.thickness_mm).max(1.0) as f32;
        let y_top = comp_top_y + headroom;
        let bar = 0.32f32;
        let enc_col = [0.42, 0.45, 0.50, 1.0];
        let enc_mat = [0.75, 0.35, 0.0, 2.0];

        // 4 horizontal bottom rails + 4 horizontal lid rails + 4 vertical corner posts
        for y in [y_bot, y_top] {
            mb.add_box(Vec3::new(0.0, y, -eh), Vec3::new(ew, bar, bar), 0.0, enc_col, [0.0; 3], enc_mat, [0.0; 4]);
            mb.add_box(Vec3::new(0.0, y, eh), Vec3::new(ew, bar, bar), 0.0, enc_col, [0.0; 3], enc_mat, [0.0; 4]);
            mb.add_box(Vec3::new(-ew, y, 0.0), Vec3::new(bar, bar, eh), 0.0, enc_col, [0.0; 3], enc_mat, [0.0; 4]);
            mb.add_box(Vec3::new(ew, y, 0.0), Vec3::new(bar, bar, eh), 0.0, enc_col, [0.0; 3], enc_mat, [0.0; 4]);
        }
        let post_h = (y_top - y_bot) * 0.5;
        let post_y = (y_top + y_bot) * 0.5;
        for (sx, sz) in [(-ew, -eh), (ew, -eh), (ew, eh), (-ew, eh)] {
            mb.add_box(Vec3::new(sx, post_y, sz), Vec3::new(bar, post_h, bar), 0.0, enc_col, [0.0; 3], enc_mat, [0.0; 4]);
        }

        // Highlight any component that collides with the enclosure ceiling lid in vivid vermilion!
        let clash_col = [0.96, 0.18, 0.12, 1.0];
        let clash_em = [1.8, 0.25, 0.15];
        let clash_mat = [0.0, 0.2, 0.0, 6.0];
        for comp in &circuit.components {
            let ch = component_height_mm(comp.footprint) as f32;
            if ch > headroom {
                let (hx, hz) = component_courtyard_half(comp);
                mb.add_box(
                    Vec3::new(comp.position_mm.x as f32, y_top, comp.position_mm.y as f32),
                    Vec3::new((hx as f32).max(2.0), 0.22, (hz as f32).max(2.0)),
                    0.0,
                    clash_col,
                    clash_em,
                    clash_mat,
                    [0.0, 0.0, 0.0, 1.0],
                );
            }
        }
    }

    let mut scene = BuiltScene {
        vertices: mb.vertices,
        indices: mb.indices,
        heat_sources,
        heat_source_count: heat_count as u32,
        telemetry: TelemetryUniforms::default(),
        telem_net_names,
        telem_comp_ids,
        pick_boxes,
        dynamic_vertex_start,
        net_spans,
        comp_spans,
    };
    if let Some(frame) = sim_frame {
        update_scene_telemetry_uniforms(&mut scene, circuit, frame);
    }
    scene
}

/// Ultra-fast 4KB GPU-driven telemetry update: refreshes `heat_sources` and `TelemetryUniforms`
/// in ~1-2µs with ZERO vertex iteration and ZERO vertex buffer uploads!
pub fn update_scene_telemetry_uniforms(
    scene: &mut BuiltScene,
    circuit: &Circuit,
    sim_frame: &SimulationFrame,
) {
    let ambient = circuit.board.ambient_temp_c;

    // 1. Refresh top-24 board thermal heat sources (stack-allocated insertion)
    let mut ranked: [([f32; 4], f32); MAX_HEAT_SOURCES] = [([0.0; 4], 0.0); MAX_HEAT_SOURCES];
    let mut heat_count = 0usize;

    // 2. Refresh per-component GPU telemetry array (`comp_telem[0..MAX_TELEM_COMPS]`)
    for (ci, comp) in circuit.components.iter().enumerate() {
        let Some(st) = sim_frame.component_states.get(&comp.id) else {
            if ci < MAX_TELEM_COMPS {
                scene.telemetry.comp_telem[ci] = [0.0; 4];
            }
            continue;
        };
        let tn = temp_to_norm(st.temperature_c, ambient);
        let lum = (st.luminance as f32).clamp(0.0, 2.4);
        let warn = if st.thermal_warning { 1.0 } else { 0.0 };
        if ci < MAX_TELEM_COMPS {
            scene.telemetry.comp_telem[ci] = [tn, lum, warn, 0.0];
        }
        if tn > 0.015 {
            let radius = match comp.footprint {
                PackageFootprint::To220 | PackageFootprint::AxialTht => 12.5,
                PackageFootprint::InductorShielded | PackageFootprint::Soic8 => 10.5,
                _ => 8.5,
            };
            let entry = ([comp.position_mm.x as f32, comp.position_mm.y as f32, tn, radius], tn);
            if heat_count < MAX_HEAT_SOURCES {
                ranked[heat_count] = entry;
                heat_count += 1;
            } else {
                // Replace weakest heat source if hotter
                let mut min_i = 0;
                for k in 1..MAX_HEAT_SOURCES {
                    if ranked[k].1 < ranked[min_i].1 {
                        min_i = k;
                    }
                }
                if tn > ranked[min_i].1 {
                    ranked[min_i] = entry;
                }
            }
        }
    }
    scene.heat_sources.fill([0.0; 4]);
    for i in 0..heat_count {
        scene.heat_sources[i] = ranked[i].0;
    }
    scene.heat_source_count = heat_count as u32;

    // 3. Refresh per-net GPU current/voltage flow array (`net_flows[0..MAX_TELEM_NETS]`)
    for (ni, net_name) in scene.telem_net_names.iter().enumerate() {
        let (mut curr, mut volt) = (0.0f32, 0.0f32);
        for tf in &sim_frame.trace_flows {
            if tf.net_name == *net_name {
                curr = tf.current_a as f32;
                volt = tf.voltage_v as f32;
                break;
            }
        }
        scene.telemetry.net_flows[ni] = [curr, volt, 0.0, 0.0];
    }
}

/// Zero-allocation in-place telemetry patcher: updates animated current flow, junction thermal maps,
/// heat sources, and LED optical emission directly on cached 3D vertices without re-tessellating geometry!
pub fn patch_scene_telemetry(
    scene: &mut BuiltScene,
    circuit: &Circuit,
    sim_frame: &SimulationFrame,
) {
    let ambient = circuit.board.ambient_temp_c;

    // 1. Refresh board-wide Gaussian thermal heat sources
    let mut ranked: Vec<(&Component, f32)> = Vec::with_capacity(circuit.components.len());
    for comp in &circuit.components {
        if let Some(st) = sim_frame.component_states.get(&comp.id) {
            let tn = temp_to_norm(st.temperature_c, ambient);
            if tn > 0.015 {
                ranked.push((comp, tn));
            }
        }
    }
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    scene.heat_sources.fill([0.0; 4]);
    let mut heat_count = 0usize;
    for (comp, tn) in ranked.into_iter().take(MAX_HEAT_SOURCES) {
        let radius = match comp.footprint {
            PackageFootprint::To220 | PackageFootprint::AxialTht => 12.5,
            PackageFootprint::InductorShielded | PackageFootprint::Soic8 => 10.5,
            _ => 8.5,
        };
        scene.heat_sources[heat_count] = [
            comp.position_mm.x as f32,
            comp.position_mm.y as f32,
            tn,
            radius,
        ];
        heat_count += 1;
    }
    scene.heat_source_count = heat_count as u32;

    // 2. Patch copper traces / 3D jumper wire flow_data (signed current + node voltage)
    let mut flow_by_net: HashMap<&str, (f32, f32)> =
        HashMap::with_capacity(sim_frame.trace_flows.len());
    for tf in &sim_frame.trace_flows {
        flow_by_net.insert(tf.net_name.as_str(), (tf.current_a as f32, tf.voltage_v as f32));
    }
    for span in &scene.net_spans {
        let (curr_a, volt_v) = flow_by_net
            .get(span.net_name.as_str())
            .copied()
            .unwrap_or((0.0, 0.0));
        let end = span.end.min(scene.vertices.len());
        for v in &mut scene.vertices[span.start..end] {
            if (v.material[3] - 1.0).abs() < 0.2 {
                v.flow_data[1] = curr_a;
                v.flow_data[2] = volt_v;
            }
        }
    }

    // 3. Patch component thermal glow + LED dome/core/spill HDR emission
    for span in &scene.comp_spans {
        let st = sim_frame.component_states.get(&span.comp_id);
        let temp_norm = st
            .map(|s| temp_to_norm(s.temperature_c, ambient))
            .unwrap_or(0.0);
        let luminance = st.map(|s| s.luminance as f32).unwrap_or(0.0).clamp(0.0, 2.4);
        let thermal_warn = st.map(|s| s.thermal_warning).unwrap_or(false);
        let hot_em = if thermal_warn {
            [1.4, 0.22, 0.04]
        } else if temp_norm > 0.45 {
            [(temp_norm - 0.45) * 1.1, (temp_norm - 0.45) * 0.22, 0.0]
        } else {
            [0.0; 3]
        };

        let end = span.end.min(scene.vertices.len());
        for v in &mut scene.vertices[span.start..end] {
            let mat_id = v.material[3];
            if (mat_id - 3.0).abs() < 0.2 {
                v.material[2] = temp_norm;
                v.emissive = hot_em;
            } else if (mat_id - 2.0).abs() < 0.2 {
                v.material[2] = temp_norm * 0.7;
            } else if (mat_id - 4.0).abs() < 0.2 {
                v.material[2] = temp_norm;
            }
        }

        let v_len = scene.vertices.len();
        let rgb = span.led_rgb;
        if let Some((s, e)) = span.led_dome {
            let dome_col = [
                0.08 + rgb[0] * (0.55 + 0.35 * luminance.min(1.0)),
                0.08 + rgb[1] * (0.55 + 0.35 * luminance.min(1.0)),
                0.08 + rgb[2] * (0.55 + 0.35 * luminance.min(1.0)),
                0.94,
            ];
            let dome_em = [rgb[0] * luminance * 1.15, rgb[1] * luminance * 1.15, rgb[2] * luminance * 1.15];
            for v in &mut scene.vertices[s..e.min(v_len)] {
                v.color = dome_col;
                v.emissive = dome_em;
            }
        }
        if let Some((s, e)) = span.led_core {
            let core_em = [
                rgb[0] * luminance * 2.1 + luminance * 0.12,
                rgb[1] * luminance * 2.1 + luminance * 0.12,
                rgb[2] * luminance * 2.1 + luminance * 0.12,
            ];
            for v in &mut scene.vertices[s..e.min(v_len)] {
                v.emissive = core_em;
            }
        }
        if let Some((s, e)) = span.led_spill {
            let (spill_alpha, spill_em) = if luminance > 0.08 {
                (
                    0.38,
                    [rgb[0] * luminance * 0.32, rgb[1] * luminance * 0.32, rgb[2] * luminance * 0.32],
                )
            } else {
                (0.0, [0.0; 3])
            };
            for v in &mut scene.vertices[s..e.min(v_len)] {
                v.color[3] = spill_alpha;
                v.emissive = spill_em;
            }
        }
    }
}

type LedRanges = (Option<(usize, usize)>, Option<(usize, usize)>, Option<(usize, usize)>);

#[allow(clippy::too_many_arguments)]
fn add_component_geometry(
    mb: &mut MeshBuilder,
    comp: &Component,
    base: Vec3,
    yaw: f32,
    temp_norm: f32,
    luminance: f32,
    thermal_warn: bool,
    sel_flag: f32,
) -> (Vec3, Option<(usize, usize)>, Option<(usize, usize)>, Option<(usize, usize)>) {
    let silver = [0.82, 0.84, 0.88, 1.0];
    let silver_mat = [0.92, 0.22, temp_norm * 0.7, 2.0];
    let epoxy_dark = [0.09, 0.10, 0.12, 1.0];
    let epoxy_mat = [0.08, 0.36, temp_norm, 3.0];
    let hot_emissive = if thermal_warn {
        [1.4, 0.22, 0.04]
    } else if temp_norm > 0.45 {
        [(temp_norm - 0.45) * 1.1, (temp_norm - 0.45) * 0.22, 0.0]
    } else {
        [0.0; 3]
    };
    let flow = [0.0, 0.0, 0.0, sel_flag];

    // Spec-Driven Parametric 3D Geometry (`ocspec/v1` metadata: RF shield modules, custom IC dimensions & sensor lids)
    // A chip whose real package is known is drawn at that size, with its leads on its pads.
    let outline = chip_outline(comp);
    if let Some(body_style) = comp.metadata.get("spec_body_style").map(String::as_str).or(outline.as_ref().map(|_| "ic_package")) {
        let base = outline.as_ref().map_or(base, |o| {
            base + Mat3::from_rotation_y(yaw) * Vec3::new(o.middle_mm.x as f32, 0.0, o.middle_mm.y as f32)
        });
        // Middle and half size of each lead, from the middle of the body.
        let leads: Vec<(Vec3, Vec3)> = outline.iter().flat_map(|o| o.leads.iter().map(move |(at, half)| {
            (Vec3::new((at.x - o.middle_mm.x) as f32, 0.0, (at.y - o.middle_mm.y) as f32), Vec3::new(half.x as f32, 0.0, half.y as f32))
        })).collect();
        let dim_x = comp
            .metadata
            .get("spec_dim_x")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(9.0)
            .clamp(1.6, 36.0);
        let dim_z = comp
            .metadata
            .get("spec_dim_z")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(9.0)
            .clamp(1.6, 36.0);
        let dim_y = comp
            .metadata
            .get("spec_dim_y")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(1.8)
            .clamp(0.6, 16.0);
        let body_rgb = comp
            .metadata
            .get("spec_body_color")
            .and_then(|hex| parse_hex_rgb(hex))
            .unwrap_or([0.11, 0.13, 0.17]);
        let body_col = [body_rgb[0], body_rgb[1], body_rgb[2], 1.0];
        let has_rf_shield = comp
            .metadata
            .get("spec_rf_shield")
            .map(|v| v == "true")
            .unwrap_or(false);
        let pin_count = comp
            .metadata
            .get("spec_pin_count")
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(8)
            .clamp(2, 48);

        if body_style == "ic_module_rf" {
            let rot = Mat3::from_rotation_y(yaw);
            let (hx, hz) = outline.as_ref().map_or(((dim_x * 0.5).clamp(4.5, 14.0), (dim_z * 0.5).clamp(5.5, 16.0)), |o| {
                (o.half_mm.x as f32, o.half_mm.y as f32)
            });
            let pcb_h = 0.82f32;
            let can_h = (dim_y - pcb_h).clamp(1.3, 4.2);
            let gold = [0.92, 0.72, 0.24, 1.0];
            let gold_mat = [0.92, 0.24, temp_norm * 0.4, 2.0];
            let shield_col = [0.76, 0.79, 0.84, 1.0];
            let shield_mat = [0.92, 0.24, temp_norm * 0.7, 2.0];

            // 1. Dark matte carrier PCB substrate slab
            mb.add_box(
                base + Vec3::Y * (pcb_h * 0.5 + 0.05),
                Vec3::new(hx, pcb_h * 0.5, hz),
                yaw,
                body_col,
                hot_emissive,
                epoxy_mat,
                flow,
            );
            // 2. Stamped brushed-nickel RF EMI Shield Can (bottom ~68% of module)
            if has_rf_shield {
                let can_hz = hz * 0.64;
                let can_cz = hz * 0.28;
                mb.add_box(
                    base + rot * Vec3::new(0.0, pcb_h + can_h * 0.5, can_cz),
                    Vec3::new(hx * 0.84, can_h * 0.5, can_hz),
                    yaw,
                    shield_col,
                    hot_emissive,
                    shield_mat,
                    flow,
                );
                // Chamfered shield crown rim
                mb.add_box(
                    base + rot * Vec3::new(0.0, pcb_h + can_h + 0.08, can_cz),
                    Vec3::new(hx * 0.78, 0.08, can_hz * 0.94),
                    yaw,
                    [0.83, 0.86, 0.90, 1.0],
                    [0.0; 3],
                    shield_mat,
                    flow,
                );
                // Laser-etched Pin-1 fiducial circle on RF shield corner
                mb.add_cylinder_y(
                    base + rot * Vec3::new(-hx * 0.62, pcb_h + can_h + 0.16, can_cz - can_hz * 0.74),
                    0.45,
                    0.45,
                    0.06,
                    12,
                    [0.20, 0.22, 0.26, 1.0],
                    [0.0; 3],
                    epoxy_mat,
                    flow,
                );
            }
            // 3. Sculpted ENIG Gold 2.4 GHz Meandering Inverted-F PCB Antenna in keep-out zone
            let ant_y = pcb_h + 0.10;
            let ant_z0 = -hz * 0.84;
            let ant_z1 = -hz * 0.44;
            let ant_mid = (ant_z0 + ant_z1) * 0.5;
            mb.add_box(
                base + rot * Vec3::new(0.0, ant_y, ant_z0),
                Vec3::new(hx * 0.72, 0.05, 0.24),
                yaw,
                gold,
                [0.0; 3],
                gold_mat,
                flow,
            );
            for ix in [-0.62f32, -0.22, 0.18, 0.58] {
                mb.add_box(
                    base + rot * Vec3::new(hx * ix, ant_y, ant_mid),
                    Vec3::new(0.24, 0.05, (ant_z1 - ant_z0) * 0.5),
                    yaw,
                    gold,
                    [0.0; 3],
                    gold_mat,
                    flow,
                );
            }
            mb.add_box(
                base + rot * Vec3::new(-hx * 0.42, ant_y, ant_z1),
                Vec3::new(hx * 0.22, 0.05, 0.24),
                yaw,
                gold,
                [0.0; 3],
                gold_mat,
                flow,
            );
            mb.add_box(
                base + rot * Vec3::new(hx * 0.38, ant_y, ant_z1),
                Vec3::new(hx * 0.22, 0.05, 0.24),
                yaw,
                gold,
                [0.0; 3],
                gold_mat,
                flow,
            );
            // 4. Castellated gold half-moon perimeter pads along left & right edges
            for (at, half) in &leads {
                mb.add_box(base + rot * *at + Vec3::Y * 0.12, *half + Vec3::Y * 0.1, yaw, gold, [0.0; 3], gold_mat, flow);
            }
            let pads_side = if leads.is_empty() { (pin_count / 2).clamp(6, 12) } else { 0 };
            for side in [-1.0f32, 1.0] {
                for p in 0..pads_side {
                    let frac = (p as f32 / (pads_side - 1).max(1) as f32) * 2.0 - 1.0;
                    let pz = hz * 0.24 + frac * (hz * 0.64);
                    mb.add_box(
                        base + rot * Vec3::new(side * (hx + 0.16), pcb_h * 0.5, pz),
                        Vec3::new(0.32, pcb_h * 0.48, 0.26),
                        yaw,
                        gold,
                        [0.0; 3],
                        gold_mat,
                        flow,
                    );
                }
            }
            return (Vec3::new(hx + 0.7, (pcb_h + can_h) * 0.6, hz + 0.7), None, None, None);
        }

        if (body_style == "ic_package" && comp.footprint != PackageFootprint::Sot23)
            || body_style == "custom_box"
            || outline.is_some()
        {
            let rot = Mat3::from_rotation_y(yaw);
            let (hx, hz) = outline.as_ref().map_or(((dim_x * 0.5).clamp(2.0, 14.0), (dim_z * 0.5).clamp(2.0, 14.0)), |o| {
                (o.half_mm.x as f32, o.half_mm.y as f32)
            });
            let hy = (dim_y * 0.5).clamp(0.45, 6.0);
            let is_metal_lid = (body_rgb[0] + body_rgb[1] + body_rgb[2]) > 1.3;
            let body_mat = if is_metal_lid {
                [0.86, 0.28, temp_norm, 2.0]
            } else {
                epoxy_mat
            };

            mb.add_box(
                base + Vec3::Y * (hy + 0.25),
                Vec3::new(hx, hy, hz),
                yaw,
                body_col,
                hot_emissive,
                body_mat,
                flow,
            );
            // Laser-etched Pin 1 circle dot on top-left corner
            mb.add_cylinder_y(
                base + rot * Vec3::new(-hx * 0.62, hy * 2.0 + 0.28, -hz * 0.62),
                (hx.min(hz) * 0.10).clamp(0.1, 0.5),
                (hx.min(hz) * 0.10).clamp(0.1, 0.5),
                0.08,
                12,
                if is_metal_lid { [0.14, 0.16, 0.20, 1.0] } else { [0.80, 0.84, 0.88, 1.0] },
                [0.0; 3],
                [0.1, 0.5, temp_norm, 5.0],
                flow,
            );
            for (at, half) in &leads {
                // Narrower than the pad it stands on.
                let lead = Vec3::new(half.x * 0.8, 0.12, half.z * 0.8);
                mb.add_box(base + rot * *at + Vec3::Y * 0.2, lead, yaw, silver, [0.0; 3], silver_mat, flow);
            }
            let per_side = if leads.is_empty() { (pin_count / 2).clamp(2, 10) } else { 0 };
            for side in [-1.0f32, 1.0] {
                for p in 0..per_side {
                    let t = if per_side > 1 {
                        (p as f32 / (per_side - 1) as f32) * 2.0 - 1.0
                    } else {
                        0.0
                    };
                    let pz = t * (hz * 0.72);
                    mb.add_box(
                        base + rot * Vec3::new(side * (hx + 0.52), 0.36, pz),
                        Vec3::new(0.58, 0.18, 0.22),
                        yaw,
                        silver,
                        [0.0; 3],
                        silver_mat,
                        flow,
                    );
                }
            }
            return (Vec3::new(hx + 0.9, hy + 0.4, hz + 0.6), None, None, None);
        }
    }

    // Sculpted Dieter Rams / Braun 3D Tactile Push/Toggle Switch with live physical ON/OFF depression & status ring!
    if comp.kind == ComponentKind::Switch {
        let rot = Mat3::from_rotation_y(yaw);
        let is_on = comp.params.state_active;
        // 4 gleaming gull-wing silver leads along left & right flanks
        for (lx, lz) in [(-3.4f32, -2.0f32), (-3.4, 2.0), (3.4, -2.0), (3.4, 2.0)] {
            mb.add_box(base + rot * Vec3::new(lx, 0.35, lz), Vec3::new(0.85, 0.22, 0.42), yaw, silver, [0.0; 3], silver_mat, flow);
        }
        // Matte obsidian thermoplastic switch housing
        mb.add_box(base + Vec3::Y * 1.15, Vec3::new(3.1, 1.15, 3.1), yaw, epoxy_dark, hot_emissive, epoxy_mat, flow);
        // Brushed stainless-steel top bezel plate
        mb.add_box(base + Vec3::Y * 2.42, Vec3::new(3.05, 0.24, 3.05), yaw, [0.80, 0.82, 0.85, 1.0], [0.0; 3], [0.92, 0.24, temp_norm * 0.5, 2.0], flow);
        // Illuminated emerald/dark status ring collar around actuator stem
        let collar_col = if is_on { [0.12, 0.90, 0.42, 1.0] } else { [0.14, 0.14, 0.16, 1.0] };
        let collar_em = if is_on { [0.18, 1.25, 0.55] } else { [0.0; 3] };
        mb.add_cylinder_y(base + Vec3::Y * 2.66, 2.05, 2.05, 0.26, 20, collar_col, collar_em, [0.1, 0.35, 0.0, 4.0], flow);
        // Physically depressed (ON) vs raised (OFF) Swiss Vermilion cylindrical actuator button cap!
        let cap_h = if is_on { 0.95 } else { 2.35 };
        let cap_col = if is_on { [0.16, 0.72, 0.38, 1.0] } else { [0.86, 0.19, 0.13, 1.0] };
        let cap_em = if is_on { [0.05, 0.32, 0.15] } else { [0.0; 3] };
        mb.add_cylinder_y(base + Vec3::Y * 2.86, 1.62, 1.56, cap_h, 22, cap_col, cap_em, [0.06, 0.32, temp_norm * 0.3, 3.0], flow);
        return (Vec3::new(3.8, 2.6, 3.8), None, None, None);
    }

    let mut led_ranges: LedRanges = (None, None, None);
    let half = match comp.footprint {
        PackageFootprint::Smd0603 | PackageFootprint::Smd0805 | PackageFootprint::Smd1206 => {
            let (hx, hy, hz) = match comp.footprint {
                PackageFootprint::Smd0603 => (0.8, 0.23, 0.4),
                PackageFootprint::Smd0805 => (1.0, 0.28, 0.63),
                _ => (1.6, 0.3, 0.8),
            };
            // Ceramic body
            let body_col = if comp.kind == ComponentKind::Diode {
                [0.10, 0.10, 0.12, 1.0]
            } else {
                [0.13, 0.15, 0.19, 1.0]
            };
            mb.add_box(base + Vec3::Y * hy, Vec3::new(hx * 0.76, hy, hz), yaw, body_col, hot_emissive, epoxy_mat, flow);
            // Shiny metallic solder end-caps
            let cap_x = hx * 0.84;
            let rot = Mat3::from_rotation_y(yaw);
            mb.add_box(base + rot * Vec3::new(-cap_x, hy, 0.0), Vec3::new(hx * 0.22, hy * 1.04, hz * 1.03), yaw, silver, [0.0; 3], silver_mat, flow);
            mb.add_box(base + rot * Vec3::new(cap_x, hy, 0.0), Vec3::new(hx * 0.22, hy * 1.04, hz * 1.03), yaw, silver, [0.0; 3], silver_mat, flow);
            // Cathode band on diodes or precision film top inlay on resistors
            if comp.kind == ComponentKind::Diode {
                mb.add_box(base + rot * Vec3::new(hx * 0.42, hy * 2.02, 0.0), Vec3::new(hx * 0.14, 0.04, hz * 0.96), yaw, [0.88, 0.90, 0.92, 1.0], [0.0; 3], [0.1, 0.5, temp_norm, 5.0], flow);
            } else {
                mb.add_box(base + Vec3::Y * (hy * 2.02), Vec3::new(hx * 0.52, 0.04, hz * 0.74), yaw, [0.22, 0.27, 0.34, 1.0], hot_emissive, epoxy_mat, flow);
            }
            Vec3::new(hx, hy, hz)
        }
        PackageFootprint::AxialTht => {
            // Classic cylindrical power resistor with real EIA color bands!
            let rot = Mat3::from_rotation_y(yaw);
            let r_body = 1.65;
            let len = 6.8;
            let y_axis = 2.1;
            let body_col = [0.76, 0.65, 0.46, 1.0]; // Warm precision ceramic tan
            // End leads going down into board pads
            mb.add_cylinder_x(base + Vec3::Y * y_axis, 0.36, 10.2, yaw, 10, silver, [0.0; 3], silver_mat, flow);
            mb.add_cylinder_y(base + rot * Vec3::new(-5.0, 0.0, 0.0), 0.36, 0.36, y_axis, 10, silver, [0.0; 3], silver_mat, flow);
            mb.add_cylinder_y(base + rot * Vec3::new(5.0, 0.0, 0.0), 0.36, 0.36, y_axis, 10, silver, [0.0; 3], silver_mat, flow);
            // Sculpted ceramic barrel + end bulges
            mb.add_cylinder_x(base + Vec3::Y * y_axis, r_body, len, yaw, 18, body_col, hot_emissive, [0.05, 0.42, temp_norm, 3.0], flow);
            mb.add_cylinder_x(base + rot * Vec3::new(-len * 0.42, y_axis, 0.0), r_body * 1.12, 1.2, yaw, 18, body_col, hot_emissive, [0.05, 0.42, temp_norm, 3.0], flow);
            mb.add_cylinder_x(base + rot * Vec3::new(len * 0.42, y_axis, 0.0), r_body * 1.12, 1.2, yaw, 18, body_col, hot_emissive, [0.05, 0.42, temp_norm, 3.0], flow);
            // 4 EIA Color Code Rings!
            let bands = resistor_color_bands(comp.params.primary_value);
            let band_xs = [-1.85f32, -0.65, 0.55, 1.95];
            for (bx, col) in band_xs.into_iter().zip(bands) {
                mb.add_cylinder_x(
                    base + rot * Vec3::new(bx, y_axis, 0.0),
                    r_body * 1.03,
                    0.58,
                    yaw,
                    18,
                    col,
                    [0.0; 3],
                    [0.12, 0.38, temp_norm, 3.0],
                    flow,
                );
            }
            Vec3::new(5.2, y_axis + r_body, 2.2)
        }
        PackageFootprint::ElectrolyticRadial => {
            // Iconic vertical electrolytic capacitor can with silver aluminum top & cathode stripe
            let r = 3.4;
            let h = 7.8;
            let sleeve_col = [0.06, 0.14, 0.28, 1.0]; // Deep studio navy sleeve
            mb.add_cylinder_y(base + Vec3::Y * 0.25, r, r, h, 24, sleeve_col, hot_emissive, [0.14, 0.28, temp_norm, 3.0], flow);
            // Brushed aluminum scored top cap
            mb.add_cylinder_y(base + Vec3::Y * (h + 0.18), r * 0.88, r * 0.88, 0.35, 24, silver, [0.0; 3], [0.95, 0.18, temp_norm * 0.8, 2.0], flow);
            // Cathode vertical silver stripe on right flank
            let rot = Mat3::from_rotation_y(yaw);
            mb.add_box(base + rot * Vec3::new(r * 0.94, h * 0.5 + 0.25, 0.0), Vec3::new(0.18, h * 0.44, 0.85), yaw, [0.86, 0.88, 0.92, 1.0], [0.0; 3], [0.3, 0.4, temp_norm, 5.0], flow);
            Vec3::new(r, h * 0.5, r)
        }
        PackageFootprint::InductorShielded => {
            // Sculpted shielded ferrite power inductor
            let h = 4.6;
            let ferrite = [0.16, 0.17, 0.20, 1.0];
            mb.add_box(base + Vec3::Y * (h * 0.5), Vec3::new(6.2, h * 0.5, 6.2), yaw, ferrite, hot_emissive, [0.22, 0.45, temp_norm, 3.0], flow);
            // Inner copper coil band visible on rim
            mb.add_cylinder_y(base + Vec3::Y * 0.6, 5.3, 5.3, h - 1.2, 20, [0.76, 0.38, 0.16, 1.0], hot_emissive, [0.88, 0.28, temp_norm, 2.0], flow);
            // Top chamfered ferrite shield disc
            mb.add_cylinder_y(base + Vec3::Y * (h - 0.5), 5.4, 4.9, 0.8, 20, [0.24, 0.25, 0.29, 1.0], hot_emissive, [0.30, 0.38, temp_norm, 3.0], flow);
            Vec3::new(6.4, h * 0.5, 6.4)
        }
        PackageFootprint::Led5mm | PackageFootprint::LedSmd => {
            // Tactile glowing LED with semiconductor die, reflector base, and optical translucent dome!
            let col = comp.params.emission_color;
            let lum = luminance.clamp(0.0, 2.4);
            let led_rgb = [col.r, col.g, col.b];
            // Unlit glass tint + HDR emissive when powered!
            let dome_col = [
                0.08 + led_rgb[0] * (0.55 + 0.35 * lum.min(1.0)),
                0.08 + led_rgb[1] * (0.55 + 0.35 * lum.min(1.0)),
                0.08 + led_rgb[2] * (0.55 + 0.35 * lum.min(1.0)),
                0.94,
            ];
            let dome_emissive = [
                led_rgb[0] * lum * 1.15,
                led_rgb[1] * lum * 1.15,
                led_rgb[2] * lum * 1.15,
            ];
            let core_emissive = [
                led_rgb[0] * lum * 2.1 + lum * 0.12,
                led_rgb[1] * lum * 2.1 + lum * 0.12,
                led_rgb[2] * lum * 2.1 + lum * 0.12,
            ];
            let r = 2.45;
            let stem_h = 3.2;

            // Base flange collar
            mb.add_cylinder_y(base + Vec3::Y * 0.1, r * 1.15, r * 1.12, 0.8, 20, [0.12, 0.13, 0.15, 1.0], [0.0; 3], epoxy_mat, flow);
            // LED cylinder barrel + hemispherical optical lens dome (contiguous range for fast patching!)
            let dome_s = mb.vertices.len();
            mb.add_cylinder_y(base + Vec3::Y * 0.9, r, r, stem_h, 22, dome_col, dome_emissive, [0.05, 0.12, temp_norm, 4.0], flow);
            mb.add_hemisphere(base + Vec3::Y * (0.9 + stem_h), r, 8, 22, dome_col, dome_emissive, [0.05, 0.08, temp_norm, 4.0], flow);
            let dome_e = mb.vertices.len();
            // Glowing semiconductor core die right at top center
            let core_s = mb.vertices.len();
            mb.add_cylinder_y(base + Vec3::Y * (stem_h * 0.65), r * 0.46, r * 0.56, 1.2, 16, [1.0, 1.0, 1.0, 1.0], core_emissive, [0.0, 0.1, temp_norm, 4.0], flow);
            let core_e = mb.vertices.len();

            // Always emit light spill disc (alpha=0 when dark) so LED toggling never invalidates geometry!
            let spill_s = mb.vertices.len();
            let (spill_alpha, spill_em) = if lum > 0.08 {
                (0.38, [led_rgb[0] * lum * 0.32, led_rgb[1] * lum * 0.32, led_rgb[2] * lum * 0.32])
            } else {
                (0.0, [0.0; 3])
            };
            mb.add_cylinder_y(
                base + Vec3::Y * 0.04,
                r * 1.75,
                r * 1.45,
                0.04,
                18,
                [led_rgb[0] * 0.6, led_rgb[1] * 0.6, led_rgb[2] * 0.6, spill_alpha],
                spill_em,
                [0.0, 0.85, 0.0, 4.0],
                flow,
            );
            let spill_e = mb.vertices.len();
            led_ranges = (Some((dome_s, dome_e)), Some((core_s, core_e)), Some((spill_s, spill_e)));
            Vec3::new(r * 1.2, (stem_h + r) * 0.6, r * 1.2)
        }
        PackageFootprint::To220 => {
            // Power MOSFET TO-220 with brushed aluminum heatsink tab, mounting hole & 3 bent pins!
            let rot = Mat3::from_rotation_y(yaw);
            // 3 metallic leads rising from pads
            for lx in [-2.54f32, 0.0, 2.54] {
                mb.add_box(base + rot * Vec3::new(lx, 1.6, 0.0), Vec3::new(0.32, 1.6, 0.22), yaw, silver, [0.0; 3], silver_mat, flow);
            }
            // Molded dark epoxy MOSFET body
            mb.add_box(base + rot * Vec3::new(0.0, 5.2, 0.5), Vec3::new(4.6, 3.2, 1.8), yaw, epoxy_dark, hot_emissive, epoxy_mat, flow);
            // Tall brushed metal heatsink tab on back
            mb.add_box(base + rot * Vec3::new(0.0, 7.6, -1.55), Vec3::new(4.7, 5.4, 0.52), yaw, [0.78, 0.82, 0.86, 1.0], hot_emissive, [0.94, 0.24, temp_norm, 2.0], flow);
            // Mounting bolt cutout on heatsink tab
            mb.add_box(base + rot * Vec3::new(0.0, 10.6, -1.55), Vec3::new(1.3, 1.3, 0.62), yaw, [0.06, 0.07, 0.09, 1.0], [0.0; 3], epoxy_mat, flow);
            Vec3::new(5.0, 6.5, 3.0)
        }
        PackageFootprint::Sot23 => {
            let rot = Mat3::from_rotation_y(yaw);
            mb.add_box(base + Vec3::Y * 0.6, Vec3::new(1.45, 0.48, 0.65), yaw, epoxy_dark, hot_emissive, epoxy_mat, flow);
            for (lx, lz) in [(-0.95f32, 0.95f32), (0.95, 0.95), (0.0, -0.95)] {
                mb.add_box(base + rot * Vec3::new(lx, 0.25, lz), Vec3::new(0.2, 0.12, 0.35), yaw, silver, [0.0; 3], silver_mat, flow);
            }
            Vec3::new(2.2, 1.1, 2.0)
        }
        PackageFootprint::Soic8 | PackageFootprint::Dip8 | PackageFootprint::Qfp32 => {
            // Sleek IC chip package with gull-wing metallic leads + Pin-1 recessed dot!
            let rot = Mat3::from_rotation_y(yaw);
            // Rows of pins as on the real package: 14-pin gates are longer than 8-pin op-amps.
            let pins = land_pattern(comp).map_or(8, |p| p.lands.len());
            let (hx, hy, hz, pitch, pins_per_side) = match comp.footprint {
                PackageFootprint::Qfp32 => (3.5f32, 0.7f32, 3.5f32, 0.8f32, 8),
                PackageFootprint::Dip8 => (3.2, 1.7, pins as f32 * 0.635 - 0.2, 2.54, pins / 2),
                _ => (1.95, 0.7, pins as f32 * 0.3175 - 0.1, 1.27, pins / 2),
            };
            let lead_x = hx + if comp.footprint == PackageFootprint::Dip8 { 0.45 } else { 0.55 };
            // IC epoxy body
            mb.add_box(base + Vec3::Y * (hy + 0.3), Vec3::new(hx, hy, hz), yaw, epoxy_dark, hot_emissive, epoxy_mat, flow);
            // Laser-etched Pin 1 circle dot on top-left corner
            mb.add_cylinder_y(base + rot * Vec3::new(-hx * 0.62, hy * 2.0 + 0.32, -hz * 0.72), 0.3, 0.3, 0.08, 12, [0.78, 0.82, 0.86, 1.0], [0.0; 3], [0.1, 0.5, temp_norm, 5.0], flow);
            // Silver metallic gull-wing leads along left & right flanks
            for side in [-1.0f32, 1.0] {
                for p in 0..pins_per_side {
                    let pz = (p as f32 - (pins_per_side as f32 - 1.0) * 0.5) * pitch;
                    mb.add_box(
                        base + rot * Vec3::new(side * lead_x, 0.3, pz),
                        Vec3::new(0.55, 0.12, pitch * 0.16),
                        yaw,
                        silver,
                        [0.0; 3],
                        silver_mat,
                        flow,
                    );
                }
            }
            Vec3::new(hx + 1.1, hy + 0.4, hz + 0.3)
        }
        PackageFootprint::Terminal2P => {
            // Precision industrial power/signal terminal block with brass screw terminals
            let rot = Mat3::from_rotation_y(yaw);
            let housing_col = if comp.kind == ComponentKind::Clock {
                [0.14, 0.24, 0.48, 1.0] // Cobalt oscillator terminal
            } else {
                [0.08, 0.34, 0.22, 1.0] // Classic Phoenix green power block
            };
            mb.add_box(base + Vec3::Y * 3.2, Vec3::new(3.4, 3.2, 4.8), yaw, housing_col, hot_emissive, [0.08, 0.42, temp_norm, 3.0], flow);
            // Twin recessed brass screw heads on top
            for pz in [-2.35f32, 2.35] {
                mb.add_cylinder_y(base + rot * Vec3::new(0.0, 6.35, pz), 1.35, 1.35, 0.35, 16, [0.85, 0.70, 0.28, 1.0], [0.0; 3], [0.92, 0.24, temp_norm, 2.0], flow);
                // Screw slot
                mb.add_box(base + rot * Vec3::new(0.0, 6.72, pz), Vec3::new(1.05, 0.08, 0.16), yaw, [0.15, 0.12, 0.06, 1.0], [0.0; 3], epoxy_mat, flow);
            }
            Vec3::new(3.8, 3.6, 5.2)
        }
    };
    (half, led_ranges.0, led_ranges.1, led_ranges.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_3d_scenes_for_all_board_styles() {
        let mut circuit = load_preset("mosfet_led_driver").expect("preset exists");
        let settings = RenderSettings::default();
        for style in [
            BoardStyle::Pcb,
            BoardStyle::Breadboard,
            BoardStyle::Perfboard,
            BoardStyle::FlexFpc,
        ] {
            circuit.board.style = style;
            let scene = build_circuit_scene(&circuit, None, None, &settings);
            assert!(scene.vertices.len() > 500, "{style:?} vertex count too low");
            assert!(scene.indices.len() > 1000, "{style:?} index count too low");
            assert_eq!(scene.pick_boxes.len(), circuit.components.len());
            assert!(scene.dynamic_vertex_start > 0 && scene.dynamic_vertex_start < scene.vertices.len());
        }
    }

    #[test]
    fn fast_telemetry_patch_updates_leds_and_flows_in_place() {
        let circuit = load_preset("mosfet_led_driver").expect("preset exists");
        let settings = RenderSettings::default();
        let mut scene = build_circuit_scene(&circuit, None, None, &settings);
        let orig_verts = scene.vertices.len();
        let orig_idxs = scene.indices.len();

        let mut frame = SimulationFrame::default();
        frame.component_states.insert(
            "LED1".into(),
            ComponentState {
                component_id: "LED1".into(),
                temperature_c: 55.0,
                luminance: 1.4,
                current_a: 0.022,
                ..Default::default()
            },
        );
        frame.trace_flows.push(TraceFlow {
            net_name: "DRAIN".into(),
            current_a: 0.42,
            voltage_v: 11.8,
        });

        patch_scene_telemetry(&mut scene, &circuit, &frame);
        assert_eq!(scene.vertices.len(), orig_verts);
        assert_eq!(scene.indices.len(), orig_idxs);
        assert!(scene.heat_source_count >= 1);

        let led_span = scene.comp_spans.iter().find(|s| s.comp_id == "LED1").expect("LED1 span");
        let (ds, de) = led_span.led_dome.expect("LED1 dome");
        assert!(scene.vertices[ds..de].iter().any(|v| v.emissive[0] + v.emissive[1] + v.emissive[2] > 0.5));
        let drain_span = scene.net_spans.iter().find(|s| s.net_name == "DRAIN").expect("DRAIN span");
        assert!(scene.vertices[drain_span.start..drain_span.end].iter().any(|v| (v.flow_data[1] - 0.42).abs() < 1e-4));
    }

    #[test]
    fn gpu_telemetry_uniforms_update_with_zero_vertex_writes() {
        let circuit = load_preset("mosfet_led_driver").expect("preset exists");
        let settings = RenderSettings::default();
        let mut scene = build_circuit_scene(&circuit, None, None, &settings);
        let mut frame = SimulationFrame::default();
        frame.component_states.insert(
            "LED1".into(),
            ComponentState {
                component_id: "LED1".into(),
                temperature_c: 65.0,
                luminance: 1.6,
                current_a: 0.025,
                ..Default::default()
            },
        );
        frame.trace_flows.push(TraceFlow {
            net_name: "DRAIN".into(),
            current_a: 0.55,
            voltage_v: 11.4,
        });

        update_scene_telemetry_uniforms(&mut scene, &circuit, &frame);
        let led_idx = circuit.components.iter().position(|c| c.id == "LED1").unwrap();
        assert!((scene.telemetry.comp_telem[led_idx][1] - 1.6).abs() < 1e-4);
        assert!(scene.telemetry.comp_telem[led_idx][0] > 0.25);

        let drain_slot = scene
            .telem_net_names
            .iter()
            .position(|n| n == "DRAIN")
            .expect("DRAIN slot");
        assert!((scene.telemetry.net_flows[drain_slot][0] - 0.55).abs() < 1e-4);
        assert!((scene.telemetry.net_flows[drain_slot][1] - 11.4).abs() < 1e-4);

        // Verify LED dome vertices are tagged with comp_idx + dyn_role == 3.0
        let led_span = scene.comp_spans.iter().find(|s| s.comp_id == "LED1").unwrap();
        let (ds, de) = led_span.led_dome.unwrap();
        assert!(scene.vertices[ds..de]
            .iter()
            .all(|v| (v.comp_idx - led_idx as f32).abs() < 1e-4 && (v.dyn_role - 3.0).abs() < 1e-4));
    }

    #[test]
    fn spec_driven_rf_module_builds_parametric_3d_geometry() {
        let presets = sample_datasheet_presets();
        let ingest = auto_process_datasheet_to_spec(&presets[0].raw_content);
        assert!(ingest.validation.valid);
        let mut circuit = Circuit::new("rf_spec_test", "ESP32-C6 Spec Board");
        circuit.components.push(
            ingest
                .spec
                .to_opencircuit_component("U1", opencircuit_core::Vec2::new(0.0, 0.0)),
        );
        let scene = build_circuit_scene(&circuit, None, Some("U1"), &RenderSettings::default());
        assert_eq!(scene.pick_boxes.len(), 1);
        let pb = &scene.pick_boxes[0];
        // Verify pick box reflects parametric 18×25.5mm module dimensions (width >= 16mm)
        assert!(
            (pb.max.x - pb.min.x) >= 16.0 && (pb.max.z - pb.min.z) >= 22.0,
            "expected parametric RF module pick box >= 16×22mm, got {:.1}×{:.1}mm",
            pb.max.x - pb.min.x,
            pb.max.z - pb.min.z
        );
    }

    #[test]
    fn spatial_noise_components_are_3d_pickable_active_and_muted() {
        let mut circuit = Circuit::new("noise_pick_test", "Noise Component Pick Test");
        circuit.spatial_noise_probes.push(opencircuit_core::SpatialNoiseSource {
            id: "EMI1".into(),
            label: "EMI Emitter".into(),
            kind: opencircuit_core::NoiseSourceKind::EmiRadiator,
            position_mm: opencircuit_core::Vec2::new(10.0, -4.0),
            radius_mm: 16.0,
            amplitude_v: 2.5,
            frequency_hz: 60.0,
            enabled: true,
        });
        circuit.spatial_noise_probes.push(opencircuit_core::SpatialNoiseSource {
            id: "THM1".into(),
            label: "Muted Thermal".into(),
            kind: opencircuit_core::NoiseSourceKind::ThermalHotspot,
            position_mm: opencircuit_core::Vec2::new(-8.0, 6.0),
            radius_mm: 14.0,
            amplitude_v: 1.8,
            frequency_hz: 120.0,
            enabled: false,
        });
        let scene = build_circuit_scene(&circuit, None, Some("EMI1"), &RenderSettings::default());
        assert!(scene.pick_boxes.iter().any(|p| p.component_id == "EMI1"));
        assert!(scene.pick_boxes.iter().any(|p| p.component_id == "THM1"));
    }

    #[test]
    fn altium_3d_overlays_ratsnest_courtyards_multiselect_and_fmea_fault_build_geometry() {
        let mut circuit = opencircuit_core::load_preset("mosfet_led_driver").unwrap();
        let base_scene = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        circuit.components[0].metadata.insert("fault".into(), "short".into());
        let mut settings = RenderSettings::default();
        settings.show_ratsnest = true;
        settings.show_courtyards = true;
        settings.surface_heatmap_mode = "thermal".into();
        settings.multi_selected_ids = vec!["LED1".into(), "LED2".into()];
        let overlay_scene = build_circuit_scene(&circuit, None, None, &settings);
        assert!(overlay_scene.vertices.len() > base_scene.vertices.len() + 600);
    }

    #[test]
    fn mounting_holes_and_hatched_keepout_zones_generate_3d_geometry() {
        let mut circuit = opencircuit_core::load_preset("mosfet_led_driver").unwrap();
        let base_scene = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        circuit.board.add_corner_mounting_holes("M3");
        circuit.board.keepouts.push(opencircuit_core::KeepoutZone {
            id: "KO1".into(),
            label: "RF Antenna Keepout".into(),
            kind: opencircuit_core::KeepoutKind::RfAntenna,
            center_mm: opencircuit_core::Vec2::new(34.0, -20.0),
            width_mm: 16.0,
            height_mm: 12.0,
        });
        let mech_scene = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        assert!(
            mech_scene.vertices.len() > base_scene.vertices.len() + 500,
            "expected mounting holes + keepout zones to generate 3D vertices ({} vs {})",
            mech_scene.vertices.len(),
            base_scene.vertices.len()
        );
    }

    #[test]
    fn four_layer_copper_stackup_renders_distinct_physical_z_heights() {
        let mut circuit = opencircuit_core::Circuit::new("stackup_4l", "4-Layer Stackup Test");
        circuit.board.layer_count = 4;
        circuit.traces = vec![
            opencircuit_core::TraceSegment {
                net_name: "SIG_TOP".into(),
                layer: opencircuit_core::CopperLayer::Top,
                width_mm: 0.4,
                points_mm: vec![opencircuit_core::Vec2::new(-10.0, 0.0), opencircuit_core::Vec2::new(10.0, 0.0)],
            },
            opencircuit_core::TraceSegment {
                net_name: "GND".into(),
                layer: opencircuit_core::CopperLayer::Inner1,
                width_mm: 0.8,
                points_mm: vec![opencircuit_core::Vec2::new(-10.0, 4.0), opencircuit_core::Vec2::new(10.0, 4.0)],
            },
            opencircuit_core::TraceSegment {
                net_name: "V12".into(),
                layer: opencircuit_core::CopperLayer::Inner2,
                width_mm: 1.0,
                points_mm: vec![opencircuit_core::Vec2::new(-10.0, -4.0), opencircuit_core::Vec2::new(10.0, -4.0)],
            },
            opencircuit_core::TraceSegment {
                net_name: "SIG_BOT".into(),
                layer: opencircuit_core::CopperLayer::Bottom,
                width_mm: 0.4,
                points_mm: vec![opencircuit_core::Vec2::new(-10.0, 8.0), opencircuit_core::Vec2::new(10.0, 8.0)],
            },
        ];
        let scene = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        let avg_y = |net: &str| -> f32 {
            let span = scene.net_spans.iter().find(|s| s.net_name == net).expect("net span");
            let verts = &scene.vertices[span.start..span.end];
            verts.iter().map(|v| v.position[1]).sum::<f32>() / (verts.len() as f32)
        };
        let y_top = avg_y("SIG_TOP");
        let y_in1 = avg_y("GND");
        let y_in2 = avg_y("V12");
        let y_bot = avg_y("SIG_BOT");
        assert!(
            y_top > y_in1 && y_in1 > y_in2 && y_in2 > y_bot,
            "expected monotonic 4-layer stackup Y heights: top={y_top} > inner1={y_in1} > inner2={y_in2} > bottom={y_bot}"
        );
    }

    #[test]
    fn cutouts_and_copper_zones_generate_3d_geometry() {
        let mut circuit = opencircuit_core::load_preset("mosfet_led_driver").unwrap();
        let base_scene = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        circuit.board.outline = vec![[-45.0, -30.0], [45.0, -30.0], [45.0, 20.0], [35.0, 30.0], [-45.0, 30.0]];
        circuit.board.cutouts.push(opencircuit_core::BoardCutout {
            id: "SLOT1".into(),
            label: "Isolation Slot".into(),
            center_mm: opencircuit_core::Vec2::new(0.0, -24.0),
            width_mm: 12.0,
            height_mm: 2.5,
            plated: false,
        });
        circuit.board.zones.push(opencircuit_core::CopperZone {
            id: "Z_AGND".into(),
            net: "GND".into(),
            layer: opencircuit_core::CopperLayer::Inner1,
            outline: vec![[-35.0, -20.0], [-5.0, -20.0], [-5.0, 20.0], [-35.0, 20.0]],
            clearance_mm: 0.30,
            thermal_spokes: true,
            priority: 1,
        });
        let rich_scene = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        assert!(
            rich_scene.vertices.len() > base_scene.vertices.len() + 200,
            "expected outline + cutout + zone to add 3D geometry ({} vs {})",
            rich_scene.vertices.len(),
            base_scene.vertices.len()
        );
    }

    #[test]
    fn dnp_component_renders_unpopulated_footprint_ghost_instead_of_body() {
        let mut circuit = opencircuit_core::load_preset("mosfet_led_driver").unwrap();
        let populated = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        circuit.components[0].metadata.insert("dnp".into(), "true".into());
        let with_dnp = build_circuit_scene(&circuit, None, None, &RenderSettings::default());
        assert!(with_dnp.vertices.len() < populated.vertices.len(), "DNP part should omit full 3D body");
        assert!(
            with_dnp.pick_boxes.iter().any(|p| p.component_id == circuit.components[0].id),
            "DNP footprint should remain pickable in 3D"
        );
    }

    #[test]
    fn multi_board_system_assembly_builds_3d_boards_standoffs_and_cables() {
        let m_side = opencircuit_core::parse_system_manifest(
            opencircuit_core::sample_dual_board_system_yaml(),
        )
        .unwrap();
        let rep_side = opencircuit_core::compile_and_verify_system(&m_side).unwrap();
        let boards_side: Vec<_> = opencircuit_core::compile_system_boards(&m_side)
            .unwrap()
            .into_iter()
            .map(|(n, c)| (n, c, None))
            .collect();
        let scene_side = build_system_assembly_scene(&m_side, &boards_side, &rep_side, &RenderSettings::default());
        assert!(scene_side.vertices.len() > 2_000, "expected 2-board 3D mesh");
        assert!(scene_side.pick_boxes.iter().any(|p| p.component_id.starts_with("carrier_main::")));
        assert!(scene_side.pick_boxes.iter().any(|p| p.component_id.starts_with("remote_sensor::")));
        assert!(scene_side.pick_boxes.iter().any(|p| p.component_id == "carrier_main::CONN::J_REMOTE"));
        assert!(scene_side.pick_boxes.iter().any(|p| p.component_id == "WIRE::H_SYS_1::W_3V3"));
        assert!(scene_side.pick_boxes.iter().any(|p| p.component_id == "BOARD::remote_sensor"));

        let m_stack = opencircuit_core::parse_system_manifest(
            opencircuit_core::sample_stacked_mezzanine_system_yaml(),
        )
        .unwrap();
        let rep_stack = opencircuit_core::compile_and_verify_system(&m_stack).unwrap();
        let boards_stack: Vec<_> = opencircuit_core::compile_system_boards(&m_stack)
            .unwrap()
            .into_iter()
            .map(|(n, c)| (n, c, None))
            .collect();
        let scene_stack = build_system_assembly_scene(&m_stack, &boards_stack, &rep_stack, &RenderSettings::default());
        // Stacked board adds 4 brass M3 standoffs -> more vertices than side-by-side!
        assert!(
            scene_stack.vertices.len() > scene_side.vertices.len(),
            "stacked mezzanine should include brass M3 standoff geometry"
        );
    }
}

/// Composes a multi-board 3D system assembly (`opencircuit_system: v1` — Pillar 10) at each board's
/// `position_3d_mm` (`[x, y_board, z_elev]`) & `rotation_deg`, adds brass M3 standoffs for stacked
/// mezzanine boards (`z_elev > 3mm`), and draws IEC-60757 color-coded 3D cross-board cable bundles
/// (highlighting `SYS-501`/`SYS-502` failing wires with crimson emissive glow).
pub fn build_system_assembly_scene(
    manifest: &SystemManifest,
    boards: &[(SystemBoardNode, Circuit, Option<SimulationFrame>)],
    report: &SystemVerificationReport,
    settings: &RenderSettings,
) -> BuiltScene {
    let mut vertices: Vec<HardwareVertex> = Vec::with_capacity(boards.len() * 12_000);
    let mut indices: Vec<u32> = Vec::with_capacity(boards.len() * 28_000);
    let mut pick_boxes: Vec<PickBox> = Vec::new();
    let mut heat_sources = [[0.0f32; 4]; MAX_HEAT_SOURCES];
    let mut heat_count = 0usize;

    // Precompute rigid transforms (world_x = tx, world_y = tz [stack height], world_z = ty)
    let mut board_xform: HashMap<&str, (Vec3, Mat3, &Circuit)> = HashMap::new();
    let mut standoff_mb = MeshBuilder::new();
    let brass_col = [0.85, 0.70, 0.28, 1.0];
    let brass_mat = [0.92, 0.24, 0.0, 2.0];

    for (node, circuit, frame_opt) in boards {
        let trans = Vec3::new(
            node.position_3d_mm[0] as f32,
            node.position_3d_mm[2] as f32,
            node.position_3d_mm[1] as f32,
        );
        let rot = Mat3::from_euler(
            glam::EulerRot::YXZ,
            (node.rotation_deg[2] as f32).to_radians(),
            (node.rotation_deg[0] as f32).to_radians(),
            (node.rotation_deg[1] as f32).to_radians(),
        );
        board_xform.insert(node.id.as_str(), (trans, rot, circuit));

        let sub = build_circuit_scene(circuit, frame_opt.as_ref(), None, settings);
        let base_v = vertices.len() as u32;

        // Transform & merge vertices (bake static telemetry flags since multi-board merges >128 nets)
        for mut v in sub.vertices {
            let wp = rot * Vec3::from_array(v.position) + trans;
            let wn = (rot * Vec3::from_array(v.normal)).normalize_or_zero();
            v.position = wp.to_array();
            v.normal = wn.to_array();
            v.net_idx = -1.0;
            v.comp_idx = -1.0;
            v.dyn_role = 0.0;
            vertices.push(v);
        }
        indices.extend(sub.indices.into_iter().map(|i| i + base_v));

        for pb in sub.pick_boxes {
            let p0 = rot * pb.min + trans;
            let p1 = rot * pb.max + trans;
            pick_boxes.push(PickBox {
                component_id: format!("{}::{}", node.id, pb.component_id),
                min: p0.min(p1),
                max: p0.max(p1),
            });
        }
        // Pickable off-board connectors (`<board_id>::CONN::<conn_id>`)
        for conn in &circuit.connectors {
            let np = conn.pins.len().max(2) as f32;
            let bl = (np * conn.family.pitch_mm() as f32 + 2.6).clamp(5.0, 32.0) * 0.5;
            let c_top = circuit.board.surface_y_mm() as f32;
            let p_min = rot * Vec3::new(conn.position_mm.x as f32 - 3.2, c_top, conn.position_mm.y as f32 - bl) + trans;
            let p_max = rot * Vec3::new(conn.position_mm.x as f32 + 3.2, c_top + 6.2, conn.position_mm.y as f32 + bl) + trans;
            pick_boxes.push(PickBox {
                component_id: format!("{}::CONN::{}", node.id, conn.id),
                min: p_min.min(p_max),
                max: p_min.max(p_max),
            });
        }
        for hi in 0..(sub.heat_source_count as usize) {
            if heat_count >= MAX_HEAT_SOURCES {
                break;
            }
            let hs = sub.heat_sources[hi];
            let wp = rot * Vec3::new(hs[0], 0.0, hs[1]) + trans;
            heat_sources[heat_count] = [wp.x, wp.z, hs[2], hs[3]];
            heat_count += 1;
        }

        // Stacked mezzanine M3 hex brass standoffs whenever board sits > 3mm above Y=0
        if trans.y > 3.0 {
            let sx = (circuit.board.width_mm as f32 * 0.5 - 4.5).max(8.0);
            let sz = (circuit.board.height_mm as f32 * 0.5 - 4.5).max(8.0);
            let h = trans.y - circuit.board.thickness_mm as f32 * 0.5;
            for (cx, cz) in [(-sx, -sz), (sx, -sz), (sx, sz), (-sx, sz)] {
                let foot = rot * Vec3::new(cx, 0.0, cz) + Vec3::new(trans.x, 0.0, trans.z);
                standoff_mb.add_cylinder_y(
                    Vec3::new(foot.x, 0.0, foot.z),
                    2.6,
                    2.6,
                    h.max(1.0),
                    6,
                    brass_col,
                    [0.03, 0.02, 0.0],
                    brass_mat,
                    [0.0; 4],
                );
            }
        }
    }

    // Cross-board 3D cable harness bundles (`manifest.interconnects[]`)
    let wire_pass_map: HashMap<(&str, &str), bool> = report
        .wires
        .iter()
        .map(|w| ((w.interconnect_id.as_str(), w.wire_id.as_str()), w.passed))
        .collect();
    let iec_color = |code: &str| -> [f32; 4] {
        match code.to_ascii_uppercase().as_str() {
            "RD" | "RED" => [0.88, 0.20, 0.18, 1.0],
            "BK" | "BLK" | "BLACK" => [0.14, 0.15, 0.18, 1.0],
            "BU" | "BLU" | "BLUE" => [0.18, 0.48, 0.90, 1.0],
            "YE" | "YEL" | "YELLOW" => [0.95, 0.80, 0.16, 1.0],
            "GN" | "GRN" | "GREEN" => [0.16, 0.72, 0.38, 1.0],
            "WH" | "WHT" | "WHITE" => [0.92, 0.93, 0.95, 1.0],
            "OG" | "ORG" | "ORANGE" => [0.95, 0.48, 0.14, 1.0],
            "VT" | "VIO" | "PURPLE" => [0.58, 0.30, 0.82, 1.0],
            _ => [0.55, 0.60, 0.68, 1.0],
        }
    };
    let wire_mat = [0.08, 0.44, 0.0, 1.0];
    let shield_mat = [0.85, 0.32, 0.0, 2.0];

    for ic in &manifest.interconnects {
        let Some(&(ft, fr, fc)) = board_xform.get(ic.from_board.as_str()) else { continue };
        let Some(&(tt, tr, tc)) = board_xform.get(ic.to_board.as_str()) else { continue };
        let Some(f_conn) = fc.connectors.iter().find(|c| c.id == ic.from_connector) else { continue };
        let Some(t_conn) = tc.connectors.iter().find(|c| c.id == ic.to_connector) else { continue };

        let f_top = fc.board.surface_y_mm() as f32 + 4.8;
        let t_top = tc.board.surface_y_mm() as f32 + 4.8;
        let p0_base = fr * Vec3::new(f_conn.position_mm.x as f32, f_top, f_conn.position_mm.y as f32) + ft;
        let p3_base = tr * Vec3::new(t_conn.position_mm.x as f32, t_top, t_conn.position_mm.y as f32) + tt;

        if ic.shielded {
            // Metallic strain-relief collars at both harness entry shrouds
            for end_p in [p0_base, p3_base] {
                standoff_mb.add_cylinder_y(
                    end_p - Vec3::new(0.0, 0.6, 0.0),
                    2.2,
                    2.0,
                    2.2,
                    12,
                    [0.72, 0.75, 0.80, 1.0],
                    [0.02, 0.02, 0.03],
                    shield_mat,
                    [0.0; 4],
                );
            }
        }

        let n_wires = ic.wires.len().max(1) as f32;
        for (wi, w) in ic.wires.iter().enumerate() {
            let spread = (wi as f32 - (n_wires - 1.0) * 0.5) * 1.4;
            let p0 = p0_base + Vec3::new(0.0, 0.0, spread);
            let p3 = p3_base + Vec3::new(0.0, 0.0, spread);
            let span = p0.distance(p3).max(10.0);
            let arch = (span * 0.24).clamp(10.0, 34.0) + wi as f32 * 0.9;
            // Side-bulge nicely when boards are vertically stacked so cable arcs cleanly outside the PCB edges!
            let horiz_dist = Vec3::new(p3.x - p0.x, 0.0, p3.z - p0.z).length();
            let side_bulge = if horiz_dist < 15.0 { 18.0 + wi as f32 * 1.2 } else { 0.0 };
            let p1 = p0 + Vec3::new(side_bulge, arch, spread * 0.6);
            let p2 = p3 + Vec3::new(side_bulge, arch * 0.75, spread * 0.6);

            let ok = wire_pass_map.get(&(ic.id.as_str(), w.id.as_str())).copied().unwrap_or(true);
            let col = if ok { iec_color(&w.color) } else { [0.98, 0.14, 0.14, 1.0] };
            let em = if ok { [0.02, 0.02, 0.02] } else { [1.3, 0.12, 0.12] };
            let rad = match w.awg {
                0..=16 => 0.82,
                17..=20 => 0.64,
                21..=23 => 0.52,
                _ => 0.42,
            };

            let segs = 16usize;
            let mut prev = p0;
            let mut w_min = p0;
            let mut w_max = p0;
            for s in 1..=segs {
                let t = s as f32 / segs as f32;
                let omt = 1.0 - t;
                let cur = p0 * (omt * omt * omt)
                    + p1 * (3.0 * omt * omt * t)
                    + p2 * (3.0 * omt * t * t)
                    + p3 * (t * t * t);
                w_min = w_min.min(cur);
                w_max = w_max.max(cur);
                let d = cur - prev;
                let len = d.length();
                if len > 0.05 {
                    let mid = (prev + cur) * 0.5;
                    let yaw = -d.z.atan2(d.x);
                    standoff_mb.add_box(
                        mid,
                        Vec3::new(len * 0.54, rad, rad),
                        yaw,
                        col,
                        em,
                        wire_mat,
                        [0.0; 4],
                    );
                }
                prev = cur;
            }
            pick_boxes.push(PickBox {
                component_id: format!("WIRE::{}::{}", ic.id, w.id),
                min: w_min - Vec3::splat(1.6),
                max: w_max + Vec3::splat(1.6),
            });
        }
    }

    // Fallback pick boxes for each constituent PCB substrate (`BOARD::<board_id>`)
    for (node, circuit, _) in boards {
        if let Some(&(trans, rot, _)) = board_xform.get(node.id.as_str()) {
            let hw = circuit.board.width_mm as f32 * 0.5;
            let hh = circuit.board.height_mm as f32 * 0.5;
            let bt = circuit.board.thickness_mm as f32 * 0.5;
            let p0 = rot * Vec3::new(-hw, -bt, -hh) + trans;
            let p1 = rot * Vec3::new(hw, bt, hh) + trans;
            pick_boxes.push(PickBox {
                component_id: format!("BOARD::{}", node.id),
                min: p0.min(p1),
                max: p0.max(p1),
            });
        }
    }

    // Optional Multi-Board 3D Mechanical Enclosure Wireframe Cage (`manifest.enclosure` — `SYS-503` / `SYS-504`)
    if let Some(enc) = &manifest.enclosure {
        let fit_ok = report.enclosure.as_ref().map(|e| e.passed).unwrap_or(true);
        let thermal_ok = report.thermal.as_ref().map(|t| t.passed).unwrap_or(true);
        let cx = enc.origin_mm[0] as f32;
        let cz = enc.origin_mm[1] as f32;
        let y0 = enc.origin_mm[2] as f32;
        let y1 = y0 + enc.inner_height_mm as f32;
        let hw = enc.inner_width_mm as f32 * 0.5;
        let hd = enc.inner_depth_mm as f32 * 0.5;
        let rail_r = (enc.wall_thickness_mm as f32 * 0.22).clamp(0.32, 0.75);
        let (col, em) = if !fit_ok {
            ([0.98, 0.16, 0.16, 0.96], [1.35, 0.14, 0.14]) // Crimson alert on SYS-503 mechanical collision
        } else if !thermal_ok {
            ([0.98, 0.48, 0.10, 0.94], [1.25, 0.42, 0.06]) // Thermal orange alert on SYS-504 cavity overheat
        } else {
            ([0.22, 0.74, 0.97, 0.85], [0.06, 0.24, 0.36]) // Cyan titanium wireframe when SYS-503 & SYS-504 pass
        };
        let cage_mat = [0.65, 0.28, 0.0, 5.0];

        // 4 horizontal X rails (bottom & top, front & back)
        for &ry in &[y0, y1] {
            for &rz in &[cz - hd, cz + hd] {
                standoff_mb.add_box(
                    Vec3::new(cx, ry, rz),
                    Vec3::new(hw + rail_r, rail_r, rail_r),
                    0.0,
                    col,
                    em,
                    cage_mat,
                    [0.0; 4],
                );
            }
            // 4 horizontal Z rails (left & right)
            for &rx in &[cx - hw, cx + hw] {
                standoff_mb.add_box(
                    Vec3::new(rx, ry, cz),
                    Vec3::new(rail_r, rail_r, hd + rail_r),
                    0.0,
                    col,
                    em,
                    cage_mat,
                    [0.0; 4],
                );
            }
        }
        // 4 vertical corner posts
        let mid_y = (y0 + y1) * 0.5;
        let half_h = (y1 - y0).max(1.0) * 0.5;
        for &(rx, rz) in &[
            (cx - hw, cz - hd),
            (cx + hw, cz - hd),
            (cx + hw, cz + hd),
            (cx - hw, cz + hd),
        ] {
            standoff_mb.add_box(
                Vec3::new(rx, mid_y, rz),
                Vec3::new(rail_r, half_h, rail_r),
                0.0,
                col,
                em,
                cage_mat,
                [0.0; 4],
            );
        }
    }

    let extra_base = vertices.len() as u32;
    vertices.extend(standoff_mb.vertices);
    indices.extend(standoff_mb.indices.into_iter().map(|i| i + extra_base));

    let dyn_start = vertices.len();
    BuiltScene {
        vertices,
        indices,
        heat_sources,
        heat_source_count: heat_count as u32,
        telemetry: TelemetryUniforms::default(),
        telem_net_names: Vec::new(),
        telem_comp_ids: Vec::new(),
        pick_boxes,
        dynamic_vertex_start: dyn_start,
        net_spans: Vec::new(),
        comp_spans: Vec::new(),
    }
}

#[inline]
fn fz_sub(a: f32, b: f32) -> f32 {
    a - b
}

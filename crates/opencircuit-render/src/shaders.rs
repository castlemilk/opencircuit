/// Infinite studio backdrop + analytical anti-aliased CAD floor grid WGSL shader.
pub const GRID_SHADER_WGSL: &str = r#"
struct SceneUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // [time_s, render_mode, flow_intensity, thermal_blend]
    params0: vec4<f32>,
    // [show_flow, show_thermal, show_grid, heat_count]
    params1: vec4<f32>,
    // [bloom_intensity, exposure, aspect, has_selection]
    params2: vec4<f32>,
    // [flow_speed, flow_density, layer_explode, dark_stage]
    params3: vec4<f32>,
    heat_sources: array<vec4<f32>, 24>,
};

@group(0) @binding(0)
var<uniform> u: SceneUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = verts[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

struct FsOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@fragment
fn fs_main(in: VsOut) -> FsOut {
    let mode = i32(u.params0.y + 0.5);
    let show_grid = u.params1.z > 0.5;

    // Stylized studio radial backdrop per render mode
    let radial = length(in.uv - vec2<f32>(0.5, 0.46));
    // Mode 0: Crisp Swiss Gallery / Dieter Rams Warm-White Studio Cyclorama (kept <0.94 linear so HDR bloom never washes edges)
    var bg_center = vec3<f32>(0.92, 0.92, 0.91);
    var bg_edge   = vec3<f32>(0.84, 0.84, 0.83);
    var grid_minor = vec3<f32>(0.74, 0.74, 0.72);
    var grid_major = vec3<f32>(0.60, 0.60, 0.57);

    if (mode == 1) {
        // Thermal Vision backdrop
        bg_center = vec3<f32>(0.035, 0.015, 0.055);
        bg_edge   = vec3<f32>(0.010, 0.005, 0.020);
        grid_minor = vec3<f32>(0.14, 0.05, 0.20);
        grid_major = vec3<f32>(0.32, 0.10, 0.36);
    } else if (mode == 2) {
        // X-Ray Copper backdrop
        bg_center = vec3<f32>(0.020, 0.052, 0.085);
        bg_edge   = vec3<f32>(0.006, 0.016, 0.030);
        grid_minor = vec3<f32>(0.05, 0.20, 0.32);
        grid_major = vec3<f32>(0.10, 0.45, 0.68);
    } else if (mode == 3) {
        // Technical Blueprint CAD backdrop
        bg_center = vec3<f32>(0.040, 0.135, 0.275);
        bg_edge   = vec3<f32>(0.018, 0.068, 0.155);
        grid_minor = vec3<f32>(0.12, 0.34, 0.58);
        grid_major = vec3<f32>(0.26, 0.58, 0.88);
    } else if (mode == 4) {
        // RPDC Monograph Stipple: Pure gallery white paper (<0.94 linear so zero bloom halo bleeds over ink)
        bg_center = vec3<f32>(0.93, 0.93, 0.925);
        bg_edge   = vec3<f32>(0.89, 0.89, 0.885);
        grid_minor = vec3<f32>(0.80, 0.80, 0.78);
        grid_major = vec3<f32>(0.68, 0.68, 0.66);
    }

    // Obsidian stage: one near-black room for every view, so the only colour left is the board's own.
    let dark_stage = u.params3.w > 0.5;
    if (dark_stage) {
        bg_center = vec3<f32>(0.0072, 0.0072, 0.0080);
        bg_edge   = vec3<f32>(0.0020, 0.0020, 0.0022);
        grid_minor = vec3<f32>(0.030, 0.030, 0.033);
        grid_major = vec3<f32>(0.075, 0.075, 0.082);
    }
    let light_stage = !dark_stage && (mode == 0 || mode == 4);

    var color = mix(bg_center, bg_edge, smoothstep(0.05, 0.95, radial));
    var out_depth = 0.99999;

    // Compute ray-plane intersection & screen-space derivatives in UNIFORM control flow
    // (strictly required by WebGPU WGSL uniformity analysis!)
    let ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let p_near_h = u.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0);
    let p_far_h  = u.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let p_near = p_near_h.xyz / p_near_h.w;
    let p_far  = p_far_h.xyz / p_far_h.w;
    let rd = p_far - p_near;

    let floor_y = -1.6;
    let valid_dir = abs(rd.y) > 0.0001;
    let safe_rdy = select(0.0001, rd.y, valid_dir);
    let t = (floor_y - p_near.y) / safe_rdy;
    let hit = p_near + rd * clamp(t, 0.0, 1.0);

    let coord_minor = hit.xz / 5.0;
    let fw_minor = max(fwidth(coord_minor), vec2<f32>(0.001));
    let coord_major = hit.xz / 20.0;
    let fw_major = max(fwidth(coord_major), vec2<f32>(0.001));
    let fw_hit_z = max(fwidth(hit.z) * 1.6, 0.08);
    let fw_hit_x = max(fwidth(hit.x) * 1.6, 0.08);

    if (show_grid && valid_dir && t > 0.0 && t < 1.0) {
        let dist = length(hit.xz);
        let fade = exp(-dist * 0.0075);

        let g_minor = abs(fract(coord_minor - 0.5) - 0.5) / fw_minor;
        let line_minor = 1.0 - min(min(g_minor.x, g_minor.y), 1.0);

        let g_major = abs(fract(coord_major - 0.5) - 0.5) / fw_major;
        let line_major = 1.0 - min(min(g_major.x, g_major.y), 1.0);

        let axis_x = 1.0 - clamp(abs(hit.z) / fw_hit_z, 0.0, 1.0);
        let axis_z = 1.0 - clamp(abs(hit.x) / fw_hit_x, 0.0, 1.0);

        let shadow_strength = select(0.30, 0.13, light_stage);
        let shadow = smoothstep(56.0, 26.0, max(abs(hit.x), abs(hit.z) * 1.35)) * shadow_strength;
        color *= (1.0 - shadow);

        let minor_alpha = select(0.28, 0.42, light_stage);
        let major_alpha = select(0.55, 0.52, light_stage);
        color = mix(color, grid_minor, line_minor * minor_alpha * fade);
        color = mix(color, grid_major, line_major * major_alpha * fade);
        if (!dark_stage && mode != 0 && mode != 4) {
            color = mix(color, vec3<f32>(0.82, 0.24, 0.28), axis_x * 0.45 * fade);
            color = mix(color, vec3<f32>(0.18, 0.62, 0.92), axis_z * 0.45 * fade);
        }

        let clip = u.view_proj * vec4<f32>(hit, 1.0);
        out_depth = clamp(clip.z / clip.w, 0.0, 0.9999);
    }

    var out: FsOut;
    out.color = vec4<f32>(color, 1.0);
    out.depth = out_depth;
    return out;
}
"#;

/// Stylized Cook-Torrance PBR + Animated Current-Flow + Thermal Blackbody + X-Ray + Blueprint WGSL shader.
pub const HARDWARE_SHADER_WGSL: &str = r#"
struct SceneUniforms {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    // [time_s, render_mode, flow_intensity, thermal_blend]
    params0: vec4<f32>,
    // [show_flow, show_thermal, show_grid, heat_count]
    params1: vec4<f32>,
    // [bloom_intensity, exposure, aspect, has_selection]
    params2: vec4<f32>,
    // [flow_speed, flow_density, layer_explode, dark_stage]
    params3: vec4<f32>,
    heat_sources: array<vec4<f32>, 24>,
};

struct TelemetryUniforms {
    // [signed_current_a, node_voltage_v, 0, 0] for up to 128 nets
    net_flows: array<vec4<f32>, 128>,
    // [temp_norm, luminance, thermal_warn, 0] for up to 128 components
    comp_telem: array<vec4<f32>, 128>,
};

@group(0) @binding(0)
var<uniform> u: SceneUniforms;
@group(0) @binding(1)
var<uniform> telem: TelemetryUniforms;

struct VsIn {
    @location(0) position_net: vec4<f32>,
    @location(1) normal_comp: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) emissive_role: vec4<f32>,
    @location(4) material: vec4<f32>,
    @location(5) flow_data: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) emissive: vec3<f32>,
    @location(4) material: vec4<f32>,
    @location(5) flow_data: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    let pos = in.position_net.xyz;
    let net_idx = i32(floor(in.position_net.w + 0.5));
    let norm = in.normal_comp.xyz;
    let comp_idx = i32(floor(in.normal_comp.w + 0.5));
    let role = i32(floor(in.emissive_role.w + 0.5));

    var col = in.color;
    var em = in.emissive_role.xyz;
    var mat = in.material;
    var flow = in.flow_data;

    // GPU-driven copper trace / jumper wire live current & voltage flow (0 CPU vertex writes!)
    if (net_idx >= 0 && net_idx < 128 && abs(mat.w - 1.0) < 0.2) {
        let nf = telem.net_flows[net_idx];
        flow.y = nf.x;
        flow.z = nf.y;
    }

    // GPU-driven component thermal & LED optical luminance (0 CPU vertex writes!)
    if (comp_idx >= 0 && comp_idx < 128 && role > 0) {
        let ct = telem.comp_telem[comp_idx];
        let tn = ct.x;
        let lum = clamp(ct.y, 0.0, 2.4);
        let warn = ct.z > 0.5;
        if (role == 1) {
            mat.z = tn;
            if (warn) {
                em = vec3<f32>(1.4, 0.22, 0.04);
            } else if (tn > 0.45) {
                em = vec3<f32>((tn - 0.45) * 1.1, (tn - 0.45) * 0.22, 0.0);
            } else {
                em = vec3<f32>(0.0);
            }
        } else if (role == 2) {
            mat.z = tn * 0.7;
        } else if (role == 3) {
            // LED optical lens dome (in.emissive_role.xyz stores base LED RGB!)
            let rgb = in.emissive_role.xyz;
            let k = 0.55 + 0.35 * min(lum, 1.0);
            col = vec4<f32>(0.08 + rgb.r * k, 0.08 + rgb.g * k, 0.08 + rgb.b * k, 0.94);
            em = rgb * (lum * 1.15);
            mat.z = tn;
        } else if (role == 4) {
            // LED glowing semiconductor core die
            let rgb = in.emissive_role.xyz;
            em = rgb * (lum * 2.1) + vec3<f32>(lum * 0.12);
            mat.z = tn;
        } else if (role == 5) {
            // LED PCB light-spill halo disc (invisible when dark)
            let rgb = in.emissive_role.xyz;
            if (lum > 0.08) {
                col = vec4<f32>(rgb * 0.6, 0.38);
                em = rgb * (lum * 0.32);
            } else {
                col = vec4<f32>(0.0, 0.0, 0.0, 0.0);
                em = vec3<f32>(0.0);
            }
        }
    }

    out.clip_pos = u.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.normal = norm;
    out.color = col;
    out.emissive = em;
    out.material = mat;
    out.flow_data = flow;
    return out;
}

const PI: f32 = 3.14159265;

fn inferno_colormap(t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    let c0 = vec3<f32>(0.03, 0.02, 0.14);
    let c1 = vec3<f32>(0.34, 0.06, 0.43);
    let c2 = vec3<f32>(0.78, 0.22, 0.24);
    let c3 = vec3<f32>(0.98, 0.62, 0.08);
    let c4 = vec3<f32>(1.00, 0.97, 0.72);
    if (t < 0.25) {
        return mix(c0, c1, t * 4.0);
    } else if (t < 0.50) {
        return mix(c1, c2, (t - 0.25) * 4.0);
    } else if (t < 0.78) {
        return mix(c2, c3, (t - 0.50) / 0.28);
    } else {
        return mix(c3, c4, (t - 0.78) / 0.22);
    }
}

// Obsidian stage heat: cold is black, then ember, copper and white, so only the warm parts carry colour.
fn ember_colormap(t_in: f32) -> vec3<f32> {
    let t = clamp(t_in, 0.0, 1.0);
    let c0 = vec3<f32>(0.006, 0.006, 0.007);
    let c1 = vec3<f32>(0.110, 0.012, 0.006);
    let c2 = vec3<f32>(0.560, 0.080, 0.022);
    let c3 = vec3<f32>(0.960, 0.400, 0.120);
    let c4 = vec3<f32>(1.050, 0.940, 0.780);
    if (t < 0.22) {
        return mix(c0, c1, t / 0.22);
    } else if (t < 0.48) {
        return mix(c1, c2, (t - 0.22) / 0.26);
    } else if (t < 0.76) {
        return mix(c2, c3, (t - 0.48) / 0.28);
    } else {
        return mix(c3, c4, (t - 0.76) / 0.24);
    }
}

fn distribution_ggx(n_dot_h: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = (n_dot_h * n_dot_h * (a2 - 1.0) + 1.0);
    return a2 / max(PI * denom * denom, 0.0001);
}

fn fresnel_schlick(cos_theta: f32, f0: vec3<f32>) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(clamp(1.0 - cos_theta, 0.0, 1.0), 5.0);
}

fn eval_pbr_light(
    n: vec3<f32>,
    v: vec3<f32>,
    l: vec3<f32>,
    radiance: vec3<f32>,
    albedo: vec3<f32>,
    metallic: f32,
    roughness: f32,
) -> vec3<f32> {
    let h = normalize(v + l);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_v = max(dot(n, v), 0.001);
    let n_dot_h = max(dot(n, h), 0.0);
    let h_dot_v = max(dot(h, v), 0.0);

    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let d = distribution_ggx(n_dot_h, max(roughness, 0.08));
    let f = fresnel_schlick(h_dot_v, f0);
    let g = min(1.0, min(2.0 * n_dot_h * n_dot_v / max(h_dot_v, 0.001), 2.0 * n_dot_h * n_dot_l / max(h_dot_v, 0.001)));

    let spec = (d * g * f) / max(4.0 * n_dot_v * n_dot_l, 0.001);
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metallic);
    return (kd * albedo / PI + spec) * radiance * n_dot_l;
}

fn sample_board_heat(world_xz: vec2<f32>) -> f32 {
    let count = i32(u.params1.w + 0.5);
    var heat = 0.0;
    for (var i = 0; i < 24; i = i + 1) {
        if (i >= count) {
            break;
        }
        let hs = u.heat_sources[i];
        let d = length(world_xz - hs.xy);
        let sigma = max(hs.w, 4.0);
        let contrib = hs.z * exp(-(d * d) / (sigma * sigma));
        heat = max(heat, contrib);
    }
    return heat;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let time = u.params0.x;
    let mode = i32(u.params0.y + 0.5);
    let flow_intensity = u.params0.z;
    let thermal_blend = u.params0.w;
    let show_flow = u.params1.x > 0.5;
    let show_thermal = u.params1.y > 0.5;
    let dark_stage = u.params3.w > 0.5;

    let n = normalize(in.normal);
    // Compute screen-space normal crease derivative in uniform control flow for WebGPU Tint compliance
    let normal_edge = length(fwidth(n));
    if (in.color.a < 0.01) {
        discard;
    }
    let v = normalize(u.camera_pos.xyz - in.world_pos);
    let n_dot_v = max(dot(n, v), 0.001);
    let rim = pow(1.0 - n_dot_v, 3.2);

    var albedo = in.color.rgb;
    var metallic = in.material.x;
    var roughness = in.material.y;
    let comp_heat = in.material.z;
    let mat_id = i32(in.material.w + 0.5);

    // Subtle woven FR4 fiberglass micro-texture on PCB solder mask
    if (u.params3.w > 0.5 && mat_id == 3) {
        // Part bodies lose most of their own colour here; colour is kept for copper, lamps and faults.
        let grey = dot(albedo, vec3<f32>(0.299, 0.587, 0.114));
        albedo = mix(albedo, vec3<f32>(grey), 0.82) * 0.62;
    }
    if (mat_id == 0) {
        let weave = sin(in.world_pos.x * 5.2) * sin(in.world_pos.z * 5.2);
        roughness = clamp(roughness + weave * 0.03, 0.38, 0.82);
        albedo *= (1.0 + weave * 0.018);
        if (u.params3.w > 0.5) {
            // Matte black board: no weave, no hot spot, so copper and parts stay brightest.
            roughness = 0.74;
            albedo = in.color.rgb * 0.42;
        }
    }

    // Animated luminous electron/current flow along active copper traces
    let sel_state = in.flow_data.w;
    let any_selected = u.params2.w > 0.5;
    let flow_speed = max(u.params3.x, 0.05);
    let flow_density = max(u.params3.y, 0.15);
    var current_glow = vec3<f32>(0.0);
    if (mat_id == 1 && show_flow) {
        let arc_mm = in.flow_data.x;
        let curr_a = in.flow_data.y;
        let abs_i = abs(curr_a);
        let is_connected_trace = sel_state > 0.3 && sel_state < 0.85;
        if (abs_i > 0.00025 || is_connected_trace) {
            let dir = select(-1.0, 1.0, curr_a >= 0.0);
            let mag = max(clamp(log(1.0 + abs_i * 36.0) * 0.34, 0.0, 1.15), select(0.0, 0.55, is_connected_trace));
            let speed = (10.0 + mag * 22.0) * flow_speed * dir;
            let wave_phase = fract((arc_mm * flow_density - time * speed) * 0.16);
            let pulse = pow(smoothstep(0.0, 0.72, wave_phase) * smoothstep(1.0, 0.72, wave_phase), 1.5);
            var pulse_col = mix(vec3<f32>(0.04, 0.72, 0.95), vec3<f32>(0.96, 0.46, 0.08), clamp(abs_i * 2.0, 0.0, 1.0));
            if (dark_stage) {
                // Current is white light; only a heavy current warms toward copper.
                pulse_col = mix(vec3<f32>(0.96, 0.95, 0.92), vec3<f32>(1.0, 0.56, 0.30), clamp(abs_i * 1.4, 0.0, 1.0));
            } else if (is_connected_trace) {
                // High-contrast Swiss vermilion/signal pulse on traces directly feeding the probed component!
                pulse_col = vec3<f32>(0.98, 0.26, 0.16);
            }
            let boost = select(1.0, 1.75, is_connected_trace);
            current_glow = pulse_col * (0.16 + pulse * 1.55) * mag * flow_intensity * boost;
        }
    }

    // Animated precision probe focus reticle (material_id == 6)
    if (mat_id == 6) {
        let pulse = 0.72 + 0.28 * sin(time * 5.2);
        return vec4<f32>(in.color.rgb * 0.8 + in.emissive * pulse, in.color.a);
    }

    // Combine component self-heat with smooth board-wide Gaussian thermal plume
    let board_plume = sample_board_heat(in.world_pos.xz);
    let effective_heat = select(
        max(comp_heat, board_plume * 0.42),
        board_plume * 0.85,
        mat_id == 0
    );

    // === MODE 1: THERMAL VISION (FLIR INFERNO + ISOTHERM CONTOURS) ===
    if (mode == 1) {
        let heat_val = clamp(effective_heat * 0.96 + 0.04, 0.0, 1.0);
        var thermal_col = inferno_colormap(heat_val);
        if (dark_stage) { thermal_col = ember_colormap(smoothstep(0.10, 1.0, heat_val) * 0.35 + clamp((heat_val - 0.12) / 0.88, 0.0, 1.0) * 0.65) + vec3<f32>(0.010, 0.010, 0.011) * select(1.0, 0.0, mat_id == 0); }
        // Preserve crisp 3D component shading + subtle isotherm bands without blowing out to white
        let key_l = normalize(vec3<f32>(0.45, 0.82, 0.35));
        let shade = select(0.44 + 0.56 * max(dot(n, key_l), 0.0), 0.78 + 0.22 * max(dot(n, key_l), 0.0), mat_id == 0);
        let iso = abs(fract(heat_val * 9.0) - 0.5);
        let iso_line = smoothstep(0.032, 0.0, iso) * smoothstep(0.08, 0.25, heat_val);
        thermal_col = thermal_col * shade + select(vec3<f32>(0.24, 0.20, 0.38), vec3<f32>(0.10, 0.10, 0.105), dark_stage) * rim * 0.65;
        thermal_col += vec3<f32>(1.0, 0.92, 0.72) * iso_line * 0.16;
        let hot_boost = smoothstep(0.70, 1.0, heat_val) * 0.42;
        thermal_col *= (1.0 + hot_boost);
        return vec4<f32>(thermal_col + current_glow * 0.22, 1.0);
    }

    // === MODE 2: X-RAY COPPER LAYERS ===
    if (mode == 2) {
        var xray = vec3<f32>(0.02, 0.12, 0.20) * (0.35 + rim * 1.8);
        if (mat_id == 1) {
            // Vivid luminous copper traces
            xray = vec3<f32>(0.08, 0.72, 1.0) * 0.85 + current_glow * 1.5;
        } else if (mat_id == 2) {
            // Bright gold pads & IC leads
            xray = vec3<f32>(1.0, 0.74, 0.22) * (0.55 + rim * 1.1);
        } else if (mat_id == 4) {
            // Glowing LED optics
            xray = albedo * 0.35 + in.emissive * 1.1 + vec3<f32>(0.2, 0.8, 1.0) * rim;
        } else if (mat_id == 3) {
            // Translucent wireframe-like component shells
            xray = vec3<f32>(0.12, 0.36, 0.58) * (0.18 + rim * 2.2);
        } else if (mat_id == 5) {
            xray = vec3<f32>(0.40, 0.95, 1.0) * 0.8 + in.emissive;
        }
        if (dark_stage) {
            // Bodies fall back to faint glass; copper, brass, verdigris and cobalt say which layer a trace is on.
            xray = vec3<f32>(0.0045, 0.0045, 0.0050) + vec3<f32>(0.030, 0.031, 0.034) * rim;
            if (mat_id == 1) {
                xray = in.color.rgb * 0.95 + current_glow * 1.2;
            } else if (mat_id == 2) {
                xray = vec3<f32>(0.36, 0.37, 0.40) * (0.6 + rim);
            } else if (mat_id == 3) {
                xray = vec3<f32>(0.020, 0.020, 0.022) + vec3<f32>(0.20, 0.20, 0.22) * rim;
            } else if (mat_id == 4) {
                xray = albedo * 0.10 + in.emissive * 0.9 + vec3<f32>(0.30, 0.30, 0.32) * rim;
            } else if (mat_id == 5) {
                xray = vec3<f32>(0.30, 0.30, 0.31);
            }
        }
        return vec4<f32>(xray, 1.0);
    }

    // === MODE 3: TECHNICAL BLUEPRINT CAD ===
    if (mode == 3) {
        let key_l = normalize(vec3<f32>(0.5, 0.85, 0.35));
        let ndl = max(dot(n, key_l), 0.0);
        // Clean 3-band architectural cel step
        let cel = select(select(0.45, 0.74, ndl > 0.28), 1.0, ndl > 0.70);
        var bp_base = vec3<f32>(0.07, 0.22, 0.44);
        if (mat_id == 1) {
            bp_base = vec3<f32>(0.55, 0.88, 1.0);
        } else if (mat_id == 2) {
            bp_base = vec3<f32>(0.85, 0.94, 1.0);
        } else if (mat_id == 3) {
            bp_base = vec3<f32>(0.14, 0.36, 0.64);
        } else if (mat_id == 4) {
            bp_base = mix(vec3<f32>(0.35, 0.70, 1.0), albedo, 0.55);
        } else if (mat_id == 5) {
            bp_base = vec3<f32>(0.92, 0.97, 1.0);
        }
        let edge_ink = smoothstep(0.32, 0.68, rim);
        if (dark_stage) {
            var body = vec3<f32>(0.010, 0.010, 0.011);
            if (mat_id == 1) { body = vec3<f32>(0.62, 0.62, 0.61); }
            else if (mat_id == 2) { body = vec3<f32>(0.30, 0.30, 0.30); }
            else if (mat_id == 3) { body = vec3<f32>(0.030, 0.030, 0.032); }
            else if (mat_id == 5) { body = vec3<f32>(0.75, 0.75, 0.74); }
            let line = max(edge_ink * 0.8, smoothstep(0.10, 0.36, normal_edge));
            return vec4<f32>(mix(body * cel, vec3<f32>(0.82, 0.82, 0.80), line) + in.emissive * 0.4 + current_glow * 0.5, 1.0);
        }
        var col = bp_base * cel;
        col = mix(col, vec3<f32>(0.88, 0.96, 1.0), edge_ink * 0.85);
        col += in.emissive * 0.55 + current_glow * 0.9;
        return vec4<f32>(col, 1.0);
    }

    // === MODE 4: RPDC MONOGRAPH STIPPLE (ORDERED BAYER HALFTONE TECHNICAL INK) ===
    if (mode == 4) {
        let key_l = normalize(vec3<f32>(0.52, 0.84, 0.34));
        let ndl = clamp(dot(n, key_l) * 0.68 + 0.32, 0.0, 1.0);
        // 4x4 Bayer ordered dithering at 2x2 physical px cells (= 1 CSS px on Retina, crisp architectural dots!)
        let px = vec2<i32>(in.clip_pos.xy * 0.5) & vec2<i32>(3, 3);
        let bayer_idx = px.y * 4 + px.x;
        var bayer = array<f32, 16>(
             0.5/16.0,  8.5/16.0,  2.5/16.0, 10.5/16.0,
            12.5/16.0,  4.5/16.0, 14.5/16.0,  6.5/16.0,
             3.5/16.0, 11.5/16.0,  1.5/16.0,  9.5/16.0,
            15.5/16.0,  7.5/16.0, 13.5/16.0,  5.5/16.0
        );
        let threshold = bayer[clamp(bayer_idx, 0, 15)];
        var tone = ndl;
        if (mat_id == 0) {
            // Subtle architectural halftone substrate
            tone = 0.80 - (1.0 - ndl) * 0.22;
        } else if (mat_id == 1) {
            // High-contrast copper traces
            tone = 0.24;
        } else if (mat_id == 2) {
            // Crisp metallic pads & leads
            tone = 0.56;
        } else if (mat_id == 3) {
            // Rich sculpted component bodies
            tone = 0.48 * ndl + 0.06;
        } else if (mat_id == 4) {
            tone = 0.55 * ndl + 0.12;
        }
        let crease = smoothstep(0.16, 0.52, normal_edge);
        let silhouette = smoothstep(0.45, 0.78, rim);
        let edge_ink = max(crease * 0.92, silhouette * 0.95);
        let stipple_ink = select(0.0, 1.0, tone < threshold);
        let ink = max(stipple_ink, edge_ink);
        // True linear HDR space: 0.90 linear -> #F8F8F6 archival paper; 0.009 linear -> #19191B deep drafting ink!
        let paper_lin = vec3<f32>(0.90, 0.90, 0.895);
        let ink_lin = vec3<f32>(0.009, 0.009, 0.011);
        var mono_col = mix(paper_lin, ink_lin, ink);

        if (dark_stage) {
            mono_col = mix(vec3<f32>(0.74, 0.74, 0.72), vec3<f32>(0.0060, 0.0060, 0.0066), 1.0 - ink);
            if (mat_id == 0) { mono_col = mix(vec3<f32>(0.0060, 0.0060, 0.0066), vec3<f32>(0.13, 0.13, 0.135), stipple_ink); }
            if (mat_id == 4 && length(in.emissive) > 0.2) { mono_col = mix(mono_col, in.color.rgb * 0.85 + in.emissive * 0.35, 0.78); }
            if (sel_state > 0.85) { mono_col = mix(mono_col, vec3<f32>(0.95, 0.95, 0.93), 0.55); }
            else if (any_selected && mat_id != 0 && sel_state < 0.3) { mono_col *= 0.35; }
            return vec4<f32>(mono_col + current_glow * 0.4, 1.0);
        }

        // Selected component & connected signal flow pop in Swiss vermilion drafting ink!
        if (sel_state > 0.85) {
            let verm_lin = vec3<f32>(0.68, 0.032, 0.018);
            mono_col = mix(vec3<f32>(0.92, 0.84, 0.82), verm_lin, max(stipple_ink * 0.92, edge_ink));
        } else if (mat_id == 1 && sel_state > 0.3) {
            mono_col = vec3<f32>(0.72, 0.045, 0.024) + current_glow * 0.28;
        } else if (mat_id == 4 && length(in.emissive) > 0.2) {
            mono_col = mix(mono_col, in.color.rgb * 0.85 + in.emissive * 0.35, 0.78);
        } else if (any_selected && mat_id != 0) {
            mono_col = mix(mono_col, paper_lin, 0.42);
        }
        return vec4<f32>(mono_col, 1.0);
    }

    // === MODE 0: STUDIO PBR (SWISS GALLERY HARDWARE SHOWCASE) ===
    let key_dir  = normalize(vec3<f32>(0.62, 0.72, -0.32));
    let fill_dir = normalize(vec3<f32>(-0.72, 0.46, 0.35));
    let rim_dir  = normalize(vec3<f32>(-0.18, 0.52, -0.84));

    var key_col = vec3<f32>(2.45, 2.35, 2.22);
    var fill_col = vec3<f32>(0.58, 0.82, 1.18);
    var rim_col = vec3<f32>(0.88, 0.98, 1.18);
    if (dark_stage) {
        // Low neutral light from behind, so edges and copper carry the picture.
        key_col = vec3<f32>(1.35, 1.33, 1.30);
        fill_col = vec3<f32>(0.34, 0.35, 0.37);
        rim_col = select(vec3<f32>(0.85, 0.85, 0.87), vec3<f32>(0.42, 0.42, 0.44), mat_id == 0 || mat_id == 2);
    }
    var lo = vec3<f32>(0.0);
    lo += eval_pbr_light(n, v, key_dir,  key_col, albedo, metallic, roughness);
    lo += eval_pbr_light(n, v, fill_dir, fill_col, albedo, metallic, roughness);
    lo += eval_pbr_light(n, v, rim_dir,  rim_col, albedo, metallic, roughness);

    // Studio hemisphere sky/ground ambient IBL
    var hemi = mix(vec3<f32>(0.03, 0.04, 0.06), vec3<f32>(0.16, 0.19, 0.25), n.y * 0.5 + 0.5);
    if (dark_stage) { hemi = mix(vec3<f32>(0.02), vec3<f32>(0.13, 0.13, 0.14), n.y * 0.5 + 0.5); }
    let ambient = hemi * albedo * (1.0 - metallic * 0.65);

    // Stylized metallic specular rim sheen
    let rim_tint = mix(select(vec3<f32>(0.24, 0.42, 0.64), vec3<f32>(0.26, 0.26, 0.28), dark_stage), albedo, metallic);
    var color = ambient + lo + rim_tint * rim * (0.09 + metallic * 0.26);

    // LED optical dome internal Fresnel scatter
    if (mat_id == 4) {
        color += in.emissive * (0.85 + 0.45 * (1.0 - rim));
    } else {
        color += in.emissive;
    }

    // Add animated copper trace current streamlines
    color += current_glow;

    // Optional studio thermal heatmap overlay blend
    if (show_thermal && effective_heat > 0.03) {
        let heat_t = clamp(effective_heat * 1.1, 0.0, 1.0);
        let t_col = select(inferno_colormap(heat_t), ember_colormap(heat_t), dark_stage);
        let alpha = clamp(effective_heat * thermal_blend * 1.25, 0.0, 0.88);
        color = mix(color, t_col * 1.35, alpha);
    }

    // Component focus spotlight: subtly quiet background parts while lifting the probed component!
    if (sel_state > 0.85) {
        let pulse = 0.55 + 0.45 * sin(time * 4.5);
        color += select(vec3<f32>(0.24, 0.08, 0.05), vec3<f32>(0.15, 0.15, 0.15), dark_stage) * (0.35 + rim * 1.35 * pulse);
    } else if (any_selected && mat_id != 0 && sel_state < 0.2) {
        let luma = dot(color, vec3<f32>(0.299, 0.587, 0.114));
        color = mix(color, vec3<f32>(luma) * 0.92, 0.28);
    }

    return vec4<f32>(color, in.color.a);
}
"#;

/// HDR Emissive Bloom + ACES Filmic Tone-Mapping + Subtle Studio Vignette Post-Process WGSL shader.
pub const POST_SHADER_WGSL: &str = r#"
struct PostUniforms {
    // [bloom_intensity, exposure, texel_x, texel_y]
    params: vec4<f32>,
};

@group(0) @binding(0)
var hdr_tex: texture_2d<f32>;
@group(0) @binding(1)
var hdr_sampler: sampler;
@group(0) @binding(2)
var<uniform> post: PostUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = verts[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn bright_sample(uv: vec2<f32>) -> vec3<f32> {
    let c = textureSampleLevel(hdr_tex, hdr_sampler, clamp(uv, vec2<f32>(0.001), vec2<f32>(0.999)), 0.0).rgb;
    let peak = max(c.r, max(c.g, c.b));
    let knee = smoothstep(0.95, 1.85, peak);
    return c * knee;
}

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let bloom_strength = post.params.x;
    let exposure = post.params.y;
    let texel = post.params.zw;

    let base = textureSampleLevel(hdr_tex, hdr_sampler, in.uv, 0.0).rgb;

    // Smooth continuous golden-spiral Gaussian HDR bloom (zero ghost-ring artifacts!)
    var bloom = vec3<f32>(0.0);
    if (bloom_strength > 0.01) {
        var total_w = 0.0;
        let golden_angle = 2.39996323;
        for (var i = 0; i < 24; i = i + 1) {
            let fi = f32(i) + 0.5;
            let r = sqrt(fi / 24.0) * 11.0;
            let a = fi * golden_angle;
            let offset = vec2<f32>(cos(a), sin(a)) * r * texel;
            let w = exp(-(r * r) / 38.0);
            bloom += bright_sample(in.uv + offset) * w;
            total_w += w;
        }
        bloom /= max(total_w, 0.001);
    }

    var col = (base + bloom * bloom_strength * 0.55) * exposure;

    // Very subtle optical vignette (gentler on bright gallery surfaces so paper white stays crisp)
    let is_light_bg = dot(base, vec3<f32>(0.33, 0.33, 0.33)) > 0.75;
    let centered = in.uv - vec2<f32>(0.5, 0.5);
    let vig_amt = select(0.30, 0.06, is_light_bg);
    let vig = 1.0 - dot(centered, centered) * vig_amt;
    col *= clamp(vig, 0.78, 1.0);

    // Preserve pure gallery white while applying ACES Filmic rolloff to HDR LEDs & speculars
    let mapped = aces_filmic(col);
    col = mix(mapped, clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), select(0.0, 0.72, is_light_bg));
    col = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    return vec4<f32>(col, 1.0);
}
"#;

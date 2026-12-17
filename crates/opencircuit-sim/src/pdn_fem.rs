//! 2D Finite-Element Thermal + PDN IR-Drop PDE Solver & 1 MHz–5 GHz S-Parameter (S11/S21) RF Analyzer.

use opencircuit_core::{microstrip_impedance, total_net_length_mm, Circuit, ComponentKind, SimulationFrame};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy)]
struct C64 {
    re: f64,
    im: f64,
}

impl C64 {
    fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    fn add(self, o: Self) -> Self {
        Self::new(self.re + o.re, self.im + o.im)
    }
    fn sub(self, o: Self) -> Self {
        Self::new(self.re - o.re, self.im - o.im)
    }
    fn scale(self, k: f64) -> Self {
        Self::new(self.re * k, self.im * k)
    }
    fn div(self, o: Self) -> Self {
        let d = (o.re * o.re + o.im * o.im).max(1e-30);
        Self::new((self.re * o.re + self.im * o.im) / d, (self.im * o.re - self.re * o.im) / d)
    }
    fn cosh(self) -> Self {
        Self::new(self.re.cosh() * self.im.cos(), self.re.sinh() * self.im.sin())
    }
    fn sinh(self) -> Self {
        Self::new(self.re.sinh() * self.im.cos(), self.re.cosh() * self.im.sin())
    }
    fn norm(self) -> f64 {
        self.re.hypot(self.im)
    }
    fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalPdnFemResult {
    pub nx: usize,
    pub ny: usize,
    pub board_width_mm: f64,
    pub board_height_mm: f64,
    pub ambient_temp_c: f64,
    pub max_temp_c: f64,
    pub min_temp_c: f64,
    pub hotspot_mm: [f64; 2],
    pub max_ir_drop_mv: f64,
    pub max_current_density_a_mm2: f64,
    pub copper_conductivity_w_mk: f64,
    /// Row-major (ny x nx) steady-state board temperature field (°C).
    pub temp_grid_c: Vec<f32>,
    /// Row-major (ny x nx) PDN power-plane IR voltage drop field (mV).
    pub ir_drop_grid_mv: Vec<f32>,
    /// Row-major (ny x nx) PDN copper current density magnitude (A/mm²).
    pub current_density_grid: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SParamPoint {
    pub freq_mhz: f64,
    pub s11_db: f64,
    pub s21_db: f64,
    pub s21_phase_deg: f64,
    pub vswr: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SParamSweepResult {
    pub net_name: String,
    pub length_mm: f64,
    pub trace_width_mm: f64,
    pub z0_ohms: f64,
    pub z_ref_ohms: f64,
    pub effective_er: f64,
    pub worst_s11_db: f64,
    pub insertion_loss_1ghz_db: f64,
    pub bandwidth_3db_ghz: f64,
    pub points: Vec<SParamPoint>,
}

/// Solves coupled 2D steady-state PCB heat conduction (-k*t*∇²T + 2h(T-Tamb) = q'')
/// AND 2D PDN power-plane Poisson IR-drop (-σ*t*∇²V = -J_sink) on a 36×24 finite-difference mesh.
pub fn solve_board_thermal_pdn_fem(
    circuit: &Circuit,
    frame: &SimulationFrame,
) -> ThermalPdnFemResult {
    let nx = 36usize;
    let ny = 24usize;
    let bw_mm = circuit.board.width_mm.max(20.0);
    let bh_mm = circuit.board.height_mm.max(20.0);
    let dx_m = (bw_mm / nx as f64) * 1e-3;
    let dy_m = (bh_mm / ny as f64) * 1e-3;
    let cell_area_m2 = dx_m * dy_m;

    let t_amb = circuit.board.ambient_temp_c;
    // Effective in-plane thermal conductivity of multi-layer FR4 + copper planes (W/m·K)
    let k_eff = if circuit.board.gnd_copper_pour {
        24.0
    } else if circuit.board.layer_count >= 4 {
        16.0
    } else {
        8.5
    };
    let board_t_m = (circuit.board.thickness_mm.max(0.8)) * 1e-3;
    let h_conv = 14.0; // Natural convection (both top & bottom faces -> 2*h)

    let mut q_cell_w = vec![0.0f64; nx * ny];
    let mut i_sink_a = vec![0.0f64; nx * ny];
    let mut is_vsrc_anchor = vec![false; nx * ny];

    let mm_to_cell = |x_mm: f64, y_mm: f64| -> (usize, usize) {
        let u = ((x_mm + bw_mm * 0.5) / bw_mm).clamp(0.0, 0.9999);
        let v = ((y_mm + bh_mm * 0.5) / bh_mm).clamp(0.0, 0.9999);
        (((u * nx as f64) as usize).min(nx - 1), ((v * ny as f64) as usize).min(ny - 1))
    };

    // Deposit simulated component power (W) & PDN sink currents (A) onto mesh cells
    for comp in &circuit.components {
        let (cx, cy) = mm_to_cell(comp.position_mm.x, comp.position_mm.y);
        if comp.kind == ComponentKind::VoltageSource {
            is_vsrc_anchor[cy * nx + cx] = true;
            if cx + 1 < nx {
                is_vsrc_anchor[cy * nx + cx + 1] = true;
            }
            continue;
        }
        let st = frame.component_states.get(&comp.id);
        let p_w = st.map(|s| s.power_w.max(0.0)).unwrap_or(0.0);
        let i_a = st.map(|s| s.current_a.abs()).unwrap_or(0.0);

        // Spread heat smoothly over 3×3 local package footprint kernel (zero heap allocs!)
        let mut kernel = [(0usize, 0.0f64); 9];
        let mut k_idx = 0usize;
        let mut w_sum = 0.0;
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let gx = (cx as i32 + dx).clamp(0, (nx - 1) as i32) as usize;
                let gy = (cy as i32 + dy).clamp(0, (ny - 1) as i32) as usize;
                let w = if dx == 0 && dy == 0 { 1.0 } else { 0.35 };
                kernel[k_idx] = (gy * nx + gx, w);
                k_idx += 1;
                w_sum += w;
            }
        }
        let inv_w = 1.0 / w_sum;
        for (idx, w) in kernel {
            q_cell_w[idx] += p_w * (w * inv_w);
            i_sink_a[idx] += i_a * (w * inv_w);
        }
    }

    // Ensure at least one PDN Dirichlet supply anchor exists
    if !is_vsrc_anchor.iter().any(|&v| v) {
        is_vsrc_anchor[(ny / 2) * nx + 2] = true;
    }

    // Helper: 2D Red-Black Checkerboard SOR (breaks serial Gauss-Seidel FMA latency chains!)
    #[allow(clippy::too_many_arguments)]
    fn solve_rb_sor(
        grid: &mut [f64],
        rhs_src: &[f64],
        dirichlet: Option<&[bool]>,
        nx: usize,
        ny: usize,
        gx: f64,
        gy: f64,
        g_diag: f64,
        rhs_const: f64,
        omega: f64,
        clamp_nonneg: bool,
        max_iters: usize,
        tol: f64,
    ) {
        let inv_int = 1.0 / (g_diag + 2.0 * gx + 2.0 * gy);
        let mut inv_diag = vec![inv_int; nx * ny];
        for y in 0..ny {
            for x in 0..nx {
                if x == 0 || x + 1 == nx || y == 0 || y + 1 == ny {
                    let mut d = g_diag;
                    if x > 0 { d += gx; }
                    if x + 1 < nx { d += gx; }
                    if y > 0 { d += gy; }
                    if y + 1 < ny { d += gy; }
                    inv_diag[y * nx + x] = if d > 1e-12 { 1.0 / d } else { 0.0 };
                }
            }
        }

        for iter in 0..max_iters {
            let check_conv = iter >= 6 && (iter & 3) == 3;
            let mut max_diff = 0.0f64;

            for parity in 0..2 {
                // Vectorizable branchless interior Red/Black sweep (zero loop-carried dependency!)
                for y in 1..(ny - 1) {
                    let row = y * nx;
                    let x0 = 1 + ((y + parity) & 1);
                    let mut x = x0;
                    while x < nx - 1 {
                        let idx = row + x;
                        if dirichlet.map_or(false, |d| d[idx]) {
                            x += 2;
                            continue;
                        }
                        let sum_nb = rhs_const
                            + rhs_src[idx]
                            + gx * (grid[idx - 1] + grid[idx + 1])
                            + gy * (grid[idx - nx] + grid[idx + nx]);
                        let target = if clamp_nonneg {
                            (sum_nb * inv_int).max(0.0)
                        } else {
                            sum_nb * inv_int
                        };
                        let delta = omega * (target - grid[idx]);
                        grid[idx] += delta;
                        if check_conv {
                            let ad = delta.abs();
                            if ad > max_diff { max_diff = ad; }
                        }
                        x += 2;
                    }
                }
                // Boundary rows (matching parity)
                for y in [0usize, ny - 1] {
                    let row = y * nx;
                    let mut x = (y + parity) & 1;
                    while x < nx {
                        let idx = row + x;
                        if !dirichlet.map_or(false, |d| d[idx]) {
                            let mut sum_nb = rhs_const + rhs_src[idx];
                            if x > 0 { sum_nb += gx * grid[idx - 1]; }
                            if x + 1 < nx { sum_nb += gx * grid[idx + 1]; }
                            if y > 0 { sum_nb += gy * grid[idx - nx]; }
                            if y + 1 < ny { sum_nb += gy * grid[idx + nx]; }
                            let target = if clamp_nonneg {
                                (sum_nb * inv_diag[idx]).max(0.0)
                            } else {
                                sum_nb * inv_diag[idx]
                            };
                            let delta = omega * (target - grid[idx]);
                            grid[idx] += delta;
                            if check_conv { max_diff = max_diff.max(delta.abs()); }
                        }
                        x += 2;
                    }
                }
                // Left/right boundary columns (matching parity)
                for y in 1..(ny - 1) {
                    let row = y * nx;
                    for x in [0usize, nx - 1] {
                        if ((x + y) & 1) != parity {
                            continue;
                        }
                        let idx = row + x;
                        if dirichlet.map_or(false, |d| d[idx]) {
                            continue;
                        }
                        let mut sum_nb =
                            rhs_const + rhs_src[idx] + gy * (grid[idx - nx] + grid[idx + nx]);
                        if x > 0 { sum_nb += gx * grid[idx - 1]; }
                        if x + 1 < nx { sum_nb += gx * grid[idx + 1]; }
                        let target = if clamp_nonneg {
                            (sum_nb * inv_diag[idx]).max(0.0)
                        } else {
                            sum_nb * inv_diag[idx]
                        };
                        let delta = omega * (target - grid[idx]);
                        grid[idx] += delta;
                        if check_conv { max_diff = max_diff.max(delta.abs()); }
                    }
                }
            }

            if check_conv && max_diff < tol {
                break;
            }
        }
    }

    // Bilinear prolongation from coarse (nx/2 × ny/2) cell centers to fine (nx × ny) cell centers
    fn prolongate_2x(coarse: &[f64], fine: &mut [f64], nx: usize, ny: usize) {
        let cnx = nx / 2;
        let cny = ny / 2;
        for y in 0..ny {
            let fy = ((y as f64 + 0.5) * 0.5 - 0.5).clamp(0.0, (cny - 1) as f64);
            let cy0 = fy.floor() as usize;
            let cy1 = (cy0 + 1).min(cny - 1);
            let ty = fy - cy0 as f64;
            let r0 = cy0 * cnx;
            let r1 = cy1 * cnx;
            let row = y * nx;
            for x in 0..nx {
                let fx = ((x as f64 + 0.5) * 0.5 - 0.5).clamp(0.0, (cnx - 1) as f64);
                let cx0 = fx.floor() as usize;
                let cx1 = (cx0 + 1).min(cnx - 1);
                let tx = fx - cx0 as f64;
                let v0 = coarse[r0 + cx0] * (1.0 - tx) + coarse[r0 + cx1] * tx;
                let v1 = coarse[r1 + cx0] * (1.0 - tx) + coarse[r1 + cx1] * tx;
                fine[row + x] = v0 * (1.0 - ty) + v1 * ty;
            }
        }
    }

    // Aggregate 2×2 coarse finite-volume sources (exact energy & current conservation!)
    let cnx = nx / 2;
    let cny = ny / 2;
    let mut q_coarse = vec![0.0f64; cnx * cny];
    let mut i_coarse = vec![0.0f64; cnx * cny];
    let mut anchor_coarse = vec![false; cnx * cny];
    for cy in 0..cny {
        for cx in 0..cnx {
            let cidx = cy * cnx + cx;
            let f00 = (cy * 2) * nx + (cx * 2);
            let f01 = f00 + 1;
            let f10 = f00 + nx;
            let f11 = f10 + 1;
            q_coarse[cidx] = q_cell_w[f00] + q_cell_w[f01] + q_cell_w[f10] + q_cell_w[f11];
            i_coarse[cidx] = i_sink_a[f00] + i_sink_a[f01] + i_sink_a[f10] + i_sink_a[f11];
            anchor_coarse[cidx] = is_vsrc_anchor[f00]
                || is_vsrc_anchor[f01]
                || is_vsrc_anchor[f10]
                || is_vsrc_anchor[f11];
        }
    }

    // 1. Solve 2D Thermal PDE via 2-Level Full Multigrid + Red-Black Checkerboard SOR
    let gx_t = k_eff * board_t_m * (dy_m / dx_m);
    let gy_t = k_eff * board_t_m * (dx_m / dy_m);
    let g_conv = 2.0 * h_conv * cell_area_m2;
    let g_conv_amb = g_conv * t_amb;

    let mut temp_coarse = vec![t_amb; cnx * cny];
    solve_rb_sor(
        &mut temp_coarse,
        &q_coarse,
        None,
        cnx,
        cny,
        gx_t,
        gy_t,
        4.0 * g_conv,
        4.0 * g_conv_amb,
        1.64,
        false,
        48,
        2e-2,
    );
    let mut temp = vec![t_amb; nx * ny];
    prolongate_2x(&temp_coarse, &mut temp, nx, ny);
    solve_rb_sor(
        &mut temp,
        &q_cell_w,
        None,
        nx,
        ny,
        gx_t,
        gy_t,
        g_conv,
        g_conv_amb,
        1.72,
        false,
        80,
        2e-2,
    );

    // 2. Solve 2D PDN Copper Power-Plane IR-Drop PDE (-σ*t*∇²(ΔV) = +I_sink, ΔV = 0 at supply anchor)
    let plane_factor = if circuit.board.gnd_copper_pour { 1.0 } else { 0.22 };
    let sigma_t = 5.8e7 * 35e-6 * plane_factor;
    let gx_v = sigma_t * (dy_m / dx_m);
    let gy_v = sigma_t * (dx_m / dy_m);

    let mut v_coarse = vec![0.0f64; cnx * cny];
    solve_rb_sor(
        &mut v_coarse,
        &i_coarse,
        Some(&anchor_coarse),
        cnx,
        cny,
        gx_v,
        gy_v,
        0.0,
        0.0,
        1.66,
        true,
        56,
        1e-5,
    );
    let mut v_drop_v = vec![0.0f64; nx * ny];
    prolongate_2x(&v_coarse, &mut v_drop_v, nx, ny);
    for (v, &is_a) in v_drop_v.iter_mut().zip(is_vsrc_anchor.iter()) {
        if is_a {
            *v = 0.0;
        }
    }
    solve_rb_sor(
        &mut v_drop_v,
        &i_sink_a,
        Some(&is_vsrc_anchor),
        nx,
        ny,
        gx_v,
        gy_v,
        0.0,
        0.0,
        1.74,
        true,
        96,
        1e-5,
    );

    // Compute current density J = σ * |∇V| (A/mm²) and extract field extrema
    let mut max_temp = f64::NEG_INFINITY;
    let mut min_temp = f64::INFINITY;
    let mut hot_idx = 0usize;
    let mut max_ir_mv = 0.0f64;
    let mut max_j = 0.0f64;

    let mut temp_grid_c = Vec::with_capacity(nx * ny);
    let mut ir_drop_grid_mv = Vec::with_capacity(nx * ny);
    let mut current_density_grid = Vec::with_capacity(nx * ny);

    let dx_mm = bw_mm / nx as f64;
    let dy_mm = bh_mm / ny as f64;
    let sigma_a_per_v_mm = 5.8e4 * plane_factor; // S/mm

    for y in 0..ny {
        for x in 0..nx {
            let idx = y * nx + x;
            let tc = temp[idx];
            if tc > max_temp {
                max_temp = tc;
                hot_idx = idx;
            }
            if tc < min_temp {
                min_temp = tc;
            }
            let mv = (v_drop_v[idx] * 1000.0).max(0.0);
            if mv > max_ir_mv {
                max_ir_mv = mv;
            }
            let dvx = if x > 0 && x + 1 < nx {
                (v_drop_v[idx + 1] - v_drop_v[idx - 1]) / (2.0 * dx_mm)
            } else {
                0.0
            };
            let dvy = if y > 0 && y + 1 < ny {
                (v_drop_v[idx + nx] - v_drop_v[idx - nx]) / (2.0 * dy_mm)
            } else {
                0.0
            };
            let j_a_mm2 = sigma_a_per_v_mm * dvx.hypot(dvy);
            if j_a_mm2 > max_j {
                max_j = j_a_mm2;
            }

            temp_grid_c.push(tc as f32);
            ir_drop_grid_mv.push(mv as f32);
            current_density_grid.push(j_a_mm2 as f32);
        }
    }

    let hx = -bw_mm * 0.5 + ((hot_idx % nx) as f64 + 0.5) * dx_mm;
    let hy = -bh_mm * 0.5 + ((hot_idx / nx) as f64 + 0.5) * dy_mm;

    ThermalPdnFemResult {
        nx,
        ny,
        board_width_mm: bw_mm,
        board_height_mm: bh_mm,
        ambient_temp_c: t_amb,
        max_temp_c: max_temp,
        min_temp_c: min_temp,
        hotspot_mm: [hx, hy],
        max_ir_drop_mv: max_ir_mv,
        max_current_density_a_mm2: max_j,
        copper_conductivity_w_mk: k_eff,
        temp_grid_c,
        ir_drop_grid_mv,
        current_density_grid,
    }
}

/// Computes exact lossy microstrip 2-port S-parameters (S11 Return Loss, S21 Insertion Loss, VSWR)
/// from 1 MHz to 5 GHz for a routed net using skin-effect + FR4 dielectric loss ABCD matrices.
pub fn run_sparameter_sweep(
    circuit: &Circuit,
    net_name: &str,
    z_ref_ohms: f64,
) -> SParamSweepResult {
    let length_mm = total_net_length_mm(circuit, net_name).max(8.0);
    let trace_w_mm = circuit
        .traces
        .iter()
        .filter(|t| t.net_name == net_name)
        .map(|t| t.width_mm)
        .fold(f64::INFINITY, f64::min);
    let w_mm = if trace_w_mm.is_finite() { trace_w_mm } else { 0.45 };
    let h_mm = if circuit.board.layer_count >= 4 { 0.20 } else { 1.0 };
    let er = 4.2;
    let tan_delta = 0.018; // Standard FR4 loss tangent
    let (z0, e_eff) = microstrip_impedance(w_mm, h_mm, 0.035, er);
    let z_ref = z_ref_ohms.clamp(25.0, 120.0);

    let len_m = length_mm * 1e-3;
    let w_m = w_mm * 1e-3;
    const C0: f64 = 2.99792458e8;
    const MU0: f64 = 4.0 * PI * 1e-7;
    const SIGMA_CU: f64 = 5.8e7;

    let n_pts = 56usize;
    let f_start = 1e6_f64; // 1 MHz
    let f_stop = 5e9_f64; // 5 GHz
    let mut points = Vec::with_capacity(n_pts);

    let mut worst_s11_db = -120.0_f64;
    let mut il_1ghz_db = 0.0_f64;
    let mut bw_3db_ghz = 5.0_f64;
    let mut found_3db = false;

    for i in 0..n_pts {
        let u = i as f64 / (n_pts - 1) as f64;
        let freq = f_start * (f_stop / f_start).powf(u);

        // Skin-effect conductor loss α_c (Np/m) + FR4 dielectric loss α_d (Np/m)
        let r_s = (PI * freq * MU0 / SIGMA_CU).sqrt();
        let alpha_c = r_s / (z0 * w_m);
        let alpha_d = (PI * freq * e_eff.sqrt() / C0) * tan_delta;
        let alpha = alpha_c + alpha_d;
        let beta = 2.0 * PI * freq * e_eff.sqrt() / C0;

        let gamma_l = C64::new(alpha * len_m, beta * len_m);
        let a = gamma_l.cosh();
        let sh = gamma_l.sinh();
        let b = sh.scale(z0);
        let c = sh.scale(1.0 / z0);
        let d = a;

        let b_norm = b.scale(1.0 / z_ref);
        let c_norm = c.scale(z_ref);
        let denom = a.add(b_norm).add(c_norm).add(d);
        let s11 = a.add(b_norm).sub(c_norm).sub(d).div(denom);
        let s21 = C64::new(2.0, 0.0).div(denom);

        let s11_mag = s11.norm().clamp(1e-6, 0.9999);
        let s21_mag = s21.norm().clamp(1e-6, 1.0);
        let s11_db = 20.0 * s11_mag.log10();
        let s21_db = 20.0 * s21_mag.log10();
        let s21_phase_deg = s21.arg().to_degrees();
        let vswr = (1.0 + s11_mag) / (1.0 - s11_mag);

        if s11_db > worst_s11_db {
            worst_s11_db = s11_db;
        }
        if (freq - 1e9).abs() < 1.8e8 {
            il_1ghz_db = s21_db;
        }
        if !found_3db && s21_db <= -3.0 {
            bw_3db_ghz = freq * 1e-9;
            found_3db = true;
        }

        points.push(SParamPoint {
            freq_mhz: freq * 1e-6,
            s11_db,
            s21_db,
            s21_phase_deg,
            vswr,
        });
    }

    SParamSweepResult {
        net_name: net_name.to_string(),
        length_mm,
        trace_width_mm: w_mm,
        z0_ohms: z0,
        z_ref_ohms: z_ref,
        effective_er: e_eff,
        worst_s11_db,
        insertion_loss_1ghz_db: il_1ghz_db,
        bandwidth_3db_ghz: bw_3db_ghz,
        points,
    }
}

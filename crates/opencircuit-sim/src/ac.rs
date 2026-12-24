use opencircuit_core::*;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::ops::{AddAssign, Mul, SubAssign};

/// Lightweight zero-dependency IEEE-754 complex number for AC small-signal MNA.
#[derive(Clone, Copy, Debug)]
struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    #[inline]
    const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    #[inline]
    fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    #[inline]
    fn norm(self) -> f64 {
        self.re.hypot(self.im)
    }
    #[inline]
    fn arg(self) -> f64 {
        self.im.atan2(self.re)
    }
}

impl AddAssign for Complex {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.re += rhs.re;
        self.im += rhs.im;
    }
}

impl SubAssign for Complex {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.re -= rhs.re;
        self.im -= rhs.im;
    }
}

impl Mul for Complex {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: Self) -> Self {
        Self {
            re: self.re * rhs.re - self.im * rhs.im,
            im: self.re * rhs.im + self.im * rhs.re,
        }
    }
}

#[derive(Clone, Copy)]
enum AcElem {
    Conductance { p0: usize, p1: usize, g: f64 },
    Capacitor { p0: usize, p1: usize, c: f64, esr: f64 },
    Inductor { p0: usize, p1: usize, l: f64, dcr: f64 },
    VoltageSource { np: usize, nn: usize, row: usize, is_ac: bool },
    OpAmp { np: usize, nn: usize, nout: usize, av_dc: f64, f_pole: f64 },
}

/// Runs a small-signal AC frequency sweep (Bode magnitude in dB & phase in degrees)
/// across logarithmic decades from `ac_start_hz` to `ac_stop_hz`.
/// Pre-compiles flat integer MNA topology ONCE and reuses zero-allocation complex buffers.
pub fn run_ac_sweep(circuit: &Circuit, config: &SimulationConfig) -> Vec<AcFrequencyPoint> {
    let mut c = circuit.clone();
    c.rebuild_nets_from_pins();

    let mut node_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut node_names: Vec<String> = Vec::with_capacity(c.nets.len());
    let mut next_idx = 1usize;
    for net in &c.nets {
        if net.is_ground {
            continue;
        }
        node_index.insert(net.name.clone(), next_idx);
        node_names.push(net.name.clone());
        next_idx += 1;
    }
    let n_nodes = next_idx - 1;
    if n_nodes == 0 {
        return Vec::new();
    }

    let net_node = |net_name: &str| -> usize {
        if net_name.is_empty()
            || net_name.eq_ignore_ascii_case("GND")
            || net_name == "0"
            || net_name.eq_ignore_ascii_case("VSS")
        {
            return 0;
        }
        *node_index.get(net_name).unwrap_or(&0)
    };

    // Pre-compile AC elements ONCE before the frequency sweep (zero string lookups inside loop!)
    let mut elems: Vec<AcElem> = Vec::with_capacity(c.components.len());
    let mut vsrc_pos = 0usize;
    for comp in &c.components {
        let pnode = |pin: &str| -> usize { comp.pin_net(pin).map(&net_node).unwrap_or(0) };
        match comp.kind {
            ComponentKind::Resistor => {
                let r = if comp.params.primary_value.is_finite() {
                    comp.params.primary_value.clamp(1e-3, 1e12)
                } else {
                    1_000.0
                };
                elems.push(AcElem::Conductance {
                    p0: pnode("1"),
                    p1: pnode("2"),
                    g: 1.0 / r,
                });
            }
            ComponentKind::Capacitor => {
                let c_val = if comp.params.primary_value.is_finite() {
                    comp.params.primary_value.clamp(1e-12, 10.0)
                } else {
                    1e-6
                };
                let esr = if comp.params.parasitics.esr_ohms.is_finite() {
                    comp.params.parasitics.esr_ohms.clamp(1e-3, 1e6)
                } else {
                    1e-3
                };
                elems.push(AcElem::Capacitor {
                    p0: pnode("+"),
                    p1: pnode("-"),
                    c: c_val,
                    esr,
                });
            }
            ComponentKind::Inductor => {
                let l_val = if comp.params.primary_value.is_finite() {
                    comp.params.primary_value.clamp(1e-9, 1e3)
                } else {
                    1e-3
                };
                let dcr = if comp.params.parasitics.esr_ohms.is_finite() {
                    comp.params.parasitics.esr_ohms.clamp(0.05, 1e6)
                } else {
                    0.05
                };
                elems.push(AcElem::Inductor {
                    p0: pnode("1"),
                    p1: pnode("2"),
                    l: l_val,
                    dcr,
                });
            }
            ComponentKind::VoltageSource | ComponentKind::Clock => {
                let row = n_nodes + vsrc_pos;
                let is_ac = comp.params.waveform != WaveformKind::Dc || vsrc_pos == 0;
                vsrc_pos += 1;
                elems.push(AcElem::VoltageSource {
                    np: pnode("+"),
                    nn: pnode("-"),
                    row,
                    is_ac,
                });
            }
            ComponentKind::OpAmp => {
                let av_dc = comp.params.primary_value.clamp(100.0, 100_000.0);
                elems.push(AcElem::OpAmp {
                    np: pnode("IN+"),
                    nn: pnode("IN-"),
                    nout: pnode("OUT"),
                    av_dc,
                    f_pole: 1_000_000.0 / av_dc,
                });
            }
            ComponentKind::Diode | ComponentKind::Led => {
                elems.push(AcElem::Conductance {
                    p0: pnode("A"),
                    p1: pnode("K"),
                    g: 1.0 / 25.0,
                });
            }
            ComponentKind::Switch => {
                let r_on = if comp.params.primary_value.is_finite() {
                    comp.params.primary_value.clamp(1e-3, 1e9)
                } else {
                    0.05
                };
                let g = if comp.params.state_active { 1.0 / r_on } else { 1e-9 };
                elems.push(AcElem::Conductance {
                    p0: pnode("1"),
                    p1: pnode("2"),
                    g,
                });
            }
            _ => {}
        }
    }

    let dim = n_nodes + vsrc_pos;
    let f_start = config.ac_start_hz.max(1.0);
    let f_stop = config.ac_stop_hz.max(f_start * 10.0);
    let ppd = config.ac_points_per_decade.clamp(4, 60) as f64;
    let decades = (f_stop / f_start).log10();
    let total_pts = ((decades * ppd).ceil() as usize).clamp(8, 250);
    let freq_ratio = (f_stop / f_start).powf(1.0 / total_pts as f64);

    // Pre-allocate ONE set of flat complex scratch buffers for the entire sweep!
    let zero = Complex::new(0.0, 0.0);
    let mut y_buf = vec![zero; dim * dim];
    let mut rhs_buf = vec![zero; dim];
    let mut sol_buf = vec![zero; dim];
    let mut nz_cols: Vec<usize> = Vec::with_capacity(dim);

    let mut results = Vec::with_capacity(total_pts + 1);
    let mut freq = f_start;

    for step_i in 0..=total_pts {
        if step_i > 0 {
            freq *= freq_ratio;
        }
        let omega = 2.0 * PI * freq;

        y_buf.fill(zero);
        rhs_buf.fill(zero);

        for i in 0..n_nodes {
            y_buf[i * dim + i].re += 1e-10;
        }

        for &el in &elems {
            match el {
                AcElem::Conductance { p0, p1, g } => {
                    stamp_real(&mut y_buf, dim, p0, p1, g);
                }
                AcElem::Capacitor { p0, p1, c, esr } => {
                    let x = -1.0 / (omega * c);
                    let denom = esr * esr + x * x;
                    let y = Complex::new(esr / denom, -x / denom);
                    stamp_c(&mut y_buf, dim, p0, p1, y);
                }
                AcElem::Inductor { p0, p1, l, dcr } => {
                    let x = omega * l;
                    let denom = dcr * dcr + x * x;
                    let y = Complex::new(dcr / denom, -x / denom);
                    stamp_c(&mut y_buf, dim, p0, p1, y);
                }
                AcElem::VoltageSource { np, nn, row, is_ac } => {
                    if np == nn {
                        y_buf[row * dim + row].re -= 1.0;
                    } else {
                        if np > 0 {
                            y_buf[(np - 1) * dim + row].re += 1.0;
                            y_buf[row * dim + (np - 1)].re += 1.0;
                        }
                        if nn > 0 {
                            y_buf[(nn - 1) * dim + row].re -= 1.0;
                            y_buf[row * dim + (nn - 1)].re -= 1.0;
                        }
                        y_buf[row * dim + row].re -= 1e-3;
                        if is_ac {
                            rhs_buf[row].re = 1.0;
                        }
                    }
                }
                AcElem::OpAmp { np, nn, nout, av_dc, f_pole } => {
                    let ratio = freq / f_pole;
                    let denom = 1.0 + ratio * ratio;
                    let g_out = 1.0 / 25.0;
                    let g_av = Complex::new((g_out * av_dc) / denom, -(g_out * av_dc * ratio) / denom);
                    if nout > 0 {
                        let r = (nout - 1) * dim;
                        y_buf[r + (nout - 1)].re += g_out;
                        if np > 0 {
                            y_buf[r + (np - 1)] -= g_av;
                        }
                        if nn > 0 {
                            y_buf[r + (nn - 1)] += g_av;
                        }
                    }
                }
            }
        }

        if solve_complex_in_place(&mut y_buf, &mut rhs_buf, &mut sol_buf, &mut nz_cols, dim) {
            let mut magnitude_db = BTreeMap::new();
            let mut phase_deg = BTreeMap::new();
            for (idx, name) in node_names.iter().enumerate() {
                let v = sol_buf[idx];
                if !v.re.is_finite() || !v.im.is_finite() {
                    magnitude_db.insert(name.clone(), -240.0);
                    phase_deg.insert(name.clone(), 0.0);
                } else {
                    let mag = v.norm().max(1e-12);
                    magnitude_db.insert(name.clone(), 20.0 * mag.log10());
                    phase_deg.insert(name.clone(), v.arg().to_degrees());
                }
            }
            results.push(AcFrequencyPoint {
                frequency_hz: freq,
                magnitude_db,
                phase_deg,
            });
        }
    }

    results
}

#[inline]
fn stamp_real(m: &mut [Complex], dim: usize, n1: usize, n2: usize, g: f64) {
    if n1 > 0 {
        m[(n1 - 1) * dim + (n1 - 1)].re += g;
    }
    if n2 > 0 {
        m[(n2 - 1) * dim + (n2 - 1)].re += g;
    }
    if n1 > 0 && n2 > 0 {
        m[(n1 - 1) * dim + (n2 - 1)].re -= g;
        m[(n2 - 1) * dim + (n1 - 1)].re -= g;
    }
}

#[inline]
fn stamp_c(m: &mut [Complex], dim: usize, n1: usize, n2: usize, y: Complex) {
    if n1 > 0 {
        m[(n1 - 1) * dim + (n1 - 1)] += y;
    }
    if n2 > 0 {
        m[(n2 - 1) * dim + (n2 - 1)] += y;
    }
    if n1 > 0 && n2 > 0 {
        m[(n1 - 1) * dim + (n2 - 1)] -= y;
        m[(n2 - 1) * dim + (n1 - 1)] -= y;
    }
}

/// Zero-allocation sparse-aware complex Gaussian elimination with partial pivoting.
fn solve_complex_in_place(
    a: &mut [Complex],
    rhs: &mut [Complex],
    out: &mut [Complex],
    nz_cols: &mut Vec<usize>,
    n: usize,
) -> bool {
    for k in 0..n {
        let mut piv_row = k;
        let mut piv_n2 = a[k * n + k].norm_sqr();
        for r in (k + 1)..n {
            let v = a[r * n + k].norm_sqr();
            if v > piv_n2 {
                piv_n2 = v;
                piv_row = r;
            }
        }
        if piv_n2 < 1e-36 || !piv_n2.is_finite() {
            return false;
        }
        let rk = k * n;
        if piv_row != k {
            let rp = piv_row * n;
            for c in k..n {
                a.swap(rk + c, rp + c);
            }
            rhs.swap(k, piv_row);
        }

        let piv = a[rk + k];
        let inv_piv = Complex::new(piv.re / piv_n2, -piv.im / piv_n2);
        let rhs_k = rhs[k];

        nz_cols.clear();
        for c in (k + 1)..n {
            if a[rk + c].norm_sqr() > 1e-44 {
                nz_cols.push(c);
            }
        }

        for r in (k + 1)..n {
            let rr = r * n;
            let ark = a[rr + k];
            if ark.norm_sqr() < 1e-44 {
                continue;
            }
            let factor = ark * inv_piv;
            for &c in nz_cols.iter() {
                a[rr + c] -= factor * a[rk + c];
            }
            rhs[r] -= factor * rhs_k;
        }
    }

    for i in (0..n).rev() {
        let ri = i * n;
        let mut sum = rhs[i];
        for c in (i + 1)..n {
            sum -= a[ri + c] * out[c];
        }
        let diag = a[ri + i];
        let d2 = diag.norm_sqr();
        if d2 < 1e-36 || !d2.is_finite() {
            return false;
        }
        let val = sum * Complex::new(diag.re / d2, -diag.im / d2);
        if !val.re.is_finite() || !val.im.is_finite() {
            return false;
        }
        out[i] = val;
    }
    true
}

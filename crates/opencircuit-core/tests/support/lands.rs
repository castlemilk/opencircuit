//! Pads of the packages the test boards use, written out as numbers from KiCad 7's footprint library and turned
//! by hand to how OpenCircuit draws each part. Shares nothing with the exporter's own tables.
#![allow(dead_code)]

use opencircuit_core::*;

#[derive(Clone, Debug)]
pub struct Pad {
    /// Pin of the design, or empty when none is on it.
    pub pin: &'static str,
    /// Middle, relative to the part at 0 degrees; y down.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub corner: f64,
    pub drill: Option<f64>,
}

fn smd(pin: &'static str, x: f64, y: f64, w: f64, h: f64) -> Pad {
    Pad { pin, x, y, w, h, corner: (w.min(h) * 0.25).min(0.25), drill: None }
}

/// Square pad 1, round or oval others.
fn tht(pin: &'static str, x: f64, y: f64, w: f64, h: f64, drill: f64, square: bool) -> Pad {
    let corner = if square { 0.25 } else { w.min(h) * 0.5 };
    Pad { pin, x, y, w, h, corner, drill: Some(drill) }
}

fn soic(names: &[&'static str]) -> Vec<Pad> {
    let side = names.len() / 2;
    let first = -1.27 * (side as f64 - 1.0) / 2.0;
    (0..names.len())
        .map(|i| {
            let (x, row) = if i < side { (-2.475, i) } else { (2.475, names.len() - 1 - i) };
            smd(names[i], x, first + 1.27 * row as f64, 1.95, 0.6)
        })
        .collect()
}

pub fn pads(comp: &Component) -> Vec<Pad> {
    use ComponentKind as K;
    use PackageFootprint as F;
    match (comp.kind, comp.footprint) {
        (K::Resistor, F::Smd0603) => vec![smd("1", -0.825, 0.0, 0.8, 0.95), smd("2", 0.825, 0.0, 0.8, 0.95)],
        (K::Resistor, F::Smd1206) => vec![smd("1", -1.4625, 0.0, 1.125, 1.75), smd("2", 1.4625, 0.0, 1.125, 1.75)],
        (K::Resistor, F::AxialTht) => {
            vec![tht("1", -5.08, 0.0, 1.6, 1.6, 0.8, false), tht("2", 5.08, 0.0, 1.6, 1.6, 0.8, false)]
        }
        (K::Capacitor, F::Smd0603) => vec![smd("+", -0.775, 0.0, 0.9, 0.95), smd("-", 0.775, 0.0, 0.9, 0.95)],
        (K::Capacitor, F::ElectrolyticRadial) => {
            vec![tht("+", -1.75, 0.0, 1.6, 1.6, 0.8, true), tht("-", 1.75, 0.0, 1.6, 1.6, 0.8, false)]
        }
        (K::Inductor, F::InductorShielded) => vec![smd("1", -4.85, 0.0, 2.9, 5.4), smd("2", 4.85, 0.0, 2.9, 5.4)],
        // KiCad's pad 1 is the cathode, on the left; here the cathode is on the right.
        (K::Diode, F::Smd1206) => vec![smd("K", 1.4, 0.0, 1.25, 1.75), smd("A", -1.4, 0.0, 1.25, 1.75)],
        (K::Led, F::LedSmd) => vec![smd("K", 1.5, 0.0, 1.5, 2.6), smd("A", -1.5, 0.0, 1.5, 2.6)],
        (K::Led, F::Led5mm) => vec![tht("K", 1.27, 0.0, 1.8, 1.8, 0.9, true), tht("A", -1.27, 0.0, 1.8, 1.8, 0.9, false)],
        (K::MosfetN | K::MosfetP, F::To220) => vec![
            tht("G", -2.54, 0.0, 1.905, 2.0, 1.1, true),
            tht("D", 0.0, 0.0, 1.905, 2.0, 1.1, false),
            tht("S", 2.54, 0.0, 1.905, 2.0, 1.1, false),
        ],
        // Pins 1 and 2 at the bottom, 3 on top.
        (K::MosfetN | K::MosfetP, F::Sot23) => {
            vec![smd("G", -0.95, 0.9375, 0.6, 1.475), smd("S", 0.95, 0.9375, 0.6, 1.475), smd("D", 0.0, -0.9375, 0.6, 1.475)]
        }
        (K::BjtNpn, F::Sot23) => {
            vec![smd("B", -0.95, 0.9375, 0.6, 1.475), smd("E", 0.95, 0.9375, 0.6, 1.475), smd("C", 0.0, -0.9375, 0.6, 1.475)]
        }
        (K::OpAmp, F::Soic8) => soic(&["OUT", "IN-", "IN+", "V-", "", "", "", "V+"]),
        (K::LogicAnd | K::LogicOr | K::LogicNand | K::LogicXor, F::Soic8) => {
            soic(&["A", "B", "Y", "", "", "", "GND", "", "", "", "", "", "", "VCC"])
        }
        (K::LogicAnd | K::LogicOr | K::LogicNand | K::LogicXor, F::Dip8) => {
            let names = ["A", "B", "Y", "", "", "", "GND", "", "", "", "", "", "", "VCC"];
            (0..14)
                .map(|i| {
                    let (x, row) = if i < 7 { (-3.81, i) } else { (3.81, 13 - i) };
                    tht(names[i], x, 2.54 * (row as f64 - 3.0), 1.6, 1.6, 0.8, i == 0)
                })
                .collect()
        }
        (K::Switch, F::Terminal2P) => vec![
            tht("1", -2.25, -3.25, 2.0, 2.0, 1.1, false),
            tht("1", -2.25, 3.25, 2.0, 2.0, 1.1, false),
            tht("2", 2.25, -3.25, 2.0, 2.0, 1.1, false),
            tht("2", 2.25, 3.25, 2.0, 2.0, 1.1, false),
        ],
        (K::VoltageSource | K::CurrentSource | K::Clock, F::Terminal2P) => {
            vec![tht("+", 0.0, -2.54, 3.0, 3.0, 1.52, true), tht("-", 0.0, 2.54, 3.0, 3.0, 1.52, false)]
        }
        other => panic!("no pads written down for {other:?}"),
    }
}

/// A point given relative to a part, on the board.
pub fn on_board(comp: &Component, x: f64, y: f64) -> Vec2 {
    let (s, c) = comp.rotation_deg.to_radians().sin_cos();
    Vec2::new(comp.position_mm.x + x * c - y * s, comp.position_mm.y + x * s + y * c)
}

/// The pad as round-ended strokes that together have exactly its outline.
pub fn strokes(comp: &Component, p: &Pad) -> Vec<(Vec2, Vec2, f64)> {
    let (hx, hy) = (p.w * 0.5 - p.corner, p.h * 0.5 - p.corner);
    let rows = (hy / p.corner).ceil().max(1.0) as i32;
    let mut lines: Vec<((f64, f64), (f64, f64))> =
        (0..=rows).map(|i| -hy + 2.0 * hy * i as f64 / rows as f64).map(|y| ((-hx, y), (hx, y))).collect();
    lines.extend([((-hx, -hy), (-hx, hy)), ((hx, -hy), (hx, hy))]);
    lines.iter().map(|(a, b)| (on_board(comp, p.x + a.0, p.y + a.1), on_board(comp, p.x + b.0, p.y + b.1), p.corner)).collect()
}

/// The pad's filled middle and corner radius: a point when round, two ends when oval, else four corners.
pub fn core(comp: &Component, p: &Pad) -> (Vec<(f64, f64)>, f64) {
    let (hx, hy) = (p.w * 0.5 - p.corner, p.h * 0.5 - p.corner);
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let at = on_board(comp, p.x + sx * hx, p.y + sy * hy);
        if !out.iter().any(|q| (q.0 - at.x).hypot(q.1 - at.y) < 1e-6) {
            out.push((at.x, at.y));
        }
    }
    (out, p.corner)
}

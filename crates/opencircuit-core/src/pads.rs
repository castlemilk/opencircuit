//! Every pad and every drilled hole on a board, listed once.
//!
//! Gerber copper, solder mask, solder paste, the Excellon files, IPC-2581, KiCad and the copper audit all
//! read the two lists here, so a hole can't be one size in one file and another size, or missing, in the next.

use crate::model::*;
use std::collections::{BTreeMap, BTreeSet};

const ALL_LAYERS: [CopperLayer; 4] = [
    CopperLayer::Top,
    CopperLayer::Inner1,
    CopperLayer::Inner2,
    CopperLayer::Bottom,
];
/// Drill for the four corner holes of a board that declares no mounting holes.
const DEFAULT_CORNER_DRILL_MM: f64 = 2.5;
const DEFAULT_CORNER_INSET_MM: f64 = 4.2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadOwner {
    Component,
    Connector,
    /// Copper ring around a plated mounting hole.
    MountingHole,
    Testpoint,
}

/// One pad: a rectangle with rounded corners, which is a circle or an oval when the corners are round enough.
/// A pad with a hole is plated through and has copper on every layer.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardPad {
    /// "R1.1", "J1.2", "MH3" or "TP1"; "U1 pad 5" when no pin of the design is on it.
    pub label: String,
    /// Empty when nothing is assigned to the pad.
    pub net: String,
    pub owner: PadOwner,
    pub position_mm: Vec2,
    /// Width and height before `rotation_deg`.
    pub size_mm: Vec2,
    pub corner_mm: f64,
    /// Clockwise on the board as drawn, like a part's own rotation.
    pub rotation_deg: f64,
    pub drill_mm: Option<f64>,
    /// Center-to-center stroke vector for a routed plated slot (`G85`), before `rotation_deg`.
    pub slot_mm: Option<Vec2>,
    pub layers: Vec<CopperLayer>,
    /// Label of the pad this one is joined to inside the part, as the two leads on each side of a push button are.
    pub joined_inside: Option<String>,
    /// Whether the stencil opens over it.
    pub paste: bool,
    /// Columns and rows of openings in it.
    pub paste_windows: (u8, u8),
}

/// Solid copper: every point within `radius` of a filled core, which is a point, a line or a rectangle.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rounded {
    pub core: Vec<Vec2>,
    pub radius: f64,
}

impl BoardPad {
    fn round(label: String, net: String, owner: PadOwner, position_mm: Vec2, diameter_mm: f64) -> Self {
        Self {
            label,
            net,
            owner,
            position_mm,
            size_mm: Vec2::new(diameter_mm, diameter_mm),
            corner_mm: diameter_mm * 0.5,
            rotation_deg: 0.0,
            drill_mm: None,
            slot_mm: None,
            layers: Vec::new(),
            joined_inside: None,
            paste: false,
            paste_windows: (1, 1),
        }
    }

    pub fn is_round(&self) -> bool {
        self.size_mm.x - 2.0 * self.corner_mm < 1e-6 && self.size_mm.y - 2.0 * self.corner_mm < 1e-6
    }

    /// Shorter side.
    pub fn narrow_mm(&self) -> f64 {
        self.size_mm.x.min(self.size_mm.y)
    }

    /// The stencil openings over the pad. Several smaller ones let out the gas under a chip and keep it from floating:
    /// they cover 65 % of the pad, as KiCad's footprints have it.
    pub fn stencil(&self) -> Vec<BoardPad> {
        let (columns, rows) = (self.paste_windows.0.max(1), self.paste_windows.1.max(1));
        if !self.paste {
            return Vec::new();
        }
        if (columns, rows) == (1, 1) {
            return vec![self.clone()];
        }
        let step = Vec2::new(self.size_mm.x / columns as f64, self.size_mm.y / rows as f64);
        let round = |v: f64| (v * 0.65f64.sqrt() * 100.0).round() / 100.0;
        let size_mm = Vec2::new(round(step.x), round(step.y));
        let centre = |i: u8, count: u8, step: f64| (i as f64 - (count as f64 - 1.0) * 0.5) * step;
        (0..columns)
            .flat_map(|i| (0..rows).map(move |j| (i, j)))
            .map(|(i, j)| BoardPad {
                position_mm: Vec2::new(centre(i, columns, step.x), centre(j, rows, step.y)).rotate_deg(self.rotation_deg).add(self.position_mm),
                size_mm,
                corner_mm: (size_mm.x.min(size_mm.y) * 0.25).min(0.25),
                paste_windows: (1, 1),
                ..self.clone()
            })
            .collect()
    }

    pub(crate) fn copper(&self) -> Rounded {
        // A sharp corner is drawn with a 0.01 mm radius, since no Gerber line can be 0 wide.
        let radius = self.corner_mm.max(0.01).min(self.narrow_mm() * 0.5);
        let hx = self.size_mm.x * 0.5 - radius;
        let hy = self.size_mm.y * 0.5 - radius;
        let corners: &[(f64, f64)] = match (hx > 5e-7, hy > 5e-7) {
            (false, false) => &[(0.0, 0.0)],
            (true, false) => &[(-1.0, 0.0), (1.0, 0.0)],
            (false, true) => &[(0.0, -1.0), (0.0, 1.0)],
            (true, true) => &[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)],
        };
        let core = corners
            .iter()
            .map(|(x, y)| Vec2::new(x * hx, y * hy).rotate_deg(self.rotation_deg).add(self.position_mm))
            .collect();
        Rounded { core, radius }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HoleKind {
    Via,
    Lead,
    ConnectorPin,
    Mounting,
}

impl HoleKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Via => "vias",
            Self::Lead => "component leads",
            Self::ConnectorPin => "connector pins",
            Self::Mounting => "mounting holes",
        }
    }
}

/// One drilled hole, at the diameter the design asks for.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardHole {
    pub label: String,
    pub net: String,
    pub kind: HoleKind,
    pub position_mm: Vec2,
    /// When `Some(end)`, this is an Excellon `G85` routed slot from `position_mm` to `end`.
    pub slot_end_mm: Option<Vec2>,
    pub drill_mm: f64,
    /// Diameter of the copper around it; 0 when it has none.
    pub ring_mm: f64,
    /// Diameter that other copper stays out of: the ring, or the head and washer of an unplated mounting hole.
    pub keepout_mm: f64,
    pub plated: bool,
}

/// Hole for one lead of a through-hole part whose real pads aren't known, `None` for a surface-mount one.
fn placeholder_drill_mm(fp: PackageFootprint) -> Option<f64> {
    match fp {
        PackageFootprint::AxialTht
        | PackageFootprint::ElectrolyticRadial
        | PackageFootprint::Led5mm
        | PackageFootprint::Dip8 => Some(0.90),
        PackageFootprint::To220 => Some(1.10),
        PackageFootprint::Terminal2P => Some(1.50),
        PackageFootprint::Smd0603
        | PackageFootprint::Smd0805
        | PackageFootprint::Smd1206
        | PackageFootprint::LedSmd
        | PackageFootprint::Sot23
        | PackageFootprint::Soic8
        | PackageFootprint::Qfp32
        | PackageFootprint::InductorShielded => None,
    }
}

/// Pad diameter of a part whose real pads aren't known.
fn placeholder_pad_mm(fp: PackageFootprint) -> f64 {
    match fp {
        PackageFootprint::Smd0603 => 0.95,
        PackageFootprint::Smd0805 => 1.25,
        PackageFootprint::Smd1206 => 1.55,
        PackageFootprint::LedSmd => 1.30,
        PackageFootprint::Sot23 => 0.90,
        PackageFootprint::Soic8 => 0.85,
        PackageFootprint::Qfp32 => 0.60,
        PackageFootprint::InductorShielded => 2.40,
        PackageFootprint::AxialTht => 1.80,
        PackageFootprint::ElectrolyticRadial => 1.90,
        PackageFootprint::Led5mm => 1.80,
        PackageFootprint::To220 => 1.95,
        PackageFootprint::Dip8 => 1.60,
        PackageFootprint::Terminal2P => 2.40,
    }
}

/// Hole and pad diameter for one pin of a connector family that has a single usual pattern: one straight row
/// of through-hole pins at the family's pitch.
///
/// `None` for the rest. Those parts come in several shapes, or need slots, shield tabs or locating holes that
/// the design doesn't describe, so a guess would be a board the connector doesn't fit.
fn connector_pin_mm(family: ConnectorFamily) -> Option<(f64, f64)> {
    match family {
        ConnectorFamily::JstXh => Some((0.95, 1.70)),
        ConnectorFamily::PinHeader => Some((1.00, 1.70)),
        ConnectorFamily::TerminalBlock => Some((1.30, 2.60)),
        ConnectorFamily::MolexMicroFit
        | ConnectorFamily::UsbC
        | ConnectorFamily::Xt60
        | ConnectorFamily::SmaRf
        | ConnectorFamily::Custom => None,
    }
}

/// Why a connector's pins get no pads or holes, or `None` when they do.
pub fn connector_without_pads(conn: &ConnectorSpec) -> Option<String> {
    if conn.pins.is_empty() {
        return None;
    }
    if connector_pin_mm(conn.family).is_none() {
        return Some(format!(
            "Connector {} ({}) has {} pins, but no pads or holes are exported for it: its pattern depends on the exact part.",
            conn.id,
            conn.family.label(),
            conn.pins.len()
        ));
    }
    let in_order = conn.pins.iter().enumerate().all(|(i, p)| p.pin as usize == i + 1);
    (!in_order).then(|| {
        format!(
            "Connector {} needs its pins listed as 1 to {} in order, so no pads or holes are exported for it.",
            conn.id,
            conn.pins.len()
        )
    })
}

/// Position of a connector pin relative to the connector: one row along Y at rotation 0, as in the 3D view.
pub(crate) fn connector_pin_local_mm(conn: &ConnectorSpec, index: usize) -> Vec2 {
    let middle = (conn.pins.len() as f64 - 1.0) * 0.5;
    Vec2::new(0.0, (index as f64 - middle) * conn.family.pitch_mm())
}

/// Pads of one connector, in pin order. Empty when [`connector_without_pads`] gives a reason.
pub(crate) fn connector_pads(conn: &ConnectorSpec) -> Vec<BoardPad> {
    let Some((drill, pad)) = connector_pin_mm(conn.family).filter(|_| connector_without_pads(conn).is_none()) else {
        return Vec::new();
    };
    conn.pins
        .iter()
        .enumerate()
        .map(|(i, pin)| {
            let at = connector_pin_local_mm(conn, i).rotate_deg(conn.rotation_deg).add(conn.position_mm);
            let label = format!("{}.{}", conn.id, pin.pin);
            BoardPad {
                drill_mm: Some(drill),
                layers: ALL_LAYERS.to_vec(),
                ..BoardPad::round(label, pin.net.trim().to_string(), PadOwner::Connector, at, pad)
            }
        })
        .collect()
}

/// Pads of one part: those of its real package, or round placeholders on its pins when that isn't known.
pub fn component_pads(comp: &Component) -> Vec<BoardPad> {
    let layers = |drill: Option<f64>| if drill.is_some() { ALL_LAYERS.to_vec() } else { vec![CopperLayer::Top] };
    let world = |p: Vec2| p.rotate_deg(comp.rotation_deg).add(comp.position_mm);
    let Ok(pattern) = crate::footprints::land_pattern(comp) else {
        let drill_mm = placeholder_drill_mm(comp.footprint);
        return comp
            .pins
            .iter()
            .map(|pin| BoardPad {
                drill_mm,
                layers: layers(drill_mm),
                paste: drill_mm.is_none(),
                ..BoardPad::round(
                    format!("{}.{}", comp.id, pin.name),
                    pin.net_name.clone(),
                    PadOwner::Component,
                    world(pin.local_position_mm),
                    placeholder_pad_mm(comp.footprint),
                )
            })
            .collect();
    };
    pattern
        .lands
        .iter()
        .enumerate()
        .map(|(i, land)| {
            let pin = pattern.pins.iter().find(|(_, l)| pattern.lands[*l].number == land.number);
            let (label, net, joined_inside) = match pin {
                Some((name, first)) => {
                    let net = comp.pins.iter().find(|p| p.name == *name).map_or(String::new(), |p| p.net_name.clone());
                    // A pin with pads of several numbers names the pad too.
                    let leads = pattern.pins.iter().find(|(n, _)| n == name).is_some_and(|(_, l)| l == first);
                    let mut label = format!("{}.{name}", comp.id);
                    if !leads {
                        label = format!("{label} (pad {})", land.number);
                    }
                    if *first == i {
                        (label, net, None)
                    } else {
                        (format!("{label} (second pad {})", land.number), net, Some(label))
                    }
                }
                None => (format!("{} pad {}", comp.id, land.number), String::new(), None),
            };
            BoardPad {
                label,
                net,
                owner: PadOwner::Component,
                position_mm: world(pattern.local_mm(i)),
                size_mm: land.size_mm,
                corner_mm: land.corner_mm,
                rotation_deg: comp.rotation_deg + pattern.turn_deg,
                drill_mm: land.drill_mm,
                slot_mm: land.slot_mm,
                layers: layers(land.drill_mm),
                joined_inside,
                paste: land.drill_mm.is_none() && !pattern.bare,
                paste_windows: land.paste_windows,
            }
        })
        .collect()
}

/// Every pad on the board except the rings of vias.
pub fn board_pads(circuit: &Circuit) -> Vec<BoardPad> {
    let mut pads: Vec<BoardPad> = circuit.components.iter().flat_map(component_pads).collect();
    pads.extend(circuit.connectors.iter().flat_map(connector_pads));
    for h in circuit.board.mounting_holes.iter().filter(|h| h.plated && h.pad_mm > h.drill_mm) {
        pads.push(BoardPad {
            drill_mm: Some(h.drill_mm),
            layers: ALL_LAYERS.to_vec(),
            ..BoardPad::round(h.id.clone(), String::new(), PadOwner::MountingHole, h.position_mm, h.pad_mm)
        });
    }
    for tp in &circuit.board.testpoints {
        pads.push(BoardPad {
            layers: vec![match tp.side {
                TestpointSide::Top => CopperLayer::Top,
                TestpointSide::Bottom => CopperLayer::Bottom,
            }],
            ..BoardPad::round(tp.id.clone(), tp.net.clone(), PadOwner::Testpoint, tp.position_mm, tp.diameter_mm)
        });
    }
    pads
}

/// Mounting holes, including the four corner holes a board gets when it declares none.
pub(crate) fn mounting_holes(board: &BoardConfig) -> Vec<BoardHole> {
    if !board.mounting_holes.is_empty() {
        return board
            .mounting_holes
            .iter()
            .map(|h| BoardHole {
                label: h.id.clone(),
                net: String::new(),
                kind: HoleKind::Mounting,
                position_mm: h.position_mm,
                slot_end_mm: None,
                drill_mm: h.drill_mm,
                ring_mm: if h.plated { h.pad_mm } else { 0.0 },
                keepout_mm: h.pad_mm.max(h.drill_mm),
                plated: h.plated,
            })
            .collect();
    }
    let mx = board.width_mm * 0.5 - DEFAULT_CORNER_INSET_MM;
    let my = board.height_mm * 0.5 - DEFAULT_CORNER_INSET_MM;
    [(-mx, -my), (mx, -my), (mx, my), (-mx, my)]
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| BoardHole {
            label: format!("corner hole {}", i + 1),
            net: String::new(),
            kind: HoleKind::Mounting,
            position_mm: Vec2::new(x, y),
            slot_end_mm: None,
            drill_mm: DEFAULT_CORNER_DRILL_MM,
            ring_mm: 0.0,
            keepout_mm: DEFAULT_CORNER_DRILL_MM,
            plated: false,
        })
        .collect()
}

/// Every hole to drill, each at its own diameter. The same hole asked for twice is listed once.
pub fn board_holes(circuit: &Circuit) -> Vec<BoardHole> {
    let mut holes: Vec<BoardHole> = circuit
        .vias
        .iter()
        .enumerate()
        .map(|(i, v)| BoardHole {
            label: format!("via {}", i + 1),
            net: v.net_name.clone(),
            kind: HoleKind::Via,
            position_mm: v.position_mm,
            slot_end_mm: None,
            drill_mm: v.drill_diameter_mm,
            ring_mm: v.outer_diameter_mm,
            keepout_mm: v.outer_diameter_mm,
            plated: true,
        })
        .collect();
    for pad in board_pads(circuit) {
        let kind = match pad.owner {
            PadOwner::Component => HoleKind::Lead,
            PadOwner::Connector => HoleKind::ConnectorPin,
            PadOwner::MountingHole | PadOwner::Testpoint => continue,
        };
        if let Some(drill_mm) = pad.drill_mm {
            let (position_mm, slot_end_mm) = match pad.slot_mm {
                Some(stroke) if stroke.x.hypot(stroke.y) > 1e-4 => {
                    let half = Vec2::new(stroke.x * 0.5, stroke.y * 0.5).rotate_deg(pad.rotation_deg);
                    (
                        Vec2::new(pad.position_mm.x - half.x, pad.position_mm.y - half.y),
                        Some(pad.position_mm.add(half)),
                    )
                }
                _ => (pad.position_mm, None),
            };
            holes.push(BoardHole {
                label: pad.label,
                net: pad.net,
                kind,
                position_mm,
                slot_end_mm,
                drill_mm,
                ring_mm: pad.size_mm.x.min(pad.size_mm.y),
                keepout_mm: pad.size_mm.x.max(pad.size_mm.y),
                plated: true,
            });
        }
    }
    holes.extend(mounting_holes(&circuit.board));
    let mut seen = BTreeSet::new();
    holes.retain(|h| seen.insert((micrometres(h.position_mm.x), micrometres(h.position_mm.y), micrometres(h.drill_mm), h.plated)));
    holes
}

/// Resolution of the drill files.
pub(crate) fn micrometres(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

/// Reads an Excellon file the way a drilling machine does: position (Y up), optional G85 slot end, and tool diameter, in mm.
fn read_excellon(text: &str) -> Result<Vec<(Vec2, Option<Vec2>, f64)>, String> {
    let mut tools: BTreeMap<u32, f64> = BTreeMap::new();
    let mut active = None;
    let mut hits = Vec::new();
    let parse_xy = |s: &str, bad: &dyn Fn() -> String| -> Result<Vec2, String> {
        let rest = s.strip_prefix('X').ok_or_else(bad)?;
        let (x, y) = rest.split_once('Y').ok_or_else(bad)?;
        Ok(Vec2::new(x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?))
    };
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(';')) {
        let bad = || format!("the drill file has a line that can't be read: {line}");
        if let Some(rest) = line.strip_prefix('T') {
            match rest.split_once('C') {
                Some((n, d)) => {
                    tools.insert(n.parse().map_err(|_| bad())?, d.parse().map_err(|_| bad())?);
                }
                None => {
                    let n: u32 = rest.parse().map_err(|_| bad())?;
                    active = tools.get(&n).copied();
                    if active.is_none() && n != 0 {
                        return Err(format!("the drill file uses tool {n}, which it doesn't define"));
                    }
                }
            }
        } else if line.starts_with('X') {
            let tool = active.ok_or("the drill file drills before it picks a tool")?;
            if let Some((a, b)) = line.split_once("G85") {
                hits.push((parse_xy(a, &bad)?, Some(parse_xy(b, &bad)?), tool));
            } else {
                hits.push((parse_xy(line, &bad)?, None, tool));
            }
        } else if !matches!(line, "M48" | "METRIC,TZ" | "%" | "G90" | "G05" | "M30") {
            return Err(bad());
        }
    }
    Ok(hits)
}

/// Reads the drill files back and compares every hole with the design: position, diameter and plating, with none
/// missing and none extra. Returns one sentence for each difference.
///
/// What should be there is taken straight from the vias, parts, connectors and mounting holes, not from
/// [`board_holes`], which the files are written from.
pub fn check_drill_files(circuit: &Circuit, plated: &str, unplated: Option<&str>) -> Vec<String> {
    struct Hit {
        drill_um: i64,
        slot_end_um: Option<(i64, i64)>,
        plated: bool,
        wanted: bool,
    }
    let mut faults = Vec::new();
    let mut hits: BTreeMap<(i64, i64), Vec<Hit>> = BTreeMap::new();
    for (text, plated) in [(Some(plated), true), (unplated, false)] {
        match text.map_or(Ok(Vec::new()), read_excellon) {
            Ok(found) => {
                for (at, end, d) in found {
                    let slot_end_um = end.map(|e| (micrometres(e.x), micrometres(-e.y)));
                    hits.entry((micrometres(at.x), micrometres(-at.y)))
                        .or_default()
                        .push(Hit { drill_um: micrometres(d), slot_end_um, plated, wanted: false });
                }
            }
            Err(e) => faults.push(e),
        }
    }

    let mut want = |label: &str, at: Vec2, slot_end: Option<Vec2>, drill_mm: f64, plated: bool| {
        let (x, y, um) = (micrometres(at.x), micrometres(at.y), micrometres(drill_mm));
        let want_end = slot_end.map(|e| (micrometres(e.x), micrometres(e.y)));
        let finish = |plated: bool| if plated { "plated" } else { "unplated" };
        let mut other = None;
        // The file rounds to 1 µm, so the next micrometre over is the same hole.
        for key in (x - 1..=x + 1).flat_map(|i| (y - 1..=y + 1).map(move |j| (i, j))) {
            for hit in hits.get_mut(&key).into_iter().flatten() {
                let end_ok = match (hit.slot_end_um, want_end) {
                    (None, None) => true,
                    (Some((hx, hy)), Some((wx, wy))) => (hx - wx).abs() <= 1 && (hy - wy).abs() <= 1,
                    _ => false,
                };
                if hit.plated == plated && (hit.drill_um - um).abs() <= 1 && end_ok {
                    hit.wanted = true;
                    return;
                }
                other = Some(format!("{:.3} mm {}", hit.drill_um as f64 / 1000.0, finish(hit.plated)));
            }
        }
        let place = format!("({:.3}, {:.3})", at.x, at.y);
        faults.push(match other {
            Some(o) => format!("{label} at {place} needs a {drill_mm:.3} mm {} hole, but the drill files have a {o} one there", finish(plated)),
            None => format!("{label} at {place} needs a {drill_mm:.3} mm {} hole, but the drill files have none there", finish(plated)),
        });
    };
    for (i, v) in circuit.vias.iter().enumerate() {
        want(&format!("Via {}", i + 1), v.position_mm, None, v.drill_diameter_mm, true);
    }
    for comp in &circuit.components {
        let world = |p: Vec2| p.rotate_deg(comp.rotation_deg).add(comp.position_mm);
        match crate::footprints::land_pattern(comp) {
            Ok(pattern) => {
                for (i, land) in pattern.lands.iter().enumerate() {
                    if let Some(drill) = land.drill_mm {
                        let center = world(pattern.local_mm(i));
                        let (start, end) = match land.slot_mm {
                            Some(stroke) if stroke.x.hypot(stroke.y) > 1e-4 => {
                                let half = Vec2::new(stroke.x * 0.5, stroke.y * 0.5).rotate_deg(comp.rotation_deg + pattern.turn_deg);
                                (
                                    Vec2::new(center.x - half.x, center.y - half.y),
                                    Some(center.add(half)),
                                )
                            }
                            _ => (center, None),
                        };
                        want(&format!("Pad {} of {}", land.number, comp.id), start, end, drill, true);
                    }
                }
            }
            Err(_) => {
                for pin in &comp.pins {
                    if let Some(drill) = placeholder_drill_mm(comp.footprint) {
                        want(&format!("{}.{}", comp.id, pin.name), world(pin.local_position_mm), None, drill, true);
                    }
                }
            }
        }
    }
    for conn in circuit.connectors.iter().filter(|c| connector_without_pads(c).is_none()) {
        for (i, pin) in conn.pins.iter().enumerate() {
            let at = connector_pin_local_mm(conn, i).rotate_deg(conn.rotation_deg).add(conn.position_mm);
            let drill = connector_pin_mm(conn.family).map_or(0.0, |(drill, _)| drill);
            want(&format!("{}.{}", conn.id, pin.pin), at, None, drill, true);
        }
    }
    for h in mounting_holes(&circuit.board) {
        want(&format!("Mounting hole {}", h.label), h.position_mm, None, h.drill_mm, h.plated);
    }
    for ((x, y), found) in &hits {
        for hit in found.iter().filter(|h| !h.wanted) {
            faults.push(format!(
                "the drill files have a {:.3} mm hole at ({:.3}, {:.3}) that the design doesn't ask for",
                hit.drill_um as f64 / 1000.0,
                *x as f64 / 1000.0,
                *y as f64 / 1000.0
            ));
        }
    }
    faults
}

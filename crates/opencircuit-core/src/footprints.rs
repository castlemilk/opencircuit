//! Land patterns: the pads each package really solders to, and which pad each design pin is.
//!
//! Sizes and positions are those of the footprint library that ships with KiCad, and every pattern names the
//! KiCad footprint it matches. Each exporter, the router, the 3D view and the copper audit get their pads from
//! here through [`crate::pads::board_pads`], and [`fit_pins`] puts a part's pins on them.
//!
//! A part whose package or pinout isn't known gets no guess: [`land_pattern`] says why, and the copper audit
//! blocks sign-off with that reason. Two metadata entries settle it:
//! - `pinout`: which pad each pin is, as in `IN+=3, IN-=4, OUT=1, V+=5, V-=2`
//! - `lands`: the pads themselves, as a JSON list of [`Land`] (written for `ocspec: v2` parts with padstacks)

use crate::model::*;
use serde::{Deserialize, Serialize};

/// Metadata key for a pinout that overrides the usual one.
pub const PINOUT_KEY: &str = "pinout";
/// Metadata key for pads that replace the package's own.
pub const LANDS_KEY: &str = "lands";
/// Largest corner radius of a rectangular pad.
const MAX_CORNER_MM: f64 = 0.25;
/// A pin further than this from its pad counts as off it.
const ON_LAND_MM: f64 = 0.002;

/// One pad of a package, relative to the middle of the part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Land {
    /// Pad number on the package outline. Two pads can share one: the part joins them inside.
    pub number: String,
    pub at_mm: Vec2,
    pub size_mm: Vec2,
    /// Radius of the corners; half the shorter side makes the pad round or oval.
    pub corner_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_mm: Option<f64>,
}

/// The pads of one part, in the orientation of its KiCad footprint.
#[derive(Debug, Clone, PartialEq)]
pub struct LandPattern {
    /// Package name for people: "SOIC-14".
    pub package: String,
    /// "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm". Empty when the pads came with the part.
    pub kicad: String,
    /// Clockwise turn from the KiCad footprint to an OpenCircuit part at 0 degrees.
    pub turn_deg: f64,
    pub lands: Vec<Land>,
    /// Design pin name and index into `lands`. The first land of a number is the one that carries the pin.
    pub pins: Vec<(String, usize)>,
    /// Bare copper with nothing soldered to it, so it gets no paste.
    pub bare: bool,
}

impl LandPattern {
    /// Where a land sits relative to an OpenCircuit part at 0 degrees.
    pub fn local_mm(&self, land: usize) -> Vec2 {
        let p = self.lands[land].at_mm.rotate_deg(self.turn_deg);
        // A quarter turn is exact on paper; keep it so here.
        Vec2::new((p.x * 1e6).round() / 1e6, (p.y * 1e6).round() / 1e6)
    }

    fn land_numbered(&self, number: &str) -> Option<usize> {
        self.lands.iter().position(|l| l.number.eq_ignore_ascii_case(number))
    }
}

fn corner(size: Vec2) -> f64 {
    (size.x.min(size.y) * 0.25).min(MAX_CORNER_MM)
}

fn smd(number: usize, x: f64, y: f64, w: f64, h: f64) -> Land {
    let size_mm = Vec2::new(w, h);
    Land { number: number.to_string(), at_mm: Vec2::new(x, y), size_mm, corner_mm: corner(size_mm), drill_mm: None }
}

/// A plated lead hole. Pad 1 is square, the others round or oval.
fn lead(number: usize, x: f64, y: f64, w: f64, h: f64, drill: f64) -> Land {
    let size_mm = Vec2::new(w, h);
    let corner_mm = if number == 1 { corner(size_mm) } else { w.min(h) * 0.5 };
    Land { number: number.to_string(), at_mm: Vec2::new(x, y), size_mm, corner_mm, drill_mm: Some(drill) }
}

/// Two equal pads either side of the middle.
fn pair(x: f64, w: f64, h: f64) -> Vec<Land> {
    vec![smd(1, -x, 0.0, w, h), smd(2, x, 0.0, w, h)]
}

fn lead_row(count: usize, pitch: f64, w: f64, h: f64, drill: f64) -> Vec<Land> {
    let middle = (count as f64 - 1.0) * 0.5;
    (0..count).map(|i| lead(i + 1, (i as f64 - middle) * pitch, 0.0, w, h, drill)).collect()
}

/// Position of pin `i` of `count` on a package with two rows: down the left side, up the right.
fn dual_row(i: usize, count: usize, half_x: f64, pitch: f64) -> Vec2 {
    let side = count / 2;
    let middle = (side as f64 - 1.0) * 0.5;
    if i < side {
        Vec2::new(-half_x, (i as f64 - middle) * pitch)
    } else {
        Vec2::new(half_x, (middle - (i - side) as f64) * pitch)
    }
}

fn soic(count: usize) -> Vec<Land> {
    (0..count)
        .map(|i| {
            let p = dual_row(i, count, 2.475, 1.27);
            smd(i + 1, p.x, p.y, 1.95, 0.6)
        })
        .collect()
}

fn dip(count: usize) -> Vec<Land> {
    (0..count)
        .map(|i| {
            let p = dual_row(i, count, 3.81, 2.54);
            lead(i + 1, p.x, p.y, 1.6, 1.6, 0.8)
        })
        .collect()
}

fn lqfp32() -> Vec<Land> {
    (0..32)
        .map(|i| {
            let along = ((i % 8) as f64 - 3.5) * 0.8;
            match i / 8 {
                0 => smd(i + 1, -4.175, along, 1.5, 0.5),
                1 => smd(i + 1, along, 4.175, 0.5, 1.5),
                2 => smd(i + 1, 4.175, -along, 1.5, 0.5),
                _ => smd(i + 1, -along, -4.175, 0.5, 1.5),
            }
        })
        .collect()
}

/// A package before its pins are assigned.
struct Package {
    name: &'static str,
    kicad: &'static str,
    turn_deg: f64,
    lands: Vec<Land>,
    /// How `metadata.package` may name it, besides by its KiCad footprint.
    aliases: &'static [&'static str],
}

fn package(name: &'static str, kicad: &'static str, turn_deg: f64, lands: Vec<Land>, aliases: &'static [&'static str]) -> Package {
    Package { name, kicad, turn_deg, lands, aliases }
}

/// Whether `text` names a package as a whole word: "SOIC-8" is in "SOIC-8 / SO-8" but not in "SOIC-8E" or "ESOP-8".
fn names(text: &str, alias: &str) -> bool {
    let text = text.to_ascii_uppercase();
    let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-');
    text.match_indices(alias).any(|(i, _)| {
        !word(text[..i].chars().next_back()) && !word(text[i + alias.len()..].chars().next())
    })
}

/// The package behind a footprint choice. `stated` is the package named by the part's own data, or empty.
fn package_for(fp: PackageFootprint, kind: ComponentKind, stated: &str) -> Package {
    use ComponentKind as K;
    use PackageFootprint as F;
    let polar = matches!(kind, K::Diode | K::Led);
    // KiCad numbers the cathode 1. OpenCircuit draws the anode on the left.
    let turn = if polar { 180.0 } else { 0.0 };
    let gate = matches!(kind, K::LogicAnd | K::LogicOr | K::LogicNot | K::LogicNand | K::LogicXor);
    match fp {
        // These share the 0805 choice, which is the nearest the design format has.
        F::Smd0805 if kind == K::Diode && names(stated, "SOD-123") => {
            package("SOD-123", "Diode_SMD:D_SOD-123", turn, pair(1.65, 0.9, 1.2), &["SOD-123"])
        }
        F::Smd0805 if kind == K::Diode && names(stated, "SMA") && !names(stated, "DO-41") => {
            package("SMA", "Diode_SMD:D_SMA", turn, pair(2.0, 2.5, 1.8), &["SMA"])
        }
        F::Smd0805 if kind == K::Diode && names(stated, "SMB") => {
            package("SMB", "Diode_SMD:D_SMB", turn, pair(2.15, 2.5, 2.3), &["SMB"])
        }
        F::Smd0805 if kind == K::Resistor && names(stated, "2512") => {
            package("2512", "Resistor_SMD:R_2512_6332Metric", turn, pair(2.9625, 1.225, 3.35), &["2512"])
        }
        F::Smd0603 => match kind {
            K::Capacitor => package("0603", "Capacitor_SMD:C_0603_1608Metric", turn, pair(0.775, 0.9, 0.95), &["0603"]),
            K::Inductor => package("0603", "Inductor_SMD:L_0603_1608Metric", turn, pair(0.7875, 0.875, 0.95), &["0603"]),
            K::Led => package("0603", "LED_SMD:LED_0603_1608Metric", turn, pair(0.7875, 0.875, 0.95), &["0603"]),
            K::Diode => package("0603", "Diode_SMD:D_0603_1608Metric", turn, pair(0.7875, 0.875, 0.95), &["0603"]),
            K::Ground | K::Probe => {
                let mut pad = smd(1, 0.0, 0.0, 1.0, 1.0);
                pad.corner_mm = 0.5;
                package("test pad", "TestPoint:TestPoint_Pad_D1.0mm", 0.0, vec![pad], &["0603"])
            }
            _ => package("0603", "Resistor_SMD:R_0603_1608Metric", turn, pair(0.825, 0.8, 0.95), &["0603"]),
        },
        F::Smd0805 => match kind {
            K::Capacitor => package("0805", "Capacitor_SMD:C_0805_2012Metric", turn, pair(0.95, 1.0, 1.45), &["0805"]),
            K::Inductor => package("0805", "Inductor_SMD:L_0805_2012Metric", turn, pair(1.0625, 0.875, 1.2), &["0805"]),
            K::Led => package("0805", "LED_SMD:LED_0805_2012Metric", turn, pair(0.9375, 0.975, 1.4), &["0805"]),
            K::Diode => package("0805", "Diode_SMD:D_0805_2012Metric", turn, pair(0.9375, 0.975, 1.4), &["0805"]),
            _ => package("0805", "Resistor_SMD:R_0805_2012Metric", turn, pair(0.9125, 1.025, 1.4), &["0805"]),
        },
        F::Smd1206 => match kind {
            K::Capacitor => package("1206", "Capacitor_SMD:C_1206_3216Metric", turn, pair(1.475, 1.15, 1.8), &["1206"]),
            K::Inductor => package("1206", "Inductor_SMD:L_1206_3216Metric", turn, pair(1.575, 1.05, 1.9), &["1206"]),
            K::Led => package("1206", "LED_SMD:LED_1206_3216Metric", turn, pair(1.4, 1.25, 1.75), &["1206"]),
            K::Diode => package("1206", "Diode_SMD:D_1206_3216Metric", turn, pair(1.4, 1.25, 1.75), &["1206"]),
            _ => package("1206", "Resistor_SMD:R_1206_3216Metric", turn, pair(1.4625, 1.125, 1.75), &["1206"]),
        },
        F::LedSmd => package("PLCC-2", "LED_SMD:LED_PLCC-2_3.4x3.0mm_KA", turn, pair(1.5, 1.5, 2.6), &["PLCC-2"]),
        F::InductorShielded => {
            package("SRR1260", "Inductor_SMD:L_Bourns_SRR1260", turn, pair(4.85, 2.9, 5.4), &["SMD 12×12MM", "SRR1260"])
        }
        F::AxialTht if kind == K::Diode => package(
            "DO-41",
            "Diode_THT:D_DO-41_SOD81_P10.16mm_Horizontal",
            turn,
            lead_row(2, 10.16, 2.2, 2.2, 1.1),
            &["DO-41"],
        ),
        F::AxialTht => package(
            "axial 0207",
            "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
            turn,
            {
                let mut lands = lead_row(2, 10.16, 1.6, 1.6, 0.8);
                lands[0].corner_mm = 0.8;
                lands
            },
            &["AXIAL 0207"],
        ),
        F::ElectrolyticRadial => package(
            "radial 8 mm",
            "Capacitor_THT:CP_Radial_D8.0mm_P3.50mm",
            turn,
            lead_row(2, 3.5, 1.6, 1.6, 0.8),
            &["RADIAL 8×15MM"],
        ),
        F::Led5mm => package("5 mm LED", "LED_THT:LED_D5.0mm", turn, lead_row(2, 2.54, 1.8, 1.8, 0.9), &["5MM"]),
        F::Sot23 => package(
            "SOT-23",
            "Package_TO_SOT_SMD:SOT-23",
            -90.0,
            vec![smd(1, -0.9375, -0.95, 1.475, 0.6), smd(2, -0.9375, 0.95, 1.475, 0.6), smd(3, 0.9375, 0.0, 1.475, 0.6)],
            &["SOT-23"],
        ),
        F::To220 => package(
            "TO-220",
            "Package_TO_SOT_THT:TO-220-3_Vertical",
            0.0,
            lead_row(3, 2.54, 1.905, 2.0, 1.1),
            &["TO-220"],
        ),
        // The design format has one small-outline and one dual in-line choice; gates come with 14 pins.
        F::Soic8 if names(stated, "SOIC-16") => {
            package("SOIC-16", "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm", 0.0, soic(16), &["SOIC-16"])
        }
        F::Soic8 if gate || names(stated, "SOIC-14") => package(
            "SOIC-14",
            "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm",
            0.0,
            soic(14),
            &["SOIC-14"],
        ),
        F::Soic8 => package("SOIC-8", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", 0.0, soic(8), &["SOIC-8"]),
        F::Dip8 if names(stated, "DIP-16") => package("DIP-16", "Package_DIP:DIP-16_W7.62mm", 0.0, dip(16), &["DIP-16"]),
        F::Dip8 if gate || names(stated, "DIP-14") => {
            package("DIP-14", "Package_DIP:DIP-14_W7.62mm", 0.0, dip(14), &["DIP-14"])
        }
        F::Dip8 => package("DIP-8", "Package_DIP:DIP-8_W7.62mm", 0.0, dip(8), &["DIP-8"]),
        F::Qfp32 => package(
            "LQFP-32",
            "Package_QFP:LQFP-32_7x7mm_P0.8mm",
            0.0,
            lqfp32(),
            &["LQFP-32", "TQFP-32"],
        ),
        // The switch symbol's default package is a 6 mm push button, whatever the footprint is called.
        F::Terminal2P if kind == K::Switch => {
            let mut lands = vec![
                lead(1, 3.25, -2.25, 2.0, 2.0, 1.1),
                lead(1, -3.25, -2.25, 2.0, 2.0, 1.1),
                lead(2, 3.25, 2.25, 2.0, 2.0, 1.1),
                lead(2, -3.25, 2.25, 2.0, 2.0, 1.1),
            ];
            lands.iter_mut().for_each(|l| l.corner_mm = 1.0);
            package("6 mm push button", "Button_Switch_THT:SW_PUSH_6mm", -90.0, lands, &["6×6MM THT"])
        }
        F::Terminal2P => package(
            "terminal block 5.08 mm",
            "TerminalBlock:TerminalBlock_bornier-2_P5.08mm",
            90.0,
            lead_row(2, 5.08, 3.0, 3.0, 1.52),
            &["5.0MM 2-POS THT"],
        ),
    }
}

/// `74HC08D` gives `08`; empty when the part isn't a 74-series one with four gates (or six inverters) in it.
fn gate_number(part: &str) -> String {
    let Some((_, rest)) = part.split_once("74") else { return String::new() };
    let family: String = rest.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    rest[family.len()..].chars().take_while(|c| c.is_ascii_digit()).collect()
}

/// Which pad each pin is, for the parts where one arrangement is standard. `Err` says what is missing.
fn usual_pinout(comp: &Component, pkg: &Package) -> Result<Vec<(&'static str, &'static str)>, String> {
    use ComponentKind as K;
    use PackageFootprint as F;
    let two_pads = pkg.lands.last().is_some_and(|l| l.number == "2");
    let part = comp.part_number.trim().to_ascii_uppercase();
    let unknown = || {
        let part = if part.is_empty() { "this part".to_string() } else { comp.part_number.trim().to_string() };
        Err(format!("which {} pad each pin of {part} is, is not known", pkg.name))
    };
    match (comp.kind, comp.footprint) {
        (K::Resistor | K::Inductor | K::Switch, _) if two_pads => Ok(vec![("1", "1"), ("2", "2")]),
        (K::Capacitor, _) if two_pads => Ok(vec![("+", "1"), ("-", "2")]),
        (K::Diode | K::Led, _) if two_pads => Ok(vec![("A", "2"), ("K", "1")]),
        (K::Diode, F::Sot23) if part.starts_with("BZX84") => Ok(vec![("A", "1"), ("K", "3")]),
        (K::VoltageSource | K::CurrentSource | K::Clock, F::Terminal2P) => Ok(vec![("+", "1"), ("-", "2")]),
        (K::MosfetN | K::MosfetP, F::Sot23) => Ok(vec![("G", "1"), ("D", "3"), ("S", "2")]),
        (K::MosfetN | K::MosfetP, F::To220) => Ok(vec![("G", "1"), ("D", "2"), ("S", "3")]),
        (K::BjtNpn, F::Sot23) => Ok(vec![("B", "1"), ("C", "3"), ("E", "2")]),
        (K::BjtNpn, F::To220) => Ok(vec![("B", "1"), ("C", "2"), ("E", "3")]),
        (K::Ground | K::Probe, F::Smd0603) => Ok(vec![("1", "1")]),
        (K::OpAmp, F::Soic8 | F::Dip8) if pkg.lands.len() == 8 => {
            // The first of two amplifiers, or the only one.
            const DUAL: [&str; 32] = [
                "LM158", "LM258", "LM358", "LM2904", "LM293", "LM393", "LM2903", "LM833", "LM1458", "MC1458", "RC4558", "JRC4558",
                "NJM4558", "NJM4580", "LM4562", "TL062", "TL072", "TL082", "TLC272", "TLV2372", "TLV2462", "LMV358", "LMC6482",
                "NE5532", "SA5532", "OPA2134", "OPA2227", "OPA2277", "OPA2340", "MCP6002", "MCP6022", "AD712",
            ];
            const SINGLE: [&str; 13] = [
                "LM741", "UA741", "TL061", "TL071", "TL081", "NE5534", "OPA134", "OPA227", "OPA277", "OP07", "OP27", "LF356", "LF411",
            ];
            let letters = part.chars().take_while(|c| c.is_ascii_alphabetic()).count();
            let digits = part[letters..].chars().take_while(|c| c.is_ascii_digit()).count();
            let base = &part[..letters + digits];
            if part.is_empty() || DUAL.contains(&base) {
                Ok(vec![("IN+", "3"), ("IN-", "2"), ("OUT", "1"), ("V+", "8"), ("V-", "4")])
            } else if SINGLE.contains(&base) {
                Ok(vec![("IN+", "3"), ("IN-", "2"), ("OUT", "6"), ("V+", "7"), ("V-", "4")])
            } else {
                unknown()
            }
        }
        (K::LogicAnd | K::LogicOr | K::LogicNand | K::LogicXor | K::LogicNot, F::Soic8 | F::Dip8) if pkg.lands.len() == 14 => {
            let expected = match comp.kind {
                K::LogicAnd => "08",
                K::LogicOr => "32",
                K::LogicNand => "00",
                K::LogicXor => "86",
                _ => "04",
            };
            if !(part.is_empty() || part == "74HC-CMOS" || gate_number(&part) == expected) {
                return unknown();
            }
            // The first gate in the package. Pads 7 and 14 power all of them.
            Ok(match comp.kind {
                K::LogicNot => vec![("A", "1"), ("Y", "2"), ("VCC", "14"), ("GND", "7")],
                _ => vec![("A", "1"), ("B", "2"), ("Y", "3"), ("VCC", "14"), ("GND", "7")],
            })
        }
        _ => unknown(),
    }
}

fn stated_pinout(text: &str) -> Vec<(&str, &str)> {
    text.split([',', ';'])
        .filter_map(|pair| pair.rsplit_once('='))
        .map(|(pin, pad)| (pin.trim(), pad.trim()))
        .filter(|(pin, pad)| !pin.is_empty() && !pad.is_empty())
        .collect()
}

/// The pads of a part and which pin each one is, or why they aren't known.
pub fn land_pattern(comp: &Component) -> Result<LandPattern, String> {
    let meta = |key: &str| comp.metadata.get(key).map(|s| s.trim()).filter(|s| !s.is_empty());
    let stated = meta("package").unwrap_or_default();
    let pinout = meta(PINOUT_KEY).map(stated_pinout);

    let mut pattern = if let Some(json) = meta(LANDS_KEY) {
        let lands: Vec<Land> = serde_json::from_str(json).map_err(|e| format!("its pad list can't be read ({e})"))?;
        let usable = |l: &Land| {
            [l.at_mm.x, l.at_mm.y, l.size_mm.x, l.size_mm.y, l.corner_mm].iter().all(|v| v.is_finite() && v.abs() < 1000.0)
                && l.size_mm.x > 0.0
                && l.size_mm.y > 0.0
                && l.corner_mm >= 0.0
                && l.corner_mm <= l.size_mm.x.min(l.size_mm.y) * 0.5 + 1e-9
                && l.drill_mm.map_or(true, |d| d > 0.0 && d < l.size_mm.x.min(l.size_mm.y))
        };
        if lands.is_empty() || !lands.iter().all(usable) {
            return Err("its pad list has a pad without a usable size".into());
        }
        LandPattern {
            package: if stated.is_empty() { "own pads".into() } else { stated.to_string() },
            kicad: String::new(),
            turn_deg: 0.0,
            lands,
            pins: Vec::new(),
            bare: false,
        }
    } else {
        let pkg = package_for(comp.footprint, comp.kind, stated);
        if !stated.is_empty() && !stated.eq_ignore_ascii_case(pkg.kicad) && !pkg.aliases.iter().any(|a| names(stated, a)) {
            return Err(format!("it comes in {stated}, and the library has no pads for this part in that package"));
        }
        let pins = match &pinout {
            Some(_) => Vec::new(),
            None => usual_pinout(comp, &pkg)?,
        };
        let mut pattern = LandPattern {
            package: pkg.name.into(),
            kicad: pkg.kicad.into(),
            turn_deg: pkg.turn_deg,
            lands: pkg.lands,
            pins: Vec::new(),
            bare: matches!(comp.kind, ComponentKind::Ground | ComponentKind::Probe),
        };
        for (pin, number) in pins {
            let land = pattern.land_numbered(number).ok_or_else(|| format!("{} has no pad {number}", pattern.package))?;
            pattern.pins.push((pin.to_string(), land));
        }
        pattern
    };
    for (pin, number) in pinout.unwrap_or_default() {
        let land = pattern
            .land_numbered(number)
            .ok_or_else(|| format!("its pinout puts {pin} on pad {number}, which {} doesn't have", pattern.package))?;
        pattern.pins.push((pin.to_string(), land));
    }
    for pin in &comp.pins {
        if !pattern.pins.iter().any(|(name, _)| *name == pin.name) {
            return Err(format!("no pad is given for its pin {}", pin.name));
        }
    }
    Ok(pattern)
}

/// Puts every pin of a part on the middle of its pad, adding a supply pin the package has and the part lacks.
/// Leaves a part whose pads aren't known as it was.
pub fn fit_pins(comp: &mut Component) {
    let wanted = crate::library::pin_names(comp.kind);
    for (name, net) in wanted {
        let supply = matches!(*name, "VCC" | "GND" | "V+" | "V-");
        if supply && !comp.pins.iter().any(|p| p.name == *name) {
            comp.pins.push(Pin { name: name.to_string(), local_position_mm: Vec2::default(), net_name: net.to_string() });
        }
    }
    if let Ok(pattern) = land_pattern(comp) {
        for pin in &mut comp.pins {
            if let Some((_, land)) = pattern.pins.iter().find(|(name, _)| *name == pin.name) {
                pin.local_position_mm = pattern.local_mm(*land);
            }
        }
    }
}

/// Why a part can't be soldered as designed: unknown pads, a pin that isn't on its pad, or a missing pin.
pub fn pad_fault(comp: &Component) -> Option<String> {
    let named = match comp.part_number.trim() {
        "" => comp.id.clone(),
        part => format!("{} ({part})", comp.id),
    };
    let pattern = match land_pattern(comp) {
        Ok(p) => p,
        Err(why) => return Some(format!("{named} has only placeholder pads: {why}.")),
    };
    for (name, land) in &pattern.pins {
        let Some(pin) = comp.pins.iter().find(|p| p.name == *name) else {
            return Some(format!("{named} has no pin {name}, which pad {} of {} is.", pattern.lands[*land].number, pattern.package));
        };
        let off = pin.local_position_mm.dist(pattern.local_mm(*land));
        if !(off <= ON_LAND_MM) {
            return Some(format!("Pin {name} of {named} is {off:.2} mm off its {} pad.", pattern.package));
        }
    }
    None
}

/// Angle of a part as assembly machines and KiCad count it: anticlockwise, from the KiCad footprint's own 0.
/// A part with placeholder pads has no footprint to count from, so it keeps its design angle.
pub fn placement_angle_deg(comp: &Component) -> f64 {
    let turn = land_pattern(comp).map_or(0.0, |p| p.turn_deg);
    // `0.0 -` rather than negation, so that no angle prints as -0.
    let angle = (0.0 - comp.rotation_deg - turn).rem_euclid(360.0);
    if angle > 359.95 { 0.0 } else { angle }
}

/// Package name for parts lists and placement files: the real one where it is known.
pub fn package_name(comp: &Component) -> String {
    land_pattern(comp).map_or_else(|_| format!("{:?}", comp.footprint), |p| p.package)
}

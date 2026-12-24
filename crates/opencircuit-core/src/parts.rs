//! Pin tables of parts whose pads can't be told from the kind of part and package alone: microcontrollers, radio
//! modules, regulators, sensors and other chips.
//!
//! Pad numbers and names are those of the makers' data sheets, as KiCad's symbols list them. A design names a pin
//! the same way: `U1.IO18` puts the net on that pad. The few pins a simulation model has (`+` and `-` for a
//! microcontroller, for one) sit on the pads given by `model`.

use crate::footprints::{package, Land, Package};
use crate::model::*;

/// One part, or several that share pads and names.
pub(crate) struct PartPins {
    /// How the part number starts.
    numbers: &'static [&'static str],
    pub kind: ComponentKind,
    pub package: fn() -> Package,
    /// `pad=NAME` or `first-last=NAME`, with other names of the pin after a slash. `NC` pads are left out.
    pads: &'static str,
    /// Model pin and the pad name it stands for. An empty name is a pin that only the model has: a switching
    /// converter's output comes after its inductor, so no pad of the chip is that output.
    pub model: &'static [(&'static str, &'static str)],
    /// Pads that feed the part or ground it.
    supply: &'static str,
    /// Other pads the part can't work without.
    needs: &'static str,
}

impl PartPins {
    /// Every named pad: its number and names.
    pub fn pads(&self) -> impl Iterator<Item = (String, Vec<&'static str>)> {
        self.pads.split_whitespace().filter_map(|entry| entry.split_once('=')).flat_map(|(at, names)| {
            let numbers: Vec<String> = match at.split_once('-').map(|(a, b)| (a.parse::<u32>(), b.parse::<u32>())) {
                Some((Ok(a), Ok(b))) => (a..=b).map(|n| n.to_string()).collect(),
                _ => vec![at.to_string()],
            };
            numbers.into_iter().map(move |n| (n, names.split('/').collect()))
        })
    }

    /// The pin of the simulated part that is on the pad of this name.
    pub fn model_pin(&self, name: &str) -> Option<&'static str> {
        self.model.iter().find(|(_, pad)| same_name(pad, name)).map(|(pin, _)| *pin)
    }

    pub fn supply(&self) -> impl Iterator<Item = &'static str> {
        self.supply.split_whitespace()
    }

    pub fn needs(&self) -> impl Iterator<Item = &'static str> {
        self.needs.split_whitespace()
    }

    /// The names of the pad a design means by `raw`: `GPIO18` for `IO18`, `VCC` for whatever the supply is called.
    pub fn names_for(&self, raw: &str) -> Option<Vec<&'static str>> {
        let find = |name: &str| self.pads().map(|(_, names)| names).find(|names| names.iter().any(|n| same_name(n, name)));
        let is_ground = |n: &str| is_ground_name(n);
        find(raw).or_else(|| match raw.trim().to_ascii_uppercase().as_str() {
            "VCC" | "VDD" | "3V3" | "VIN" | "VS" | "V+" => self.supply().find(|n| !is_ground(n)).and_then(find),
            "GND" | "VSS" | "AGND" | "EP" | "EPAD" => self.supply().find(|n| is_ground(n)).and_then(find),
            _ => None,
        })
    }
}

pub(crate) fn is_ground_name(name: &str) -> bool {
    name.contains("GND") || name.starts_with("VSS")
}

/// Whether two pin names are the same one, whatever their case. `GPIO4`, `GP4` and `IO4` are.
pub(crate) fn same_name(a: &str, b: &str) -> bool {
    let plain = |s: &str| {
        let s = s.trim().to_ascii_uppercase();
        for prefix in ["GPIO", "GP", "IO"] {
            if let Some(rest) = s.strip_prefix(prefix).filter(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
                return format!("IO{rest}");
            }
        }
        s
    };
    plain(a) == plain(b)
}

/// The pin table for a part number. The kind has to match too, since the model's pins depend on it.
pub(crate) fn part_pins(number: &str, kind: ComponentKind) -> Option<&'static PartPins> {
    part_named(number).filter(|p| p.kind == kind)
}

pub(crate) fn part_named(number: &str) -> Option<&'static PartPins> {
    let number = number.trim().to_ascii_uppercase();
    PARTS.iter().find(|p| p.numbers.iter().any(|n| number.starts_with(n)))
}

/// Whether the part is a radio module whose own antenna belongs in an antenna keepout.
pub(crate) fn has_own_antenna(number: &str) -> bool {
    part_named(number).is_some_and(|p| (p.package)().name.starts_with("ESP32-"))
}

/// Parts whose pads or pinout can't be settled, and why.
/// As of v0.11.0-dev, all 100 catalog parts have confirmed datasheet land patterns and pin tables.
pub(crate) fn unsettled(_number: &str) -> Option<&'static str> {
    None
}

// ---------------------------------------------------------------------------------------------------------
// Packages
// ---------------------------------------------------------------------------------------------------------

/// A surface pad with corners of `corner` mm.
fn pad(number: impl ToString, x: f64, y: f64, w: f64, h: f64, corner: f64) -> Land {
    let at_mm = Vec2::new((x * 1e5).round() / 1e5, (y * 1e5).round() / 1e5);
    Land { number: number.to_string(), at_mm, size_mm: Vec2::new(w, h), corner_mm: corner, drill_mm: None, slot_mm: None, paste_windows: (1, 1) }
}

/// A plated slotted through-hole pad (Excellon `G85` routed slot).
fn slot_pad(number: impl ToString, x: f64, y: f64, w: f64, h: f64, drill: f64, stroke: Vec2) -> Land {
    Land {
        drill_mm: Some(drill),
        slot_mm: Some(stroke),
        ..pad(number, x, y, w, h, w.min(h) * 0.5)
    }
}

/// The pad under a chip. The stencil opens over it in `windows`, so that the chip doesn't float on its solder.
fn under(number: usize, w: f64, h: f64, windows: (u8, u8)) -> Land {
    Land { paste_windows: windows, ..pad(number, 0.0, 0.0, w, h, 0.0) }
}

/// Two rows, numbered down the left and up the right.
fn dual(count: usize, pitch: f64, x: f64, long: f64, wide: f64, corner: f64) -> Vec<Land> {
    let side = count / 2;
    let middle = (side as f64 - 1.0) * 0.5;
    (0..count)
        .map(|i| match i < side {
            true => pad(i + 1, -x, (i as f64 - middle) * pitch, long, wide, corner),
            false => pad(i + 1, x, (middle - (i - side) as f64) * pitch, long, wide, corner),
        })
        .collect()
}

/// Four equal rows, numbered anticlockwise from the top of the left side.
fn quad(count: usize, pitch: f64, out: f64, long: f64, wide: f64, corner: f64) -> Vec<Land> {
    let side = count / 4;
    let middle = (side as f64 - 1.0) * 0.5;
    (0..count)
        .map(|i| {
            let along = ((i % side) as f64 - middle) * pitch;
            match i / side {
                0 => pad(i + 1, -out, along, long, wide, corner),
                1 => pad(i + 1, along, out, wide, long, corner),
                2 => pad(i + 1, out, -along, long, wide, corner),
                _ => pad(i + 1, -along, -out, wide, long, corner),
            }
        })
        .collect()
}

fn with(mut lands: Vec<Land>, more: impl IntoIterator<Item = Land>) -> Vec<Land> {
    lands.extend(more);
    lands
}

/// Three by three equal pads that share one number.
fn nine(number: usize, x: f64, y: f64, pitch: f64, size: f64) -> impl Iterator<Item = Land> {
    let step = [-1.0, 0.0, 1.0];
    step.into_iter().flat_map(move |i| step.into_iter().map(move |j| pad(number, x + i * pitch, y + j * pitch, size, size, 0.0)))
}

/// An 18 × 25.5 mm Espressif module: 14 pads down each side and a row along the edge away from the antenna.
fn wroom(bottom: usize) -> Vec<Land> {
    let sides = |i: usize, left: bool| {
        let y = -5.26 + 1.27 * i as f64;
        if left { pad(i + 1, -8.75, y, 1.5, 0.9, 0.0) } else { pad(28 + bottom - i, 8.75, y, 1.5, 0.9, 0.0) }
    };
    let row = (0..bottom).map(|i| pad(15 + i, (i as f64 - (bottom as f64 - 1.0) * 0.5) * 1.27, 12.5, 0.9, 1.5, 0.0));
    let left: Vec<Land> = (0..14).map(|i| sides(i, true)).collect();
    with(with(left, row), (0..14).rev().map(|i| sides(i, false)))
}

fn esp32_wroom_32e() -> Package {
    package("ESP32-WROOM-32E", "RF_Module:ESP32-WROOM-32E", 0.0, with(wroom(10), nine(39, -1.5, 2.46, 1.4, 0.9)), &[])
        .body(-9.0, -12.75, 9.0, 12.75)
}

fn esp32_s3_wroom_1() -> Package {
    let ground = Land { at_mm: Vec2::new(-1.5, 2.46), ..under(41, 3.9, 3.9, (3, 3)) };
    package("ESP32-S3-WROOM-1", "RF_Module:ESP32-S3-WROOM-1", 0.0, with(wroom(12), [ground]), &[]).body(-9.0, -12.75, 9.0, 12.75)
}

/// The 53-pad land pattern in Espressif's data sheet: 48 pads of 0.8 × 0.4 mm at 0.8 mm, a 0.7 mm pad in each
/// corner and nine of 1.45 mm in the middle.
fn esp32_c3_mini_1() -> Package {
    let along = |i: usize, count: usize| (i as f64 - (count as f64 - 1.0) * 0.5) * 0.8;
    let mut lands: Vec<Land> = (0..11).map(|i| pad(1 + i, -5.9, along(i, 11), 0.8, 0.4, 0.0)).collect();
    lands.extend((0..13).map(|i| pad(12 + i, along(i, 13), 4.9, 0.4, 0.8, 0.0)));
    lands.extend((0..11).map(|i| pad(25 + i, 5.9, -along(i, 11), 0.8, 0.4, 0.0)));
    lands.extend((0..13).map(|i| pad(36 + i, -along(i, 13), -4.9, 0.4, 0.8, 0.0)));
    lands.extend(nine(49, 0.0, 0.0, 1.975, 1.45));
    lands.extend([(5.95, -4.95), (5.95, 4.95), (-5.95, 4.95), (-5.95, -4.95)].iter().enumerate().map(|(i, (x, y))| pad(50 + i, *x, *y, 0.7, 0.7, 0.0)));
    // KiCad has no footprint of this name, so the board file carries it as one of OpenCircuit's own.
    package("ESP32-C3-MINI-1", "", 0.0, lands, &[]).body(-6.6, -11.0, 6.6, 5.6)
}

fn qfn56() -> Package {
    let lands = with(quad(56, 0.4, 3.4375, 0.875, 0.2, 0.05), [under(57, 3.2, 3.2, (2, 2))]);
    package("QFN-56", "Package_DFN_QFN:QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm", 0.0, lands, &[])
}

fn qfn28() -> Package {
    let lands = with(quad(28, 0.5, 2.45, 0.8, 0.25, 0.0625), [under(29, 3.35, 3.35, (3, 3))]);
    package("QFN-28", "Package_DFN_QFN:QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm", 0.0, lands, &[])
}

fn qfn24() -> Package {
    package("QFN-24", "Sensor_Motion:InvenSense_QFN-24_4x4mm_P0.5mm", 0.0, quad(24, 0.5, 1.95, 0.85, 0.3, 0.075), &[])
}

fn lqfp48() -> Package {
    package("LQFP-48", "Package_QFP:LQFP-48_7x7mm_P0.5mm", 0.0, quad(48, 0.5, 4.1625, 1.475, 0.3, 0.075), &[])
}

fn lqfp64() -> Package {
    package("LQFP-64", "Package_QFP:LQFP-64_10x10mm_P0.5mm", 0.0, quad(64, 0.5, 5.675, 1.55, 0.3, 0.075), &[])
}

fn tqfp44() -> Package {
    package("TQFP-44", "Package_QFP:TQFP-44_10x10mm_P0.8mm", 0.0, quad(44, 0.8, 5.7, 1.5, 0.55, 0.0), &[])
}

fn tqfp32() -> Package {
    package("TQFP-32", "Package_QFP:TQFP-32_7x7mm_P0.8mm", 0.0, quad(32, 0.8, 4.25, 1.6, 0.55, 0.0), &[])
}

/// Nordic's 73-pad package: round pads in two staggered rings.
fn aqfn73() -> Package {
    const ROWS: [(&str, f64, &str); 25] = [
        ("A", -3.25, "8 10 12 14 16 18 20 22 23"),
        ("B", -2.75, "1 3 5 7 9 11 13 15 17 19 24"),
        ("C", -2.25, "1"),
        ("D", -2.0, "2 23"),
        ("E", -1.75, "24"),
        ("F", -1.5, "2 23"),
        ("G", -1.25, "1"),
        ("H", -1.0, "2 23"),
        ("J", -0.75, "1 24"),
        ("K", -0.5, "2"),
        ("L", -0.25, "1 24"),
        ("M", 0.0, "2"),
        ("N", 0.25, "1 24"),
        ("P", 0.5, "2 23"),
        ("R", 0.75, "1 24"),
        ("T", 1.0, "2 23"),
        ("U", 1.25, "1 24"),
        ("V", 1.5, "23"),
        ("W", 1.75, "1 24"),
        ("Y", 2.0, "2 23"),
        ("AA", 2.25, "24"),
        ("AB", 2.5, "2"),
        ("AC", 2.75, "5 9 11 13 15 17 19 21 24"),
        ("AD", 3.25, "2 4 6 8 10 12 14 16 18 20 22 23"),
        ("EP", 0.0, ""),
    ];
    let mut lands = Vec::new();
    for (row, y, columns) in ROWS {
        for column in columns.split(' ').filter_map(|c| c.parse::<u32>().ok()) {
            let x = match column {
                1 => -3.25,
                23 => 2.75,
                24 => 3.25,
                n => (n as f64 - 13.0) * 0.25,
            };
            lands.push(pad(format!("{row}{column}"), x, y, 0.25, 0.25, 0.125));
        }
    }
    lands.push(Land { number: "EP".into(), ..under(0, 4.85, 4.85, (2, 2)) });
    package("aQFN-73", "Package_DFN_QFN:Nordic_AQFN-73-1EP_7x7mm_P0.5mm", 0.0, lands, &[])
}

fn soic(count: usize) -> Vec<Land> {
    dual(count, 1.27, 2.475, 1.95, 0.6, 0.15)
}

fn soic8() -> Package {
    package("SOIC-8", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", 0.0, soic(8), &[])
}

/// SOIC-8 with a 5.3 mm wide body.
fn soic8_wide() -> Package {
    package("SOIC-8W", "Package_SO:SOIC-8W_5.3x5.3mm_P1.27mm", 0.0, dual(8, 1.27, 3.65, 1.7, 0.65, 0.0), &[])
}

fn soic8_tp4056() -> Package {
    let lands = with(soic(8), [under(9, 2.41, 3.3, (2, 2))]);
    package("SOIC-8 with pad", "Package_SO:SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.41x3.3mm", 0.0, lands, &[])
}

fn soic8_mp1584() -> Package {
    let lands = with(dual(8, 1.27, 2.48, 1.94, 0.6, 0.15), [under(9, 2.62, 3.51, (2, 2))]);
    package("SOIC-8 with pad", "Package_SO:SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.62x3.51mm", 0.0, lands, &[])
}

fn soic14() -> Package {
    package("SOIC-14", "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm", 0.0, soic(14), &[])
}

fn soic16() -> Package {
    package("SOIC-16", "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm", 0.0, soic(16), &[])
}

fn soic18() -> Package {
    package("SOIC-18W", "Package_SO:SOIC-18W_7.5x11.6mm_P1.27mm", 0.0, dual(18, 1.27, 4.65, 2.05, 0.6, 0.15), &[])
}

fn vssop10() -> Package {
    package("VSSOP-10", "Package_SO:VSSOP-10_3x3mm_P0.5mm", 0.0, dual(10, 0.5, 2.2, 1.45, 0.3, 0.075), &[])
}

fn sot23_6() -> Package {
    package("SOT-23-6", "Package_TO_SOT_SMD:SOT-23-6", 0.0, dual(6, 0.95, 1.1375, 1.325, 0.6, 0.15), &[])
}

fn sot23_5() -> Package {
    let mut lands = dual(6, 0.95, 1.1375, 1.325, 0.6, 0.15);
    lands.remove(4);
    lands[4].number = "5".into();
    package("SOT-23-5", "Package_TO_SOT_SMD:SOT-23-5", 0.0, lands, &[])
}

fn sot23_8() -> Package {
    package("SOT-23-8", "Package_TO_SOT_SMD:SOT-23-8", 0.0, dual(8, 0.65, 1.1375, 1.325, 0.5, 0.125), &[])
}

fn sot23() -> Package {
    let lands = vec![pad(1, -0.9375, -0.95, 1.475, 0.6, 0.15), pad(2, -0.9375, 0.95, 1.475, 0.6, 0.15), pad(3, 0.9375, 0.0, 1.475, 0.6, 0.15)];
    package("SOT-23", "Package_TO_SOT_SMD:SOT-23", -90.0, lands, &[])
}

fn sot223() -> Package {
    let mut lands: Vec<Land> = (0..3).map(|i| pad(i + 1, -3.15, (i as f64 - 1.0) * 2.3, 2.0, 1.5, 0.25)).collect();
    // The tab is pin 2 as well.
    lands.push(pad(2, 3.15, 0.0, 2.0, 3.8, 0.25));
    package("SOT-223", "Package_TO_SOT_SMD:SOT-223-3_TabPin2", 0.0, lands, &[])
}

fn lead_row(name: &'static str, kicad: &'static str, count: usize, pitch: f64, (w, h, drill): (f64, f64, f64), square: f64) -> Package {
    let middle = (count as f64 - 1.0) * 0.5;
    let lands = (0..count)
        .map(|i| {
            let corner = if i == 0 { square } else { w.min(h) * 0.5 };
            Land { drill_mm: Some(drill), ..pad(i + 1, (i as f64 - middle) * pitch, 0.0, w, h, corner) }
        })
        .collect();
    package(name, kicad, 0.0, lands, &[])
}

fn to220() -> Package {
    lead_row("TO-220", "Package_TO_SOT_THT:TO-220-3_Vertical", 3, 2.54, (1.905, 2.0, 1.1), 0.25)
}

fn to92() -> Package {
    lead_row("TO-92", "Package_TO_SOT_THT:TO-92_Inline", 3, 1.27, (1.05, 1.5, 0.75), 0.0)
}

/// ROHM WSOF6I 3.0 × 1.6 mm optical sensor land pattern (BH1750FVI-TR datasheet).
fn wsof6() -> Package {
    package("WSOF-6", "OptoDevice:ROHM_WSOF6I_3.0x1.6mm_P0.5mm", 0.0, dual(6, 0.5, 1.30, 0.90, 0.30, 0.05), &[])
        .body(-1.5, -0.8, 1.5, 0.8)
}

/// TI DSJ 3.0 × 4.0 mm VSON-14 land pattern with segmented exposed thermal pad (TPS63020DSJR datasheet).
fn vson14_tps63020() -> Package {
    let lands = with(dual(14, 0.5, 1.45, 0.80, 0.28, 0.05), [under(15, 1.65, 3.25, (1, 3))]);
    package("VSON-14", "Package_SON:Texas_S-PVSON-N14_EP1.65x3.25mm", 0.0, lands, &[])
        .body(-1.5, -2.0, 1.5, 2.0)
}

/// GCT USB4105-GF-A 16-pin USB Type-C receptacle with 4 plated G85 shield slots.
fn usb4105_gfa() -> Package {
    let mut lands = vec![
        pad("1", -3.20, -2.65, 0.60, 1.15, 0.05),  // GND
        pad("2", -2.40, -2.65, 0.55, 1.15, 0.05),  // VBUS
        pad("3", -1.75, -2.65, 0.30, 1.15, 0.04),  // SBU2
        pad("4", -1.25, -2.65, 0.30, 1.15, 0.04),  // CC1
        pad("5", -0.75, -2.65, 0.30, 1.15, 0.04),  // DN2
        pad("6", -0.25, -2.65, 0.30, 1.15, 0.04),  // DP1
        pad("7", 0.25, -2.65, 0.30, 1.15, 0.04),   // DN1
        pad("8", 0.75, -2.65, 0.30, 1.15, 0.04),   // DP2
        pad("9", 1.25, -2.65, 0.30, 1.15, 0.04),   // CC2
        pad("10", 1.75, -2.65, 0.30, 1.15, 0.04),  // SBU1
        pad("11", 2.40, -2.65, 0.55, 1.15, 0.05),  // VBUS
        pad("12", 3.20, -2.65, 0.60, 1.15, 0.05),  // GND
    ];
    // 4 through-hole plated shield tabs (0.60 mm drill routed 1.00 mm vertically -> 0.60 x 1.60 mm oval slot)
    lands.extend([
        slot_pad("S1", -4.32, -1.65, 1.10, 2.10, 0.60, Vec2::new(0.0, 1.0)),
        slot_pad("S2", 4.32, -1.65, 1.10, 2.10, 0.60, Vec2::new(0.0, 1.0)),
        slot_pad("S3", -4.32, 2.05, 1.10, 2.10, 0.60, Vec2::new(0.0, 1.0)),
        slot_pad("S4", 4.32, 2.05, 1.10, 2.10, 0.60, Vec2::new(0.0, 1.0)),
    ]);
    package("USB-C-16P", "Connector_USB:USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal", 0.0, lands, &[])
        .body(-4.47, -3.55, 4.47, 3.80)
}

fn do41() -> Package {
    let mut p = lead_row("DO-41", "Diode_THT:D_DO-41_SOD81_P10.16mm_Horizontal", 2, 10.16, (2.2, 2.2, 1.1), 0.25);
    p.turn_deg = 180.0;
    p
}

fn dip4() -> Package {
    let lands = dual(4, 2.54, 3.81, 1.6, 1.6, 0.8)
        .into_iter()
        .map(|l| Land { drill_mm: Some(0.8), corner_mm: if l.number == "1" { 0.25 } else { 0.8 }, ..l })
        .collect();
    package("DIP-4", "Package_DIP:DIP-4_W7.62mm", 0.0, lands, &[])
}

/// Bosch's 2.5 mm sensor, which is numbered clockwise.
fn lga8() -> Package {
    let lands = (0..8)
        .map(|i| match i < 4 {
            true => pad(i + 1, (i as f64 - 1.5) * 0.65, -1.025, 0.35, 0.5, 0.0),
            false => pad(i + 1, (5.5 - i as f64) * 0.65, 1.025, 0.35, 0.5, 0.0),
        })
        .collect();
    package("LGA-8", "Package_LGA:Bosch_LGA-8_2.5x2.5mm_P0.65mm_ClockwisePinNumbering", 0.0, lands, &[])
}

fn ws2812b() -> Package {
    let lands = dual(4, 3.3, 2.45, 1.5, 0.9, 0.0);
    package("5050 LED", "LED_SMD:LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm", 0.0, lands, &[])
}

fn oscillator_2520() -> Package {
    let lands = dual(4, 1.85, 0.725, 0.8, 0.9, 0.2);
    package("2.5 × 2.0 mm oscillator", "Oscillator:Oscillator_SMD_ECS_2520MV-xxx-xx-4Pin_2.5x2.0mm", 0.0, lands, &[])
}

/// The land pattern in Würth's data sheet for its 7050 size: 2.95 × 3.5 mm pads with 2.5 mm between them.
fn we_lhmi_7050() -> Package {
    package("WE-LHMI 7050", "", 0.0, vec![pad(1, -2.725, 0.0, 2.95, 3.5, 0.0), pad(2, 2.725, 0.0, 2.95, 3.5, 0.0)], &[])
        .body(-3.65, -3.45, 3.65, 3.45)
}

// ---------------------------------------------------------------------------------------------------------
// Parts
// ---------------------------------------------------------------------------------------------------------

use ComponentKind::*;

#[rustfmt::skip]
static PARTS: &[PartPins] = &[
    PartPins {
        numbers: &["ESP32-WROOM-32E", "ESP32-WROOM-32UE"], kind: Clock, package: esp32_wroom_32e,
        pads: "1=GND 2=3V3/VDD 3=EN 4=IO36/SENSOR_VP 5=IO39/SENSOR_VN 6=IO34 7=IO35 8=IO32 9=IO33 10=IO25 11=IO26 12=IO27 \
               13=IO14 14=IO12 15=GND 16=IO13 23=IO15 24=IO2 25=IO0 26=IO4 27=IO16 28=IO17 29=IO5 30=IO18 31=IO19 33=IO21 \
               34=RXD0/IO3 35=TXD0/IO1 36=IO22 37=IO23 38-39=GND",
        model: &[("+", "IO4"), ("-", "GND")], supply: "3V3 GND", needs: "EN",
    },
    PartPins {
        numbers: &["ESP32-S3-WROOM-1"], kind: Clock, package: esp32_s3_wroom_1,
        pads: "1=GND 2=3V3 3=EN 4=IO4 5=IO5 6=IO6 7=IO7 8=IO15 9=IO16 10=IO17 11=IO18 12=IO8 13=IO19/USB_D- 14=IO20/USB_D+ \
               15=IO3 16=IO46 17=IO9 18=IO10 19=IO11 20=IO12 21=IO13 22=IO14 23=IO21 24=IO47 25=IO48 26=IO45 27=IO0 28=IO35 \
               29=IO36 30=IO37 31=IO38 32=IO39 33=IO40 34=IO41 35=IO42 36=RXD0/IO44 37=TXD0/IO43 38=IO2 39=IO1 40-41=GND",
        model: &[("+", "IO4"), ("-", "GND")], supply: "3V3 GND", needs: "EN",
    },
    PartPins {
        numbers: &["ESP32-C3-MINI-1"], kind: Clock, package: esp32_c3_mini_1,
        pads: "1-2=GND 3=3V3 5=IO2 6=IO3 8=EN 11=GND 12=IO0 13=IO1 14=GND 16=IO10 18=IO4 19=IO5 20=IO6 21=IO7 22=IO8 23=IO9 \
               26=IO18/USB_D- 27=IO19/USB_D+ 30=RXD0/IO20 31=TXD0/IO21 36-53=GND",
        model: &[("+", "IO4"), ("-", "GND")], supply: "3V3 GND", needs: "EN",
    },
    PartPins {
        numbers: &["RP2040"], kind: Clock, package: qfn56,
        pads: "1=IOVDD 2=GPIO0 3=GPIO1 4=GPIO2 5=GPIO3 6=GPIO4 7=GPIO5 8=GPIO6 9=GPIO7 10=IOVDD 11=GPIO8 12=GPIO9 13=GPIO10 \
               14=GPIO11 15=GPIO12 16=GPIO13 17=GPIO14 18=GPIO15 19=TESTEN 20=XIN 21=XOUT 22=IOVDD 23=DVDD 24=SWCLK 25=SWD \
               26=RUN 27=GPIO16 28=GPIO17 29=GPIO18 30=GPIO19 31=GPIO20 32=GPIO21 33=IOVDD 34=GPIO22 35=GPIO23 36=GPIO24 \
               37=GPIO25 38=GPIO26/ADC0 39=GPIO27/ADC1 40=GPIO28/ADC2 41=GPIO29/ADC3 42=IOVDD 43=ADC_AVDD 44=VREG_IN \
               45=VREG_VOUT 46=USB_DM 47=USB_DP 48=USB_VDD 49=IOVDD 50=DVDD 51=QSPI_SD3 52=QSPI_SCLK 53=QSPI_SD0 54=QSPI_SD2 \
               55=QSPI_SD1 56=QSPI_SS 57=GND",
        model: &[("+", "GPIO0"), ("-", "GND")], supply: "IOVDD DVDD ADC_AVDD VREG_IN USB_VDD GND", needs: "TESTEN",
    },
    PartPins {
        numbers: &["STM32F103C8T", "STM32F103CBT"], kind: Clock, package: lqfp48,
        pads: "1=VBAT 2=PC13 3=PC14 4=PC15 5=PD0/OSC_IN 6=PD1/OSC_OUT 7=NRST 8=VSSA 9=VDDA 10=PA0 11=PA1 12=PA2 13=PA3 14=PA4 \
               15=PA5 16=PA6 17=PA7 18=PB0 19=PB1 20=PB2/BOOT1 21=PB10 22=PB11 23=VSS 24=VDD 25=PB12 26=PB13 27=PB14 28=PB15 \
               29=PA8 30=PA9 31=PA10 32=PA11 33=PA12 34=PA13/SWDIO 35=VSS 36=VDD 37=PA14/SWCLK 38=PA15 39=PB3 40=PB4 41=PB5 \
               42=PB6 43=PB7 44=BOOT0 45=PB8 46=PB9 47=VSS 48=VDD",
        model: &[("+", "PA8"), ("-", "VSS")], supply: "VDD VDDA VBAT VSS VSSA", needs: "",
    },
    PartPins {
        numbers: &["STM32F405RGT"], kind: Clock, package: lqfp64,
        pads: "1=VBAT 2=PC13 3=PC14 4=PC15 5=PH0/OSC_IN 6=PH1/OSC_OUT 7=NRST 8=PC0 9=PC1 10=PC2 11=PC3 12=VSSA 13=VDDA 14=PA0 \
               15=PA1 16=PA2 17=PA3 18=VSS 19=VDD 20=PA4 21=PA5 22=PA6 23=PA7 24=PC4 25=PC5 26=PB0 27=PB1 28=PB2/BOOT1 29=PB10 \
               30=PB11 31=VCAP_1 32=VDD 33=PB12 34=PB13 35=PB14 36=PB15 37=PC6 38=PC7 39=PC8 40=PC9 41=PA8 42=PA9 43=PA10 \
               44=PA11 45=PA12 46=PA13/SWDIO 47=VCAP_2 48=VDD 49=PA14/SWCLK 50=PA15 51=PC10 52=PC11 53=PC12 54=PD2 55=PB3 \
               56=PB4 57=PB5 58=PB6 59=PB7 60=BOOT0 61=PB8 62=PB9 63=VSS 64=VDD",
        model: &[("+", "PA8"), ("-", "VSS")], supply: "VDD VDDA VBAT VSS VSSA", needs: "VCAP_1 VCAP_2",
    },
    PartPins {
        numbers: &["ATMEGA328P-A"], kind: Clock, package: tqfp32,
        pads: "1=PD3 2=PD4 3=GND 4=VCC 5=GND 6=VCC 7=PB6/XTAL1 8=PB7/XTAL2 9=PD5 10=PD6 11=PD7 12=PB0 13=PB1 14=PB2 15=PB3/MOSI \
               16=PB4/MISO 17=PB5/SCK 18=AVCC 19=ADC6 20=AREF 21=GND 22=ADC7 23=PC0/ADC0 24=PC1/ADC1 25=PC2/ADC2 26=PC3/ADC3 \
               27=PC4/ADC4/SDA 28=PC5/ADC5/SCL 29=PC6/RESET 30=PD0/RXD 31=PD1/TXD 32=PD2",
        model: &[("+", "PB1"), ("-", "GND")], supply: "VCC AVCC GND", needs: "",
    },
    PartPins {
        // Microchip's -S suffix is the 5.3 mm wide body.
        numbers: &["ATTINY85-20S", "ATTINY85V-10S"], kind: Clock, package: soic8_wide,
        pads: "1=PB5/RESET 2=PB3 3=PB4 4=GND 5=PB0/MOSI/SDA 6=PB1/MISO 7=PB2/SCK/SCL 8=VCC",
        model: &[("+", "PB0"), ("-", "GND")], supply: "VCC GND", needs: "",
    },
    PartPins {
        numbers: &["NRF52840-QIAA"], kind: Clock, package: aqfn73,
        pads: "A8=P0.31/AIN7 A10=P0.29/AIN5 A12=P0.02/AIN0 A14=P1.15 A16=P1.13 A18=DEC2 A20=P1.10 A22=VDD A23=XC2 AA24=SWDCLK \
               AB2=DCCH AC5=DECUSB AC9=P0.14 AC11=P0.16 AC13=P0.18/RESET AC15=P0.19 AC17=P0.21 AC19=P0.23 AC21=P0.25 AC24=SWDIO \
               AD2=VBUS AD4=D- AD6=D+ AD8=P0.13 AD10=P0.15 AD12=P0.17 AD14=VDD AD16=P0.20 AD18=P0.22 AD20=P0.24 AD22=P1.00 \
               AD23=VDD B1=VDD B3=DCC B5=DEC4 B7=VSS B9=P0.30/AIN6 B11=P0.28/AIN4 B13=P0.03/AIN1 B15=P1.14 B17=P1.12 B19=P1.11 \
               B24=XC1 C1=DEC1 D2=P0.00/XL1 D23=DEC3 E24=DEC6 EP=VSS F2=P0.01/XL2 F23=VSS_PA G1=P0.26 H2=P0.27 H23=ANT \
               J1=P0.04/AIN2 J24=P0.10/NFC2 K2=P0.05/AIN3 L1=P0.06 L24=P0.09/NFC1 M2=P0.07 N1=P0.08 N24=DEC5 P2=P1.08 P23=P1.07 \
               R1=P1.09 R24=P1.06 T2=P0.11 T23=P1.05 U1=P0.12 U24=P1.04 V23=P1.03 W1=VDD W24=P1.02 Y2=VDDH Y23=P1.01",
        model: &[("+", "P0.13"), ("-", "VSS")], supply: "VDD VDDH VSS VSS_PA", needs: "",
    },
    PartPins {
        numbers: &["PIC16F877A-I/PT", "PIC16F877A-E/PT"], kind: Clock, package: tqfp44,
        pads: "1=RC7/RX 2=RD4 3=RD5 4=RD6 5=RD7 6=VSS 7=VDD 8=RB0/INT 9=RB1 10=RB2 11=RB3/PGM 14=RB4 15=RB5 16=RB6/PGC 17=RB7/PGD \
               18=MCLR/VPP 19=RA0/AN0 20=RA1/AN1 21=RA2/AN2 22=RA3/AN3 23=RA4/T0CKI 24=RA5/AN4 25=RE0/AN5 26=RE1/AN6 27=RE2/AN7 \
               28=VDD 29=VSS 30=OSC1/CLKI 31=OSC2/CLKO 32=RC0 35=RC1/CCP2 36=RC2/CCP1 37=RC3/SCK/SCL 38=RD0 39=RD1 40=RD2 \
               41=RD3 42=RC4/SDI/SDA 43=RC5/SDO 44=RC6/TX",
        model: &[("+", "RC2"), ("-", "VSS")], supply: "VDD VSS", needs: "",
    },
    PartPins {
        numbers: &["AMS1117"], kind: VoltageSource, package: sot223,
        pads: "1=GND/ADJ 2=VO/VOUT 3=VI/VIN",
        model: &[("+", "VO"), ("-", "GND")], supply: "VI GND", needs: "",
    },
    PartPins {
        numbers: &["L7805CV", "LM7805CT"], kind: VoltageSource, package: to220,
        pads: "1=IN/VI/VIN 2=GND 3=OUT/VO/VOUT",
        model: &[("+", "OUT"), ("-", "GND")], supply: "IN GND", needs: "",
    },
    PartPins {
        // It has no ground pin: resistors from ADJ to ground set the output.
        numbers: &["LM317T"], kind: VoltageSource, package: to220,
        pads: "1=ADJ 2=VO/OUT/VOUT 3=VI/IN/VIN",
        model: &[("+", "VO"), ("-", "")], supply: "VI", needs: "ADJ",
    },
    PartPins {
        numbers: &["TPS54302DDC"], kind: VoltageSource, package: sot23_6,
        pads: "1=GND 2=SW 3=VIN 4=FB 5=EN 6=BOOT",
        model: &[("+", ""), ("-", "GND")], supply: "VIN GND", needs: "SW FB BOOT",
    },
    PartPins {
        numbers: &["MP1584EN"], kind: VoltageSource, package: soic8_mp1584,
        pads: "1=SW 2=EN 3=COMP 4=FB 5=GND 6=FREQ 7=VIN 8=BST 9=GND",
        model: &[("+", ""), ("-", "GND")], supply: "VIN GND", needs: "SW FB BST COMP FREQ",
    },
    PartPins {
        numbers: &["MT3608"], kind: VoltageSource, package: sot23_6,
        pads: "1=SW 2=GND 3=FB 4=EN 5=IN/VIN",
        model: &[("+", ""), ("-", "GND")], supply: "IN GND", needs: "SW FB EN",
    },
    PartPins {
        numbers: &["MCP73831T-2ACI/OT", "MCP73831-2ACI/OT", "MCP73831T-2ATI/OT"], kind: VoltageSource, package: sot23_5,
        pads: "1=STAT 2=VSS 3=VBAT 4=VDD 5=PROG",
        model: &[("+", "VBAT"), ("-", "VSS")], supply: "VDD VSS", needs: "PROG",
    },
    PartPins {
        numbers: &["TP4056-42-ESOP8"], kind: VoltageSource, package: soic8_tp4056,
        pads: "1=TEMP 2=PROG 3=GND 4=VCC 5=BAT 6=STDBY 7=CHRG 8=CE 9=GND",
        model: &[("+", "BAT"), ("-", "GND")], supply: "VCC GND", needs: "PROG CE",
    },
    PartPins {
        numbers: &["AP2112K-"], kind: VoltageSource, package: sot23_5,
        pads: "1=VIN 2=GND 3=EN 5=VOUT",
        model: &[("+", "VOUT"), ("-", "GND")], supply: "VIN GND", needs: "EN",
    },
    PartPins {
        // The model is the first of the four comparators.
        numbers: &["LM339D"], kind: OpAmp, package: soic14,
        pads: "1=OUT2 2=OUT1/OUT 3=V+/VCC 4=IN1-/IN- 5=IN1+/IN+ 6=IN2- 7=IN2+ 8=IN3- 9=IN3+ 10=IN4- 11=IN4+ 12=V-/GND 13=OUT4 14=OUT3",
        model: &[("IN+", "IN1+"), ("IN-", "IN1-"), ("OUT", "OUT1"), ("V+", "V+"), ("V-", "V-")], supply: "V+ V-", needs: "",
    },
    PartPins {
        numbers: &["INA219AIDCN", "INA219BIDCN"], kind: OpAmp, package: sot23_8,
        pads: "1=IN+ 2=IN- 3=GND 4=VS 5=SCL 6=SDA 7=A0 8=A1",
        model: &[("IN+", "IN+"), ("IN-", "IN-"), ("OUT", "SDA"), ("V+", "VS"), ("V-", "GND")], supply: "VS GND", needs: "SCL",
    },
    PartPins {
        numbers: &["INA240A1D", "INA240A2D", "INA240A3D", "INA240A4D"], kind: OpAmp, package: soic8,
        pads: "1=IN- 2=GND 3=REF2 4=GND 5=OUT 6=VS 7=REF1 8=IN+",
        model: &[("IN+", "IN+"), ("IN-", "IN-"), ("OUT", "OUT"), ("V+", "VS"), ("V-", "GND")], supply: "VS GND", needs: "REF1 REF2",
    },
    PartPins {
        numbers: &["NE555D", "LM555CM", "SE555D"], kind: Clock, package: soic8,
        pads: "1=GND 2=TRIG 3=OUT 4=RESET 5=CONT 6=THRES 7=DISCH 8=VCC",
        model: &[("+", "OUT"), ("-", "GND")], supply: "VCC GND", needs: "",
    },
    PartPins {
        numbers: &["BS170"], kind: MosfetN, package: to92,
        pads: "1=D 2=G 3=S",
        model: &[("G", "G"), ("D", "D"), ("S", "S")], supply: "", needs: "",
    },
    PartPins {
        numbers: &["2N3904", "2N3906"], kind: BjtNpn, package: to92,
        pads: "1=E 2=B 3=C",
        model: &[("B", "B"), ("C", "C"), ("E", "E")], supply: "", needs: "",
    },
    PartPins {
        numbers: &["BC547", "BC557"], kind: BjtNpn, package: to92,
        pads: "1=C 2=B 3=E",
        model: &[("B", "B"), ("C", "C"), ("E", "E")], supply: "", needs: "",
    },
    PartPins {
        numbers: &["1N4007"], kind: Diode, package: do41,
        pads: "1=K 2=A",
        model: &[("A", "A"), ("K", "K")], supply: "", needs: "",
    },
    PartPins {
        // Two diodes in series. The model is the first, from pad 1 to the middle.
        numbers: &["BAT54S"], kind: Diode, package: sot23,
        pads: "1=A 2=K2 3=COM/K",
        model: &[("A", "A"), ("K", "COM")], supply: "", needs: "",
    },
    PartPins {
        // The model is the clamp from the first line to the bus supply.
        numbers: &["USBLC6-2SC6"], kind: Diode, package: sot23_6,
        pads: "1=IO1 2=GND 3-4=IO2 5=VBUS 6=IO1",
        model: &[("A", "IO1"), ("K", "VBUS")], supply: "GND", needs: "",
    },
    PartPins {
        numbers: &["WS2812B"], kind: Led, package: ws2812b,
        pads: "1=VDD 2=DOUT 3=VSS/GND 4=DIN",
        model: &[("A", "VDD"), ("K", "VSS")], supply: "", needs: "DIN",
    },
    PartPins {
        numbers: &["PC817"], kind: Led, package: dip4,
        pads: "1=A 2=K 3=E 4=C",
        model: &[("A", "A"), ("K", "K")], supply: "", needs: "",
    },
    PartPins {
        numbers: &["SN74HC595D", "74HC595D"], kind: LogicAnd, package: soic16,
        pads: "1=QB 2=QC 3=QD 4=QE 5=QF 6=QG 7=QH 8=GND 9=QH' 10=SRCLR 11=SRCLK 12=RCLK 13=OE 14=SER 15=QA 16=VCC",
        model: &[("A", "SER"), ("B", "SRCLK"), ("Y", "QA"), ("VCC", "VCC"), ("GND", "GND")], supply: "VCC GND", needs: "RCLK OE SRCLR",
    },
    PartPins {
        numbers: &["CD4017BM"], kind: LogicXor, package: soic16,
        pads: "1=Q5 2=Q1 3=Q0 4=Q2 5=Q6 6=Q7 7=Q3 8=VSS 9=Q8 10=Q4 11=Q9 12=COUT 13=CKEN/INHIBIT 14=CLK 15=RESET 16=VDD",
        model: &[("A", "CLK"), ("B", "CKEN"), ("Y", "Q0"), ("VCC", "VDD"), ("GND", "VSS")], supply: "VDD VSS", needs: "RESET",
    },
    PartPins {
        // The model is the receiver: its output follows the difference between the bus lines.
        numbers: &["MAX485ESA", "MAX485CSA"], kind: LogicXor, package: soic8,
        pads: "1=RO 2=RE 3=DE 4=DI 5=GND 6=A 7=B 8=VCC",
        model: &[("A", "A"), ("B", "B"), ("Y", "RO"), ("VCC", "VCC"), ("GND", "GND")], supply: "VCC GND", needs: "RE DE",
    },
    PartPins {
        numbers: &["MCP2515-I/SO", "MCP2515-E/SO"], kind: LogicAnd, package: soic18,
        pads: "1=TXCAN 2=RXCAN 3=CLKOUT/SOF 4=TX0RTS 5=TX1RTS 6=TX2RTS 7=OSC2 8=OSC1 9=VSS 10=RX1BF 11=RX0BF 12=INT 13=SCK 14=SI \
               15=SO 16=CS 17=RESET 18=VDD",
        model: &[("A", "SI"), ("B", "SCK"), ("Y", "SO"), ("VCC", "VDD"), ("GND", "VSS")], supply: "VDD VSS", needs: "CS OSC1 RESET",
    },
    PartPins {
        numbers: &["CP2102N-A02-GQFN28", "CP2102N-A01-GQFN28"], kind: LogicOr, package: qfn28,
        pads: "1=DCD 2=RI/CLK 3=GND 4=D+ 5=D- 6=VDD 7=VREGIN 8=VBUS 9=RST 11=SUSPENDB 12=SUSPEND 13=CHREN 14=CHR1 15=CHR0 \
               16=GPIO3/WAKEUP 17=GPIO2/RS485 18=GPIO1/RXT 19=GPIO0/TXT 20=GPIO6 21=GPIO5 22=GPIO4 23=CTS 24=RTS 25=RXD 26=TXD \
               27=DSR 28=DTR 29=GND",
        model: &[("A", "RXD"), ("B", "CTS"), ("Y", "TXD"), ("VCC", "VDD"), ("GND", "GND")], supply: "VDD VREGIN GND", needs: "VBUS",
    },
    PartPins {
        numbers: &["BME280"], kind: Resistor, package: lga8,
        pads: "1=GND 2=CSB 3=SDI/SDA 4=SCK/SCL 5=SDO 6=VDDIO 7=GND 8=VDD",
        model: &[("1", "VDD"), ("2", "GND")], supply: "VDD VDDIO GND", needs: "SDI SCK",
    },
    PartPins {
        numbers: &["MPU-6050"], kind: Resistor, package: qfn24,
        pads: "1=CLKIN 6=AUX_DA 7=AUX_CL 8=VLOGIC 9=AD0 10=REGOUT 11=FSYNC 12=INT 13=VDD 18=GND 20=CPOUT 23=SCL 24=SDA",
        model: &[("1", "VDD"), ("2", "GND")], supply: "VDD VLOGIC GND", needs: "SCL SDA REGOUT CPOUT",
    },
    PartPins {
        numbers: &["ADS1115IDGS"], kind: OpAmp, package: vssop10,
        pads: "1=ADDR 2=ALERT/RDY 3=GND 4=AIN0 5=AIN1 6=AIN2 7=AIN3 8=VDD 9=SDA 10=SCL",
        model: &[("IN+", "AIN0"), ("IN-", "AIN1"), ("OUT", "SDA"), ("V+", "VDD"), ("V-", "GND")], supply: "VDD GND", needs: "SCL ADDR",
    },
    PartPins {
        numbers: &["DS18B20+", "DS18B20-PAR"], kind: Resistor, package: to92,
        pads: "1=GND 2=DQ 3=VDD",
        model: &[("1", "VDD"), ("2", "GND")], supply: "VDD GND", needs: "DQ",
    },
    PartPins {
        numbers: &["ACS712ELCTR", "ACS712TELC"], kind: OpAmp, package: soic8,
        pads: "1-2=IP+ 3-4=IP- 5=GND 6=FILTER 7=VIOUT/OUT 8=VCC",
        model: &[("IN+", "IP+"), ("IN-", "IP-"), ("OUT", "VIOUT"), ("V+", "VCC"), ("V-", "GND")], supply: "VCC GND", needs: "",
    },
    PartPins {
        numbers: &["ECS-2520MV"], kind: Clock, package: oscillator_2520,
        pads: "1=OE/TRI-STATE 2=GND 3=OUT 4=VDD",
        model: &[("+", "OUT"), ("-", "GND")], supply: "VDD GND", needs: "",
    },
    PartPins {
        numbers: &["74437349"], kind: Inductor, package: we_lhmi_7050,
        pads: "1=1 2=2",
        model: &[("1", "1"), ("2", "2")], supply: "", needs: "",
    },
    PartPins {
        // ON Semiconductor P2N2222A / PN2222A TO-92 JEDEC standard E-B-C lead order
        numbers: &["2N2222A", "PN2222A", "P2N2222A"], kind: BjtNpn, package: to92,
        pads: "1=E 2=B 3=C",
        model: &[("B", "B"), ("C", "C"), ("E", "E")], supply: "", needs: "",
    },
    PartPins {
        numbers: &["BH1750FVI", "BH1750"], kind: Resistor, package: wsof6,
        pads: "1=VCC 2=ADDR 3=GND 4=SDA 5=DVI 6=SCL",
        model: &[("1", "VCC"), ("2", "GND")], supply: "VCC GND", needs: "SDA SCL",
    },
    PartPins {
        numbers: &["TPS63020"], kind: VoltageSource, package: vson14_tps63020,
        pads: "1=VINA 2=GND 3=FB 4=VOUT 5=PG 6=VOUT 7-8=L2 9-10=L1 11-12=VIN 13=EN 14=PS/SYNC 15=GND",
        model: &[("+", "VOUT"), ("-", "GND")], supply: "VIN GND", needs: "EN FB",
    },
    PartPins {
        numbers: &["USB4105"], kind: VoltageSource, package: usb4105_gfa,
        pads: "1=GND 2=VBUS 3=SBU2 4=CC1 5=DN2 6=DP1 7=DN1 8=DP2 9=CC2 10=SBU1 11=VBUS 12=GND S1=SHIELD S2=SHIELD S3=SHIELD S4=SHIELD",
        model: &[("+", "VBUS"), ("-", "GND")], supply: "VBUS GND", needs: "",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every table names each pad of its package once, and only names pads it has.
    #[test]
    fn every_pin_table_fits_its_package() {
        for part in PARTS {
            let id = part.numbers[0];
            let lands = (part.package)().lands;
            let mut seen = std::collections::BTreeSet::new();
            for (number, names) in part.pads() {
                assert!(lands.iter().any(|l| l.number == number), "{id} has no pad {number}");
                assert!(seen.insert(number.clone()), "{id} names pad {number} twice");
                assert!(names.iter().all(|n| !n.is_empty() && *n != "NC"), "{id} pad {number}");
            }
            for name in part.supply().chain(part.needs()).chain(part.model.iter().map(|(_, n)| *n).filter(|n| !n.is_empty())) {
                assert!(part.pads().any(|(_, names)| names[0] == name), "{id} has no pad called {name}");
            }
            let model: Vec<&str> = part.model.iter().map(|(pin, _)| *pin).collect();
            let kind: Vec<&str> = crate::library::pin_names(part.kind).iter().map(|(pin, _)| *pin).collect();
            assert_eq!(model, kind, "{id} model pins");
        }
    }
}

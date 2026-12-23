//! Altium Designer ASCII `.PcbDoc` / `.SchDoc` Pipe-Delimited Record Importer.
//! Parses Altium's canonical `|RECORD=...|KEY=VALUE|` ASCII format (Board, Net, Component, Pad, Track, Via)
//! directly into an OpenCircuit `Circuit` with automatic unit conversion (`mm` / `mil`).

use crate::autorouter::autoroute_board;
use crate::library::{default_footprint_for, make_component, parse_si_value};
use crate::model::*;
use std::collections::HashMap;

fn parse_altium_coord_mm(raw: &str) -> Option<f64> {
    let s = raw.trim().to_ascii_lowercase();
    if let Some(m) = s.strip_suffix("mm") {
        m.trim().parse::<f64>().ok()
    } else if let Some(mil) = s.strip_suffix("mil") {
        mil.trim().parse::<f64>().ok().map(|v| v * 0.0254)
    } else {
        s.parse::<f64>().ok()
    }
}

fn parse_record_map(line: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in line.split('|') {
        if let Some((k, v)) = part.split_once('=') {
            let key = k.trim().to_ascii_uppercase();
            if !key.is_empty() {
                map.insert(key, v.trim().to_string());
            }
        }
    }
    map
}

fn infer_kind(des: &str, comment: &str, fp: &str) -> ComponentKind {
    let d = des.to_ascii_uppercase();
    let c = comment.to_ascii_uppercase();
    let f = fp.to_ascii_uppercase();
    if d.starts_with("LED") || f.contains("LED") || c.contains("LED") {
        ComponentKind::Led
    } else if d.starts_with('R') {
        ComponentKind::Resistor
    } else if d.starts_with('C') {
        ComponentKind::Capacitor
    } else if d.starts_with('L') {
        ComponentKind::Inductor
    } else if d.starts_with('D') {
        ComponentKind::Diode
    } else if d.starts_with('Q') {
        if c.contains("2N2222") || c.contains("NPN") {
            ComponentKind::BjtNpn
        } else {
            ComponentKind::MosfetN
        }
    } else if d.starts_with("CLK") || c.contains("PWM") || c.contains("OSC") {
        ComponentKind::Clock
    } else if d.starts_with('V') || d.starts_with('J') || f.contains("HDR") {
        ComponentKind::VoltageSource
    } else if d.starts_with('U') {
        ComponentKind::OpAmp
    } else {
        ComponentKind::Resistor
    }
}

/// Footprint an Altium pattern name points to, or `None` when it names none of ours.
fn infer_fp(pattern: &str) -> Option<PackageFootprint> {
    let p = pattern.to_ascii_uppercase();
    let fp = if p.contains("0603") {
        PackageFootprint::Smd0603
    } else if p.contains("0805") {
        PackageFootprint::Smd0805
    } else if p.contains("1206") {
        PackageFootprint::Smd1206
    } else if p.contains("TO220") || p.contains("TO-220") {
        PackageFootprint::To220
    } else if p.contains("SOIC") {
        PackageFootprint::Soic8
    } else if p.contains("LED5") || p.contains("5MM") {
        PackageFootprint::Led5mm
    } else if p.contains("CAP_RAD") || p.contains("ELEC") {
        PackageFootprint::ElectrolyticRadial
    } else if p.contains("IND") {
        PackageFootprint::InductorShielded
    } else if p.contains("TERM") || p.contains("HDR") {
        PackageFootprint::Terminal2P
    } else {
        return None;
    };
    Some(fp)
}

/// Imports an Altium Designer ASCII PCB/Schematic file (`|RECORD=...|`) into an OpenCircuit `Circuit`.
pub fn import_altium_ascii(src: &str) -> Result<Circuit, String> {
    let mut title = "Imported Altium PCB".to_string();
    let mut board_w = 88.0f64;
    let mut board_h = 56.0f64;
    let mut mask = SolderMaskColor::Cobalt;
    let mut components: Vec<Component> = Vec::new();
    let mut comp_idx_by_name: HashMap<String, usize> = HashMap::new();
    let mut traces: Vec<TraceSegment> = Vec::new();
    let mut vias: Vec<Via> = Vec::new();
    let mut has_pour = false;

    for line in src.lines() {
        let t = line.trim();
        if t.is_empty() || !t.contains("RECORD=") {
            continue;
        }
        let rec = parse_record_map(t);
        let rtype = rec
            .get("RECORD")
            .map(|s| s.to_ascii_uppercase())
            .unwrap_or_default();

        match rtype.as_str() {
            "BOARD" => {
                if let Some(n) = rec.get("TITLE").or_else(|| rec.get("FILENAME")) {
                    title = n.clone();
                }
                if let Some(w) = rec.get("WIDTH").and_then(|v| parse_altium_coord_mm(v)) {
                    board_w = w.clamp(40.0, 220.0);
                }
                if let Some(h) = rec.get("HEIGHT").and_then(|v| parse_altium_coord_mm(v)) {
                    board_h = h.clamp(30.0, 180.0);
                }
                if let Some(m) = rec.get("MASK") {
                    mask = match m.to_ascii_lowercase().as_str() {
                        "emerald" | "green" => SolderMaskColor::Emerald,
                        "black" | "matte_obsidian" => SolderMaskColor::MatteObsidian,
                        "crimson" | "red" => SolderMaskColor::Crimson,
                        "white" | "arctic_white" => SolderMaskColor::ArcticWhite,
                        _ => SolderMaskColor::Cobalt,
                    };
                }
            }
            "COMPONENT" => {
                let des = rec
                    .get("SOURCEDESIGNATOR")
                    .or_else(|| rec.get("DESIGNATOR"))
                    .cloned()
                    .unwrap_or_else(|| format!("U{}", components.len() + 1));
                let comment = rec.get("COMMENT").cloned().unwrap_or_default();
                let pattern = rec.get("PATTERN").cloned().unwrap_or_default();
                let x = rec
                    .get("X")
                    .and_then(|v| parse_altium_coord_mm(v))
                    .unwrap_or(0.0);
                let y = rec
                    .get("Y")
                    .and_then(|v| parse_altium_coord_mm(v))
                    .unwrap_or(0.0);
                let rot = rec
                    .get("ROTATION")
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);

                let kind = infer_kind(&des, &comment, &pattern);
                let mut comp = make_component(&des, kind, Vec2::new(x, y));
                comp.rotation_deg = rot;
                match infer_fp(&pattern) {
                    Some(fp) => comp.footprint = fp,
                    None => {
                        comp.footprint = default_footprint_for(kind);
                        if !pattern.is_empty() {
                            comp.metadata.insert("package".into(), pattern.clone());
                        }
                    }
                }
                if !comment.is_empty() {
                    comp.label = comment.clone();
                    if let Ok(val) = parse_si_value(&comment) {
                        comp.params.primary_value = val;
                    }
                }
                if let Some(part) = rec.get("PART").or_else(|| rec.get("MPN")) {
                    comp.part_number = part.clone();
                }
                comp_idx_by_name.insert(des.clone(), components.len());
                components.push(comp);
            }
            "PAD" => {
                let comp_name = rec.get("COMPONENT").cloned().unwrap_or_default();
                let pin_idx: usize = rec
                    .get("NAME")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1)
                    .saturating_sub(1);
                let net_name = rec.get("NET").cloned().unwrap_or_default();
                if let Some(&idx) = comp_idx_by_name.get(&comp_name) {
                    if let Some(pin) = components[idx].pins.get_mut(pin_idx) {
                        pin.net_name = net_name;
                    }
                }
            }
            "TRACK" => {
                let x1 = rec.get("X1").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.0);
                let y1 = rec.get("Y1").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.0);
                let x2 = rec.get("X2").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.0);
                let y2 = rec.get("Y2").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.0);
                let w = rec.get("WIDTH").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.5);
                let layer = match rec.get("LAYER").map(|s| s.to_ascii_uppercase()).as_deref() {
                    Some("BOTTOM") | Some("BOTTOMLAYER") => CopperLayer::Bottom,
                    _ => CopperLayer::Top,
                };
                let net_name = rec.get("NET").cloned().unwrap_or_else(|| "NET".into());
                traces.push(TraceSegment {
                    net_name,
                    layer,
                    width_mm: w,
                    points_mm: vec![Vec2::new(x1, y1), Vec2::new(x2, y2)],
                });
            }
            "VIA" => {
                let x = rec.get("X").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.0);
                let y = rec.get("Y").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.0);
                let diam = rec.get("DIAMETER").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.9);
                let hole = rec.get("HOLESIZE").and_then(|v| parse_altium_coord_mm(v)).unwrap_or(0.35);
                let net_name = rec.get("NET").cloned().unwrap_or_else(|| "GND".into());
                vias.push(Via {
                    net_name,
                    position_mm: Vec2::new(x, y),
                    outer_diameter_mm: diam,
                    drill_diameter_mm: hole,
                });
            }
            "POLYGON" => {
                has_pour = true;
            }
            _ => {}
        }
    }

    if components.is_empty() {
        return Err("No valid Altium '|RECORD=Component|...' records found".into());
    }

    let mut circuit = Circuit::new("altium-import", title);
    circuit.description = format!("Imported from Altium Designer ASCII ({board_w:.0}×{board_h:.0}mm)");
    circuit.board.width_mm = board_w;
    circuit.board.height_mm = board_h;
    circuit.board.solder_mask = mask;
    circuit.board.gnd_copper_pour = has_pour;
    circuit.components = components;
    circuit.traces = traces;
    circuit.vias = vias;
    circuit.rebuild_nets_from_pins();
    if circuit.traces.is_empty() {
        autoroute_board(&mut circuit);
    }
    Ok(circuit)
}

/// Built-in sample Altium Designer ASCII PCB file (12V Buck + Status Driver) for 1-click verification.
pub fn sample_altium_ascii() -> &'static str {
    r#"|RECORD=Board|TITLE=Altium ASCII · 12V Regulator & Indicator|WIDTH=88mm|HEIGHT=54mm|MASK=cobalt|
|RECORD=Component|DESIGNATOR=V1|PATTERN=TERM_2P|COMMENT=12V|MPN=TERM-12V|X=-30mm|Y=0mm|ROTATION=0|
|RECORD=Component|DESIGNATOR=C1|PATTERN=CAP_RAD|COMMENT=100uF|MPN=EEU-FR1E101|X=-14mm|Y=-10mm|ROTATION=0|
|RECORD=Component|DESIGNATOR=L1|PATTERN=IND_SHIELD|COMMENT=47uH|MPN=SRN6045-470M|X=4mm|Y=-10mm|ROTATION=0|
|RECORD=Component|DESIGNATOR=R1|PATTERN=R_0805|COMMENT=470R|MPN=RC0805FR-07470R|X=18mm|Y=6mm|ROTATION=0|
|RECORD=Component|DESIGNATOR=LED1|PATTERN=LED_5MM|COMMENT=2.1V|MPN=OSRAM-5MM-CYAN|X=32mm|Y=6mm|ROTATION=0|
|RECORD=Pad|COMPONENT=V1|NAME=1|NET=VIN_12V|
|RECORD=Pad|COMPONENT=V1|NAME=2|NET=GND|
|RECORD=Pad|COMPONENT=C1|NAME=1|NET=VIN_12V|
|RECORD=Pad|COMPONENT=C1|NAME=2|NET=GND|
|RECORD=Pad|COMPONENT=L1|NAME=1|NET=VIN_12V|
|RECORD=Pad|COMPONENT=L1|NAME=2|NET=VOUT_FILT|
|RECORD=Pad|COMPONENT=R1|NAME=1|NET=VOUT_FILT|
|RECORD=Pad|COMPONENT=R1|NAME=2|NET=LED_A|
|RECORD=Pad|COMPONENT=LED1|NAME=1|NET=LED_A|
|RECORD=Pad|COMPONENT=LED1|NAME=2|NET=GND|
|RECORD=Track|NET=VIN_12V|LAYER=TOP|WIDTH=0.9mm|X1=-30mm|Y1=-2.54mm|X2=-15.75mm|Y2=-10mm|
|RECORD=Track|NET=VIN_12V|LAYER=TOP|WIDTH=0.9mm|X1=-15.75mm|Y1=-10mm|X2=-15.75mm|Y2=-14mm|
|RECORD=Track|NET=VIN_12V|LAYER=TOP|WIDTH=0.9mm|X1=-15.75mm|Y1=-14mm|X2=-0.85mm|Y2=-14mm|
|RECORD=Track|NET=VIN_12V|LAYER=TOP|WIDTH=0.9mm|X1=-0.85mm|Y1=-14mm|X2=-0.85mm|Y2=-10mm|
|RECORD=Track|NET=VOUT_FILT|LAYER=TOP|WIDTH=0.7mm|X1=8.85mm|Y1=-10mm|X2=17.0875mm|Y2=6mm|
|RECORD=Track|NET=LED_A|LAYER=TOP|WIDTH=0.6mm|X1=18.9125mm|Y1=6mm|X2=30.73mm|Y2=6mm|
|RECORD=Track|NET=GND|LAYER=BOTTOM|WIDTH=0.9mm|X1=33.27mm|Y1=6mm|X2=-30mm|Y2=2.54mm|
|RECORD=Via|NET=GND|X=34mm|Y=2mm|DIAMETER=0.9mm|HOLESIZE=0.35mm|
|RECORD=Polygon|NET=GND|LAYER=BOTTOM|"#
}

//! KiCad 6/7/8 `.kicad_pcb` S-Expression Importer.
//! Parses real KiCad board files (Edge.Cuts outline, nets, footprints, pads, segments, vias)
//! directly into an OpenCircuit `Circuit` for 3D WebGPU rendering, DRC, SI analysis, and simulation.

use crate::autorouter::autoroute_board;
use crate::library::{default_footprint_for, make_component, parse_si_value};
use crate::model::*;
use crate::footprints::{fit_pins, land_pattern, pin_on_pad, placement_angle_deg, Land, LandPattern, LANDS_KEY, PINOUT_KEY};
use crate::pads::{component_pads, connector_pads, mounting_holes, BoardPad};
use crate::parts::part_named;
use std::collections::HashMap;

#[derive(Debug, Clone)]
enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

impl SExpr {
    fn as_atom(&self) -> Option<&str> {
        match self {
            SExpr::Atom(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_list(&self) -> Option<&[SExpr]> {
        match self {
            SExpr::List(v) => Some(v.as_slice()),
            _ => None,
        }
    }

    fn tag(&self) -> Option<&str> {
        self.as_list()?.first()?.as_atom()
    }

    fn child(&self, name: &str) -> Option<&SExpr> {
        self.as_list()?
            .iter()
            .skip(1)
            .find(|c| c.tag() == Some(name))
    }

    fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a SExpr> + 'a {
        self.as_list()
            .into_iter()
            .flatten()
            .skip(1)
            .filter(move |c| c.tag() == Some(name))
    }

    fn arg_f64(&self, idx: usize) -> Option<f64> {
        self.as_list()?.get(idx)?.as_atom()?.parse::<f64>().ok()
    }

    fn arg_str(&self, idx: usize) -> Option<&str> {
        self.as_list()?.get(idx)?.as_atom()
    }
}

fn parse_sexpr(src: &str) -> Result<SExpr, String> {
    let mut tokens = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else if ch == '(' || ch == ')' {
            tokens.push(ch.to_string());
            chars.next();
        } else if ch == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(c) = chars.next() {
                if c == '"' {
                    break;
                } else if c == '\\' {
                    if let Some(esc) = chars.next() {
                        s.push(esc);
                    }
                } else {
                    s.push(c);
                }
            }
            tokens.push(s);
        } else {
            let mut atom = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '(' || c == ')' {
                    break;
                }
                atom.push(c);
                chars.next();
            }
            tokens.push(atom);
        }
    }

    fn parse_node(tokens: &[String], pos: &mut usize) -> Result<SExpr, String> {
        if *pos >= tokens.len() {
            return Err("unexpected end of KiCad S-expression".into());
        }
        if tokens[*pos] == "(" {
            *pos += 1;
            let mut items = Vec::new();
            while *pos < tokens.len() && tokens[*pos] != ")" {
                items.push(parse_node(tokens, pos)?);
            }
            if *pos >= tokens.len() {
                return Err("unclosed '(' in KiCad S-expression".into());
            }
            *pos += 1;
            Ok(SExpr::List(items))
        } else if tokens[*pos] == ")" {
            Err("unexpected ')' in KiCad S-expression".into())
        } else {
            let tok = tokens[*pos].clone();
            *pos += 1;
            Ok(SExpr::Atom(tok))
        }
    }

    let mut pos = 0;
    parse_node(&tokens, &mut pos)
}

fn infer_kind_from_ref_and_fp(refdes: &str, fp: &str, val: &str) -> ComponentKind {
    let r = refdes.to_uppercase();
    let f = fp.to_uppercase();
    let v = val.to_uppercase();
    if r.starts_with("LED") || f.contains("LED") || v.contains("LED") {
        ComponentKind::Led
    } else if r.starts_with('D') {
        ComponentKind::Diode
    } else if r.starts_with('R') {
        ComponentKind::Resistor
    } else if r.starts_with('C') {
        ComponentKind::Capacitor
    } else if r.starts_with('L') {
        ComponentKind::Inductor
    } else if r.starts_with('Q') {
        if v.contains("2N2222") || v.contains("BC547") || v.contains("NPN") {
            ComponentKind::BjtNpn
        } else {
            ComponentKind::MosfetN
        }
    } else if r.starts_with("SW") {
        ComponentKind::Switch
    } else if r.starts_with("CLK") || v.contains("PWM") || v.contains("OSC") {
        ComponentKind::Clock
    } else if r.starts_with('V') || r.starts_with('J') || f.contains("TERMINAL") {
        ComponentKind::VoltageSource
    } else if r.starts_with('U') {
        if v.contains("XOR") || v.contains("74HC86") {
            ComponentKind::LogicXor
        } else if v.contains("NAND") || v.contains("74HC00") {
            ComponentKind::LogicNand
        } else if v.contains("AND") || v.contains("74HC08") {
            ComponentKind::LogicAnd
        } else {
            ComponentKind::OpAmp
        }
    } else {
        ComponentKind::Resistor
    }
}

fn infer_footprint(fp: &str, kind: ComponentKind) -> PackageFootprint {
    let f = fp.to_uppercase();
    if f.contains("0603") {
        PackageFootprint::Smd0603
    } else if f.contains("0805") {
        PackageFootprint::Smd0805
    } else if f.contains("1206") {
        PackageFootprint::Smd1206
    } else if f.contains("TO-220") || f.contains("TO220") {
        PackageFootprint::To220
    } else if f.contains("SOT-23") || f.contains("SOT23") {
        PackageFootprint::Sot23
    } else if f.contains("SOIC") || f.contains("SOP") {
        PackageFootprint::Soic8
    } else if f.contains("DIP") {
        PackageFootprint::Dip8
    } else if f.contains("QFP") || f.contains("QFN") {
        PackageFootprint::Qfp32
    } else if f.contains("LED_D5") || f.contains("5MM") {
        PackageFootprint::Led5mm
    } else if f.contains("CP_RADIAL") || f.contains("ELECTROLYTIC") {
        PackageFootprint::ElectrolyticRadial
    } else if f.contains("AXIAL") {
        PackageFootprint::AxialTht
    } else if f.contains("TERMINAL") || f.contains("PINHEADER") {
        PackageFootprint::Terminal2P
    } else if f.contains("INDUCTOR") {
        PackageFootprint::InductorShielded
    } else {
        default_footprint_for(kind)
    }
}

/// Imports a KiCad 6/7/8 `.kicad_pcb` S-expression file into an OpenCircuit `Circuit`.
pub fn import_kicad_pcb(src: &str) -> Result<Circuit, String> {
    let root = parse_sexpr(src)?;
    if root.tag() != Some("kicad_pcb") {
        return Err("Expected root '(kicad_pcb ...)' S-expression".into());
    }

    // 1. Parse net table: (net <id> "<name>")
    let mut net_by_id: HashMap<i64, String> = HashMap::new();
    for node in root.children("net") {
        if let (Some(id), Some(name)) = (node.arg_f64(1), node.arg_str(2)) {
            // Net 0 is KiCad's word for no net at all.
            if id == 0.0 {
                continue;
            }
            let clean = if name.trim().is_empty() {
                format!("N{}", id as i64)
            } else {
                name.trim().trim_start_matches('/').replace('/', "_")
            };
            net_by_id.insert(id as i64, clean);
        }
    }

    // 2. Determine board outline bounds from Edge.Cuts (gr_rect / gr_line)
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for gr in root.children("gr_rect").chain(root.children("gr_line")) {
        let layer = gr.child("layer").and_then(|l| l.arg_str(1)).unwrap_or("");
        if layer != "Edge.Cuts" {
            continue;
        }
        if let Some(st) = gr.child("start") {
            if let (Some(x), Some(y)) = (st.arg_f64(1), st.arg_f64(2)) {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
        if let Some(en) = gr.child("end") {
            if let (Some(x), Some(y)) = (en.arg_f64(1), en.arg_f64(2)) {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }

    // Collect raw footprints so if Edge.Cuts wasn't present we can bound around footprints
    let raw_fps: Vec<&SExpr> = root.children("footprint").chain(root.children("module")).collect();
    if !min_x.is_finite() {
        for fp in &raw_fps {
            if let Some(at) = fp.child("at") {
                if let (Some(x), Some(y)) = (at.arg_f64(1), at.arg_f64(2)) {
                    min_x = min_x.min(x - 14.0);
                    max_x = max_x.max(x + 14.0);
                    min_y = min_y.min(y - 14.0);
                    max_y = max_y.max(y + 14.0);
                }
            }
        }
    }
    if !min_x.is_finite() {
        min_x = -46.0;
        max_x = 46.0;
        min_y = -32.0;
        max_y = 32.0;
    }

    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);
    let board_w = (max_x - min_x).clamp(40.0, 220.0);
    let board_h = (max_y - min_y).clamp(30.0, 180.0);

    let title = root
        .child("title_block")
        .and_then(|tb| tb.child("title"))
        .and_then(|t| t.arg_str(1))
        .unwrap_or("Imported KiCad PCB");

    let mut circuit = Circuit::new("kicad-import", title);
    circuit.description = format!("Imported from KiCad .kicad_pcb ({board_w:.0}×{board_h:.0}mm)");
    circuit.board.width_mm = board_w;
    circuit.board.height_mm = board_h;
    circuit.board.solder_mask = SolderMaskColor::Emerald;
    circuit.board.layer_count = 4;

    // 3. Parse footprints into OpenCircuit Components
    for (idx, fp) in raw_fps.iter().enumerate() {
        let fp_name = fp.arg_str(1).unwrap_or("SMD_0805");
        let (x, y, rot) = fp
            .child("at")
            .map(|a| (a.arg_f64(1).unwrap_or(cx), a.arg_f64(2).unwrap_or(cy), a.arg_f64(3).unwrap_or(0.0)))
            .unwrap_or((cx, cy, 0.0));

        let mut refdes = format!("U{}", idx + 1);
        let mut val_str = String::new();

        // KiCad 6/7 uses (fp_text reference "R1" ...); KiCad 8 also uses (property "Reference" "R1" ...)
        for txt in fp.children("fp_text") {
            match txt.arg_str(1) {
                Some("reference") => {
                    if let Some(s) = txt.arg_str(2) {
                        refdes = s.to_string();
                    }
                }
                Some("value") => {
                    if let Some(s) = txt.arg_str(2) {
                        val_str = s.to_string();
                    }
                }
                _ => {}
            }
        }
        for prop in fp.children("property") {
            match prop.arg_str(1) {
                Some("Reference") => {
                    if let Some(s) = prop.arg_str(2) {
                        refdes = s.to_string();
                    }
                }
                Some("Value") => {
                    if let Some(s) = prop.arg_str(2) {
                        val_str = s.to_string();
                    }
                }
                _ => {}
            }
        }

        // A mounting hole is part of the board, not a component.
        if fp_name.to_ascii_uppercase().contains("MOUNTINGHOLE") {
            if let Some(pad) = fp.child("pad") {
                let size = pad.child("size").and_then(|s| s.arg_f64(1)).unwrap_or(0.0);
                let drill = pad.child("drill").and_then(|d| d.arg_f64(1)).unwrap_or(size);
                let clear = pad.child("clearance").and_then(|c| c.arg_f64(1)).unwrap_or(0.0);
                let plated = pad.arg_str(2) != Some("np_thru_hole");
                circuit.board.mounting_holes.push(MountingHole {
                    id: refdes,
                    position_mm: Vec2::new(x - cx, y - cy),
                    drill_mm: drill,
                    pad_mm: if plated { size } else { size.max(drill + 2.0 * clear) },
                    plated,
                });
            }
            continue;
        }

        if fp_name.starts_with("TestPoint:TestPoint_Pad") {
            if let Some(pad) = fp.child("pad") {
                let bottom = fp.child("layer").and_then(|l| l.arg_str(1)) == Some("B.Cu");
                circuit.board.testpoints.push(TestpointSpec {
                    id: refdes,
                    net: pad.child("net").and_then(|n| n.arg_str(2)).unwrap_or_default().to_string(),
                    position_mm: Vec2::new(x - cx, y - cy),
                    diameter_mm: pad.child("size").and_then(|s| s.arg_f64(1)).unwrap_or(1.0),
                    side: if bottom { TestpointSide::Bottom } else { TestpointSide::Top },
                    kind: TestpointKind::default(),
                    label: String::new(),
                });
            }
            continue;
        }

        let mpn = fp.children("property").find(|p| p.arg_str(1) == Some("MPN")).and_then(|p| p.arg_str(2));
        let part = part_named(mpn.unwrap_or(&val_str));
        let kind = part.map_or_else(|| infer_kind_from_ref_and_fp(&refdes, fp_name, &val_str), |p| p.kind);
        let mut comp = make_component(&refdes, kind, Vec2::new(x - cx, y - cy));
        comp.footprint = infer_footprint(fp_name, kind);
        if !val_str.is_empty() {
            comp.label = val_str.clone();
            if let Ok(parsed) = parse_si_value(&val_str) {
                comp.params.primary_value = parsed;
            }
        }
        if let Some(mpn) = mpn {
            comp.part_number = mpn.to_string();
        } else if part.is_some() || crate::library::pin_names(kind).len() > 3 && val_str.chars().any(|c| c.is_ascii_digit()) {
            // The value of a chip is its part number, and that decides its pinout.
            comp.part_number = val_str.clone();
        }

        // KiCad pads by number: the net of each, and where it is
        let mut pad_nets: Vec<(String, String)> = Vec::new();
        for pad in fp.children("pad").filter(|p| !is_stencil_only(p)) {
            let pnum = pad.arg_str(1).unwrap_or("1").to_string();
            let net_name = pad
                .child("net")
                .and_then(|n| {
                    n.arg_str(2)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.trim_start_matches('/').replace('/', "_"))
                        .or_else(|| n.arg_f64(1).and_then(|id| net_by_id.get(&(id as i64)).cloned()))
                })
                .unwrap_or_default();
            pad_nets.push((pnum, net_name));
        }
        take_kicad_pads(&mut comp, fp_name, &read_kicad_lands(fp, rot), Vec2::new(x - cx, y - cy), rot);
        let numbers: Vec<String> = (0..comp.pins.len()).map(|i| kicad_pin_number(&comp, i)).collect();
        for (i, pin) in comp.pins.iter_mut().enumerate() {
            let numbered = pad_nets.iter().find(|(n, _)| *n == numbers[i] || *n == pin.name);
            pin.net_name = numbered.or(pad_nets.get(i)).map(|(_, net)| net.clone()).unwrap_or_default();
        }
        // A chip with a pin table has every pin the file connects, and no others but its supply.
        if part_named(&comp.part_number).is_some() {
            comp.pins.iter_mut().for_each(|pin| pin.net_name.clear());
            for (number, net) in pad_nets.iter().filter(|(_, net)| !net.is_empty()) {
                if let Some(i) = pin_on_pad(&mut comp, number) {
                    comp.pins[i].net_name = net.clone();
                }
            }
        }

        circuit.components.push(comp);
    }

    circuit.rebuild_nets_from_pins();

    // 4. Parse routed copper trace segments: (segment (start x y) (end x y) (width w) (layer "F.Cu") (net id))
    for seg in root.children("segment") {
        let Some(st) = seg.child("start") else { continue };
        let Some(en) = seg.child("end") else { continue };
        let (Some(x0), Some(y0)) = (st.arg_f64(1), st.arg_f64(2)) else { continue };
        let (Some(x1), Some(y1)) = (en.arg_f64(1), en.arg_f64(2)) else { continue };
        let width = seg.child("width").and_then(|w| w.arg_f64(1)).unwrap_or(0.45);
        let layer_s = seg.child("layer").and_then(|l| l.arg_str(1)).unwrap_or("F.Cu");
        let layer = copper_layer_from_kicad(layer_s).unwrap_or(CopperLayer::Top);
        let net_id = seg.child("net").and_then(|n| n.arg_f64(1)).unwrap_or(0.0) as i64;
        let net_name = net_by_id.get(&net_id).cloned().unwrap_or_else(|| format!("N{net_id}"));
        circuit.traces.push(TraceSegment {
            net_name,
            layer,
            width_mm: width,
            points_mm: vec![Vec2::new(x0 - cx, y0 - cy), Vec2::new(x1 - cx, y1 - cy)],
        });
    }

    // 5. Parse plated vias: (via (at x y) (size d_out) (drill d_in) (net id))
    for via in root.children("via") {
        let Some(at) = via.child("at") else { continue };
        let (Some(vx), Some(vy)) = (at.arg_f64(1), at.arg_f64(2)) else { continue };
        let size = via.child("size").and_then(|s| s.arg_f64(1)).unwrap_or(0.8);
        let drill = via.child("drill").and_then(|d| d.arg_f64(1)).unwrap_or(0.35);
        let net_id = via.child("net").and_then(|n| n.arg_f64(1)).unwrap_or(0.0) as i64;
        let net_name = net_by_id.get(&net_id).cloned().unwrap_or_else(|| format!("N{net_id}"));
        circuit.vias.push(Via {
            net_name,
            position_mm: Vec2::new(vx - cx, vy - cy),
            outer_diameter_mm: size,
            drill_diameter_mm: drill,
        });
    }

    // 6. Copper zones, each on its own net and layer. Rule areas (keepouts) carry no copper.
    for (zi, zone) in root.children("zone").enumerate() {
        if zone.child("keepout").is_some() {
            continue;
        }
        let net = zone
            .child("net_name")
            .and_then(|n| n.arg_str(1))
            .map(str::to_string)
            .filter(|n| !n.is_empty())
            .or_else(|| {
                let id = zone.child("net").and_then(|n| n.arg_f64(1))? as i64;
                net_by_id.get(&id).cloned()
            })
            .unwrap_or_default();
        let outline: Vec<[f64; 2]> = zone
            .child("polygon")
            .and_then(|p| p.child("pts"))
            .into_iter()
            .flat_map(|pts| pts.children("xy"))
            .filter_map(|xy| Some([xy.arg_f64(1)? - cx, xy.arg_f64(2)? - cy]))
            .collect();
        let layers: Vec<CopperLayer> = zone
            .child("layer")
            .or_else(|| zone.child("layers"))
            .and_then(|l| l.as_list())
            .into_iter()
            .flatten()
            .skip(1)
            .filter_map(|l| l.as_atom())
            .flat_map(|name| match name {
                "F&B.Cu" => vec![CopperLayer::Top, CopperLayer::Bottom],
                "*.Cu" => vec![CopperLayer::Top, CopperLayer::Inner1, CopperLayer::Inner2, CopperLayer::Bottom],
                n => copper_layer_from_kicad(n).into_iter().collect(),
            })
            .collect();
        let span = |i: usize| {
            let (lo, hi) = outline
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[i]), hi.max(p[i])));
            hi - lo
        };
        let covers_board =
            outline.len() < 3 || span(0) * span(1) >= 0.8 * circuit.board.width_mm * circuit.board.height_mm;
        for layer in layers {
            if layer == CopperLayer::Bottom && net.eq_ignore_ascii_case("GND") && covers_board {
                circuit.board.gnd_copper_pour = true;
                continue;
            }
            let pads = zone.child("connect_pads");
            circuit.board.zones.push(CopperZone {
                id: format!("KZ{}_{}", zi + 1, kicad_layer_name(layer).trim_end_matches(".Cu")),
                net: net.clone(),
                layer,
                outline: outline.clone(),
                clearance_mm: pads
                    .and_then(|c| c.child("clearance"))
                    .and_then(|c| c.arg_f64(1))
                    .unwrap_or(0.25),
                thermal_spokes: pads.and_then(|c| c.arg_str(1)) != Some("yes"),
                priority: zone.child("priority").and_then(|p| p.arg_f64(1)).unwrap_or(0.0) as u32,
            });
        }
    }

    // If the KiCad board had footprints & nets but no segments yet, autoroute cleanly
    if circuit.traces.is_empty() && !circuit.components.is_empty() {
        autoroute_board(&mut circuit);
    }

    Ok(circuit)
}

/// Returns a clean, authentic KiCad 8 `.kicad_pcb` sample board (5V LED Status Module)
/// for instant 1-click KiCad import verification.
pub fn sample_kicad_pcb() -> &'static str {
    r#"(kicad_pcb
  (version 20240108)
  (generator "pcbnew")
  (title_block (title "KiCad 8 · 5V Dual LED Status Board"))
  (net 0 "")
  (net 1 "VCC")
  (net 2 "ANODE_A")
  (net 3 "ANODE_B")
  (net 4 "GND")
  (gr_rect (start 100 70) (end 180 120) (layer "Edge.Cuts") (width 0.15))
  (footprint "TerminalBlock:TerminalBlock_bornier-2_P5.08mm" (layer "F.Cu") (at 114 92.46 270)
    (property "Reference" "V1") (property "Value" "5V")
    (pad "1" thru_hole rect (at 0 0 270) (size 3 3) (drill 1.52) (layers "*.Cu" "*.Mask") (net 1 "VCC"))
    (pad "2" thru_hole circle (at 5.08 0 270) (size 3 3) (drill 1.52) (layers "*.Cu" "*.Mask") (net 4 "GND"))
  )
  (footprint "Resistor_SMD:R_0805_2012Metric" (layer "F.Cu") (at 138 84)
    (property "Reference" "R1") (property "Value" "220R")
    (pad "1" smd roundrect (at -0.9125 0) (size 1.025 1.4) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.243902) (net 1 "VCC"))
    (pad "2" smd roundrect (at 0.9125 0) (size 1.025 1.4) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.243902) (net 2 "ANODE_A"))
  )
  (footprint "Resistor_SMD:R_0805_2012Metric" (layer "F.Cu") (at 138 106)
    (property "Reference" "R2") (property "Value" "330R")
    (pad "1" smd roundrect (at -0.9125 0) (size 1.025 1.4) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.243902) (net 1 "VCC"))
    (pad "2" smd roundrect (at 0.9125 0) (size 1.025 1.4) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.243902) (net 3 "ANODE_B"))
  )
  (footprint "LED_THT:LED_D5.0mm" (layer "F.Cu") (at 165.27 84 180)
    (property "Reference" "LED1") (property "Value" "2.1V")
    (pad "1" thru_hole rect (at 0 0 180) (size 1.8 1.8) (drill 0.9) (layers "*.Cu" "*.Mask") (net 4 "GND"))
    (pad "2" thru_hole circle (at 2.54 0 180) (size 1.8 1.8) (drill 0.9) (layers "*.Cu" "*.Mask") (net 2 "ANODE_A"))
  )
  (footprint "LED_THT:LED_D5.0mm" (layer "F.Cu") (at 165.27 106 180)
    (property "Reference" "LED2") (property "Value" "2.0V")
    (pad "1" thru_hole rect (at 0 0 180) (size 1.8 1.8) (drill 0.9) (layers "*.Cu" "*.Mask") (net 4 "GND"))
    (pad "2" thru_hole circle (at 2.54 0 180) (size 1.8 1.8) (drill 0.9) (layers "*.Cu" "*.Mask") (net 3 "ANODE_B"))
  )
  (segment (start 114 92.46) (end 126 92.46) (width 0.8) (layer "F.Cu") (net 1))
  (segment (start 126 92.46) (end 137.0875 84) (width 0.8) (layer "F.Cu") (net 1))
  (segment (start 126 92.46) (end 137.0875 106) (width 0.8) (layer "F.Cu") (net 1))
  (segment (start 138.9125 84) (end 162.73 84) (width 0.6) (layer "F.Cu") (net 2))
  (segment (start 138.9125 106) (end 162.73 106) (width 0.6) (layer "F.Cu") (net 3))
  (segment (start 165.27 84) (end 165.27 106) (width 0.8) (layer "B.Cu") (net 4))
  (segment (start 165.27 106) (end 160.27 111) (width 0.8) (layer "B.Cu") (net 4))
  (segment (start 160.27 111) (end 127.46 111) (width 0.8) (layer "B.Cu") (net 4))
  (segment (start 127.46 111) (end 114 97.54) (width 0.8) (layer "B.Cu") (net 4))
  (via (at 165.27 95) (size 0.9) (drill 0.35) (net 4))
  (zone (net 4) (net_name "GND") (layer "B.Cu"))
)"#
}

fn kicad_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Deterministic RFC-4122-shaped UUID derived from SHA-256 so exported `.kicad_sch` and `.kicad_pcb`
/// files are 100% reproducible across runs and clean in version control.
fn deterministic_uuid(seed: &str) -> String {
    let h = crate::canonical::sha256_hex(seed.as_bytes());
    format!(
        "{}-{}-4{}-8{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

/// KiCad footprint of a part, or one of OpenCircuit's own for pads that no library footprint has.
fn kicad_footprint_name(comp: &Component) -> String {
    match land_pattern(comp) {
        Ok(p) if !p.kicad.is_empty() => p.kicad,
        Ok(p) => format!("OpenCircuit:{}", kicad_file_name(&p.package)),
        Err(_) => format!("OpenCircuit:Placeholder_{:?}", comp.footprint),
    }
}

/// Whether a pad is only an opening in the stencil, as the ones over the large pad under a chip are.
fn is_stencil_only(pad: &SExpr) -> bool {
    pad.child("layers").is_some_and(|l| l.arg_str(1) == Some("F.Paste") && l.arg_str(2).is_none())
}

/// Pads of a `(footprint ...)`, in its own frame. `None` when one has no plain position and size, or sits at an odd
/// angle to the footprint.
fn read_kicad_lands(fp: &SExpr, fp_angle: f64) -> Option<Vec<Land>> {
    let mut lands = Vec::new();
    for pad in fp.children("pad").filter(|p| p.arg_str(2) != Some("np_thru_hole") && !is_stencil_only(p)) {
        let at = pad.child("at")?;
        let (w, h) = pad.child("size").and_then(|s| Some((s.arg_f64(1)?, s.arg_f64(2)?)))?;
        let turn = (at.arg_f64(3).unwrap_or(fp_angle) - fp_angle).rem_euclid(180.0);
        let size_mm = match turn {
            t if !(0.01..=179.99).contains(&t) => Vec2::new(w, h),
            t if (t - 90.0).abs() < 0.01 => Vec2::new(h, w),
            _ => return None,
        };
        let narrow = w.min(h);
        let corner_mm = match pad.arg_str(3) {
            Some("circle" | "oval") => narrow * 0.5,
            Some("roundrect") => narrow * pad.child("roundrect_rratio").and_then(|r| r.arg_f64(1)).unwrap_or(0.25).clamp(0.0, 0.5),
            _ => 0.0,
        };
        lands.push(Land {
            number: pad.arg_str(1)?.to_string(),
            at_mm: Vec2::new(at.arg_f64(1)?, at.arg_f64(2)?),
            size_mm,
            corner_mm,
            drill_mm: pad.child("drill").and_then(|d| {
                if d.arg_str(1) == Some("oval") {
                    d.arg_f64(2).zip(d.arg_f64(3)).map(|(a, b)| a.min(b))
                } else {
                    d.arg_f64(1)
                }
            }),
            slot_mm: pad.child("drill").and_then(|d| {
                if d.arg_str(1) == Some("oval") {
                    let (a, b) = d.arg_f64(2).zip(d.arg_f64(3))?;
                    let stroke = (a - b).abs();
                    (stroke > 1e-4).then(|| if a > b { Vec2::new(stroke, 0.0) } else { Vec2::new(0.0, stroke) })
                } else {
                    None
                }
            }),
            paste_windows: (1, 1),
        });
    }
    (!lands.is_empty()).then_some(lands)
}

/// Gives an imported part the pads its file has: the library's when they are the same, else the file's own.
/// Sets its position and rotation to match, since KiCad may count both from somewhere else on the part.
fn take_kicad_pads(comp: &mut Component, fp_name: &str, lands: &Option<Vec<Land>>, at: Vec2, angle: f64) {
    comp.rotation_deg = kicad_angle(angle);
    let placeholder = fp_name.starts_with("OpenCircuit:Placeholder");
    let known = land_pattern(comp);
    let Some(lands) = lands.as_ref().filter(|_| !placeholder) else {
        if let Ok(p) = &known {
            comp.rotation_deg = (kicad_angle(angle) - p.turn_deg).rem_euclid(360.0);
        }
        if !placeholder {
            take_kicad_package(comp, fp_name);
        }
        fit_pins(comp);
        return;
    };
    let mean = |lands: &[Land]| {
        let sum = lands.iter().fold(Vec2::default(), |m, l| m.add(l.at_mm));
        Vec2::new(sum.x / lands.len() as f64, sum.y / lands.len() as f64)
    };
    // Where the middle of an OpenCircuit part is in the file's footprint.
    let of_pads = mean(lands);
    let middle = known.as_ref().map_or(of_pads, |p| {
        let own = mean(&p.lands);
        Vec2::new(of_pads.x - own.x, of_pads.y - own.y)
    });
    comp.position_mm = middle.rotate_deg(kicad_angle(angle)).add(at);

    let same = |p: &LandPattern| {
        let near = |a: Vec2, b: Vec2| a.dist(b) < 0.02;
        p.lands.len() == lands.len()
            && p.lands.iter().all(|a| {
                lands.iter().any(|b| {
                    let local = Vec2::new(b.at_mm.x - middle.x, b.at_mm.y - middle.y);
                    a.number == b.number && near(a.at_mm, local) && near(a.size_mm, b.size_mm) && a.drill_mm.is_some() == b.drill_mm.is_some()
                })
            })
    };
    match known {
        Ok(p) if same(&p) => comp.rotation_deg = (kicad_angle(angle) - p.turn_deg).rem_euclid(360.0),
        known => {
            let own: Vec<Land> = lands
                .iter()
                .map(|l| Land { at_mm: Vec2::new(l.at_mm.x - middle.x, l.at_mm.y - middle.y), ..l.clone() })
                .collect();
            if let Ok(json) = serde_json::to_string(&own) {
                comp.metadata.insert(LANDS_KEY.into(), json);
            }
            let name = fp_name.rsplit(':').next().unwrap_or(fp_name);
            comp.metadata.insert("package".into(), name.to_string());
            if let Ok(p) = known {
                let pinout: Vec<String> = p.pins.iter().map(|(pin, l)| format!("{pin}={}", p.lands[*l].number)).collect();
                comp.metadata.insert(PINOUT_KEY.into(), pinout.join(", "));
            }
        }
    }
    fit_pins(comp);
}

/// Notes the package an imported part names, unless it is the one OpenCircuit gives that part anyway.
fn take_kicad_package(comp: &mut Component, fp_name: &str) {
    if fp_name.trim().is_empty() || fp_name.starts_with("OpenCircuit:Placeholder") {
        return;
    }
    comp.metadata.insert("package".into(), fp_name.to_string());
    if land_pattern(comp).is_ok() {
        comp.metadata.remove("package");
    }
}

fn kicad_file_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') { c } else { '_' }).collect()
}

/// Pad number of a pin on its KiCad footprint. Placeholder pads are numbered in pin order.
fn kicad_pin_number(comp: &Component, pin: usize) -> String {
    land_pattern(comp)
        .ok()
        .and_then(|p| p.pins.iter().find(|(name, _)| *name == comp.pins[pin].name).map(|(_, l)| p.lands[*l].number.clone()))
        .unwrap_or_else(|| (pin + 1).to_string())
}

/// Every pad number of a pin, the first one first. None for a pin that only the simulation model has.
fn kicad_pin_numbers(comp: &Component, pin: usize) -> Vec<String> {
    let name = &comp.pins[pin].name;
    match land_pattern(comp) {
        Ok(p) if p.model_only.contains(name) => Vec::new(),
        Ok(p) => p.pins.iter().filter(|(n, _)| n == name).map(|(_, l)| p.lands[*l].number.clone()).collect(),
        Err(_) => vec![(pin + 1).to_string()],
    }
}

/// One pad of a part, in the frame of its KiCad footprint. `angle` is the part's, which KiCad repeats on each pad.
fn kicad_pad(number: &str, pad: &BoardPad, at: Vec2, angle: f64, net: &str) -> String {
    let (w, h) = (pad.size_mm.x, pad.size_mm.y);
    let half = pad.narrow_mm() * 0.5;
    let (shape, ratio) = if pad.is_round() {
        ("circle", String::new())
    } else if pad.corner_mm >= half - 1e-6 {
        ("oval", String::new())
    } else if pad.corner_mm < 1e-6 {
        ("rect", String::new())
    } else {
        ("roundrect", format!(" (roundrect_rratio {:.6})", pad.corner_mm * 0.5 / half))
    };
    let (kind, layers) = match pad.drill_mm {
        Some(d) => ("thru_hole", format!("(drill {d:.3}) (layers \"*.Cu\" \"*.Mask\")")),
        None if pad.paste && pad.paste_windows == (1, 1) => ("smd", "(layers \"F.Cu\" \"F.Paste\" \"F.Mask\")".to_string()),
        None => ("smd", "(layers \"F.Cu\" \"F.Mask\")".to_string()),
    };
    let turned = if angle == 0.0 { String::new() } else { format!(" {angle:.1}") };
    format!(
        "    (pad \"{}\" {kind} {shape} (at {:.4} {:.4}{turned}) (size {w:.4} {h:.4}) {layers}{ratio} {net})",
        kicad_escape(number),
        at.x,
        at.y
    )
}

fn kicad_symbol_lib_id(kind: ComponentKind) -> &'static str {
    match kind {
        ComponentKind::Resistor => "Device:R",
        ComponentKind::Capacitor => "Device:C",
        ComponentKind::Inductor => "Device:L",
        ComponentKind::Diode => "Device:D",
        ComponentKind::Led => "Device:LED",
        ComponentKind::MosfetN => "Device:Q_NMOS_GSD",
        ComponentKind::MosfetP => "Device:Q_PMOS_GSD",
        ComponentKind::BjtNpn => "Device:Q_NPN_CBE",
        ComponentKind::OpAmp => "Amplifier_Operational:LM358",
        ComponentKind::Switch => "Switch:SW_SPST",
        ComponentKind::VoltageSource | ComponentKind::Clock => "Simulation_SPICE:VDC",
        ComponentKind::CurrentSource => "Simulation_SPICE:IDC",
        ComponentKind::LogicAnd => "74xx:74HC08",
        ComponentKind::LogicOr => "74xx:74HC32",
        ComponentKind::LogicNot => "74xx:74HC04",
        ComponentKind::LogicNand => "74xx:74HC00",
        ComponentKind::LogicXor => "74xx:74HC86",
        ComponentKind::Ground => "power:GND",
        ComponentKind::Probe => "Connector:TestPoint",
    }
}

fn copper_layer_from_kicad(name: &str) -> Option<CopperLayer> {
    match name {
        "F.Cu" => Some(CopperLayer::Top),
        "In1.Cu" => Some(CopperLayer::Inner1),
        "In2.Cu" => Some(CopperLayer::Inner2),
        "B.Cu" => Some(CopperLayer::Bottom),
        _ => None,
    }
}

/// Turns an angle between the two conventions: KiCad counts anticlockwise on screen, the board model clockwise.
fn kicad_angle(deg: f64) -> f64 {
    let turned = (-deg).rem_euclid(360.0);
    if turned == 0.0 { 0.0 } else { turned }
}

/// Footprint that a connector with exported pads is named after.
fn kicad_connector_name(conn: &ConnectorSpec) -> String {
    let n = conn.pins.len();
    match conn.family {
        ConnectorFamily::JstXh => format!("Connector_JST:JST_XH_B{n}B-XH-A_1x{n:02}_P2.50mm_Vertical"),
        ConnectorFamily::PinHeader => format!("Connector_PinHeader_2.54mm:PinHeader_1x{n:02}_P2.54mm_Vertical"),
        ConnectorFamily::TerminalBlock => {
            format!("TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-{n}-5.08_1x{n:02}_P5.08mm_Horizontal")
        }
        _ => format!("OpenCircuit:{}_{n}P", conn.family.label().replace(' ', "_")),
    }
}

fn kicad_layer_name(layer: CopperLayer) -> &'static str {
    match layer {
        CopperLayer::Top => "F.Cu",
        CopperLayer::Inner1 => "In1.Cu",
        CopperLayer::Inner2 => "In2.Cu",
        CopperLayer::Bottom => "B.Cu",
    }
}

fn is_dnp_comp(comp: &Component) -> bool {
    comp.metadata
        .get("dnp")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

/// Exports an OpenCircuit `Circuit` as a deterministic KiCad 8/9 `.kicad_pcb` S-expression board
/// (Edge.Cuts outline & cutouts, 4-layer stackup, nets, footprints with pads & DNP flags, copper segments,
/// vias, mounting holes, keepout zones, and copper pour zones) that round-trips cleanly through `import_kicad_pcb`.
pub fn export_kicad_pcb(circuit: &Circuit) -> String {
    let snap = crate::canonical::build_canonical_snapshot(circuit);
    export_kicad_pcb_with_snapshot(circuit, &snap)
}

pub(crate) fn export_kicad_pcb_with_snapshot(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    use std::collections::BTreeMap;
    use std::fmt::Write;

    let mut out = String::with_capacity(16 * 1024);
    let ox = 150.0_f64; // Standard KiCad A4 board center offset (mm)
    let oy = 100.0_f64;
    let kx = |x: f64| ox + x;
    let ky = |y: f64| oy + y;

    let _ = writeln!(out, "(kicad_pcb");
    let _ = writeln!(out, "  (version 20240108)");
    let _ = writeln!(out, "  (generator \"opencircuit\")");
    let _ = writeln!(out, "  (generator_version \"0.10\")");
    let _ = writeln!(out, "  (general (thickness {:.2}))", circuit.board.thickness_mm);
    let _ = writeln!(out, "  (paper \"A4\")");
    let _ = writeln!(out, "  (title_block");
    let _ = writeln!(out, "    (title \"{}\")", kicad_escape(&circuit.name));
    let _ = writeln!(out, "    (comment 1 \"OpenCircuit ID: {}\")", kicad_escape(&circuit.id));
    let _ = writeln!(out, "    (comment 2 \"RFC-8785 source_sha256: {}\")", &snap.source_sha256[..16]);
    let _ = writeln!(out, "  )");

    out.push_str("  (layers\n");
    out.push_str("    (0 \"F.Cu\" signal)\n");
    if circuit.board.layer_count >= 4 {
        out.push_str("    (1 \"In1.Cu\" power)\n");
        out.push_str("    (2 \"In2.Cu\" power)\n");
    }
    out.push_str("    (31 \"B.Cu\" signal)\n");
    out.push_str("    (36 \"B.SilkS\" user \"B.Silkscreen\")\n");
    out.push_str("    (37 \"F.SilkS\" user \"F.Silkscreen\")\n");
    out.push_str("    (38 \"B.Mask\" user)\n");
    out.push_str("    (39 \"F.Mask\" user)\n");
    out.push_str("    (44 \"Edge.Cuts\" user)\n");
    out.push_str("    (46 \"B.CrtYd\" user \"B.Courtyard\")\n");
    out.push_str("    (47 \"F.CrtYd\" user \"F.Courtyard\")\n");
    out.push_str("  )\n");

    // Deterministic sorted net table: (net 0 "") + 1..N
    let mut net_ids: BTreeMap<String, usize> = BTreeMap::new();
    let _ = writeln!(out, "  (net 0 \"\")");
    // Nets that only a connector, testpoint, trace, via or zone uses follow the ones the parts are on.
    let named = circuit.nets.iter().map(|n| n.name.as_str());
    let others = (circuit.connectors.iter().flat_map(|c| c.pins.iter().map(|p| p.net.trim())))
        .chain(circuit.board.testpoints.iter().map(|t| t.net.as_str()))
        .chain(circuit.traces.iter().map(|t| t.net_name.as_str()))
        .chain(circuit.vias.iter().map(|v| v.net_name.as_str()))
        .chain(circuit.board.zones.iter().map(|z| z.net.as_str()));
    for name in named.chain(others) {
        if name.is_empty() || net_ids.contains_key(name) {
            continue;
        }
        let nid = net_ids.len() + 1;
        net_ids.insert(name.to_string(), nid);
        let _ = writeln!(out, "  (net {nid} \"{}\")", kicad_escape(name));
    }

    // Board outline on Edge.Cuts
    let hw = circuit.board.width_mm * 0.5;
    let hh = circuit.board.height_mm * 0.5;
    if circuit.board.outline.len() >= 3 {
        let n = circuit.board.outline.len();
        for i in 0..n {
            let a = circuit.board.outline[i];
            let b = circuit.board.outline[(i + 1) % n];
            let _ = writeln!(
                out,
                "  (gr_line (start {:.3} {:.3}) (end {:.3} {:.3}) (stroke (width 0.15) (type solid)) (layer \"Edge.Cuts\") (uuid \"{}\"))",
                kx(a[0]),
                ky(a[1]),
                kx(b[0]),
                ky(b[1]),
                deterministic_uuid(&format!("{}:edge:{i}", circuit.id))
            );
        }
    } else {
        let _ = writeln!(
            out,
            "  (gr_rect (start {:.3} {:.3}) (end {:.3} {:.3}) (stroke (width 0.15) (type solid)) (fill none) (layer \"Edge.Cuts\") (uuid \"{}\"))",
            kx(-hw),
            ky(-hh),
            kx(hw),
            ky(hh),
            deterministic_uuid(&format!("{}:edge_rect", circuit.id))
        );
    }

    // Internal cutouts on Edge.Cuts
    for cut in &circuit.board.cutouts {
        let _ = writeln!(
            out,
            "  (gr_rect (start {:.3} {:.3}) (end {:.3} {:.3}) (stroke (width 0.15) (type solid)) (fill none) (layer \"Edge.Cuts\") (uuid \"{}\"))",
            kx(cut.center_mm.x - cut.width_mm * 0.5),
            ky(cut.center_mm.y - cut.height_mm * 0.5),
            kx(cut.center_mm.x + cut.width_mm * 0.5),
            ky(cut.center_mm.y + cut.height_mm * 0.5),
            deterministic_uuid(&format!("{}:cutout:{}", circuit.id, cut.id))
        );
    }

    // Footprints (components)
    for comp in &circuit.components {
        let fp_name = kicad_footprint_name(comp);
        let angle = placement_angle_deg(comp);
        let dnp = is_dnp_comp(comp);
        let uid = deterministic_uuid(&format!("{}:fp:{}", circuit.id, comp.id));
        let _ = writeln!(
            out,
            "  (footprint \"{fp_name}\" (layer \"F.Cu\") (uuid \"{uid}\")"
        );
        let _ = writeln!(
            out,
            "    (at {:.3} {:.3} {:.1})",
            kx(comp.position_mm.x),
            ky(comp.position_mm.y),
            angle
        );
        let _ = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at 0 -2.5 0) (layer \"F.SilkS\"))",
            kicad_escape(&comp.id)
        );
        let _ = writeln!(
            out,
            "    (property \"Value\" \"{}\" (at 0 2.5 0) (layer \"F.Fab\"))",
            kicad_escape(&comp.label)
        );
        if !comp.part_number.is_empty() {
            let _ = writeln!(
                out,
                "    (property \"MPN\" \"{}\" (at 0 4.0 0) (layer \"F.Fab\"))",
                kicad_escape(&comp.part_number)
            );
        }
        if dnp {
            out.push_str("    (attr smd dnp exclude_from_bom)\n");
        }
        let net_of = |net: &str| {
            let id = net_ids.get(net).copied().unwrap_or(0);
            format!("(net {id} \"{}\")", if id > 0 { kicad_escape(net) } else { String::new() })
        };
        let pattern = land_pattern(comp).ok();
        for (i, pad) in component_pads(comp).iter().enumerate() {
            let (number, at) = match &pattern {
                Some(p) => (p.lands[i].number.clone(), p.lands[i].at_mm),
                None => ((i + 1).to_string(), comp.pins[i].local_position_mm),
            };
            let _ = writeln!(out, "{}", kicad_pad(&number, pad, at, angle, &net_of(&pad.net)));
            if pad.paste_windows != (1, 1) {
                // The same openings, counted from the footprint's own origin.
                let still = BoardPad { position_mm: at, rotation_deg: 0.0, ..pad.clone() };
                for window in still.stencil() {
                    let turned = if angle == 0.0 { String::new() } else { format!(" {angle:.1}") };
                    let (at, size) = (window.position_mm, window.size_mm);
                    let _ = writeln!(
                        out,
                        "    (pad \"\" smd roundrect (at {:.4} {:.4}{turned}) (size {:.4} {:.4}) (layers \"F.Paste\") (roundrect_rratio {:.6}))",
                        at.x,
                        at.y,
                        size.x,
                        size.y,
                        window.corner_mm / window.narrow_mm()
                    );
                }
            }
        }
        out.push_str("  )\n");
    }

    // Connectors. A family without a known pattern keeps its place and name, but gets no guessed pads.
    for conn in &circuit.connectors {
        let uid = deterministic_uuid(&format!("{}:conn:{}", circuit.id, conn.id));
        let _ = writeln!(
            out,
            "  (footprint \"{}\" (layer \"F.Cu\") (uuid \"{uid}\")",
            kicad_escape(&kicad_connector_name(conn))
        );
        let _ = writeln!(
            out,
            "    (at {:.3} {:.3} {:.1})",
            kx(conn.position_mm.x),
            ky(conn.position_mm.y),
            kicad_angle(conn.rotation_deg)
        );
        let _ = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at 0 -3.0 0) (layer \"F.SilkS\"))",
            kicad_escape(&conn.id)
        );
        let _ = writeln!(
            out,
            "    (property \"Value\" \"{}\" (at 0 3.0 0) (layer \"F.Fab\"))",
            kicad_escape(&conn.label)
        );
        for (i, pad) in connector_pads(conn).iter().enumerate() {
            let local = crate::pads::connector_pin_local_mm(conn, i);
            let _ = writeln!(
                out,
                "    (pad \"{}\" thru_hole circle (at {:.3} {:.3}) (size {:.2} {:.2}) (drill {:.2}) (layers \"*.Cu\" \"*.Mask\") (net {} \"{}\"))",
                conn.pins[i].pin,
                local.x,
                local.y,
                pad.size_mm.x,
                pad.size_mm.y,
                pad.drill_mm.unwrap_or(0.0),
                net_ids.get(&pad.net).copied().unwrap_or(0),
                kicad_escape(&pad.net)
            );
        }
        out.push_str("  )\n");
    }

    // Testpoints
    for tp in &circuit.board.testpoints {
        let uid = deterministic_uuid(&format!("{}:tp:{}", circuit.id, tp.id));
        let side = if tp.side == TestpointSide::Bottom { "B" } else { "F" };
        let _ = writeln!(
            out,
            "  (footprint \"TestPoint:TestPoint_Pad_D{:.1}mm\" (layer \"{side}.Cu\") (uuid \"{uid}\") (at {:.3} {:.3})",
            tp.diameter_mm,
            kx(tp.position_mm.x),
            ky(tp.position_mm.y)
        );
        let _ = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at 0 -2.0 0) (layer \"{side}.SilkS\"))",
            kicad_escape(&tp.id)
        );
        let _ = writeln!(
            out,
            "    (pad \"1\" smd circle (at 0 0) (size {:.2} {:.2}) (layers \"{side}.Cu\" \"{side}.Mask\") (net {} \"{}\"))",
            tp.diameter_mm,
            tp.diameter_mm,
            net_ids.get(&tp.net).copied().unwrap_or(0),
            kicad_escape(&tp.net)
        );
        out.push_str("  )\n");
    }

    // Mounting holes, including the corner holes that a board without any declared gets in the drill file
    let declared = !circuit.board.mounting_holes.is_empty();
    for (i, mh) in mounting_holes(&circuit.board).iter().enumerate() {
        let id = if declared { mh.label.clone() } else { format!("H{}", i + 1) };
        let uid = deterministic_uuid(&format!("{}:mh:{id}", circuit.id));
        let _ = writeln!(
            out,
            "  (footprint \"MountingHole:MountingHole_{:.1}mm\" (layer \"F.Cu\") (uuid \"{uid}\") (at {:.3} {:.3})",
            mh.drill_mm,
            kx(mh.position_mm.x),
            ky(mh.position_mm.y)
        );
        let _ = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at 0 -4.0 0) (layer \"F.SilkS\"))",
            kicad_escape(&id)
        );
        if mh.plated {
            let _ = writeln!(
                out,
                "    (pad \"1\" thru_hole circle (at 0 0) (size {:.2} {:.2}) (drill {:.3}) (layers \"*.Cu\" \"*.Mask\"))",
                mh.ring_mm, mh.ring_mm, mh.drill_mm
            );
        } else {
            let _ = writeln!(
                out,
                "    (pad \"\" np_thru_hole circle (at 0 0) (size {:.3} {:.3}) (drill {:.3}) (layers \"*.Cu\" \"*.Mask\") (clearance {:.3}))",
                mh.drill_mm,
                mh.drill_mm,
                mh.drill_mm,
                (mh.keepout_mm - mh.drill_mm) * 0.5
            );
        }
        out.push_str("  )\n");
    }

    // Copper trace segments
    let mut seg_idx = 0usize;
    for tr in &circuit.traces {
        let nid = net_ids.get(&tr.net_name).copied().unwrap_or(0);
        let lname = kicad_layer_name(tr.layer);
        for pair in tr.points_mm.windows(2) {
            seg_idx += 1;
            let _ = writeln!(
                out,
                "  (segment (start {:.3} {:.3}) (end {:.3} {:.3}) (width {:.3}) (layer \"{lname}\") (net {nid}) (uuid \"{}\"))",
                kx(pair[0].x),
                ky(pair[0].y),
                kx(pair[1].x),
                ky(pair[1].y),
                tr.width_mm,
                deterministic_uuid(&format!("{}:seg:{seg_idx}", circuit.id))
            );
        }
    }

    // Vias
    for (vi, via) in circuit.vias.iter().enumerate() {
        let nid = net_ids.get(&via.net_name).copied().unwrap_or(0);
        let _ = writeln!(
            out,
            "  (via (at {:.3} {:.3}) (size {:.3}) (drill {:.3}) (layers \"F.Cu\" \"B.Cu\") (net {nid}) (uuid \"{}\"))",
            kx(via.position_mm.x),
            ky(via.position_mm.y),
            via.outer_diameter_mm,
            via.drill_diameter_mm,
            deterministic_uuid(&format!("{}:via:{vi}", circuit.id))
        );
    }

    // Keepout zones
    for ko in &circuit.board.keepouts {
        let x0 = kx(ko.center_mm.x - ko.width_mm * 0.5);
        let y0 = ky(ko.center_mm.y - ko.height_mm * 0.5);
        let x1 = kx(ko.center_mm.x + ko.width_mm * 0.5);
        let y1 = ky(ko.center_mm.y + ko.height_mm * 0.5);
        let _ = writeln!(
            out,
            "  (zone (net 0) (net_name \"\") (layers \"*.Cu\") (uuid \"{}\") (keepout (tracks not_allowed) (vias not_allowed) (pads allowed) (copperpour not_allowed) (footprints allowed)) (polygon (pts (xy {x0:.2} {y0:.2}) (xy {x1:.2} {y0:.2}) (xy {x1:.2} {y1:.2}) (xy {x0:.2} {y1:.2}))))",
            deterministic_uuid(&format!("{}:ko:{}", circuit.id, ko.id))
        );
    }

    // Copper zones. KiCad fills them itself, so the rules that decide the gaps and spokes travel with each one.
    let rules = crate::drc::resolve_design_rules_for_circuit(circuit);
    let mut zone = |id: &str, net: &str, layer: CopperLayer, pts: &[Vec2], clearance: f64, spokes: bool, priority: u32| {
        let clearance = clearance.max(rules.min_clearance_mm).max(crate::copper::net_clearance(circuit, net));
        let pts: Vec<String> = pts.iter().map(|p| format!("(xy {:.3} {:.3})", kx(p.x), ky(p.y))).collect();
        let _ = writeln!(
            out,
            "  (zone (net {}) (net_name \"{}\") (layer \"{}\") (uuid \"{}\") (name \"{}\") (hatch edge 0.5) (priority {priority}) (connect_pads{} (clearance {clearance:.3})) (min_thickness {:.2}) (fill yes (thermal_gap {clearance:.3}) (thermal_bridge_width {:.2})) (polygon (pts {})))",
            net_ids.get(net).copied().unwrap_or(0),
            kicad_escape(net),
            kicad_layer_name(layer),
            deterministic_uuid(&format!("{}:zone:{id}", circuit.id)),
            kicad_escape(id),
            if spokes { "" } else { " yes" },
            crate::copper::MIN_POUR_WIDTH_MM,
            crate::copper::THERMAL_SPOKE_WIDTH_MM,
            pts.join(" ")
        );
    };
    if circuit.board.gnd_copper_pour {
        if let Some(gnd) = crate::copper::ground_net(circuit) {
            let edge = rules.min_edge_clearance_mm;
            let outline = if circuit.board.outline.len() >= 3 {
                crate::copper::board_outline(&circuit.board)
            } else {
                [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                    .iter()
                    .map(|&(sx, sy)| Vec2::new(sx * (hw - edge), sy * (hh - edge)))
                    .collect()
            };
            let id = crate::copper::GND_POUR_ZONE_ID;
            zone(id, &gnd, CopperLayer::Bottom, &outline, crate::copper::GND_POUR_CLEARANCE_MM, true, 0);
        }
    }
    for z in circuit.board.zones.iter().filter(|z| z.outline.len() >= 3) {
        let pts: Vec<Vec2> = z.outline.iter().map(|p| Vec2::new(p[0], p[1])).collect();
        // The board-wide ground pour always yields, so declared zones start one step above it.
        let priority = z.priority + u32::from(circuit.board.gnd_copper_pour);
        zone(&z.id, &z.net, z.layer, &pts, z.clearance_mm, z.thermal_spokes, priority);
    }

    out.push_str(")\n");
    out
}

/// Exports an OpenCircuit `Circuit` as a deterministic KiCad 8/9 `.kicad_sch` S-expression schematic
/// with embedded `lib_symbols`, placed component symbols (RefDes, Value, Footprint, MPN, DNP),
/// connector blocks, global net labels, orthogonal wires, and RFC-8785 provenance metadata.
pub fn export_kicad_sch(circuit: &Circuit) -> String {
    let snap = crate::canonical::build_canonical_snapshot(circuit);
    export_kicad_sch_with_snapshot(circuit, &snap)
}

pub(crate) fn export_kicad_sch_with_snapshot(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    use std::collections::BTreeMap;
    use std::fmt::Write;

    let mut out = String::with_capacity(14 * 1024);

    let _ = writeln!(out, "(kicad_sch");
    let _ = writeln!(out, "  (version 20231120)");
    let _ = writeln!(out, "  (generator \"opencircuit\")");
    let _ = writeln!(out, "  (generator_version \"0.10\")");
    let _ = writeln!(
        out,
        "  (uuid \"{}\")",
        deterministic_uuid(&format!("{}:sch_root", circuit.id))
    );
    let _ = writeln!(out, "  (paper \"A4\")");
    let _ = writeln!(out, "  (title_block");
    let _ = writeln!(out, "    (title \"{}\")", kicad_escape(&circuit.name));
    let _ = writeln!(out, "    (comment 1 \"OpenCircuit ID: {}\")", kicad_escape(&circuit.id));
    let _ = writeln!(out, "    (comment 2 \"source_sha256: {}\")", &snap.source_sha256[..16]);
    let _ = writeln!(out, "    (comment 3 \"sim_semantic_sha256: {}\")", &snap.sim_semantic_sha256[..16]);
    let _ = writeln!(out, "  )");

    // Collect distinct library symbol IDs used in this schematic
    // One symbol for each kind of part and pad numbering, so that a symbol pin and its footprint pad share a number.
    let mut symbols: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut symbol_of: Vec<String> = Vec::new();
    for comp in &circuit.components {
        let mut pins = String::new();
        for (pi, pin) in comp.pins.iter().enumerate() {
            let (x, turn) = if pi == 0 { (-5.08, 0) } else { (5.08, 180) };
            let y = if pi >= 2 { -2.54 * (pi as f64 - 1.0) } else { 0.0 };
            // Pads that share a pin sit on top of each other in the symbol, which KiCad reads as joined.
            for number in kicad_pin_numbers(comp, pi) {
                let _ = write!(
                    pins,
                    " (pin passive line (at {x} {y} {turn}) (length 2.54) (name \"{}\") (number \"{}\"))",
                    kicad_escape(&pin.name),
                    kicad_escape(&number)
                );
            }
        }
        let base = match part_named(&comp.part_number) {
            Some(_) => format!("OpenCircuit:{}", kicad_file_name(&comp.part_number)),
            None => kicad_symbol_lib_id(comp.kind).to_string(),
        };
        let known = symbols.entry(base.clone()).or_default();
        let nth = known.iter().position(|p| *p == pins).unwrap_or_else(|| {
            known.push(pins);
            known.len() - 1
        });
        symbol_of.push(if nth == 0 { base } else { format!("{base}_{nth}") });
    }
    out.push_str("  (lib_symbols\n");
    for (lib_id, pins) in symbols.iter().flat_map(|(base, all)| {
        all.iter().enumerate().map(move |(n, pins)| (if n == 0 { base.to_string() } else { format!("{base}_{n}") }, pins))
    }) {
        let unit = lib_id.split_once(':').map_or(lib_id.as_str(), |(_, name)| name);
        let _ = writeln!(
            out,
            "    (symbol \"{lib_id}\" (in_bom yes) (on_board yes)\n      (property \"Reference\" \"U\" (at 0 2.54 0) (effects (font (size 1.27 1.27))))\n      (property \"Value\" \"{lib_id}\" (at 0 -2.54 0) (effects (font (size 1.27 1.27))))\n      (symbol \"{unit}_0_1\" (rectangle (start -2.54 -2.54) (end 2.54 2.54) (stroke (width 0.254)) (fill (type background))))\n      (symbol \"{unit}_1_1\"{pins})\n    )"
        );
    }
    out.push_str("  )\n");

    // Map board mm coordinates onto KiCad A4 schematic grid (2.54mm multiples)
    let snap254 = |v: f64| (v / 2.54).round() * 2.54;
    let sx = |x_mm: f64| snap254(148.5 + x_mm * 1.8).clamp(25.4, 271.78);
    let sy = |y_mm: f64| snap254(105.0 + y_mm * 1.8).clamp(25.4, 185.42);

    let mut net_anchors: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();

    for (comp, lib_id) in circuit.components.iter().zip(&symbol_of) {
        let cx = sx(comp.position_mm.x);
        let cy = sy(comp.position_mm.y);
        let fp_name = kicad_footprint_name(comp);
        let dnp = is_dnp_comp(comp);
        let uid = deterministic_uuid(&format!("{}:sch_sym:{}", circuit.id, comp.id));

        let _ = writeln!(
            out,
            "  (symbol (lib_id \"{lib_id}\") (at {cx:.2} {cy:.2} 0) (unit 1) (exclude_from_sim {}) (in_bom {}) (on_board yes) (dnp {}) (uuid \"{uid}\")",
            if dnp { "yes" } else { "no" },
            if dnp { "no" } else { "yes" },
            if dnp { "yes" } else { "no" }
        );
        let _ = writeln!(
            out,
            "    (property \"Reference\" \"{}\" (at {:.2} {:.2} 0) (effects (font (size 1.27 1.27))))",
            kicad_escape(&comp.id),
            cx,
            cy - 3.81
        );
        let _ = writeln!(
            out,
            "    (property \"Value\" \"{}\" (at {:.2} {:.2} 0) (effects (font (size 1.27 1.27))))",
            kicad_escape(&comp.label),
            cx,
            cy + 3.81
        );
        let _ = writeln!(
            out,
            "    (property \"Footprint\" \"{fp_name}\" (at {cx:.2} {cy:.2} 0) (effects (font (size 1.27 1.27)) hide))"
        );
        if !comp.part_number.is_empty() {
            let _ = writeln!(
                out,
                "    (property \"MPN\" \"{}\" (at {cx:.2} {cy:.2} 0) (effects (font (size 1.27 1.27)) hide))",
                kicad_escape(&comp.part_number)
            );
        }
        for (pi, pin) in comp.pins.iter().enumerate() {
            let numbers = kicad_pin_numbers(comp, pi);
            for pnum in &numbers {
                let _ = writeln!(
                    out,
                    "    (pin \"{pnum}\" (uuid \"{}\"))",
                    deterministic_uuid(&format!("{}:sch_pin:{}:{pnum}", circuit.id, comp.id))
                );
            }
            if numbers.is_empty() {
                continue;
            }
            let px = if pi == 0 { cx - 5.08 } else { cx + 5.08 };
            let py = if pi >= 2 { cy + 2.54 * (pi as f64 - 1.0) } else { cy };
            if !pin.net_name.trim().is_empty() {
                net_anchors
                    .entry(pin.net_name.clone())
                    .or_default()
                    .push((px, py));
            }
        }
        out.push_str("  )\n");
    }

    // Orthogonal Manhattan wires + global net labels for every net
    let mut wire_idx = 0usize;
    let mut lbl_idx = 0usize;
    for (net_name, pts) in &net_anchors {
        let mut sorted = pts.clone();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        let is_gnd = net_name.eq_ignore_ascii_case("GND") || net_name == "0";
        if !is_gnd {
            for pair in sorted.windows(2) {
                let (x1, y1) = pair[0];
                let (x2, y2) = pair[1];
                let mx = snap254((x1 + x2) * 0.5);
                wire_idx += 1;
                let _ = writeln!(
                    out,
                    "  (wire (pts (xy {x1:.2} {y1:.2}) (xy {mx:.2} {y1:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
                    deterministic_uuid(&format!("{}:wire_h1:{wire_idx}", circuit.id))
                );
                if (y1 - y2).abs() > 0.01 {
                    wire_idx += 1;
                    let _ = writeln!(
                        out,
                        "  (wire (pts (xy {mx:.2} {y1:.2}) (xy {mx:.2} {y2:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
                        deterministic_uuid(&format!("{}:wire_v:{wire_idx}", circuit.id))
                    );
                }
                wire_idx += 1;
                let _ = writeln!(
                    out,
                    "  (wire (pts (xy {mx:.2} {y2:.2}) (xy {x2:.2} {y2:.2})) (stroke (width 0) (type default)) (uuid \"{}\"))",
                    deterministic_uuid(&format!("{}:wire_h2:{wire_idx}", circuit.id))
                );
            }
        }
        // Place clean net labels at anchor points
        let label_targets: Vec<(f64, f64)> = if is_gnd {
            sorted.clone()
        } else {
            sorted.first().copied().into_iter().collect()
        };
        for (lx, ly) in label_targets {
            lbl_idx += 1;
            let _ = writeln!(
                out,
                "  (global_label \"{}\" (shape passive) (at {lx:.2} {ly:.2} 0) (effects (font (size 1.27 1.27))) (uuid \"{}\"))",
                kicad_escape(net_name),
                deterministic_uuid(&format!("{}:glabel:{lbl_idx}", circuit.id))
            );
        }
    }

    out.push_str("  (sheet_instances (path \"/\" (page \"1\")))\n");
    out.push_str(")\n");
    out
}

/// Imports a KiCad 7/8/9 `.kicad_sch` S-expression schematic into a live, autorouted OpenCircuit `Circuit`
/// (resolving `(wire ...)`, `(label ...)`, `(global_label ...)`, `(symbol ...)` properties, DNP flags,
/// footprints, and MPNs) — completing bidirectional KiCad schematic round-tripping.
pub fn import_kicad_sch(src: &str) -> Result<Circuit, String> {
    let root = parse_sexpr(src)?;
    if root.tag() != Some("kicad_sch") {
        return Err("Expected root '(kicad_sch ...)' S-expression".into());
    }

    let title = root
        .child("title_block")
        .and_then(|tb| tb.child("title"))
        .and_then(|t| t.arg_str(1))
        .unwrap_or("Imported KiCad Schematic")
        .to_string();

    // Union-Find over 0.1mm-quantized schematic grid points (wires + labels + power ports)
    let quant = |x: f64, y: f64| -> (i64, i64) { ((x * 10.0).round() as i64, (y * 10.0).round() as i64) };
    struct SchGraph {
        pt_id: HashMap<(i64, i64), usize>,
        coords: Vec<(f64, f64)>,
        parent: Vec<usize>,
    }
    impl SchGraph {
        fn new() -> Self {
            Self {
                pt_id: HashMap::new(),
                coords: Vec::new(),
                parent: Vec::new(),
            }
        }
        fn intern(&mut self, x: f64, y: f64) -> usize {
            let key = ((x * 10.0).round() as i64, (y * 10.0).round() as i64);
            if let Some(&id) = self.pt_id.get(&key) {
                id
            } else {
                let id = self.parent.len();
                self.pt_id.insert(key, id);
                self.coords.push((x, y));
                self.parent.push(id);
                id
            }
        }
        fn find(&mut self, mut a: usize) -> usize {
            while self.parent[a] != a {
                self.parent[a] = self.parent[self.parent[a]];
                a = self.parent[a];
            }
            a
        }
        fn union(&mut self, a: usize, b: usize) {
            let ra = self.find(a);
            let rb = self.find(b);
            if ra != rb {
                self.parent[rb] = ra;
            }
        }
    }
    let mut graph = SchGraph::new();

    // 1. Parse all `(wire (pts (xy x1 y1) (xy x2 y2) ...))` segments
    for w in root.children("wire") {
        if let Some(pts) = w.child("pts") {
            let mut prev: Option<usize> = None;
            for xy in pts.children("xy") {
                if let (Some(x), Some(y)) = (xy.arg_f64(1), xy.arg_f64(2)) {
                    let cur = graph.intern(x, y);
                    if let Some(p) = prev {
                        graph.union(p, cur);
                    }
                    prev = Some(cur);
                }
            }
        }
    }

    // 2. Parse labels (`global_label`, `label`, `hierarchical_label`) and attach net names to roots
    let mut label_pts: Vec<(usize, String)> = Vec::new();
    for tag in ["global_label", "label", "hierarchical_label"] {
        for lbl in root.children(tag) {
            let Some(name) = lbl.arg_str(1) else {
                continue;
            };
            if let Some(at) = lbl.child("at") {
                if let (Some(x), Some(y)) = (at.arg_f64(1), at.arg_f64(2)) {
                    let id = graph.intern(x, y);
                    label_pts.push((id, name.trim().to_string()));
                }
            }
        }
    }

    // Also link identical global_label names across disconnected schematic stubs
    let mut first_by_name: HashMap<String, usize> = HashMap::new();
    for (id, name) in &label_pts {
        if let Some(&first_id) = first_by_name.get(name) {
            graph.union(first_id, *id);
        } else {
            first_by_name.insert(name.clone(), *id);
        }
    }

    let mut root_net_name: HashMap<usize, String> = HashMap::new();
    for (id, name) in &label_pts {
        let r = graph.find(*id);
        root_net_name.entry(r).or_insert_with(|| name.clone());
    }

    // 3. Parse placed `(symbol ...)` instances
    let mut components: Vec<Component> = Vec::new();
    let mut auto_net_counter = 1usize;

    for sym in root.children("symbol") {
        let lib_id = sym
            .child("lib_id")
            .and_then(|n| n.arg_str(1))
            .unwrap_or("");
        let (sx, sy) = sym
            .child("at")
            .and_then(|a| Some((a.arg_f64(1)?, a.arg_f64(2)?)))
            .unwrap_or((148.5, 105.0));

        // Power symbols (`power:GND`, `power:VCC`, etc.) label their anchor point instead of spawning a BOM part
        if lib_id.starts_with("power:") {
            let pwr_name = lib_id.trim_start_matches("power:").to_string();
            let id = graph.intern(sx, sy);
            let r = graph.find(id);
            root_net_name.insert(r, pwr_name);
            continue;
        }

        let mut refdes = String::new();
        let mut value = String::new();
        let mut fp_str = String::new();
        let mut mpn = String::new();
        for prop in sym.children("property") {
            let k = prop.arg_str(1).unwrap_or("");
            let v = prop.arg_str(2).unwrap_or("");
            match k {
                "Reference" => refdes = v.to_string(),
                "Value" => value = v.to_string(),
                "Footprint" => fp_str = v.to_string(),
                "MPN" => mpn = v.to_string(),
                _ => {}
            }
        }
        if refdes.is_empty() || refdes.starts_with('#') {
            continue;
        }
        let dnp = sym
            .child("dnp")
            .and_then(|d| d.arg_str(1))
            .map(|v| v.eq_ignore_ascii_case("yes") || v == "true")
            .unwrap_or(false);

        let part = part_named(if mpn.is_empty() { &value } else { &mpn });
        let kind = part.map_or_else(|| infer_kind_from_ref_and_fp(&refdes, &fp_str, &value), |p| p.kind);
        let fp = infer_footprint(&fp_str, kind);
        let bx = ((sx - 148.5) / 1.8).clamp(-44.0, 44.0);
        let by = ((sy - 105.0) / 1.8).clamp(-28.0, 28.0);

        let mut comp = make_component(refdes.clone(), kind, Vec2::new(bx, by));
        comp.footprint = fp;
        if !value.is_empty() {
            comp.label = value.clone();
            if let Ok(v) = parse_si_value(&value) {
                if v.is_finite() && v > 0.0 {
                    comp.params.primary_value = v;
                }
            }
        }
        if !mpn.is_empty() {
            comp.part_number = mpn;
        } else if part.is_some() {
            comp.part_number = value.clone();
        }
        take_kicad_package(&mut comp, &fp_str);
        fit_pins(&mut comp);
        if dnp {
            comp.metadata.insert("dnp".into(), "true".into());
        }

        // Where each pin is on the sheet. The symbol says so for a chip with a pin table, whose pins vary.
        let mut spots: Vec<(usize, f64, f64)> = Vec::new();
        if part.is_some() {
            let turn = sym.child("at").and_then(|a| a.arg_f64(3)).unwrap_or(0.0);
            let symbol = root.child("lib_symbols").and_then(|l| l.children("symbol").find(|s| s.arg_str(1) == Some(lib_id)));
            for pin in symbol.iter().flat_map(|s| s.children("symbol")).flat_map(|unit| unit.children("pin")) {
                let number = pin.child("number").and_then(|n| n.arg_str(1)).unwrap_or_default();
                let at = pin.child("at").map(|a| Vec2::new(a.arg_f64(1).unwrap_or(0.0), a.arg_f64(2).unwrap_or(0.0)));
                if let (Some(at), Some(i)) = (at, pin_on_pad(&mut comp, number)) {
                    // Symbols have Y up, and turn anticlockwise.
                    let at = Vec2::new(at.x, -at.y).rotate_deg(-turn);
                    spots.push((i, sx + at.x, sy + at.y));
                }
            }
        } else {
            for pi in 0..comp.pins.len() {
                let px = if pi == 0 { sx - 5.08 } else { sx + 5.08 };
                let py = if pi >= 2 { sy + 2.54 * (pi as f64 - 1.0) } else { sy };
                spots.push((pi, px, py));
            }
        }
        // Resolve pin nets from our wire/label connectivity graph
        for (pi, px, py) in spots {
            let pin = &mut comp.pins[pi];
            let exact = graph.pt_id.get(&quant(px, py)).copied();
            // The nearest wire is a guess, which a chip with closely spaced pins can't take.
            let matched_id = exact.or_else(|| {
                if part.is_some() {
                    return None;
                }
                graph
                    .coords
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, &(cx, cy))| {
                        let d2 = (cx - px).powi(2) + (cy - py).powi(2);
                        if d2 <= 36.0 { Some((idx, d2)) } else { None }
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(idx, _)| idx)
            });
            if let Some(pid) = matched_id {
                let r = graph.find(pid);
                let net = root_net_name.entry(r).or_insert_with(|| {
                    let n = format!("NET_{auto_net_counter}");
                    auto_net_counter += 1;
                    n
                });
                pin.net_name = net.clone();
            }
        }

        components.push(comp);
    }

    if components.is_empty() {
        return Err("No placed component symbols found in '.kicad_sch'".into());
    }

    let id = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .trim_matches('_')
        .to_string();
    let mut circuit = Circuit::new(
        if id.is_empty() { "kicad_sch_import".to_string() } else { id },
        title,
    );
    circuit.description = format!("Imported from KiCad 8/9 .kicad_sch ({} components)", components.len());
    circuit.components = components;
    circuit.rebuild_nets_from_pins();
    autoroute_board(&mut circuit);
    Ok(circuit)
}

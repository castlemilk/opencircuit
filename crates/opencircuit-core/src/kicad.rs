//! KiCad 6/7/8 `.kicad_pcb` S-Expression Importer.
//! Parses real KiCad board files (Edge.Cuts outline, nets, footprints, pads, segments, vias)
//! directly into an OpenCircuit `Circuit` for 3D WebGPU rendering, DRC, SI analysis, and simulation.

use crate::autorouter::autoroute_board;
use crate::library::{default_footprint_for, make_component, parse_si_value};
use crate::model::*;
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

        let kind = infer_kind_from_ref_and_fp(&refdes, fp_name, &val_str);
        let mut comp = make_component(&refdes, kind, Vec2::new(x - cx, y - cy));
        comp.rotation_deg = rot;
        comp.footprint = infer_footprint(fp_name, kind);
        if !val_str.is_empty() {
            comp.label = val_str.clone();
            if let Ok(parsed) = parse_si_value(&val_str) {
                comp.params.primary_value = parsed;
            }
        }

        // Map KiCad pads onto component pins
        let mut pad_nets: Vec<(String, String)> = Vec::new();
        for pad in fp.children("pad") {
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
            if !net_name.is_empty() {
                pad_nets.push((pnum, net_name));
            }
        }

        for (i, pin) in comp.pins.iter_mut().enumerate() {
            if let Some((_, net)) = pad_nets.get(i) {
                pin.net_name = net.clone();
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
        let layer = if layer_s.starts_with("B.") {
            CopperLayer::Bottom
        } else {
            CopperLayer::Top
        };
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

    // Check for ground copper pour zones
    if root.children("zone").next().is_some() {
        circuit.board.gnd_copper_pour = true;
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
  (footprint "TerminalBlock:TerminalBlock_2P" (layer "F.Cu") (at 114 95)
    (property "Reference" "V1") (property "Value" "5V")
    (pad "1" thru_hole circle (at 0 -2.5) (size 1.8 1.8) (net 1 "VCC"))
    (pad "2" thru_hole circle (at 0 2.5) (size 1.8 1.8) (net 4 "GND"))
  )
  (footprint "Resistor_SMD:R_0805" (layer "F.Cu") (at 138 84)
    (property "Reference" "R1") (property "Value" "220R")
    (pad "1" smd rect (at -1.0 0) (size 1.0 1.2) (net 1 "VCC"))
    (pad "2" smd rect (at 1.0 0) (size 1.0 1.2) (net 2 "ANODE_A"))
  )
  (footprint "Resistor_SMD:R_0805" (layer "F.Cu") (at 138 106)
    (property "Reference" "R2") (property "Value" "330R")
    (pad "1" smd rect (at -1.0 0) (size 1.0 1.2) (net 1 "VCC"))
    (pad "2" smd rect (at 1.0 0) (size 1.0 1.2) (net 3 "ANODE_B"))
  )
  (footprint "LED_THT:LED_D5.0mm" (layer "F.Cu") (at 164 84)
    (property "Reference" "LED1") (property "Value" "2.1V")
    (pad "1" thru_hole circle (at -1.27 0) (size 1.7 1.7) (net 2 "ANODE_A"))
    (pad "2" thru_hole circle (at 1.27 0) (size 1.7 1.7) (net 4 "GND"))
  )
  (footprint "LED_THT:LED_D5.0mm" (layer "F.Cu") (at 164 106)
    (property "Reference" "LED2") (property "Value" "2.0V")
    (pad "1" thru_hole circle (at -1.27 0) (size 1.7 1.7) (net 3 "ANODE_B"))
    (pad "2" thru_hole circle (at 1.27 0) (size 1.7 1.7) (net 4 "GND"))
  )
  (segment (start 114 92.5) (end 126 92.5) (width 0.8) (layer "F.Cu") (net 1))
  (segment (start 126 92.5) (end 134 84) (width 0.8) (layer "F.Cu") (net 1))
  (segment (start 126 92.5) (end 134 106) (width 0.8) (layer "F.Cu") (net 1))
  (segment (start 142 84) (end 161 84) (width 0.6) (layer "F.Cu") (net 2))
  (segment (start 142 106) (end 161 106) (width 0.6) (layer "F.Cu") (net 3))
  (segment (start 166 84) (end 166 106) (width 0.8) (layer "B.Cu") (net 4))
  (segment (start 166 106) (end 114 97.5) (width 0.8) (layer "B.Cu") (net 4))
  (via (at 166 95) (size 0.9) (drill 0.35) (net 4))
  (zone (net 4) (net_name "GND") (layer "B.Cu"))
)"#
}

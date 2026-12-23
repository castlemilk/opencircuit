//! IPC-2581 Rev B Unified Manufacturing Transfer Format Exporter (`.xml` / `.cvg`).
//! Replaces legacy multi-file Gerber/Drill/CPL sets with a single intelligent XML dataset
//! containing PCB Stackup, Netlist, Bill of Materials, Board Outline, Copper Layers, Vias, and Pick-and-Place.

use crate::copper::{copper_items, resolve_pours, ItemKind};
use crate::export::generate_bom;
use crate::model::*;
use crate::footprints::{package_name, placement_angle_deg};
use crate::pads::{board_holes, component_pads, HoleKind};
use crate::stackup::build_default_stackup;
use std::fmt::Write;

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Copper layers of this board, outermost first. Inner layers appear once the board has four or uses one.
fn copper_layers(circuit: &Circuit) -> Vec<(&'static str, CopperLayer)> {
    let inner = |l: CopperLayer| matches!(l, CopperLayer::Inner1 | CopperLayer::Inner2);
    let has_inner = circuit.board.layer_count >= 4
        || circuit.traces.iter().any(|t| inner(t.layer))
        || circuit.board.zones.iter().any(|z| inner(z.layer));
    let mut layers = vec![("L1_TOP_COPPER", CopperLayer::Top)];
    if has_inner {
        layers.push(("L2_INNER1_COPPER", CopperLayer::Inner1));
        layers.push(("L3_INNER2_COPPER", CopperLayer::Inner2));
    }
    layers.push(("L4_BOTTOM_COPPER", CopperLayer::Bottom));
    layers
}

fn write_ring(out: &mut String, tag: &str, ring: &[[f64; 2]]) {
    let _ = write!(out, "            <{tag}>");
    for (i, p) in ring.iter().chain(ring.first()).enumerate() {
        let step = if i == 0 { "PolyBegin" } else { "PolyStepSegment" };
        let _ = write!(out, r#"<{step} x="{:.4}" y="{:.4}"/>"#, p[0], -p[1]);
    }
    let _ = writeln!(out, "</{tag}>");
}

/// Exports the full PCB fabrication, stackup, netlist, and assembly dataset as IPC-2581 Rev B XML.
pub fn export_ipc2581_xml(circuit: &Circuit) -> String {
    let mut out = String::with_capacity(16_384);
    let stackup = build_default_stackup(&circuit.board);
    let bom = generate_bom(circuit);
    let hw = circuit.board.width_mm * 0.5;
    let hh = circuit.board.height_mm * 0.5;

    let _ = writeln!(out, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        out,
        r#"<IPC-2581 revision="B" xmlns="http://webstds.ipc.org/2581">"#
    );
    let _ = writeln!(out, r#"  <Content roleRef="Owner">"#);
    let _ = writeln!(out, r#"    <FunctionMode mode="FABRICATION" level="2"/>"#);
    let _ = writeln!(out, r#"    <StepRef name="{}"/>"#, xml_esc(&circuit.id));
    let layers = copper_layers(circuit);
    for (name, _) in &layers {
        let _ = writeln!(out, r#"    <LayerRef name="{name}"/>"#);
    }
    let holes = board_holes(circuit);
    let mut drill_layers = vec![("DRILL_PLATED", true)];
    if holes.iter().any(|h| !h.plated) {
        drill_layers.push(("DRILL_NONPLATED", false));
    }
    for (name, _) in &drill_layers {
        let _ = writeln!(out, r#"    <LayerRef name="{name}"/>"#);
    }
    let _ = writeln!(out, r#"    <BomRef name="MAIN_BOM"/>"#);
    let _ = writeln!(out, r#"  </Content>"#);

    // Unified BOM with Distributor SKUs
    let _ = writeln!(out, r#"  <Bom name="MAIN_BOM">"#);
    let _ = writeln!(out, r#"    <BomHeader assembly="{}" revision="1.0"/>"#, xml_esc(&circuit.name));
    for line in &bom.lines {
        let _ = writeln!(
            out,
            r#"    <BomItem OEMDesignNumberRef="{}" quantity="{}" category="ELECTRICAL" description="{}" internalPartNumber="{}">"#,
            xml_esc(&line.part_number),
            line.quantity,
            xml_esc(&format!("{} {}", line.kind, line.value)),
            xml_esc(&line.lcsc_part),
        );
        for refdes in &line.designators {
            let _ = writeln!(out, r#"      <RefDes name="{}" populate="true" layerRef="L1_TOP_COPPER"/>"#, xml_esc(refdes));
        }
        let _ = writeln!(out, r#"    </BomItem>"#);
    }
    let _ = writeln!(out, r#"  </Bom>"#);

    // ECAD Section: CadHeader, Stackup, Step (Outline, Nets, Components, Traces, Drills)
    let _ = writeln!(out, r#"  <Ecad name="{}">"#, xml_esc(&circuit.name));
    let _ = writeln!(out, r#"    <CadHeader units="MILLIMETER"/>"#);
    let _ = writeln!(out, r#"    <CadData>"#);

    // Layer definitions
    for (name, layer) in &layers {
        let side = match layer {
            CopperLayer::Top => "TOP",
            CopperLayer::Bottom => "BOTTOM",
            _ => "INTERNAL",
        };
        let _ = writeln!(out, r#"      <Layer name="{name}" layerFunction="SIGNAL" side="{side}" polarity="POSITIVE"/>"#);
    }
    for (name, _) in &drill_layers {
        let _ = writeln!(out, r#"      <Layer name="{name}" layerFunction="DRILL" side="ALL" polarity="POSITIVE"/>"#);
    }

    // Physical Stackup
    let _ = writeln!(
        out,
        r#"      <Stackup name="PRIMARY_STACKUP" overallThickness="{:.3}" tolPlus="0.16" tolMinus="0.16">"#,
        circuit.board.thickness_mm
    );
    for layer in &stackup {
        let _ = writeln!(
            out,
            r#"        <StackupLayer layerOrGroupRef="{}" thickness="{:.4}" material="{}" dielectricConstant="{:.2}"/>"#,
            xml_esc(&layer.name),
            layer.thickness_mm,
            xml_esc(&layer.material),
            layer.epsilon_r,
        );
    }
    let _ = writeln!(out, r#"      </Stackup>"#);

    // PCB Step
    let _ = writeln!(out, r#"      <Step name="{}">"#, xml_esc(&circuit.id));
    let _ = writeln!(out, r#"        <Datum x="0.000" y="0.000"/>"#);
    let _ = writeln!(out, r#"        <Profile>"#);
    let _ = writeln!(out, r#"          <Polygon>"#);
    let _ = writeln!(out, r#"            <PolyBegin x="{:.3}" y="{:.3}"/>"#, -hw, -hh);
    let _ = writeln!(out, r#"            <PolyStepSegment x="{:.3}" y="{:.3}"/>"#, hw, -hh);
    let _ = writeln!(out, r#"            <PolyStepSegment x="{:.3}" y="{:.3}"/>"#, hw, hh);
    let _ = writeln!(out, r#"            <PolyStepSegment x="{:.3}" y="{:.3}"/>"#, -hw, hh);
    let _ = writeln!(out, r#"            <PolyStepSegment x="{:.3}" y="{:.3}"/>"#, -hw, -hh);
    let _ = writeln!(out, r#"          </Polygon>"#);
    let _ = writeln!(out, r#"        </Profile>"#);

    // Logical Netlist
    for net in &circuit.nets {
        let _ = writeln!(out, r#"        <LogicalNet name="{}">"#, xml_esc(&net.name));
        for ep in &net.connections {
            if let Some((comp_ref, pin_ref)) = ep.split_once('.') {
                let _ = writeln!(
                    out,
                    r#"          <PinRef componentRef="{}" pin="{}"/>"#,
                    xml_esc(comp_ref),
                    xml_esc(pin_ref)
                );
            }
        }
        let _ = writeln!(out, r#"        </LogicalNet>"#);
    }

    // Placed Components (Pick & Place)
    for comp in &circuit.components {
        let _ = writeln!(
            out,
            r#"        <Component refDes="{}" packageRef="{}" part="{}" layerRef="L1_TOP_COPPER" mountType="{}">"#,
            xml_esc(&comp.id),
            xml_esc(&package_name(comp)),
            xml_esc(&comp.part_number),
            if component_pads(comp).iter().any(|p| p.drill_mm.is_some()) { "THMT" } else { "SMT" },
        );
        let _ = writeln!(
            out,
            r#"          <Xform rotation="{:.1}"/>"#,
            placement_angle_deg(comp)
        );
        let _ = writeln!(
            out,
            r#"          <Location x="{:.3}" y="{:.3}"/>"#,
            comp.position_mm.x, -comp.position_mm.y
        );
        let _ = writeln!(out, r#"        </Component>"#);
    }

    // Copper Layer Features: the same resolved copper as the Gerber files, layer by layer.
    let copper = resolve_pours(circuit);
    let items = copper_items(circuit);
    for (layer_ref, layer) in &layers {
        let _ = writeln!(out, r#"        <LayerFeature layerRef="{layer_ref}">"#);
        for pour in copper.on_layer(*layer) {
            for poly in &pour.polygons {
                let _ = writeln!(out, r#"          <Set net="{}"><Features><Location x="0.0" y="0.0"/><Contour>"#, xml_esc(&pour.net));
                write_ring(&mut out, "Polygon", &poly.outer);
                for hole in &poly.holes {
                    write_ring(&mut out, "Cutout", hole);
                }
                let _ = writeln!(out, r#"          </Contour></Features></Set>"#);
            }
        }
        for tr in &circuit.traces {
            if tr.layer != *layer || tr.points_mm.len() < 2 {
                continue;
            }
            let _ = writeln!(out, r#"          <Set net="{}">"#, xml_esc(&tr.net_name));
            let _ = writeln!(out, r#"            <Features>"#);
            for seg in tr.points_mm.windows(2) {
                let _ = writeln!(
                    out,
                    r#"              <Line startX="{:.3}" startY="{:.3}" endX="{:.3}" endY="{:.3}" lineWidth="{:.3}"/>"#,
                    seg[0].x, -seg[0].y, seg[1].x, -seg[1].y, tr.width_mm
                );
            }
            let _ = writeln!(out, r#"            </Features>"#);
            let _ = writeln!(out, r#"          </Set>"#);
        }
        for pad in items.iter().filter(|i| i.kind != ItemKind::Trace && i.layers.contains(layer)) {
            // The first side of the core gives a pad its width and its angle.
            let side = |i: usize| pad.points[i].dist(pad.points[i - 1]) + pad.radius * 2.0;
            let (turn, shape) = match pad.points.len() {
                1 => (0.0, format!(r#"<Circle diameter="{:.3}"/>"#, pad.radius * 2.0)),
                n => {
                    let (a, b) = (pad.points[0], pad.points[1]);
                    let turn = (a.y - b.y).atan2(b.x - a.x).to_degrees().rem_euclid(360.0);
                    let shape = if n == 2 {
                        format!(r#"<Oval width="{:.4}" height="{:.4}"/>"#, side(1), pad.radius * 2.0)
                    } else {
                        format!(
                            r#"<RectRound width="{:.4}" height="{:.4}" radius="{:.4}" upperRight="true" upperLeft="true" lowerRight="true" lowerLeft="true"/>"#,
                            side(1),
                            side(2),
                            pad.radius
                        )
                    };
                    (turn, shape)
                }
            };
            let xform = if turn == 0.0 { String::new() } else { format!(r#"<Xform rotation="{turn:.3}"/>"#) };
            let _ = writeln!(
                out,
                r#"          <Set net="{}"><Features>{xform}<Location x="{:.4}" y="{:.4}"/>{shape}</Features></Set>"#,
                xml_esc(&pad.net),
                pad.at.x,
                -pad.at.y,
            );
        }
        let _ = writeln!(out, r#"        </LayerFeature>"#);
    }

    // Drill Holes: the same holes as the Excellon files, plated and unplated on layers of their own.
    for (name, plated) in &drill_layers {
        let _ = writeln!(out, r#"        <LayerFeature layerRef="{name}">"#);
        for h in holes.iter().filter(|h| h.plated == *plated) {
            let kind = match h.kind {
                HoleKind::Via => "VIA",
                HoleKind::Lead | HoleKind::ConnectorPin => "PIN",
                HoleKind::Mounting => "MOUNTING",
            };
            let status = match (h.kind, h.plated) {
                (HoleKind::Via, _) => "VIA",
                (_, true) => "PLATED",
                (_, false) => "NONPLATED",
            };
            let _ = writeln!(
                out,
                r#"          <Set net="{}"><Hole name="{kind}" diameter="{:.3}" platingStatus="{status}" x="{:.3}" y="{:.3}"/></Set>"#,
                xml_esc(&h.net),
                h.drill_mm,
                h.position_mm.x,
                -h.position_mm.y,
            );
        }
        let _ = writeln!(out, r#"        </LayerFeature>"#);
    }

    let _ = writeln!(out, r#"      </Step>"#);
    let _ = writeln!(out, r#"    </CadData>"#);
    let _ = writeln!(out, r#"  </Ecad>"#);
    let _ = writeln!(out, r#"</IPC-2581>"#);
    out
}

//! IPC-2581 Rev B Unified Manufacturing Transfer Format Exporter (`.xml` / `.cvg`).
//! Replaces legacy multi-file Gerber/Drill/CPL sets with a single intelligent XML dataset
//! containing PCB Stackup, Netlist, Bill of Materials, Board Outline, Copper Layers, Vias, and Pick-and-Place.

use crate::export::generate_bom;
use crate::model::*;
use crate::stackup::build_default_stackup;
use std::fmt::Write;

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
    let _ = writeln!(out, r#"    <LayerRef name="L1_TOP_COPPER"/>"#);
    let _ = writeln!(out, r#"    <LayerRef name="L4_BOTTOM_COPPER"/>"#);
    let _ = writeln!(out, r#"    <LayerRef name="DRILL_PLATED"/>"#);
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
    let _ = writeln!(out, r#"      <Layer name="L1_TOP_COPPER" layerFunction="SIGNAL" side="TOP" polarity="POSITIVE"/>"#);
    let _ = writeln!(out, r#"      <Layer name="L4_BOTTOM_COPPER" layerFunction="SIGNAL" side="BOTTOM" polarity="POSITIVE"/>"#);
    let _ = writeln!(out, r#"      <Layer name="DRILL_PLATED" layerFunction="DRILL" side="ALL" polarity="POSITIVE"/>"#);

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
            r#"        <Component refDes="{}" packageRef="{:?}" part="{}" layerRef="L1_TOP_COPPER" mountType="SMT">"#,
            xml_esc(&comp.id),
            comp.footprint,
            xml_esc(&comp.part_number),
        );
        let _ = writeln!(
            out,
            r#"          <Xform rotation="{:.1}"/>"#,
            comp.rotation_deg.rem_euclid(360.0)
        );
        let _ = writeln!(
            out,
            r#"          <Location x="{:.3}" y="{:.3}"/>"#,
            comp.position_mm.x, -comp.position_mm.y
        );
        let _ = writeln!(out, r#"        </Component>"#);
    }

    // Copper Layer Features
    for (layer_ref, is_bot) in [("L1_TOP_COPPER", false), ("L4_BOTTOM_COPPER", true)] {
        let _ = writeln!(out, r#"        <LayerFeature layerRef="{}">"#, layer_ref);
        for tr in &circuit.traces {
            if (tr.layer == CopperLayer::Bottom) != is_bot || tr.points_mm.len() < 2 {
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
        let _ = writeln!(out, r#"        </LayerFeature>"#);
    }

    // Drill Holes (Vias)
    let _ = writeln!(out, r#"        <LayerFeature layerRef="DRILL_PLATED">"#);
    for via in &circuit.vias {
        let _ = writeln!(
            out,
            r#"          <Set net="{}"><Hole name="VIA" diameter="{:.3}" platingStatus="PLATED" x="{:.3}" y="{:.3}"/></Set>"#,
            xml_esc(&via.net_name),
            via.drill_diameter_mm,
            via.position_mm.x,
            -via.position_mm.y,
        );
    }
    let _ = writeln!(out, r#"        </LayerFeature>"#);

    let _ = writeln!(out, r#"      </Step>"#);
    let _ = writeln!(out, r#"    </CadData>"#);
    let _ = writeln!(out, r#"  </Ecad>"#);
    let _ = writeln!(out, r#"</IPC-2581>"#);
    out
}

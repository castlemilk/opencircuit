//! ISO-10303-21 STEP AP214 Mechanical CAD Exporter (`.step` / `.stp`).
//! Generates valid solid BREP assembly geometry (`MANIFOLD_SOLID_BREP` / `CLOSED_SHELL` /
//! `ADVANCED_FACE` / `CARTESIAN_POINT`) for the PCB substrate and every mounted 3D component
//! in millimeters — ready for SolidWorks, Fusion 360, Onshape, and FreeCAD enclosure fit checks.

use crate::layout::component_courtyard_half;
use crate::model::*;
use std::fmt::Write;

struct StepBuilder {
    next_id: usize,
    body: String,
    solids: Vec<usize>,
}

impl StepBuilder {
    fn new(est_solids: usize) -> Self {
        Self {
            next_id: 100,
            body: String::with_capacity((est_solids * 6_400).max(16_384)),
            solids: Vec::with_capacity(est_solids),
        }
    }

    #[inline]
    fn emit_fmt(&mut self, args: std::fmt::Arguments<'_>) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let _ = writeln!(self.body, "#{id} = {args};");
        id
    }

    /// Emits a valid right-handed manifold BREP box solid rotated by `rot_deg` around Y (Z-up MCAD).
    #[allow(clippy::too_many_arguments)]
    fn add_solid_box(
        &mut self,
        name: &str,
        cx: f64,
        cy: f64,
        cz: f64,
        hx: f64,
        hy: f64,
        hz: f64,
        rot_deg: f64,
    ) {
        let (s, c) = (-rot_deg.to_radians()).sin_cos();
        // MCAD Z-up coordinates: board X -> X, board -Y -> Y, vertical height -> Z
        let local = [
            (-hx, -hy, -hz), (hx, -hy, -hz), (hx, hy, -hz), (-hx, hy, -hz),
            (-hx, -hy,  hz), (hx, -hy,  hz), (hx, hy,  hz), (-hx, hy,  hz),
        ];
        let mut pts = [0usize; 8];
        let mut verts = [0usize; 8];
        let mut coords = [(0.0f64, 0.0f64, 0.0f64); 8];

        for (i, (lx, ly, lz)) in local.iter().enumerate() {
            let wx = cx + lx * c - ly * s;
            let wy = cy + lx * s + ly * c;
            let wz = cz + lz;
            coords[i] = (wx, wy, wz);
            pts[i] = self.emit_fmt(format_args!(
                "CARTESIAN_POINT('',({wx:.4},{wy:.4},{wz:.4}))"
            ));
            verts[i] = self.emit_fmt(format_args!("VERTEX_POINT('',#{})", pts[i]));
        }

        // 6 oriented faces (outward normals)
        let face_specs: [([usize; 4], [f64; 3]); 6] = [
            ([0, 3, 2, 1], [0.0, 0.0, -1.0]), // bottom
            ([4, 5, 6, 7], [0.0, 0.0, 1.0]),  // top
            ([0, 1, 5, 4], [0.0, -1.0, 0.0]), // front
            ([2, 3, 7, 6], [0.0, 1.0, 0.0]),  // back
            ([1, 2, 6, 5], [1.0, 0.0, 0.0]),  // right
            ([3, 0, 4, 7], [-1.0, 0.0, 0.0]), // left
        ];

        let mut face_ids = [0usize; 6];
        for (fi, (idxs, n_local)) in face_specs.into_iter().enumerate() {
            let nx = n_local[0] * c - n_local[1] * s;
            let ny = n_local[0] * s + n_local[1] * c;
            let nz = n_local[2];

            let mut oe_ids = [0usize; 4];
            for e in 0..4 {
                let a = idxs[e];
                let b = idxs[(e + 1) % 4];
                let dx = coords[b].0 - coords[a].0;
                let dy = coords[b].1 - coords[a].1;
                let dz = coords[b].2 - coords[a].2;
                let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                let inv_len = 1.0 / len;
                let dir_id = self.emit_fmt(format_args!(
                    "DIRECTION('',({:.6},{:.6},{:.6}))",
                    dx * inv_len,
                    dy * inv_len,
                    dz * inv_len
                ));
                let vec_id = self.emit_fmt(format_args!("VECTOR('',#{dir_id},{len:.4})"));
                let line_id = self.emit_fmt(format_args!("LINE('',#{},#{vec_id})", pts[a]));
                let ec_id = self.emit_fmt(format_args!(
                    "EDGE_CURVE('',#{},#{},#{line_id},.T.)",
                    verts[a], verts[b]
                ));
                oe_ids[e] = self.emit_fmt(format_args!("ORIENTED_EDGE('',*,*,#{ec_id},.T.)"));
            }
            let loop_id = self.emit_fmt(format_args!(
                "EDGE_LOOP('',(#{},#{},#{},#{}))",
                oe_ids[0], oe_ids[1], oe_ids[2], oe_ids[3]
            ));
            let bound_id = self.emit_fmt(format_args!("FACE_OUTER_BOUND('',#{loop_id},.T.)"));
            let n_dir = self.emit_fmt(format_args!("DIRECTION('',({nx:.6},{ny:.6},{nz:.6}))"));
            let ref_x = if nz.abs() > 0.9 { (1.0, 0.0, 0.0) } else { (0.0, 0.0, 1.0) };
            let r_dir = self.emit_fmt(format_args!(
                "DIRECTION('',({:.4},{:.4},{:.4}))",
                ref_x.0, ref_x.1, ref_x.2
            ));
            let axis = self.emit_fmt(format_args!(
                "AXIS2_PLACEMENT_3D('',#{},#{n_dir},#{r_dir})",
                pts[idxs[0]]
            ));
            let plane = self.emit_fmt(format_args!("PLANE('',#{axis})"));
            face_ids[fi] = self.emit_fmt(format_args!(
                "ADVANCED_FACE('',(#{bound_id}),#{plane},.T.)"
            ));
        }

        let shell = self.emit_fmt(format_args!(
            "CLOSED_SHELL('{name}',(#{},#{},#{},#{},#{},#{}))",
            face_ids[0], face_ids[1], face_ids[2], face_ids[3], face_ids[4], face_ids[5]
        ));
        let solid = self.emit_fmt(format_args!("MANIFOLD_SOLID_BREP('{name}',#{shell})"));
        self.solids.push(solid);
    }
}

fn connector_envelope_mm(conn: &ConnectorSpec) -> (f64, f64, f64) {
    let n_pins = conn.pins.len().max(2) as f64;
    let body_len = (n_pins * conn.family.pitch_mm() + 2.6).clamp(5.0, 32.0);
    let body_w = match conn.family {
        ConnectorFamily::Xt60 => 8.0,
        ConnectorFamily::UsbC => 7.4,
        ConnectorFamily::TerminalBlock => 7.6,
        _ => 5.6,
    };
    let body_h = match conn.family {
        ConnectorFamily::UsbC => 3.2,
        ConnectorFamily::PinHeader => 2.6,
        _ => 5.8,
    };
    (body_w, body_len, body_h)
}

fn append_board_solids(
    sb: &mut StepBuilder,
    prefix: &str,
    circuit: &Circuit,
    ox: f64,
    oy: f64,
    oz: f64,
    board_rot_deg: f64,
) {
    let bt = circuit.board.thickness_mm;
    let (bs, bc) = (-board_rot_deg.to_radians()).sin_cos();
    let xform_xy = |lx: f64, ly: f64| -> (f64, f64) { (ox + lx * bc - ly * bs, oy + lx * bs + ly * bc) };
    let pfx = if prefix.is_empty() {
        String::new()
    } else {
        format!("{}_", prefix.replace('\'', ""))
    };

    // 1. PCB Board Substrate solid (Z from oz - bt/2 to oz + bt/2)
    sb.add_solid_box(
        &format!("{pfx}PCB_SUBSTRATE"),
        ox,
        oy,
        oz,
        circuit.board.width_mm * 0.5,
        circuit.board.height_mm * 0.5,
        bt * 0.5,
        board_rot_deg,
    );

    // 2. Mounted 3D Electronic Component Envelopes seated atop oz + bt/2 (skip DNP)
    for comp in &circuit.components {
        if comp
            .metadata
            .get("dnp")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            continue;
        }
        let (hx, hy) = component_courtyard_half(comp);
        let h_mm = match comp.footprint {
            PackageFootprint::To220 => 14.5,
            PackageFootprint::ElectrolyticRadial => 11.0,
            PackageFootprint::Led5mm => 9.0,
            PackageFootprint::Terminal2P => 8.5,
            PackageFootprint::InductorShielded => 6.0,
            PackageFootprint::AxialTht => 4.2,
            PackageFootprint::Soic8 | PackageFootprint::Dip8 | PackageFootprint::Qfp32 => 3.2,
            _ => 1.8,
        };
        let (wx, wy) = xform_xy(comp.position_mm.x, -comp.position_mm.y);
        let safe_name = format!("{pfx}{}_{:?}", comp.id, comp.footprint).replace('\'', "");
        sb.add_solid_box(
            &safe_name,
            wx,
            wy,
            oz + bt * 0.5 + h_mm * 0.5,
            (hx * 0.78).max(0.9),
            (hy * 0.78).max(0.9),
            h_mm * 0.5,
            board_rot_deg + comp.rotation_deg,
        );
    }

    // 3. Off-board / Board-to-Board Shrouded Connectors (`connectors[]`)
    for conn in &circuit.connectors {
        let (bw, bl, bh) = connector_envelope_mm(conn);
        let (wx, wy) = xform_xy(conn.position_mm.x, -conn.position_mm.y);
        let cz = match conn.side {
            ConnectorSide::Bottom => oz - bt * 0.5 - bh * 0.5,
            ConnectorSide::Top | ConnectorSide::Edge => oz + bt * 0.5 + bh * 0.5,
        };
        let safe_name = format!("{pfx}CONN_{}_{:?}", conn.id, conn.family).replace('\'', "");
        sb.add_solid_box(
            &safe_name,
            wx,
            wy,
            cz,
            bw * 0.5,
            bl * 0.5,
            bh * 0.5,
            board_rot_deg + conn.rotation_deg,
        );
    }

    // 4. Stacked Mezzanine M3 Brass Standoffs when board sits elevated > 3mm above Z=0
    if oz > 3.0 {
        let sx = (circuit.board.width_mm * 0.5 - 4.5).max(8.0);
        let sy = (circuit.board.height_mm * 0.5 - 4.5).max(8.0);
        let h = (oz - bt * 0.5).max(1.0);
        for (idx, (lx, ly)) in [(-sx, -sy), (sx, -sy), (sx, sy), (-sx, sy)]
            .into_iter()
            .enumerate()
        {
            let (wx, wy) = xform_xy(lx, ly);
            sb.add_solid_box(
                &format!("{pfx}M3_STANDOFF_{}", idx + 1),
                wx,
                wy,
                h * 0.5,
                2.5,
                2.5,
                h * 0.5,
                board_rot_deg,
            );
        }
    }
}

fn finalize_step_document(file_stem: &str, title: &str, description: &str, sb: &StepBuilder) -> String {
    let safe_title = title.replace('\'', "");
    let safe_desc = description.replace('\'', "");
    let solids_list = sb
        .solids
        .iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(",");

    format!(
        "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('{safe_desc}'),'2;1');
FILE_NAME('{}.step','2026-12-23T00:00:00',('OpenCircuit'),('OpenCircuit EDA'),'OpenCircuit STEP AP214','OpenCircuit','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));
ENDSEC;
DATA;
#1 = APPLICATION_CONTEXT('automotive design');
#2 = APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#1);
#3 = PRODUCT_CONTEXT('',#1,'mechanical');
#4 = PRODUCT('{safe_title}','{safe_title}','{safe_desc}',(#3));
#5 = PRODUCT_DEFINITION_FORMATION('','',#4);
#6 = PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design');
#7 = PRODUCT_DEFINITION('design','',#5,#6);
#8 = PRODUCT_DEFINITION_SHAPE('','',#7);
#10 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#11 = ( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) );
#12 = ( NAMED_UNIT(*) SOLID_ANGLE_UNIT() SI_UNIT($,.STERADIAN.) );
#13 = UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-04),#10,'distance_accuracy_value','confusion accuracy');
#14 = ( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#13)) GLOBAL_UNIT_ASSIGNED_CONTEXT((#10,#11,#12)) REPRESENTATION_CONTEXT('Context3D','3D Context with UNIT and UNCERTAINTY') );
#15 = CARTESIAN_POINT('',(0.,0.,0.));
#16 = DIRECTION('',(0.,0.,1.));
#17 = DIRECTION('',(1.,0.,0.));
#18 = AXIS2_PLACEMENT_3D('',#15,#16,#17);
{body}#20 = ADVANCED_BREP_SHAPE_REPRESENTATION('{safe_title}',(#18,{solids_list}),#14);
#21 = SHAPE_DEFINITION_REPRESENTATION(#8,#20);
ENDSEC;
END-ISO-10303-21;
",
        file_stem.replace(' ', "_"),
        body = sb.body,
    )
}

/// Exports the assembled PCB, mounted 3D components, and connectors as an ISO-10303-21 STEP AP214 `.step` file.
pub fn export_board_step_ap214(circuit: &Circuit) -> String {
    let mut sb = StepBuilder::new(circuit.components.len() + circuit.connectors.len() + 1);
    append_board_solids(&mut sb, "", circuit, 0.0, 0.0, 0.0, 0.0);
    finalize_step_document(
        &circuit.id,
        &circuit.name,
        "OpenCircuit 3D PCB Mechanical Assembly",
        &sb,
    )
}

/// Exports a full multi-board `SystemManifest` (`opencircuit_system: v1` — Pillar 10) as a single combined
/// ISO-10303-21 STEP AP214 mechanical assembly containing all PCBs at `position_3d_mm` / `rotation_deg`,
/// all populated 3D components, shrouded connectors, and stacked mezzanine M3 brass standoffs.
pub fn export_system_step_ap214(manifest: &crate::system::SystemManifest) -> Result<String, String> {
    let boards = crate::system::compile_system_boards(manifest)?;
    Ok(export_compiled_system_step_ap214(manifest, &boards))
}

/// Zero-recompile variant of `export_system_step_ap214` operating on pre-compiled system boards.
pub fn export_compiled_system_step_ap214(
    manifest: &crate::system::SystemManifest,
    boards: &[(crate::system::SystemBoardNode, Circuit)],
) -> String {
    let est_solids: usize = boards
        .iter()
        .map(|(n, c)| {
            c.components.len() + c.connectors.len() + 1 + if n.position_3d_mm[2] > 3.0 { 4 } else { 0 }
        })
        .sum();
    let mut sb = StepBuilder::new(est_solids.max(4));
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;

    for (node, circuit) in boards {
        let ox = node.position_3d_mm[0];
        let oy = -node.position_3d_mm[1];
        let oz = node.position_3d_mm[2];
        let rot_z = node.rotation_deg[2];
        append_board_solids(&mut sb, &node.id, circuit, ox, oy, oz, rot_z);
        min_x = min_x.min(ox - circuit.board.width_mm * 0.5);
        max_x = max_x.max(ox + circuit.board.width_mm * 0.5);
        min_y = min_y.min(oy - circuit.board.height_mm * 0.5);
        max_y = max_y.max(oy + circuit.board.height_mm * 0.5);
        min_z = min_z.min(oz - circuit.board.thickness_mm * 0.5);
        max_z = max_z.max(oz + circuit.board.thickness_mm * 0.5 + 14.5);
    }

    let span_x = (max_x - min_x).max(0.0);
    let span_y = (max_y - min_y).max(0.0);
    let span_z = (max_z - min_z).max(0.0);
    let enc_tag = manifest
        .enclosure
        .as_ref()
        .map(|e| {
            format!(
                ", Enclosure {:.0}x{:.0}x{:.0}mm",
                e.inner_width_mm, e.inner_depth_mm, e.inner_height_mm
            )
        })
        .unwrap_or_default();
    let desc = format!(
        "OpenCircuit Multi-Board 3D System Assembly ({} PCBs, {} solids, {:.1}x{:.1}x{:.1}mm{})",
        boards.len(),
        sb.solids.len(),
        span_x,
        span_y,
        span_z,
        enc_tag
    );
    finalize_step_document(&manifest.id, &manifest.name, &desc, &sb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_step_ap214_exports_multi_board_solids_connectors_and_standoffs() {
        let m = crate::system::parse_system_manifest(
            crate::system::sample_stacked_mezzanine_system_yaml(),
        )
        .unwrap();
        let step = export_system_step_ap214(&m).unwrap();
        assert!(step.starts_with("ISO-10303-21;"));
        assert!(step.trim_end().ends_with("END-ISO-10303-21;"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('carrier_main_PCB_SUBSTRATE'"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('remote_sensor_PCB_SUBSTRATE'"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('carrier_main_CONN_J_REMOTE_JstXh'"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('remote_sensor_CONN_J1_SENS_JstXh'"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('remote_sensor_M3_STANDOFF_1'"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('remote_sensor_M3_STANDOFF_4'"));
        assert!(step.contains("2 PCBs,"));
    }
}

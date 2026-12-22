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

/// Exports the assembled PCB and all mounted 3D components as an ISO-10303-21 STEP AP214 `.step` file.
pub fn export_board_step_ap214(circuit: &Circuit) -> String {
    let mut sb = StepBuilder::new(circuit.components.len() + 1);
    let bt = circuit.board.thickness_mm;

    // 1. PCB Board Substrate solid (Z from -bt/2 to +bt/2)
    sb.add_solid_box(
        "PCB_SUBSTRATE",
        0.0,
        0.0,
        0.0,
        circuit.board.width_mm * 0.5,
        circuit.board.height_mm * 0.5,
        bt * 0.5,
        0.0,
    );

    // 2. Mounted 3D Electronic Component Envelopes seated atop +bt/2
    for comp in &circuit.components {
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
        let safe_name = format!("{}_{:?}", comp.id, comp.footprint).replace('\'', "");
        sb.add_solid_box(
            &safe_name,
            comp.position_mm.x,
            -comp.position_mm.y,
            bt * 0.5 + h_mm * 0.5,
            (hx * 0.78).max(0.9),
            (hy * 0.78).max(0.9),
            h_mm * 0.5,
            comp.rotation_deg,
        );
    }

    let safe_title = circuit.name.replace('\'', "");
    let solids_list = sb
        .solids
        .iter()
        .map(|id| format!("#{id}"))
        .collect::<Vec<_>>()
        .join(",");

    format!(
        "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('OpenCircuit 3D PCB Mechanical Assembly'),'2;1');
FILE_NAME('{}.step','2026-12-17T00:00:00',('OpenCircuit'),('OpenCircuit EDA'),'OpenCircuit STEP AP214','OpenCircuit','');
FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));
ENDSEC;
DATA;
#1 = APPLICATION_CONTEXT('automotive design');
#2 = APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#1);
#3 = PRODUCT_CONTEXT('',#1,'mechanical');
#4 = PRODUCT('{safe_title}','{safe_title}','OpenCircuit PCB Assembly',(#3));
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
        circuit.id.replace(' ', "_"),
        body = sb.body,
    )
}

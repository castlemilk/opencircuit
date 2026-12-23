use crate::model::*;
use opencircuit_proto as pb;

impl From<Vec2> for pb::Vec2 {
    fn from(v: Vec2) -> Self {
        Self { x: v.x, y: v.y }
    }
}
impl From<pb::Vec2> for Vec2 {
    fn from(v: pb::Vec2) -> Self {
        Self { x: v.x, y: v.y }
    }
}

impl From<Vec3> for pb::Vec3 {
    fn from(v: Vec3) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
        }
    }
}
impl From<pb::Vec3> for Vec3 {
    fn from(v: pb::Vec3) -> Self {
        Self {
            x: v.x,
            y: v.y,
            z: v.z,
        }
    }
}

impl From<ColorRgba> for pb::ColorRgba {
    fn from(c: ColorRgba) -> Self {
        Self {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
    }
}
impl From<pb::ColorRgba> for ColorRgba {
    fn from(c: pb::ColorRgba) -> Self {
        Self {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
    }
}

impl From<ComponentKind> for pb::ComponentKind {
    fn from(k: ComponentKind) -> Self {
        match k {
            ComponentKind::Resistor => Self::Resistor,
            ComponentKind::Capacitor => Self::Capacitor,
            ComponentKind::Inductor => Self::Inductor,
            ComponentKind::VoltageSource => Self::VoltageSource,
            ComponentKind::CurrentSource => Self::CurrentSource,
            ComponentKind::Diode => Self::Diode,
            ComponentKind::Led => Self::Led,
            ComponentKind::MosfetN => Self::MosfetN,
            ComponentKind::MosfetP => Self::MosfetP,
            ComponentKind::BjtNpn => Self::BjtNpn,
            ComponentKind::OpAmp => Self::OpAmp,
            ComponentKind::Switch => Self::Switch,
            ComponentKind::LogicAnd => Self::LogicAnd,
            ComponentKind::LogicOr => Self::LogicOr,
            ComponentKind::LogicNot => Self::LogicNot,
            ComponentKind::LogicNand => Self::LogicNand,
            ComponentKind::LogicXor => Self::LogicXor,
            ComponentKind::Clock => Self::Clock,
            ComponentKind::Ground => Self::Ground,
            ComponentKind::Probe => Self::Probe,
        }
    }
}

impl From<pb::ComponentKind> for ComponentKind {
    fn from(k: pb::ComponentKind) -> Self {
        match k {
            pb::ComponentKind::Resistor | pb::ComponentKind::Unspecified => Self::Resistor,
            pb::ComponentKind::Capacitor => Self::Capacitor,
            pb::ComponentKind::Inductor => Self::Inductor,
            pb::ComponentKind::VoltageSource => Self::VoltageSource,
            pb::ComponentKind::CurrentSource => Self::CurrentSource,
            pb::ComponentKind::Diode => Self::Diode,
            pb::ComponentKind::Led => Self::Led,
            pb::ComponentKind::MosfetN => Self::MosfetN,
            pb::ComponentKind::MosfetP => Self::MosfetP,
            pb::ComponentKind::BjtNpn => Self::BjtNpn,
            pb::ComponentKind::OpAmp => Self::OpAmp,
            pb::ComponentKind::Switch => Self::Switch,
            pb::ComponentKind::LogicAnd => Self::LogicAnd,
            pb::ComponentKind::LogicOr => Self::LogicOr,
            pb::ComponentKind::LogicNot => Self::LogicNot,
            pb::ComponentKind::LogicNand => Self::LogicNand,
            pb::ComponentKind::LogicXor => Self::LogicXor,
            pb::ComponentKind::Clock => Self::Clock,
            pb::ComponentKind::Ground => Self::Ground,
            pb::ComponentKind::Probe => Self::Probe,
        }
    }
}

impl From<PackageFootprint> for pb::PackageFootprint {
    fn from(f: PackageFootprint) -> Self {
        match f {
            PackageFootprint::Smd0603 => Self::Smd0603,
            PackageFootprint::Smd0805 => Self::Smd0805,
            PackageFootprint::Smd1206 => Self::Smd1206,
            PackageFootprint::AxialTht => Self::AxialTht,
            PackageFootprint::ElectrolyticRadial => Self::ElectrolyticRadial,
            PackageFootprint::Led5mm => Self::Led5mm,
            PackageFootprint::LedSmd => Self::LedSmd,
            PackageFootprint::Sot23 => Self::Sot23,
            PackageFootprint::To220 => Self::To220,
            PackageFootprint::Soic8 => Self::Soic8,
            PackageFootprint::Dip8 => Self::Dip8,
            PackageFootprint::Qfp32 => Self::Qfp32,
            PackageFootprint::Terminal2P => Self::Terminal2p,
            PackageFootprint::InductorShielded => Self::InductorShielded,
        }
    }
}

impl From<pb::PackageFootprint> for PackageFootprint {
    fn from(f: pb::PackageFootprint) -> Self {
        match f {
            pb::PackageFootprint::Smd0603 => Self::Smd0603,
            pb::PackageFootprint::Smd0805 => Self::Smd0805,
            pb::PackageFootprint::Smd1206 | pb::PackageFootprint::Unspecified => Self::Smd1206,
            pb::PackageFootprint::AxialTht => Self::AxialTht,
            pb::PackageFootprint::ElectrolyticRadial => Self::ElectrolyticRadial,
            pb::PackageFootprint::Led5mm => Self::Led5mm,
            pb::PackageFootprint::LedSmd => Self::LedSmd,
            pb::PackageFootprint::Sot23 => Self::Sot23,
            pb::PackageFootprint::To220 => Self::To220,
            pb::PackageFootprint::Soic8 => Self::Soic8,
            pb::PackageFootprint::Dip8 => Self::Dip8,
            pb::PackageFootprint::Qfp32 => Self::Qfp32,
            pb::PackageFootprint::Terminal2p => Self::Terminal2P,
            pb::PackageFootprint::InductorShielded => Self::InductorShielded,
        }
    }
}

impl From<WaveformKind> for pb::WaveformKind {
    fn from(w: WaveformKind) -> Self {
        match w {
            WaveformKind::Dc => Self::Dc,
            WaveformKind::Sine => Self::Sine,
            WaveformKind::Square => Self::Square,
            WaveformKind::Pwm => Self::Pwm,
            WaveformKind::Pulse => Self::Pulse,
            WaveformKind::Triangle => Self::Triangle,
        }
    }
}

impl From<pb::WaveformKind> for WaveformKind {
    fn from(w: pb::WaveformKind) -> Self {
        match w {
            pb::WaveformKind::Dc | pb::WaveformKind::Unspecified => Self::Dc,
            pb::WaveformKind::Sine => Self::Sine,
            pb::WaveformKind::Square => Self::Square,
            pb::WaveformKind::Pwm => Self::Pwm,
            pb::WaveformKind::Pulse => Self::Pulse,
            pb::WaveformKind::Triangle => Self::Triangle,
        }
    }
}

impl From<SolderMaskColor> for pb::SolderMaskColor {
    fn from(s: SolderMaskColor) -> Self {
        match s {
            SolderMaskColor::MatteObsidian => Self::MatteObsidian,
            SolderMaskColor::Emerald => Self::Emerald,
            SolderMaskColor::Cobalt => Self::Cobalt,
            SolderMaskColor::Crimson => Self::Crimson,
            SolderMaskColor::ArcticWhite => Self::ArcticWhite,
            SolderMaskColor::AmberPolyimide => Self::AmberPolyimide,
        }
    }
}

impl From<pb::SolderMaskColor> for SolderMaskColor {
    fn from(s: pb::SolderMaskColor) -> Self {
        match s {
            pb::SolderMaskColor::MatteObsidian | pb::SolderMaskColor::Unspecified => {
                Self::MatteObsidian
            }
            pb::SolderMaskColor::Emerald => Self::Emerald,
            pb::SolderMaskColor::Cobalt => Self::Cobalt,
            pb::SolderMaskColor::Crimson => Self::Crimson,
            pb::SolderMaskColor::ArcticWhite => Self::ArcticWhite,
            pb::SolderMaskColor::AmberPolyimide => Self::AmberPolyimide,
        }
    }
}

impl From<CopperLayer> for pb::CopperLayer {
    fn from(l: CopperLayer) -> Self {
        match l {
            CopperLayer::Top => Self::Top,
            CopperLayer::Inner1 => Self::Inner1,
            CopperLayer::Inner2 => Self::Inner2,
            CopperLayer::Bottom => Self::Bottom,
        }
    }
}

impl From<pb::CopperLayer> for CopperLayer {
    fn from(l: pb::CopperLayer) -> Self {
        match l {
            pb::CopperLayer::Top | pb::CopperLayer::Unspecified => Self::Top,
            pb::CopperLayer::Inner1 => Self::Inner1,
            pb::CopperLayer::Inner2 => Self::Inner2,
            pb::CopperLayer::Bottom => Self::Bottom,
        }
    }
}

impl From<Circuit> for pb::Circuit {
    fn from(c: Circuit) -> Self {
        Self {
            id: c.id,
            name: c.name,
            description: c.description,
            board: Some(pb::BoardConfig {
                width_mm: c.board.width_mm,
                height_mm: c.board.height_mm,
                thickness_mm: c.board.thickness_mm,
                solder_mask: pb::SolderMaskColor::from(c.board.solder_mask) as i32,
                layer_count: c.board.layer_count,
                ambient_temp_c: c.board.ambient_temp_c,
                silkscreen_title: c.board.silkscreen_title,
            }),
            components: c.components.into_iter().map(Into::into).collect(),
            nets: c
                .nets
                .into_iter()
                .map(|n| pb::Net {
                    name: n.name,
                    connections: n.connections,
                    is_ground: n.is_ground,
                    is_power_rail: n.is_power_rail,
                    color: n.color.map(Into::into),
                })
                .collect(),
            traces: c
                .traces
                .into_iter()
                .map(|t| pb::TraceSegment {
                    net_name: t.net_name,
                    layer: pb::CopperLayer::from(t.layer) as i32,
                    width_mm: t.width_mm,
                    points_mm: t.points_mm.into_iter().map(Into::into).collect(),
                })
                .collect(),
            vias: c
                .vias
                .into_iter()
                .map(|v| pb::Via {
                    net_name: v.net_name,
                    position_mm: Some(v.position_mm.into()),
                    outer_diameter_mm: v.outer_diameter_mm,
                    drill_diameter_mm: v.drill_diameter_mm,
                })
                .collect(),
            revision: c.revision,
        }
    }
}

impl From<Component> for pb::Component {
    fn from(c: Component) -> Self {
        Self {
            id: c.id,
            label: c.label,
            kind: pb::ComponentKind::from(c.kind) as i32,
            footprint: pb::PackageFootprint::from(c.footprint) as i32,
            position_mm: Some(c.position_mm.into()),
            rotation_deg: c.rotation_deg,
            params: Some(pb::ComponentParams {
                primary_value: c.params.primary_value,
                secondary_value: c.params.secondary_value,
                duty_cycle: c.params.duty_cycle,
                offset_value: c.params.offset_value,
                waveform: pb::WaveformKind::from(c.params.waveform) as i32,
                emission_color: Some(c.params.emission_color.into()),
                gain: c.params.gain,
                state_active: c.params.state_active,
                parasitics: Some(pb::ParasiticSpec {
                    tolerance_ratio: c.params.parasitics.tolerance_ratio,
                    esr_ohms: c.params.parasitics.esr_ohms,
                    esl_henries: c.params.parasitics.esl_henries,
                    tempco_ppm: c.params.parasitics.tempco_ppm,
                }),
                thermal: Some(pb::ThermalSpec {
                    r_theta_ja: c.params.thermal.r_theta_ja,
                    thermal_capacitance: c.params.thermal.thermal_capacitance,
                    max_temp_c: c.params.thermal.max_temp_c,
                    rated_power_w: c.params.thermal.rated_power_w,
                }),
            }),
            pins: c
                .pins
                .into_iter()
                .map(|p| pb::Pin {
                    name: p.name,
                    local_position_mm: Some(p.local_position_mm.into()),
                    net_name: p.net_name,
                })
                .collect(),
            part_number: c.part_number,
            metadata: c.metadata.into_iter().collect(),
        }
    }
}

impl From<pb::Component> for Component {
    fn from(c: pb::Component) -> Self {
        let kind = ComponentKind::from(
            pb::ComponentKind::try_from(c.kind).unwrap_or(pb::ComponentKind::Resistor),
        );
        let footprint = PackageFootprint::from(
            pb::PackageFootprint::try_from(c.footprint)
                .unwrap_or(pb::PackageFootprint::Smd1206),
        );
        let params = c
            .params
            .map(|p| ComponentParams {
                primary_value: p.primary_value,
                secondary_value: p.secondary_value,
                duty_cycle: p.duty_cycle,
                offset_value: p.offset_value,
                waveform: WaveformKind::from(
                    pb::WaveformKind::try_from(p.waveform).unwrap_or(pb::WaveformKind::Dc),
                ),
                emission_color: p.emission_color.map(Into::into).unwrap_or_default(),
                gain: p.gain,
                state_active: p.state_active,
                parasitics: p
                    .parasitics
                    .map(|pr| ParasiticSpec {
                        tolerance_ratio: pr.tolerance_ratio,
                        esr_ohms: pr.esr_ohms,
                        esl_henries: pr.esl_henries,
                        tempco_ppm: pr.tempco_ppm,
                    })
                    .unwrap_or_default(),
                thermal: p
                    .thermal
                    .map(|th| ThermalSpec {
                        r_theta_ja: if th.r_theta_ja > 0.0 { th.r_theta_ja } else { 120.0 },
                        thermal_capacitance: if th.thermal_capacitance > 0.0 {
                            th.thermal_capacitance
                        } else {
                            0.08
                        },
                        max_temp_c: if th.max_temp_c > 0.0 { th.max_temp_c } else { 125.0 },
                        rated_power_w: if th.rated_power_w > 0.0 {
                            th.rated_power_w
                        } else {
                            0.25
                        },
                    })
                    .unwrap_or_default(),
            })
            .unwrap_or_default();

        let pins = if c.pins.is_empty() {
            crate::library::default_pins_for(kind, footprint)
        } else {
            c.pins
                .into_iter()
                .map(|p| Pin {
                    name: p.name,
                    local_position_mm: p.local_position_mm.map(Into::into).unwrap_or_default(),
                    net_name: p.net_name,
                })
                .collect()
        };

        let mut comp = Self {
            id: c.id,
            label: c.label,
            kind,
            footprint,
            position_mm: c.position_mm.map(Into::into).unwrap_or_default(),
            rotation_deg: c.rotation_deg,
            params,
            pins,
            part_number: c.part_number,
            metadata: c.metadata.into_iter().collect(),
        };
        // A client may send positions from before a footprint change.
        crate::footprints::fit_pins(&mut comp);
        comp
    }
}

impl From<pb::Circuit> for Circuit {
    fn from(c: pb::Circuit) -> Self {
        let board = c
            .board
            .map(|b| BoardConfig {
                width_mm: if b.width_mm > 0.0 { b.width_mm } else { 92.0 },
                height_mm: if b.height_mm > 0.0 { b.height_mm } else { 64.0 },
                thickness_mm: if b.thickness_mm > 0.0 { b.thickness_mm } else { 1.6 },
                solder_mask: SolderMaskColor::from(
                    pb::SolderMaskColor::try_from(b.solder_mask)
                        .unwrap_or(pb::SolderMaskColor::MatteObsidian),
                ),
                layer_count: if b.layer_count > 0 { b.layer_count } else { 4 },
                ambient_temp_c: if b.ambient_temp_c > -50.0 {
                    b.ambient_temp_c
                } else {
                    25.0
                },
                silkscreen_title: b.silkscreen_title,
                gnd_copper_pour: false,
                style: BoardStyle::Pcb,
                ..Default::default()
            })
            .unwrap_or_default();

        let mut circuit = Self {
            id: c.id,
            name: c.name,
            description: c.description,
            board,
            components: c.components.into_iter().map(Into::into).collect(),
            nets: c
                .nets
                .into_iter()
                .map(|n| Net {
                    name: n.name,
                    connections: n.connections,
                    is_ground: n.is_ground,
                    is_power_rail: n.is_power_rail,
                    color: n.color.map(Into::into),
                })
                .collect(),
            traces: c
                .traces
                .into_iter()
                .map(|t| TraceSegment {
                    net_name: t.net_name,
                    layer: CopperLayer::from(
                        pb::CopperLayer::try_from(t.layer).unwrap_or(pb::CopperLayer::Top),
                    ),
                    width_mm: if t.width_mm > 0.0 { t.width_mm } else { 0.45 },
                    points_mm: t.points_mm.into_iter().map(Into::into).collect(),
                })
                .collect(),
            vias: c
                .vias
                .into_iter()
                .map(|v| Via {
                    net_name: v.net_name,
                    position_mm: v.position_mm.map(Into::into).unwrap_or_default(),
                    outer_diameter_mm: v.outer_diameter_mm,
                    drill_diameter_mm: v.drill_diameter_mm,
                })
                .collect(),
            spatial_noise_probes: Vec::new(),
            routing: RoutingSpec::default(),
            constraints: None,
            assertions: Vec::new(),
            active_variant: None,
            net_domains: std::collections::BTreeMap::new(),
            bridges: Vec::new(),
            analyses: None,
            connectors: Vec::new(),
            harnesses: Vec::new(),
            revision: c.revision,
        };

        // Ensure pin nets and net lists are consistent
        if circuit.nets.is_empty() {
            circuit.rebuild_nets_from_pins();
        } else if circuit
            .components
            .iter()
            .all(|comp| comp.pins.iter().all(|p| p.net_name.is_empty()))
        {
            circuit.apply_nets_to_pins();
        }
        circuit
    }
}

impl From<AnalysisMode> for pb::AnalysisMode {
    fn from(m: AnalysisMode) -> Self {
        match m {
            AnalysisMode::DcOperatingPoint => Self::DcOperatingPoint,
            AnalysisMode::Transient => Self::Transient,
            AnalysisMode::AcSweep => Self::AcSweep,
        }
    }
}

impl From<pb::AnalysisMode> for AnalysisMode {
    fn from(m: pb::AnalysisMode) -> Self {
        match m {
            pb::AnalysisMode::DcOperatingPoint => Self::DcOperatingPoint,
            pb::AnalysisMode::Transient | pb::AnalysisMode::Unspecified => Self::Transient,
            pb::AnalysisMode::AcSweep => Self::AcSweep,
        }
    }
}

impl From<LogicLevel> for pb::LogicLevel {
    fn from(l: LogicLevel) -> Self {
        match l {
            LogicLevel::Low => Self::Low,
            LogicLevel::High => Self::High,
            LogicLevel::HighZ => Self::HighZ,
            LogicLevel::Undefined => Self::Undefined,
        }
    }
}

impl From<pb::LogicLevel> for LogicLevel {
    fn from(l: pb::LogicLevel) -> Self {
        match l {
            pb::LogicLevel::Low => Self::Low,
            pb::LogicLevel::High => Self::High,
            pb::LogicLevel::HighZ => Self::HighZ,
            pb::LogicLevel::Undefined | pb::LogicLevel::Unspecified => Self::Undefined,
        }
    }
}

impl From<pb::SimulationConfig> for SimulationConfig {
    fn from(c: pb::SimulationConfig) -> Self {
        let def = SimulationConfig::default();
        Self {
            mode: AnalysisMode::from(
                pb::AnalysisMode::try_from(c.mode).unwrap_or(pb::AnalysisMode::Transient),
            ),
            time_step_s: if c.time_step_s > 0.0 {
                c.time_step_s
            } else {
                def.time_step_s
            },
            duration_s: if c.duration_s > 0.0 {
                c.duration_s
            } else {
                def.duration_s
            },
            ambient_temp_c: if c.ambient_temp_c > -50.0 && c.ambient_temp_c != 0.0 {
                c.ambient_temp_c
            } else {
                def.ambient_temp_c
            },
            include_parasitics: c.include_parasitics,
            include_thermal: c.include_thermal,
            ac_start_hz: if c.ac_start_hz > 0.0 {
                c.ac_start_hz
            } else {
                def.ac_start_hz
            },
            ac_stop_hz: if c.ac_stop_hz > 0.0 {
                c.ac_stop_hz
            } else {
                def.ac_stop_hz
            },
            ac_points_per_decade: if c.ac_points_per_decade > 0 {
                c.ac_points_per_decade
            } else {
                def.ac_points_per_decade
            },
            max_iterations: if c.max_iterations > 0 {
                c.max_iterations
            } else {
                def.max_iterations
            },
            noise: def.noise,
        }
    }
}

impl From<SimulationFrame> for pb::SimulationFrame {
    fn from(f: SimulationFrame) -> Self {
        Self {
            time_s: f.time_s,
            node_voltages_v: f.node_voltages_v.into_iter().collect(),
            component_states: f
                .component_states
                .into_iter()
                .map(|(k, s)| {
                    (
                        k,
                        pb::ComponentState {
                            component_id: s.component_id,
                            voltage_drop_v: s.voltage_drop_v,
                            current_a: s.current_a,
                            power_w: s.power_w,
                            temperature_c: s.temperature_c,
                            luminance: s.luminance,
                            thermal_warning: s.thermal_warning,
                            logic_output: pb::LogicLevel::from(s.logic_output) as i32,
                        },
                    )
                })
                .collect(),
            trace_flows: f
                .trace_flows
                .into_iter()
                .map(|tf| pb::TraceFlow {
                    net_name: tf.net_name,
                    current_a: tf.current_a,
                    voltage_v: tf.voltage_v,
                })
                .collect(),
            total_power_w: f.total_power_w,
            peak_temperature_c: f.peak_temperature_c,
            solver_iterations: f.solver_iterations,
            converged: f.converged,
        }
    }
}

impl From<pb::SimulationFrame> for SimulationFrame {
    fn from(f: pb::SimulationFrame) -> Self {
        Self {
            time_s: f.time_s,
            node_voltages_v: f.node_voltages_v.into_iter().collect(),
            component_states: f
                .component_states
                .into_iter()
                .map(|(k, s)| {
                    (
                        k,
                        ComponentState {
                            component_id: s.component_id,
                            voltage_drop_v: s.voltage_drop_v,
                            current_a: s.current_a,
                            power_w: s.power_w,
                            temperature_c: s.temperature_c,
                            luminance: s.luminance,
                            thermal_warning: s.thermal_warning,
                            logic_output: LogicLevel::from(
                                pb::LogicLevel::try_from(s.logic_output)
                                    .unwrap_or(pb::LogicLevel::Undefined),
                            ),
                        },
                    )
                })
                .collect(),
            trace_flows: f
                .trace_flows
                .into_iter()
                .map(|tf| TraceFlow {
                    net_name: tf.net_name,
                    current_a: tf.current_a,
                    voltage_v: tf.voltage_v,
                })
                .collect(),
            total_power_w: f.total_power_w,
            peak_temperature_c: f.peak_temperature_c,
            solver_iterations: f.solver_iterations,
            converged: f.converged,
        }
    }
}

impl From<SimulationResult> for pb::SimulationResult {
    fn from(r: SimulationResult) -> Self {
        Self {
            circuit_id: r.circuit_id,
            mode: pb::AnalysisMode::from(r.mode) as i32,
            frames: r.frames.into_iter().map(Into::into).collect(),
            ac_sweep: r
                .ac_sweep
                .into_iter()
                .map(|p| pb::AcFrequencyPoint {
                    frequency_hz: p.frequency_hz,
                    magnitude_db: p.magnitude_db.into_iter().collect(),
                    phase_deg: p.phase_deg.into_iter().collect(),
                })
                .collect(),
            warnings: r.warnings,
            wall_time_ms: r.wall_time_ms,
        }
    }
}

impl From<pb::RenderMode> for RenderMode {
    fn from(m: pb::RenderMode) -> Self {
        match m {
            pb::RenderMode::StudioPbr | pb::RenderMode::Unspecified => Self::StudioPbr,
            pb::RenderMode::ThermalVision => Self::ThermalVision,
            pb::RenderMode::XrayCopper => Self::XrayCopper,
            pb::RenderMode::TechnicalBlueprint => Self::TechnicalBlueprint,
        }
    }
}

impl From<pb::CameraState> for CameraState {
    fn from(c: pb::CameraState) -> Self {
        let def = CameraState::default();
        Self {
            target: c.target.map(Into::into).unwrap_or(def.target),
            yaw_rad: if c.yaw_rad.abs() > 1e-6 { c.yaw_rad } else { def.yaw_rad },
            pitch_rad: if c.pitch_rad.abs() > 1e-6 {
                c.pitch_rad
            } else {
                def.pitch_rad
            },
            distance: if c.distance > 1.0 {
                c.distance
            } else {
                def.distance
            },
            fov_deg: if c.fov_deg > 5.0 { c.fov_deg } else { def.fov_deg },
        }
    }
}

impl From<pb::RenderSettings> for RenderSettings {
    fn from(s: pb::RenderSettings) -> Self {
        let def = RenderSettings::default();
        Self {
            mode: RenderMode::from(
                pb::RenderMode::try_from(s.mode).unwrap_or(pb::RenderMode::StudioPbr),
            ),
            show_current_flow: s.show_current_flow,
            current_flow_intensity: if s.current_flow_intensity > 0.0 {
                s.current_flow_intensity
            } else {
                def.current_flow_intensity
            },
            show_thermal_overlay: s.show_thermal_overlay,
            thermal_blend: if s.thermal_blend > 0.0 {
                s.thermal_blend
            } else {
                def.thermal_blend
            },
            show_grid: s.show_grid,
            show_silkscreen: s.show_silkscreen,
            bloom_intensity: if s.bloom_intensity > 0.0 {
                s.bloom_intensity
            } else {
                def.bloom_intensity
            },
            exposure: if s.exposure > 0.0 {
                s.exposure
            } else {
                def.exposure
            },
            width_px: if s.width_px >= 64 {
                s.width_px
            } else {
                def.width_px
            },
            height_px: if s.height_px >= 64 {
                s.height_px
            } else {
                def.height_px
            },
            ..def
        }
    }
}

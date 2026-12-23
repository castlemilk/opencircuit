use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn dist(self, other: Self) -> f64 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }

    pub fn rotate_deg(self, deg: f64) -> Self {
        let rad = deg.to_radians();
        let (s, c) = rad.sin_cos();
        Self {
            x: self.x * c - self.y * s,
            y: self.x * s + self.y * c,
        }
    }

    pub fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub fn as_array(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

impl Default for ColorRgba {
    fn default() -> Self {
        Self::rgb(1.0, 0.55, 0.12)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Resistor,
    Capacitor,
    Inductor,
    VoltageSource,
    CurrentSource,
    Diode,
    Led,
    MosfetN,
    MosfetP,
    BjtNpn,
    OpAmp,
    Switch,
    LogicAnd,
    LogicOr,
    LogicNot,
    LogicNand,
    LogicXor,
    Clock,
    Ground,
    Probe,
}

impl ComponentKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Resistor => "Resistor",
            Self::Capacitor => "Capacitor",
            Self::Inductor => "Inductor",
            Self::VoltageSource => "Voltage Source",
            Self::CurrentSource => "Current Source",
            Self::Diode => "Diode",
            Self::Led => "LED",
            Self::MosfetN => "N-MOSFET",
            Self::MosfetP => "P-MOSFET",
            Self::BjtNpn => "NPN BJT",
            Self::OpAmp => "Op-Amp",
            Self::Switch => "Switch",
            Self::LogicAnd => "AND Gate",
            Self::LogicOr => "OR Gate",
            Self::LogicNot => "NOT Gate",
            Self::LogicNand => "NAND Gate",
            Self::LogicXor => "XOR Gate",
            Self::Clock => "Clock Source",
            Self::Ground => "Ground",
            Self::Probe => "Probe",
        }
    }

    pub fn designator_prefix(self) -> &'static str {
        match self {
            Self::Resistor => "R",
            Self::Capacitor => "C",
            Self::Inductor => "L",
            Self::VoltageSource => "V",
            Self::CurrentSource => "I",
            Self::Diode => "D",
            Self::Led => "LED",
            Self::MosfetN | Self::MosfetP | Self::BjtNpn => "Q",
            Self::OpAmp
            | Self::LogicAnd
            | Self::LogicOr
            | Self::LogicNot
            | Self::LogicNand
            | Self::LogicXor => "U",
            Self::Switch => "SW",
            Self::Clock => "CLK",
            Self::Ground => "GND",
            Self::Probe => "TP",
        }
    }

    pub fn primary_unit(self) -> &'static str {
        match self {
            Self::Resistor => "Ω",
            Self::Capacitor => "F",
            Self::Inductor => "H",
            Self::VoltageSource | Self::Clock => "V",
            Self::CurrentSource => "A",
            Self::Diode | Self::Led => "Vf",
            Self::MosfetN | Self::MosfetP => "Vth",
            Self::BjtNpn => "β",
            Self::OpAmp => "Av",
            Self::Switch => "R_on",
            Self::LogicAnd
            | Self::LogicOr
            | Self::LogicNot
            | Self::LogicNand
            | Self::LogicXor => "Vdd",
            Self::Ground | Self::Probe => "",
        }
    }

    pub fn all_placeable() -> &'static [ComponentKind] {
        &[
            Self::Resistor,
            Self::Capacitor,
            Self::Inductor,
            Self::Led,
            Self::Diode,
            Self::MosfetN,
            Self::BjtNpn,
            Self::OpAmp,
            Self::VoltageSource,
            Self::Clock,
            Self::Switch,
            Self::LogicAnd,
            Self::LogicNand,
            Self::LogicXor,
            Self::LogicNot,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageFootprint {
    Smd0603,
    Smd0805,
    Smd1206,
    AxialTht,
    ElectrolyticRadial,
    Led5mm,
    LedSmd,
    Sot23,
    To220,
    Soic8,
    Dip8,
    Qfp32,
    Terminal2P,
    InductorShielded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WaveformKind {
    #[default]
    Dc,
    Sine,
    Square,
    Pwm,
    Pulse,
    Triangle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SolderMaskColor {
    #[default]
    MatteObsidian,
    Emerald,
    Cobalt,
    Crimson,
    ArcticWhite,
    AmberPolyimide,
}

impl SolderMaskColor {
    pub fn albedo_rgb(self) -> [f32; 3] {
        match self {
            Self::MatteObsidian => [0.024, 0.028, 0.038],
            Self::Emerald => [0.035, 0.21, 0.125],
            Self::Cobalt => [0.045, 0.12, 0.30],
            Self::Crimson => [0.32, 0.045, 0.06],
            Self::ArcticWhite => [0.84, 0.85, 0.86],
            Self::AmberPolyimide => [0.46, 0.26, 0.04],
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::MatteObsidian => "Matte Obsidian",
            Self::Emerald => "Classic Emerald",
            Self::Cobalt => "Royal Cobalt",
            Self::Crimson => "Studio Crimson",
            Self::ArcticWhite => "Arctic White",
            Self::AmberPolyimide => "Kapton Amber",
        }
    }

    pub fn all() -> &'static [SolderMaskColor] {
        &[
            Self::MatteObsidian,
            Self::Emerald,
            Self::Cobalt,
            Self::Crimson,
            Self::ArcticWhite,
            Self::AmberPolyimide,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BoardStyle {
    #[default]
    Pcb,
    Breadboard,
    Perfboard,
    FlexFpc,
}

impl BoardStyle {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Pcb => "4-Layer FR4 PCB",
            Self::Breadboard => "Solderless Breadboard",
            Self::Perfboard => "Phenolic Perfboard",
            Self::FlexFpc => "Kapton Flex FPC",
        }
    }

    pub fn grid_pitch_mm(self) -> f64 {
        match self {
            Self::Breadboard | Self::Perfboard => 2.54,
            Self::Pcb | Self::FlexFpc => 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CopperLayer {
    #[default]
    Top,
    Inner1,
    Inner2,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThermalSpec {
    pub r_theta_ja: f64,
    pub thermal_capacitance: f64,
    pub max_temp_c: f64,
    pub rated_power_w: f64,
}

impl Default for ThermalSpec {
    fn default() -> Self {
        Self {
            r_theta_ja: 120.0,
            thermal_capacitance: 0.08,
            max_temp_c: 125.0,
            rated_power_w: 0.25,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParasiticSpec {
    pub tolerance_ratio: f64,
    pub esr_ohms: f64,
    pub esl_henries: f64,
    pub tempco_ppm: f64,
}

impl Default for ParasiticSpec {
    fn default() -> Self {
        Self {
            tolerance_ratio: 0.01,
            esr_ohms: 0.0,
            esl_henries: 0.0,
            tempco_ppm: 50.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentParams {
    pub primary_value: f64,
    pub secondary_value: f64,
    pub duty_cycle: f64,
    pub offset_value: f64,
    pub waveform: WaveformKind,
    pub emission_color: ColorRgba,
    pub gain: f64,
    pub state_active: bool,
    pub parasitics: ParasiticSpec,
    pub thermal: ThermalSpec,
}

impl Default for ComponentParams {
    fn default() -> Self {
        Self {
            primary_value: 1000.0,
            secondary_value: 0.0,
            duty_cycle: 0.5,
            offset_value: 0.0,
            waveform: WaveformKind::Dc,
            emission_color: ColorRgba::rgb(1.0, 0.55, 0.12),
            gain: 1.0,
            state_active: true,
            parasitics: ParasiticSpec::default(),
            thermal: ThermalSpec::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub name: String,
    pub local_position_mm: Vec2,
    pub net_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    pub label: String,
    pub kind: ComponentKind,
    pub footprint: PackageFootprint,
    pub position_mm: Vec2,
    pub rotation_deg: f64,
    pub params: ComponentParams,
    pub pins: Vec<Pin>,
    pub part_number: String,
    pub metadata: BTreeMap<String, String>,
}

impl Component {
    /// Whether the auto-router would see the same part: same place, turn, package and pin nets. A changed
    /// value, label or colour moves no copper, so there is nothing to route again.
    pub fn routes_like(&self, other: &Self) -> bool {
        self.position_mm == other.position_mm
            && self.rotation_deg == other.rotation_deg
            && self.footprint == other.footprint
            && self.pins == other.pins
            && (self.part_number == other.part_number && self.metadata == other.metadata
                || crate::footprints::land_pattern(self) == crate::footprints::land_pattern(other))
    }

    pub fn pin_world_position(&self, pin_name: &str) -> Option<Vec2> {
        self.pins
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pin_name))
            .map(|p| {
                p.local_position_mm
                    .rotate_deg(self.rotation_deg)
                    .add(self.position_mm)
            })
    }

    pub fn pin_net(&self, pin_name: &str) -> Option<&str> {
        self.pins
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pin_name))
            .map(|p| p.net_name.as_str())
            .filter(|n| !n.is_empty())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub connections: Vec<String>,
    pub is_ground: bool,
    pub is_power_rail: bool,
    pub color: Option<ColorRgba>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceSegment {
    pub net_name: String,
    pub layer: CopperLayer,
    pub width_mm: f64,
    pub points_mm: Vec<Vec2>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Via {
    pub net_name: String,
    pub position_mm: Vec2,
    pub outer_diameter_mm: f64,
    pub drill_diameter_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeepoutKind {
    #[default]
    RfAntenna,
    CopperKeepout,
    CourtyardKeepout,
}

impl KeepoutKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::RfAntenna => "RF Antenna Keepout",
            Self::CopperKeepout => "Copper Keepout",
            Self::CourtyardKeepout => "Courtyard Keepout",
        }
    }

    pub fn parse_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "copper" | "copper_keepout" | "cu" => Self::CopperKeepout,
            "courtyard" | "courtyard_keepout" | "component" | "mechanical" => Self::CourtyardKeepout,
            _ => Self::RfAntenna,
        }
    }
}

/// Altium-style mechanical, RF antenna, or copper keepout region on the PCB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeepoutZone {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub kind: KeepoutKind,
    pub center_mm: Vec2,
    pub width_mm: f64,
    pub height_mm: f64,
}

/// Plated (PTH) or Non-Plated (NPTH) PCB mounting hole (M2 / M2.5 / M3 / custom).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MountingHole {
    pub id: String,
    pub position_mm: Vec2,
    pub drill_mm: f64,
    pub pad_mm: f64,
    #[serde(default = "default_true")]
    pub plated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LayerRole {
    #[default]
    Signal,
    GroundPlane,
    PowerPlane,
    Mixed,
}

/// Declarative copper layer specification inside `board.layer_stackup` / top-level `layers:`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardLayerSpec {
    pub name: CopperLayer,
    #[serde(default)]
    pub role: LayerRole,
    #[serde(default = "default_copper_oz")]
    pub copper_oz: f64,
    #[serde(default = "default_dielectric_mm")]
    pub dielectric_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
}

fn default_copper_oz() -> f64 {
    1.0
}

fn default_dielectric_mm() -> f64 {
    0.2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RouteStrategy {
    #[default]
    Octilinear,
    Manhattan,
}

/// Declarative per-net routing constraint (preferred layer, trace width, clearance, target Z0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct NetRouteRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<CopperLayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_ohms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default)]
    pub via_stitch: bool,
}

/// Controlled-impedance differential pair constraint (e.g. USB 90Ω, Ethernet 100Ω).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffPairRule {
    pub name: String,
    pub pos: String,
    pub neg: String,
    #[serde(default = "default_zdiff")]
    pub target_zdiff_ohms: f64,
    #[serde(default = "default_diff_spacing")]
    pub spacing_mm: f64,
    #[serde(default = "default_diff_width")]
    pub width_mm: f64,
    #[serde(default)]
    pub layer: CopperLayer,
}

fn default_zdiff() -> f64 {
    90.0
}
fn default_diff_spacing() -> f64 {
    0.2
}
fn default_diff_width() -> f64 {
    0.28
}

/// Explicit user- or LLM-authored copper trace path preserved during autorouting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExplicitTraceSpec {
    pub net: String,
    #[serde(default)]
    pub layer: CopperLayer,
    #[serde(default = "default_explicit_width")]
    pub width_mm: f64,
    pub points: Vec<[f64; 2]>,
}

fn default_explicit_width() -> f64 {
    0.45
}

/// Complete declarative routing logic & rules attached to a `Circuit`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutingSpec {
    #[serde(default)]
    pub strategy: RouteStrategy,
    #[serde(default = "default_true")]
    pub auto_route: bool,
    #[serde(default = "default_true")]
    pub avoid_keepouts: bool,
    #[serde(default = "default_sig_width")]
    pub default_signal_width_mm: f64,
    #[serde(default = "default_pwr_width")]
    pub default_power_width_mm: f64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub net_rules: BTreeMap<String, NetRouteRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff_pairs: Vec<DiffPairRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explicit_traces: Vec<ExplicitTraceSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub explicit_vias: Vec<Via>,
    /// Nets whose existing manual copper traces are locked and preserved verbatim across autorouting (`EDA-03`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked_nets: Vec<String>,
}

fn default_sig_width() -> f64 {
    0.45
}
fn default_pwr_width() -> f64 {
    0.85
}

impl Default for RoutingSpec {
    fn default() -> Self {
        Self {
            strategy: RouteStrategy::Octilinear,
            auto_route: true,
            avoid_keepouts: true,
            default_signal_width_mm: default_sig_width(),
            default_power_width_mm: default_pwr_width(),
            net_rules: BTreeMap::new(),
            diff_pairs: Vec::new(),
            explicit_traces: Vec::new(),
            explicit_vias: Vec::new(),
            locked_nets: Vec::new(),
        }
    }
}

impl RoutingSpec {
    pub fn is_default_empty(&self) -> bool {
        self.strategy == RouteStrategy::Octilinear
            && self.auto_route
            && self.avoid_keepouts
            && (self.default_signal_width_mm - 0.45).abs() < 1e-6
            && (self.default_power_width_mm - 0.85).abs() < 1e-6
            && self.net_rules.is_empty()
            && self.diff_pairs.is_empty()
            && self.explicit_traces.is_empty()
            && self.explicit_vias.is_empty()
            && self.locked_nets.is_empty()
    }
}

/// Internal mechanical milling cutout / slot inside the PCB substrate (`board.cutouts[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardCutout {
    pub id: String,
    #[serde(default)]
    pub label: String,
    pub center_mm: Vec2,
    pub width_mm: f64,
    pub height_mm: f64,
    #[serde(default)]
    pub plated: bool,
}

fn default_zone_clearance() -> f64 {
    0.25
}

fn default_testpoint_diam() -> f64 {
    1.2
}

/// Physical DFT / ICT / Lab testpoint probe classification (`testpoints[]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TestpointKind {
    #[default]
    IctNail,
    DsoProbe,
    PogoPin,
    GndClip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TestpointSide {
    #[default]
    Top,
    Bottom,
}

/// First-class DFT / Bed-of-Nails / Lab DSO testpoint pad (`board.testpoints[]` or top-level `testpoints:`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestpointSpec {
    pub id: String,
    pub net: String,
    #[serde(alias = "pos")]
    pub position_mm: Vec2,
    #[serde(default = "default_testpoint_diam")]
    pub diameter_mm: f64,
    #[serde(default)]
    pub side: TestpointSide,
    #[serde(default)]
    pub kind: TestpointKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

/// Net-bound polygon copper fill / pour zone on a specific PCB layer (`zones[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CopperZone {
    pub id: String,
    pub net: String,
    #[serde(default)]
    pub layer: CopperLayer,
    /// Polygon vertices in board-local millimeters `[[x, y], ...]` (>= 3 vertices).
    pub outline: Vec<[f64; 2]>,
    #[serde(default = "default_zone_clearance")]
    pub clearance_mm: f64,
    #[serde(default = "default_true")]
    pub thermal_spokes: bool,
    #[serde(default)]
    pub priority: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardConfig {
    pub width_mm: f64,
    pub height_mm: f64,
    pub thickness_mm: f64,
    pub solder_mask: SolderMaskColor,
    pub layer_count: u32,
    pub ambient_temp_c: f64,
    pub silkscreen_title: String,
    #[serde(default)]
    pub gnd_copper_pour: bool,
    #[serde(default)]
    pub style: BoardStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<KeepoutZone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounting_holes: Vec<MountingHole>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layer_stackup: Vec<BoardLayerSpec>,
    /// Optional custom non-rectangular board perimeter polygon `[[x, y], ...]` (>= 3 vertices).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<[f64; 2]>,
    /// Internal PCB milling cutouts / isolation slots (`board.cutouts[]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<BoardCutout>,
    /// Net-bound polygon copper pour zones (`zones[]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<CopperZone>,
    /// First-class DFT / ICT / DSO probe testpoint pads (`testpoints[]`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub testpoints: Vec<TestpointSpec>,
}

impl BoardConfig {
    /// World Y coordinate (mm) of the top mounting surface where components & jumpers seat.
    /// Keeps every platform cleanly above the studio floor grid (y = -1.6mm).
    pub fn surface_y_mm(&self) -> f64 {
        match self.style {
            BoardStyle::Pcb | BoardStyle::Perfboard => self.thickness_mm * 0.5,
            BoardStyle::Breadboard => 4.4,
            BoardStyle::FlexFpc => 0.25,
        }
    }

    /// Adds 4 symmetric corner mounting holes (`M2`, `M2.5`, or `M3`), replacing any prior auto-corner `MH1..MH4` holes.
    pub fn add_corner_mounting_holes(&mut self, metric: &str) -> usize {
        let (drill_mm, pad_mm, inset) = match metric.trim().to_ascii_uppercase().as_str() {
            "M2" => (2.2, 4.4, 4.0),
            "M2.5" | "M2_5" => (2.7, 5.2, 4.4),
            _ => (3.2, 6.2, 4.8),
        };
        self.mounting_holes
            .retain(|h| !matches!(h.id.as_str(), "MH1" | "MH2" | "MH3" | "MH4"));
        let hx = (self.width_mm * 0.5 - inset).max(4.0);
        let hy = (self.height_mm * 0.5 - inset).max(4.0);
        let corners = [
            ("MH1", -hx, -hy),
            ("MH2", hx, -hy),
            ("MH3", hx, hy),
            ("MH4", -hx, hy),
        ];
        for (id, x, y) in corners {
            self.mounting_holes.push(MountingHole {
                id: id.to_string(),
                position_mm: Vec2::new((x * 10.0).round() / 10.0, (y * 10.0).round() / 10.0),
                drill_mm,
                pad_mm,
                plated: true,
            });
        }
        4
    }
}

impl Default for BoardConfig {
    fn default() -> Self {
        Self {
            width_mm: 92.0,
            height_mm: 64.0,
            thickness_mm: 1.6,
            solder_mask: SolderMaskColor::MatteObsidian,
            layer_count: 4,
            ambient_temp_c: 25.0,
            silkscreen_title: "OPENCIRCUIT REV 1.0".to_string(),
            gnd_copper_pour: false,
            style: BoardStyle::Pcb,
            keepouts: Vec::new(),
            mounting_holes: Vec::new(),
            layer_stackup: Vec::new(),
            outline: Vec::new(),
            cutouts: Vec::new(),
            zones: Vec::new(),
            testpoints: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NoiseSourceKind {
    #[default]
    EmiRadiator,
    ThermalHotspot,
    GroundBounce,
    EsdZap,
}

impl NoiseSourceKind {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::EmiRadiator => "EMI Near-Field Spot",
            Self::ThermalHotspot => "Thermal Noise Hotspot",
            Self::GroundBounce => "Ground Bounce Spot",
            Self::EsdZap => "ESD Arc Spot",
        }
    }

    pub fn designator_prefix(self) -> &'static str {
        match self {
            Self::EmiRadiator => "EMI",
            Self::ThermalHotspot => "THM",
            Self::GroundBounce => "GBN",
            Self::EsdZap => "ESD",
        }
    }
}

/// Localized spatial EMI / thermal / ground-bounce / ESD disturbance placed directly
/// on an arbitrary `(x_mm, y_mm)` board coordinate, coupling into nearby nets via
/// inverse-square near-field distance attenuation inside the MNA solver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialNoiseSource {
    pub id: String,
    pub label: String,
    pub kind: NoiseSourceKind,
    pub position_mm: Vec2,
    pub radius_mm: f64,
    pub amplitude_v: f64,
    pub frequency_hz: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Executable hardware verification assertion declared inside `assertions:` (Hardware TDD).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssertionKind {
    NetVoltage,
    MaxTempC,
    ComponentCurrentMa,
    LedActive,
    TotalPowerW,
    DrcClean,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CircuitAssertion {
    pub id: String,
    pub kind: AssertionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_ma: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ma: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_luminance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_w: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_errors: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssertionOutcome {
    pub id: String,
    pub kind: AssertionKind,
    pub passed: bool,
    pub measured: String,
    pub expected: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AssertionReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub all_passed: bool,
    pub outcomes: Vec<AssertionOutcome>,
}

/// Scoped, audited DRC waiver requiring explicit code, target, reason, and reviewer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrcWaiver {
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    pub reason: String,
    pub reviewer: String,
}

/// Declarative board fabrication & DRC constraints declared inside `constraints:`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct BoardConstraints {
    /// Optional preset fab profile: `jlcpcb_4l_standard` | `oshpark_2l` | `pcbway_hdi`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fab_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_trace_width_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_clearance_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_edge_clearance_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_net_min_width_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_via_drill_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_annular_ring_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_acid_traps: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waivers: Vec<DrcWaiver>,
}

/// Typed electrical signal domain declared inside top-level `domains:` (analog / digital / power / rf / mixed).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NetDomainKind {
    #[default]
    Analog,
    Digital,
    Power,
    Rf,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct NetDomainSpec {
    #[serde(default)]
    pub kind: NetDomainKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voltage_nom_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_bits: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_domain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_z0_ohms: Option<f64>,
}

/// Explicit mixed-signal / cross-domain interface bridge declared inside top-level `bridges:`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BridgeKind {
    #[default]
    AdcThreshold,
    DacDriver,
    SchmittComparator,
    LevelShifter,
    OptoIsolator,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DomainBridgeSpec {
    pub id: String,
    #[serde(default)]
    pub kind: BridgeKind,
    pub from_net: String,
    pub to_net: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_ref_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_ih_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v_il_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hysteresis_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_period_ns: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolation_kv: Option<f64>,
}

fn default_supply_scale() -> f64 {
    1.0
}

fn default_mc_trials() -> usize {
    25
}

fn default_mc_seed() -> u64 {
    42
}

fn default_ac_start() -> f64 {
    10.0
}

fn default_ac_stop() -> f64 {
    100_000.0
}

fn default_param_steps() -> usize {
    7
}

/// Process / Voltage / Temperature (PVT) operating corner inside `analyses.corners[]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PvtCornerSpec {
    pub name: String,
    #[serde(default = "default_ambient_25")]
    pub ambient_temp_c: f64,
    #[serde(default = "default_supply_scale")]
    pub supply_scale: f64,
    /// Deterministic worst-case component tolerance shift in sigma units (`-3.0..+3.0`, where 3σ = tolerance_ratio).
    #[serde(default)]
    pub tolerance_sigma: f64,
}

fn default_ambient_25() -> f64 {
    25.0
}

/// Declarative Monte Carlo manufacturing yield & Cpk check inside `analyses.monte_carlo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonteCarloAnalysisSpec {
    #[serde(default = "default_mc_trials")]
    pub trials: usize,
    #[serde(default = "default_mc_seed")]
    pub seed: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_net: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_v: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_temp_c: Option<f64>,
}

/// Declarative AC Bode small-signal bandwidth & peaking check inside `analyses.ac_sweep`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcSweepAnalysisSpec {
    #[serde(default = "default_ac_start")]
    pub start_hz: f64,
    #[serde(default = "default_ac_stop")]
    pub stop_hz: f64,
    pub target_net: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_bw_hz: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_peaking_db: Option<f64>,
}

/// Declarative parametric component sweep inside `analyses.parametric`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParametricAnalysisSpec {
    pub component: String,
    pub start_value: f64,
    pub stop_value: f64,
    #[serde(default = "default_param_steps")]
    pub steps: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_net: Option<String>,
}

/// Declarative multi-corner PVT, Monte Carlo yield/Cpk, AC Bode, and parametric verification plan (`analyses:`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct DeclaredAnalysesSpec {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<PvtCornerSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monte_carlo: Option<MonteCarloAnalysisSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ac_sweep: Option<AcSweepAnalysisSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parametric: Option<ParametricAnalysisSpec>,
}

impl DeclaredAnalysesSpec {
    pub fn is_empty(&self) -> bool {
        self.corners.is_empty()
            && self.monte_carlo.is_none()
            && self.ac_sweep.is_none()
            && self.parametric.is_none()
    }
}

/// Mounting side for an off-board / board-to-board connector (`connectors[]` — Pillar 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorSide {
    #[default]
    Top,
    Bottom,
    Edge,
}

/// Mechanical & electrical connector family (`connectors[]` — Pillar 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorFamily {
    #[default]
    JstXh,
    MolexMicroFit,
    PinHeader,
    UsbC,
    Xt60,
    TerminalBlock,
    SmaRf,
    Custom,
}

impl ConnectorFamily {
    pub fn label(&self) -> &'static str {
        match self {
            Self::JstXh => "JST-XH",
            Self::MolexMicroFit => "Molex Micro-Fit",
            Self::PinHeader => "2.54mm Header",
            Self::UsbC => "USB-C",
            Self::Xt60 => "XT60 Power",
            Self::TerminalBlock => "Screw Terminal",
            Self::SmaRf => "SMA RF",
            Self::Custom => "Connector",
        }
    }

    pub fn pitch_mm(&self) -> f64 {
        match self {
            Self::JstXh => 2.50,
            Self::PinHeader => 2.54,
            Self::MolexMicroFit => 3.0,
            Self::TerminalBlock => 5.08,
            Self::Xt60 => 7.2,
            Self::UsbC => 0.5,
            Self::SmaRf | Self::Custom => 2.54,
        }
    }
}

fn default_pin_max_current_a() -> f64 {
    3.0
}

/// Single pin definition inside a board-to-board or cable-harness connector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorPinSpec {
    pub pin: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub net: String,
    #[serde(default = "default_pin_max_current_a")]
    pub max_current_a: f64,
}

/// First-class board-to-board / off-board connector (`connectors:` — Pillar 9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    pub family: ConnectorFamily,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mpn: String,
    #[serde(default)]
    pub position_mm: Vec2,
    #[serde(default)]
    pub rotation_deg: f64,
    #[serde(default)]
    pub side: ConnectorSide,
    #[serde(default)]
    pub pins: Vec<ConnectorPinSpec>,
}

fn default_wire_awg() -> u8 {
    24
}

fn default_wire_color() -> String {
    "BK".into()
}

/// Single conductor inside a multi-board cable harness (`harnesses[].wires[]` — Pillar 9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WireSpec {
    pub id: String,
    pub from_connector: String,
    pub from_pin: u32,
    pub to_connector: String,
    pub to_pin: u32,
    pub net: String,
    #[serde(default = "default_wire_awg")]
    pub awg: u8,
    /// IEC 60757 color code (`RD`, `BK`, `BU`, `YE`, `GN`, `WH`, `OG`, `VT`, `GY`, `BN`).
    #[serde(default = "default_wire_color")]
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twisted_pair_group: Option<String>,
}

fn default_harness_length_mm() -> f64 {
    200.0
}

fn default_harness_jacket() -> String {
    "PVC".into()
}

/// Multi-conductor cable / wiring harness interconnecting board connectors (`harnesses:` — Pillar 9).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HarnessSpec {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default = "default_harness_length_mm")]
    pub length_mm: f64,
    #[serde(default)]
    pub shielded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shield_net: Option<String>,
    #[serde(default = "default_harness_jacket")]
    pub jacket: String,
    #[serde(default)]
    pub wires: Vec<WireSpec>,
}

impl HarnessSpec {
    /// Annealed copper wire DC resistance (Ω) per ASTM B258 (`ρ = 1.724e-8 Ω·m` at 20°C).
    pub fn wire_resistance_ohms(awg: u8, length_mm: f64) -> f64 {
        let clamped_awg = awg.clamp(8, 36) as f64;
        let diameter_mm = 0.127 * 92.0_f64.powf((36.0 - clamped_awg) / 39.0);
        let area_m2 = std::f64::consts::PI * (diameter_mm * 0.5e-3).powi(2);
        let len_m = length_mm.max(0.0) * 1e-3;
        1.724e-8 * len_m / area_m2.max(1e-12)
    }

    /// Conservative chassis-wiring copper ampacity (A) for a given AWG gauge.
    pub fn wire_ampacity_a(awg: u8) -> f64 {
        match awg {
            0..=10 => 30.0,
            11..=12 => 20.0,
            13..=14 => 15.0,
            15..=16 => 10.0,
            17..=18 => 7.0,
            19..=20 => 5.0,
            21..=22 => 3.5,
            23..=24 => 2.1,
            25..=26 => 1.3,
            27..=28 => 0.83,
            29..=30 => 0.52,
            _ => 0.25,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Circuit {
    pub id: String,
    pub name: String,
    pub description: String,
    pub board: BoardConfig,
    pub components: Vec<Component>,
    pub nets: Vec<Net>,
    pub traces: Vec<TraceSegment>,
    pub vias: Vec<Via>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spatial_noise_probes: Vec<SpatialNoiseSource>,
    #[serde(default)]
    pub routing: RoutingSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<BoardConstraints>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assertions: Vec<CircuitAssertion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_variant: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub net_domains: BTreeMap<String, NetDomainSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<DomainBridgeSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analyses: Option<DeclaredAnalysesSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<ConnectorSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub harnesses: Vec<HarnessSpec>,
    pub revision: u64,
}

impl Circuit {
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: String::new(),
            board: BoardConfig::default(),
            components: Vec::new(),
            nets: Vec::new(),
            traces: Vec::new(),
            vias: Vec::new(),
            spatial_noise_probes: Vec::new(),
            routing: RoutingSpec::default(),
            constraints: None,
            assertions: Vec::new(),
            active_variant: None,
            net_domains: BTreeMap::new(),
            bridges: Vec::new(),
            analyses: None,
            connectors: Vec::new(),
            harnesses: Vec::new(),
            revision: 1,
        }
    }

    pub fn component(&self, id: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    pub fn component_mut(&mut self, id: &str) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.id == id)
    }

    /// Synchronizes `Net.connections` from `Component.pins[*].net_name`, after putting every part's pins on the
    /// pads of its package: a changed footprint moves them, and a design saved by an older version has them elsewhere.
    pub fn rebuild_nets_from_pins(&mut self) {
        self.components.iter_mut().for_each(crate::footprints::fit_pins);
        let mut net_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for comp in &self.components {
            for pin in &comp.pins {
                if !pin.net_name.is_empty() {
                    net_map
                        .entry(pin.net_name.clone())
                        .or_default()
                        .push(format!("{}.{}", comp.id, pin.name));
                }
            }
        }

        let existing_colors: BTreeMap<String, Option<ColorRgba>> = self
            .nets
            .iter()
            .map(|n| (n.name.clone(), n.color))
            .collect();

        self.nets = net_map
            .into_iter()
            .map(|(name, connections)| {
                let upper = name.to_ascii_uppercase();
                let is_ground = upper == "GND" || upper == "0" || upper == "VSS";
                let is_power_rail = upper.starts_with("VCC")
                    || upper.starts_with("VDD")
                    || upper.starts_with("VIN")
                    || upper.ends_with("V");
                Net {
                    color: existing_colors.get(&name).copied().flatten(),
                    name,
                    connections,
                    is_ground,
                    is_power_rail,
                }
            })
            .collect();
    }

    /// Applies `Net.connections` back onto `Component.pins[*].net_name`.
    pub fn apply_nets_to_pins(&mut self) {
        for comp in &mut self.components {
            for pin in &mut comp.pins {
                pin.net_name.clear();
            }
        }
        let nets_snapshot = self.nets.clone();
        for net in &nets_snapshot {
            for conn in &net.connections {
                if let Some((comp_id, pin_name)) = conn.split_once('.') {
                    if let Some(comp) = self.component_mut(comp_id) {
                        if let Some(pin) = comp
                            .pins
                            .iter_mut()
                            .find(|p| p.name.eq_ignore_ascii_case(pin_name))
                        {
                            pin.net_name = net.name.clone();
                        }
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisMode {
    DcOperatingPoint,
    #[default]
    Transient,
    AcSweep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LogicLevel {
    #[default]
    Undefined,
    Low,
    High,
    HighZ,
}

fn default_emi_freq_hz() -> f64 {
    60.0
}

fn default_noise_seed() -> u64 {
    0x51A7_E9C1_B204_0017
}

/// Real-time physical noise, radiated EMI/RFI coupling, power-rail ripple, brownout sag,
/// and ESD glitch parameters evaluated directly inside the nonlinear MNA circuit solver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoiseInjectionConfig {
    /// Thermal Johnson–Nyquist noise floor across resistive & signal nodes (mV RMS; 0 = clean).
    #[serde(default)]
    pub thermal_noise_mv_rms: f64,
    /// Radiated EMI / RFI carrier coupled onto high-impedance nets (V peak; 0 = off).
    #[serde(default)]
    pub emi_amplitude_v: f64,
    /// Radiated EMI carrier frequency in Hz (e.g. 50/60 Hz mains hum, 120 Hz, or RFI).
    #[serde(default = "default_emi_freq_hz")]
    pub emi_freq_hz: f64,
    /// Switching power-rail ripple superimposed onto DC supply rails (V peak-to-peak; 0 = clean).
    #[serde(default)]
    pub rail_ripple_vpp: f64,
    /// Power-rail brownout / voltage sag percentage (0..60%; drops DC rails to test margins).
    #[serde(default)]
    pub supply_sag_pct: f64,
    /// Deterministic PRNG seed for reproducible EMC stress runs.
    #[serde(default = "default_noise_seed")]
    pub seed: u64,
}

impl Default for NoiseInjectionConfig {
    fn default() -> Self {
        Self {
            thermal_noise_mv_rms: 0.0,
            emi_amplitude_v: 0.0,
            emi_freq_hz: default_emi_freq_hz(),
            rail_ripple_vpp: 0.0,
            supply_sag_pct: 0.0,
            seed: default_noise_seed(),
        }
    }
}

impl NoiseInjectionConfig {
    #[inline]
    pub fn is_active(&self) -> bool {
        self.thermal_noise_mv_rms > 1e-6
            || self.emi_amplitude_v > 1e-6
            || self.rail_ripple_vpp > 1e-6
            || self.supply_sag_pct > 1e-6
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SimulationConfig {
    pub mode: AnalysisMode,
    pub time_step_s: f64,
    pub duration_s: f64,
    pub ambient_temp_c: f64,
    pub include_parasitics: bool,
    pub include_thermal: bool,
    pub ac_start_hz: f64,
    pub ac_stop_hz: f64,
    pub ac_points_per_decade: u32,
    pub max_iterations: u32,
    #[serde(default)]
    pub noise: NoiseInjectionConfig,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            mode: AnalysisMode::Transient,
            time_step_s: 0.002,
            duration_s: 0.4,
            ambient_temp_c: 25.0,
            include_parasitics: true,
            include_thermal: true,
            ac_start_hz: 10.0,
            ac_stop_hz: 100_000.0,
            ac_points_per_decade: 12,
            max_iterations: 40,
            noise: NoiseInjectionConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ComponentState {
    pub component_id: String,
    pub voltage_drop_v: f64,
    pub current_a: f64,
    pub power_w: f64,
    pub temperature_c: f64,
    pub luminance: f64,
    pub thermal_warning: bool,
    pub logic_output: LogicLevel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TraceFlow {
    pub net_name: String,
    pub current_a: f64,
    pub voltage_v: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SimulationFrame {
    pub time_s: f64,
    pub node_voltages_v: BTreeMap<String, f64>,
    pub component_states: BTreeMap<String, ComponentState>,
    pub trace_flows: Vec<TraceFlow>,
    pub total_power_w: f64,
    pub peak_temperature_c: f64,
    pub solver_iterations: u32,
    pub converged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AcFrequencyPoint {
    pub frequency_hz: f64,
    pub magnitude_db: BTreeMap<String, f64>,
    pub phase_deg: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SimulationResult {
    pub circuit_id: String,
    pub mode: AnalysisMode,
    pub frames: Vec<SimulationFrame>,
    pub ac_sweep: Vec<AcFrequencyPoint>,
    pub warnings: Vec<String>,
    pub wall_time_ms: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    #[default]
    StudioPbr,
    MonographStipple,
    ThermalVision,
    XrayCopper,
    TechnicalBlueprint,
}

impl RenderMode {
    pub fn display_name(self) -> &'static str {
        match self {
            Self::StudioPbr => "Studio",
            Self::MonographStipple => "Stipple",
            Self::ThermalVision => "Thermal",
            Self::XrayCopper => "X-Ray",
            Self::TechnicalBlueprint => "Blueprint",
        }
    }

    pub fn all() -> &'static [RenderMode] {
        &[
            Self::StudioPbr,
            Self::MonographStipple,
            Self::ThermalVision,
            Self::XrayCopper,
            Self::TechnicalBlueprint,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraState {
    pub target: Vec3,
    pub yaw_rad: f32,
    pub pitch_rad: f32,
    pub distance: f32,
    pub fov_deg: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 1.5, 0.0),
            yaw_rad: 0.62,
            pitch_rad: 0.68,
            distance: 96.0,
            fov_deg: 38.0,
        }
    }
}

fn default_one_f32() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderStage {
    #[default]
    Obsidian,
    Gallery,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderSettings {
    pub mode: RenderMode,
    /// The room the board stands in: near black, or the white gallery used for print.
    #[serde(default)]
    pub stage: RenderStage,
    pub show_current_flow: bool,
    pub current_flow_intensity: f32,
    #[serde(default = "default_one_f32")]
    pub flow_speed: f32,
    #[serde(default = "default_one_f32")]
    pub flow_density: f32,
    #[serde(default)]
    pub layer_explode: f32,
    #[serde(default = "default_true")]
    pub show_top_copper: bool,
    #[serde(default = "default_true")]
    pub show_inner1_copper: bool,
    #[serde(default = "default_true")]
    pub show_inner2_copper: bool,
    #[serde(default = "default_true")]
    pub show_bottom_copper: bool,
    #[serde(default = "default_true")]
    pub show_components: bool,
    #[serde(default)]
    pub highlighted_net: Option<String>,
    #[serde(default)]
    pub show_ratsnest: bool,
    #[serde(default)]
    pub show_courtyards: bool,
    #[serde(default)]
    pub multi_selected_ids: Vec<String>,
    /// Optional 3D PCB surface field overlay: "" (off) | "thermal" | "pdn"
    #[serde(default)]
    pub surface_heatmap_mode: String,
    #[serde(default)]
    pub enclosure: crate::enclosure::EnclosureSpec,
    pub show_thermal_overlay: bool,
    pub thermal_blend: f32,
    pub show_grid: bool,
    pub show_silkscreen: bool,
    pub bloom_intensity: f32,
    pub exposure: f32,
    pub width_px: u32,
    pub height_px: u32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            mode: RenderMode::StudioPbr,
            stage: RenderStage::default(),
            show_current_flow: true,
            current_flow_intensity: 1.0,
            flow_speed: 1.0,
            flow_density: 1.0,
            layer_explode: 0.0,
            show_top_copper: true,
            show_inner1_copper: true,
            show_inner2_copper: true,
            show_bottom_copper: true,
            show_components: true,
            highlighted_net: None,
            show_ratsnest: false,
            show_courtyards: false,
            multi_selected_ids: Vec::new(),
            surface_heatmap_mode: String::new(),
            enclosure: crate::enclosure::EnclosureSpec::default(),
            show_thermal_overlay: false,
            thermal_blend: 0.72,
            show_grid: true,
            show_silkscreen: true,
            bloom_intensity: 0.85,
            exposure: 1.15,
            width_px: 1280,
            height_px: 720,
        }
    }
}

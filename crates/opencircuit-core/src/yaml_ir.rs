use crate::autorouter::autoroute_board;
use crate::catalog::find_catalog_part;
use crate::footprints::fit_pins;
use crate::library::{default_footprint_for, default_pins_for, format_si, make_component, parse_si_value};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum YamlCompileError {
    #[error("YAML syntax error: {0}")]
    Parse(#[from] serde_yaml::Error),
    #[error("invalid component '{id}': {message}")]
    InvalidComponent { id: String, message: String },
    #[error("invalid net '{net}': {message}")]
    InvalidNet { net: String, message: String },
}

/// Declarative power rail or signal stimulus entry inside top-level `sources:`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlSource {
    /// `dc` | `sine` | `square` | `pwm` | `pulse` | `triangle` | `clock` | `current`
    #[serde(default = "default_source_kind")]
    pub kind: String,
    #[serde(default)]
    pub voltage: Option<ScalarOrString>,
    #[serde(default)]
    pub amplitude: Option<ScalarOrString>,
    #[serde(default)]
    pub current: Option<ScalarOrString>,
    #[serde(default)]
    pub value: Option<ScalarOrString>,
    #[serde(default)]
    pub frequency: Option<ScalarOrString>,
    #[serde(default)]
    pub duty_cycle: Option<f64>,
    #[serde(default)]
    pub offset: Option<ScalarOrString>,
    #[serde(default)]
    pub position: Option<[f64; 2]>,
    #[serde(default)]
    pub rotation: Option<f64>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub pins: BTreeMap<String, String>,
}

fn default_source_kind() -> String {
    "dc".to_string()
}

/// Reusable hierarchical circuit block defined under top-level `modules:`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct YamlModule {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub ports: Vec<String>,
    #[serde(default)]
    pub components: BTreeMap<String, YamlComponent>,
    #[serde(default)]
    pub nets: BTreeMap<String, Vec<String>>,
}

/// Optional per-component parameter overrides inside a `uses:` module instantiation.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct YamlComponentOverride {
    #[serde(default)]
    pub value: Option<ScalarOrString>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub closed: Option<bool>,
}

/// Parametric instantiation of a reusable `YamlModule` under top-level `uses:`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlModuleUse {
    pub module: String,
    #[serde(default)]
    pub offset_mm: [f64; 2],
    #[serde(default)]
    pub ports: BTreeMap<String, String>,
    #[serde(default)]
    pub overrides: BTreeMap<String, YamlComponentOverride>,
}

/// Assembly SKU variant declaring Do-Not-Populate (`dnp`) components and value/part overrides.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct YamlVariant {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub dnp: Vec<String>,
    #[serde(default)]
    pub overrides: BTreeMap<String, YamlComponentOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlDocument {
    #[serde(default = "default_version")]
    pub opencircuit: String,
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub board: YamlBoard,
    /// Optional explicit multi-layer copper stackup (`top`, `inner1`, `inner2`, `bottom`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<BoardLayerSpec>,
    /// Optional reusable hierarchical subcircuit definitions (`modules:`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modules: BTreeMap<String, YamlModule>,
    /// Optional parametric subcircuit instantiations (`uses:`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uses: BTreeMap<String, YamlModuleUse>,
    /// Optional first-class power rails & signal sources (DC, PWM, Sine, Clock, Current).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, YamlSource>,
    #[serde(default)]
    pub components: BTreeMap<String, YamlComponent>,
    #[serde(default)]
    pub nets: BTreeMap<String, Vec<String>>,
    /// Declarative routing logic: per-net layers/widths/impedances, diff pairs, explicit traces & vias.
    #[serde(default, skip_serializing_if = "RoutingSpec::is_default_empty")]
    pub routing: RoutingSpec,
    /// Declarative board fabrication & DRC rules + audited waivers (`constraints:`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<BoardConstraints>,
    /// Assembly SKU variants (`variants:`) supporting DNP parts and per-part overrides.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variants: BTreeMap<String, YamlVariant>,
    /// Executable hardware verification assertions (`assertions:`) evaluated against MNA + DRC.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assertions: Vec<CircuitAssertion>,
    /// Typed electrical net domains (`domains:`) — analog, digital, power, RF, mixed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub domains: BTreeMap<String, NetDomainSpec>,
    /// Explicit cross-domain mixed-signal boundary models (`bridges:`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<DomainBridgeSpec>,
    /// Net-bound polygon copper pour zones (`zones:`) on top/inner1/inner2/bottom layers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<CopperZone>,
    /// First-class DFT / ICT / Lab DSO testpoint pads (`testpoints:`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub testpoints: Vec<YamlTestpoint>,
    /// Declarative PVT corner, Monte Carlo yield/Cpk, AC Bode, and parametric verification plan (`analyses:`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub analyses: Option<DeclaredAnalysesSpec>,
    /// First-class board-to-board / off-board connectors (`connectors:` — Pillar 9).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<YamlConnector>,
    /// Multi-conductor cable / wiring harnesses interconnecting board connectors (`harnesses:` — Pillar 9).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub harnesses: Vec<HarnessSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spatial_noise_probes: Vec<SpatialNoiseSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlConnector {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    pub family: ConnectorFamily,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mpn: String,
    #[serde(default, alias = "position_mm", alias = "position")]
    pub pos: Option<YamlPos2>,
    #[serde(default)]
    pub rotation_deg: f64,
    #[serde(default)]
    pub side: ConnectorSide,
    #[serde(default)]
    pub pins: Vec<ConnectorPinSpec>,
}

impl YamlConnector {
    fn into_spec(self) -> ConnectorSpec {
        ConnectorSpec {
            id: self.id,
            label: self.label,
            family: self.family,
            mpn: self.mpn,
            position_mm: self.pos.map(|p| p.to_vec2()).unwrap_or_default(),
            rotation_deg: self.rotation_deg,
            side: self.side,
            pins: self.pins,
        }
    }

    fn from_spec(c: &ConnectorSpec) -> Self {
        Self {
            id: c.id.clone(),
            label: c.label.clone(),
            family: c.family,
            mpn: c.mpn.clone(),
            pos: Some(YamlPos2::Array([c.position_mm.x, c.position_mm.y])),
            rotation_deg: c.rotation_deg,
            side: c.side,
            pins: c.pins.clone(),
        }
    }
}

/// Flexible `[x, y]` or `{ x, y }` YAML coordinate helper for `testpoints:`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum YamlPos2 {
    Array([f64; 2]),
    Struct(Vec2),
}

impl YamlPos2 {
    fn to_vec2(&self) -> Vec2 {
        match *self {
            Self::Array([x, y]) => Vec2::new(x, y),
            Self::Struct(v) => v,
        }
    }
}

fn default_yaml_tp_diam() -> f64 {
    1.2
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlTestpoint {
    pub id: String,
    pub net: String,
    #[serde(alias = "position_mm", alias = "position")]
    pub pos: YamlPos2,
    #[serde(default = "default_yaml_tp_diam")]
    pub diameter_mm: f64,
    #[serde(default)]
    pub side: TestpointSide,
    #[serde(default)]
    pub kind: TestpointKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

impl YamlTestpoint {
    fn into_spec(self) -> TestpointSpec {
        TestpointSpec {
            id: self.id,
            net: self.net,
            position_mm: self.pos.to_vec2(),
            diameter_mm: self.diameter_mm.clamp(0.4, 5.0),
            side: self.side,
            kind: self.kind,
            label: self.label,
        }
    }

    fn from_spec(tp: &TestpointSpec) -> Self {
        Self {
            id: tp.id.clone(),
            net: tp.net.clone(),
            pos: YamlPos2::Array([tp.position_mm.x, tp.position_mm.y]),
            diameter_mm: tp.diameter_mm,
            side: tp.side,
            kind: tp.kind,
            label: tp.label.clone(),
        }
    }
}

fn default_version() -> String {
    "v1".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlBoard {
    #[serde(default = "default_board_w")]
    pub width_mm: f64,
    #[serde(default = "default_board_h")]
    pub height_mm: f64,
    #[serde(default = "default_board_t")]
    pub thickness_mm: f64,
    #[serde(default)]
    pub solder_mask: SolderMaskColor,
    #[serde(default)]
    pub style: BoardStyle,
    #[serde(default = "default_layers")]
    pub layers: u32,
    #[serde(default = "default_ambient")]
    pub ambient_temp_c: f64,
    #[serde(default)]
    pub silkscreen: Option<String>,
    #[serde(default)]
    pub gnd_copper_pour: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<KeepoutZone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounting_holes: Vec<MountingHole>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layer_stackup: Vec<BoardLayerSpec>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<BoardCutout>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<CopperZone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub testpoints: Vec<YamlTestpoint>,
}

fn default_board_w() -> f64 {
    92.0
}
fn default_board_h() -> f64 {
    64.0
}
fn default_board_t() -> f64 {
    1.6
}
fn default_layers() -> u32 {
    4
}
fn default_ambient() -> f64 {
    25.0
}

impl Default for YamlBoard {
    fn default() -> Self {
        Self {
            width_mm: default_board_w(),
            height_mm: default_board_h(),
            thickness_mm: default_board_t(),
            solder_mask: SolderMaskColor::MatteObsidian,
            style: BoardStyle::Pcb,
            layers: default_layers(),
            ambient_temp_c: default_ambient(),
            silkscreen: None,
            gnd_copper_pour: false,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ScalarOrString {
    Num(f64),
    Str(String),
}

impl ScalarOrString {
    pub fn to_f64(&self) -> Result<f64, String> {
        match self {
            Self::Num(n) => Ok(*n),
            Self::Str(s) => parse_si_value(s),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlComponent {
    #[serde(rename = "type", default)]
    pub kind: Option<ComponentKind>,
    /// Optional 100-part catalog identifier (e.g. `esp32_c3_mini`, `ao3400a`, `bme280`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_id: Option<String>,
    #[serde(default)]
    pub value: Option<ScalarOrString>,
    #[serde(default)]
    pub frequency: Option<ScalarOrString>,
    #[serde(default)]
    pub duty_cycle: Option<f64>,
    #[serde(default)]
    pub offset: Option<ScalarOrString>,
    #[serde(default)]
    pub waveform: Option<WaveformKind>,
    #[serde(default)]
    pub gain: Option<f64>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub footprint: Option<PackageFootprint>,
    #[serde(default)]
    pub position: Option<[f64; 2]>,
    #[serde(default)]
    pub rotation: Option<f64>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub part_number: Option<String>,
    #[serde(default)]
    pub pins: BTreeMap<String, String>,
    #[serde(default)]
    pub esr: Option<ScalarOrString>,
    #[serde(default)]
    pub tolerance: Option<f64>,
    #[serde(default)]
    pub r_theta_ja: Option<f64>,
    #[serde(default)]
    pub rated_power_w: Option<f64>,
    #[serde(default)]
    pub closed: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
}

fn parse_color_hex_or_name(s: &str) -> ColorRgba {
    match s.trim().to_ascii_lowercase().as_str() {
        "red" | "crimson" => ColorRgba::rgb(1.0, 0.14, 0.12),
        "amber" | "orange" => ColorRgba::rgb(1.0, 0.58, 0.06),
        "green" | "emerald" => ColorRgba::rgb(0.12, 0.96, 0.36),
        "cyan" | "teal" => ColorRgba::rgb(0.08, 0.85, 1.0),
        "blue" => ColorRgba::rgb(0.18, 0.44, 1.0),
        "violet" | "purple" => ColorRgba::rgb(0.75, 0.25, 1.0),
        "white" | "warm_white" => ColorRgba::rgb(1.0, 0.96, 0.88),
        hex if hex.starts_with('#') && hex.len() == 7 => {
            let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(255) as f32 / 255.0;
            let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(140) as f32 / 255.0;
            let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(30) as f32 / 255.0;
            ColorRgba::rgb(r, g, b)
        }
        _ => ColorRgba::rgb(1.0, 0.58, 0.08),
    }
}

/// Resolves exact or LLM-friendly aliased pin names (`anode`->`A`, `gate`->`G`, `pos`->`+`, etc.).
fn resolve_pin_index(comp: &mut Component, raw_pin: &str) -> (Option<usize>, Option<String>) {
    let trimmed = raw_pin.trim();
    if let Some(idx) = comp
        .pins
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(trimmed))
    {
        return (Some(idx), None);
    }
    // A chip with a pin table answers to the names in its data sheet.
    if let Some(idx) = crate::footprints::pin_for_name(comp, trimmed) {
        return (Some(idx), None);
    }

    let lower = trimmed.to_ascii_lowercase();
    let candidates: &[&str] = match lower.as_str() {
        "anode" | "an" => &["A", "+", "1"],
        "cathode" | "cat" | "kathode" => &["K", "-", "2"],
        "gate" => &["G"],
        "drain" => &["D"],
        "source" | "src" => &["S"],
        "base" => &["B"],
        "collector" | "col" => &["C"],
        "emitter" | "em" => &["E"],
        "pos" | "plus" | "v+" | "vcc" | "vdd" | "vout" | "pwm" | "clk" => &["+", "A", "1", "OUT"],
        "neg" | "minus" | "v-" | "gnd" | "vss" | "ref" | "com" => &["-", "K", "2"],
        "in+" | "in_pos" | "noninv" | "non_inverting" | "vp" => &["IN+"],
        "in-" | "in_neg" | "inv" | "inverting" | "vn" => &["IN-"],
        "out" | "output" => &["OUT", "Y", "+"],
        "in" | "input" | "in1" | "p1" | "left" => &["1", "A", "IN+", "+"],
        "in2" | "p2" | "right" => &["2", "B", "IN-", "-"],
        _ => &[],
    };

    for cand in candidates {
        if let Some(idx) = comp
            .pins
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(cand))
        {
            let resolved_name = comp.pins[idx].name.clone();
            return (
                Some(idx),
                Some(format!(
                    "Normalized pin alias '{}.{}' -> '{}.{}'",
                    comp.id, trimmed, comp.id, resolved_name
                )),
            );
        }
    }

    (None, None)
}

fn compile_source_into_component(
    src_id: &str,
    ys: YamlSource,
    pos: Vec2,
) -> Result<Component, YamlCompileError> {
    let lower = ys.kind.trim().to_ascii_lowercase();
    let (kind, waveform) = match lower.as_str() {
        "current" | "current_source" | "idc" => (ComponentKind::CurrentSource, WaveformKind::Dc),
        "clock" | "clk" => (ComponentKind::Clock, WaveformKind::Square),
        "pwm" => (ComponentKind::Clock, WaveformKind::Pwm),
        "pulse" => (ComponentKind::Clock, WaveformKind::Pulse),
        "square" => (ComponentKind::Clock, WaveformKind::Square),
        "sine" | "ac" => (ComponentKind::VoltageSource, WaveformKind::Sine),
        "triangle" | "tri" => (ComponentKind::VoltageSource, WaveformKind::Triangle),
        _ => (ComponentKind::VoltageSource, WaveformKind::Dc),
    };

    let mut comp = make_component(src_id, kind, pos);
    comp.params.waveform = waveform;

    let primary = ys
        .voltage
        .or(ys.amplitude)
        .or(ys.current)
        .or(ys.value);
    if let Some(val) = primary {
        let parsed = val.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
            id: src_id.to_string(),
            message,
        })?;
        comp.params.primary_value = parsed;
        comp.label = format_si(parsed, kind.primary_unit());
    }
    if let Some(freq) = ys.frequency {
        let parsed = freq.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
            id: src_id.to_string(),
            message,
        })?;
        comp.params.secondary_value = parsed;
    }
    if let Some(duty) = ys.duty_cycle {
        comp.params.duty_cycle = duty.clamp(0.01, 0.99);
    }
    if let Some(off) = ys.offset {
        let parsed = off.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
            id: src_id.to_string(),
            message,
        })?;
        comp.params.offset_value = parsed;
    }
    if let Some(rot) = ys.rotation {
        comp.rotation_deg = rot;
    }
    if let Some(lbl) = ys.label {
        comp.label = lbl;
    }
    comp.metadata.insert("declared_in".into(), "sources".into());
    Ok(comp)
}

/// Compiles an OpenCircuit YAML source document into a routed `Circuit` + diagnostics.
pub fn compile_yaml(yaml_source: &str) -> Result<(Circuit, Vec<String>), YamlCompileError> {
    compile_yaml_with_variant(yaml_source, None)
}

/// Compiles an OpenCircuit YAML source document, optionally applying a named assembly `variant`
/// (Do-Not-Populate `dnp` tags + component parameter overrides).
pub fn compile_yaml_with_variant(
    yaml_source: &str,
    variant_name: Option<&str>,
) -> Result<(Circuit, Vec<String>), YamlCompileError> {
    let mut doc: YamlDocument = serde_yaml::from_str(yaml_source)?;
    let mut diagnostics = Vec::new();

    // 0. Expand declarative hierarchical subcircuits (`modules:` + `uses:`) into flat components & nets
    if !doc.uses.is_empty() {
        let modules = doc.modules.clone();
        let uses = std::mem::take(&mut doc.uses);
        for (inst_id, u) in uses {
            let Some(m) = modules.get(&u.module) else {
                let avail: Vec<&str> = modules.keys().map(|k| k.as_str()).collect();
                return Err(YamlCompileError::InvalidComponent {
                    id: inst_id,
                    message: format!(
                        "unknown module '{}' in `uses:` (defined modules: {})",
                        u.module,
                        if avail.is_empty() { "none".into() } else { avail.join(", ") }
                    ),
                });
            };
            let [ox, oy] = u.offset_mm;
            for (local_cid, mut comp) in m.components.clone() {
                if let Some(ov) = u.overrides.get(&local_cid) {
                    if let Some(v) = &ov.value {
                        comp.value = Some(v.clone());
                    }
                    if let Some(col) = &ov.color {
                        comp.color = Some(col.clone());
                    }
                    if let Some(lbl) = &ov.label {
                        comp.label = Some(lbl.clone());
                    }
                    if let Some(pid) = &ov.part_id {
                        comp.part_id = Some(pid.clone());
                    }
                    if let Some(cl) = ov.closed {
                        comp.closed = Some(cl);
                    }
                }
                if let Some([cx, cy]) = comp.position {
                    comp.position = Some([cx + ox, cy + oy]);
                } else {
                    comp.position = Some([ox, oy]);
                }
                let mut rewritten_pins = BTreeMap::new();
                for (pin, lnet) in comp.pins {
                    let mapped = if let Some(parent_net) = u.ports.get(&lnet) {
                        parent_net.clone()
                    } else if lnet.eq_ignore_ascii_case("GND") || lnet == "0" {
                        "GND".to_string()
                    } else {
                        format!("{inst_id}__{lnet}")
                    };
                    rewritten_pins.insert(pin, mapped);
                }
                comp.pins = rewritten_pins;
                comp.metadata.insert("module".into(), u.module.clone());
                comp.metadata.insert("module_instance".into(), inst_id.clone());
                doc.components.insert(format!("{inst_id}_{local_cid}"), comp);
            }
            for (local_net, endpoints) in &m.nets {
                let target_net = if let Some(parent_net) = u.ports.get(local_net) {
                    parent_net.clone()
                } else if local_net.eq_ignore_ascii_case("GND") || local_net == "0" {
                    "GND".to_string()
                } else {
                    format!("{inst_id}__{local_net}")
                };
                let entry = doc.nets.entry(target_net).or_default();
                for ep in endpoints {
                    if let Some((lc, lpin)) = ep.split_once('.') {
                        entry.push(format!("{inst_id}_{lc}.{lpin}"));
                    }
                }
            }
            diagnostics.push(format!(
                "Expanded module instance '{}' ({}): {} components, {} nets",
                inst_id,
                u.module,
                m.components.len(),
                m.nets.len()
            ));
        }
    }

    // 0b. Apply optional named assembly `variant` (DNP exclusions & component overrides)
    let mut active_variant_out: Option<String> = None;
    if let Some(vname) = variant_name.filter(|s| !s.trim().is_empty()) {
        let Some(v) = doc.variants.get(vname).cloned() else {
            let avail: Vec<&str> = doc.variants.keys().map(|k| k.as_str()).collect();
            return Err(YamlCompileError::InvalidComponent {
                id: vname.to_string(),
                message: format!(
                    "unknown assembly variant '{vname}' (defined variants: {})",
                    if avail.is_empty() { "none".into() } else { avail.join(", ") }
                ),
            });
        };
        for (cid, ov) in &v.overrides {
            if let Some(comp) = doc.components.get_mut(cid) {
                if let Some(val) = &ov.value { comp.value = Some(val.clone()); }
                if let Some(col) = &ov.color { comp.color = Some(col.clone()); }
                if let Some(lbl) = &ov.label { comp.label = Some(lbl.clone()); }
                if let Some(pid) = &ov.part_id { comp.part_id = Some(pid.clone()); }
                if let Some(cl) = ov.closed { comp.closed = Some(cl); }
            }
        }
        for dnp_id in &v.dnp {
            if let Some(comp) = doc.components.get_mut(dnp_id) {
                comp.metadata.insert("dnp".into(), "true".into());
                comp.metadata.insert("fault".into(), "open".into());
            } else {
                diagnostics.push(format!("Variant '{vname}': DNP component '{dnp_id}' not found"));
            }
        }
        diagnostics.push(format!(
            "Applied assembly variant '{vname}': {} DNP, {} override(s)",
            v.dnp.len(),
            v.overrides.len()
        ));
        active_variant_out = Some(vname.to_string());
    }

    let circuit_id = doc
        .id
        .unwrap_or_else(|| format!("oc-{}", &uuid::Uuid::new_v4().to_string()[..8]));

    let mut circuit = Circuit::new(circuit_id, doc.name.clone());
    circuit.description = doc.description;

    // Merge top-level `layers:` with `board.layer_stackup:`
    let stackup = if !doc.layers.is_empty() {
        doc.layers
    } else {
        doc.board.layer_stackup
    };
    let effective_layers = if !stackup.is_empty() {
        (stackup.len() as u32).max(doc.board.layers)
    } else {
        doc.board.layers
    };

    let mut merged_zones = doc.board.zones;
    merged_zones.extend(doc.zones);
    let mut merged_testpoints: Vec<TestpointSpec> = doc
        .board
        .testpoints
        .into_iter()
        .chain(doc.testpoints.into_iter())
        .map(YamlTestpoint::into_spec)
        .collect();
    merged_testpoints.sort_by(|a, b| a.id.cmp(&b.id));

    circuit.board = BoardConfig {
        width_mm: doc.board.width_mm,
        height_mm: doc.board.height_mm,
        thickness_mm: doc.board.thickness_mm,
        solder_mask: doc.board.solder_mask,
        layer_count: effective_layers,
        ambient_temp_c: doc.board.ambient_temp_c,
        silkscreen_title: doc
            .board
            .silkscreen
            .unwrap_or_else(|| doc.name.to_ascii_uppercase()),
        gnd_copper_pour: doc.board.gnd_copper_pour,
        style: doc.board.style,
        keepouts: doc.board.keepouts,
        mounting_holes: doc.board.mounting_holes,
        layer_stackup: stackup,
        outline: doc.board.outline,
        cutouts: doc.board.cutouts,
        zones: merged_zones,
        testpoints: merged_testpoints,
    };
    circuit.routing = doc.routing;
    circuit.analyses = doc.analyses.filter(|a| !a.is_empty());
    circuit.connectors = doc.connectors.into_iter().map(YamlConnector::into_spec).collect();
    circuit.connectors.sort_by(|a, b| a.id.cmp(&b.id));
    circuit.harnesses = doc.harnesses;
    circuit.harnesses.sort_by(|a, b| a.id.cmp(&b.id));
    circuit.constraints = doc.constraints;
    circuit.assertions = doc.assertions;
    circuit.active_variant = active_variant_out;
    circuit.net_domains = doc.domains;
    circuit.bridges = doc.bridges;
    circuit.spatial_noise_probes = doc.spatial_noise_probes;

    // Grid auto-placement fallback when position is omitted
    let total = (doc.sources.len() + doc.components.len()).max(1);
    let cols = ((total as f64).sqrt().ceil() as usize).max(1);
    let rows = (total + cols - 1) / cols;

    let auto_pos = |idx: usize, bw: f64, bh: f64| -> Vec2 {
        let col = idx % cols;
        let row = idx / cols;
        let span_x = (bw - 20.0).max(20.0);
        let span_y = (bh - 20.0).max(20.0);
        let x = -span_x * 0.5 + (col as f64 + 0.5) * (span_x / cols as f64);
        let y = -span_y * 0.5 + (row as f64 + 0.5) * (span_y / rows.max(1) as f64);
        Vec2::new(x, y)
    };

    let mut next_idx = 0usize;

    // 1. Compile top-level `sources:` block cleanly
    for (src_id, ys) in doc.sources {
        let pos = if let Some([x, y]) = ys.position {
            Vec2::new(x, y)
        } else {
            auto_pos(next_idx, circuit.board.width_mm, circuit.board.height_mm)
        };
        next_idx += 1;
        let inline_pins = ys.pins.clone();
        let mut comp = compile_source_into_component(&src_id, ys, pos)?;
        for (pin_name, net_name) in inline_pins {
            let (idx_opt, alias_note) = resolve_pin_index(&mut comp, &pin_name);
            if let Some(note) = alias_note {
                diagnostics.push(note);
            }
            if let Some(idx) = idx_opt {
                comp.pins[idx].net_name = net_name;
            } else {
                let valid = crate::footprints::usable_pin_names(&comp);
                diagnostics.push(format!(
                    "Source '{src_id}' has no pin named '{pin_name}' (valid pins: {})",
                    valid.join(", ")
                ));
            }
        }
        circuit.components.push(comp);
    }

    // 2. Compile `components:` (supporting both primitive `type:` and 100-part `part_id:` catalog parts!)
    for (comp_id, yc) in doc.components {
        let pos = if let Some([x, y]) = yc.position {
            Vec2::new(x, y)
        } else {
            auto_pos(next_idx, circuit.board.width_mm, circuit.board.height_mm)
        };
        next_idx += 1;

        let mut comp = if let Some(ref pid) = yc.part_id {
            if let Some(cat_part) = find_catalog_part(pid) {
                let mut c = cat_part.to_opencircuit_component(&comp_id, pos);
                if let Some(explicit_kind) = yc.kind {
                    c.kind = explicit_kind;
                }
                c
            } else if let Some(explicit_kind) = yc.kind {
                diagnostics.push(format!(
                    "Component '{comp_id}': catalog part_id '{pid}' not found; fell back to type '{explicit_kind:?}'"
                ));
                make_component(&comp_id, explicit_kind, pos)
            } else {
                return Err(YamlCompileError::InvalidComponent {
                    id: comp_id,
                    message: format!(
                        "unknown catalog part_id '{pid}' and no fallback 'type' provided (use search_component_catalog to inspect valid part_ids)"
                    ),
                });
            }
        } else if let Some(kind) = yc.kind {
            make_component(&comp_id, kind, pos)
        } else {
            return Err(YamlCompileError::InvalidComponent {
                id: comp_id,
                message: "must specify either 'type' (e.g. resistor, mosfet_n, led) or catalog 'part_id' (e.g. esp32_c3_mini, ao3400a)".into(),
            });
        };

        let effective_kind = comp.kind;
        if let Some(fp) = yc.footprint {
            comp.footprint = fp;
            comp.pins = default_pins_for(effective_kind, fp);
        } else if yc.part_id.is_none() {
            comp.footprint = default_footprint_for(effective_kind);
        }
        if let Some(rot) = yc.rotation {
            comp.rotation_deg = rot;
        }
        if let Some(val) = yc.value {
            let parsed = val.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
                id: comp_id.clone(),
                message,
            })?;
            comp.params.primary_value = parsed;
            if yc.label.is_none() && yc.part_id.is_none() {
                comp.label = format_si(parsed, effective_kind.primary_unit());
            }
        }
        if let Some(freq) = yc.frequency {
            let parsed = freq.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
                id: comp_id.clone(),
                message,
            })?;
            comp.params.secondary_value = parsed;
        }
        if let Some(duty) = yc.duty_cycle {
            comp.params.duty_cycle = duty.clamp(0.01, 0.99);
        }
        if let Some(off) = yc.offset {
            let parsed = off.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
                id: comp_id.clone(),
                message,
            })?;
            comp.params.offset_value = parsed;
        }
        if let Some(wf) = yc.waveform {
            comp.params.waveform = wf;
        }
        if let Some(g) = yc.gain {
            comp.params.gain = g;
        }
        if let Some(color) = yc.color {
            comp.params.emission_color = parse_color_hex_or_name(&color);
        }
        if let Some(label) = yc.label {
            comp.label = label;
        }
        if let Some(pn) = yc.part_number {
            comp.part_number = pn;
        }
        if let Some(esr) = yc.esr {
            comp.params.parasitics.esr_ohms =
                esr.to_f64().map_err(|message| YamlCompileError::InvalidComponent {
                    id: comp_id.clone(),
                    message,
                })?;
        }
        if let Some(tol) = yc.tolerance {
            comp.params.parasitics.tolerance_ratio = tol;
        }
        if let Some(rth) = yc.r_theta_ja {
            comp.params.thermal.r_theta_ja = rth;
        }
        if let Some(rp) = yc.rated_power_w {
            comp.params.thermal.rated_power_w = rp;
        }
        if let Some(closed) = yc.closed {
            comp.params.state_active = closed;
        }
        if !yc.metadata.is_empty() {
            comp.metadata.extend(yc.metadata);
        }
        // The part number and metadata can decide the pads, so this comes after both.
        fit_pins(&mut comp);

        // Inline component pin-to-net bindings (with intelligent alias resolution)
        for (pin_name, net_name) in yc.pins {
            let (idx_opt, alias_note) = resolve_pin_index(&mut comp, &pin_name);
            if let Some(note) = alias_note {
                diagnostics.push(note);
            }
            if let Some(idx) = idx_opt {
                comp.pins[idx].net_name = net_name;
            } else {
                let valid = crate::footprints::usable_pin_names(&comp);
                diagnostics.push(format!(
                    "Component '{comp_id}' has no pin named '{pin_name}' (valid pins: {})",
                    valid.join(", ")
                ));
            }
        }

        circuit.components.push(comp);
    }

    // 3. Apply declarative top-level `nets:` section (with intelligent alias resolution)
    for (net_name, endpoints) in doc.nets {
        for ep in endpoints {
            let Some((comp_id, pin_name)) = ep.split_once('.') else {
                return Err(YamlCompileError::InvalidNet {
                    net: net_name,
                    message: format!("expected 'Component.Pin' format, got '{ep}'"),
                });
            };
            if let Some(comp) = circuit.component_mut(comp_id) {
                let (idx_opt, alias_note) = resolve_pin_index(comp, pin_name);
                if let Some(note) = alias_note {
                    diagnostics.push(note);
                }
                if let Some(idx) = idx_opt {
                    comp.pins[idx].net_name = net_name.clone();
                } else {
                    let valid = crate::footprints::usable_pin_names(&comp);
                    diagnostics.push(format!(
                        "Net '{net_name}': pin '{pin_name}' not found on '{comp_id}' (valid pins: {})",
                        valid.join(", ")
                    ));
                }
            } else {
                diagnostics.push(format!(
                    "Net '{net_name}': component '{comp_id}' not found"
                ));
            }
        }
    }

    crate::canonical::stamp_durable_entity_ids(&mut circuit);
    let routing = autoroute_board(&mut circuit);
    if circuit.routing.auto_route {
        diagnostics.extend(routing.open.iter().map(|o| format!("Not routed: {o}")));
    }
    Ok((circuit, diagnostics))
}

/// Exports a `Circuit` cleanly into human-readable OpenCircuit YAML DSL.
pub fn export_yaml(circuit: &Circuit) -> Result<String, serde_yaml::Error> {
    let mut components = BTreeMap::new();
    for c in &circuit.components {
        let mut pin_map = BTreeMap::new();
        for p in &c.pins {
            if !p.net_name.is_empty() {
                pin_map.insert(p.name.clone(), p.net_name.clone());
            }
        }
        let color_hex = if c.kind == ComponentKind::Led {
            Some(format!(
                "#{:02x}{:02x}{:02x}",
                (c.params.emission_color.r.clamp(0.0, 1.0) * 255.0) as u8,
                (c.params.emission_color.g.clamp(0.0, 1.0) * 255.0) as u8,
                (c.params.emission_color.b.clamp(0.0, 1.0) * 255.0) as u8,
            ))
        } else {
            None
        };

        components.insert(
            c.id.clone(),
            YamlComponent {
                kind: Some(c.kind),
                part_id: c.metadata.get("catalog_id").cloned(),
                value: Some(ScalarOrString::Str(format_si(
                    c.params.primary_value,
                    c.kind.primary_unit(),
                ))),
                frequency: if c.params.secondary_value > 0.0
                    && matches!(
                        c.kind,
                        ComponentKind::VoltageSource
                            | ComponentKind::CurrentSource
                            | ComponentKind::Clock
                    ) {
                    Some(ScalarOrString::Str(format_si(
                        c.params.secondary_value,
                        "Hz",
                    )))
                } else {
                    None
                },
                duty_cycle: if matches!(
                    c.params.waveform,
                    WaveformKind::Pwm | WaveformKind::Pulse
                ) {
                    Some(c.params.duty_cycle)
                } else {
                    None
                },
                offset: if c.params.offset_value.abs() > 1e-12 {
                    Some(ScalarOrString::Num(c.params.offset_value))
                } else {
                    None
                },
                waveform: if c.params.waveform != WaveformKind::Dc {
                    Some(c.params.waveform)
                } else {
                    None
                },
                gain: if matches!(
                    c.kind,
                    ComponentKind::MosfetN
                        | ComponentKind::MosfetP
                        | ComponentKind::BjtNpn
                        | ComponentKind::OpAmp
                ) {
                    Some(c.params.gain)
                } else {
                    None
                },
                color: color_hex,
                footprint: Some(c.footprint),
                position: Some([c.position_mm.x, c.position_mm.y]),
                rotation: if c.rotation_deg.abs() > 1e-6 {
                    Some(c.rotation_deg)
                } else {
                    None
                },
                label: Some(c.label.clone()),
                part_number: Some(c.part_number.clone()),
                pins: pin_map,
                esr: if c.params.parasitics.esr_ohms > 0.0 {
                    Some(ScalarOrString::Num(c.params.parasitics.esr_ohms))
                } else {
                    None
                },
                tolerance: Some(c.params.parasitics.tolerance_ratio),
                r_theta_ja: Some(c.params.thermal.r_theta_ja),
                rated_power_w: Some(c.params.thermal.rated_power_w),
                closed: if c.kind == ComponentKind::Switch {
                    Some(c.params.state_active)
                } else {
                    None
                },
                metadata: c.metadata.clone(),
            },
        );
    }

    let mut nets = BTreeMap::new();
    for n in &circuit.nets {
        nets.insert(n.name.clone(), n.connections.clone());
    }

    let doc = YamlDocument {
        opencircuit: "v1".into(),
        id: Some(circuit.id.clone()),
        name: circuit.name.clone(),
        description: circuit.description.clone(),
        board: YamlBoard {
            width_mm: circuit.board.width_mm,
            height_mm: circuit.board.height_mm,
            thickness_mm: circuit.board.thickness_mm,
            solder_mask: circuit.board.solder_mask,
            style: circuit.board.style,
            layers: circuit.board.layer_count,
            ambient_temp_c: circuit.board.ambient_temp_c,
            silkscreen: Some(circuit.board.silkscreen_title.clone()),
            gnd_copper_pour: circuit.board.gnd_copper_pour,
            keepouts: circuit.board.keepouts.clone(),
            mounting_holes: circuit.board.mounting_holes.clone(),
            layer_stackup: Vec::new(),
            outline: circuit.board.outline.clone(),
            cutouts: circuit.board.cutouts.clone(),
            zones: Vec::new(),
            testpoints: Vec::new(),
        },
        layers: circuit.board.layer_stackup.clone(),
        modules: BTreeMap::new(),
        uses: BTreeMap::new(),
        sources: BTreeMap::new(),
        components,
        nets,
        routing: circuit.routing.clone(),
        constraints: circuit.constraints.clone(),
        variants: BTreeMap::new(),
        assertions: circuit.assertions.clone(),
        domains: circuit.net_domains.clone(),
        bridges: circuit.bridges.clone(),
        zones: circuit.board.zones.clone(),
        testpoints: circuit
            .board
            .testpoints
            .iter()
            .map(YamlTestpoint::from_spec)
            .collect(),
        analyses: circuit.analyses.clone(),
        connectors: circuit.connectors.iter().map(YamlConnector::from_spec).collect(),
        harnesses: circuit.harnesses.clone(),
        spatial_noise_probes: circuit.spatial_noise_probes.clone(),
    };

    serde_yaml::to_string(&doc)
}

#[cfg(test)]
mod yaml_roundtrip_tests {
    use super::*;

    #[test]
    fn yaml_roundtrip_preserves_keepouts_mounting_and_noise() {
        let mut c = crate::presets::load_preset("mosfet_led_driver").unwrap();
        c.board.add_corner_mounting_holes("M3");
        c.board.keepouts.push(KeepoutZone {
            id: "KO1".into(),
            label: "2.4GHz BLE Antenna".into(),
            kind: KeepoutKind::RfAntenna,
            center_mm: Vec2::new(34.0, -20.0),
            width_mm: 14.0,
            height_mm: 10.0,
        });
        c.spatial_noise_probes.push(SpatialNoiseSource {
            id: "EMI1".into(),
            label: "Buck EMI".into(),
            kind: NoiseSourceKind::EmiRadiator,
            position_mm: Vec2::new(4.0, -6.0),
            radius_mm: 12.0,
            amplitude_v: 0.45,
            frequency_hz: 240_000.0,
            enabled: true,
        });

        let yaml = export_yaml(&c).unwrap();
        let (rebuilt, _diag) = compile_yaml(&yaml).unwrap();
        assert_eq!(rebuilt.board.mounting_holes.len(), 4);
        assert_eq!(rebuilt.board.keepouts.len(), 1);
        assert_eq!(rebuilt.board.keepouts[0].kind, KeepoutKind::RfAntenna);
        assert_eq!(rebuilt.spatial_noise_probes.len(), 1);
        assert_eq!(rebuilt.spatial_noise_probes[0].id, "EMI1");
    }

    #[test]
    fn extended_spec_supports_sources_layers_routing_rules_catalog_parts_and_pin_aliases() {
        let yaml = r#"
opencircuit: v1
id: llm_rf_driver_v1
name: "LLM Multi-Layer ESP32 PWM Driver"
board:
  width_mm: 100
  height_mm: 68
  layers: 4
  style: pcb
  solder_mask: matte_obsidian
  gnd_copper_pour: true
  keepouts:
    - id: KO1
      label: "2.4GHz BLE Antenna"
      kind: rf_antenna
      center_mm: { x: 38, y: -22 }
      width_mm: 14
      height_mm: 10
layers:
  - { name: top, role: signal, copper_oz: 1.0, dielectric_mm: 0.2 }
  - { name: inner1, role: ground_plane, net: GND, copper_oz: 1.0 }
  - { name: inner2, role: power_plane, net: V12, copper_oz: 1.0 }
  - { name: bottom, role: signal, copper_oz: 1.0 }
sources:
  V1:
    kind: dc
    voltage: 12V
    position: [-36, 14]
  PWM1:
    kind: pwm
    amplitude: 3.3V
    frequency: 15kHz
    duty_cycle: 0.5
    position: [-36, -14]
components:
  U1:
    part_id: esp32_c3_mini
    position: [-14, -14]
  R1:
    type: resistor
    value: 220ohm
    position: [-2, -10]
  Q1:
    part_id: ao3400a
    position: [12, 0]
  R2:
    type: resistor
    value: 180ohm
    position: [12, 16]
  LED1:
    type: led
    value: 2.1V
    color: cyan
    position: [26, 16]
nets:
  V12: [V1.pos, R2.1]
  GATE_SIG: [PWM1.+, R1.1]
  MOS_GATE: [R1.2, Q1.gate]
  LED_A: [R2.2, LED1.anode]
  MOS_DRAIN: [LED1.cathode, Q1.drain]
  GND: [V1.neg, PWM1.-, Q1.source, U1.-]
routing:
  strategy: octilinear
  auto_route: true
  avoid_keepouts: true
  default_signal_width_mm: 0.42
  default_power_width_mm: 0.95
  net_rules:
    V12: { layer: inner2, width_mm: 1.15, class: power, via_stitch: true }
    MOS_GATE: { layer: top, width_mm: 0.35, impedance_ohms: 50, clearance_mm: 0.4 }
  diff_pairs:
    - { name: RF_BUS, pos: GATE_SIG, neg: MOS_GATE, target_zdiff_ohms: 90, spacing_mm: 0.2, width_mm: 0.30, layer: top }
  explicit_traces:
    - { net: MOS_DRAIN, layer: top, width_mm: 1.05, points: [[26, 16], [18, 16], [12, 0]] }
  explicit_vias:
    - { net_name: GND, position_mm: { x: 0, y: 0 }, outer_diameter_mm: 1.1, drill_diameter_mm: 0.5 }
"#;
        let (circuit, diag) = compile_yaml(yaml).expect("extended spec should compile cleanly");
        assert_eq!(circuit.board.layer_stackup.len(), 4);
        assert_eq!(circuit.components.len(), 7); // 2 sources + 5 components
        // Pin alias normalization produced helpful diagnostics for pos/neg/gate/anode/cathode/drain/source
        assert!(diag.iter().any(|d| d.contains("Normalized pin alias")));
        // Catalog part_id resolved AO3400A and ESP32-C3-MINI
        let q1 = circuit.component("Q1").unwrap();
        assert_eq!(q1.part_number, "AO3400A");
        // V12 routed on Inner2 with exact 1.15mm width from net_rules
        let v12_trace = circuit.traces.iter().find(|t| t.net_name == "V12").expect("V12 trace");
        assert_eq!(v12_trace.layer, CopperLayer::Inner2);
        assert!((v12_trace.width_mm - 1.15).abs() < 1e-6);
        // GND routed on Inner1 from layer_stackup ground_plane net binding, besides the stubs from its pads
        assert!(circuit.traces.iter().any(|t| t.net_name == "GND" && t.layer == CopperLayer::Inner1), "GND trace");
        // Explicit trace MOS_DRAIN preserved verbatim (width 1.05mm, 3 points)
        let drain_trace = circuit.traces.iter().find(|t| t.net_name == "MOS_DRAIN").expect("MOS_DRAIN explicit trace");
        assert!((drain_trace.width_mm - 1.05).abs() < 1e-6);
        assert_eq!(drain_trace.points_mm.len(), 3);
        // Explicit via preserved
        assert!(circuit.vias.iter().any(|v| v.net_name == "GND" && v.position_mm.x == 0.0 && v.position_mm.y == 0.0));

        // Round-trip export -> compile preserves layers + routing rules + explicit traces/vias
        let exported = export_yaml(&circuit).unwrap();
        let (rebuilt, _) = compile_yaml(&exported).unwrap();
        assert_eq!(rebuilt.board.layer_stackup.len(), 4);
        assert_eq!(rebuilt.routing.net_rules.len(), 2);
        assert_eq!(rebuilt.routing.diff_pairs.len(), 1);
        assert_eq!(rebuilt.routing.explicit_traces.len(), 1);
        assert_eq!(rebuilt.routing.explicit_vias.len(), 1);
    }

    #[test]
    fn hierarchical_modules_and_uses_expand_with_overrides_and_port_wiring() {
        let yaml = r#"
opencircuit: v1
id: dual_channel_driver
name: "Dual-Channel Modular LED Driver"
board:
  width_mm: 110
  height_mm: 72
  layers: 4
sources:
  V1: { kind: dc, voltage: 12V, position: [-42, 0] }
  PWM1: { kind: pwm, amplitude: 3.3V, frequency: 10kHz, duty_cycle: 0.5, position: [-42, -18] }
modules:
  led_stage:
    description: "Reusable low-side MOSFET LED driver channel"
    ports: [VIN, CTRL, GND]
    components:
      RG: { type: resistor, value: 220ohm, position: [0, -6] }
      Q1: { part_id: ao3400a, position: [12, 0] }
      RL: { type: resistor, value: 220ohm, position: [12, 12] }
      D1: { type: led, value: 2.1V, color: emerald, position: [24, 12] }
    nets:
      CTRL: [RG.1]
      GATE: [RG.2, Q1.gate]
      VIN: [RL.1]
      ANODE: [RL.2, D1.anode]
      DRAIN: [D1.cathode, Q1.drain]
      GND: [Q1.source]
uses:
  CH1:
    module: led_stage
    offset_mm: [-12, -14]
    ports: { VIN: V12, CTRL: PWM_BUS, GND: GND }
    overrides:
      RL: { value: 180ohm }
      D1: { color: cyan }
  CH2:
    module: led_stage
    offset_mm: [-12, 14]
    ports: { VIN: V12, CTRL: PWM_BUS, GND: GND }
    overrides:
      RL: { value: 330ohm }
      D1: { color: amber }
nets:
  V12: [V1.+]
  PWM_BUS: [PWM1.+]
  GND: [V1.-, PWM1.-]
"#;
        let (circuit, diag) = compile_yaml(yaml).expect("hierarchical yaml should compile");
        assert_eq!(circuit.components.len(), 10);
        assert!(diag.iter().any(|d| d.contains("Expanded module instance 'CH1'")));
        assert!(diag.iter().any(|d| d.contains("Expanded module instance 'CH2'")));
        let ch1_rl = circuit.component("CH1_RL").expect("CH1_RL");
        let ch2_rl = circuit.component("CH2_RL").expect("CH2_RL");
        assert!((ch1_rl.params.primary_value - 180.0).abs() < 1e-6);
        assert!((ch2_rl.params.primary_value - 330.0).abs() < 1e-6);
        assert_eq!(ch1_rl.position_mm.y, -2.0);
        assert_eq!(ch2_rl.position_mm.y, 26.0);
        assert!(circuit.nets.iter().any(|n| n.name == "CH1__ANODE"));
        assert!(circuit.nets.iter().any(|n| n.name == "CH2__ANODE"));
        let v12 = circuit.nets.iter().find(|n| n.name == "V12").expect("V12 net");
        assert!(v12.connections.iter().any(|c| c == "CH1_RL.1"));
        assert!(v12.connections.iter().any(|c| c == "CH2_RL.1"));
    }

    #[test]
    fn assertions_constraints_and_assembly_variants_compile_and_filter_bom_cpl() {
        let yaml = r#"
opencircuit: v1
id: variant_tdd_board
name: "Variant & Hardware TDD Spec Test"
constraints:
  fab_profile: jlcpcb_4l_standard
  min_trace_width_mm: 0.15
  waivers:
    - { code: DRC-102, target: LED_DBG, reason: "Edge-mounted status indicator", reviewer: "hw-lead" }
sources:
  V1: { kind: dc, voltage: 12V, position: [-28, 0] }
components:
  R1: { type: resistor, value: 10kohm, position: [-4, 8] }
  R2: { type: resistor, value: 10kohm, position: [14, -8] }
  R_DBG: { type: resistor, value: 470ohm, position: [24, 14] }
  LED_DBG: { type: led, value: 2.0V, color: emerald, position: [36, 14] }
nets:
  VIN: [V1.+, R1.1, R_DBG.1]
  VOUT: [R1.2, R2.1]
  DBG_A: [R_DBG.2, LED_DBG.A]
  GND: [V1.-, R2.2, LED_DBG.K]
variants:
  production:
    description: "Production SKU omitting debug LED"
    dnp: [R_DBG, LED_DBG]
    overrides:
      R2: { value: 20kohm }
assertions:
  - { id: drc_zero, kind: drc_clean, max_errors: 0 }
  - { id: vout_check, kind: net_voltage, net: VOUT, target_v: 8.0, tolerance_pct: 2.0 }
"#;
        let (circuit, diag) = compile_yaml_with_variant(yaml, Some("production")).expect("variant compile");
        assert_eq!(circuit.active_variant.as_deref(), Some("production"));
        assert!(diag.iter().any(|d| d.contains("Applied assembly variant 'production'")));
        // R2 value overridden to 20kohm
        assert!((circuit.component("R2").unwrap().params.primary_value - 20_000.0).abs() < 1e-6);
        // DNP parts remain on copper but are excluded from fitted BOM & CPL
        assert_eq!(circuit.components.len(), 5);
        let bom = crate::export::generate_bom(&circuit);
        assert_eq!(bom.total_components, 3); // V1 + R1 + R2 fitted; R_DBG + LED_DBG excluded
        let cpl = crate::cam::export_pick_and_place_csv(&circuit);
        assert!(!cpl.contains("LED_DBG") && !cpl.contains("R_DBG"));
        assert!(cpl.contains("R1") && cpl.contains("R2"));
        // Constraints + assertions preserved
        assert_eq!(circuit.constraints.as_ref().unwrap().fab_profile.as_deref(), Some("jlcpcb_4l_standard"));
        assert_eq!(circuit.assertions.len(), 2);
    }

    #[test]
    fn domains_bridges_custom_outline_cutouts_and_zones_roundtrip() {
        let yaml = r#"
opencircuit: v1
id: mixed_signal_island_pcb
name: "Mixed-Signal Isolated PCB"
board:
  width_mm: 100
  height_mm: 64
  layers: 4
  outline: [[-50, -32], [50, -32], [50, 22], [40, 32], [-50, 32]]
  cutouts:
    - id: HV_SLOT1
      label: "Analog/Digital Isolation Slot"
      center_mm: { x: 0, y: -22 }
      width_mm: 12
      height_mm: 2.5
      plated: false
zones:
  - id: Z_AGND
    net: GND
    layer: inner1
    outline: [[-42, -24], [-8, -24], [-8, 24], [-42, 24]]
    clearance_mm: 0.3
    thermal_spokes: true
    priority: 1
domains:
  SENSE_ANALOG: { kind: analog, voltage_nom_v: 3.3 }
  DIG_CTRL: { kind: digital, voltage_nom_v: 3.3, width_bits: 1, clock_domain: SYS_CLK }
  V3V3: { kind: power, voltage_nom_v: 3.3 }
bridges:
  - id: BR_ADC1
    kind: schmitt_comparator
    from_net: SENSE_ANALOG
    to_net: DIG_CTRL
    v_il_v: 0.9
    v_ih_v: 2.1
    hysteresis_v: 0.4
    sample_period_ns: 20
sources:
  V1: { kind: dc, voltage: 3.3V, position: [-32, 0] }
components:
  R1: { type: resistor, value: 10kohm, position: [-14, 10] }
  R2: { type: resistor, value: 10kohm, position: [14, 10] }
nets:
  V3V3: [V1.+, R1.1]
  SENSE_ANALOG: [R1.2, R2.1]
  DIG_CTRL: [R2.2]
  GND: [V1.-]
"#;
        let (circuit, _diag) = compile_yaml(yaml).expect("pillar 4+6 yaml compiles");
        assert_eq!(circuit.board.outline.len(), 5);
        assert_eq!(circuit.board.cutouts.len(), 1);
        assert_eq!(circuit.board.zones.len(), 1);
        assert_eq!(circuit.net_domains.len(), 3);
        assert_eq!(circuit.bridges.len(), 1);

        let exported = export_yaml(&circuit).expect("export yaml");
        let (rebuilt, _) = compile_yaml(&exported).expect("re-compile exported yaml");
        assert_eq!(rebuilt.board.outline.len(), 5);
        assert_eq!(rebuilt.board.cutouts.len(), 1);
        assert_eq!(rebuilt.board.zones.len(), 1);
        assert_eq!(rebuilt.net_domains.len(), 3);
        assert_eq!(rebuilt.bridges.len(), 1);
    }
}

use crate::autorouter::autoroute_board;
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
    #[serde(default)]
    pub components: BTreeMap<String, YamlComponent>,
    #[serde(default)]
    pub nets: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spatial_noise_probes: Vec<SpatialNoiseSource>,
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
    #[serde(rename = "type")]
    pub kind: ComponentKind,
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

/// Compiles an OpenCircuit YAML source document into a routed `Circuit` + diagnostics.
pub fn compile_yaml(yaml_source: &str) -> Result<(Circuit, Vec<String>), YamlCompileError> {
    let doc: YamlDocument = serde_yaml::from_str(yaml_source)?;
    let mut diagnostics = Vec::new();

    let circuit_id = doc
        .id
        .unwrap_or_else(|| format!("oc-{}", &uuid::Uuid::new_v4().to_string()[..8]));

    let mut circuit = Circuit::new(circuit_id, doc.name.clone());
    circuit.description = doc.description;
    circuit.board = BoardConfig {
        width_mm: doc.board.width_mm,
        height_mm: doc.board.height_mm,
        thickness_mm: doc.board.thickness_mm,
        solder_mask: doc.board.solder_mask,
        layer_count: doc.board.layers,
        ambient_temp_c: doc.board.ambient_temp_c,
        silkscreen_title: doc
            .board
            .silkscreen
            .unwrap_or_else(|| doc.name.to_ascii_uppercase()),
        gnd_copper_pour: doc.board.gnd_copper_pour,
        style: doc.board.style,
        keepouts: doc.board.keepouts,
        mounting_holes: doc.board.mounting_holes,
    };
    circuit.spatial_noise_probes = doc.spatial_noise_probes;

    // Grid auto-placement fallback when position is omitted
    let total = doc.components.len().max(1);
    let cols = ((total as f64).sqrt().ceil() as usize).max(1);

    for (idx, (comp_id, yc)) in doc.components.into_iter().enumerate() {
        let pos = if let Some([x, y]) = yc.position {
            Vec2::new(x, y)
        } else {
            let col = idx % cols;
            let row = idx / cols;
            let span_x = (circuit.board.width_mm - 20.0).max(20.0);
            let span_y = (circuit.board.height_mm - 20.0).max(20.0);
            let x = -span_x * 0.5 + (col as f64 + 0.5) * (span_x / cols as f64);
            let rows = (total + cols - 1) / cols;
            let y = -span_y * 0.5 + (row as f64 + 0.5) * (span_y / rows.max(1) as f64);
            Vec2::new(x, y)
        };

        let mut comp = make_component(&comp_id, yc.kind, pos);
        if let Some(fp) = yc.footprint {
            comp.footprint = fp;
            comp.pins = default_pins_for(yc.kind, fp);
        } else {
            comp.footprint = default_footprint_for(yc.kind);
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
            if yc.label.is_none() {
                comp.label = format_si(parsed, yc.kind.primary_unit());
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

        // Inline component pin-to-net bindings
        for (pin_name, net_name) in yc.pins {
            if let Some(pin) = comp
                .pins
                .iter_mut()
                .find(|p| p.name.eq_ignore_ascii_case(&pin_name))
            {
                pin.net_name = net_name;
            } else {
                diagnostics.push(format!(
                    "Component '{comp_id}' has no pin named '{pin_name}' (ignored)"
                ));
            }
        }

        circuit.components.push(comp);
    }

    // Apply declarative top-level nets section
    for (net_name, endpoints) in doc.nets {
        for ep in endpoints {
            let Some((comp_id, pin_name)) = ep.split_once('.') else {
                return Err(YamlCompileError::InvalidNet {
                    net: net_name,
                    message: format!("expected 'Component.Pin' format, got '{ep}'"),
                });
            };
            if let Some(comp) = circuit.component_mut(comp_id) {
                if let Some(pin) = comp
                    .pins
                    .iter_mut()
                    .find(|p| p.name.eq_ignore_ascii_case(pin_name))
                {
                    pin.net_name = net_name.clone();
                } else {
                    diagnostics.push(format!(
                        "Net '{net_name}': pin '{pin_name}' not found on component '{comp_id}'"
                    ));
                }
            } else {
                diagnostics.push(format!(
                    "Net '{net_name}': component '{comp_id}' not found"
                ));
            }
        }
    }

    autoroute_board(&mut circuit);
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
                kind: c.kind,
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
        },
        components,
        nets,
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
}

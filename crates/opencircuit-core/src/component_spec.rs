//! Declarative OpenCircuit Component Specification (`ocspec/v1`) Schema, Validator & Converter
//!
//! Enables defining ANY real-world electronic component cleanly in YAML or JSON, strictly
//! validating all electrical, thermal, tolerance, pinout, and physical geometry properties
//! against the OpenCircuit `ocspec/v1` specification, and compiling validated specs directly
//! into simulatable, routable, parametrically 3D-rendered OpenCircuit `Component` instances.

use crate::catalog::{CatalogPart, CatalogPin, DatasheetSpecs};
use crate::footprints::{fit_pins, Land, LANDS_KEY, PINOUT_KEY};
use crate::library::{default_pins_for as footprint_pins_for, make_component};
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

fn default_ocspec_version() -> String {
    "v1".to_string()
}

fn default_lifecycle() -> String {
    "Active".to_string()
}

fn default_true() -> bool {
    true
}

fn default_one_f64() -> f64 {
    1.0
}

fn default_half_f64() -> f64 {
    0.5
}

fn default_distribution() -> String {
    "gaussian_3sigma".to_string()
}

fn default_body_color() -> String {
    "#1c2028".to_string()
}

fn default_pin_pitch() -> f64 {
    1.27
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpecBodyStyle {
    /// Wireless / RF module with carrier PCB, brushed-nickel EMI shield can, gold antenna & castellated edge pads (e.g. ESP32-WROOM, nRF52840).
    IcModuleRf,
    /// Molded epoxy / ceramic QFN, LQFP, SOIC, or DIP integrated circuit with parametric dimensions & perimeter pins.
    #[default]
    IcPackage,
    /// Surface-mount chip passive (0603 / 0805 / 1206 / 2512) with metallic solder end-caps.
    SmdChip,
    /// Radial cylindrical electrolytic / bulk can with vented aluminum crown.
    RadialCan,
    /// Vertical power semiconductor package with brushed aluminum heatsink tab (TO-220 / D2PAK).
    PowerTabTo220,
    /// Optical dome LED / photodiode package with HDR emissive die.
    LedDome,
    /// Axial through-hole tubular body with bent wire leads.
    AxialBody,
    /// Shielded ferrite power inductor / drum choke.
    ShieldedInductor,
    /// Industrial screw terminal block / power receptacle.
    TerminalBlock,
    /// Custom parametric enclosure / sensor housing block.
    CustomBox,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecSimulationModel {
    pub kind: ComponentKind,
    pub primary_value: f64,
    #[serde(default)]
    pub secondary_value: f64,
    #[serde(default = "default_one_f64")]
    pub gain: f64,
    #[serde(default = "default_half_f64")]
    pub duty_cycle: f64,
    #[serde(default)]
    pub waveform: WaveformKind,
    #[serde(default)]
    pub esr_ohms: f64,
    #[serde(default)]
    pub esl_nh: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emission_color: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecRatings {
    pub v_supply_min_v: f64,
    pub v_supply_nom_v: f64,
    pub v_supply_max_v: f64,
    pub v_abs_max_v: f64,
    pub i_max_a: f64,
    pub p_max_w: f64,
    pub temp_min_c: f64,
    pub temp_max_c: f64,
    pub r_theta_ja_c_w: f64,
    pub esd_hbm_kv: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecTolerances {
    pub tolerance_pct: f64,
    pub tempco_ppm: f64,
    #[serde(default = "default_distribution")]
    pub distribution: String,
    #[serde(default)]
    pub technology: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecPackage {
    pub name: String,
    pub footprint: PackageFootprint,
    #[serde(default)]
    pub body_style: SpecBodyStyle,
    /// Parametric physical body dimensions `[length_x_mm, width_z_mm, height_y_mm]`.
    pub dimensions_mm: [f64; 3],
    #[serde(default = "default_body_color")]
    pub body_color_hex: String,
    #[serde(default)]
    pub has_rf_shield: bool,
    #[serde(default = "default_pin_pitch")]
    pub pin_pitch_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecPin {
    pub number: u32,
    pub name: String,
    pub pin_type: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sim_pin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_pos_mm: Option<[f64; 2]>,
}

/// Logical symbol unit within a multi-unit component (`ocspec: v2`, e.g. Dual Op-Amp Unit A / Unit B / Supply).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecSymbolUnit {
    pub unit_id: String,
    #[serde(default)]
    pub name: String,
    pub pins: Vec<String>,
}

/// Physical PCB copper pad shape for an explicit padstack (`ocspec: v2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpecPadShape {
    #[default]
    Rect,
    Round,
    Oval,
    RoundRect,
    ThermalExposed,
}

fn default_mask_exp() -> f64 {
    0.05
}

fn default_paste_ratio() -> f64 {
    0.85
}

/// Explicit physical PCB padstack geometry (`ocspec: v2`, supporting SMD, THT drills, and QFN exposed thermal pads).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecPadstack {
    pub pad_id: String,
    #[serde(default)]
    pub shape: SpecPadShape,
    /// `[width_mm, height_mm]`
    pub size_mm: [f64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_mm: Option<f64>,
    #[serde(default)]
    pub pos_mm: [f64; 2],
    #[serde(default = "default_mask_exp")]
    pub solder_mask_expansion_mm: f64,
    #[serde(default = "default_paste_ratio")]
    pub paste_ratio: f64,
}

impl SpecPadstack {
    fn land(&self) -> Land {
        let [w, h] = self.size_mm;
        let narrow = w.min(h);
        Land {
            number: self.pad_id.clone(),
            at_mm: Vec2::new(self.pos_mm[0], self.pos_mm[1]),
            size_mm: Vec2::new(w, h),
            corner_mm: match self.shape {
                SpecPadShape::Rect | SpecPadShape::ThermalExposed => 0.0,
                SpecPadShape::Round | SpecPadShape::Oval => narrow * 0.5,
                SpecPadShape::RoundRect => (narrow * 0.25).min(0.25),
            },
            drill_mm: self.drill_mm,
            slot_mm: None,
            // Openings of about 1.5 mm where the pad under a chip gets less solder than its whole area.
            paste_windows: match self.shape {
                SpecPadShape::ThermalExposed if self.paste_ratio < 0.9 => {
                    let count = |side: f64| (side / 1.5).ceil().clamp(1.0, 8.0) as u8;
                    (count(w), count(h))
                }
                _ => (1, 1),
            },
        }
    }
}

/// Complete declarative OpenCircuit Component Specification (`ocspec/v1` & `ocspec/v2`) serializable in YAML & JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentSpec {
    #[serde(default = "default_ocspec_version")]
    pub ocspec: String,
    pub part_id: String,
    pub mpn: String,
    pub manufacturer: String,
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_lifecycle")]
    pub lifecycle: String,
    #[serde(default = "default_true")]
    pub rohs_compliant: bool,
    #[serde(default)]
    pub lcsc_part: String,
    #[serde(default)]
    pub unit_price_usd: f64,
    #[serde(default)]
    pub datasheet_url: String,
    pub simulation: SpecSimulationModel,
    pub ratings: SpecRatings,
    pub tolerances: SpecTolerances,
    pub package: SpecPackage,
    pub pins: Vec<SpecPin>,
    /// Multi-unit logical symbol partitions (`ocspec: v2`, e.g. Unit A / Unit B / PWR).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbol_units: Vec<SpecSymbolUnit>,
    /// Explicit logical pin name -> physical pad_id map (`ocspec: v2`) preventing footprint swap net corruption.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pin_to_pad: BTreeMap<String, String>,
    /// Explicit physical padstack definitions (`ocspec: v2`), including exposed thermal pads (`EP`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub padstacks: Vec<SpecPadstack>,
    #[serde(default)]
    pub key_specs: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecIssueSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecValidationIssue {
    pub severity: SpecIssueSeverity,
    pub field: String,
    pub message: String,
    pub remediation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpecValidationReport {
    pub valid: bool,
    pub compliance_score_pct: u8,
    pub checks_passed: usize,
    pub checks_total: usize,
    pub issues: Vec<SpecValidationIssue>,
}

pub fn parse_hex_rgb(hex: &str) -> Option<[f32; 3]> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()? as f32 / 255.0;
    let g = u8::from_str_radix(&s[2..4], 16).ok()? as f32 / 255.0;
    let b = u8::from_str_radix(&s[4..6], 16).ok()? as f32 / 255.0;
    Some([r, g, b])
}

fn color_to_hex(c: ColorRgba) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Infers realistic parametric package dimensions `[length_x, width_z, height_y]` & 3D body style.
pub fn infer_package_geometry(
    pkg_name: &str,
    footprint: PackageFootprint,
    kind: ComponentKind,
    cat: &str,
) -> (SpecBodyStyle, [f64; 3], String, bool, f64) {
    let low = pkg_name.to_ascii_lowercase();
    let is_rf_mod = low.contains("module")
        || (cat == "MCUs & Wireless" && (low.contains("38p") || low.contains("41p") || low.contains("53p")));
    if is_rf_mod {
        let dims = if low.contains("13") {
            [13.2, 16.6, 2.4]
        } else {
            [16.0, 21.0, 3.0]
        };
        return (SpecBodyStyle::IcModuleRf, dims, "#1b2029".into(), true, 1.27);
    }

    match footprint {
        PackageFootprint::Qfp32 => {
            let dims = if low.contains("qfn-56") || low.contains("7×7") {
                [7.0, 7.0, 1.1]
            } else if low.contains("qfn-24") || low.contains("4×4") {
                [5.0, 5.0, 1.0]
            } else if low.contains("lqfp-64") {
                [10.0, 10.0, 1.6]
            } else {
                [9.0, 9.0, 1.5]
            };
            (SpecBodyStyle::IcPackage, dims, "#1a1d24".into(), false, 0.8)
        }
        PackageFootprint::Soic8 => {
            let dims = if low.contains("soic-14") || low.contains("soic-16") {
                [6.0, 9.8, 1.75]
            } else if low.contains("lga") || low.contains("2.5×2.5") {
                [4.2, 4.2, 1.05]
            } else {
                [5.0, 6.2, 1.7]
            };
            let color = if cat == "Sensors & MEMS" { "#8c939e" } else { "#1b1e25" };
            (SpecBodyStyle::IcPackage, dims, color.into(), false, 1.27)
        }
        PackageFootprint::Dip8 => (SpecBodyStyle::IcPackage, [7.6, 9.6, 3.4], "#191c22".into(), false, 2.54),
        PackageFootprint::Smd0603 => (SpecBodyStyle::SmdChip, [3.0, 1.6, 0.9], "#252932".into(), false, 1.6),
        PackageFootprint::Smd0805 => (SpecBodyStyle::SmdChip, [3.8, 2.1, 1.1], "#242830".into(), false, 2.0),
        PackageFootprint::Smd1206 => (SpecBodyStyle::SmdChip, [4.8, 2.6, 1.2], "#22262e".into(), false, 2.4),
        PackageFootprint::AxialTht => (SpecBodyStyle::AxialBody, [8.6, 2.8, 2.8], "#c9a679".into(), false, 10.0),
        PackageFootprint::ElectrolyticRadial => (SpecBodyStyle::RadialCan, [7.2, 7.2, 10.4], "#163560".into(), false, 3.5),
        PackageFootprint::Led5mm | PackageFootprint::LedSmd => (SpecBodyStyle::LedDome, [5.0, 5.0, 6.4], "#1f242d".into(), false, 2.54),
        PackageFootprint::Sot23 => (SpecBodyStyle::IcPackage, [3.2, 2.4, 1.2], "#191c22".into(), false, 0.95),
        PackageFootprint::To220 => (SpecBodyStyle::PowerTabTo220, [9.8, 4.6, 13.5], "#191c22".into(), false, 2.54),
        PackageFootprint::InductorShielded => (SpecBodyStyle::ShieldedInductor, [8.6, 8.6, 4.6], "#2a2d35".into(), false, 6.8),
        PackageFootprint::Terminal2P => {
            let color = if kind == ComponentKind::Clock { "#233c7a" } else { "#145738" };
            (SpecBodyStyle::TerminalBlock, [7.0, 9.6, 6.6], color.into(), false, 5.0)
        }
    }
}

impl ComponentSpec {
    /// Converts any built-in `CatalogPart` into a 100%-compliant declarative `ComponentSpec` (`ocspec/v1`).
    pub fn from_catalog_part(p: &CatalogPart) -> Self {
        let (body_style, dims, body_color_hex, has_rf_shield, pin_pitch_mm) =
            infer_package_geometry(&p.package, p.footprint, p.kind, &p.category);
        let esl_nh = match p.footprint {
            PackageFootprint::Smd0603 => 0.45,
            PackageFootprint::Smd0805 => 0.70,
            PackageFootprint::To220 => 4.50,
            PackageFootprint::Qfp32 => 1.80,
            _ => 1.40,
        };
        let mut key_specs = BTreeMap::new();
        for (k, v) in &p.specs.key_specs {
            key_specs.insert(k.clone(), v.clone());
        }
        let pins = p
            .pins
            .iter()
            .map(|cp| {
                let sim_pin = match crate::parts::part_pins(&p.mpn, p.kind) {
                    Some(part) => part.model_pin(&cp.name).map(String::from),
                    None => infer_sim_pin(&cp.name, p.kind),
                };
                SpecPin {
                    number: cp.number,
                    name: cp.name.clone(),
                    pin_type: cp.pin_type.clone(),
                    description: cp.description.clone(),
                    sim_pin,
                    local_pos_mm: None,
                }
            })
            .collect();

        Self {
            ocspec: "v1".into(),
            part_id: p.part_id.clone(),
            mpn: p.mpn.clone(),
            manufacturer: p.manufacturer.clone(),
            name: p.name.clone(),
            category: p.category.clone(),
            summary: p.summary.clone(),
            lifecycle: p.lifecycle.clone(),
            rohs_compliant: p.rohs_compliant,
            lcsc_part: p.lcsc_part.clone(),
            unit_price_usd: p.unit_price_usd,
            datasheet_url: p.specs.datasheet_url.clone(),
            simulation: SpecSimulationModel {
                kind: p.kind,
                primary_value: p.primary_value,
                secondary_value: p.secondary_value,
                gain: p.gain,
                duty_cycle: p.duty_cycle,
                waveform: p.waveform,
                esr_ohms: p.esr_ohms,
                esl_nh,
                emission_color: p.emission_color.map(color_to_hex),
            },
            ratings: SpecRatings {
                v_supply_min_v: p.specs.v_supply_min_v,
                v_supply_nom_v: p.specs.v_supply_nom_v,
                v_supply_max_v: p.specs.v_supply_max_v,
                v_abs_max_v: p.specs.v_abs_max_v,
                i_max_a: p.specs.i_max_a,
                p_max_w: p.specs.p_max_w,
                temp_min_c: p.specs.temp_min_c,
                temp_max_c: p.specs.temp_max_c,
                r_theta_ja_c_w: p.specs.r_theta_ja_c_w,
                esd_hbm_kv: p.specs.esd_hbm_kv,
            },
            tolerances: SpecTolerances {
                tolerance_pct: p.specs.tolerance_pct,
                tempco_ppm: p.specs.tempco_ppm,
                distribution: "gaussian_3sigma".into(),
                technology: p.specs.technology.clone(),
            },
            package: SpecPackage {
                name: p.package.clone(),
                footprint: p.footprint,
                body_style,
                dimensions_mm: dims,
                body_color_hex,
                has_rf_shield,
                pin_pitch_mm,
            },
            pins,
            symbol_units: Vec::new(),
            pin_to_pad: BTreeMap::new(),
            padstacks: Vec::new(),
            key_specs,
        }
    }

    /// Converts this declarative `ComponentSpec` into a `CatalogPart` so it seamlessly joins the Vault UI.
    pub fn to_catalog_part(&self) -> CatalogPart {
        let emission_color = self
            .simulation
            .emission_color
            .as_deref()
            .and_then(parse_hex_rgb)
            .map(|[r, g, b]| ColorRgba::rgb(r, g, b));
        CatalogPart {
            part_id: self.part_id.clone(),
            mpn: self.mpn.clone(),
            manufacturer: self.manufacturer.clone(),
            name: self.name.clone(),
            category: self.category.clone(),
            summary: self.summary.clone(),
            package: self.package.name.clone(),
            kind: self.simulation.kind,
            footprint: self.package.footprint,
            primary_value: self.simulation.primary_value,
            secondary_value: self.simulation.secondary_value,
            gain: self.simulation.gain,
            duty_cycle: self.simulation.duty_cycle,
            waveform: self.simulation.waveform,
            esr_ohms: self.simulation.esr_ohms,
            emission_color,
            lcsc_part: self.lcsc_part.clone(),
            unit_price_usd: self.unit_price_usd,
            rohs_compliant: self.rohs_compliant,
            lifecycle: self.lifecycle.clone(),
            specs: DatasheetSpecs {
                v_supply_min_v: self.ratings.v_supply_min_v,
                v_supply_nom_v: self.ratings.v_supply_nom_v,
                v_supply_max_v: self.ratings.v_supply_max_v,
                v_abs_max_v: self.ratings.v_abs_max_v,
                i_max_a: self.ratings.i_max_a,
                p_max_w: self.ratings.p_max_w,
                temp_min_c: self.ratings.temp_min_c,
                temp_max_c: self.ratings.temp_max_c,
                r_theta_ja_c_w: self.ratings.r_theta_ja_c_w,
                tolerance_pct: self.tolerances.tolerance_pct,
                tempco_ppm: self.tolerances.tempco_ppm,
                esd_hbm_kv: self.ratings.esd_hbm_kv,
                technology: self.tolerances.technology.clone(),
                key_specs: self
                    .key_specs
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect(),
                datasheet_url: self.datasheet_url.clone(),
                notes: format!(
                    "OpenCircuit ocspec/v1 ({:?}, {:.1}×{:.1}×{:.1}mm, ±{:.2}% tol).",
                    self.package.body_style,
                    self.package.dimensions_mm[0],
                    self.package.dimensions_mm[1],
                    self.package.dimensions_mm[2],
                    self.tolerances.tolerance_pct
                ),
            },
            pins: self
                .pins
                .iter()
                .map(|sp| CatalogPin {
                    number: sp.number,
                    name: sp.name.clone(),
                    pin_type: sp.pin_type.clone(),
                    description: sp.description.clone(),
                })
                .collect(),
        }
    }

    /// Compiles this validated `ComponentSpec` into a simulatable, routable, parametrically 3D-rendered `Component`.
    pub fn to_opencircuit_component(&self, designator: &str, pos: Vec2) -> Component {
        let mut comp = make_component(designator, self.simulation.kind, pos);
        comp.label = self.name.clone();
        comp.part_number = self.mpn.clone();
        comp.footprint = self.package.footprint;
        comp.pins = footprint_pins_for(self.simulation.kind, self.package.footprint);

        // Align physical pad locations to parametric spec dimensions when wider than default package
        let half_x = (self.package.dimensions_mm[0] * 0.5).clamp(1.2, 40.0);
        let half_z = (self.package.dimensions_mm[1] * 0.5).clamp(1.2, 40.0);
        if matches!(
            self.package.body_style,
            SpecBodyStyle::IcModuleRf | SpecBodyStyle::IcPackage | SpecBodyStyle::CustomBox
        ) && comp.pins.len() >= 2
        {
            let pad_x = half_x + 0.55;
            if comp.pins.len() == 2 {
                comp.pins[0].local_position_mm = Vec2::new(pad_x, -half_z * 0.28);
                comp.pins[1].local_position_mm = Vec2::new(-pad_x, half_z * 0.28);
            } else if comp.pins.len() == 3 {
                comp.pins[0].local_position_mm = Vec2::new(-pad_x, -half_z * 0.35);
                comp.pins[1].local_position_mm = Vec2::new(-pad_x, half_z * 0.35);
                comp.pins[2].local_position_mm = Vec2::new(pad_x, 0.0);
            }
        }
        // Apply any explicit pin local positions defined in the spec or via `ocspec: v2` `pin_to_pad` -> `padstacks`
        let pad_by_id: BTreeMap<&str, &SpecPadstack> = self
            .padstacks
            .iter()
            .map(|ps| (ps.pad_id.as_str(), ps))
            .collect();
        for sp in &self.pins {
            let explicit_xy = sp.local_pos_mm.or_else(|| {
                self.pin_to_pad
                    .get(&sp.name)
                    .and_then(|pad_id| pad_by_id.get(pad_id.as_str()))
                    .map(|ps| ps.pos_mm)
            });
            if let Some([lx, ly]) = explicit_xy {
                let target_name = sp.sim_pin.as_deref().unwrap_or(&sp.name);
                if let Some(pin) = comp
                    .pins
                    .iter_mut()
                    .find(|p| p.name.eq_ignore_ascii_case(target_name))
                {
                    pin.local_position_mm = Vec2::new(lx, ly);
                }
            }
        }

        comp.params.primary_value = self.simulation.primary_value;
        comp.params.secondary_value = self.simulation.secondary_value;
        comp.params.gain = self.simulation.gain;
        comp.params.duty_cycle = self.simulation.duty_cycle.clamp(0.02, 0.98);
        comp.params.waveform = self.simulation.waveform;
        if let Some(hex) = self.simulation.emission_color.as_deref() {
            if let Some([r, g, b]) = parse_hex_rgb(hex) {
                comp.params.emission_color = ColorRgba::rgb(r, g, b);
            }
        }
        comp.params.parasitics = ParasiticSpec {
            tolerance_ratio: (self.tolerances.tolerance_pct / 100.0).clamp(0.0001, 0.5),
            esr_ohms: self.simulation.esr_ohms.max(0.0),
            esl_henries: (self.simulation.esl_nh.max(0.0)) * 1e-9,
            tempco_ppm: self.tolerances.tempco_ppm,
        };
        comp.params.thermal = ThermalSpec {
            r_theta_ja: self.ratings.r_theta_ja_c_w.max(5.0),
            thermal_capacitance: match self.package.body_style {
                SpecBodyStyle::PowerTabTo220 | SpecBodyStyle::ShieldedInductor => 0.45,
                SpecBodyStyle::IcModuleRf | SpecBodyStyle::RadialCan => 0.28,
                _ => 0.09,
            },
            max_temp_c: self.ratings.temp_max_c.max(65.0),
            rated_power_w: self.ratings.p_max_w.max(0.02),
        };

        // Stamp parametric 3D render & traceability metadata directly onto Component so mesh_gen renders it accurately!
        let style_str = serde_json::to_value(self.package.body_style)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "ic_package".into());
        comp.metadata.insert("ocspec".into(), self.ocspec.clone());
        comp.metadata.insert("catalog_id".into(), self.part_id.clone());
        comp.metadata.insert("manufacturer".into(), self.manufacturer.clone());
        comp.metadata.insert("package".into(), self.package.name.clone());
        comp.metadata.insert("lcsc_part".into(), self.lcsc_part.clone());
        comp.metadata.insert("datasheet_url".into(), self.datasheet_url.clone());
        comp.metadata.insert("tolerance_pct".into(), format!("{:.2}", self.tolerances.tolerance_pct));
        comp.metadata.insert("esd_hbm_kv".into(), format!("{:.1}", self.ratings.esd_hbm_kv));
        comp.metadata.insert("spec_body_style".into(), style_str);
        comp.metadata.insert("spec_dim_x".into(), format!("{:.2}", self.package.dimensions_mm[0]));
        comp.metadata.insert("spec_dim_z".into(), format!("{:.2}", self.package.dimensions_mm[1]));
        comp.metadata.insert("spec_dim_y".into(), format!("{:.2}", self.package.dimensions_mm[2]));
        comp.metadata.insert("spec_body_color".into(), self.package.body_color_hex.clone());
        comp.metadata.insert(
            "spec_rf_shield".into(),
            if self.package.has_rf_shield { "true" } else { "false" }.into(),
        );
        comp.metadata.insert("spec_pin_count".into(), self.pins.len().to_string());
        if !self.padstacks.is_empty() {
            let lands: Vec<Land> = self.padstacks.iter().map(SpecPadstack::land).collect();
            if let Ok(json) = serde_json::to_string(&lands) {
                comp.metadata.insert(LANDS_KEY.into(), json);
            }
            // A pin of the simulated part is the spec pin that names it, else the spec pin of the same name or role.
            let role = |name: &str| match name.to_ascii_uppercase().as_str() {
                "VCC" | "VDD" | "V+" | "VS+" => "supply",
                "GND" | "VSS" | "V-" | "VEE" | "VS-" => "return",
                _ => "",
            };
            let pinout: Vec<String> = comp
                .pins
                .iter()
                .filter_map(|pin| {
                    let named = |sp: &&SpecPin| sp.sim_pin.as_deref().is_some_and(|s| s.eq_ignore_ascii_case(&pin.name));
                    let same = |sp: &&SpecPin| sp.name.eq_ignore_ascii_case(&pin.name);
                    let alike = |sp: &&SpecPin| !role(&pin.name).is_empty() && role(&sp.name) == role(&pin.name);
                    let sp = self.pins.iter().find(named).or_else(|| self.pins.iter().find(same)).or_else(|| self.pins.iter().find(alike))?;
                    let pad = self.pin_to_pad.get(&sp.name).cloned().unwrap_or_else(|| sp.number.to_string());
                    Some(format!("{}={pad}", pin.name))
                })
                .collect();
            comp.metadata.insert(PINOUT_KEY.into(), pinout.join(", "));
        }
        if !self.symbol_units.is_empty() {
            comp.metadata
                .insert("spec_units_count".into(), self.symbol_units.len().to_string());
        }
        if !self.padstacks.is_empty() {
            comp.metadata
                .insert("spec_padstacks_count".into(), self.padstacks.len().to_string());
            let has_ep = self
                .padstacks
                .iter()
                .any(|p| p.shape == SpecPadShape::ThermalExposed || p.pad_id.eq_ignore_ascii_case("EP"));
            if has_ep {
                comp.metadata.insert("spec_has_exposed_pad".into(), "true".into());
            }
        }
        fit_pins(&mut comp);
        comp
    }

    pub fn to_yaml(&self) -> Result<String, String> {
        serde_yaml::to_string(self).map_err(|e| format!("YAML serialization error: {e}"))
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("JSON serialization error: {e}"))
    }
}

fn infer_sim_pin(pin_name: &str, kind: ComponentKind) -> Option<String> {
    let up = pin_name.trim().to_ascii_uppercase();
    if up.contains("(+)") || up == "+" || up == "GPIO_PWM (+)" || up == "VOUT" {
        return Some("+".into());
    }
    if up == "-" || up == "GND" || up == "VSS" {
        return Some(match kind {
            ComponentKind::VoltageSource
            | ComponentKind::Clock
            | ComponentKind::CurrentSource
            | ComponentKind::Capacitor => "-".into(),
            _ => return None,
        });
    }
    match kind {
        ComponentKind::MosfetN | ComponentKind::MosfetP if matches!(up.as_str(), "G" | "D" | "S") => {
            Some(up)
        }
        ComponentKind::BjtNpn if matches!(up.as_str(), "B" | "C" | "E") => Some(up),
        ComponentKind::Diode | ComponentKind::Led if matches!(up.as_str(), "A" | "K") => Some(up),
        ComponentKind::Resistor | ComponentKind::Inductor | ComponentKind::Switch
            if matches!(up.as_str(), "1" | "2") =>
        {
            Some(up)
        }
        ComponentKind::OpAmp if matches!(up.as_str(), "IN+" | "IN-" | "OUT") => Some(up),
        ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNot
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor
            if matches!(up.as_str(), "A" | "B" | "Y") =>
        {
            Some(up)
        }
        _ => None,
    }
}

/// Parses an OpenCircuit Component Spec (`ocspec/v1`) from either **JSON** or **YAML** seamlessly.
pub fn parse_component_spec(src: &str) -> Result<ComponentSpec, String> {
    let trimmed = src.trim();
    if trimmed.is_empty() {
        return Err("component spec input is empty".into());
    }
    if trimmed.starts_with('{') {
        serde_json::from_str::<ComponentSpec>(trimmed)
            .map_err(|e| format!("JSON spec parse error: {e}"))
    } else {
        serde_yaml::from_str::<ComponentSpec>(trimmed)
            .map_err(|e| format!("YAML spec parse error: {e}"))
    }
}

/// Strictly validates every property of a `ComponentSpec` against the OpenCircuit `ocspec/v1` & `ocspec/v2` specification.
pub fn validate_component_spec(spec: &ComponentSpec) -> SpecValidationReport {
    let mut issues = Vec::new();
    let checks_total = 13usize;
    let mut checks_failed_set = HashSet::new();

    let mut fail = |check_id: usize, sev: SpecIssueSeverity, field: &str, msg: String, rem: &str| {
        if sev == SpecIssueSeverity::Error {
            checks_failed_set.insert(check_id);
        }
        issues.push(SpecValidationIssue {
            severity: sev,
            field: field.into(),
            message: msg,
            remediation: rem.into(),
        });
    };

    // Check 1: Schema version (`v1` or `v2`)
    let ver = spec.ocspec.trim();
    if ver != "v1" && ver != "v2" {
        fail(
            1,
            SpecIssueSeverity::Error,
            "ocspec",
            format!("Unsupported ocspec version '{}'; expected 'v1' or 'v2'.", spec.ocspec),
            "Set `ocspec: v1` or `ocspec: v2` at the root of the component specification.",
        );
    }

    // Check 2: Core identity
    if spec.part_id.trim().is_empty()
        || !spec
            .part_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        fail(
            2,
            SpecIssueSeverity::Error,
            "part_id",
            format!("Invalid part_id '{}'; must be non-empty alphanumeric/underscore/hyphen.", spec.part_id),
            "Use a lowercase identifier such as `esp32_c6_wroom_1`.",
        );
    }
    if spec.mpn.trim().is_empty() {
        fail(
            2,
            SpecIssueSeverity::Error,
            "mpn",
            "Manufacturer Part Number (mpn) is required.".into(),
            "Provide the exact datasheet MPN (e.g. `ESP32-C6-WROOM-1-N4`).",
        );
    }
    if spec.manufacturer.trim().is_empty() {
        fail(
            2,
            SpecIssueSeverity::Error,
            "manufacturer",
            "Manufacturer name is required.".into(),
            "Specify the component vendor (e.g. `Espressif Systems`, `Texas Instruments`).",
        );
    }
    if spec.name.trim().is_empty() {
        fail(
            2,
            SpecIssueSeverity::Error,
            "name",
            "Human-readable component name is required.".into(),
            "Provide a clear engineering title for the component.",
        );
    }

    // Check 3: Supply voltage operating envelope vs absolute maximum
    let r = &spec.ratings;
    if !(r.v_supply_min_v.is_finite()
        && r.v_supply_nom_v.is_finite()
        && r.v_supply_max_v.is_finite()
        && r.v_abs_max_v.is_finite())
        || r.v_abs_max_v <= 0.0
    {
        fail(
            3,
            SpecIssueSeverity::Error,
            "ratings.v_abs_max_v",
            "Voltage ratings must be finite and v_abs_max_v must be positive.".into(),
            "Set valid datasheet ratings (e.g. v_supply_nom_v: 3.3, v_abs_max_v: 3.6).",
        );
    } else {
        if r.v_supply_min_v > r.v_supply_nom_v + 1e-6 || r.v_supply_nom_v > r.v_supply_max_v + 1e-6 {
            fail(
                3,
                SpecIssueSeverity::Error,
                "ratings.v_supply",
                format!(
                    "Operating voltage ordering invalid: min ({}V) <= nom ({}V) <= max ({}V) violated.",
                    r.v_supply_min_v, r.v_supply_nom_v, r.v_supply_max_v
                ),
                "Ensure v_supply_min_v <= v_supply_nom_v <= v_supply_max_v.",
            );
        }
        if r.v_supply_max_v > r.v_abs_max_v + 0.05 {
            fail(
                3,
                SpecIssueSeverity::Error,
                "ratings.v_abs_max_v",
                format!(
                    "v_supply_max_v ({}V) exceeds absolute maximum rating v_abs_max_v ({}V).",
                    r.v_supply_max_v, r.v_abs_max_v
                ),
                "Raise v_abs_max_v to the datasheet Absolute Maximum table limit or lower v_supply_max_v.",
            );
        }
    }

    // Check 4: Thermal, current & power limits
    if !(r.i_max_a.is_finite() && r.i_max_a > 0.0) {
        fail(
            4,
            SpecIssueSeverity::Error,
            "ratings.i_max_a",
            "Maximum current i_max_a must be > 0 A.".into(),
            "Enter the datasheet continuous max current in Amperes.",
        );
    }
    if !(r.p_max_w.is_finite() && r.p_max_w > 0.0) {
        fail(
            4,
            SpecIssueSeverity::Error,
            "ratings.p_max_w",
            "Rated power dissipation p_max_w must be > 0 W.".into(),
            "Enter the rated continuous power dissipation in Watts.",
        );
    }
    if !(r.r_theta_ja_c_w.is_finite() && (1.0..=1500.0).contains(&r.r_theta_ja_c_w)) {
        fail(
            4,
            SpecIssueSeverity::Error,
            "ratings.r_theta_ja_c_w",
            format!("Thermal impedance r_theta_ja_c_w ({}) outside physical range 1..1500 °C/W.", r.r_theta_ja_c_w),
            "Set junction-to-ambient thermal resistance from the Thermal Information table.",
        );
    }
    if !(r.temp_min_c.is_finite() && r.temp_max_c.is_finite() && r.temp_min_c < r.temp_max_c && r.temp_max_c >= 40.0 && r.temp_max_c <= 300.0) {
        fail(
            4,
            SpecIssueSeverity::Error,
            "ratings.temp_max_c",
            format!("Operating temperature range ({}°C..{}°C) is invalid.", r.temp_min_c, r.temp_max_c),
            "Ensure temp_min_c < temp_max_c and temp_max_c is between 40°C and 300°C.",
        );
    }

    // Check 5: Process tolerances & drift
    let t = &spec.tolerances;
    if !(t.tolerance_pct.is_finite() && t.tolerance_pct > 0.0 && t.tolerance_pct <= 50.0) {
        fail(
            5,
            SpecIssueSeverity::Error,
            "tolerances.tolerance_pct",
            format!("Process tolerance {}% must be within (0%, 50%].", t.tolerance_pct),
            "Provide datasheet ±% manufacturing tolerance (e.g. 1.0, 2.0, 5.0).",
        );
    }
    if !(t.tempco_ppm.is_finite() && t.tempco_ppm.abs() <= 25_000.0) {
        fail(
            5,
            SpecIssueSeverity::Error,
            "tolerances.tempco_ppm",
            format!("Tempco {} ppm/°C exceeds realistic bounds (±25,000 ppm/°C).", t.tempco_ppm),
            "Set realistic temperature coefficient in ppm/°C.",
        );
    }

    // Check 6: ESD HBM tolerance
    if !(r.esd_hbm_kv.is_finite() && (0.1..=50.0).contains(&r.esd_hbm_kv)) {
        fail(
            6,
            SpecIssueSeverity::Error,
            "ratings.esd_hbm_kv",
            format!("ESD HBM rating {} kV must be between 0.1 and 50.0 kV.", r.esd_hbm_kv),
            "Specify Human Body Model ESD withstand voltage in kV (typically 2.0 kV).",
        );
    }

    // Check 7: MNA simulation parameters
    let sim = &spec.simulation;
    if !(sim.primary_value.is_finite() && sim.primary_value >= 0.0) {
        fail(
            7,
            SpecIssueSeverity::Error,
            "simulation.primary_value",
            "Simulation primary_value must be finite and non-negative.".into(),
            "Provide resistance (Ω), capacitance (F), inductance (H), voltage (V), or Vf/Vth.",
        );
    }
    if !(sim.duty_cycle.is_finite() && (0.01..=0.99).contains(&sim.duty_cycle)) {
        fail(
            7,
            SpecIssueSeverity::Error,
            "simulation.duty_cycle",
            format!("Duty cycle {} must be in [0.01, 0.99].", sim.duty_cycle),
            "Set duty_cycle between 0.01 and 0.99 (default 0.5).",
        );
    }
    if !(sim.gain.is_finite() && sim.gain > 0.0) {
        fail(
            7,
            SpecIssueSeverity::Error,
            "simulation.gain",
            "Simulation gain must be finite and positive.".into(),
            "Set gain >= 1.0 (or kn transconductance for MOSFETs).",
        );
    }
    if let Some(hex) = sim.emission_color.as_deref() {
        if parse_hex_rgb(hex).is_none() {
            fail(
                7,
                SpecIssueSeverity::Error,
                "simulation.emission_color",
                format!("Invalid emission_color '{hex}'; expected #RRGGBB."),
                "Use 6-digit hex color like `#1ef073` or omit.",
            );
        }
    }

    // Check 8: Parametric 3D package dimensions
    let [dx, dz, dy] = spec.package.dimensions_mm;
    if !(dx.is_finite() && dz.is_finite() && dy.is_finite()
        && (0.4..=120.0).contains(&dx)
        && (0.4..=120.0).contains(&dz)
        && (0.2..=45.0).contains(&dy))
    {
        fail(
            8,
            SpecIssueSeverity::Error,
            "package.dimensions_mm",
            format!("Dimensions [{dx}, {dz}, {dy}]mm outside manufacturable range (X,Z: 0.4..120mm, Y: 0.2..45mm)."),
            "Provide exact datasheet package body length, width, and height in millimeters.",
        );
    }

    // Check 9: Package body color hex
    if parse_hex_rgb(&spec.package.body_color_hex).is_none() {
        fail(
            9,
            SpecIssueSeverity::Error,
            "package.body_color_hex",
            format!("Invalid package body_color_hex '{}'; expected #RRGGBB.", spec.package.body_color_hex),
            "Use 6-digit hex albedo such as `#1c2028`.",
        );
    }

    // Check 10: Pinout non-empty & unique pin numbers
    if spec.pins.is_empty() {
        fail(
            10,
            SpecIssueSeverity::Error,
            "pins",
            "At least one physical pin must be defined in `pins`.".into(),
            "Add pin definitions matching the component datasheet pinout table.",
        );
    } else {
        let mut seen_nums = HashSet::new();
        for pin in &spec.pins {
            if !seen_nums.insert(pin.number) {
                fail(
                    10,
                    SpecIssueSeverity::Error,
                    "pins",
                    format!("Duplicate pin number {} ('{}').", pin.number, pin.name),
                    "Ensure every pin has a unique positive pin number.",
                );
            }
            if pin.name.trim().is_empty() {
                fail(
                    10,
                    SpecIssueSeverity::Error,
                    "pins",
                    format!("Pin #{} has an empty name.", pin.number),
                    "Give every pin its datasheet terminal name (e.g. `VDD`, `GND`, `G`, `D`, `S`).",
                );
            }
        }
    }

    // Check 11: MNA terminal minimum pin count check
    let min_pins = match sim.kind {
        ComponentKind::Ground | ComponentKind::Probe => 1,
        ComponentKind::MosfetN
        | ComponentKind::MosfetP
        | ComponentKind::BjtNpn
        | ComponentKind::OpAmp
        | ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => 3,
        _ => 2,
    };
    if spec.pins.len() < min_pins {
        fail(
            11,
            SpecIssueSeverity::Error,
            "pins",
            format!(
                "Simulation kind `{:?}` requires at least {} pins, but spec defines {}.",
                sim.kind,
                min_pins,
                spec.pins.len()
            ),
            "Add the missing electrical terminals so the MNA solver can connect this device.",
        );
    }

    // Check 12: Package label & documentation traceability
    if spec.package.name.trim().is_empty() {
        fail(
            12,
            SpecIssueSeverity::Error,
            "package.name",
            "Package name is required (e.g. `SOIC-8`, `Module-43P`, `0603`).".into(),
            "Populate `package.name` from the mechanical drawing section of the datasheet.",
        );
    }
    if spec.datasheet_url.trim().is_empty() {
        fail(
            12,
            SpecIssueSeverity::Warning,
            "datasheet_url",
            "No official datasheet URL attached (recommended for BOM traceability).".into(),
            "Add the manufacturer PDF datasheet link if available.",
        );
    }
    if spec.summary.trim().is_empty() {
        fail(
            12,
            SpecIssueSeverity::Warning,
            "summary",
            "Component summary is empty.".into(),
            "Add a concise 1-sentence engineering description.",
        );
    }

    // Check 13: Pillar 7 (`ocspec: v2`) multi-unit symbols, explicit pin-to-pad maps & padstacks
    let declared_pin_names: HashSet<String> = spec
        .pins
        .iter()
        .map(|p| p.name.to_ascii_uppercase())
        .collect();
    if !spec.symbol_units.is_empty() {
        let mut claimed_pins: HashSet<String> = HashSet::new();
        for unit in &spec.symbol_units {
            if unit.unit_id.trim().is_empty() || unit.pins.is_empty() {
                fail(
                    13,
                    SpecIssueSeverity::Error,
                    "symbol_units",
                    format!("Symbol unit '{}' must have non-empty unit_id and >= 1 pin.", unit.unit_id),
                    "Declare each unit with an ID (e.g. `A`, `B`, `PWR`) and its logical pin names.",
                );
            }
            for pname in &unit.pins {
                let up = pname.to_ascii_uppercase();
                if !declared_pin_names.contains(&up) {
                    fail(
                        13,
                        SpecIssueSeverity::Error,
                        "symbol_units",
                        format!("Symbol unit '{}' references undeclared pin '{}'.", unit.unit_id, pname),
                        "Every pin in `symbol_units` must match a pin defined in `pins[]`.",
                    );
                }
                if !claimed_pins.insert(up) {
                    fail(
                        13,
                        SpecIssueSeverity::Error,
                        "symbol_units",
                        format!("Pin '{}' is assigned to multiple symbol units.", pname),
                        "Assign each signal pin to a single logical symbol unit (put shared rails in a dedicated `PWR` unit).",
                    );
                }
            }
        }
    }

    let mut pad_ids: HashSet<String> = HashSet::new();
    for ps in &spec.padstacks {
        if !pad_ids.insert(ps.pad_id.to_ascii_uppercase()) {
            fail(
                13,
                SpecIssueSeverity::Error,
                "padstacks",
                format!("Duplicate padstack id '{}'.", ps.pad_id),
                "Assign a unique `pad_id` to every physical padstack (e.g. `1`, `2`, `EP`).",
            );
        }
        if !(ps.size_mm[0] > 0.0 && ps.size_mm[1] > 0.0) {
            fail(
                13,
                SpecIssueSeverity::Error,
                "padstacks",
                format!("Padstack '{}' must have positive size_mm dimensions.", ps.pad_id),
                "Set positive [width_mm, height_mm] pad copper dimensions.",
            );
        }
        if let Some(drill) = ps.drill_mm {
            if drill <= 0.0 || drill >= ps.size_mm[0].min(ps.size_mm[1]) {
                fail(
                    13,
                    SpecIssueSeverity::Error,
                    "padstacks",
                    format!("Padstack '{}' drill {:.2}mm must be > 0 and smaller than pad size.", ps.pad_id, drill),
                    "Ensure positive annular ring (drill_mm < min(width_mm, height_mm)).",
                );
            }
        }
    }

    for (pin_name, pad_id) in &spec.pin_to_pad {
        let up_pin = pin_name.to_ascii_uppercase();
        if !declared_pin_names.contains(&up_pin) && up_pin != "EP" {
            fail(
                13,
                SpecIssueSeverity::Error,
                "pin_to_pad",
                format!("pin_to_pad maps undeclared logical pin '{}'.", pin_name),
                "Map only pins declared in `pins[]` (or `EP` for an exposed thermal pad).",
            );
        }
        if !pad_ids.is_empty() && !pad_ids.contains(&pad_id.to_ascii_uppercase()) {
            fail(
                13,
                SpecIssueSeverity::Error,
                "pin_to_pad",
                format!("pin_to_pad maps '{}' to unknown padstack '{}'.", pin_name, pad_id),
                "Ensure every target pad_id exists in `padstacks[]`.",
            );
        }
    }

    let checks_passed = checks_total.saturating_sub(checks_failed_set.len());
    let valid = checks_failed_set.is_empty();
    let score = ((checks_passed as f64 / checks_total as f64) * 100.0).round() as u8;

    SpecValidationReport {
        valid,
        compliance_score_pct: score,
        checks_passed,
        checks_total,
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::component_catalog;

    #[test]
    fn all_100_catalog_parts_convert_to_100pct_compliant_yaml_and_json_specs() {
        let cat = component_catalog();
        assert_eq!(cat.len(), 100);
        for part in &cat {
            let spec = ComponentSpec::from_catalog_part(part);
            let rep = validate_component_spec(&spec);
            assert!(
                rep.valid && rep.compliance_score_pct == 100,
                "catalog part '{}' failed ocspec validation: {:?}",
                part.part_id,
                rep.issues
            );

            // Roundtrip through YAML and JSON seamlessly!
            let y = spec.to_yaml().expect("yaml");
            let from_y = parse_component_spec(&y).expect("parse yaml");
            assert_eq!(from_y.part_id, spec.part_id);
            assert_eq!(from_y.package.dimensions_mm, spec.package.dimensions_mm);

            let j = spec.to_json_pretty().expect("json");
            let from_j = parse_component_spec(&j).expect("parse json");
            assert_eq!(from_j.mpn, spec.mpn);
        }
    }

    #[test]
    fn validator_catches_invalid_ratings_dimensions_and_missing_pins() {
        let cat = component_catalog();
        let mut spec = ComponentSpec::from_catalog_part(&cat[0]);
        spec.ratings.v_supply_max_v = 12.0; // > v_abs_max_v (3.6V)!
        spec.package.dimensions_mm = [-2.0, 0.0, 500.0];
        spec.pins.clear();

        let rep = validate_component_spec(&spec);
        assert!(!rep.valid);
        assert!(rep.issues.iter().any(|i| i.field == "ratings.v_abs_max_v"));
        assert!(rep.issues.iter().any(|i| i.field == "package.dimensions_mm"));
        assert!(rep.issues.iter().any(|i| i.field == "pins"));
    }

    #[test]
    fn ocspec_v2_multi_unit_symbols_padstacks_and_pin_to_pad_validation() {
        let yaml = r#"
ocspec: v2
part_id: lm358_dual_opamp_ep
mpn: LM358DR-EP
manufacturer: Texas Instruments
name: Dual Operational Amplifier (Multi-Unit + Exposed Thermal Pad)
category: Analog IC
summary: Dual low-power op-amp with Unit A, Unit B, Supply partitions and QFN exposed thermal pad.
datasheet_url: https://www.ti.com/lit/ds/symlink/lm358.pdf
simulation:
  kind: op_amp
  primary_value: 100000
  gain: 100000
ratings:
  v_supply_min_v: 3.0
  v_supply_nom_v: 5.0
  v_supply_max_v: 32.0
  v_abs_max_v: 36.0
  i_max_a: 0.04
  p_max_w: 0.8
  temp_min_c: -40
  temp_max_c: 125
  r_theta_ja_c_w: 62.0
  esd_hbm_kv: 2.0
tolerances:
  tolerance_pct: 1.0
  tempco_ppm: 15
package:
  name: WSON-8-EP
  footprint: soic8
  body_style: ic_package
  dimensions_mm: [4.0, 4.0, 0.8]
pins:
  - { number: 1, name: OUT1, pin_type: output, description: "Channel A Output", sim_pin: OUT }
  - { number: 2, name: IN1-, pin_type: input, description: "Channel A Inverting", sim_pin: IN- }
  - { number: 3, name: IN1+, pin_type: input, description: "Channel A Non-Inverting", sim_pin: IN+ }
  - { number: 4, name: GND, pin_type: power, description: "Ground" }
  - { number: 5, name: IN2+, pin_type: input, description: "Channel B Non-Inverting" }
  - { number: 6, name: IN2-, pin_type: input, description: "Channel B Inverting" }
  - { number: 7, name: OUT2, pin_type: output, description: "Channel B Output" }
  - { number: 8, name: VCC, pin_type: power, description: "Positive Supply" }
  - { number: 9, name: EP, pin_type: thermal, description: "Exposed Thermal Pad (Tie to GND)" }
symbol_units:
  - { unit_id: A, name: "Op-Amp Channel A", pins: [IN1+, IN1-, OUT1] }
  - { unit_id: B, name: "Op-Amp Channel B", pins: [IN2+, IN2-, OUT2] }
  - { unit_id: PWR, name: "Power & Thermal Pad", pins: [VCC, GND, EP] }
padstacks:
  - { pad_id: "1", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, -1.2] }
  - { pad_id: "2", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, -0.4] }
  - { pad_id: "3", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, 0.4] }
  - { pad_id: "4", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, 1.2] }
  - { pad_id: "5", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, 1.2] }
  - { pad_id: "6", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, 0.4] }
  - { pad_id: "7", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, -0.4] }
  - { pad_id: "8", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, -1.2] }
  - { pad_id: "EP", shape: thermal_exposed, size_mm: [2.2, 2.2], pos_mm: [0.0, 0.0], paste_ratio: 0.65 }
pin_to_pad:
  OUT1: "1"
  IN1-: "2"
  IN1+: "3"
  GND: "4"
  IN2+: "5"
  IN2-: "6"
  OUT2: "7"
  VCC: "8"
  EP: "EP"
"#;
        let mut spec = parse_component_spec(yaml).expect("parse ocspec v2");
        let rep = validate_component_spec(&spec);
        assert!(rep.valid && rep.compliance_score_pct == 100, "expected 100% valid ocspec v2: {:?}", rep.issues);

        let comp = spec.to_opencircuit_component("U1", Vec2::new(0.0, 0.0));
        assert_eq!(comp.metadata.get("ocspec").map(String::as_str), Some("v2"));
        assert_eq!(comp.metadata.get("spec_units_count").map(String::as_str), Some("3"));
        assert_eq!(comp.metadata.get("spec_padstacks_count").map(String::as_str), Some("9"));
        assert_eq!(comp.metadata.get("spec_has_exposed_pad").map(String::as_str), Some("true"));

        // Corrupt pin_to_pad -> validator must reject!
        spec.pin_to_pad.insert("OUT1".into(), "PAD_MISSING".into());
        let bad_rep = validate_component_spec(&spec);
        assert!(!bad_rep.valid);
        assert!(bad_rep.issues.iter().any(|i| i.field == "pin_to_pad"));
    }
}

use crate::model::*;
use std::collections::BTreeMap;

/// Parses human-friendly electrical engineering values such as:
/// "10k", "4.7uF", "220R", "100mH", "3.3V", "1MHz", "47nF", "2.2M".
pub fn parse_si_value(raw: &str) -> Result<f64, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("empty engineering value".into());
    }
    // Strip trailing multi-char & single-char unit tokens
    let s_clean = s
        .trim_end_matches("R_on")
        .trim_end_matches("Ohms")
        .trim_end_matches("ohm")
        .trim_end_matches("Vth")
        .trim_end_matches("Vdd")
        .trim_end_matches("Hz")
        .trim_end_matches("hz")
        .trim_end_matches("Vf")
        .trim_end_matches("Av")
        .trim_end_matches('β')
        .trim_end_matches('Ω')
        .trim_end_matches('F')
        .trim_end_matches('H')
        .trim_end_matches('V')
        .trim_end_matches('A')
        .trim_end_matches('W')
        .trim_end_matches('s')
        .trim();

    if let Ok(v) = s_clean.parse::<f64>() {
        return Ok(v);
    }

    // Handle R-notation like "4R7" or "220R"
    if let Some(pos) = s_clean.find('R') {
        let left = &s_clean[..pos];
        let right = &s_clean[pos + 1..];
        if right.is_empty() {
            return left
                .parse::<f64>()
                .map_err(|e| format!("invalid value '{raw}': {e}"));
        }
        let combined = format!("{left}.{right}");
        return combined
            .parse::<f64>()
            .map_err(|e| format!("invalid value '{raw}': {e}"));
    }

    let last = s_clean.chars().last().unwrap_or(' ');
    let (num_part, mult) = match last {
        'p' => (&s_clean[..s_clean.len() - 1], 1e-12),
        'n' => (&s_clean[..s_clean.len() - 1], 1e-9),
        'u' | 'µ' => (&s_clean[..s_clean.len() - last.len_utf8()], 1e-6),
        'm' => (&s_clean[..s_clean.len() - 1], 1e-3),
        'k' | 'K' => (&s_clean[..s_clean.len() - 1], 1e3),
        'M' => (&s_clean[..s_clean.len() - 1], 1e6),
        'G' => (&s_clean[..s_clean.len() - 1], 1e9),
        _ => (s_clean, 1.0),
    };

    let base: f64 = num_part
        .trim()
        .parse()
        .map_err(|e| format!("invalid engineering value '{raw}': {e}"))?;
    Ok(base * mult)
}

/// Formats an engineering value with clean SI prefix.
pub fn format_si(val: f64, unit: &str) -> String {
    let abs = val.abs();
    if abs == 0.0 {
        return format!("0{unit}");
    }
    let (scaled, prefix) = if abs >= 1e9 {
        (val / 1e9, "G")
    } else if abs >= 1e6 {
        (val / 1e6, "M")
    } else if abs >= 1e3 {
        (val / 1e3, "k")
    } else if abs >= 1.0 {
        (val, "")
    } else if abs >= 1e-3 {
        (val * 1e3, "m")
    } else if abs >= 1e-6 {
        (val * 1e6, "µ")
    } else if abs >= 1e-9 {
        (val * 1e9, "n")
    } else {
        (val * 1e12, "p")
    };

    let formatted = if (scaled.abs() - scaled.abs().round()).abs() < 1e-3 {
        format!("{scaled:.0}")
    } else if scaled.abs() >= 100.0 {
        format!("{scaled:.1}")
    } else {
        format!("{scaled:.2}")
    };
    format!("{formatted}{prefix}{unit}")
}

pub fn default_footprint_for(kind: ComponentKind) -> PackageFootprint {
    match kind {
        ComponentKind::Resistor => PackageFootprint::Smd1206,
        ComponentKind::Capacitor => PackageFootprint::ElectrolyticRadial,
        ComponentKind::Inductor => PackageFootprint::InductorShielded,
        ComponentKind::VoltageSource | ComponentKind::CurrentSource | ComponentKind::Clock => {
            PackageFootprint::Terminal2P
        }
        ComponentKind::Diode => PackageFootprint::Smd1206,
        ComponentKind::Led => PackageFootprint::Led5mm,
        ComponentKind::MosfetN | ComponentKind::MosfetP => PackageFootprint::To220,
        ComponentKind::BjtNpn => PackageFootprint::Sot23,
        ComponentKind::OpAmp
        | ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNot
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => PackageFootprint::Soic8,
        ComponentKind::Switch => PackageFootprint::Terminal2P,
        ComponentKind::Ground | ComponentKind::Probe => PackageFootprint::Smd0603,
    }
}

pub fn default_pins_for(kind: ComponentKind, footprint: PackageFootprint) -> Vec<Pin> {
    match kind {
        ComponentKind::Resistor
        | ComponentKind::Inductor
        | ComponentKind::Switch => {
            let span = match footprint {
                PackageFootprint::Smd0603 => 1.2,
                PackageFootprint::Smd0805 => 1.6,
                PackageFootprint::Smd1206 => 2.2,
                PackageFootprint::AxialTht => 5.0,
                PackageFootprint::InductorShielded => 3.4,
                _ => 2.5,
            };
            vec![
                Pin {
                    name: "1".into(),
                    local_position_mm: Vec2::new(-span, 0.0),
                    net_name: String::new(),
                },
                Pin {
                    name: "2".into(),
                    local_position_mm: Vec2::new(span, 0.0),
                    net_name: String::new(),
                },
            ]
        }
        ComponentKind::Capacitor => {
            let span = match footprint {
                PackageFootprint::ElectrolyticRadial => 1.8,
                PackageFootprint::Smd0805 => 1.6,
                PackageFootprint::Smd1206 => 2.2,
                _ => 2.0,
            };
            vec![
                Pin {
                    name: "+".into(),
                    local_position_mm: Vec2::new(-span, 0.0),
                    net_name: String::new(),
                },
                Pin {
                    name: "-".into(),
                    local_position_mm: Vec2::new(span, 0.0),
                    net_name: String::new(),
                },
            ]
        }
        ComponentKind::VoltageSource | ComponentKind::CurrentSource | ComponentKind::Clock => {
            let (p_pos, n_pos) = match footprint {
                PackageFootprint::Qfp32 => (Vec2::new(5.6, -1.8), Vec2::new(-5.6, 1.8)),
                PackageFootprint::Dip8 => (Vec2::new(5.1, -1.5), Vec2::new(-5.1, 1.5)),
                PackageFootprint::Soic8 => (Vec2::new(3.6, -1.5), Vec2::new(-3.6, 1.5)),
                PackageFootprint::Sot23 => (Vec2::new(1.5, -1.4), Vec2::new(-1.5, 1.4)),
                PackageFootprint::To220 => (Vec2::new(2.54, 1.8), Vec2::new(-2.54, 1.8)),
                _ => (Vec2::new(0.0, -2.54), Vec2::new(0.0, 2.54)),
            };
            vec![
                Pin {
                    name: "+".into(),
                    local_position_mm: p_pos,
                    net_name: String::new(),
                },
                Pin {
                    name: "-".into(),
                    local_position_mm: n_pos,
                    net_name: "GND".into(),
                },
            ]
        }
        ComponentKind::Diode | ComponentKind::Led => {
            let span = match footprint {
                PackageFootprint::Led5mm => 1.6,
                _ => 2.0,
            };
            vec![
                Pin {
                    name: "A".into(),
                    local_position_mm: Vec2::new(-span, 0.0),
                    net_name: String::new(),
                },
                Pin {
                    name: "K".into(),
                    local_position_mm: Vec2::new(span, 0.0),
                    net_name: String::new(),
                },
            ]
        }
        ComponentKind::MosfetN | ComponentKind::MosfetP => {
            let pitch = match footprint {
                PackageFootprint::To220 => 2.54,
                _ => 1.5,
            };
            vec![
                Pin {
                    name: "G".into(),
                    local_position_mm: Vec2::new(-pitch, 1.8),
                    net_name: String::new(),
                },
                Pin {
                    name: "D".into(),
                    local_position_mm: Vec2::new(0.0, -1.8),
                    net_name: String::new(),
                },
                Pin {
                    name: "S".into(),
                    local_position_mm: Vec2::new(pitch, 1.8),
                    net_name: String::new(),
                },
            ]
        }
        ComponentKind::BjtNpn => vec![
            Pin {
                name: "B".into(),
                local_position_mm: Vec2::new(-1.5, 1.2),
                net_name: String::new(),
            },
            Pin {
                name: "C".into(),
                local_position_mm: Vec2::new(0.0, -1.4),
                net_name: String::new(),
            },
            Pin {
                name: "E".into(),
                local_position_mm: Vec2::new(1.5, 1.2),
                net_name: String::new(),
            },
        ],
        ComponentKind::OpAmp => vec![
            Pin {
                name: "IN+".into(),
                local_position_mm: Vec2::new(-3.2, -1.27),
                net_name: String::new(),
            },
            Pin {
                name: "IN-".into(),
                local_position_mm: Vec2::new(-3.2, 1.27),
                net_name: String::new(),
            },
            Pin {
                name: "OUT".into(),
                local_position_mm: Vec2::new(3.2, 0.0),
                net_name: String::new(),
            },
            Pin {
                name: "V+".into(),
                local_position_mm: Vec2::new(0.0, -2.8),
                net_name: "VCC".into(),
            },
            Pin {
                name: "V-".into(),
                local_position_mm: Vec2::new(0.0, 2.8),
                net_name: "GND".into(),
            },
        ],
        ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => vec![
            Pin {
                name: "A".into(),
                local_position_mm: Vec2::new(-3.2, -1.27),
                net_name: String::new(),
            },
            Pin {
                name: "B".into(),
                local_position_mm: Vec2::new(-3.2, 1.27),
                net_name: String::new(),
            },
            Pin {
                name: "Y".into(),
                local_position_mm: Vec2::new(3.2, 0.0),
                net_name: String::new(),
            },
        ],
        ComponentKind::LogicNot => vec![
            Pin {
                name: "A".into(),
                local_position_mm: Vec2::new(-3.2, 0.0),
                net_name: String::new(),
            },
            Pin {
                name: "Y".into(),
                local_position_mm: Vec2::new(3.2, 0.0),
                net_name: String::new(),
            },
        ],
        ComponentKind::Ground | ComponentKind::Probe => vec![Pin {
            name: "1".into(),
            local_position_mm: Vec2::new(0.0, 0.0),
            net_name: if kind == ComponentKind::Ground {
                "GND".into()
            } else {
                String::new()
            },
        }],
    }
}

pub fn make_component(
    id: impl Into<String>,
    kind: ComponentKind,
    position_mm: Vec2,
) -> Component {
    let id_str = id.into();
    let footprint = default_footprint_for(kind);
    let pins = default_pins_for(kind, footprint);

    let (params, part_number, label) = match kind {
        ComponentKind::Resistor => (
            ComponentParams {
                primary_value: 330.0,
                parasitics: ParasiticSpec {
                    tolerance_ratio: 0.01,
                    esr_ohms: 0.0,
                    esl_henries: 1e-9,
                    tempco_ppm: 100.0,
                },
                thermal: ThermalSpec {
                    r_theta_ja: 140.0,
                    thermal_capacitance: 0.06,
                    max_temp_c: 125.0,
                    rated_power_w: 0.25,
                },
                ..Default::default()
            },
            "RC1206FR-07".into(),
            "330Ω".into(),
        ),
        ComponentKind::Capacitor => (
            ComponentParams {
                primary_value: 100e-6,
                parasitics: ParasiticSpec {
                    tolerance_ratio: 0.1,
                    esr_ohms: 0.18,
                    esl_henries: 5e-9,
                    tempco_ppm: 250.0,
                },
                thermal: ThermalSpec {
                    r_theta_ja: 95.0,
                    thermal_capacitance: 0.35,
                    max_temp_c: 105.0,
                    rated_power_w: 0.5,
                },
                ..Default::default()
            },
            "EEU-FR1E101".into(),
            "100µF".into(),
        ),
        ComponentKind::Inductor => (
            ComponentParams {
                primary_value: 4.7e-3,
                parasitics: ParasiticSpec {
                    tolerance_ratio: 0.1,
                    esr_ohms: 0.45,
                    esl_henries: 0.0,
                    tempco_ppm: 150.0,
                },
                thermal: ThermalSpec {
                    r_theta_ja: 70.0,
                    thermal_capacitance: 0.45,
                    max_temp_c: 125.0,
                    rated_power_w: 1.5,
                },
                ..Default::default()
            },
            "SRR1260-472M".into(),
            "4.7mH".into(),
        ),
        ComponentKind::VoltageSource => (
            ComponentParams {
                primary_value: 12.0,
                secondary_value: 0.0,
                waveform: WaveformKind::Dc,
                thermal: ThermalSpec {
                    r_theta_ja: 45.0,
                    thermal_capacitance: 0.5,
                    max_temp_c: 100.0,
                    rated_power_w: 15.0,
                },
                ..Default::default()
            },
            "PWR-TERM-2P".into(),
            "12V DC".into(),
        ),
        ComponentKind::CurrentSource => (
            ComponentParams {
                primary_value: 0.02,
                waveform: WaveformKind::Dc,
                ..Default::default()
            },
            "ISRC-20MA".into(),
            "20mA".into(),
        ),
        ComponentKind::Clock => (
            ComponentParams {
                primary_value: 5.0,
                secondary_value: 6.0,
                duty_cycle: 0.5,
                offset_value: 0.0,
                waveform: WaveformKind::Pwm,
                ..Default::default()
            },
            "OSC-PWM-5V".into(),
            "5V PWM".into(),
        ),
        ComponentKind::Diode => (
            ComponentParams {
                primary_value: 0.7,
                secondary_value: 1e-12,
                thermal: ThermalSpec {
                    r_theta_ja: 110.0,
                    thermal_capacitance: 0.08,
                    max_temp_c: 150.0,
                    rated_power_w: 0.5,
                },
                ..Default::default()
            },
            "1N4148W".into(),
            "1N4148".into(),
        ),
        ComponentKind::Led => (
            ComponentParams {
                primary_value: 2.1,
                secondary_value: 0.02,
                emission_color: ColorRgba::rgb(1.0, 0.58, 0.08),
                thermal: ThermalSpec {
                    r_theta_ja: 150.0,
                    thermal_capacitance: 0.05,
                    max_temp_c: 100.0,
                    rated_power_w: 0.12,
                },
                ..Default::default()
            },
            "OSRAM-5MM-LED".into(),
            "LED".into(),
        ),
        ComponentKind::MosfetN => (
            ComponentParams {
                primary_value: 2.0,   // Vth
                secondary_value: 0.06, // Rds_on
                gain: 0.85,           // Kn transconductance
                thermal: ThermalSpec {
                    r_theta_ja: 62.0,
                    thermal_capacitance: 0.6,
                    max_temp_c: 150.0,
                    rated_power_w: 2.5,
                },
                ..Default::default()
            },
            "IRLZ44N".into(),
            "N-MOS".into(),
        ),
        ComponentKind::MosfetP => (
            ComponentParams {
                primary_value: 2.2,
                secondary_value: 0.09,
                gain: 0.65,
                thermal: ThermalSpec {
                    r_theta_ja: 62.0,
                    thermal_capacitance: 0.6,
                    max_temp_c: 150.0,
                    rated_power_w: 2.0,
                },
                ..Default::default()
            },
            "IRF9540N".into(),
            "P-MOS".into(),
        ),
        ComponentKind::BjtNpn => (
            ComponentParams {
                primary_value: 150.0, // beta
                secondary_value: 0.7, // Vbe
                gain: 150.0,
                thermal: ThermalSpec {
                    r_theta_ja: 180.0,
                    thermal_capacitance: 0.04,
                    max_temp_c: 150.0,
                    rated_power_w: 0.35,
                },
                ..Default::default()
            },
            "MMBT2222A".into(),
            "2N2222".into(),
        ),
        ComponentKind::OpAmp => (
            ComponentParams {
                primary_value: 25_000.0, // open-loop gain
                secondary_value: 12.0,   // positive rail ceiling
                offset_value: 0.0,       // negative rail floor
                gain: 25_000.0,
                thermal: ThermalSpec {
                    r_theta_ja: 115.0,
                    thermal_capacitance: 0.14,
                    max_temp_c: 125.0,
                    rated_power_w: 0.6,
                },
                ..Default::default()
            },
            "LM358DR".into(),
            "LM358".into(),
        ),
        ComponentKind::Switch => (
            ComponentParams {
                primary_value: 0.05, // R_on
                state_active: true,
                ..Default::default()
            },
            "SW-TACT-6MM".into(),
            "SW".into(),
        ),
        ComponentKind::LogicAnd
        | ComponentKind::LogicOr
        | ComponentKind::LogicNot
        | ComponentKind::LogicNand
        | ComponentKind::LogicXor => (
            ComponentParams {
                primary_value: 5.0,   // Vdd high level
                secondary_value: 2.5, // threshold
                thermal: ThermalSpec {
                    r_theta_ja: 125.0,
                    thermal_capacitance: 0.10,
                    max_temp_c: 125.0,
                    rated_power_w: 0.4,
                },
                ..Default::default()
            },
            "74HC-CMOS".into(),
            kind.display_name().into(),
        ),
        ComponentKind::Ground => (ComponentParams::default(), "GND".into(), "GND".into()),
        ComponentKind::Probe => (ComponentParams::default(), "TEST-PT".into(), "PROBE".into()),
    };

    Component {
        id: id_str,
        label,
        kind,
        footprint,
        position_mm,
        rotation_deg: 0.0,
        params,
        pins,
        part_number,
        metadata: BTreeMap::new(),
    }
}

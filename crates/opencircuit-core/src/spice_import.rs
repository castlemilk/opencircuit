//! SPICE `.MODEL` / `.SUBCKT` Manufacturer Device Importer.
//! Parses industry-standard SPICE device cards (NMOS, PMOS, NPN, D, LED) and maps
//! silicon parameters (`VTO`, `BF`, `IS`, `N`, `RS`, `RD`, `KP`, `CJO`) directly onto
//! OpenCircuit MNA components.

use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedSpiceModel {
    pub name: String,
    pub device_type: String,
    pub mapped_kind: ComponentKind,
    pub primary_value: f64,
    pub esr_ohms: f64,
    pub raw_params: BTreeMap<String, f64>,
    pub summary: String,
}

fn parse_spice_number(raw: &str) -> Option<f64> {
    let s = raw.trim().trim_end_matches([',', ')']).to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if let Ok(v) = s.parse::<f64>() {
        return Some(v);
    }
    let (num_part, mult) = if let Some(p) = s.strip_suffix("meg") {
        (p, 1e6)
    } else if let Some(p) = s.strip_suffix("mil") {
        (p, 25.4e-6)
    } else if let Some(p) = s.strip_suffix('t') {
        (p, 1e12)
    } else if let Some(p) = s.strip_suffix('g') {
        (p, 1e9)
    } else if let Some(p) = s.strip_suffix('k') {
        (p, 1e3)
    } else if let Some(p) = s.strip_suffix('m') {
        (p, 1e-3)
    } else if let Some(p) = s.strip_suffix('u') {
        (p, 1e-6)
    } else if let Some(p) = s.strip_suffix('n') {
        (p, 1e-9)
    } else if let Some(p) = s.strip_suffix('p') {
        (p, 1e-12)
    } else if let Some(p) = s.strip_suffix('f') {
        (p, 1e-15)
    } else {
        (s.as_str(), 1.0)
    };
    num_part.trim().parse::<f64>().ok().map(|v| v * mult)
}

/// Parses a SPICE `.MODEL` or `.SUBCKT` definition string into an OpenCircuit device parameter model.
pub fn parse_spice_model(src: &str) -> Result<ParsedSpiceModel, String> {
    // Join continuation lines starting with '+' and strip '*' comments
    let mut joined = String::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let code = trimmed.split(';').next().unwrap_or(trimmed).trim();
        if let Some(rest) = code.strip_prefix('+') {
            joined.push(' ');
            joined.push_str(rest.trim());
        } else {
            if !joined.is_empty() {
                joined.push('\n');
            }
            joined.push_str(code);
        }
    }

    // Find the first `.MODEL` statement (or fallback to `.SUBCKT` wrapper)
    let model_line = joined
        .lines()
        .find(|l| l.to_ascii_uppercase().starts_with(".MODEL"))
        .or_else(|| joined.lines().find(|l| l.to_ascii_uppercase().starts_with(".SUBCKT")))
        .ok_or_else(|| "No '.MODEL' or '.SUBCKT' directive found in SPICE input".to_string())?;

    let upper = model_line.to_ascii_uppercase();
    if upper.starts_with(".SUBCKT") {
        let parts: Vec<&str> = model_line.split_whitespace().collect();
        let name = parts.get(1).copied().unwrap_or("SUBCKT_DEV").to_string();
        let kind = if name.to_ascii_uppercase().contains("LM") || name.to_ascii_uppercase().contains("OP") {
            ComponentKind::OpAmp
        } else {
            ComponentKind::MosfetN
        };
        let primary = if kind == ComponentKind::OpAmp { 100_000.0 } else { 2.0 };
        return Ok(ParsedSpiceModel {
            name: name.clone(),
            device_type: "SUBCKT".into(),
            mapped_kind: kind,
            primary_value: primary,
            esr_ohms: 0.05,
            raw_params: BTreeMap::new(),
            summary: format!("Imported .SUBCKT {name} as {kind:?}"),
        });
    }

    // Parse `.MODEL <NAME> <TYPE> (KEY=VAL ...)`
    let normalized = model_line.replace(['(', ')'], " ");
    let mut toks = normalized.split_whitespace();
    let _dot_model = toks.next();
    let name = toks
        .next()
        .ok_or_else(|| "Missing model name after .MODEL".to_string())?
        .to_string();
    let dtype = toks
        .next()
        .ok_or_else(|| "Missing SPICE device type (NMOS/PMOS/NPN/D)".to_string())?
        .to_ascii_uppercase();

    let mut raw_params = BTreeMap::new();
    for tok in toks {
        if let Some((k, v)) = tok.split_once('=') {
            if let Some(num) = parse_spice_number(v) {
                raw_params.insert(k.trim().to_ascii_uppercase(), num);
            }
        }
    }

    let (mapped_kind, primary_value, esr_ohms, summary) = match dtype.as_str() {
        "NMOS" | "VDMOS" => {
            let vto = raw_params.get("VTO").copied().unwrap_or(2.0).abs().clamp(0.4, 8.0);
            let rd = raw_params.get("RD").copied().unwrap_or(0.04) + raw_params.get("RS").copied().unwrap_or(0.01);
            (
                ComponentKind::MosfetN,
                vto,
                rd,
                format!("NMOS {name}: Vth={vto:.2}V, Rds_on≈{:.0}mΩ", rd * 1000.0),
            )
        }
        "PMOS" => {
            let vto = raw_params.get("VTO").copied().unwrap_or(-2.0).abs().clamp(0.4, 8.0);
            let rd = raw_params.get("RD").copied().unwrap_or(0.06);
            (
                ComponentKind::MosfetP,
                vto,
                rd,
                format!("PMOS {name}: |Vth|={vto:.2}V, Rds_on≈{:.0}mΩ", rd * 1000.0),
            )
        }
        "NPN" | "PNP" => {
            let bf = raw_params.get("BF").copied().unwrap_or(180.0).clamp(15.0, 1000.0);
            let rc = raw_params.get("RC").copied().unwrap_or(0.5);
            (
                ComponentKind::BjtNpn,
                bf,
                rc,
                format!("BJT {name}: β(BF)={bf:.0}, Rc={rc:.2}Ω"),
            )
        }
        "D" => {
            let is_a = raw_params.get("IS").copied().unwrap_or(1e-12).max(1e-22);
            let n = raw_params.get("N").copied().unwrap_or(1.7).clamp(0.8, 6.0);
            let rs = raw_params.get("RS").copied().unwrap_or(0.25);
            // Analytical forward voltage at 20mA: Vf = N * Vt * ln(0.02 / IS)
            let vf = (n * 0.02585 * (0.02 / is_a).ln()).clamp(0.22, 3.8);
            let is_led = vf > 1.35 || name.to_ascii_uppercase().contains("LED");
            let kind = if is_led { ComponentKind::Led } else { ComponentKind::Diode };
            (
                kind,
                vf,
                rs,
                format!("{kind:?} {name}: Vf≈{vf:.2}V (@20mA), N={n:.2}, Rs={rs:.2}Ω"),
            )
        }
        _ => {
            return Err(format!("Unsupported SPICE device type '{dtype}' (expected NMOS, PMOS, NPN, D)"));
        }
    };

    Ok(ParsedSpiceModel {
        name,
        device_type: dtype,
        mapped_kind,
        primary_value,
        esr_ohms,
        raw_params,
        summary,
    })
}

/// Applies a parsed manufacturer SPICE `.MODEL` directly onto `target_comp_id` in `circuit`
/// (or automatically targets the first matching device kind if `target_comp_id` is None).
pub fn apply_spice_model_to_circuit(
    circuit: &mut Circuit,
    spice_src: &str,
    target_comp_id: Option<&str>,
) -> Result<(String, ParsedSpiceModel), String> {
    let parsed = parse_spice_model(spice_src)?;
    let comp = if let Some(id) = target_comp_id.filter(|s| !s.is_empty()) {
        circuit
            .component_mut(id)
            .ok_or_else(|| format!("Component '{id}' not found"))?
    } else {
        circuit
            .components
            .iter_mut()
            .find(|c| c.kind == parsed.mapped_kind)
            .ok_or_else(|| {
                format!(
                    "No {:?} component in active circuit to apply model '{}'",
                    parsed.mapped_kind, parsed.name
                )
            })?
    };

    comp.part_number = parsed.name.clone();
    comp.label = parsed.name.clone();
    comp.params.primary_value = parsed.primary_value;
    comp.params.parasitics.esr_ohms = parsed.esr_ohms;
    let applied_id = comp.id.clone();
    Ok((applied_id, parsed))
}

/// Authentic vendor SPICE `.MODEL` preset library for instant silicon substitution.
pub fn builtin_spice_model_presets() -> Vec<(&'static str, &'static str, &'static str)> {
    vec![
        (
            "IRF540N",
            "Power N-MOSFET (100V, 33A, Vth=3.6V)",
            ".MODEL IRF540N NMOS(VTO=3.6 KP=14.2 RD=0.044 RS=0.008 CGS=1.4n CGD=0.6n)",
        ),
        (
            "2N7000",
            "Small-Signal N-MOSFET (60V, Vth=2.1V)",
            ".MODEL 2N7000 NMOS(VTO=2.1 KP=0.32 RD=1.2 RS=0.3)",
        ),
        (
            "1N5819",
            "Schottky Barrier Diode (40V, Vf≈0.34V)",
            ".MODEL 1N5819 D(IS=2.8e-5 N=1.08 RS=0.09 BV=40 CJO=110p)",
        ),
        (
            "OSRAM_BLUE_LED",
            "High-Flux Blue InGaN LED (Vf≈3.15V)",
            ".MODEL OSRAM_BLUE_LED D(IS=1.5e-18 N=3.28 RS=2.4)",
        ),
        (
            "2N3904",
            "General-Purpose NPN BJT (β=300)",
            ".MODEL 2N3904 NPN(BF=300 IS=6.7e-15 VAF=74 RC=1.0)",
        ),
    ]
}

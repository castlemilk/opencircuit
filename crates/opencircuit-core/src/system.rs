//! Pillar 10: Multi-Board System Assemblies (`opencircuit_system: v1`)
//!
//! Declares multi-PCB hardware assemblies whose constituent boards (inline YAML or built-in presets)
//! are linked end-to-end by off-board connectors and multi-conductor cable harnesses.
//!
//! Performs:
//! - `SYS-501`: Cross-board connector mating, pin existence, net continuity & GND-to-power cross-short checks
//! - `SYS-502`: Temperature-adjusted ASTM B258 copper IR voltage drop (`mV`), copper power loss (`mW`), and ampacity checks
//! - Consolidated System BOM rollup (populated PCB components × quantity + connectors + cable harnesses)
//! - Production `system_bom.csv` & `system_wirelist.csv` export
//! - Deterministic RFC-8785 `system_sha256` receipt across all boards & interconnects

use crate::canonical::{build_canonical_snapshot, sha256_hex, to_canonical_json};
use crate::drc::run_drc_erc;
use crate::enclosure::component_height_mm;
use crate::layout::component_courtyard_half;
use crate::model::{Circuit, ConnectorFamily, ConnectorSide, ConnectorSpec, HarnessSpec};
use crate::presets::load_preset;
use crate::yaml_ir::compile_yaml;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

fn default_sys_version() -> String {
    "v1".into()
}

fn default_ambient_c() -> f64 {
    25.0
}

fn default_board_qty() -> u32 {
    1
}

fn default_len_mm() -> f64 {
    300.0
}

fn default_awg() -> u8 {
    22
}

fn default_color() -> String {
    "BK".into()
}

fn default_jacket() -> String {
    "Silicone".into()
}

fn default_wall_mm() -> f64 {
    2.0
}

fn default_enc_clearance_mm() -> f64 {
    1.0
}

fn default_enc_origin() -> [f64; 3] {
    [0.0, 0.0, -2.0]
}

/// Housing shell material driving natural convective heat transfer coefficient (`W/m²·K`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum EnclosureMaterial {
    #[default]
    AluminumCnc,
    SteelSheet,
    AbsPlastic,
    Polycarbonate,
}

impl EnclosureMaterial {
    pub fn label(&self) -> &'static str {
        match self {
            Self::AluminumCnc => "Aluminum CNC",
            Self::SteelSheet => "Sheet Steel",
            Self::AbsPlastic => "ABS Plastic",
            Self::Polycarbonate => "Polycarbonate",
        }
    }

    /// Natural convection + radiation effective film coefficient (`W/m²·K`).
    pub fn h_natural_w_m2k(&self) -> f64 {
        match self {
            Self::AluminumCnc => 12.0,
            Self::SteelSheet => 10.0,
            Self::AbsPlastic => 6.5,
            Self::Polycarbonate => 6.0,
        }
    }
}

/// Optional mechanical housing envelope for multi-board 3D clearance (`SYS-503`) & thermal coupling (`SYS-504`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemEnclosureSpec {
    #[serde(default)]
    pub name: String,
    pub inner_width_mm: f64,
    pub inner_depth_mm: f64,
    pub inner_height_mm: f64,
    #[serde(default = "default_wall_mm")]
    pub wall_thickness_mm: f64,
    #[serde(default = "default_enc_clearance_mm")]
    pub min_clearance_mm: f64,
    /// Inner cavity center X/Y and floor elevation Z in mm (`[cx, cy, z_floor]`).
    #[serde(default = "default_enc_origin")]
    pub origin_mm: [f64; 3],
    #[serde(default)]
    pub material: EnclosureMaterial,
    /// Forced ventilation airflow through enclosure in CFM (`0.0` = sealed natural convection).
    #[serde(default)]
    pub airflow_cfm: f64,
    /// Optional maximum allowable steady-state enclosed air temperature (`°C` — `SYS-504`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cavity_temp_c: Option<f64>,
    /// Optional maximum allowable coupled board peak junction temperature (`°C` — `SYS-504`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_board_junction_c: Option<f64>,
}

/// Multi-board coupled enclosure thermal & airflow summary (`SYS-504`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemThermalSummary {
    pub total_power_w: f64,
    pub harness_power_w: f64,
    pub ambient_temp_c: f64,
    pub cavity_temp_c: f64,
    pub cavity_rise_c: f64,
    pub peak_junction_c: f64,
    pub airflow_cfm: f64,
    pub enclosure_material: String,
    pub thermal_conductance_w_per_k: f64,
    pub passed: bool,
}

/// Multi-board mechanical enclosure fit summary (`SYS-503`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemEnclosureSummary {
    pub name: String,
    pub inner_mm: [f64; 3],
    pub used_envelope_mm: [f64; 3],
    pub min_margin_mm: f64,
    pub passed: bool,
    pub collision_count: usize,
}

/// Top-level multi-board hardware system manifest (`opencircuit_system: v1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemManifest {
    #[serde(default = "default_sys_version")]
    pub opencircuit_system: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_ambient_c")]
    pub ambient_temp_c: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<SystemEnclosureSpec>,
    #[serde(default)]
    pub boards: Vec<SystemBoardNode>,
    #[serde(default)]
    pub interconnects: Vec<SystemInterconnect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub system_assertions: Vec<SystemAssertion>,
}

/// Single PCB instance inside a multi-board system assembly.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemBoardNode {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub position_3d_mm: [f64; 3],
    #[serde(default)]
    pub rotation_deg: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circuit_yaml: Option<String>,
    #[serde(default = "default_board_qty")]
    pub quantity: u32,
    /// Optional declared worst-case board thermal dissipation (W) for `SYS-504` enclosure heat balance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power_w: Option<f64>,
}

/// Single conductor linking a pin on `from_board.from_connector` to `to_board.to_connector`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemWireLink {
    pub id: String,
    pub from_pin: u32,
    pub to_pin: u32,
    pub net: String,
    #[serde(default = "default_awg")]
    pub awg: u8,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub estimated_current_a: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_vdrop_mv: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub twisted_pair_group: Option<String>,
}

/// Multi-conductor cable harness interconnecting two boards in the system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemInterconnect {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub from_board: String,
    pub from_connector: String,
    pub to_board: String,
    pub to_connector: String,
    #[serde(default = "default_len_mm")]
    pub length_mm: f64,
    #[serde(default)]
    pub shielded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shield_net: Option<String>,
    #[serde(default = "default_jacket")]
    pub jacket: String,
    #[serde(default)]
    pub wires: Vec<SystemWireLink>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemAssertionKind {
    MaxWireVdropMv,
    MaxWireAmpacityPct,
    MaxHarnessLossMw,
    ZeroInterconnectErrors,
    EnclosureFit,
    MaxCavityTempC,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemAssertion {
    pub id: String,
    pub kind: SystemAssertionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default)]
    pub limit: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemIssue {
    pub code: String,
    pub severity: String,
    pub scope: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemBoardSummary {
    pub id: String,
    pub name: String,
    pub quantity: u32,
    pub component_count: usize,
    pub connector_count: usize,
    pub drc_errors: usize,
    /// Shorts, open nets and unresolved copper found by the net-by-net copper audit.
    #[serde(default)]
    pub copper_faults: usize,
    pub source_sha256: String,
    pub sim_semantic_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemWireOutcome {
    pub interconnect_id: String,
    pub wire_id: String,
    pub from_endpoint: String,
    pub to_endpoint: String,
    pub net: String,
    pub awg: u8,
    pub color: String,
    pub length_mm: f64,
    pub resistance_mohm: f64,
    pub estimated_current_a: f64,
    pub vdrop_mv: f64,
    pub power_loss_mw: f64,
    pub ampacity_a: f64,
    pub ampacity_utilization_pct: f64,
    pub passed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemBomRow {
    pub category: String,
    pub part_key: String,
    pub description: String,
    pub total_qty: u32,
    pub boards: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemAssertionOutcome {
    pub id: String,
    pub passed: bool,
    pub measured: f64,
    pub limit: f64,
    pub detail: String,
}

/// Complete verification report, consolidated BOM & canonical SHA-256 receipt for a multi-board system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemVerificationReport {
    pub schema: String,
    pub system_id: String,
    pub name: String,
    pub ambient_temp_c: f64,
    pub system_sha256: String,
    pub passed: bool,
    pub error_count: usize,
    pub warning_count: usize,
    pub board_count: usize,
    pub interconnect_count: usize,
    pub total_wires: usize,
    pub total_harness_loss_mw: f64,
    pub worst_vdrop_mv: f64,
    pub worst_ampacity_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<SystemEnclosureSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal: Option<SystemThermalSummary>,
    pub boards: Vec<SystemBoardSummary>,
    pub wires: Vec<SystemWireOutcome>,
    pub issues: Vec<SystemIssue>,
    pub assertions: Vec<SystemAssertionOutcome>,
    pub bom: Vec<SystemBomRow>,
    pub system_bom_csv: String,
    pub system_wirelist_csv: String,
}

fn is_ground_net_name(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    up == "GND" || up == "VSS" || up == "AGND" || up == "DGND" || up == "PGND" || up.ends_with("_GND")
}

fn is_power_rail_name(name: &str) -> bool {
    let up = name.to_ascii_uppercase();
    !is_ground_net_name(&up)
        && (up.starts_with("VCC")
            || up.starts_with("VDD")
            || up.starts_with("VIN")
            || up.starts_with("VBUS")
            || up.contains("3V3")
            || up.contains("5V")
            || up.contains("12V")
            || up.contains("24V"))
}

/// Parses a YAML or JSON `opencircuit_system: v1` manifest.
pub fn parse_system_manifest(source: &str) -> Result<SystemManifest, String> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("Empty system manifest".into());
    }
    if trimmed.starts_with('{') {
        serde_json::from_str::<SystemManifest>(trimmed)
            .map_err(|e| format!("Invalid system JSON: {e}"))
    } else {
        serde_yaml::from_str::<SystemManifest>(trimmed)
            .map_err(|e| format!("Invalid system YAML: {e}"))
    }
}

/// Compiles every board in `manifest` (resolving inline `circuit_yaml` or built-in `preset_id`).
pub fn compile_system_boards(manifest: &SystemManifest) -> Result<Vec<(SystemBoardNode, Circuit)>, String> {
    let mut out = Vec::with_capacity(manifest.boards.len());
    for b in &manifest.boards {
        let circuit = if let Some(yaml) = &b.circuit_yaml {
            let (c, _diags) = compile_yaml(yaml)
                .map_err(|e| format!("Board '{}' YAML compile failed: {e}", b.id))?;
            c
        } else if let Some(pid) = &b.preset_id {
            load_preset(pid)
                .ok_or_else(|| format!("Board '{}' references unknown preset '{}'", b.id, pid))?
        } else {
            return Err(format!(
                "Board '{}' must specify either `preset_id` or `circuit_yaml`",
                b.id
            ));
        };
        out.push((b.clone(), circuit));
    }
    Ok(out)
}

/// Compiles every constituent board in `manifest`, validates cross-board continuity (`SYS-501`),
/// copper IR drop / ampacity (`SYS-502`), 3D enclosure clearance (`SYS-503`), and coupled thermal rise (`SYS-504`).
pub fn compile_and_verify_system(manifest: &SystemManifest) -> Result<SystemVerificationReport, String> {
    compile_and_verify_system_with_powers(manifest, None)
}

/// Same as `compile_and_verify_system`, optionally accepting MNA-simulated `(total_power_w, peak_delta_t_c)`
/// per board ID so `SYS-504` couples real electrical dissipation into the enclosed cavity temperature rise!
pub fn compile_and_verify_system_with_powers(
    manifest: &SystemManifest,
    sim_board_thermal: Option<&HashMap<String, (f64, f64)>>,
) -> Result<SystemVerificationReport, String> {
    let boards = compile_system_boards(manifest)?;
    verify_compiled_system(manifest, &boards, sim_board_thermal)
}

/// Zero-recompile multi-board system verifier operating directly on pre-compiled `(SystemBoardNode, Circuit)` pairs.
pub fn verify_compiled_system(
    manifest: &SystemManifest,
    boards: &[(SystemBoardNode, Circuit)],
    sim_board_thermal: Option<&HashMap<String, (f64, f64)>>,
) -> Result<SystemVerificationReport, String> {
    verify_compiled_system_with_artifacts(manifest, boards, sim_board_thermal).map(|(rep, _)| rep)
}

struct CompiledBoardArtifacts {
    copper: crate::copper::ResolvedCopper,
    audit: crate::copper::CopperAudit,
    snapshot: crate::canonical::CanonicalDesignSnapshot,
}

fn verify_compiled_system_with_artifacts(
    manifest: &SystemManifest,
    boards: &[(SystemBoardNode, Circuit)],
    sim_board_thermal: Option<&HashMap<String, (f64, f64)>>,
) -> Result<(SystemVerificationReport, Vec<CompiledBoardArtifacts>), String> {
    let mut compiled: HashMap<&str, &Circuit> = HashMap::with_capacity(boards.len());
    let mut board_summaries: Vec<SystemBoardSummary> = Vec::with_capacity(boards.len());
    let mut board_artifacts: Vec<CompiledBoardArtifacts> = Vec::with_capacity(boards.len());
    let mut issues: Vec<SystemIssue> = Vec::new();
    let mut bom_acc: BTreeMap<(String, String), (String, u32, Vec<String>)> = BTreeMap::new();

    // 1. Aggregate component + connector BOM & DRC/canonical receipts from pre-compiled boards
    for (b, circuit) in boards {
        let qty = b.quantity.max(1);
        let drc = run_drc_erc(circuit, None);
        let snap = build_canonical_snapshot(circuit);

        // Board PCB bare-board BOM line
        {
            let key = ("PCB".to_string(), format!("{} ({:.0}x{:.0}mm {}L)", b.id, circuit.board.width_mm, circuit.board.height_mm, circuit.board.layer_count));
            let entry = bom_acc.entry(key).or_insert_with(|| (circuit.name.clone(), 0, Vec::new()));
            entry.1 += qty;
            if !entry.2.contains(&b.id) {
                entry.2.push(b.id.clone());
            }
        }

        // Populated components (skip DNP)
        for comp in &circuit.components {
            if comp.metadata.get("dnp").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
                continue;
            }
            let part_key = if !comp.part_number.trim().is_empty() {
                comp.part_number.trim().to_string()
            } else {
                format!("{:?} {}", comp.kind, comp.label.trim())
            };
            let desc = if !comp.label.trim().is_empty() {
                comp.label.trim().to_string()
            } else {
                format!("{:?}", comp.kind)
            };
            let entry = bom_acc
                .entry(("Component".to_string(), part_key))
                .or_insert_with(|| (desc, 0, Vec::new()));
            entry.1 += qty;
            if !entry.2.contains(&b.id) {
                entry.2.push(b.id.clone());
            }
        }

        // Off-board connectors
        for cn in &circuit.connectors {
            let part_key = if !cn.mpn.trim().is_empty() {
                cn.mpn.trim().to_string()
            } else {
                format!("{}-{}P", cn.family.label(), cn.pins.len())
            };
            let desc = format!("{} {}P ({})", cn.family.label(), cn.pins.len(), cn.label);
            let entry = bom_acc
                .entry(("Connector".to_string(), part_key))
                .or_insert_with(|| (desc, 0, Vec::new()));
            entry.1 += qty;
            if !entry.2.contains(&b.id) {
                entry.2.push(b.id.clone());
            }
        }

        let copper = crate::copper::resolve_pours(circuit);
        let audit = crate::copper::audit_resolved_copper(circuit, &copper);
        let copper_faults = audit.shorts + audit.open_nets + audit.unresolved;

        board_summaries.push(SystemBoardSummary {
            id: b.id.clone(),
            name: if b.name.is_empty() { circuit.name.clone() } else { b.name.clone() },
            quantity: qty,
            component_count: circuit.components.len(),
            connector_count: circuit.connectors.len(),
            drc_errors: drc.error_count,
            copper_faults,
            source_sha256: snap.source_sha256.clone(),
            sim_semantic_sha256: snap.sim_semantic_sha256.clone(),
        });
        board_artifacts.push(CompiledBoardArtifacts {
            copper,
            audit,
            snapshot: snap,
        });
        compiled.insert(b.id.as_str(), circuit);
    }

    // 2. Verify Cross-Board Interconnects (`SYS-501` continuity & `SYS-502` thermal-adjusted copper IR drop)
    // Copper temperature coefficient α_Cu = 0.00393 /°C referenced to 20°C
    let temp_factor = (1.0 + 0.00393 * (manifest.ambient_temp_c - 20.0)).max(0.5);
    let mut wire_outcomes: Vec<SystemWireOutcome> = Vec::new();
    let mut total_harness_loss_mw = 0.0f64;
    let mut worst_vdrop_mv = 0.0f64;
    let mut worst_ampacity_pct = 0.0f64;

    for ic in &manifest.interconnects {
        // Harness BOM line
        {
            let key = ("Harness".to_string(), format!("{} ({:.0}mm {}W)", ic.id, ic.length_mm, ic.wires.len()));
            let desc = format!(
                "{} · {} -> {} ({}{})",
                if ic.name.is_empty() { &ic.id } else { &ic.name },
                ic.from_board,
                ic.to_board,
                ic.jacket,
                if ic.shielded { ", Shielded" } else { "" }
            );
            let entry = bom_acc.entry(key).or_insert_with(|| (desc, 0, Vec::new()));
            entry.1 += 1;
            entry.2.push(format!("{}->{}", ic.from_board, ic.to_board));
        }

        let from_board = compiled.get(ic.from_board.as_str()).copied();
        let to_board = compiled.get(ic.to_board.as_str()).copied();
        if from_board.is_none() {
            issues.push(SystemIssue {
                code: "SYS-501".into(),
                severity: "error".into(),
                scope: ic.id.clone(),
                message: format!("Interconnect '{}' references unknown from_board '{}'", ic.id, ic.from_board),
            });
        }
        if to_board.is_none() {
            issues.push(SystemIssue {
                code: "SYS-501".into(),
                severity: "error".into(),
                scope: ic.id.clone(),
                message: format!("Interconnect '{}' references unknown to_board '{}'", ic.id, ic.to_board),
            });
        }

        fn find_conn<'a>(c: Option<&'a Circuit>, cid: &str) -> Option<&'a ConnectorSpec> {
            c.and_then(|board| board.connectors.iter().find(|cn| cn.id == cid))
        }
        let from_conn = find_conn(from_board, &ic.from_connector);
        let to_conn = find_conn(to_board, &ic.to_connector);

        if from_board.is_some() && from_conn.is_none() {
            issues.push(SystemIssue {
                code: "SYS-501".into(),
                severity: "error".into(),
                scope: ic.id.clone(),
                message: format!(
                    "Interconnect '{}' references missing connector '{}' on board '{}'",
                    ic.id, ic.from_connector, ic.from_board
                ),
            });
        }
        if to_board.is_some() && to_conn.is_none() {
            issues.push(SystemIssue {
                code: "SYS-501".into(),
                severity: "error".into(),
                scope: ic.id.clone(),
                message: format!(
                    "Interconnect '{}' references missing connector '{}' on board '{}'",
                    ic.id, ic.to_connector, ic.to_board
                ),
            });
        }
        if let (Some(fc), Some(tc)) = (from_conn, to_conn) {
            if fc.family != tc.family {
                issues.push(SystemIssue {
                    code: "SYS-501".into(),
                    severity: "warning".into(),
                    scope: ic.id.clone(),
                    message: format!(
                        "Interconnect '{}' mates differing connector families ({} vs {}) — verify adapter crimp",
                        ic.id,
                        fc.family.label(),
                        tc.family.label()
                    ),
                });
            }
        }
        if ic.shielded && ic.shield_net.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
            issues.push(SystemIssue {
                code: "SYS-501".into(),
                severity: "warning".into(),
                scope: ic.id.clone(),
                message: format!("Shielded interconnect '{}' has no shield_net termination", ic.id),
            });
        }

        for w in &ic.wires {
            let mut wire_ok = true;
            let from_pin = from_conn.and_then(|c| c.pins.iter().find(|p| p.pin == w.from_pin));
            let to_pin = to_conn.and_then(|c| c.pins.iter().find(|p| p.pin == w.to_pin));

            if from_conn.is_some() && from_pin.is_none() {
                wire_ok = false;
                issues.push(SystemIssue {
                    code: "SYS-501".into(),
                    severity: "error".into(),
                    scope: format!("{}.{}", ic.id, w.id),
                    message: format!(
                        "Wire '{}' references missing pin {} on {}.{}",
                        w.id, w.from_pin, ic.from_board, ic.from_connector
                    ),
                });
            }
            if to_conn.is_some() && to_pin.is_none() {
                wire_ok = false;
                issues.push(SystemIssue {
                    code: "SYS-501".into(),
                    severity: "error".into(),
                    scope: format!("{}.{}", ic.id, w.id),
                    message: format!(
                        "Wire '{}' references missing pin {} on {}.{}",
                        w.id, w.to_pin, ic.to_board, ic.to_connector
                    ),
                });
            }

            if let (Some(fp), Some(tp)) = (from_pin, to_pin) {
                // Detect catastrophic GND <-> Power rail cross-board short!
                if (is_ground_net_name(&fp.net) && is_power_rail_name(&tp.net))
                    || (is_power_rail_name(&fp.net) && is_ground_net_name(&tp.net))
                {
                    wire_ok = false;
                    issues.push(SystemIssue {
                        code: "SYS-501".into(),
                        severity: "error".into(),
                        scope: format!("{}.{}", ic.id, w.id),
                        message: format!(
                            "Polarity/rail short on wire '{}': {}.{} ({}) wired to {}.{} ({})",
                            w.id, ic.from_board, fp.pin, fp.net, ic.to_board, tp.pin, tp.net
                        ),
                    });
                }
            }

            // ASTM B258 copper resistance adjusted for system ambient temperature
            let r_ohms = HarnessSpec::wire_resistance_ohms(w.awg, ic.length_mm) * temp_factor;
            let r_mohm = r_ohms * 1000.0;
            let current = w.estimated_current_a.abs();
            let vdrop_mv = current * r_mohm;
            let power_loss_mw = current * current * r_mohm;
            let ampacity_a = HarnessSpec::wire_ampacity_a(w.awg);
            let ampacity_pct = if ampacity_a > 1e-6 {
                (current / ampacity_a) * 100.0
            } else {
                0.0
            };

            total_harness_loss_mw += power_loss_mw;
            worst_vdrop_mv = worst_vdrop_mv.max(vdrop_mv);
            worst_ampacity_pct = worst_ampacity_pct.max(ampacity_pct);

            if let Some(lim_mv) = w.max_vdrop_mv {
                if vdrop_mv > lim_mv + 1e-6 {
                    wire_ok = false;
                    issues.push(SystemIssue {
                        code: "SYS-502".into(),
                        severity: "error".into(),
                        scope: format!("{}.{}", ic.id, w.id),
                        message: format!(
                            "Wire '{}' ({} AWG, {:.0}mm @ {:.2}A) IR drop {:.1}mV exceeds limit {:.1}mV",
                            w.id, w.awg, ic.length_mm, current, vdrop_mv, lim_mv
                        ),
                    });
                }
            }
            if ampacity_pct > 100.0 + 1e-6 {
                wire_ok = false;
                issues.push(SystemIssue {
                    code: "SYS-502".into(),
                    severity: "error".into(),
                    scope: format!("{}.{}", ic.id, w.id),
                    message: format!(
                        "Wire '{}' ({} AWG, {:.2}A rated) overloaded at {:.2}A ({:.0}%)",
                        w.id, w.awg, ampacity_a, current, ampacity_pct
                    ),
                });
            } else if ampacity_pct > 80.0 {
                issues.push(SystemIssue {
                    code: "SYS-502".into(),
                    severity: "warning".into(),
                    scope: format!("{}.{}", ic.id, w.id),
                    message: format!(
                        "Wire '{}' ({} AWG) running at {:.0}% of chassis ampacity ({:.2}A / {:.2}A)",
                        w.id, w.awg, ampacity_pct, current, ampacity_a
                    ),
                });
            }

            wire_outcomes.push(SystemWireOutcome {
                interconnect_id: ic.id.clone(),
                wire_id: w.id.clone(),
                from_endpoint: format!("{}.{}.{}", ic.from_board, ic.from_connector, w.from_pin),
                to_endpoint: format!("{}.{}.{}", ic.to_board, ic.to_connector, w.to_pin),
                net: w.net.clone(),
                awg: w.awg,
                color: w.color.clone(),
                length_mm: ic.length_mm,
                resistance_mohm: (r_mohm * 100.0).round() / 100.0,
                estimated_current_a: current,
                vdrop_mv: (vdrop_mv * 100.0).round() / 100.0,
                power_loss_mw: (power_loss_mw * 100.0).round() / 100.0,
                ampacity_a,
                ampacity_utilization_pct: (ampacity_pct * 10.0).round() / 10.0,
                passed: wire_ok,
            });
        }
    }

    // 2b. Multi-Board 3D Mechanical Enclosure Clearance Check (`SYS-503`)
    let enclosure_summary = manifest.enclosure.as_ref().map(|enc| {
        let min_x = enc.origin_mm[0] - enc.inner_width_mm * 0.5;
        let max_x = enc.origin_mm[0] + enc.inner_width_mm * 0.5;
        let min_y = enc.origin_mm[1] - enc.inner_depth_mm * 0.5;
        let max_y = enc.origin_mm[1] + enc.inner_depth_mm * 0.5;
        let min_z = enc.origin_mm[2];
        let max_z = enc.origin_mm[2] + enc.inner_height_mm;

        let mut used_min = [f64::INFINITY; 3];
        let mut used_max = [f64::NEG_INFINITY; 3];
        let mut worst_margin = f64::INFINITY;
        let mut collision_count = 0usize;

        let mut check_aabb = |scope: String, bmin: [f64; 3], bmax: [f64; 3]| {
            for k in 0..3 {
                used_min[k] = used_min[k].min(bmin[k]);
                used_max[k] = used_max[k].max(bmax[k]);
            }
            let margins = [
                ("left wall (-X)", bmin[0] - min_x),
                ("right wall (+X)", max_x - bmax[0]),
                ("front wall (-Y)", bmin[1] - min_y),
                ("rear wall (+Y)", max_y - bmax[1]),
                ("floor (-Z)", bmin[2] - min_z),
                ("lid/ceiling (+Z)", max_z - bmax[2]),
            ];
            for (wall, m) in margins {
                worst_margin = worst_margin.min(m);
                if m < -1e-4 {
                    collision_count += 1;
                    issues.push(SystemIssue {
                        code: "SYS-503".into(),
                        severity: "error".into(),
                        scope: scope.clone(),
                        message: format!(
                            "Enclosure interference: '{}' protrudes {:.2}mm past {} ({:.0}×{:.0}×{:.0}mm cavity)",
                            scope, -m, wall, enc.inner_width_mm, enc.inner_depth_mm, enc.inner_height_mm
                        ),
                    });
                } else if m < enc.min_clearance_mm - 1e-4 {
                    issues.push(SystemIssue {
                        code: "SYS-503".into(),
                        severity: "warning".into(),
                        scope: scope.clone(),
                        message: format!(
                            "Tight enclosure clearance: '{}' is {:.2}mm from {} (recommended >= {:.1}mm)",
                            scope, m, wall, enc.min_clearance_mm
                        ),
                    });
                }
            }
        };

        for b in &manifest.boards {
            let Some(&c) = compiled.get(b.id.as_str()) else { continue };
            let ox = b.position_3d_mm[0];
            let oy = b.position_3d_mm[1];
            let oz = b.position_3d_mm[2];
            let bt = c.board.thickness_mm;
            let (bs, bc) = b.rotation_deg[2].to_radians().sin_cos();
            let hw = (c.board.width_mm * 0.5 * bc.abs() + c.board.height_mm * 0.5 * bs.abs()).max(1.0);
            let hd = (c.board.width_mm * 0.5 * bs.abs() + c.board.height_mm * 0.5 * bc.abs()).max(1.0);

            check_aabb(
                format!("{}.PCB", b.id),
                [ox - hw, oy - hd, oz - bt * 0.5],
                [ox + hw, oy + hd, oz + bt * 0.5],
            );

            for comp in &c.components {
                if comp.metadata.get("dnp").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
                    continue;
                }
                let (cx_h, cy_h) = component_courtyard_half(comp);
                let ch = component_height_mm(comp.footprint);
                let wx = ox + comp.position_mm.x * bc - comp.position_mm.y * bs;
                let wy = oy + comp.position_mm.x * bs + comp.position_mm.y * bc;
                check_aabb(
                    format!("{}.{}", b.id, comp.id),
                    [wx - cx_h, wy - cy_h, oz + bt * 0.5],
                    [wx + cx_h, wy + cy_h, oz + bt * 0.5 + ch],
                );
            }

            for cn in &c.connectors {
                let n_pins = cn.pins.len().max(2) as f64;
                let bl = (n_pins * cn.family.pitch_mm() + 2.6).clamp(5.0, 32.0) * 0.5;
                let bw = match cn.family {
                    ConnectorFamily::Xt60 => 4.0,
                    ConnectorFamily::UsbC => 3.7,
                    ConnectorFamily::TerminalBlock => 3.8,
                    _ => 2.8,
                };
                let bh = match cn.family {
                    ConnectorFamily::UsbC => 3.2,
                    ConnectorFamily::PinHeader => 2.6,
                    _ => 5.8,
                };
                let wx = ox + cn.position_mm.x * bc - cn.position_mm.y * bs;
                let wy = oy + cn.position_mm.x * bs + cn.position_mm.y * bc;
                let (z0, z1) = match cn.side {
                    ConnectorSide::Bottom => (oz - bt * 0.5 - bh, oz - bt * 0.5),
                    ConnectorSide::Top | ConnectorSide::Edge => (oz + bt * 0.5, oz + bt * 0.5 + bh),
                };
                check_aabb(
                    format!("{}.{}", b.id, cn.id),
                    [wx - bw, wy - bl, z0],
                    [wx + bw, wy + bl, z1],
                );
            }
        }

        let used_env = if used_min[0].is_finite() {
            [
                ((used_max[0] - used_min[0]) * 10.0).round() / 10.0,
                ((used_max[1] - used_min[1]) * 10.0).round() / 10.0,
                ((used_max[2] - used_min[2]) * 10.0).round() / 10.0,
            ]
        } else {
            [0.0; 3]
        };
        let min_m = if worst_margin.is_finite() {
            (worst_margin * 100.0).round() / 100.0
        } else {
            0.0
        };
        SystemEnclosureSummary {
            name: if enc.name.is_empty() { "System Housing".into() } else { enc.name.clone() },
            inner_mm: [enc.inner_width_mm, enc.inner_depth_mm, enc.inner_height_mm],
            used_envelope_mm: used_env,
            min_margin_mm: min_m,
            passed: collision_count == 0,
            collision_count,
        }
    });

    // 2c. Coupled Multi-Board Enclosure Thermal & Airflow Balance (`SYS-504`)
    let thermal_summary = {
        let mut boards_power_w = 0.0f64;
        let mut max_board_dt_c = 0.0f64;
        for b in &manifest.boards {
            let qty = b.quantity.max(1) as f64;
            let (pw, dt) = if let Some((sim_p, sim_dt)) =
                sim_board_thermal.and_then(|m| m.get(&b.id)).copied()
            {
                (b.power_w.unwrap_or(sim_p.max(0.05)), sim_dt.max(0.0))
            } else if let Some(declared_p) = b.power_w {
                (declared_p.max(0.0), declared_p.max(0.0) * 6.5)
            } else if let Some(&c) = compiled.get(b.id.as_str()) {
                // Conservative baseline power estimate from active parts when MNA is not supplied
                let est_p = (c.components.len() as f64 * 0.08).clamp(0.15, 2.5);
                (est_p, est_p * 6.0)
            } else {
                (0.2, 1.5)
            };
            boards_power_w += pw * qty;
            max_board_dt_c = max_board_dt_c.max(dt);
        }
        let harness_power_w = total_harness_loss_mw * 1e-3;
        let total_power_w = boards_power_w + harness_power_w;

        manifest.enclosure.as_ref().map(|enc| {
            let ow = (enc.inner_width_mm + 2.0 * enc.wall_thickness_mm).max(10.0);
            let od = (enc.inner_depth_mm + 2.0 * enc.wall_thickness_mm).max(10.0);
            let oh = (enc.inner_height_mm + 2.0 * enc.wall_thickness_mm).max(5.0);
            let area_m2 = 2.0 * (ow * od + ow * oh + od * oh) * 1e-6;
            let cfm = enc.airflow_cfm.max(0.0);
            let h_eff = enc.material.h_natural_w_m2k() * (1.0 + 0.45 * cfm.sqrt());
            // Air mass-flow enthalpy removal: m_dot * c_p ≈ 0.560 W/K per CFM at sea-level air
            let g_total = (h_eff * area_m2 + 0.560 * cfm).max(0.05);
            let cavity_rise_c = total_power_w / g_total;
            let cavity_temp_c = manifest.ambient_temp_c + cavity_rise_c;
            let peak_junction_c = cavity_temp_c + max_board_dt_c;

            let mut thermal_ok = true;
            if let Some(max_cav) = enc.max_cavity_temp_c {
                if cavity_temp_c > max_cav + 1e-4 {
                    thermal_ok = false;
                    issues.push(SystemIssue {
                        code: "SYS-504".into(),
                        severity: "error".into(),
                        scope: "enclosure.thermal".into(),
                        message: format!(
                            "Enclosed cavity temperature {:.1}°C (+{:.1}°C rise @ {:.2}W, {:.1} CFM) exceeds limit {:.1}°C",
                            cavity_temp_c, cavity_rise_c, total_power_w, cfm, max_cav
                        ),
                    });
                } else if cavity_temp_c > max_cav - 5.0 {
                    issues.push(SystemIssue {
                        code: "SYS-504".into(),
                        severity: "warning".into(),
                        scope: "enclosure.thermal".into(),
                        message: format!(
                            "Tight cavity thermal margin: {:.1}°C is within 5°C of limit {:.1}°C ({:.1} CFM)",
                            cavity_temp_c, max_cav, cfm
                        ),
                    });
                }
            }
            if let Some(max_tj) = enc.max_board_junction_c {
                if peak_junction_c > max_tj + 1e-4 {
                    thermal_ok = false;
                    issues.push(SystemIssue {
                        code: "SYS-504".into(),
                        severity: "error".into(),
                        scope: "enclosure.junction".into(),
                        message: format!(
                            "Coupled peak board junction {:.1}°C (cavity {:.1}°C + {:.1}°C self-heating) exceeds limit {:.1}°C",
                            peak_junction_c, cavity_temp_c, max_board_dt_c, max_tj
                        ),
                    });
                }
            }

            SystemThermalSummary {
                total_power_w: (total_power_w * 1000.0).round() / 1000.0,
                harness_power_w: (harness_power_w * 1000.0).round() / 1000.0,
                ambient_temp_c: manifest.ambient_temp_c,
                cavity_temp_c: (cavity_temp_c * 10.0).round() / 10.0,
                cavity_rise_c: (cavity_rise_c * 10.0).round() / 10.0,
                peak_junction_c: (peak_junction_c * 10.0).round() / 10.0,
                airflow_cfm: cfm,
                enclosure_material: enc.material.label().into(),
                thermal_conductance_w_per_k: (g_total * 1000.0).round() / 1000.0,
                passed: thermal_ok,
            }
        })
    };

    let error_count = issues.iter().filter(|i| i.severity == "error").count();
    let warning_count = issues.iter().filter(|i| i.severity == "warning").count();

    // 3. Evaluate system-level assertions
    let mut assertion_outcomes = Vec::with_capacity(manifest.system_assertions.len());
    for a in &manifest.system_assertions {
        let (measured, ok, detail) = match a.kind {
            SystemAssertionKind::MaxWireVdropMv => {
                let m = if let Some(tgt) = &a.target {
                    wire_outcomes
                        .iter()
                        .filter(|w| w.wire_id == *tgt || w.net == *tgt || w.interconnect_id == *tgt)
                        .map(|w| w.vdrop_mv)
                        .fold(0.0f64, f64::max)
                } else {
                    worst_vdrop_mv
                };
                (m, m <= a.limit + 1e-6, format!("{m:.2}mV <= {:.2}mV", a.limit))
            }
            SystemAssertionKind::MaxWireAmpacityPct => {
                let m = worst_ampacity_pct;
                (m, m <= a.limit + 1e-6, format!("{m:.1}% <= {:.1}%", a.limit))
            }
            SystemAssertionKind::MaxHarnessLossMw => {
                let m = (total_harness_loss_mw * 100.0).round() / 100.0;
                (m, m <= a.limit + 1e-6, format!("{m:.2}mW <= {:.2}mW", a.limit))
            }
            SystemAssertionKind::ZeroInterconnectErrors => {
                let m = error_count as f64;
                (m, error_count as f64 <= a.limit + 1e-6, format!("{error_count} errors <= {:.0}", a.limit))
            }
            SystemAssertionKind::EnclosureFit => {
                let hits = enclosure_summary.as_ref().map(|e| e.collision_count).unwrap_or(0) as f64;
                (hits, hits <= a.limit + 1e-6, format!("{hits:.0} collisions <= {:.0}", a.limit))
            }
            SystemAssertionKind::MaxCavityTempC => {
                let tc = thermal_summary
                    .as_ref()
                    .map(|t| t.cavity_temp_c)
                    .unwrap_or(manifest.ambient_temp_c);
                (tc, tc <= a.limit + 1e-6, format!("{tc:.1}°C <= {:.1}°C", a.limit))
            }
        };
        assertion_outcomes.push(SystemAssertionOutcome {
            id: a.id.clone(),
            passed: ok,
            measured,
            limit: a.limit,
            detail,
        });
    }

    // 4. Build consolidated System BOM & CSVs
    let bom: Vec<SystemBomRow> = bom_acc
        .into_iter()
        .map(|((category, part_key), (description, total_qty, boards))| SystemBomRow {
            category,
            part_key,
            description,
            total_qty,
            boards,
        })
        .collect();

    let mut bom_csv = String::with_capacity(1024);
    let _ = writeln!(bom_csv, "Category,PartKey,Description,TotalQty,Boards");
    for row in &bom {
        let _ = writeln!(
            bom_csv,
            "{},\"{}\",\"{}\",{},\"{}\"",
            row.category,
            row.part_key.replace('"', "'"),
            row.description.replace('"', "'"),
            row.total_qty,
            row.boards.join(";")
        );
    }

    let mut wl_csv = String::with_capacity(1024);
    let _ = writeln!(
        wl_csv,
        "Interconnect,WireID,From,To,Net,AWG,Color,Length_mm,Resistance_mOhm,Current_A,Vdrop_mV,Loss_mW,Ampacity_A,Util_Pct,Status"
    );
    for w in &wire_outcomes {
        let _ = writeln!(
            wl_csv,
            "{},{},{},{},{},{},{},{:.1},{:.2},{:.2},{:.2},{:.2},{:.2},{:.1},{}",
            w.interconnect_id,
            w.wire_id,
            w.from_endpoint,
            w.to_endpoint,
            w.net,
            w.awg,
            w.color,
            w.length_mm,
            w.resistance_mohm,
            w.estimated_current_a,
            w.vdrop_mv,
            w.power_loss_mw,
            w.ampacity_a,
            w.ampacity_utilization_pct,
            if w.passed { "PASS" } else { "FAIL" }
        );
    }

    // 5. Compute deterministic RFC-8785 system_sha256 over sorted board receipts + interconnect topology
    let mut board_hashes: Vec<(&str, &str, u32)> = board_summaries
        .iter()
        .map(|b| (b.id.as_str(), b.source_sha256.as_str(), b.quantity))
        .collect();
    board_hashes.sort_by(|a, b| a.0.cmp(b.0));

    let hash_payload = serde_json::json!({
        "schema": "opencircuit.system/v1",
        "system_id": manifest.id,
        "ambient_temp_mc": (manifest.ambient_temp_c * 1000.0).round() as i64,
        "enclosure": manifest.enclosure,
        "boards": board_hashes,
        "interconnects": manifest.interconnects,
    });
    let system_sha256 = sha256_hex(to_canonical_json(&hash_payload).as_bytes());

    let assertions_ok = assertion_outcomes.iter().all(|a| a.passed);
    let passed = error_count == 0 && assertions_ok;

    Ok((
        SystemVerificationReport {
            schema: "opencircuit.system/v1".into(),
            system_id: manifest.id.clone(),
            name: manifest.name.clone(),
            ambient_temp_c: manifest.ambient_temp_c,
            system_sha256,
            passed,
            error_count,
            warning_count,
            board_count: board_summaries.len(),
            interconnect_count: manifest.interconnects.len(),
            total_wires: wire_outcomes.len(),
            total_harness_loss_mw: (total_harness_loss_mw * 100.0).round() / 100.0,
            worst_vdrop_mv: (worst_vdrop_mv * 100.0).round() / 100.0,
            worst_ampacity_pct: (worst_ampacity_pct * 10.0).round() / 10.0,
            enclosure: enclosure_summary,
            thermal: thermal_summary,
            boards: board_summaries,
            wires: wire_outcomes,
            issues,
            assertions: assertion_outcomes,
            bom,
            system_bom_csv: bom_csv,
            system_wirelist_csv: wl_csv,
        },
        board_artifacts,
    ))
}

/// Renders an auditable multi-board Hardware System Sign-Off Dossier in Markdown (`system_signoff.md`)
/// covering every system verification gate (`Board DRC`, `COPPER`, `SYS-501`..`SYS-504`), canonical dual-hash
/// board receipts, cross-board IR drop table, system assertions, and consolidated System BOM.
pub fn export_system_signoff_markdown(rep: &SystemVerificationReport) -> String {
    let mut md = String::with_capacity(4096);
    let board_drc_total: usize = rep.boards.iter().map(|b| b.drc_errors).sum();
    let sys501_errs = rep.issues.iter().filter(|i| i.code == "SYS-501" && i.severity == "error").count();
    let sys502_errs = rep.issues.iter().filter(|i| i.code == "SYS-502" && i.severity == "error").count();
    let sys503_errs = rep.issues.iter().filter(|i| i.code == "SYS-503" && i.severity == "error").count();
    let sys504_errs = rep.issues.iter().filter(|i| i.code == "SYS-504" && i.severity == "error").count();

    let copper_total: usize = rep.boards.iter().map(|b| b.copper_faults).sum();

    let verdict = if rep.passed && board_drc_total == 0 && copper_total == 0 {
        "READY FOR SYSTEM RELEASE"
    } else {
        "BLOCKED — REQUIRES ENGINEERING ACTION"
    };

    let _ = writeln!(md, "# OpenCircuit Multi-Board System Sign-Off Dossier");
    let _ = writeln!(md);
    let _ = writeln!(md, "- **System**: `{}` — {}", rep.system_id, rep.name);
    let _ = writeln!(md, "- **Schema**: `{}`", rep.schema);
    let _ = writeln!(md, "- **Release Verdict**: **{}** ({} system errors, {} warnings, {} board DRC errors, {} copper faults)", verdict, rep.error_count, rep.warning_count, board_drc_total, copper_total);
    let _ = writeln!(md, "- **Ambient Environment**: `{:.1} °C` · **Boards**: `{}` · **Interconnects**: `{}` (`{}` wires)", rep.ambient_temp_c, rep.board_count, rep.interconnect_count, rep.total_wires);
    let _ = writeln!(md, "- **Deterministic `system_sha256`**: `{}`", rep.system_sha256);
    let _ = writeln!(md);

    let _ = writeln!(md, "## 1. System Verification Scorecard");
    let _ = writeln!(md);
    let _ = writeln!(md, "| Gate | Rule | Status | Key Telemetry |");
    let _ = writeln!(md, "|---|---|---|---|");
    let _ = writeln!(
        md,
        "| Board DRC/ERC | `DRC/ERC` | {} | {} total errors across {} PCBs |",
        if board_drc_total == 0 { "PASS" } else { "FAIL" },
        board_drc_total,
        rep.board_count
    );
    let _ = writeln!(
        md,
        "| Copper by Net | `COPPER` | {} | {} shorts, open nets or unresolved copper items across {} PCBs |",
        if copper_total == 0 { "PASS" } else { "FAIL" },
        copper_total,
        rep.board_count
    );
    let _ = writeln!(
        md,
        "| Interconnect Continuity & Polarity | `SYS-501` | {} | {} errors across {} harness wires |",
        if sys501_errs == 0 { "PASS" } else { "FAIL" },
        sys501_errs,
        rep.total_wires
    );
    let _ = writeln!(
        md,
        "| Cable IR Drop & Ampacity | `SYS-502` | {} | Worst ΔV={:.2} mV · Max Amp={:.1}% · Loss={:.1} mW |",
        if sys502_errs == 0 { "PASS" } else { "FAIL" },
        rep.worst_vdrop_mv,
        rep.worst_ampacity_pct,
        rep.total_harness_loss_mw
    );
    if let Some(enc) = &rep.enclosure {
        let _ = writeln!(
            md,
            "| 3D Mechanical Enclosure Fit | `SYS-503` | {} | {} ({:.0}×{:.0}×{:.0} mm) · Min margin {:.2} mm ({} collisions) |",
            if enc.passed && sys503_errs == 0 { "PASS" } else { "FAIL" },
            enc.name,
            enc.inner_mm[0],
            enc.inner_mm[1],
            enc.inner_mm[2],
            enc.min_margin_mm,
            enc.collision_count
        );
    } else {
        let _ = writeln!(md, "| 3D Mechanical Enclosure Fit | `SYS-503` | N/A | No `enclosure:` declared |");
    }
    if let Some(th) = &rep.thermal {
        let _ = writeln!(
            md,
            "| Coupled Enclosure Thermal & Airflow | `SYS-504` | {} | Cavity {:.1}°C (+{:.1}°C) · Peak Tj {:.1}°C · {:.2} W @ {:.1} CFM ({}) |",
            if th.passed && sys504_errs == 0 { "PASS" } else { "FAIL" },
            th.cavity_temp_c,
            th.cavity_rise_c,
            th.peak_junction_c,
            th.total_power_w,
            th.airflow_cfm,
            th.enclosure_material
        );
    } else {
        let _ = writeln!(md, "| Coupled Enclosure Thermal & Airflow | `SYS-504` | N/A | No `enclosure:` declared |");
    }
    let _ = writeln!(md);

    let _ = writeln!(md, "## 2. Constituent PCBs & Canonical Receipts");
    let _ = writeln!(md);
    let _ = writeln!(md, "| Board ID | Name | Qty | Parts | Connectors | DRC Errors | `source_sha256` | `sim_semantic_sha256` |");
    let _ = writeln!(md, "|---|---|---:|---:|---:|---:|---|---|");
    for b in &rep.boards {
        let _ = writeln!(
            md,
            "| `{}` | {} | {} | {} | {} | {} | `{}…` | `{}…` |",
            b.id,
            b.name,
            b.quantity,
            b.component_count,
            b.connector_count,
            b.drc_errors,
            &b.source_sha256[..12.min(b.source_sha256.len())],
            &b.sim_semantic_sha256[..12.min(b.sim_semantic_sha256.len())]
        );
    }
    let _ = writeln!(md);

    if !rep.wires.is_empty() {
        let _ = writeln!(md, "## 3. Cross-Board Harness Interconnects & IR Drop");
        let _ = writeln!(md);
        let _ = writeln!(md, "| Harness | Wire | From → To | Net | AWG | R(T) mΩ | I (A) | ΔV (mV) | Loss (mW) | Amp % | Status |");
        let _ = writeln!(md, "|---|---|---|---|---:|---:|---:|---:|---:|---:|---|");
        for w in &rep.wires {
            let _ = writeln!(
                md,
                "| `{}` | `{}` | `{}` → `{}` | `{}` | {} | {:.2} | {:.2} | {:.2} | {:.2} | {:.1}% | {} |",
                w.interconnect_id,
                w.wire_id,
                w.from_endpoint,
                w.to_endpoint,
                w.net,
                w.awg,
                w.resistance_mohm,
                w.estimated_current_a,
                w.vdrop_mv,
                w.power_loss_mw,
                w.ampacity_utilization_pct,
                if w.passed { "PASS" } else { "FAIL" }
            );
        }
        let _ = writeln!(md);
    }

    if !rep.assertions.is_empty() {
        let _ = writeln!(md, "## 4. System Assertions");
        let _ = writeln!(md);
        let _ = writeln!(md, "| Assertion ID | Outcome | Detail |");
        let _ = writeln!(md, "|---|---|---|");
        for a in &rep.assertions {
            let _ = writeln!(
                md,
                "| `{}` | {} | {} |",
                a.id,
                if a.passed { "PASS" } else { "FAIL" },
                a.detail
            );
        }
        let _ = writeln!(md);
    }

    if !rep.issues.is_empty() {
        let _ = writeln!(md, "## 5. Active Engineering Issues (`SYS-501`..`SYS-504`)");
        let _ = writeln!(md);
        for i in &rep.issues {
            let _ = writeln!(md, "- **[{} · {}]** `{}`: {}", i.code, i.severity.to_uppercase(), i.scope, i.message);
        }
        let _ = writeln!(md);
    }

    let _ = writeln!(md, "## 6. Consolidated System BOM ({} Line Items)", rep.bom.len());
    let _ = writeln!(md);
    let _ = writeln!(md, "| Category | Part Key | Description | Total Qty | Boards |");
    let _ = writeln!(md, "|---|---|---|---:|---|");
    for row in &rep.bom {
        let _ = writeln!(
            md,
            "| {} | `{}` | {} | {} | {} |",
            row.category,
            row.part_key,
            row.description,
            row.total_qty,
            row.boards.join(", ")
        );
    }
    let _ = writeln!(md);
    let _ = writeln!(md, "---");
    let _ = writeln!(md, "*Generated by OpenCircuit · RFC-8785 `system_sha256={}`*", rep.system_sha256);
    md
}

/// Audit manifest summary for a deterministic multi-board System Release `.zip` bundle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SystemReleaseBundleSummary {
    pub system_id: String,
    pub system_sha256: String,
    pub zip_bytes_len: usize,
    pub zip_sha256: String,
    pub file_count: usize,
    pub files: Vec<String>,
    pub sha256sums_txt: String,
}

/// Packages an entire multi-board hardware system into a single deterministic PKZIP release bundle:
/// - `system_manifest.yaml`
/// - `system_signoff.md` (5-gate `SYS-501..504` release dossier)
/// - `system_bom.csv` & `system_wirelist.csv`
/// - `<system_id>.assembly.step` (combined ISO-10303-21 AP214 mechanical assembly)
/// - `boards/<board_id>/cam/*` (per-board RS-274X Gerbers, Excellon drill, CPL, testpoints, wirelist)
/// - `boards/<board_id>/<board_id>.canonical.v2.json` (RFC-8785 canonical design receipt)
/// - `SHA256SUMS.txt` (FIPS 180-4 SHA-256 digest of every artifact in the archive)
pub fn build_system_release_zip_bytes(
    manifest: &SystemManifest,
    raw_manifest_yaml: Option<&str>,
    sim_board_thermal: Option<&HashMap<String, (f64, f64)>>,
) -> Result<(Vec<u8>, SystemReleaseBundleSummary), String> {
    // Compile all constituent boards ONCE and reuse copper, audit, and canonical receipts across verify, STEP, CAM, and exports!
    let boards = compile_system_boards(manifest)?;
    let (report, artifacts) = verify_compiled_system_with_artifacts(manifest, &boards, sim_board_thermal)?;
    let dossier_md = export_system_signoff_markdown(&report);
    let step_ap214 = crate::step_export::export_compiled_system_step_ap214(manifest, &boards);
    let system_spice = crate::export::export_compiled_system_spice_netlist(manifest, &boards);
    let manifest_yaml = match raw_manifest_yaml {
        Some(s) if !s.trim().is_empty() => s.to_string(),
        _ => serde_yaml::to_string(manifest).map_err(|e| format!("YAML serialize error: {e}"))?,
    };

    let slug = manifest.id.replace(' ', "_");
    let mut files_map: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    files_map.insert("system_manifest.yaml".into(), manifest_yaml.into_bytes());
    files_map.insert("system_signoff.md".into(), dossier_md.into_bytes());
    files_map.insert("system_bom.csv".into(), report.system_bom_csv.clone().into_bytes());
    files_map.insert("system_wirelist.csv".into(), report.system_wirelist_csv.clone().into_bytes());
    files_map.insert(format!("{slug}.assembly.step"), step_ap214.into_bytes());
    files_map.insert(format!("{slug}.system.cir"), system_spice.into_bytes());

    for ((node, circuit), art) in boards.iter().zip(artifacts.iter()) {
        let bslug = node.id.replace(' ', "_");
        let cam = crate::cam::generate_cam_package_with_audit(circuit, &art.copper, &art.audit);
        for f in cam.files {
            files_map.insert(format!("boards/{bslug}/cam/{}", f.filename), f.content.into_bytes());
        }
        let snap = &art.snapshot;
        let snap_val = serde_json::to_value(snap).unwrap_or(serde_json::Value::Null);
        let canon_json = to_canonical_json(&snap_val);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.canonical.v2.json"),
            canon_json.into_bytes(),
        );
        let asm_svg = crate::drawing::export_assembly_drawing_svg_with_snapshot(circuit, snap);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.assembly.svg"),
            asm_svg.into_bytes(),
        );
        let sch_svg = crate::drawing::export_schematic_drawing_svg_with_snapshot(circuit, snap);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.schematic.svg"),
            sch_svg.into_bytes(),
        );
        let pdf_bytes = crate::pdf_export::export_print_pack_pdf_with_snapshot(circuit, snap);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.printpack.pdf"),
            pdf_bytes,
        );
        let ksch = crate::kicad::export_kicad_sch_with_snapshot(circuit, snap);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.kicad_sch"),
            ksch.into_bytes(),
        );
        let kpcb = crate::kicad::export_kicad_pcb_with_snapshot(circuit, snap);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.kicad_pcb"),
            kpcb.into_bytes(),
        );
        let ibom_html = crate::ibom::export_interactive_bom_html_with_snapshot(circuit, snap);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.ibom.html"),
            ibom_html.into_bytes(),
        );
        let subckt = crate::export::export_spice_subckt(circuit);
        files_map.insert(
            format!("boards/{bslug}/{bslug}.subckt.cir"),
            subckt.into_bytes(),
        );
    }

    // Build standard GNU sha256sum-compatible `SHA256SUMS.txt` over all sorted archive members
    let mut sums = String::with_capacity(files_map.len() * 96);
    for (path, bytes) in &files_map {
        let digest = sha256_hex(bytes);
        let _ = writeln!(sums, "{digest}  {path}");
    }
    files_map.insert("SHA256SUMS.txt".into(), sums.as_bytes().to_vec());

    let entries: Vec<(&str, &[u8])> = files_map
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_slice()))
        .collect();
    let zip_bytes = crate::cam::build_zip_from_entries(&entries);
    let zip_sha256 = sha256_hex(&zip_bytes);
    let file_names: Vec<String> = files_map.keys().cloned().collect();

    let summary = SystemReleaseBundleSummary {
        system_id: manifest.id.clone(),
        system_sha256: report.system_sha256,
        zip_bytes_len: zip_bytes.len(),
        zip_sha256,
        file_count: file_names.len(),
        files: file_names,
        sha256sums_txt: sums,
    };
    Ok((zip_bytes, summary))
}

/// Built-in 2-board showcase manifest (`Controller Mainboard` + `Remote Schmitt Sensor Node` linked by a 350mm 22 AWG shielded loom).
pub fn sample_dual_board_system_yaml() -> &'static str {
    r#"opencircuit_system: v1
id: sys_industrial_sensor_node
name: "Industrial Controller + Remote Sensor Node (2-Board System)"
description: "Main 3.3V/5V controller carrier feeding a remote Schmitt-buffered sensor daughterboard over a 350mm shielded 22 AWG JST-XH harness."
ambient_temp_c: 45.0
boards:
  - id: carrier_main
    name: "Main Controller Carrier PCB"
    position_3d_mm: [0, 0, 0]
    quantity: 1
    circuit_yaml: |
      opencircuit: v1
      id: carrier_main_pcb
      name: "Main Controller Carrier"
      board: { width_mm: 92, height_mm: 64, layers: 4, solder_mask: matte_obsidian }
      components:
        V33: { type: voltage_source, value: 3.3V, position: [-28, 6] }
        R_PU: { type: resistor, value: 10k, position: [-4, 6] }
        R_LOAD: { type: resistor, value: 4.7k, position: [14, 6] }
      nets:
        VCC_3V3: [V33.+, R_PU.1]
        SENS_RX: [R_PU.2, R_LOAD.1]
        GND: [V33.-, R_LOAD.2]
      connectors:
        - id: J_REMOTE
          label: "Remote Sensor Port"
          family: jst_xh
          mpn: B3B-XH-A
          pos: [41, -12]
          side: edge
          pins:
            - { pin: 1, name: 3V3, net: VCC_3V3, max_current_a: 2.0 }
            - { pin: 2, name: SENS, net: SENS_RX, max_current_a: 0.5 }
            - { pin: 3, name: GND, net: GND, max_current_a: 2.0 }
  - id: remote_sensor
    name: "Remote Schmitt Sensor Daughterboard"
    position_3d_mm: [140, 0, 0]
    quantity: 1
    preset_id: mixed_signal_pvt_dft
interconnects:
  - id: H_SYS_1
    name: "350mm Shielded Sensor Trunk"
    from_board: carrier_main
    from_connector: J_REMOTE
    to_board: remote_sensor
    to_connector: J1_SENS
    length_mm: 350.0
    shielded: true
    shield_net: GND
    jacket: Silicone-22AWG
    wires:
      - { id: W_3V3, from_pin: 1, to_pin: 1, net: VCC_3V3, awg: 22, color: RD, estimated_current_a: 0.85, max_vdrop_mv: 50.0, twisted_pair_group: PWR }
      - { id: W_SIG, from_pin: 2, to_pin: 2, net: SENSE_ANALOG, awg: 24, color: YE, estimated_current_a: 0.02, max_vdrop_mv: 10.0 }
      - { id: W_GND, from_pin: 3, to_pin: 3, net: GND, awg: 22, color: BK, estimated_current_a: 0.85, max_vdrop_mv: 50.0, twisted_pair_group: PWR }
system_assertions:
  - { id: max_ir_drop_50mv, kind: max_wire_vdrop_mv, limit: 50.0 }
  - { id: ampacity_headroom_60pct, kind: max_wire_ampacity_pct, limit: 60.0 }
  - { id: harness_loss_under_100mw, kind: max_harness_loss_mw, limit: 100.0 }
  - { id: interconnect_erc_clean, kind: zero_interconnect_errors, limit: 0 }
"#
}

/// Built-in 2-board Stacked Mezzanine showcase (`remote_sensor` stacked 26mm above `carrier_main` on M3 brass standoffs).
pub fn sample_stacked_mezzanine_system_yaml() -> &'static str {
    r#"opencircuit_system: v1
id: sys_stacked_mezzanine_node
name: "Stacked Mezzanine Controller + Sensor (2-Board 3D Stack)"
description: "Main controller carrier PCB at Z=0mm with Cobalt Schmitt sensor daughterboard stacked at Z=26mm on M3 brass standoffs and linked by a 120mm shielded JST-XH loom."
ambient_temp_c: 45.0
enclosure:
  name: "CNC Aluminum IP65 Housing"
  inner_width_mm: 108.0
  inner_depth_mm: 78.0
  inner_height_mm: 46.0
  wall_thickness_mm: 2.0
  min_clearance_mm: 1.5
  origin_mm: [0.0, 0.0, -2.5]
  material: aluminum_cnc
  airflow_cfm: 0.0
  max_cavity_temp_c: 65.0
  max_board_junction_c: 105.0
boards:
  - id: carrier_main
    name: "Main Controller Carrier PCB"
    position_3d_mm: [0, 0, 0]
    quantity: 1
    circuit_yaml: |
      opencircuit: v1
      id: carrier_main_pcb
      name: "Main Controller Carrier"
      board: { width_mm: 92, height_mm: 64, layers: 4, solder_mask: matte_obsidian }
      components:
        V33: { type: voltage_source, value: 3.3V, position: [-28, 6] }
        R_PU: { type: resistor, value: 10k, position: [-4, 6] }
        R_LOAD: { type: resistor, value: 4.7k, position: [14, 6] }
      nets:
        VCC_3V3: [V33.+, R_PU.1]
        SENS_RX: [R_PU.2, R_LOAD.1]
        GND: [V33.-, R_LOAD.2]
      connectors:
        - id: J_REMOTE
          label: "Mezzanine Port"
          family: jst_xh
          mpn: B3B-XH-A
          pos: [41, -12]
          side: edge
          pins:
            - { pin: 1, name: 3V3, net: VCC_3V3, max_current_a: 2.0 }
            - { pin: 2, name: SENS, net: SENS_RX, max_current_a: 0.5 }
            - { pin: 3, name: GND, net: GND, max_current_a: 2.0 }
  - id: remote_sensor
    name: "Stacked Schmitt Sensor Mezzanine"
    position_3d_mm: [0, 0, 26]
    quantity: 1
    preset_id: mixed_signal_pvt_dft
interconnects:
  - id: H_MEZZ_1
    name: "120mm Vertical Mezzanine Loom"
    from_board: carrier_main
    from_connector: J_REMOTE
    to_board: remote_sensor
    to_connector: J1_SENS
    length_mm: 120.0
    shielded: true
    shield_net: GND
    jacket: Silicone-22AWG
    wires:
      - { id: W_3V3, from_pin: 1, to_pin: 1, net: VCC_3V3, awg: 22, color: RD, estimated_current_a: 0.85, max_vdrop_mv: 25.0, twisted_pair_group: PWR }
      - { id: W_SIG, from_pin: 2, to_pin: 2, net: SENSE_ANALOG, awg: 24, color: YE, estimated_current_a: 0.02, max_vdrop_mv: 10.0 }
      - { id: W_GND, from_pin: 3, to_pin: 3, net: GND, awg: 22, color: BK, estimated_current_a: 0.85, max_vdrop_mv: 25.0, twisted_pair_group: PWR }
system_assertions:
  - { id: max_ir_drop_25mv, kind: max_wire_vdrop_mv, limit: 25.0 }
  - { id: ampacity_headroom_60pct, kind: max_wire_ampacity_pct, limit: 60.0 }
  - { id: interconnect_erc_clean, kind: zero_interconnect_errors, limit: 0 }
  - { id: enclosure_clearance_ok, kind: enclosure_fit, limit: 0 }
  - { id: cavity_temp_under_65c, kind: max_cavity_temp_c, limit: 65.0 }
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_dual_board_system_verifies_cleanly_with_ir_drop_and_bom() {
        let manifest = parse_system_manifest(sample_dual_board_system_yaml()).unwrap();
        let rep = compile_and_verify_system(&manifest).unwrap();
        assert!(rep.passed, "expected showcase system to pass, issues={:?}", rep.issues);
        assert_eq!(rep.board_count, 2);
        assert_eq!(rep.interconnect_count, 1);
        assert_eq!(rep.total_wires, 3);
        assert_eq!(rep.error_count, 0);
        assert_eq!(rep.system_sha256.len(), 64);
        // 350mm 22 AWG copper @ 45C is ~20.3 mOhm -> @0.85A = ~17.3mV IR drop
        assert!(rep.worst_vdrop_mv > 12.0 && rep.worst_vdrop_mv < 25.0, "got {}mV", rep.worst_vdrop_mv);
        assert!(rep.system_bom_csv.contains("B3B-XH-A"));
        assert!(rep.system_wirelist_csv.contains("H_SYS_1,W_3V3"));

        // Deterministic system_sha256
        let rep2 = compile_and_verify_system(&manifest).unwrap();
        assert_eq!(rep.system_sha256, rep2.system_sha256);
    }

    #[test]
    fn system_verifier_catches_sys501_polarity_short_and_sys502_ir_overload() {
        let mut manifest = parse_system_manifest(sample_dual_board_system_yaml()).unwrap();
        // Cross-wire Pin 3 (GND) on carrier to Pin 1 (VCC_3V3) on remote sensor, plus overload a 30 AWG wire
        manifest.interconnects[0].wires[0].from_pin = 3;
        manifest.interconnects[0].wires[0].to_pin = 1;
        manifest.interconnects[0].wires[0].awg = 30;
        manifest.interconnects[0].wires[0].estimated_current_a = 1.2;
        manifest.interconnects[0].wires[0].max_vdrop_mv = Some(25.0);

        let rep = compile_and_verify_system(&manifest).unwrap();
        assert!(!rep.passed);
        assert!(rep.issues.iter().any(|i| i.code == "SYS-501" && i.message.contains("Polarity/rail short")));
        assert!(rep.issues.iter().any(|i| i.code == "SYS-502" && i.message.contains("IR drop")));
        assert!(rep.issues.iter().any(|i| i.code == "SYS-502" && i.message.contains("overloaded")));
    }

    #[test]
    fn system_verifier_catches_sys503_enclosure_ceiling_and_wall_collisions() {
        let mut manifest = parse_system_manifest(sample_stacked_mezzanine_system_yaml()).unwrap();
        let rep_ok = compile_and_verify_system(&manifest).unwrap();
        assert!(rep_ok.passed, "expected stacked CNC enclosure to pass, issues={:?}", rep_ok.issues);
        let enc_ok = rep_ok.enclosure.as_ref().expect("enclosure summary");
        assert!(enc_ok.passed);
        assert!(enc_ok.min_margin_mm > 1.0, "expected >1mm margin, got {}", enc_ok.min_margin_mm);

        // Shrink housing lid height from 46mm to 28mm -> collides with Z=26mm mezzanine & components!
        manifest.enclosure.as_mut().unwrap().inner_height_mm = 28.0;
        let rep_bad = compile_and_verify_system(&manifest).unwrap();
        assert!(!rep_bad.passed);
        let enc_bad = rep_bad.enclosure.as_ref().unwrap();
        assert!(!enc_bad.passed);
        assert!(enc_bad.collision_count >= 1);
        assert!(rep_bad.issues.iter().any(|i| i.code == "SYS-503" && i.severity == "error"));
    }

    #[test]
    fn system_verifier_computes_sys504_coupled_cavity_temp_and_airflow_cooling() {
        let mut manifest = parse_system_manifest(sample_stacked_mezzanine_system_yaml()).unwrap();
        // High power dissipation (12W) in sealed ABS plastic housing (0 CFM) -> overheats cavity!
        manifest.boards[0].power_w = Some(8.0);
        manifest.boards[1].power_w = Some(4.0);
        manifest.enclosure.as_mut().unwrap().material = EnclosureMaterial::AbsPlastic;
        manifest.enclosure.as_mut().unwrap().airflow_cfm = 0.0;
        manifest.enclosure.as_mut().unwrap().max_cavity_temp_c = Some(70.0);

        let sealed = compile_and_verify_system(&manifest).unwrap();
        assert!(!sealed.passed);
        let th_sealed = sealed.thermal.as_ref().expect("thermal summary");
        assert!(!th_sealed.passed);
        assert!(th_sealed.cavity_temp_c > 70.0, "expected sealed overheat, got {}", th_sealed.cavity_temp_c);
        assert!(sealed.issues.iter().any(|i| i.code == "SYS-504" && i.severity == "error"));

        // Add 2.5 CFM forced fan airflow -> drops cavity temperature well below 60C!
        manifest.enclosure.as_mut().unwrap().airflow_cfm = 2.5;
        let cooled = compile_and_verify_system(&manifest).unwrap();
        let th_cooled = cooled.thermal.as_ref().unwrap();
        assert!(th_cooled.passed, "expected 2.5 CFM fan to cool cavity, got {}C", th_cooled.cavity_temp_c);
        assert!(th_cooled.cavity_temp_c < th_sealed.cavity_temp_c - 20.0);
    }

    #[test]
    fn system_signoff_dossier_markdown_contains_all_five_gates_and_receipts() {
        let manifest = parse_system_manifest(sample_stacked_mezzanine_system_yaml()).unwrap();
        let rep = compile_and_verify_system(&manifest).unwrap();
        let md = export_system_signoff_markdown(&rep);
        assert!(md.contains("READY FOR SYSTEM RELEASE"));
        assert!(md.contains("| Copper by Net | `COPPER` | PASS |"));
        // Copper faults on any one board block the release.
        let mut faulty = rep.clone();
        faulty.boards[0].copper_faults = 1;
        let md = export_system_signoff_markdown(&faulty);
        assert!(md.contains("BLOCKED") && !md.contains("READY FOR SYSTEM RELEASE"));
        assert!(md.contains("| Copper by Net | `COPPER` | FAIL |"));
        assert!(md.contains("SYS-501"));
        assert!(md.contains("SYS-502"));
        assert!(md.contains("SYS-503"));
        assert!(md.contains("SYS-504"));
        assert!(md.contains(&rep.system_sha256));
        assert!(md.contains("Consolidated System BOM"));
        assert!(md.contains("B3B-XH-A"));
    }

    #[test]
    fn system_release_zip_bundle_contains_all_boards_cam_step_dossier_and_sha256sums() {
        let raw = sample_stacked_mezzanine_system_yaml();
        let manifest = parse_system_manifest(raw).unwrap();
        let (zip1, sum1) = build_system_release_zip_bytes(&manifest, Some(raw), None).unwrap();
        let (zip2, sum2) = build_system_release_zip_bytes(&manifest, Some(raw), None).unwrap();
        // Valid PKZIP header & 100% deterministic byte-for-byte reproducibility!
        assert_eq!(&zip1[0..4], b"PK\x03\x04");
        assert_eq!(zip1, zip2);
        assert_eq!(sum1.zip_sha256, sum2.zip_sha256);
        assert!(sum1.file_count >= 25, "expected >=25 files across 2 CAM packs + system docs, got {}", sum1.file_count);
        assert!(sum1.files.iter().any(|f| f == "SHA256SUMS.txt"));
        assert!(sum1.files.iter().any(|f| f == "system_signoff.md"));
        assert!(sum1.files.iter().any(|f| f == "system_bom.csv"));
        assert!(sum1.files.iter().any(|f| f == "system_wirelist.csv"));
        assert!(sum1.files.iter().any(|f| f.ends_with(".assembly.step")));
        assert!(sum1.files.iter().any(|f| f.starts_with("boards/carrier_main/cam/") && f.ends_with(".gtl")));
        assert!(sum1.files.iter().any(|f| f.starts_with("boards/remote_sensor/cam/") && f.ends_with(".testpoints.csv")));
        assert!(sum1.files.iter().any(|f| f == "boards/remote_sensor/remote_sensor.canonical.v2.json"));
        assert!(sum1.sha256sums_txt.contains("system_signoff.md"));
    }
}

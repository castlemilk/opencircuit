//! Pillar 5: Durable Entity Identity & RFC-8785 Canonical Design Snapshots (`opencircuit.design/v2`)
//!
//! Emits a deterministic canonical manifest with:
//! - Exact nanometer integer quantization (`mm * 1_000_000`) to eliminate float drift
//! - Durable opaque entity IDs (`part_<hex>`, `net_<hex>`) preserving stored `metadata.entity_id`
//! - Pure-Rust FIPS 180-4 SHA-256 over RFC-8785 JCS canonical JSON (sorted keys, no whitespace)
//! - Separate `source_sha256` (full board + metadata + geometry) and `sim_semantic_sha256`
//!   (electrical topology, values, parasitics, domains, bridges, faults — invariant to cosmetic renames & silkscreen edits)

use crate::model::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Exact millimeter -> nanometer (`i64`) quantization for deterministic cross-platform hashing.
#[inline]
pub fn mm_to_nm(mm: f64) -> i64 {
    if !mm.is_finite() {
        return 0;
    }
    (mm * 1_000_000.0).round() as i64
}

/// Pure-Rust FIPS 180-4 SHA-256 returning lowercase 64-character hex digest (zero external deps, WASM-safe).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut msg = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// RFC-8785 JCS-style deterministic canonical JSON serializer (sorted object keys, no extra whitespace, `-0.0` normalized).
pub fn to_canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(val: &Value, out: &mut String) {
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else if let Some(f) = n.as_f64() {
                let norm = if f == 0.0 { 0.0 } else { f };
                if let Ok(s) = serde_json::to_string(&norm) {
                    out.push_str(&s);
                } else {
                    out.push_str("0");
                }
            }
        }
        Value::String(s) => {
            if let Ok(escaped) = serde_json::to_string(s) {
                out.push_str(&escaped);
            }
        }
        Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            out.push('{');
            for (i, (k, v)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Ok(ks) = serde_json::to_string(k) {
                    out.push_str(&ks);
                }
                out.push(':');
                write_canonical(v, out);
            }
            out.push('}');
        }
    }
}

fn derive_opaque_id(prefix: &str, seed: &str) -> String {
    let digest = sha256_hex(seed.as_bytes());
    format!("{prefix}_{}", &digest[..16])
}

/// Stamps non-recycled opaque `metadata.entity_id` onto any component lacking one, preserving existing IDs.
pub fn stamp_durable_entity_ids(circuit: &mut Circuit) -> usize {
    let mut stamped = 0usize;
    let cid = circuit.id.clone();
    for comp in &mut circuit.components {
        if !comp
            .metadata
            .get("entity_id")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
        {
            let seed = format!("{cid}::part::{}", comp.id);
            comp.metadata
                .insert("entity_id".into(), derive_opaque_id("part", &seed));
            stamped += 1;
        }
    }
    stamped
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalPart {
    pub entity_id: String,
    pub designator: String,
    pub kind: ComponentKind,
    pub footprint: PackageFootprint,
    pub position_nm: [i64; 2],
    pub rotation_mdeg: i64,
    pub label: String,
    pub part_number: String,
    pub dnp: bool,
    pub fault: Option<String>,
    pub pins: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalNet {
    pub entity_id: String,
    pub name: String,
    pub is_ground: bool,
    pub is_power_rail: bool,
    pub domain: Option<NetDomainKind>,
    pub connections: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalTrace {
    pub net: String,
    pub layer: CopperLayer,
    pub width_nm: i64,
    pub locked: bool,
    pub points_nm: Vec<[i64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalBoard {
    pub width_nm: i64,
    pub height_nm: i64,
    pub thickness_nm: i64,
    pub layers: u32,
    pub style: BoardStyle,
    pub solder_mask: SolderMaskColor,
    pub silkscreen_title: String,
    pub outline_nm: Vec<[i64; 2]>,
    pub cutout_count: usize,
    pub zone_count: usize,
    pub keepout_count: usize,
    pub testpoint_count: usize,
    pub connector_count: usize,
    pub harness_count: usize,
}

/// Complete deterministic `opencircuit.design/v2` canonical snapshot with dual SHA-256 receipts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalDesignSnapshot {
    pub schema: String,
    pub circuit_id: String,
    pub name: String,
    pub active_variant: Option<String>,
    /// SHA-256 over the complete RFC-8785 canonical design document (layout, copper, metadata, rules).
    pub source_sha256: String,
    /// SHA-256 over purely electrical simulation semantics — invariant to cosmetic renames & mechanical shifts.
    pub sim_semantic_sha256: String,
    pub board: CanonicalBoard,
    pub parts: Vec<CanonicalPart>,
    pub nets: Vec<CanonicalNet>,
    pub traces: Vec<CanonicalTrace>,
    pub domains: BTreeMap<String, NetDomainSpec>,
    pub bridges: Vec<DomainBridgeSpec>,
    pub locked_nets: Vec<String>,
}

#[derive(Serialize)]
struct SimSemanticPart {
    entity_id: String,
    kind: ComponentKind,
    primary_value_pm: i64,
    secondary_value_pm: i64,
    gain_ppm: i64,
    duty_ppm: i64,
    waveform: WaveformKind,
    esr_uohm: i64,
    tol_ppm: i64,
    r_theta_mdeg: i64,
    rated_uw: i64,
    state_active: bool,
    dnp: bool,
    fault: Option<String>,
    pin_nets: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct SimSemanticPayload<'a> {
    schema: &'static str,
    ambient_temp_mc: i64,
    parts: Vec<SimSemanticPart>,
    domains: &'a BTreeMap<String, NetDomainSpec>,
    bridges: Vec<&'a DomainBridgeSpec>,
    noise_probes: Vec<(String, NoiseSourceKind, i64, i64, bool)>,
}

/// Builds a deterministic `opencircuit.design/v2` canonical snapshot with separate `source_sha256` & `sim_semantic_sha256`.
pub fn build_canonical_snapshot(circuit: &Circuit) -> CanonicalDesignSnapshot {
    let locked_set: std::collections::BTreeSet<String> = circuit
        .routing
        .locked_nets
        .iter()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    let explicit_set: std::collections::BTreeSet<String> = circuit
        .routing
        .explicit_traces
        .iter()
        .map(|t| t.net.to_ascii_uppercase())
        .collect();

    let mut parts: Vec<CanonicalPart> = circuit
        .components
        .iter()
        .map(|c| {
            let entity_id = c
                .metadata
                .get("entity_id")
                .filter(|s| !s.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| derive_opaque_id("part", &format!("{}::part::{}", circuit.id, c.id)));
            let mut pins = BTreeMap::new();
            for p in &c.pins {
                pins.insert(p.name.clone(), p.net_name.clone());
            }
            let dnp = c
                .metadata
                .get("dnp")
                .map(|v| v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            let fault = c.metadata.get("fault").cloned();
            CanonicalPart {
                entity_id,
                designator: c.id.clone(),
                kind: c.kind,
                footprint: c.footprint,
                position_nm: [mm_to_nm(c.position_mm.x), mm_to_nm(c.position_mm.y)],
                rotation_mdeg: (c.rotation_deg * 1000.0).round() as i64,
                label: c.label.clone(),
                part_number: c.part_number.clone(),
                dnp,
                fault,
                pins,
            }
        })
        .collect();
    parts.sort_by(|a, b| a.entity_id.cmp(&b.entity_id).then_with(|| a.designator.cmp(&b.designator)));

    let mut nets: Vec<CanonicalNet> = circuit
        .nets
        .iter()
        .map(|n| {
            let mut conns = n.connections.clone();
            conns.sort();
            CanonicalNet {
                entity_id: derive_opaque_id("net", &format!("{}::net::{}", circuit.id, n.name)),
                name: n.name.clone(),
                is_ground: n.is_ground,
                is_power_rail: n.is_power_rail,
                domain: circuit.net_domains.get(&n.name).map(|d| d.kind),
                connections: conns,
            }
        })
        .collect();
    nets.sort_by(|a, b| a.name.cmp(&b.name));

    let mut traces: Vec<CanonicalTrace> = circuit
        .traces
        .iter()
        .map(|t| {
            let up = t.net_name.to_ascii_uppercase();
            CanonicalTrace {
                net: t.net_name.clone(),
                layer: t.layer,
                width_nm: mm_to_nm(t.width_mm),
                locked: locked_set.contains(&up) || explicit_set.contains(&up),
                points_nm: t
                    .points_mm
                    .iter()
                    .map(|p| [mm_to_nm(p.x), mm_to_nm(p.y)])
                    .collect(),
            }
        })
        .collect();
    traces.sort_by(|a, b| {
        a.net
            .cmp(&b.net)
            .then_with(|| a.width_nm.cmp(&b.width_nm))
            .then_with(|| a.points_nm.cmp(&b.points_nm))
    });

    let mut bridges = circuit.bridges.clone();
    bridges.sort_by(|a, b| a.id.cmp(&b.id));

    let mut locked_nets = circuit.routing.locked_nets.clone();
    locked_nets.sort();
    locked_nets.dedup();

    let board = CanonicalBoard {
        width_nm: mm_to_nm(circuit.board.width_mm),
        height_nm: mm_to_nm(circuit.board.height_mm),
        thickness_nm: mm_to_nm(circuit.board.thickness_mm),
        layers: circuit.board.layer_count,
        style: circuit.board.style,
        solder_mask: circuit.board.solder_mask,
        silkscreen_title: circuit.board.silkscreen_title.clone(),
        outline_nm: circuit
            .board
            .outline
            .iter()
            .map(|p| [mm_to_nm(p[0]), mm_to_nm(p[1])])
            .collect(),
        cutout_count: circuit.board.cutouts.len(),
        zone_count: circuit.board.zones.len(),
        keepout_count: circuit.board.keepouts.len(),
        testpoint_count: circuit.board.testpoints.len(),
        connector_count: circuit.connectors.len(),
        harness_count: circuit.harnesses.len(),
    };

    // 1. Compute electrical simulation semantic hash (invariant to cosmetic renames & positions!)
    let mut sim_parts: Vec<SimSemanticPart> = circuit
        .components
        .iter()
        .map(|c| {
            let entity_id = c
                .metadata
                .get("entity_id")
                .filter(|s| !s.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| derive_opaque_id("part", &format!("{}::part::{}", circuit.id, c.id)));
            let mut pin_nets = BTreeMap::new();
            for p in &c.pins {
                pin_nets.insert(p.name.clone(), p.net_name.clone());
            }
            SimSemanticPart {
                entity_id,
                kind: c.kind,
                primary_value_pm: (c.params.primary_value * 1_000_000.0).round() as i64,
                secondary_value_pm: (c.params.secondary_value * 1_000_000.0).round() as i64,
                gain_ppm: (c.params.gain * 1_000_000.0).round() as i64,
                duty_ppm: (c.params.duty_cycle * 1_000_000.0).round() as i64,
                waveform: c.params.waveform,
                esr_uohm: (c.params.parasitics.esr_ohms * 1_000_000.0).round() as i64,
                tol_ppm: (c.params.parasitics.tolerance_ratio * 1_000_000.0).round() as i64,
                r_theta_mdeg: (c.params.thermal.r_theta_ja * 1000.0).round() as i64,
                rated_uw: (c.params.thermal.rated_power_w * 1_000_000.0).round() as i64,
                state_active: c.params.state_active,
                dnp: c
                    .metadata
                    .get("dnp")
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false),
                fault: c.metadata.get("fault").cloned(),
                pin_nets,
            }
        })
        .collect();
    sim_parts.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));

    let mut noise_probes: Vec<(String, NoiseSourceKind, i64, i64, bool)> = circuit
        .spatial_noise_probes
        .iter()
        .map(|p| {
            (
                p.id.clone(),
                p.kind,
                (p.amplitude_v * 1_000_000.0).round() as i64,
                (p.frequency_hz * 1000.0).round() as i64,
                p.enabled,
            )
        })
        .collect();
    noise_probes.sort_by(|a, b| a.0.cmp(&b.0));

    let sim_payload = SimSemanticPayload {
        schema: "opencircuit.sim-semantic/v2",
        ambient_temp_mc: (circuit.board.ambient_temp_c * 1000.0).round() as i64,
        parts: sim_parts,
        domains: &circuit.net_domains,
        bridges: bridges.iter().collect(),
        noise_probes,
    };
    let sim_val = serde_json::to_value(&sim_payload).unwrap_or(Value::Null);
    let sim_semantic_sha256 = sha256_hex(to_canonical_json(&sim_val).as_bytes());

    // 2. Build full snapshot and compute source_sha256 over canonical JCS JSON
    let mut snap = CanonicalDesignSnapshot {
        schema: "opencircuit.design/v2".into(),
        circuit_id: circuit.id.clone(),
        name: circuit.name.clone(),
        active_variant: circuit.active_variant.clone(),
        source_sha256: String::new(),
        sim_semantic_sha256,
        board,
        parts,
        nets,
        traces,
        domains: circuit.net_domains.clone(),
        bridges,
        locked_nets,
    };
    let full_val = serde_json::to_value(&snap).unwrap_or(Value::Null);
    snap.source_sha256 = sha256_hex(to_canonical_json(&full_val).as_bytes());
    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_test_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn canonical_snapshot_separates_source_and_sim_semantic_hashes_and_preserves_entity_ids() {
        let mut c = crate::presets::load_preset("mosfet_led_driver").unwrap();
        let stamped = stamp_durable_entity_ids(&mut c);
        assert_eq!(stamped, c.components.len());
        let orig_entity_id = c.components[0].metadata.get("entity_id").unwrap().clone();

        let s1 = build_canonical_snapshot(&c);
        assert_eq!(s1.schema, "opencircuit.design/v2");
        assert_eq!(s1.source_sha256.len(), 64);
        assert_eq!(s1.sim_semantic_sha256.len(), 64);

        // Reordering components produces identical source & sim hashes
        c.components.reverse();
        let s_reordered = build_canonical_snapshot(&c);
        assert_eq!(s_reordered.source_sha256, s1.source_sha256);
        assert_eq!(s_reordered.sim_semantic_sha256, s1.sim_semantic_sha256);
        c.components.reverse();

        // Cosmetic rename + silkscreen edit + mechanical move changes source_sha256
        // while keeping sim_semantic_sha256 100% invariant!
        c.name = "Renamed Cosmetic Board Title".into();
        c.board.silkscreen_title = "REV 9.9 COSMETIC".into();
        c.components[0].label = "Cosmetic Label".into();
        c.components[0].position_mm.x += 1.5;
        let s_cosmetic = build_canonical_snapshot(&c);
        assert_ne!(s_cosmetic.source_sha256, s1.source_sha256);
        assert_eq!(s_cosmetic.sim_semantic_sha256, s1.sim_semantic_sha256);

        // Re-stamping never overwrites existing durable entity_id
        assert_eq!(stamp_durable_entity_ids(&mut c), 0);
        assert_eq!(c.components[0].metadata.get("entity_id").unwrap(), &orig_entity_id);

        // Electrical parameter edit invalidates sim_semantic_sha256
        c.components[0].params.primary_value += 100.0;
        let s_elec = build_canonical_snapshot(&c);
        assert_ne!(s_elec.sim_semantic_sha256, s1.sim_semantic_sha256);
    }
}

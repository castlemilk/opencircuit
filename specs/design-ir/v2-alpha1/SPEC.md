# OpenCircuit Canonical Design IR (`opencircuit.design/v2` — v2-alpha1)

**Status:** Alpha (`v2-alpha1`, pre-1.0) · **Schema:** [`schema.json`](./schema.json) · **Reference Implementation:** `opencircuit-core::canonical`

---

## Purpose

While `opencircuit: v1` optimizes for concise human and LLM authoring, `opencircuit.design/v2` is the **canonical, content-addressed machine snapshot** emitted by `build_canonical_snapshot` (and MCP `export_fabrication(format="canonical_v2")`).

## Guarantees

1. **RFC-8785 JCS Canonical Serialization**: Every JSON object has lexicographically sorted keys, zero insignificant whitespace, and `-0.0` normalized to `0.0`.
2. **Exact Nanometer Integer Quantization**: All physical coordinates, board dimensions, and copper widths are serialized as exact `i64` nanometers (`round(mm * 1_000_000)`), eliminating IEEE-754 decimal formatting drift across Rust, Go, TypeScript, and Python.
3. **Durable Opaque Entity Identity**: Every component receives a non-recycled opaque `entity_id` (`part_<16hex>`, persisted in `metadata.entity_id`) and every net receives `net_<16hex>`. Re-stamping preserves existing IDs across cosmetic designator or label edits.
4. **Dual SHA-256 Receipts (FIPS 180-4)**:
   - `source_sha256`: 64-char hex SHA-256 over the full canonical snapshot (layout, copper, silkscreen, board mechanics, domains, bridges, locked nets).
   - `sim_semantic_sha256`: 64-char hex SHA-256 over purely electrical simulation semantics (`kind`, values, parasitics, thermal ratings, switch states, DNP/fault flags, normalized pin-net topology, domains, bridges, noise probes). **Guaranteed 100% invariant** across cosmetic renames, silkscreen edits, component array reordering, and non-electrical position tweaks.

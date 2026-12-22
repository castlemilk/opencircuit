# OpenCircuit Specification Versioning & Compatibility Policy

OpenCircuit publishes **three independently versioned, machine-verifiable specifications** under `specs/`. Every specification follows Semantic Versioning (`MAJOR.MINOR.PATCH`) and ships with an immutable JSON Schema Draft 2020-12 contract plus a SHA-256 digest in [`specs/manifest.json`](./manifest.json).

---

## Published Specifications

| Specification | Identifier | Current Stable | Purpose | Frozen Schema |
|---|---|---|---|---|
| **Circuit Authoring DSL** | `opencircuit: v1` | `1.0.0` | Human & LLM-writable YAML/JSON circuit, 4L stackup, modules, routing, zones, domains, bridges, constraints, variants & assertions | [`specs/opencircuit/v1.0.0/schema.json`](./opencircuit/v1.0.0/schema.json) |
| **Canonical Design IR** | `opencircuit.design/v2` | `2.0.0` | RFC-8785 JCS canonical snapshot with nanometer integer quantization, durable opaque entity IDs & dual `source_sha256` / `sim_semantic_sha256` receipts | [`specs/design-ir/v2.0.0/schema.json`](./design-ir/v2.0.0/schema.json) |
| **Component Datasheet Spec** | `ocspec: v1` / `ocspec: v2` | `2.0.0` | Normalized component ratings, tolerances, parametric 3D package geometry, multi-unit `symbol_units[]`, `pin_to_pad` maps & `padstacks[]` (incl. `EP`) | [`specs/ocspec/v2.0.0/schema.json`](./ocspec/v2.0.0/schema.json) |

---

## Compatibility Guarantees

1. **Immutability of Released Schemas**: Once a version directory (e.g. `specs/opencircuit/v1.0.0/`) is tagged in Git, its `schema.json` and `SPEC.md` are **never mutated**. Any schema evolution creates a new minor or major version directory.
2. **PATCH (`x.y.Z`)**: Clarifications, typo fixes, or tighter documentation examples that never invalidate any previously valid document.
3. **MINOR (`x.Y.0`)**: Strictly backwards-compatible additive fields (new optional top-level keys, enum variants, or assertion kinds). Any document valid under `v1.0.0` MUST compile and verify cleanly under `v1.Y.0`.
4. **MAJOR (`X.0.0`)**: Breaking changes to required fields, coordinate conventions, or canonical hash derivation rules. Major versions are gated behind an explicit root version token (`opencircuit: v2`, `opencircuit.design/v3`, `ocspec: v3`) and maintain a minimum 2-minor-release deprecation window for older parsers.
5. **Dual-Hash Determinism (`opencircuit.design/v2`)**:
   - `sim_semantic_sha256` MUST remain invariant across cosmetic renames (`name`, `description`, `silkscreen_title`, component `label`), JSON/YAML key reordering, and purely mechanical position adjustments.
   - `source_sha256` MUST change whenever any persisted layout, silkscreen, copper geometry, or electrical property changes.

---

## Verification & Release Gating

Every OpenCircuit release runs `scripts/release-check.sh` (or `task release:check`), which validates:
- JSON Schema syntax across all `specs/**/schema.json` files and `sdks/yaml/opencircuit.schema.json`.
- Exact SHA-256 integrity of every published schema against `specs/manifest.json`.
- Cross-language SDK parity (`Rust`, `TypeScript`, `Python`, `Go`) and the 16-brief MCP synthesis benchmark.

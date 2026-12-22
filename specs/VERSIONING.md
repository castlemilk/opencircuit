# OpenCircuit Specification Versioning & Maturity Policy

OpenCircuit maintains **three independently versioned, machine-verifiable specifications** under `specs/`. Every specification progresses through **`alpha` → `rc` → `stable` (`1.0.0` / `2.0.0`)** with JSON Schema Draft 2020-12 contracts and SHA-256 digests tracked in [`specs/manifest.json`](./manifest.json).

**Pre-1.0 Notice:** OpenCircuit is currently on the **`0.10.x` pre-release train**. `v1.0.0` GA is intentionally reserved until all stability, Cuttlefish CI, real-world fabrication, and co-simulation readiness gates in [`docs/releases/PROGRESSION.md`](../docs/releases/PROGRESSION.md) are satisfied.

---

## Current Published Spec Channels (`v0.10.0-alpha.1`)

| Specification | Identifier | Current Channel | Status | Purpose | Schema |
|---|---|---|---|---|---|
| **Circuit Authoring DSL** | `opencircuit: v1` | `v1-rc1` | `rc` | Human & LLM-writable YAML/JSON circuit, 4L stackup, modules, routing, zones, domains, bridges, constraints, variants & assertions | [`specs/opencircuit/v1-rc1/schema.json`](./opencircuit/v1-rc1/schema.json) |
| **Canonical Design IR** | `opencircuit.design/v2` | `v2-alpha1` | `alpha` | RFC-8785 JCS canonical snapshot with nanometer quantization, durable entity IDs & dual `source_sha256` / `sim_semantic_sha256` receipts | [`specs/design-ir/v2-alpha1/schema.json`](./design-ir/v2-alpha1/schema.json) |
| **Component Datasheet Spec** | `ocspec: v1` / `ocspec: v2` | `v2-alpha1` | `alpha` | Normalized component ratings, tolerances, parametric 3D geometry, multi-unit `symbol_units[]`, `pin_to_pad` maps & `padstacks[]` (`EP`) | [`specs/ocspec/v2-alpha1/schema.json`](./ocspec/v2-alpha1/schema.json) |

---

## Stability & Freezing Rules

1. **Pre-1.0 Channels (`alpha` / `rc`)**: Each tagged pre-release snapshots its schemas into a versioned directory (`v1-rc1`, `v2-alpha1`, etc.) so downstream tooling can pin exact schema hashes while field semantics are battle-tested before the immutable `1.0.0` freeze.
2. **Post-1.0 Immutability (`v1.0.0+`)**: Once promoted to `stable`, a released version directory is **never mutated**. Additive fields increment MINOR (`1.Y.0`); breaking changes require a new MAJOR root token (`opencircuit: v2`, `opencircuit.design/v3`, `ocspec: v3`) with a 2-minor deprecation window.
3. **Dual-Hash Determinism (`opencircuit.design/v2`)**:
   - `sim_semantic_sha256` MUST remain invariant across cosmetic renames (`name`, `description`, `silkscreen_title`, component `label`), key reordering, and purely mechanical position edits.
   - `source_sha256` MUST change whenever any persisted layout, silkscreen, copper geometry, or electrical property changes.

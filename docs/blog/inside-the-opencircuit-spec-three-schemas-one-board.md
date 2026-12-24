---
title: "Inside the OpenCircuit spec: three schemas, one board."
seo_title: "Inside the OpenCircuit Spec: YAML DSL, RFC-8785 Canonical IR & ocspec v2 | OpenCircuit"
slug: "inside-the-opencircuit-spec-three-schemas-one-board"
date: "2026-12-24"
category: "Spec"
reading_time: "7 min read"
summary: "Why OpenCircuit separates human authoring (opencircuit: v1), deterministic hashing (opencircuit.design/v2), and datasheet parts (ocspec: v2)—with JSON Schema Draft 2020-12 contracts and SHA-256 verification."
keywords: "hardware design IR, RFC 8785 canonical PCB, hardware TDD assertions, declarative PCB specification, ocspec datasheet schema, JSON Schema EDA"
related: "why-circuit-boards-should-be-written-down,giving-ai-agents-a-real-physics-and-drc-loop-with-mcp"
---

A common mistake in hardware-as-code tools is forcing one file format to do three conflicting jobs: be pleasant for humans and LLMs to author, be byte-for-byte deterministic for caching and structural diffs, and describe every physical nuance of a datasheet component.

OpenCircuit splits those concerns into **three independently versioned, SHA-256-tracked JSON Schema Draft 2020-12 specifications** under `specs/`, tied together by `specs/manifest.json`.

## 1. `opencircuit: v1` — The board you write and read.

`opencircuit: v1` (`v1-rc1`) is the authoring format. It stays concise, readable, and forgiving of key ordering while capturing real engineering intent across ten pillars:

- **Physical geometry:** 2-layer and 4-layer stackups, custom polygon `board.outline`, internal milling `board.cutouts[]`, layer-bound copper `zones[]`, keepouts, mounting holes, and four substrates (`pcb`, `breadboard`, `perfboard`, `flex`).
- **Hierarchical reuse:** `modules:` and `uses:` let you define a power stage or sense channel once and stamp it cleanly across a board.
- **Executable Hardware TDD (`assertions:`):** declare expected net voltages, component currents, LED states, thermal limits, power budgets, and DRC cleanliness directly inside the board file.
- **Assembly SKU variants (`variants:`):** mark parts Do-Not-Populate (`dnp`) per SKU so fitted BOM, CPL, and MNA simulation stay synchronized while preserving bare copper pads.
- **Fab constraints & audited waivers (`constraints:`):** pick a fab preset (`jlcpcb_4l_standard`, `oshpark_2l`, `pcbway_hdi`) and record explicit reviewer-signed waivers when a rule is intentionally bent.
- **Typed signal domains & bridges (`domains:`, `bridges:`):** distinguish `analog`, `digital`, `power`, `rf`, and `mixed` nets and enforce explicit domain crossings (`ERC-405`, `ERC-406`).
- **Locked manual copper (`routing.locked_nets`):** hand-routed critical nets and their vias stay untouched when the autorouter re-runs.
- **Analyses, DFT & harnesses:** declarative PVT corners, Monte Carlo Cpk sweeps, ENIG `testpoints[]`, board-to-board `connectors[]`, and shielded `harnesses[]`.

You can try editing a live `.oc.yaml` board right in your browser on the [specification page](/spec)—the compiled `opencircuit-spec-wasm` engine validates every key and reports faults on the exact line.

## 2. `opencircuit.design/v2` — The deterministic receipt.

Human-authored YAML has comments, reordered keys, and renamed labels. Build caches, ECO diffs, and regulatory traceability need mathematical determinism.

When OpenCircuit compiles a board, it emits an **`opencircuit.design/v2`** canonical snapshot (`opencircuit-core::canonical`):

- **Nanometer integer quantization:** floating-point coordinates are quantized to exact integer nanometers so `12.000000000000002 mm` never produces phantom diffs across platforms.
- **Durable opaque IDs:** entities receive deterministic `part_<hex>` and `net_<hex>` identifiers.
- **RFC-8785 JCS canonicalization + dual FIPS 180-4 SHA-256 hashes:**
  - `source_sha256` fingerprints the full persisted design (every label, coordinate, pour, and trace).
  - `sim_semantic_sha256` fingerprints only electrical semantics—renaming a description, reordering YAML keys, or adjusting silkscreen leaves `sim_semantic_sha256` **byte-for-byte identical**.

That invariant is tested continuously in CI and powers our structural ECO diff (`IDENTICAL` vs `LAYOUT_OR_METADATA_ONLY` vs `ELECTRICAL_CHANGE`) and the provenance block printed on Sheet 3 of every exported PDF print pack.

## 3. `ocspec: v2` — Parts straight from the datasheet.

A resistor is easy. A dual op-amp with separate Unit A, Unit B, and Power symbols—or a QFN microcontroller with an exposed thermal pad (`EP`) requiring segmented solder paste apertures and ground stitching vias—is where toy formats collapse.

`ocspec: v2` (backwards-compatible with `ocspec: v1`) captures normalized electrical ratings, tolerances, parametric 3D bodies, `symbol_units[]`, explicit `pin_to_pad` mappings, and physical `padstacks[]` (including `thermal_exposed` pads). All 13 validation rules run automatically when ingesting raw datasheet text (`opencircuit-engine spec ingest`) or loading from the [100-part component catalog](/components).

```yaml
ocspec: v2
id: lm358_soic8
part_number: LM358DR
package: SOIC-8
symbol_units:
  - unit: A
    pins: [IN1+, IN1-, OUT1]
  - unit: B
    pins: [IN2+, IN2-, OUT2]
  - unit: PWR
    pins: [VCC, GND]
pin_to_pad:
  OUT1: "1"
  IN1-: "2"
  IN1+: "3"
  GND: "4"
  IN2+: "5"
  IN2-: "6"
  IN2-: "7"
  VCC: "8"
```

## Immutable once frozen.

Every schema in `specs/manifest.json` carries a verified SHA-256 digest checked on every commit by `scripts/release-check.sh` and mirrored to the public site via `scripts/spec-data.mjs`. While OpenCircuit is on the `0.x` train, channels stay explicitly marked `v1-rc1` and `v2-alpha1`. Once `v1.0.0` ships, released schema directories become permanently immutable—breaking changes will always require a new major root token.

Explore all three live schemas, interactive starters, and validation rules on the [OpenCircuit Spec page](/spec).

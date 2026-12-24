---
title: "Inside the OpenCircuit spec: three schemas, one board."
seo_title: "Inside the OpenCircuit Spec: YAML DSL, RFC-8785 Canonical IR & ocspec v2 | OpenCircuit"
slug: "inside-the-opencircuit-spec-three-schemas-one-board"
date: "2026-12-24"
category: "Spec"
reading_time: "7 min read"
summary: "Why OpenCircuit separates human authoring (opencircuit: v1), deterministic hashing (opencircuit.design/v2), and datasheet parts (ocspec: v2)—with JSON Schema Draft 2020-12 contracts and SHA-256 verification."
keywords: "hardware design IR, RFC 8785 canonical PCB, hardware TDD assertions, declarative PCB specification, ocspec datasheet schema, JSON Schema EDA"
cover: "cover-spec.webp"
cover_alt: "Exploded isometric technical diagram of three obsidian layers: QFN thermal padstack, copper trace layer, and geometric blueprint wireframe"
cover_caption: "Three separated layers of truth: datasheet padstacks (ocspec: v2), canonical copper & connectivity (opencircuit.design/v2), and human authoring (opencircuit: v1)."
cover_credit: "OpenCircuit editorial plate"
related: "why-circuit-boards-should-be-written-down,giving-ai-agents-a-real-physics-and-drc-loop-with-mcp"
---

<PostBrief kind="explainer" audience="EDA architects, hardware CI engineers, and SDK authors" prerequisites="JSON Schema | YAML | Basic PCB stackups">
Forcing one file format to handle human readability, cryptographic build determinism, and multi-unit datasheet padstacks always creates a bad compromise. OpenCircuit splits those three jobs into three independently versioned JSON Schema Draft 2020-12 specifications.
</PostBrief>

A common mistake in hardware-as-code tools is forcing one file format to do three conflicting jobs: be pleasant for humans and LLMs to author, be byte-for-byte deterministic for caching and structural diffs, and describe every physical nuance of a datasheet component.

OpenCircuit splits those concerns into **three independently versioned, SHA-256-tracked JSON Schema Draft 2020-12 specifications** under `specs/`, tied together by `specs/manifest.json`.

<StatGroup>
  <Stat label="Authoring DSL" value="v1-rc1" context="opencircuit: v1 — readable YAML/JSON with 10 pillars." />
  <Stat label="Canonical IR" value="v2-alpha1" context="opencircuit.design/v2 — RFC-8785 JCS + dual SHA-256." />
  <Stat label="Part Datasheets" value="v2-alpha1" context="ocspec: v2 — multi-unit symbols & thermal padstacks." />
</StatGroup>

## 1. `opencircuit: v1` — The board you write and read.

`opencircuit: v1` (`v1-rc1`) is the authoring format. It stays concise, readable, and forgiving of key ordering while capturing real engineering intent across ten pillars:

- **Physical geometry:** 2-layer and 4-layer stackups, custom polygon `board.outline`, internal milling `board.cutouts[]`, layer-bound copper `zones[]`, keepouts, mounting holes, and four substrates (`pcb`, `breadboard`, `perfboard`, `flex`).
- **Hierarchical reuse:** `modules:` and `uses:` let you define a power stage or sense channel once and stamp it cleanly across a board.
- **Executable Hardware TDD (`assertions:`):** declare expected net voltages, component currents, LED states, thermal limits, power budgets, and DRC cleanliness directly inside the board file.
- **Assembly SKU variants (`variants:`):** mark parts Do-Not-Populate (`dnp`) per SKU so fitted BOM, CPL, and MNA simulation stay synchronized while preserving bare copper pads.
- **Fab constraints & audited waivers (`constraints:`):** pick a fab preset (`jlcpcb_4l_standard`, `oshpark_2l`, `pcbway_hdi`) and record explicit reviewer-signed waivers when a rule is intentionally bent.
- **Typed signal domains & bridges (`domains:`, `bridges:`):** distinguish `analog`, `digital`, `power`, `rf`, and `mixed` nets and enforce explicit domain crossings (`ERC-405`, `ERC-406`).
- **Locked manual copper (`routing.locked_nets`):** hand-routed critical nets and their vias stay untouched when the autorouter re-runs.

<LayerStack title="4-layer stackup declared in opencircuit: v1" />

## 2. `opencircuit.design/v2` — The deterministic receipt.

Human-authored YAML has comments, reordered keys, and renamed labels. Build caches, ECO diffs, and regulatory traceability need mathematical determinism.

When OpenCircuit compiles a board, it emits an **`opencircuit.design/v2`** canonical snapshot (`opencircuit-core::canonical`) quantized to exact integer nanometers, with durable opaque `part_<hex>` / `net_<hex>` IDs and two FIPS 180-4 SHA-256 hashes:

<Callout type="spec" title="Cosmetic-rename invariance contract">
`sim_semantic_sha256` MUST remain byte-for-byte identical when you reorder YAML keys, rename silkscreen labels, edit descriptions, or nudge non-electrical metadata—while `source_sha256` flips on every persisted byte change.
</Callout>

That invariant is tested continuously in CI and powers our structural ECO diff (`IDENTICAL` vs `LAYOUT_OR_METADATA_ONLY` vs `ELECTRICAL_CHANGE`) and the provenance block printed on Sheet 3 of every exported PDF print pack.

## 3. `ocspec: v2` — Parts straight from the datasheet.

A resistor is easy. A dual op-amp with separate Unit A, Unit B, and Power symbols—or a QFN microcontroller with an exposed thermal pad (`EP`) requiring segmented solder paste apertures and ground stitching vias—is where toy formats collapse.

`ocspec: v2` (backwards-compatible with `ocspec: v1`) captures normalized electrical ratings, tolerances, parametric 3D bodies, `symbol_units[]`, explicit `pin_to_pad` mappings, and physical `padstacks[]`.

<CodeTabs>
<CodeTab label="ocspec: v2 (LM358)" lang="yaml">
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
</CodeTab>
<CodeTab label="CLI datasheet ingest" lang="sh">
# Turn raw datasheet text into a validated ocspec/v2 part definition
opencircuit-engine spec ingest datasheet.txt --out parts/lm358.ocspec.yaml
opencircuit-engine spec validate parts/lm358.ocspec.yaml
</CodeTab>
</CodeTabs>

## Immutable once frozen.

Every schema in `specs/manifest.json` carries a verified SHA-256 digest checked on every commit by `scripts/release-check.sh` and mirrored to the public site via `scripts/spec-data.mjs`. Once `v1.0.0` ships, released schema directories become permanently immutable—breaking changes will always require a new major root token.

<GithubLink url="https://github.com/castlemilk/opencircuit/blob/main/specs/manifest.json" label="specs/manifest.json — SHA-256 verified schema registry" />

<KeyTakeaways>
  <Takeaway>Splitting authoring (`opencircuit: v1`), determinism (`opencircuit.design/v2`), and part physics (`ocspec: v2`) keeps each format sharp and small.</Takeaway>
  <Takeaway>Nanometer quantization plus RFC-8785 canonicalization eliminates phantom floating-point diffs across macOS, Linux, and Windows.</Takeaway>
  <Takeaway>You can edit and validate `.oc.yaml` files live in your browser on the Spec page using the compiled `opencircuit-spec-wasm` engine.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Try the live spec bench in your browser." subtitle="Edit real .oc.yaml boards and watch the WASM schema checker highlight mistakes on the exact line." href="/spec" button="Open the spec" />

# Changelog

All notable changes to **OpenCircuit** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) alongside the [OpenCircuit Specification Versioning Policy](./specs/VERSIONING.md).

> **Pre-1.0 Train:** OpenCircuit is currently on the **`0.10.x` alpha/rc pre-release train**. `v1.0.0` GA is intentionally held until every reliability, Cuttlefish CI, real-world fab QA, and mixed-signal co-simulation gate in [`docs/releases/PROGRESSION.md`](./docs/releases/PROGRESSION.md) is verified end-to-end.

---

## [Unreleased]

### Fixed — Copper pours no longer short other nets
- **Pours are resolved before export** (`opencircuit-core::copper`): `zones[]` and `gnd_copper_pour` used to be written as one solid region over the pads, vias, traces and holes of every other net. They now keep the board's clearance from other nets, drilled holes, cutouts, keepouts and the board edge, join their own pads with thermal spokes, follow zone priority, and leave out scraps that reach nothing.
- **Clearance** is the largest of the zone's `clearance_mm`, `constraints.min_clearance_mm` and either net's `net_rules.clearance_mm`. The edge gap is `constraints.min_edge_clearance_mm`.
- **IPC-2581**: inner-layer traces were written onto the top copper. Every copper layer now has its own feature set, with planes, pads and vias.
- **KiCad**: `zones[]` were dropped on export, and any imported zone became a ground pour on the bottom layer. Zones now keep their net, layer, clearance, spokes and priority both ways, and inner-layer tracks import onto their own layer.

### Added — Net-by-net copper check
- `audit_copper` reports shorts, open nets, holes drilled through copper, unresolved copper and gaps below the rules. Design sign-off, the system dossier, the MCP `cam_manifest` and `preflight_cam_export_strict` use it, and a fab archive for an unsafe board carries `*.DO_NOT_FABRICATE.txt`.

---

## [0.10.0-alpha.1] — 2026-12-22 (Pre-Release)

First structured pre-release establishing the **versioned specification registry (`specs/`)**, shipping all **7 Spec Evolution Pillars** across the Rust core engine, MNA physics solver, 3D `wgpu` renderer, WASM Browser Studio, Native Desktop CAD, 22-tool MCP server, and polyglot YAML / TypeScript / Python / Go SDKs.

### Added — Versioned Specifications (`specs/`)
- **Pre-1.0 Spec Registry** ([`specs/manifest.json`](./specs/manifest.json) & [`specs/VERSIONING.md`](./specs/VERSIONING.md)) with SHA-256-tracked JSON Schema Draft 2020-12 files:
  - `opencircuit: v1` (`v1-rc1`, `rc`) — Circuit Authoring DSL
  - `opencircuit.design/v2` (`v2-alpha1`, `alpha`) — RFC-8785 Canonical Design Snapshot IR
  - `ocspec: v2` (`v2-alpha1`, `alpha`, backwards-compatible with `v1`) — Component Datasheet & Multi-Unit Padstack Spec
- **Pillar 1 — Executable Hardware Contracts (`assertions:`)**: Declarative Hardware TDD (`net_voltage`, `max_temp_c`, `component_current_ma`, `led_active`, `total_power_w`, `drc_clean`) evaluated live in MNA + DRC, MCP `build_and_verify_circuit`, and Studio UI.
- **Pillar 2 — Assembly Variants & DNP (`variants:`)**: Named SKU variants excluding Do-Not-Populate components from fitted BOM & CPL and opening them in MNA simulation while preserving bare PCB copper footprints.
- **Pillar 3 — Board Constraints & Audited Waivers (`constraints:`)**: Fab house presets (`jlcpcb_4l_standard`, `oshpark_2l`, `pcbway_hdi`), custom DRC thresholds, and audited waivers (`code`, `target`, `reason`, `reviewer`).
- **Pillar 4 — Typed Multi-Domain Connectivity (`domains:` & `bridges:`)**: Typed `analog`, `digital`, `power`, `rf`, and `mixed` net domains + explicit cross-domain bridges (`adc_threshold`, `dac_driver`, `schmitt_comparator`, `level_shifter`, `opto_isolator`) enforced by `ERC-405` and `ERC-406`.
- **Pillar 5 — RFC-8785 Canonical Snapshots & Locked Manual Copper**: Zero-dependency FIPS 180-4 SHA-256 (`opencircuit-core::canonical`), exact nanometer integer quantization, durable opaque entity IDs (`part_<hex>`, `net_<hex>`), dual `source_sha256` / `sim_semantic_sha256` receipts (cosmetic-rename invariant), and `routing.locked_nets` verbatim manual copper preservation across autorouting.
- **Pillar 6 — Non-Rectangular Outlines, Milling Cutouts & Copper Pour Zones**: Custom polygon `board.outline`, internal `board.cutouts[]` slots, and layer-bound `zones[]` copper pours enforced by `DRC-303`/`DRC-304`, plotted to RS-274X `.gko` and `G36/G37` copper layers, and rendered synchronously in 3D WebGPU and 2D SVG.
- **Pillar 7 — Multi-Unit `ocspec: v2` Device Definitions**: `symbol_units[]` (e.g., dual Op-Amp Unit A/B/PWR), `pin_to_pad` maps, and physical `padstacks[]` (including `thermal_exposed` `EP` pads) enforced across 13 validation checks.

### Added — SDKs, MCP, Studio & Release Tooling
- **Full 7-Pillar Parity in TypeScript (`0.10.0-alpha.1`), Python (`0.10.0a1`) & Go SDKs**: `setBoardOutline`, `addCutout`, `addZone`, `addDomain`, `addBridge`, `setConstraints`, `addVariant`, `addAssertion`, and `lockNet`.
- **22-Tool Native Rust MCP Server & 16-Brief Synthesis Benchmark**: `build_and_verify_circuit` returns live `canonical` dual SHA-256 receipts & Hardware TDD assertion outcomes; `export_fabrication` supports `format: "canonical_v2"`; 16/16 benchmark briefs pass in `< 100 ms`.
- **Studio UI Spec v2 Contracts & Canonical Receipt Card**: Live `source_sha256` / `sim_semantic_sha256` receipts, 1-click Canonical v2 JSON download, interactive `+ Milling Cutout` / `+ GND Copper Zone` controls, and 2D/3D synchronized rendering.
- **Release Gate Tooling**: `scripts/release-check.sh` and `taskfiles/release.yml` (`task release:check`, `task release:bundle`, `task release:tag`).

---

## [0.9.0] — Pre-Release Milestone (Project Studio, 4L Stackup & Hierarchical Modules)
- Strict 4-layer Gerber separation (`.gtl`, `.g1l`, `.g2l`, `.gbl` — 11-file CAM package) + `preflight_cam_export` fabrication guards (`f7ce703`).
- Platform Design IR architecture ADR ([`docs/architecture/adr-001-design-ir.md`](./docs/architecture/adr-001-design-ir.md)) & experimental connectivity preview (`95b6128`).
- Interactive 2D Schematic Sheet with bidirectional 2D↔3D cross-probing, 4-layer copper coloring, IEEE symbols & hierarchical module frames (`547d739`).
- Individual 4-layer copper visibility toggles (`L1..L4`) in Rust core, renderer, WASM, Web Studio, and Desktop CAD + declarative `modules:` / `uses:` hierarchical subcircuits (`3c92e38`).
- Enforced `DRC-401..404` (`net_rules` width/length/layer, IPC-2141 Z0/Zdiff & diff-pair skew) + physical 4-layer 3D copper Z-heights (`c3b5e19`).
- Extended `opencircuit: v1` with `layers:`, `sources:`, catalog `part_id:`, `routing:`, pin-alias normalization & 22-tool MCP (`de55484`).
- Project-centric Studio Workspace with pluggable Disk vs Cloud storage backend hooks & guided Builder Stories (`bb8bfd5`, `c817cf6`, `f659d9c`).

---

## [0.7.0] — Pre-Release Milestone (100-Part Vault, `ocspec/v1`, Perf Lab & MCP)
- Keepout-aware detour autorouter (`DRC-301`), mounting holes (`DFM-302`), 3D surface thermal/PDN heatmaps, FMEA fault injection, smart DRC auto-fixer, and 6-gate Engineering Design Sign-Off Dossier (`23e7c76`, `12e428e`, `de3f11e`, `d90f897`).
- Native Rust MCP JSON-RPC 2.0 server (`opencircuit-engine mcp`) + Connect-Go Streamable HTTP `/mcp`, REST `/api/v1/*`, OpenAPI 3.1, and bidirectional SSE live Studio sync (`8d5d55e`).
- 100-part normalized Hardware Vault with datasheets, process tolerances, declarative `ocspec/v1` YAML/JSON specs, and PDF/dataspec auto-ingestor (`1d91d7f`, `de08d6b`).
- Movable first-class spatial EMC/thermal/ESD noise emitter components (`b6fc181`, `f4313c8`).
- Statistical benchmark suite (`task bench`), Perfetto Chrome Trace export (`task profile`), GPU 4KB telemetry uniforms, sparse MNA LU, FMG FEM, and zero-GC browser ring buffers (`21225ac`, `052f6f6`, `4b9ac81`).

---

## [0.4.0] — Pre-Release Milestone (Multi-Substrate Studio & Altium-Class CAD)
- Figma × Swiss RPDC 3-zone spatial studio UI, Shadcn controls, `⌘K` command palette, bespoke isometric component renders, and cursor-anchored pinch-to-zoom (`46d8ada`, `18c5644`, `dc74412`, `e29f286`).
- Live substrate switching across **4-Layer FR4 PCB**, **830-Tie Solderless Breadboard** (3D parabolic jumper wires & tactile live switches), **Phenolic Perfboard**, and **Kapton Flex FPC** (`ac489a2`, `dc74412`).
- ISO STEP AP214 MCAD export, 3D enclosure collision cage, IPC-2581 Rev B XML, 2D FEM Thermal/PDN PDE solver, 1 MHz–5 GHz S-Parameter VNA, TDR/Eye diagram SI, KiCad 8 & Altium ASCII importers, SPICE `.MODEL` importer, and Hardware ECO diff (`f233079`, `7bcb15c`, `af6c898`, `f44becb`).

---

## [0.1.0] — Initial Foundation
- Core Rust workspace (`opencircuit-core`, `opencircuit-sim`, `opencircuit-render`, `opencircuit-engine`, `opencircuit-desktop`, `opencircuit-wasm`, `opencircuit-proto`).
- Nonlinear DC/Transient MNA solver, multi-pass HDR `wgpu` 3D renderer (5 shaders), triggered Component DSO, RS-274X Gerber/Excellon CAM, Connect-Go + Buf/Protobuf API gateway, and YAML / TypeScript / Python / Go SDKs (`afe27e9`).

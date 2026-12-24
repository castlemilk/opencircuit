# Changelog

All notable changes to **OpenCircuit** are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html) alongside the [OpenCircuit Specification Versioning Policy](./specs/VERSIONING.md).

> **Pre-1.0 Train:** OpenCircuit is currently on the **`0.10.x` alpha/rc pre-release train**. `v1.0.0` GA is intentionally held until every reliability, Cuttlefish CI, real-world fab QA, and mixed-signal co-simulation gate in [`docs/releases/PROGRESSION.md`](./docs/releases/PROGRESSION.md) is verified end-to-end.

---

## [Unreleased]

---

## [0.10.0] — 2026-12-24

First full **`v0.10.0`** minor release graduating the `0.10.0-beta.1` fabrication-geometry, multi-board system, 13-format export, Hardware ECO Diff, and unified design-system milestone with cross-platform native installers and CLI/Desktop polish.

### Added — Cross-Platform Native Packaging & Verified Installers
- **Native installers & reproducible packager (`scripts/package-release.sh`, `scripts/install.sh`, `scripts/install.ps1`)**:
  - **macOS Apple Silicon (`arm64`) & Intel (`x64`)**: drag-and-drop `OpenCircuit.app` `.dmg` disk images (with `.icns` app icon, `/Applications` symlink, and ad-hoc codesign) plus portable CLI/server `.tar.gz` archives.
  - **Linux `x86_64` & `arm64`**: zero-dependency `.tar.gz` bundles including `opencircuit.desktop` launcher and `install-local.sh`.
  - **Windows `x86_64`**: portable `.zip` bundle (`opencircuit-desktop.exe`, `opencircuit-engine.exe`, `opencircuit-server.exe`) plus SHA-256-verifying PowerShell installer (`PATH` + Start Menu shortcut).
- **Cuttlefish-only cross-platform release workflow (`.github/workflows/release.yml`)**: builds Linux ARM64, Linux x86_64, and Windows x86_64 packages on `[self-hosted, cuttlefish, isolated, linux]` rigs and attaches unified `SHA256SUMS.txt`.
- **CLI & Gateway version introspection**: added `--version` to `opencircuit-engine` (`clap`), `-version` and `/healthz` `"version"` reporting to `opencircuit-server` (stamped via `-ldflags` during release packaging).

### Polished — Unified Design System Across Web Studio, Public Site & Native Desktop
- Aligned the Desktop Studio `Compare` (`EcoDiff`) state badges with the `web/design/tokens.json` signal-color rules (`INK` / `INK_2` / `CAUTION` instead of layer metals), keeping `node scripts/design-tokens.mjs --check` at zero stray colors across all 67 web files and the native Rust Desktop app.
- Upgraded `/studio-features` (`web/studio.html`, `web/site/studio.js`) with OS auto-detection, direct download links for macOS/Linux/Windows, copyable SHA-256-verified one-liner install commands, and `SHA256SUMS.txt`.
- Ignored local `.wrangler/` deploy cache in `.gitignore`.

---

## [0.10.0-beta.1] — 2026-12-24 (Pre-Release)

Major stabilization, fabrication-grade geometry, interchange, multi-board systems, ECO diffing, and unified design-system milestone across the Rust core, Browser & Desktop Studios, 26-tool MCP server, Connect-Go gateway, and TypeScript / Python / Go SDKs.

### Added — Unified Design System, Live WASM Spec Bench & Static Public Site
- **Single-source design system (`web/design/`)**: `tokens.json` generates `web/design/tokens.css`, `web/design/tokens.js`, `crates/opencircuit-desktop/src/tokens.rs`, and `crates/opencircuit-desktop/src/icons.rs`, enforced by `node scripts/design-tokens.mjs --check` (zero stray colors across all 64 web files & desktop app, ≥ 4.5:1 contrast).
- **Live browser spec checker (`opencircuit-spec-wasm`)**: compiles a lightweight WASM engine into `web/src/spec-wasm/` powering interactive `.oc.yaml` board building, schema checking, and copper/routing verification directly inside `web/landing.html` and `web/spec.html`.
- **Static public site builder (`scripts/build-site.mjs`, `docs/deploy.md`, `wrangler.jsonc`)**: assembles content-hashed immutable assets (`dist/site`) verified for zero broken links/assets/imports and ready for Cloudflare deployment (`opencircuit.beneb.systems`).
- **Desktop & Web Studio UI rebuild**: docked panels, trace rail, 4-layer copper controls, near-black default 3D stage (with light stage option), plain-language controls, and unified Compare view.

### Added — Pillars 8–10, Production Print Packs, KiCad 8/9, iBOM & Hardware ECO Diff
- **Pillar 8–10 Verification & Multi-Board Systems**: declarative `analyses:` (PVT corners, 12-bin Monte Carlo Cpk histogram, AC Bode, parametric sweeps), first-class ENIG `testpoints[]` (`ERC-407`/`DRC-305`), board-to-board `connectors[]` & shielded `harnesses[]` (`ERC-408`/`DRC-306`, ASTM B258 `wirelist.csv`), and multi-board `opencircuit_system: v1` assemblies (`SYS-501..504`, coupled cavity thermal model, 3D stacked view, 47-file deterministic `.release.zip` with `SHA256SUMS.txt`).
- **13-Format Unified Export (CLI, REST `POST /api/v1/export`, MCP `export_fabrication`, Studio & SDKs)**: zero-dependency 3-page ISO-32000 PDF Print Pack (`printpack.pdf`), standalone offline Interactive HTML BOM (`ibom.html`), ISO-7200 Schematic & Assembly SVGs, bidirectional KiCad 8/9 (`.kicad_sch` + `.kicad_pcb` import & export), SPICE `.cir` & hierarchical `.SUBCKT` / multi-board `.system.cir`, STEP AP214, IPC-2581 XML, BOM CSV, RS-274X/Excellon CAM ZIP, and RFC-8785 Canonical v2 JSON.
- **Structural Hardware ECO Diff (`opencircuit-core::eco`, CLI `diff`, REST `POST /api/v1/diff`, MCP Tool #26 `diff_circuits`, TS/Python/Go SDKs, Studio Compare Modal + 2D Schematic Overlay, Desktop `Compare` tab)**: dual RFC-8785 hash impact classification (`IDENTICAL` / `LAYOUT_OR_METADATA_ONLY` / `ELECTRICAL_CHANGE`), SI-formatted component/net/copper/via/BOM/DRC deltas, and PR-ready Markdown export.
- **Interactive RS-274X Gerber & Excellon 2D Layer Viewer** in Browser Studio with per-layer toggles, All/Top/Bottom presets, and `Measure` / `Shift+Click` mm/mil caliper.
- **Native Cuttlefish CI (`cuttlefish.yaml`) & Loop-6 32-Benchmark Checkpoint**: 12× canonical snapshot deduplication in Release ZIP builds (`12.56 ms` P50 for 47 files), 32 release benchmarks, and 20-brief MCP synthesis gate across all 26 tools.

### Fixed — Parts get the pads of their real package
- **Land patterns** (`opencircuit-core::footprints`): pads used to be round and spread around made-up pin positions, so a 0603's two pads sat 4 mm apart. Each package now has its real pads, with place, size, corner radius, drill and pad number taken from the KiCad 7 footprint library. This covers 0603, 0805, 1206 and 2512 chips, SOD-123, SMA, SMB, PLCC-2, SRR1260 inductors, SOT-23, SOIC-8/14/16, LQFP-32, DIP-8/14/16, TO-220, DO-41, axial and radial leads, 5 mm LEDs, 6 mm push buttons, 5.08 mm terminals and test pads.
- **Every export draws them**: Gerber copper, mask and paste, Excellon, IPC-2581, KiCad (with KiCad's own footprint names and pad numbers) and the 3D board, all from one list. The router, thermal spokes, copper check and pad rules (`DRC-106`, `DFM-202`) measure from the real pad edges.
- **Placement file**: angles count anticlockwise from the package's KiCad orientation, as assembly houses expect. They used to run the other way.
- **Pin to pad**: op-amps, logic gates, transistors, diodes and other parts with a usual pinout connect to the right pad number. Metadata `package`, `pinout` and `lands` override the choice for one part. KiCad and `ocspec` imports keep their own pads where these differ.

### Added — Chips have their real pads and pin names
- **Pin tables** (`opencircuit-core::parts`) for 45 catalogue parts that had only placeholder pads, the ESP32 modules first, then the RP2040, STM32, AVR, PIC and nRF52840 microcontrollers, regulators, chargers, sensors, drivers and small transistors. Pads come from the KiCad footprint library or the maker's data sheet.
- **Pins by name**: a design writes `U1.IO18` or `U1.VBAT`, as in the data sheet. `GPIO18` and `IO18` are the same pin, a pin with several pads is named once, and a name the chip doesn't have is reported with the ones it does. The catalogue and the MCP tools list the real names and pad numbers.
- **Large pads under chips** get their solder paste through several openings, and vias to the ground plane may go through them.
- **Lead-outs**: the router reaches pads as close as 0.4 mm with a short track no wider than the pad, then carries on at the net's own width. `DFM-204` and `DRC-401` allow for that stretch, and the automatic fix no longer widens a track into its neighbour.
- **KiCad**: chips keep their pins, pad numbers and part numbers both ways, with a symbol of their own.
- The 3D view draws these chips at their real size, with leads on their pads.

### Changed — Sign-off knows what a chip needs
- A chip whose supply, ground or must-have pins (enable, feedback, boot) are left open blocks fabrication.
- An antenna keepout may hold the antenna end of a radio module, but not its pads or any other part.
- Pads of one part may be as close as 0.127 mm, unless the design sets its own `min_clearance_mm`.
- The ESP32 example has a 3.3 V supply, drives its output from the module and passes sign-off.
- Four catalogue parts still block: `TPS63020DSJR` and `BH1750FVI-TR` (no confirmed pad sizes), `2N2222A` (makers number its leads in opposite orders) and `USB4105-GF-A` (needs slotted holes).

### Changed — Chips need power, and unknown packages block sign-off
- Logic gates have `VCC` and `GND` pins, and op-amps use their supply pins. `audit_copper` reports a chip whose supply pin has no source.
- A part whose package or pinout isn't in the library keeps placeholder pads for viewing, and blocks fabrication until its `lands` are given.
- The example boards and presets were moved, powered and re-routed to fit.

### Fixed — The auto-router no longer shorts nets
- **Clearance-aware maze router** (`opencircuit-core::autorouter`): the old router drew each connection by its shape alone and ran through other nets' pads, traces and vias. Every track, via and stub now keeps the board's clearance (or the net's own, if larger) from other nets, holes, keepouts, slots and the board edge, and changes layer through vias when it has to. The same board always routes the same way.
- **Kept as drawn**: locked nets keep their vias as well as their traces, and re-routing no longer stacks a second copy of explicit traces.
- **Connector pins and testpoints** are routed to, including nets that only connectors use.
- **Breadboard and perfboard**: jumper wires are insulated, so they may cross. Perfboard's bottom tracks are bare copper and go through the router.
- Routing a board now takes milliseconds to tenths of a second, instead of microseconds.

### Added — Open connections are named
- `autoroute_board` returns a `RoutingReport`, and `open_connections` lists every link the copper doesn't make, with its pins and the cause. The studio and desktop status lines, `compile_yaml` messages (`Not routed: …`) and the MCP tools show it.

### Fixed — Copper pours no longer short other nets
- **Pours are resolved before export** (`opencircuit-core::copper`): `zones[]` and `gnd_copper_pour` used to be written as one solid region over the pads, vias, traces and holes of every other net. They now keep the board's clearance from other nets, drilled holes, cutouts, keepouts and the board edge, join their own pads with thermal spokes, follow zone priority, and leave out scraps that reach nothing.
- **Clearance** is the largest of the zone's `clearance_mm`, `constraints.min_clearance_mm` and either net's `net_rules.clearance_mm`. The edge gap is `constraints.min_edge_clearance_mm`.
- **IPC-2581**: inner-layer traces were written onto the top copper. Every copper layer now has its own feature set, with planes, pads and vias.
- **KiCad**: `zones[]` were dropped on export, and any imported zone became a ground pour on the bottom layer. Zones now keep their net, layer, clearance, spokes and priority both ways, and inner-layer tracks import onto their own layer.

### Added — Net-by-net copper check
- `audit_copper` reports shorts, open nets, holes drilled through copper, unresolved copper and gaps below the rules. Design sign-off, the system dossier, the MCP `cam_manifest` and `preflight_cam_export_strict` use it, and a fab archive for an unsafe board carries `*.DO_NOT_FABRICATE.txt`.

### Fixed — Every hole and pad reaches the fabrication files at its real size
- **One list of pads and holes** (`opencircuit-core::pads`): Gerber copper, mask, paste, Excellon, IPC-2581, KiCad and the copper check all read it.
- **Drills**: every via was drilled at 0.30 mm, every lead at 0.90 mm, and every mounting hole at the size of the first one. The drill file now has one tool for each diameter in the design. TO-220 leads get 1.10 mm and two-pin terminals 1.50 mm.
- **Unplated holes** have their own file, `*.npth.drl`, which holds `plated: false` mounting holes and the four default corner holes. They used to be in the plated file.
- **Connectors**: JST-XH, 2.54 mm headers and 5.08 mm screw terminals now get pads, mask openings and holes. Micro-Fit, USB-C, XT60, SMA and custom connectors depend on the exact part, so they get none and block sign-off. JST-XH pitch is 2.50 mm (was 2.54).
- **Mask and rings**: testpoints and plated mounting holes get their mask openings, and plated mounting holes their copper ring. Pads over 5 mm are no longer cut down to 5 mm.
- **KiCad**: rotated parts were turned the wrong way in both directions, pads and drills had one fixed size, and testpoints, corner holes and nets used only by a connector were missing. Mounting holes and testpoints now import as such, not as resistors.
- **IPC-2581** lists every hole, plated and unplated, instead of vias alone.
- The assembly drawing and PDF show connector rows along the axis the holes use.

### Added — Drill check
- `audit_copper` reads the drill files back and compares every hole with the design: place, diameter, plating, none missing and none extra. It also reports plated holes without a ring and holes that cut into each other. Any of these blocks fabrication (`hole_faults`).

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

# OpenCircuit Release Progression & Path to `v1.0.0` GA

This document records the milestone progression across the **`0.x` pre-release train** and defines the strict, non-negotiable **GA Readiness Gates** required before cutting **`v1.0.0`**.

---

## Pre-1.0 Release Progression

| Release | Channel | Spec Channels | Key Milestones |
|---|---|---|---|
| **`v0.1.0`** | Foundation | `opencircuit: v1` (draft) | Rust workspace, nonlinear MNA solver, 5-shader `wgpu` 3D engine, Component DSO, Connect-Go + Protobuf gateway, initial YAML/TS/Python/Go SDKs (`afe27e9`). |
| **`v0.4.0`** | CAD & Substrates | `opencircuit: v1` (draft) | 45° routing, diff pairs, meander tuning, STEP AP214, IPC-2581, 2D Thermal/PDN FEM, S-Parameter VNA, TDR/Eye SI, Breadboard/Perfboard/Flex FPC substrates, Figma × Swiss RPDC Studio (`f233079`..`e29f286`). |
| **`v0.7.0`** | Vault, EMC & MCP | `opencircuit: v1`, `ocspec: v1` | 100-part Hardware Vault, datasheet auto-ingestor, movable spatial EMI/ESD/thermal probes, keepout-aware autorouter (`DRC-301`/`DFM-302`), 6-gate Sign-Off Dossier, native Rust MCP server, Perfetto profiling & 2.2–6.5× perf wins (`21225ac`..`d90f897`). |
| **`v0.9.0`** | Studio & 4L Stackup | `opencircuit: v1` (extended) | Disk/Cloud project workspace, 4L strict Gerber separation (11-file CAM + preflight guards), 4L 3D Z-heights & visibility toggles, `modules:`/`uses:` hierarchy, 2D↔3D cross-probing, 22-tool MCP (`bb8bfd5`..`f7ce703`). |
| **`v0.10.0-alpha.1`** | Pre-Release | `v1-rc1`, `design/v2-alpha1`, `ocspec/v2-alpha1` | Formal `specs/` registry + SHA-256 manifest, all 7 Spec Evolution Pillars (`assertions`, `variants`, `constraints`, `domains`/`bridges`, RFC-8785 canonical dual-hash snapshots + `locked_nets`, `outline`/`cutouts`/`zones`, `ocspec: v2` multi-unit padstacks), TS/Py/Go SDK parity, Studio v2 Contracts UI, 16-brief MCP benchmark & 6-gate `release-check.sh`. |
| **`v0.10.0-beta.1`** | Pre-Release | `v1-rc1`, `design/v2-alpha1`, `ocspec/v2-alpha1` | Real KiCad 7 land patterns & 96/100 catalog chips with datasheet pads/pin names, clearance-aware maze autorouter, net-by-net copper & drill audits (`opencircuit-core::copper`, `pads`, `footprints`), Pillars 8–10 (PVT/Cpk, DFT testpoints, harnesses, multi-board `opencircuit_system: v1` + 47-file `.release.zip`), 13-format unified export (3-page PDF, offline iBOM, ISO-7200 SVGs, bidirectional KiCad 8/9, SPICE `.SUBCKT`), Hardware ECO Diff across CLI/REST/SDKs/26-tool MCP/Web/Desktop, unified design system (`web/design/`) with live `opencircuit-spec-wasm` bench & `dist/site` builder, 32-benchmark & 20-brief MCP gates. |
| **`v0.10.0`** | Minor Release | `v1-rc1`, `design/v2-alpha1`, `ocspec/v2-alpha1` | Graduates `0.10.0-beta.1` with signed-checksum cross-platform downloads (macOS Apple Silicon & Intel `.dmg`/`.tar.gz`, Linux `x64`/`arm64` `.tar.gz`, Windows `x64` `.zip`), SHA-256-verifying `install.sh`/`install.ps1` one-liners, Cuttlefish-only cross-platform release workflow, CLI/server `--version` reporting, and full design-system signal alignment across Browser Studio, Public Site & Native Desktop. |
| **`v0.11.0`** | **Minor Release (Current)** | `v1-rc1`, `design/v2-alpha1`, `ocspec/v2-alpha1` | **100/100 measured fab-ready catalog parts** + Excellon `G85` routed slots, SPICE accuracy & soak/fuzz endurance CI suites, Dual-Cursor Scope + Copper Pour gap/spokes + Inline Editable BOM + Drag-and-Drop across Web Studio & Native Desktop, 2D Wire Bends & Picked Trace vertex editing, Agent Review staged diffs, Custom Shortcuts, Side-by-Side Visual Diff, Named Collab Presence, Homebrew/WinGet manifests, and 10 engineering blog & tutorial guides with `<LiveBoardCheck>`. |

---

## Pre-1.0 Stabilization Train

### `v0.10.0-beta.1` — Fabrication Geometry, Multi-Board Systems, Interchange & Design System *(Shipped 2026-12-24)*
- Real KiCad 7 land patterns, 45 catalog chip pin tables (96/100 parts ready for fab), clearance-aware maze autorouter, net-by-net copper pour clearance, real drill diameters + separate NPTH drill files, and `audit_copper` preflight guards.
- 13-format export (3-page PDF print pack, offline iBOM HTML, ISO-7200 SVGs, bidirectional KiCad 8/9, SPICE `.SUBCKT`, 47-file multi-board Release ZIP), Hardware ECO Diff across CLI/REST/SDKs/MCP/Web/Desktop, and the unified design system + `opencircuit-spec-wasm` site bench.

### `v0.10.0` — Fabrication Geometry, Multi-Board Systems, Design System & Cross-Platform Downloads *(Shipped 2026-12-24)*
- Graduates `v0.10.0-beta.1` with reproducible native releases for macOS (Apple Silicon & Intel `.dmg`/`.tar.gz`), Linux (`x64`/`arm64` `.tar.gz`), and Windows (`x64` `.zip`), Cuttlefish-only cross-platform CI packaging, verified one-liner installers, `--version` CLI/server introspection, and live Cloudflare public site deployment (`opencircuit.beneb.systems`).

### `v0.11.0` — 100/100 Fab Catalog, SPICE & Soak Suites, Studio/Desktop Interactive CAD Parity *(Shipped 2026-12-24)*
- Completed all 100/100 catalog parts (`TPS63020DSJR`, `BH1750FVI-TR`, `2N2222A`, `USB4105-GF-A` with Excellon `G85` routed oblong shield slots).
- Added analytical SPICE accuracy tests (`spice_accuracy.rs`, including active `bridges[]` hysteresis + `sample_period_ns`) and soak/fuzz endurance tests (`soak_fuzz.rs`, 108-part routing, corrupt YAML recovery, 250-step undo/redo fuzz) wired into Cuttlefish CI.
- Shipped Dual-Cursor Scope, Copper Pour Gap & Thermal Spokes, Inline Editable BOM, and Drag-and-Drop File Open across both Web Studio and Native Desktop, plus 2D Wire Bends & Net Naming, Picked Trace Vertex Editing, Agent Review Staged Diffs, Custom Shortcuts, Side-by-Side Visual Diff, and Named Collaborator Presence.
- Added Homebrew Cask/Formula, WinGet 1.6 manifests, Cuttlefish-only SDK publishing workflow, and 10 MDX blog/tutorial articles with `<LiveBoardCheck>`.

### `v0.12.0` — Physical Fab Sign-Off, Named Revision Branches & Spec v1 Freeze Prep
- Order physical 2L/4L test boards from unmodified OpenCircuit Gerber + Excellon exports and record bring-up results.
- Add named revision branches, multi-file board tabs, and floating panels across Studio & Desktop.
- Finalize public review of `specs/opencircuit/v1-rc1`, `specs/design-ir/v2-alpha1`, and `specs/ocspec/v2-alpha1` prior to immutable `v1.0.0` freeze.

---

## Mandatory `v1.0.0` GA Readiness Gates

OpenCircuit MUST NOT be tagged `v1.0.0` until **every gate below is demonstrably green**:

- [ ] **Automated Release Gate (`scripts/release-check.sh`)**: 100% pass across version parity, spec SHA-256 integrity, Rust workspace, TypeScript/Python/Go SDKs, WASM build, and MCP synthesis benchmark.
- [ ] **Cuttlefish CI Sign-Off**: Green CI + release artifact builds on approved Cuttlefish runners (zero hosted-runner fallback).
- [ ] **Frozen Spec Review**: `opencircuit: v1` (`1.0.0`), `opencircuit.design/v2` (`2.0.0`), and `ocspec: v2` (`2.0.0`) schemas frozen with zero known ambiguities and complete round-trip conformance tests.
- [ ] **Real-World Fabrication Verification**: Exported 2L and 4L Gerbers + drills + CPL pass independent fab-house DFM checks (JLCPCB / OSH Park / PCBWay) with zero manual edits.
- [ ] **Mixed-Signal & Thermal Accuracy Verification**: Reference test circuits cross-checked against ngspice within agreed tolerances, including active `bridges[]` transient execution.
- [ ] **Desktop + Browser Studio Stability**: Zero panics/memory leaks across sustained interactive editing, save/reload persistence, and live MCP SSE sync sessions.

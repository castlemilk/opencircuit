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
| **`v0.10.0-alpha.1`** | **Pre-Release (Current)** | `v1-rc1`, `design/v2-alpha1`, `ocspec/v2-alpha1` | Formal `specs/` registry + SHA-256 manifest, all 7 Spec Evolution Pillars (`assertions`, `variants`, `constraints`, `domains`/`bridges`, RFC-8785 canonical dual-hash snapshots + `locked_nets`, `outline`/`cutouts`/`zones`, `ocspec: v2` multi-unit padstacks), TS/Py/Go SDK parity, Studio v2 Contracts UI, 16-brief MCP benchmark & 6-gate `release-check.sh`. |

---

## Pre-1.0 Stabilization Train

### `v0.10.0-beta.1` — Mixed-Signal Co-Simulation & Fab Hardening
- Execute `bridges[]` hysteresis & integer `sample_period_ns` directly in `opencircuit-sim` mixed-signal transient loop (not only ERC static checks).
- Add Studio UI controls for `variants:` SKU switching, multi-unit schematic gate placement, and `ocspec: v2` padstack inspection.
- Validate exported 4-layer Gerbers, Excellon drills, BOM, CPL, and STEP AP214 against independent Gerber viewers (KiCad GerbView / tracespace) and real fab house DFM uploaders.

### `v0.10.0-rc.1` — Multi-Platform Cuttlefish CI & Soak Verification
- Provision and verify Cuttlefish self-hosted runners (`[self-hosted, cuttlefish, isolated, linux]` + macOS/Windows build rigs) with green automated runs across all crates, SDKs, WASM, and Desktop builds.
- Complete browser WebGPU/WebGL2 + Native Rust Desktop endurance/soak tests (memory leak, 100+ component routing, undo/redo fuzzing, corrupt-YAML recovery).
- Finalize public review of `specs/opencircuit/v1-rc1`, `specs/design-ir/v2-alpha1`, and `specs/ocspec/v2-alpha1` prior to immutable freeze.

---

## Mandatory `v1.0.0` GA Readiness Gates

OpenCircuit MUST NOT be tagged `v1.0.0` until **every gate below is demonstrably green**:

- [ ] **Automated Release Gate (`scripts/release-check.sh`)**: 100% pass across version parity, spec SHA-256 integrity, Rust workspace, TypeScript/Python/Go SDKs, WASM build, and MCP synthesis benchmark.
- [ ] **Cuttlefish CI Sign-Off**: Green CI + release artifact builds on approved Cuttlefish runners (zero hosted-runner fallback).
- [ ] **Frozen Spec Review**: `opencircuit: v1` (`1.0.0`), `opencircuit.design/v2` (`2.0.0`), and `ocspec: v2` (`2.0.0`) schemas frozen with zero known ambiguities and complete round-trip conformance tests.
- [ ] **Real-World Fabrication Verification**: Exported 2L and 4L Gerbers + drills + CPL pass independent fab-house DFM checks (JLCPCB / OSH Park / PCBWay) with zero manual edits.
- [ ] **Mixed-Signal & Thermal Accuracy Verification**: Reference test circuits cross-checked against ngspice within agreed tolerances, including active `bridges[]` transient execution.
- [ ] **Desktop + Browser Studio Stability**: Zero panics/memory leaks across sustained interactive editing, save/reload persistence, and live MCP SSE sync sessions.

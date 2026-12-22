# OpenCircuit Release Progression & Train Playbook

This document captures the milestone progression from initial prototype to **`v1.0.0`** and defines the structured release train, gating criteria, and SemVer roadmap for future releases.

---

## Release Progression Timeline

| Release | Era / Theme | Spec Versions | Key Milestones |
|---|---|---|---|
| **`v0.1.0`** | Core Engine Foundation | `opencircuit: v1` (draft) | Rust workspace, nonlinear MNA solver, 5-shader `wgpu` 3D engine, Component DSO, Connect-Go + Protobuf gateway, initial YAML/TS/Python/Go SDKs (`afe27e9`). |
| **`v0.4.0`** | Altium-Class CAD & Multi-Substrate | `opencircuit: v1` (draft) | 45° routing, diff pairs, meander tuning, STEP AP214, IPC-2581, 2D Thermal/PDN FEM, S-Parameter VNA, TDR/Eye SI, Breadboard/Perfboard/Flex FPC substrates, Figma × Swiss RPDC Studio (`f233079`..`e29f286`). |
| **`v0.7.0`** | 100-Part Vault, EMC & Native MCP | `opencircuit: v1`, `ocspec: v1` | 100-part Hardware Vault, datasheet auto-ingestor, movable spatial EMI/ESD/thermal probes, keepout-aware autorouter (`DRC-301`/`DFM-302`), 6-gate Sign-Off Dossier, native Rust MCP server, Perfetto profiling & 2.2–6.5× perf wins (`21225ac`..`d90f897`). |
| **`v0.9.0`** | Project Studio, 4L Stackup & Modules | `opencircuit: v1` (extended) | Disk/Cloud project workspace, 4L strict Gerber separation (11-file CAM + preflight guards), 4L 3D Z-heights & visibility toggles, `modules:`/`uses:` hierarchy, 2D↔3D cross-probing, 22-tool MCP (`bb8bfd5`..`f7ce703`). |
| **`v1.0.0`** | **Stable 7-Pillar Versioned Platform** | `opencircuit: v1` (`1.0.0`), `design/v2` (`2.0.0`), `ocspec: v2` (`2.0.0`) | Formal `specs/` registry + frozen schemas, Hardware TDD (`assertions:`), `variants:`/DNP, `constraints:`/waivers, `domains:`/`bridges:`, RFC-8785 canonical dual-hash receipts + `locked_nets`, custom `outline`/`cutouts`/`zones`, `ocspec: v2` multi-unit padstacks, full SDK + Studio parity, 16-brief MCP benchmark (`eb83e43`..`v1.0.0`). |

---

## Upcoming Release Train

### `v1.1.0` — Live Mixed-Signal Co-Simulation & Studio Authoring Polish
- Event-driven digital co-simulation bridge execution honoring `bridges[]` hysteresis & integer `sample_period_ns` directly inside `opencircuit-sim`.
- Interactive Studio UI controls for `variants:` SKU switching, multi-unit schematic gate placement, and `ocspec: v2` padstack editor.
- Arc/bezier segments & corner fillet radii on `board.outline` (`opencircuit: v1.1.0` minor additive schema).

### `v1.2.0` — Hardware Fabrication & Exchange Ecosystem
- Bidirectional `opencircuit.design/v2` importer/exporter + round-trip KiCad 8 / Altium / IPC-2581 fidelity tests.
- Cuttlefish CI automated release packaging (macOS Apple Silicon, Linux x86_64/arm64, Windows x86_64 desktop binaries + WASM CDN bundle + versioned spec tarballs).

### `v2.0.0` — Native Multi-Domain Digital/HDL/FPGA Design IR (`ADR-001`)
- Unified `opencircuit: v2` authoring layer compiling natively to `opencircuit.design/v2` with multi-board harnesses, RTL/Verilog co-simulation modules, and timing/pin-constraint solvers.

---

## Mandatory Release Gate Checklist

Every tagged release (`vX.Y.Z`) MUST satisfy all gates automated in [`scripts/release-check.sh`](../../scripts/release-check.sh):
1. **Single Version Truth**: `VERSION`, `crates/Cargo.toml`, `sdks/typescript/package.json`, `sdks/python/pyproject.toml`, and `specs/manifest.json` all match `X.Y.Z`.
2. **Frozen Spec Integrity**: All schemas under `specs/` and `sdks/yaml/opencircuit.schema.json` parse cleanly and match their recorded SHA-256 digests in `specs/manifest.json`.
3. **Zero-Warning Core & Engine Tests**: `cargo test --workspace` passes 100%.
4. **Cross-Language SDK Tests**: TypeScript (`tsc` + `node --test`), Python (`pytest`), and Go (`go test ./...`) pass 100%.
5. **MCP Synthesis Regression Gate**: `node benchmarks/mcp_llm_bench.mjs` passes 100% with 0 DRC errors.
6. **Release Bundle Checksums**: `dist/opencircuit-specs-vX.Y.Z.tar.gz` and `dist/SHA256SUMS.txt` generated cleanly before tagging and publishing.
7. **Cuttlefish CI Compliance**: Release pipelines execute on Cuttlefish-managed runners only; never fall back to GitHub-hosted runners.

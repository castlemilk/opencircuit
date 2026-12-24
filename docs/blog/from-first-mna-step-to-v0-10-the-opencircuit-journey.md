---
title: "From the first MNA step to v0.10.0."
seo_title: "Building OpenCircuit: From a Rust MNA Solver to v0.10.0 | OpenCircuit"
slug: "from-first-mna-step-to-v0-10-the-opencircuit-journey"
date: "2026-12-24"
category: "Journey"
reading_time: "8 min read"
summary: "How OpenCircuit grew from a single Rust matrix solver and bare WebGPU viewport into a cross-platform PCB studio with real KiCad 7 footprints, a clearance-aware maze router, multi-board systems, and 26 MCP tools."
keywords: "Rust EDA engine, WebGPU PCB studio, MNA circuit simulator Rust, building an open source PCB tool, wgpu egui CAD, OpenCircuit v0.10.0"
related: "why-circuit-boards-should-be-written-down,portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
---

OpenCircuit did not start as a grand manifesto. It started with a frustration: why does every tool that simulates circuits look and behave like it lives in a different universe from the tool that lays out the PCB, and why can't either one run natively on the GPU in a browser and on the desktop from one Rust codebase?

Here is the unvarnished engineering story of how the codebase evolved from `v0.1.0` to `v0.10.0`, including the shortcuts that bit us and had to be ripped out.

## Phase 1: One Rust core, two targets.

The earliest decision paid off more than anything else we did: put **all physics, geometry, routing, DRC, and export logic in pure Rust crates** (`opencircuit-core`, `opencircuit-sim`, `opencircuit-render`), then compile the exact same engine to:

- **Native desktop (`opencircuit-desktop`)** via `wgpu` + `egui` on Metal, Vulkan, and DirectX 12.
- **Browser studio (`opencircuit-wasm`)** via WebAssembly + WebGPU/WebGL2.
- **CLI & MCP server (`opencircuit-engine`)** with zero GUI dependencies.
- **Connect-Go API gateway (`opencircuit-server`)** bridging gRPC, REST, OpenAPI 3.1, SSE live rooms, and embedded SQLite WAL storage.

That single-core constraint forced discipline early. When the nonlinear Newton-Raphson Modified Nodal Analysis (MNA) solver runs in the browser at `6.8 µs` per step for a 12-part circuit (and `66 µs` for a 102-part stress board), the desktop app, CLI, and MCP server get the exact same numbers down to the last bit.

## Phase 2: Substrates, DSO, and realistic noise.

Real prototyping rarely begins on a finished 4-layer FR4 board. We added four physical substrates—4-layer FR4 PCB, an 830-tie solderless breadboard with parabolic jumper wires, phenolic FR-2 perfboard, and translucent Kapton flex FPC—all sharing the same electrical netlist.

We then built a live Digital Storage Oscilloscope right into the studio: click any component to glide the camera to it, probe its voltage/current waveforms with Hann-windowed FFT harmonic analysis, and drop movable thermal, EMI, or ESD noise emitters anywhere on the board to see how nearby traces and operating points react.

## Phase 3: The hard lesson of real fabrication geometry.

This was the most important turning point on the road to `v0.10.0`.

Early versions looked convincing in 3D, but when we audited the exported Gerbers and Excellon drill files with factory eyes, the shortcuts were glaring:

- **Placeholder pads lied about geometry.** Early passives used round pads spaced on synthetic coordinates instead of real land patterns. We replaced them with `opencircuit-core::footprints` and `opencircuit-core::parts`: real pad coordinates, rectangular/roundrect shapes, corner radii, solder mask/paste openings, and drill diameters taken from the KiCad 7 footprint library and manufacturer datasheets across **96 of 100 catalog parts**. The 4 remaining unmeasured parts (`TPS63020DSJR`, `BH1750FVI-TR`, `2N2222A`, `USB4105-GF-A`) are explicitly blocked from fabrication export rather than silently guessing.
- **Naive routing shorted nets.** Our early shape-based router didn't respect obstacles cleanly. We replaced it with a deterministic, clearance-aware maze autorouter (`opencircuit-core::autorouter`) that respects board and per-net clearances, keepouts, cutouts, drilled holes, and locked manual nets—and reports every unrouted connection explicitly in `open_connections`.
- **Unclipped copper pours shorted everything they touched.** Solid pour rectangles used to overlap other nets' pads and holes. `opencircuit-core::copper` now clips every zone against clearances, cutouts, keepouts, and board edges, builds thermal spokes to same-net pads, removes isolated dead copper, and runs `audit_copper` net-by-net before export. If a board has shorts, missing drill rings, or open copper, the CAM export refuses to pretend it's safe and writes `*.DO_NOT_FABRICATE.txt`.
- **Plated and unplated drills were mixed.** `opencircuit-core::pads` unified pads and holes into a single list feeding Gerber, Excellon (`*.drl` for PTH, `*.npth.drl` for unplated holes), IPC-2581, KiCad, and 3D rendering—with distinct tool diameters for vias, leads, TO-220 pins, and mounting holes.

## Phase 4: Multi-board systems, 13 formats, and continuous benchmarking.

Real products aren't single rectangles. Pillars 8–10 brought declarative `analyses:` (PVT corners, 12-bin Monte Carlo Cpk histograms, AC Bode), ENIG `testpoints[]`, board-to-board `connectors[]` and shielded `harnesses[]`, and multi-board `opencircuit_system: v1` assemblies with coupled thermal cavity checks (`SYS-501..504`) and a deterministic 47-file `.release.zip`.

Every optimization was guided by a 32-benchmark release suite (`benchmarks/BENCHMARK_REPORT.md`) run in a loop between checkpoints. Eliminating 12 redundant canonical snapshot builds inside the multi-board Release ZIP exporter alone dropped 47-file archive generation to ~12.5 ms median; pre-allocating ring buffers and patching DOM/GPU telemetry in place eliminated browser frame GC spikes.

## Where `v0.10.0` lands.

Today you can [download native `v0.10.0` binaries](/studio-features) for macOS (Apple Silicon & Intel `.dmg`), Linux (`x86_64` & `arm64`), and Windows (`x86_64`), launch the zero-install [browser studio](/studio), or wire `opencircuit-engine mcp` into Claude Code or Cursor.

Next up on the road toward `v1.0.0`: executing mixed-signal `bridges[]` hysteresis directly inside the transient solver loop, closing the final 4 catalog parts, ngspice cross-verification, and ordering physical boards directly from unmodified exports.

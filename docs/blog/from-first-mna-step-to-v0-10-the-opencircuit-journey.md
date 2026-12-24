---
title: "From the first MNA step to v0.10.0."
seo_title: "Building OpenCircuit: From a Rust MNA Solver to v0.10.0 | OpenCircuit"
slug: "from-first-mna-step-to-v0-10-the-opencircuit-journey"
date: "2026-12-24"
category: "Journey"
reading_time: "8 min read"
summary: "How OpenCircuit grew from a single Rust matrix solver and bare WebGPU viewport into a cross-platform PCB studio with real KiCad 7 footprints, a clearance-aware maze router, multi-board systems, and 26 MCP tools."
keywords: "Rust EDA engine, WebGPU PCB studio, MNA circuit simulator Rust, building an open source PCB tool, wgpu egui CAD, OpenCircuit v0.10.0"
cover: "cover-journey-mna.webp"
cover_alt: "Air sensor circuit board rendered in OpenCircuit Thermal Vision mode on a near-black stage"
cover_caption: "Air sensor board rendered in Thermal Vision mode by the shared Rust wgpu renderer."
cover_credit: "Rendered by opencircuit-engine (ThermalVision)"
related: "why-circuit-boards-should-be-written-down,why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
---

<PostBrief kind="deep-dive" audience="Systems engineers, Rust developers, and hardware toolmakers" prerequisites="Rust & WebAssembly | Basic circuit simulation">
An honest architectural retrospective from `v0.1.0` to `v0.10.0`: why sharing one Rust core across WebGPU, native desktop, CLI, and MCP paid off—and which early fabrication shortcuts had to be torn out and rebuilt from scratch.
</PostBrief>

OpenCircuit did not start as a grand manifesto. It started with a frustration: why does every tool that simulates circuits look and behave like it lives in a different universe from the tool that lays out the PCB, and why can't either one run natively on the GPU in a browser and on the desktop from one Rust codebase?

## Phase 1: One Rust core, four targets.

The earliest decision paid off more than anything else we did: put **all physics, geometry, routing, DRC, and export logic in pure Rust crates** (`opencircuit-core`, `opencircuit-sim`, `opencircuit-render`), then compile the exact same engine everywhere.

<MethodSteps title="How one core compiles to every surface">
  <Step title="Native Desktop Studio (opencircuit-desktop)">
    Compiles directly to Metal, Vulkan, and DirectX 12 via `wgpu` + `egui` with zero browser overhead, distributed as macOS `.dmg`, Linux `.tar.gz`, and Windows `.zip`.
  </Step>
  <Step title="Zero-install Browser Studio (opencircuit-wasm)">
    Compiles the exact same MNA solver and HDR renderer to WebAssembly + WebGPU/WebGL2 so anyone can open a board in a tab.
  </Step>
  <Step title="Headless CLI & 26-tool MCP server (opencircuit-engine)">
    Runs deterministic simulations, copper audits, ECO diffs, 13-format exports, and Model Context Protocol JSON-RPC over stdio with zero GUI dependencies.
  </Step>
  <Step title="Connect-Go Gateway & SQLite WAL (opencircuit-server)">
    Pure-Go (`CGO_ENABLED=0`) HTTP/2 gateway exposing REST, gRPC, OpenAPI 3.1, SSE collaborative rooms, and embedded SQLite state tracking.
  </Step>
</MethodSteps>

<EvidenceNote basis="measured" source="benchmarks/BENCHMARK_REPORT.md (Loop-6, 32 benchmarks)" limitations="Measured in release Rust on Apple Silicon; browser WASM carries a small boundary overhead mitigated by pre-allocated ring buffers.">
Single-step nonlinear Newton-Raphson MNA simulation runs in **6.8 µs** for a 12-part board and **66 µs** for a 102-part stress board. Full 47-file multi-board System Release ZIP export completes in **12.56 ms** P50 after deduplicating 12 redundant canonical snapshot builds.
</EvidenceNote>

## Phase 2: Substrates, live DSO, and spatial noise.

Real prototyping rarely begins on a finished 4-layer FR4 board. We added four physical substrates—4-layer FR4 PCB, an 830-tie solderless breadboard with parabolic jumper wires, phenolic FR-2 perfboard, and translucent Kapton flex FPC—all sharing one electrical netlist.

We then built a live Digital Storage Oscilloscope right into the studio: click any component to glide the camera to it, probe its voltage and current waveforms with Hann-windowed FFT harmonic analysis, and drop movable thermal, EMI, or ESD noise emitters anywhere on the board to see how nearby traces and operating points react.

## Phase 3: The turning point of real fabrication geometry.

Early versions looked convincing in 3D, but auditing our Gerbers and Excellon drills exposed four brutal gaps that we rebuilt completely before `v0.10.0`:

- **Placeholder pads** were replaced by real KiCad 7 land patterns and 45 datasheet chip pin tables (**96 of 100 catalog parts measured**; the 4 remaining unmeasured parts explicitly block fabrication).
- **Naive shape-based routing** was replaced by a deterministic, clearance-aware maze autorouter (`opencircuit-core::autorouter`) that respects obstacles, keepouts, and locked nets, and lists every unreachable connection in `open_connections`.
- **Unclipped copper pours** were replaced by `opencircuit-core::copper` geometric clipping, thermal relief spokes, island pruning, and net-by-net `audit_copper`.
- **Mixed drill files** were unified in `opencircuit-core::pads`, separating plated (`*.drl`) from unplated (`*.npth.drl`) holes with exact per-tool diameters.

<Figure src="/site/blog-media/cover-fabrication-pads.webp" caption="Six-channel sense and drive board in X-Ray Copper view showing real KiCad 7 land patterns, vias, and clearance-checked routing." credit="opencircuit-engine (XrayCopper)" />

## Phase 4: Where `v0.10.0` lands.

<StatGroup>
  <Stat label="Rust workspace tests" value="144" unit="/144" context="Core, solver, renderer, CAM, ECO diff, and MCP." />
  <Stat label="MCP synthesis gate" value="20" unit="/20" context="97.8 ms average per brief across 26 tools." />
  <Stat label="Measured catalog" value="96" unit="/100" context="4 unmeasured parts explicitly block fab." />
</StatGroup>

<GithubLink url="https://github.com/castlemilk/opencircuit/releases/tag/v0.10.0" label="castlemilk/opencircuit — v0.10.0 release binaries & notes" />

<KeyTakeaways>
  <Takeaway>Sharing one Rust core across Desktop, WASM, CLI, and MCP guarantees identical simulation and DRC behavior everywhere.</Takeaway>
  <Takeaway>Pretty 3D boards mean nothing without real KiCad 7 land patterns, clipped pours, split PTH/NPTH drills, and readback copper audits.</Takeaway>
  <Takeaway>Continuous 32-benchmark checkpoints keep simulation, routing, and 47-file release ZIP packaging in the millisecond range.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Download OpenCircuit v0.10.0." subtitle="Native installers for macOS (Apple Silicon & Intel), Linux (x64 & arm64), and Windows." href="/studio-features" button="Get v0.10.0" />

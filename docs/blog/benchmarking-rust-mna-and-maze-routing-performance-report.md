---
title: "Benchmarking Rust MNA, maze routing, and WebGPU."
seo_title: "Rust MNA Simulator & PCB Autorouter Benchmarks | OpenCircuit"
slug: "benchmarking-rust-mna-and-maze-routing-performance-report"
date: "2026-12-24"
category: "Research"
reading_time: "6 min read"
summary: "Measured performance report for OpenCircuit v0.11.0: 6.8 µs/step MNA, 39.0 ms/brief MCP synthesis, 108-part zero-short soak routing, and 4 KB zero-GC WebGPU telemetry."
keywords: "Rust MNA simulation benchmark, PCB maze autorouter performance, WebGPU EDA frame pacing, 108 component soak test, MCP hardware benchmark, OpenCircuit performance"
cover: "cover-benchmark-research.webp"
cover_alt: "Dense matte-black 4-layer circuit board packed with microcontrollers, SMD passives, and tightly routed 45-degree bare copper and brass trace buses"
cover_caption: "Every release gate measures MNA step latency, maze routing on 108-part boards, and 20-brief MCP wall time."
cover_credit: "OpenCircuit Research Visual"
related: "mixed-signal-co-simulation-and-spice-accuracy-in-rust,hardware-ci-mna-drc-copper-audits-and-eco-diffs"
---

<PostBrief kind="deep-dive" audience="Systems programmers, EDA performance engineers, and browser WebGPU developers" prerequisites="OpenCircuit v0.11.0 CLI (opencircuit-engine bench)">
Interactive PCB CAD feels effortless only when simulation, routing, DRC, and 3D rendering stay inside tight latency budgets. Here are the exact measured benchmarks we enforce across native Rust, WebAssembly, and Cuttlefish CI in `v0.11.0`.
</PostBrief>

Slow feedback loops kill hardware iteration. If editing a resistor value stalls the UI for two seconds, or running an AI agent turn takes ten seconds to verify DRC, engineers stop running checks continuously and fall back to end-of-day batch runs.

OpenCircuit enforces speed as a **continuous CI release gate** across four layers: MNA physics, maze routing, MCP tool synthesis, and browser WebGPU frame memory.

<StatGroup>
  <Stat label="MNA (12 parts)" value="6.8" unit="µs/step" context="Newton-Raphson DC/transient" />
  <Stat label="MNA (102 parts)" value="66" unit="µs/step" context="Sub-millisecond real-time" />
  <Stat label="20-brief MCP" value="39.0" unit="ms/brief" context="779.9 ms total · 20/20 pass" />
  <Stat label="GPU telemetry" value="4 KB" unit="uniform" context="Zero vertex rebuild per frame" />
</StatGroup>

<EvidenceNote basis="measured" source="scripts/release-check.sh (v0.11.0) & crates/opencircuit-sim/tests/soak_fuzz.rs" limitations="Timings measured on Apple Silicon release builds; browser WASM runs roughly 1.8–2.4× slower than native Rust while holding 60 FPS.">
Every number below comes directly from reproducible commands in this repository (`opencircuit-engine bench`, `benchmarks/mcp_llm_bench.mjs`, and `cargo test --test soak_fuzz`).
</EvidenceNote>

## 1. Nonlinear MNA & Mixed-Signal Solver Scaling

Because `opencircuit-sim` compiles cleanly to both native Rust and `wasm32-unknown-unknown`, avoiding heap allocation inside the inner Newton-Raphson loop pays dividends everywhere:

- **Small analog/switching stages (12 components)**: `6.8 µs` per transient substep—fast enough to run real-time audio-rate transient waveforms inside a 16.6 ms 60 FPS browser frame budget.
- **Large multi-block boards (102 components)**: `66 µs` per substep, leaving ample headroom for live scope buffering, thermal coupling, and UI interaction.
- **250-step undo/redo & semantic hash fuzz (`soak_fuzz.rs`)**: mutates component values, positions, and nets across 250 steps and verifies bit-identical `sim_semantic_sha256` round-trip restoration with zero drift.

## 2. 108-Part Stress Board Routing & Copper Audit

A fast autorouter is worthless if it cuts corners on clearances. Our `soak_fuzz.rs` stress test builds a **108-component multi-net board**, runs the clearance-aware maze router (`opencircuit-core::autorouter`), solves MNA, and executes `audit_copper`:

- **Zero net-to-net copper shorts** (`audit.shorts == 0`).
- **Deterministic output**: re-running on identical YAML yields byte-identical trace coordinates and Gerber checksums.
- **Corrupt-input panic safety**: 11 adversarial/malformed YAML payloads (missing fields, cycles, NaN/Inf values, invalid pin syntax) return structured diagnostics without panicking.

## 3. 20-Brief MCP Hardware Synthesis Benchmark

Across all 20 end-to-end MCP synthesis briefs (`benchmarks/mcp_llm_bench.mjs`)—covering 4-layer ESP32 RF keepouts, controlled `50 Ω` differential pairs, FMEA faults, Hardware TDD assertions, assembly variants, mixed-signal domains/bridges, PVT/Cpk, harnesses, multi-board 47-file Release ZIPs, and 13-format interchange:

- **20 / 20 briefs passed** with **0 DRC errors**.
- **Total wall time**: `779.9 ms` (`39.0 ms` average per full multi-turn synthesis brief over stdio JSON-RPC).

## 4. Zero-GC Browser WebGPU Telemetry Loop

In Browser Studio (`web/app.js` + `crates/opencircuit-render`), frame drops usually come from JavaScript GC spikes or rebuilding GPU vertex buffers every tick:

- **4 KB Uniform Patching**: live node voltages, trace currents, LED bloom luminance, and 24×16 thermal grid values upload in a single 4 KB uniform buffer—zero geometry rebuild while simulating.
- **Pre-allocated `RingHistory` Buffers**: eliminates per-frame `Array.shift()` allocations in the oscilloscope.
- **In-place 2D SVG Telemetry Patching**: updates trace colors and current labels at 10 Hz without touching `innerHTML`.
- **Built-in Profiler HUD (`P`)**: press `P` inside Browser Studio anytime to inspect live FPS, WASM heap, JS heap, DOM node count, or export a Chrome Perfetto trace (`ui.perfetto.dev`).

<CodeTabs>
<CodeTab label="Reproduce Locally" lang="bash">
```bash
# 32-benchmark native Rust performance suite
cargo run --manifest-path crates/Cargo.toml --release -p opencircuit-engine -- bench --label local

# 20-brief MCP synthesis benchmark
node benchmarks/mcp_llm_bench.mjs

# 108-part soak, corrupt YAML & 250-step fuzz suite
cargo test --manifest-path crates/Cargo.toml -p opencircuit-sim --test soak_fuzz
```
</CodeTab>
</CodeTabs>

<KeyTakeaways>
  <Takeaway>Single-digit microsecond MNA substeps keep real-time simulation smooth in both native Desktop and browser WASM.</Takeaway>
  <Takeaway>39 ms average MCP brief latency makes multi-turn AI hardware verification practical without waiting minutes per iteration.</Takeaway>
  <Takeaway>Press `P` in Browser Studio to profile live FPS, WASM memory, and DOM stability on your own boards.</Takeaway>
</KeyTakeaways>

<GithubLink url="https://github.com/castlemilk/opencircuit/blob/main/crates/opencircuit-sim/tests/soak_fuzz.rs" label="crates/opencircuit-sim/tests/soak_fuzz.rs — 108-part stress & 250-step fuzz suite" />

<StudioCTA title="Open the live Engine Profiler (P)." subtitle="Launch Browser Studio and press P to inspect real-time FPS, WASM memory, and Perfetto traces." href="/studio" button="Launch Studio" />

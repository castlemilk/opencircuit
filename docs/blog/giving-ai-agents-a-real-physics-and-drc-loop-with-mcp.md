---
title: "Giving AI agents a real physics and DRC loop with MCP."
seo_title: "AI PCB Design with MCP: 26 Native Rust EDA Tools for Claude Code & Cursor | OpenCircuit"
slug: "giving-ai-agents-a-real-physics-and-drc-loop-with-mcp"
date: "2026-12-24"
category: "Agents"
reading_time: "7 min read"
summary: "Why ungrounded LLM hardware generation fails on real boards, and how OpenCircuit's 26-tool native Rust MCP server turns Claude Code and Cursor into closed-loop hardware engineers verified in 97.8 ms per brief."
keywords: "MCP server PCB design, AI hardware design Claude Code, LLM circuit synthesis DRC, Model Context Protocol EDA, autonomous PCB verification, OpenCircuit MCP"
related: "inside-the-opencircuit-spec-three-schemas-one-board,portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
---

Ask a frontier LLM to write a schematic or PCB netlist from scratch without tools, and it will happily produce something that looks plausible—until you notice the op-amp has no power pins, the ESP32 antenna sits over a solid ground pour, two traces short across a pad, and the LED resistor dissipates three times its rated wattage.

Software coding agents only became genuinely useful once they could **run the compiler, execute tests, read real stack traces, and inspect git diffs**. Hardware agents need the exact same closed loop.

## 26 native Rust tools over Model Context Protocol.

`opencircuit-engine mcp` speaks **MCP 2025-03-26** directly over stdio (and Streamable HTTP at `POST /mcp` via `opencircuit-server`), exposing **26 native Rust EDA tools** with zero Python wrappers and millisecond latency.

Registering it in Claude Code takes one command after installing `v0.10.0`:

```sh
claude mcp add opencircuit -- opencircuit-engine mcp
```

Once connected, an agent works through a real hardware engineering loop instead of guessing:

1. **Discover real parts:** query the 100-part catalog (`search_catalog_parts`, `get_part_datasheet`) to get confirmed KiCad 7 pad numbers, pin aliases (`GPIO18` / `IO18`), voltage/current ratings, and footprints—or ingest raw datasheet text into `ocspec: v2`.
2. **Author & compile:** write concise `opencircuit: v1` YAML with explicit `assertions:`, `constraints:`, `domains:`, `variants:`, and `zones[]`, then call `build_and_verify_circuit`.
3. **Simulate real physics:** run nonlinear DC/transient MNA simulation, AC Bode sweeps, PVT corners, Monte Carlo Cpk yield histograms, and EMC/FMEA fault injection (`run_fmea_sweep`).
4. **Route & audit real copper:** run the clearance-aware maze router, auto-fix keepout intrusions (`autofix_circuit`), and run net-by-net copper and drill checks (`preflight_cam_export_strict`, `audit_copper`).
5. **Diff & export:** compare revisions structurally with tool #26 (`diff_circuits`) using dual RFC-8785 SHA-256 hashes, and export any of 13 formats (`export_fabrication`) or a 47-file multi-board `.release.zip`.

## Guided error recovery instead of dead ends.

One subtle detail makes an enormous difference for agent reliability: **diagnostic quality**. When an agent references a misspelled pin on an ESP32 module or leaves a regulator's `EN` pin floating, OpenCircuit doesn't return `parse error`. It returns the exact valid pin list from the datasheet table, names every unrouted net in `open_connections`, and reports the exact clearance rule and offending parts—so the agent fixes the fault on the very next turn.

## Benchmarked across 20 end-to-end hardware briefs.

We don't guess whether the MCP server works; we gate every release on a **20-brief hardware synthesis benchmark** (`benchmarks/mcp_llm_bench.mjs`) exercising all 26 tools over live stdio JSON-RPC:

- Voltage dividers, 4-layer ESP32 RF keepout boards, hierarchical modules, and breadboard switch labs.
- Controlled-impedance differential pairs (`Z0 = 50.3 Ω`), FMEA open-circuit sweeps, and adversarial recovery from bad pins and missing parts.
- Hardware TDD assertions, assembly SKU variants, typed domains & bridges, non-rectangular outlines/cutouts/zones, canonical dual-hash invariance, `ocspec: v2` multi-unit padstacks, PVT/Cpk/DFT, multi-board 47-file system release packs, and 9-turn KiCad/SPICE/PDF/iBOM/ECO interchange.

On `v0.10.0`, all **20/20 briefs pass in 1.96 seconds total (`97.8 ms` average per brief)**.

Set up Claude Code, Cursor, or custom HTTP agents in minutes on the [Agent Tools & MCP page](/mcp).

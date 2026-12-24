---
title: "Giving AI agents a real physics and DRC loop with MCP."
seo_title: "AI PCB Design with MCP: 26 Native Rust EDA Tools for Claude Code & Cursor | OpenCircuit"
slug: "giving-ai-agents-a-real-physics-and-drc-loop-with-mcp"
date: "2026-12-24"
category: "Agents"
reading_time: "7 min read"
summary: "Why ungrounded LLM hardware generation fails on real boards, and how OpenCircuit's 26-tool native Rust MCP server turns Claude Code and Cursor into closed-loop hardware engineers verified in 97.8 ms per brief."
keywords: "MCP server PCB design, AI hardware design Claude Code, LLM circuit synthesis DRC, Model Context Protocol EDA, autonomous PCB verification, OpenCircuit MCP"
cover: "cover-mcp-agents.webp"
cover_alt: "Macro photograph of a matte-black 4-layer PCB with RF module and four metallic spring-loaded pogo test probes contacting gold ENIG testpoints"
cover_caption: "Closed-loop hardware probing: agents compile, simulate, route, and audit real boards over 26 native Rust MCP tools."
cover_credit: "OpenCircuit editorial plate"
related: "inside-the-opencircuit-spec-three-schemas-one-board,portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
---

<PostBrief kind="guide" audience="AI agent builders, hardware engineers using Claude Code / Cursor, and MCP developers" prerequisites="Model Context Protocol (MCP) | OpenCircuit CLI">
Raw LLM netlist generation hallucinates shorts, floating power pins, and impossible wattage. Giving an agent 26 native Rust EDA tools over MCP closes the loop with real nonlinear MNA physics, clearance-aware routing, copper audits, and structural ECO diffs.
</PostBrief>

Ask a frontier LLM to write a schematic or PCB netlist from scratch without tools, and it will happily produce something that looks plausible—until you notice the op-amp has no power pins, the ESP32 antenna sits over a solid ground pour, two traces short across a pad, and the LED resistor dissipates three times its rated wattage.

Software coding agents only became genuinely useful once they could **run the compiler, execute tests, read real stack traces, and inspect git diffs**. Hardware agents need the exact same closed loop.

## 26 native Rust tools over Model Context Protocol.

`opencircuit-engine mcp` speaks **MCP 2025-03-26** directly over stdio (and Streamable HTTP at `POST /mcp` via `opencircuit-server`), exposing **26 native Rust EDA tools** with zero Python wrappers and millisecond latency.

<CodeTabs>
<CodeTab label="Claude Code" lang="sh">
# 1. Install v0.10.0 binaries (macOS / Linux)
curl -fsSL https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.sh | sh

# 2. Register OpenCircuit MCP server
claude mcp add opencircuit -- opencircuit-engine mcp
</CodeTab>
<CodeTab label="Cursor (.cursor/mcp.json)" lang="json">
{
  "mcpServers": {
    "opencircuit": {
      "command": "opencircuit-engine",
      "args": ["mcp"]
    }
  }
}
</CodeTab>
<CodeTab label="HTTP Streamable MCP" lang="sh">
# Bridge live edits straight into the open 3D WebGPU Studio via SSE
opencircuit-engine serve &
opencircuit-server --addr 127.0.0.1:8080 --engine http://127.0.0.1:50051
# Point agent client at http://127.0.0.1:8080/mcp
</CodeTab>
</CodeTabs>

## The closed-loop hardware synthesis workflow.

<MethodSteps title="5-stage agent loop inside OpenCircuit MCP">
  <Step title="Discover real datasheet parts">
    Query `search_catalog_parts` and `get_part_datasheet` to fetch real KiCad 7 pad numbers, pin aliases (`GPIO18` / `IO18`), ratings, and footprints—or ingest raw datasheet text into `ocspec: v2`.
  </Step>
  <Step title="Author & compile with Hardware TDD">
    Write concise `opencircuit: v1` YAML with explicit `assertions:`, `constraints:`, `domains:`, `variants:`, and `zones[]`, then invoke `build_and_verify_circuit`.
  </Step>
  <Step title="Simulate nonlinear physics & faults">
    Execute DC/transient MNA simulation, AC Bode sweeps, PVT corners, 12-bin Monte Carlo Cpk yield histograms, and FMEA fault sweeps (`run_fmea_sweep`).
  </Step>
  <Step title="Route & audit real copper">
    Run the clearance-aware maze router, clear keepout intrusions with `autofix_circuit`, and verify net-by-net copper and drill geometry via `preflight_cam_export_strict`.
  </Step>
  <Step title="Structural ECO diff & 13-format export">
    Inspect exact electrical vs layout impact using tool #26 (`diff_circuits`), then export PDF print packs, iBOM HTML, KiCad 8/9, SPICE, STEP, or a 47-file `.release.zip`.
  </Step>
</MethodSteps>

## Guided error recovery instead of dead ends.

<Callout type="tip" title="Why diagnostic quality matters for agents">
When an agent misspells a pin on an ESP32 module or leaves a regulator's `EN` pin floating, OpenCircuit never responds with an opaque `parse error`. It returns the chip's exact datasheet pin list, names every unrouted net in `open_connections`, and cites the exact clearance rule—so the agent fixes the fault on the very next turn.
</Callout>

## Benchmarked across 20 end-to-end hardware briefs.

<StatGroup>
  <Stat label="MCP tools" value="26" context="Zero-wrapper native Rust JSON-RPC 2.0." />
  <Stat label="Synthesis briefs" value="20" unit="/20" context="100% pass gated on every release." />
  <Stat label="Average latency" value="97.8" unit="ms" context="1.96 s wall time for all 20 briefs combined." />
</StatGroup>

<EvidenceNote basis="measured" source="benchmarks/mcp_llm_bench.mjs (v0.10.0 release gate)">
The 20-brief suite exercises live stdio MCP calls covering 4-layer ESP32 RF keepout boards, controlled-impedance `50.3 Ω` differential pairs, FMEA sweeps, adversarial bad-pin recovery, Hardware TDD assertions, assembly variants, typed domains & bridges, canonical dual-hash invariance, `ocspec: v2` padstacks, 47-file multi-board system release packs, and 9-turn KiCad/SPICE/PDF/iBOM/ECO interchange.
</EvidenceNote>

<KeyTakeaways>
  <Takeaway>Closed-loop hardware agents require a fast compiler, real physics solver, clearance-aware router, and copper auditor—not just a YAML writer.</Takeaway>
  <Takeaway>Structured diagnostics (valid pin lists, named open connections, dual-hash ECO diffs) turn multi-turn trial-and-error into 1–2 turn fixes.</Takeaway>
  <Takeaway>You can stream agent edits directly into the live 3D WebGPU Studio over Connect-Go SSE.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Connect Claude Code or Cursor in 60 seconds." subtitle="Full MCP tool catalog, live payloads, and copy-paste setup snippets." href="/mcp" button="Open MCP guide" />

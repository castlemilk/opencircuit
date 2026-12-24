---
title: "OpenCircuit MCP cookbook: 26 tools and real prompts."
seo_title: "OpenCircuit MCP Cookbook: 26 EDA Tools & Prompts"
slug: "opencircuit-mcp-cookbook-26-tools-and-real-prompts"
date: "2026-12-24"
category: "Agents"
reading_time: "7 min read"
summary: "Copy-paste Model Context Protocol recipes for Claude Code and Cursor: chaining all 26 OpenCircuit Rust EDA tools for board synthesis, EMI audits, ECO diffs, and CAM export."
keywords: "OpenCircuit MCP cookbook, 26 MCP hardware tools, Model Context Protocol PCB prompts, build_and_verify_circuit, diff_circuits MCP, export_fabrication MCP, Claude Code EDA"
cover: "cover-mcp-cookbook.webp"
cover_alt: "Minimalist dark studio macro of a matte-black modular PCB with gleaming copper bus lines feeding geometric brass and verdigris sensor breakouts"
cover_caption: "Real prompt recipes and tool-chaining sequences for all 26 native Rust MCP tools."
cover_credit: "OpenCircuit Studio Visual"
related: "ai-assisted-pcb-workflow-with-claude-code-and-cursor,giving-ai-agents-a-real-physics-and-drc-loop-with-mcp"
---

<PostBrief kind="guide" audience="Developers building AI hardware workflows with Claude Code, Cursor, or custom MCP clients" prerequisites="OpenCircuit v0.11.0 (opencircuit-engine mcp)">
Stop writing vague prompts and hoping for valid schematics. Use these proven prompt patterns and exact JSON-RPC tool chains across OpenCircuit's 26 native Rust MCP tools (`MCP 2025-03-26`).
</PostBrief>

Every OpenCircuit MCP session follows one golden rule: **discover the spec and measured catalog first, author declarative YAML with `assertions:`, then loop on real MNA + DRC + `audit_copper` diagnostics until zero errors remain.**

## Recipe 1: Synthesize & Verify a New Board from Scratch

**Tool chain:** `get_opencircuit_spec` → `search_catalog` → `build_and_verify_circuit` → `generate_design_review`

> **Prompt for Claude Code / Cursor:**
> "Use `search_catalog` to find an ESP32-C3 module, BME280 sensor, AMS1117-3.3 LDO, and USB-C power connector. Author a 4-layer `.oc.yaml` board with an RF antenna keepout and `assertions:` requiring `3V3` between `3.20 V` and `3.40 V`, max temperature under `65 °C`, and `drc_zero_errors`. Run `build_and_verify_circuit` and fix any DRC/ERC faults until all checks pass, then return `generate_design_review`."

<CodeTabs>
<CodeTab label="JSON-RPC: build_and_verify_circuit" lang="json">
```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "build_and_verify_circuit",
    "arguments": {
      "yaml": "opencircuit: v1\nid: temp_node\nname: ESP32-C3 Sensor Node\n...",
      "auto_fix_drc": true,
      "run_simulation": true
    }
  }
}
```
</CodeTab>
<CodeTab label="Local stdio Test" lang="bash">
```bash
printf '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n' | opencircuit-engine mcp
```
</CodeTab>
</CodeTabs>

## Recipe 2: EMI, Thermal FEM & Worst-Case Corner Audit

**Tool chain:** `inject_spatial_noise` → `analyze_si_and_thermal_fem` → `run_declared_analyses` → `run_monte_carlo`

> **Prompt:**
> "Place an `emi_ripple` probe at `(4, 0)` with `radius_mm: 12` over the switching inductor using `inject_spatial_noise`. Run `analyze_si_and_thermal_fem` and `run_declared_analyses` across `-20 °C / 25 °C / 70 °C`, report the hottest component and worst `S11` return loss, and recommend decoupling or layout spacing improvements."

## Recipe 3: Structural ECO PR Review Before Merging

**Tool chain:** `diff_circuits` → `export_fabrication`

> **Prompt:**
> "Run `diff_circuits` comparing our `baseline` board against the updated `.oc.yaml`. Confirm whether `sim_semantic_sha256` changed (`LAYOUT_OR_METADATA_ONLY` vs `ELECTRICAL_CHANGE`), summarize the BOM cost delta and DRC delta in Markdown, and export a 3-page `printpack_pdf` and offline `ibom_html` via `export_fabrication`."

## Recipe 4: Multi-Board System & Harness Release Check

**Tool chain:** `inspect_harness_wirelist` → `verify_system_assembly`

> **Prompt:**
> "Verify our stacked carrier + sensor `opencircuit_system: v1` manifest with `verify_system_assembly`. Check `SYS-501..504`, report worst ASTM B258 harness IR drop in millivolts and max conductor ampacity %, and generate the 47-file SHA256SUMS Release ZIP if all 5 gates pass."

## Recipe 5: Fault Isolation & FMEA Bring-Up Simulation

**Tool chain:** `inject_component_fault` → `probe_circuit`

> **Prompt:**
> "Our lab bench prototype reads `0.0 V` on `VOUT` while `VIN` is `5.0 V`. Use `inject_component_fault` to test `open` and `short` failure modes on `R1`, `Q1`, and `D1`, and tell me which single solder defect reproduces our multimeter readings."

<Callout type="spec" title="Always pair Streamable HTTP MCP with Stage Mode">
When running `opencircuit-server` (`http://127.0.0.1:8080/mcp`) connected to Browser Studio, enable **Stage agent edits** so every mutating tool call pauses for your visual review and one-click Accept/Reject.
</Callout>

## Quick Reference: All 26 Tool Categories

- **Discovery & Spec**: `get_opencircuit_spec`, `search_catalog`, `ingest_datasheet`
- **Build, Edit & Route**: `build_and_verify_circuit`, `compile_yaml`, `add_component`, `update_component`, `remove_component`, `connect_pins`, `optimize_layout_and_drc`, `auto_fix_drc`
- **Simulation, SI & Faults**: `probe_circuit`, `run_ac_sweep`, `run_monte_carlo`, `run_declared_analyses`, `analyze_si_and_thermal_fem`, `inject_spatial_noise`, `inject_component_fault`
- **Review, Diff & Systems**: `diff_circuits`, `generate_design_review`, `inspect_harness_wirelist`, `verify_system_assembly`
- **Interchange & Export**: `export_fabrication` (13 formats), `import_cad`, `list_presets`, `load_preset`

<KeyTakeaways>
  <Takeaway>Start every agent prompt with `search_catalog` + `assertions:` + `build_and_verify_circuit` so the LLM never guesses pin names or skips DRC.</Takeaway>
  <Takeaway>Use `diff_circuits` in PR reviews to verify whether an agent edit touched electrical physics (`sim_semantic_sha256`) or only copper layout.</Takeaway>
  <Takeaway>Test every tool interactively in the live JSON-RPC runner on the `/mcp` page.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Try the interactive MCP runner." subtitle="Copy Claude Code / Cursor configs and test live JSON-RPC calls on the Agent Tools page." href="/mcp" button="Open Agent Tools" />

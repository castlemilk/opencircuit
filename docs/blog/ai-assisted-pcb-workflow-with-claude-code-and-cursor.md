---
title: "AI-assisted PCB design with Claude Code and Cursor."
seo_title: "AI PCB Workflow with Claude Code, Cursor & MCP | OpenCircuit"
slug: "ai-assisted-pcb-workflow-with-claude-code-and-cursor"
date: "2026-12-24"
category: "Agents"
reading_time: "6 min read"
summary: "Practical human-in-the-loop workflow: connect Claude Code or Cursor to OpenCircuit's 26 MCP tools, write Hardware TDD assertions, and review staged agent diffs side-by-side."
keywords: "Claude Code PCB design MCP, Cursor hardware MCP server, AI assisted schematic layout, Hardware TDD assertions, staged agent review diff, OpenCircuit MCP tutorial"
cover: "cover-ai-agent-review.webp"
cover_alt: "Matte-black 4-layer PCB divided diagonally along a 45-degree chamfer between warm bare copper and crisp highlighted proposed traces"
cover_caption: "Human-in-the-loop hardware engineering: agents propose verified edits, and engineers accept or reject staged diffs with full ECO visibility."
cover_credit: "OpenCircuit Studio Visual"
related: "giving-ai-agents-a-real-physics-and-drc-loop-with-mcp,hardware-ci-mna-drc-copper-audits-and-eco-diffs"
---

<PostBrief kind="guide" audience="Engineers pairing Claude Code, Cursor, or custom LLM agents with real hardware review" prerequisites="OpenCircuit v0.11.0 CLI | Claude Code or Cursor">
Letting an AI agent edit a circuit blindly is reckless; making an agent verify every change against real MNA physics, DRC, copper audits, and a staged human review bar is a superpower. Here is the exact day-to-day workflow.
</PostBrief>

Most "AI hardware" demos stop at generating a pretty picture or an unverified netlist. OpenCircuit takes the opposite approach: **agents never bypass physics, and engineers stay in charge of copper.**

<StatGroup>
  <Stat label="MCP tools" value="26" unit="native Rust" context="MCP 2025-03-26 stdio + HTTP" />
  <Stat label="Synthesis gate" value="20 / 20" unit="briefs" context="39 ms avg per brief" />
  <Stat label="Review mode" value="Staged" unit="Accept/Reject" context="Side-by-side SVG + ECO diff" />
  <Stat label="Proof" value="RFC-8785" unit="dual SHA" context="Separates layout vs circuit edits" />
</StatGroup>

## Step 1: Register `opencircuit-engine mcp` once.

Install `v0.11.0` and point Claude Code or Cursor at the single static Rust binary—no Python runtime, no Docker container, and no cloud API keys required:

<CodeTabs>
<CodeTab label="Claude Code" lang="bash">
```bash
claude mcp add opencircuit -- opencircuit-engine mcp
```
</CodeTab>
<CodeTab label="Cursor (.cursor/mcp.json)" lang="json">
```json
{
  "mcpServers": {
    "opencircuit": {
      "command": "opencircuit-engine",
      "args": ["mcp"]
    }
  }
}
```
</CodeTab>
<CodeTab label="Live Studio Sync (Connect-Go)" lang="bash">
```bash
# Optional: stream live agent edits into Browser Studio with Stage Mode enabled
opencircuit-server -addr :8080
```
</CodeTab>
</CodeTabs>

## Step 2: Drive the agent with Hardware TDD `assertions:`.

Instead of asking an agent to *"make a 3.3V regulator board"* and hoping for the best, give it explicit pass/fail physics contracts right in `.oc.yaml`:

```yaml
assertions:
  - { kind: net_voltage_range, net: 3V3, min: 3.20, max: 3.40 }
  - { kind: max_temperature_c, max: 65.0 }
  - { kind: drc_zero_errors }
```

When the agent calls `build_and_verify_circuit`, OpenCircuit compiles the YAML, resolves real KiCad 7 pads, runs the clearance-aware maze router, solves nonlinear MNA, checks `audit_copper`, and returns structured errors (`DRC-301`, `ERC-402`, exact failing net voltages) so the agent self-corrects in milliseconds.

## Step 3: Turn on **Stage Mode** in Browser Studio.

<MethodSteps title="Human-in-the-loop review with Agent Review">
  <Step title="Enable Stage Mode in the Agent panel">
    In Browser Studio, connect to Live Sync and toggle **Stage agent edits** (`#btn-mcp-stage-mode`). Incoming MCP proposals are queued instead of immediately overwriting your board.
  </Step>
  <Step title="Inspect the floating Agent Review bar">
    When Claude Code or Cursor finishes a verified edit, Studio displays the review banner with the proposal summary and **Compare ECO** button.
  </Step>
  <Step title="Review the side-by-side SVG diff & dual hashes">
    Click **Compare ECO** to inspect Before vs Now layouts side by side, check `sim_semantic_sha256` (did electrical behavior change, or only routing?), and see exact BOM cost and DRC deltas.
  </Step>
  <Step title="Accept or Reject in one click">
    Click **Accept** to commit the proposal onto your live board (with full `⌘Z` undo history) or **Reject** to discard it cleanly without losing a single trace.
  </Step>
</MethodSteps>

<Compare beforeTitle="Unchecked LLM netlist generation" afterTitle="OpenCircuit MCP + Staged Review">
<Before>
- Hallucinated pin numbers and made-up footprints that fail at the fab.
- No live MNA simulation or clearance-aware routing feedback loop.
- Silent overwrites with no structural diff of what changed electrically.
</Before>
<After>
- 100/100 measured catalog parts with alias normalization (`U1.IO18`, `U1.VBUS`).
- Sub-50 ms Rust MNA + DRC + `audit_copper` verification on every turn.
- Staged Accept/Reject review with side-by-side SVG diff and PR-ready ECO Markdown.
</After>
</Compare>

## Try validating a circuit spec live right here.

<LiveBoardCheck from="lamp" title="Live OpenCircuit schema & rule verifier" />

<KeyTakeaways>
  <Takeaway>One static binary (`opencircuit-engine mcp`) gives Claude Code and Cursor 26 deterministic Rust EDA tools.</Takeaway>
  <Takeaway>Define `assertions:` up front so agents iterate against real MNA voltage, temperature, and DRC gates instead of guessing.</Takeaway>
  <Takeaway>Keep **Stage Mode** on in Browser Studio to review every agent edit with side-by-side visual diffs and dual RFC-8785 hashes before accepting.</Takeaway>
</KeyTakeaways>

<GithubLink url="https://github.com/castlemilk/opencircuit/blob/main/benchmarks/mcp_llm_bench.mjs" label="benchmarks/mcp_llm_bench.mjs — 20-brief MCP synthesis benchmark" />

<StudioCTA title="Set up OpenCircuit MCP in 60 seconds." subtitle="Copy ready-made configs for Claude Code, Cursor, and Streamable HTTP agents." href="/mcp" button="Open MCP setup" />

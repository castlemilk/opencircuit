---
title: "Why circuit boards should be written down."
seo_title: "Why Circuit Boards Should Be Written Down — Circuits as Code | OpenCircuit"
slug: "why-circuit-boards-should-be-written-down"
date: "2026-12-24"
category: "Story"
reading_time: "6 min read"
summary: "Hardware teams still pass around opaque binary project folders, screenshot diffs in Slack, and re-check rules by hand. Putting a board into one plain text file changes how humans, Git, CI, and AI agents work on hardware."
keywords: "circuits as code, text-based PCB design, YAML schematic format, open source EDA, git diff PCB, hardware CI, OpenCircuit"
cover: "cover-why-written-down.webp"
cover_alt: "Six-channel sense and drive circuit board rendered in OpenCircuit Studio PBR mode on an obsidian stage"
cover_caption: "Six-channel sense and drive board compiled directly from examples/boards/six-channel-sense-drive.oc.yaml."
cover_credit: "Rendered by opencircuit-engine (StudioPbr)"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,inside-the-opencircuit-spec-three-schemas-one-board"
---

<PostBrief kind="essay" audience="Hardware engineers, firmware teams, and EDA builders" prerequisites="Git workflows | Basic PCB layout | YAML">
Most EDA tools treat the visual canvas as the source of truth and files as an opaque serialization artifact. Writing a board down in one readable text file unlocks real Git diffs, deterministic CI checks, synchronized physics simulation, and safe AI agent loops—without giving up direct 3D and 2D manipulation.
</PostBrief>

Software engineers stopped shipping code without version control, pull requests, and automated tests decades ago. Hardware engineers still spend Friday afternoons emailing zipped project folders, taking screenshots of layout tweaks for review, and hoping nobody nudged a decoupling capacitor off its pad.

It isn't because hardware engineers dislike discipline. It's because most EDA tools treat the visual canvas as the source of truth and files as an internal serialization detail.

<PullQuote cite="OpenCircuit architectural premise">
A circuit board should be written down first, in one readable file, and every view of that board—2D schematic, 3D hardware, oscilloscope waveforms, design rule checks, and factory Gerbers—should compile from that same file.
</PullQuote>

## What breaks when the file is an afterthought.

When a board lives inside tool-specific binary blobs or 40,000-line generated S-expressions full of transient UUIDs and editor window state, four everyday tasks become needlessly painful:

<Compare beforeTitle="Canvas-first binary EDA" afterTitle="OpenCircuit text-first workflow">
<Before>
- Changing `10k` to `4.7k` touches hundreds of lines across schematic, symbol cache, and netlist files.
- Simulation in LTspice drifts silently away from the routed PCB.
- CI cannot assert voltage rails, copper clearances, or drill rings on every commit.
- LLMs can only guess netlists without physics or DRC feedback.
</Before>
<After>
- One concise `.oc.yaml` diff shows the exact component, value, package, and assertion change.
- Nonlinear MNA simulation, 2D schematic, 3D board, and CAM exports compile from one file.
- `opencircuit-engine` runs MNA + copper audit + 13 exports deterministically in milliseconds.
- 26 native Rust MCP tools give agents a real compiler and physics loop.
</After>
</Compare>

## One file, both hands.

Writing a board down does not mean giving up direct manipulation. Nobody wants to type four-layer trace coordinates by hand when dragging a part or dropping a via in a 3D viewport is faster.

In OpenCircuit, the text file and the visual studio are two faces of the same representation. Drag a component in the browser studio or native desktop app, and the `.oc.yaml` file updates cleanly. Edit a resistor value, add a milling cutout, or tighten a net clearance in your editor, and the 3D board, 2D schematic, and live MNA solver update immediately.

<CodeTabs>
<CodeTab label="YAML (.oc.yaml)" lang="yaml">
opencircuit: v1
id: status_led_driver
name: Status LED Driver
board:
  width_mm: 48
  height_mm: 32
  layers: 2
  style: pcb
components:
  - id: V1
    type: voltage_source
    value: "5V"
    position: [-14, 0]
  - id: R1
    type: resistor
    value: "330"
    package: "0603"
    position: [0, 0]
  - id: D1
    type: led
    value: "red"
    package: "0603"
    position: [12, 0]
nets:
  VCC: [V1.pos, R1.1]
  LED_A: [R1.2, D1.anode]
  GND: [V1.neg, D1.cathode]
assertions:
  - name: led_forward_current
    kind: component_current_ma
    target: D1
    min: 7.0
    max: 12.0
</CodeTab>
<CodeTab label="CLI verify" lang="sh">
# Simulate MNA operating point, evaluate assertions, and generate sign-off dossier
opencircuit-engine simulate status_led_driver.oc.yaml --mode transient
opencircuit-engine review   status_led_driver.oc.yaml
opencircuit-engine diff     base.oc.yaml status_led_driver.oc.yaml --markdown
</CodeTab>
<CodeTab label="TypeScript SDK" lang="ts">
import { CircuitBuilder } from "@opencircuit/sdk";

const board = new CircuitBuilder("status_led_driver", "Status LED Driver")
  .setBoard(48, 32, 2)
  .addComponent({ id: "V1", type: "voltage_source", value: "5V", position: [-14, 0] })
  .addComponent({ id: "R1", type: "resistor", value: "330", package: "0603", position: [0, 0] })
  .addComponent({ id: "D1", type: "led", value: "red", package: "0603", position: [12, 0] })
  .addNet("VCC", ["V1.pos", "R1.1"])
  .addNet("LED_A", ["R1.2", "D1.anode"])
  .addNet("GND", ["V1.neg", "D1.cathode"])
  .addAssertion({ name: "led_forward_current", kind: "component_current_ma", target: "D1", min: 7.0, max: 12.0 });
</CodeTab>
</CodeTabs>

## Real diffs instead of screenshots.

When the board is structured text backed by a canonical intermediate representation, you stop guessing what changed between two commits. OpenCircuit's ECO diff engine computes two RFC-8785 SHA-256 hashes for every board:

- **`source_sha256`** changes whenever anything in the persisted design changes—layout, silkscreen, notes, or electrical connectivity.
- **`sim_semantic_sha256`** ignores cosmetic renames, comments, and key ordering, changing only when electrical behavior changes.

<StatGroup>
  <Stat label="Solver step (12 parts)" value="6.8" unit="µs" context="Median nonlinear MNA step in release Rust." />
  <Stat label="Full DRC (52 parts)" value="196" unit="µs" context="Clearances, keepouts, drills, and copper rules." />
  <Stat label="Export formats" value="13" context="Gerber, KiCad 8/9, SPICE, PDF, iBOM, STEP, IPC-2581." />
</StatGroup>

## Honesty about where we are.

<Callout type="warning" title="Pre-1.0 fabrication check">
OpenCircuit `v0.10.0` ships real KiCad 7 land patterns, a clearance-aware maze autorouter, and net-by-net copper and drill audits—but `v1.0.0` GA waits until boards ordered from unmodified exports clear every public gate. Always inspect exported Gerbers in a second viewer before ordering copper.
</Callout>

<KeyTakeaways>
  <Takeaway>Keeping schematics, layout, simulation, and contracts in one `.oc.yaml` file eliminates drift between design and verification.</Takeaway>
  <Takeaway>Dual RFC-8785 hashes (`source_sha256` and `sim_semantic_sha256`) classify every PR into `IDENTICAL`, `LAYOUT_OR_METADATA_ONLY`, or `ELECTRICAL_CHANGE`.</Takeaway>
  <Takeaway>Text-first never means GUI-last: the Browser Studio and Native Desktop App manipulate the exact same file live.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Write a board and watch it light up." subtitle="Open the browser studio or edit live YAML on the spec page—nothing to install." href="/studio" button="Open the studio" />

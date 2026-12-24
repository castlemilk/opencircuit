---
title: "Why circuit boards should be written down."
seo_title: "Why Circuit Boards Should Be Written Down — Circuits as Code | OpenCircuit"
slug: "why-circuit-boards-should-be-written-down"
date: "2026-12-24"
category: "Story"
reading_time: "6 min read"
summary: "Hardware teams still pass around opaque binary project folders, screenshot diffs in Slack, and re-check rules by hand. Putting a board into one plain text file changes how humans, Git, CI, and AI agents work on hardware."
keywords: "circuits as code, text-based PCB design, YAML schematic format, open source EDA, git diff PCB, hardware CI, OpenCircuit"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,inside-the-opencircuit-spec-three-schemas-one-board"
---

Software engineers stopped shipping code without version control, pull requests, and automated tests decades ago. Hardware engineers still spend Friday afternoons emailing zipped project folders, taking screenshots of layout tweaks for review, and hoping nobody nudged a decoupling capacitor off its pad.

It isn't because hardware engineers dislike discipline. It's because most EDA tools treat the visual canvas as the source of truth and files as an internal serialization detail.

OpenCircuit starts from the opposite premise: **a circuit board should be written down first, in one readable file, and every view of that board—2D schematic, 3D hardware, oscilloscope waveforms, design rule checks, and factory Gerbers—should compile from that same file.**

## What breaks when the file is an afterthought.

When a board lives inside tool-specific binary blobs or 40,000-line generated S-expressions full of transient UUIDs and editor window state, four everyday tasks become needlessly painful:

1. **Code review stops being review.** Changing a pull-up resistor from `10k` to `4.7k` can touch hundreds of lines across schematic, symbol cache, and netlist files. Reviewers fall back to staring at exported PDFs instead of reading the diff.
2. **Simulation drifts away from layout.** Teams draw one circuit in LTspice or ngspice to verify behavior, then redraw it in a PCB tool to route copper. When a value changes during bring-up, the two copies silently diverge.
3. **CI cannot fail a broken board.** Most hardware repos cannot run a deterministic command on every commit that checks electrical rules, copper clearances, drill rings, BOM fit, and voltage assertions in under a second.
4. **AI coding agents cannot help safely.** If an LLM cannot read a concise specification, run a real physics solver, inspect real clearance faults, and see a structured diff, it can only hallucinate plausible-looking netlists.

## One file, both hands.

Writing a board down does not mean giving up direct manipulation. Nobody wants to type four-layer trace coordinates by hand when dragging a part or dropping a via in a 3D viewport is faster.

In OpenCircuit, the text file and the visual studio are two faces of the same representation. Drag a component in the browser studio or native desktop app, and the `.oc.yaml` file updates cleanly. Edit a resistor value, add a milling cutout, or tighten a net clearance in your editor, and the 3D board, 2D schematic, and live MNA solver update immediately.

Here is a complete, simulatable, routable board with an executable voltage assertion:

```yaml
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
```

Every piece of intent sits in plain sight: the physical board dimensions, real `0603` packages, net connectivity, and the electrical contract that must hold before the board ships.

## Real diffs instead of screenshots.

When the board is structured text backed by a canonical intermediate representation, you stop guessing what changed between two commits. OpenCircuit's ECO diff engine (`opencircuit-engine diff` or the Compare tab in the Studio) computes two RFC-8785 SHA-256 hashes for every board:

- **`source_sha256`** changes whenever anything in the persisted design changes—layout, silkscreen, notes, or electrical connectivity.
- **`sim_semantic_sha256`** ignores cosmetic renames, comments, and key ordering, changing only when electrical behavior changes.

A reviewer immediately knows whether a pull request is `IDENTICAL`, `LAYOUT_OR_METADATA_ONLY`, or `ELECTRICAL_CHANGE`, alongside exact part deltas, copper length deltas, via counts, BOM cost changes, and DRC counts.

## Honesty about where we are.

Writing boards down only matters if the copper that comes out the other side can actually be manufactured. OpenCircuit `v0.10.0` is a pre-1.0 release—we say so openly on every page, and our [`v1.0.0` readiness gates](https://github.com/castlemilk/opencircuit/blob/main/docs/releases/PROGRESSION.md) are public. Today the engine ships real KiCad 7 land patterns, a clearance-aware maze autorouter, net-by-net copper and drill audits, 13 export formats, and a 26-tool MCP server. You should still inspect Gerbers in a second viewer before ordering, and we won't call it `1.0` until boards fabricated from unmodified exports prove every gate.

If you want to try writing a board down right now, open the [browser studio](/studio)—nothing to install, it runs locally via WebAssembly—or read [how the three schemas fit together](/blog/inside-the-opencircuit-spec-three-schemas-one-board).

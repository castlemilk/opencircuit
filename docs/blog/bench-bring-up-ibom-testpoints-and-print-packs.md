---
title: "Bench bring-up: testpoints, iBOM, and print packs."
seo_title: "PCB Bench Bring-Up, Offline iBOM & Print Packs | OpenCircuit"
slug: "bench-bring-up-ibom-testpoints-and-print-packs"
date: "2026-12-24"
category: "Guide"
reading_time: "6 min read"
summary: "Hardware bring-up user journey: add ENIG DFT testpoints, manage DNP SKU variants inline, print 3-page ISO-32000 PDF packets, and solder faster with offline Interactive HTML BOMs."
keywords: "PCB bench bring-up checklist, interactive HTML BOM iBOM, ENIG DFT testpoints, DNP assembly variants, ISO-32000 PDF print pack, FMEA fault injection PCB"
cover: "cover-bench-bringup-ibom.webp"
cover_alt: "Overhead dark studio macro of matte-black assembled PCB with gleaming ENIG gold testpoints and precision matte-black test probe needles"
cover_caption: "Dedicated ENIG testpoints, offline interactive BOMs, and deterministic 3-page PDF print packs turn chaotic bring-up into a repeatable checklist."
cover_credit: "OpenCircuit Studio Visual"
related: "from-blank-slate-to-first-factory-gerber-pack,portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
---

<PostBrief kind="guide" audience="Electronics engineers, prototype technicians, and contract assembly teams" prerequisites="OpenCircuit v0.11.0 Studio, Desktop App, or CLI">
When bare boards arrive from the fab, your CAD tool should not disappear. Here is the complete bench bring-up journey—from placing probe-friendly ENIG testpoints and managing `DNP` variants to hand-assembling with an offline Interactive BOM and debugging faults with FMEA simulation.
</PostBrief>

Nothing slows down lab bring-up faster than balancing a scope probe on a `0.4 mm` QFN pin while flipping through four PDF tabs to figure out whether `R14` is `4.7 kΩ` or Do-Not-Populate (`DNP`).

OpenCircuit builds bring-up artifacts directly into the same canonical board model as simulation and Gerbers.

<StatGroup>
  <Stat label="Print pack" value="3 pages" unit="PDF 1.4" context="Schematic + Assembly + BOM" />
  <Stat label="Offline iBOM" value="1 file" unit=".html" context="Zero internet · tick-off board" />
  <Stat label="Testpoints" value="ENIG" unit="DFT" context="ERC-407 / DRC-305 + CSV" />
  <Stat label="SKU variants" value="DNP" unit="inline" context="1-click Fit/DNP BOM sync" />
</StatGroup>

## Step 1: Add probe-friendly ENIG testpoints before ordering.

In Studio's **Design record** panel (or in `.oc.yaml` under `board.testpoints[]`), drop dedicated `1.2–1.5 mm` ENIG gold testpoints on every rail (`5V`, `3V3`, `GND`) and key debug signal (`RESET`, `SDA`, `SCL`, `V_SENSE`):

<CodeTabs>
<CodeTab label="board.testpoints & variants" lang="yaml">
```yaml
board:
  testpoints:
    - { id: TP1, net: 3V3,  position_mm: [-18, 16], diameter_mm: 1.3, side: top, kind: ict_nail }
    - { id: TP2, net: GND,  position_mm: [-12, 16], diameter_mm: 1.3, side: top, kind: ict_nail }
    - { id: TP3, net: VOUT, position_mm: [ -6, 16], diameter_mm: 1.3, side: top, kind: lab_probe }

variants:
  bringup_debug:
    dnp: []
  production_rev_a:
    dnp: [R_DBG, LED_DBG]
```
</CodeTab>
<CodeTab label="Export Bring-Up Packet" lang="bash">
```bash
# 3-page ISO-32000 PDF Print Pack (Schematic + Assembly + BOM & RFC-8785 hashes)
opencircuit-engine export board.oc.yaml --format printpack_pdf -o ./bench/board.printpack.pdf

# Standalone offline Interactive HTML BOM (open on any tablet or bench laptop)
opencircuit-engine export board.oc.yaml --format ibom_html -o ./bench/board.ibom.html

# Standard BOM CSV & Testpoint coordinate list
opencircuit-engine export board.oc.yaml --format bom -o ./bench/board.bom.csv
```
</CodeTab>
</CodeTabs>

## Step 2: Assemble with the offline Interactive BOM (`iBOM`).

Open `board.ibom.html` on any laptop or tablet next to your soldering iron—it requires zero network access and zero plugins:

<MethodSteps title="Workbench assembly & bring-up flow">
  <Step title="Group and place parts line by line">
    Click any BOM line (`10 kΩ 0603`) to highlight every matching footprint simultaneously on the board drawing. Tick off **Sourced** and **Placed** checkboxes as you solder; progress persists locally in the browser.
  </Step>
  <Step title="Spot DNP parts instantly">
    Parts marked `DNP` (either via `variants:` or toggled inline in Studio/Desktop's editable BOM) render crossed-out and excluded from fitted BOM totals—so you never accidentally stuff a debug jumper on production units.
  </Step>
  <Step title="Power up against known-good FMEA voltages">
    Measure `TP1..TP3` against the simulated node voltages printed on Sheet 1 of `board.printpack.pdf`. If a rail reads wrong, inject an `open` or `short` fault on suspect parts inside Studio's Inspector (FMEA mode) to pinpoint which failed solder joint matches your multimeter reading.
  </Step>
</MethodSteps>

<Callout type="note" title="Deterministic provenance on every printed sheet">
Every PDF Print Pack and ISO-7200 SVG title block stamps the board's RFC-8785 `source_sha256` and `sim_semantic_sha256` fingerprints—so nobody on the lab bench ever debugs a board using last week's schematic printout.
</Callout>

<LiveBoardCheck from="lamp" title="Check a board's rules and BOM structure live" />

<KeyTakeaways>
  <Takeaway>Add `board.testpoints[]` before fab so you can clip probes cleanly without risking shorts on fine-pitch IC pins.</Takeaway>
  <Takeaway>Toggle `DNP` / `Fit` inline inside Browser Studio or Native Desktop to keep assembly variants, fitted cost, iBOM, and KiCad exports synchronized.</Takeaway>
  <Takeaway>Export the 3-page PDF Print Pack and single-file offline `iBOM` alongside every Gerber ZIP for repeatable bench bring-up.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Export a Print Pack and offline iBOM." subtitle="Open any board in Browser Studio → Make tab to generate PDF, iBOM HTML, and Gerber packs in one click." href="/studio" button="Open Studio" />

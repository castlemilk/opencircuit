---
title: "From a blank slate to your first factory Gerber pack."
seo_title: "Blank Slate to First PCB Fab Pack Tutorial | OpenCircuit"
slug: "from-blank-slate-to-first-factory-gerber-pack"
date: "2026-12-24"
category: "Guide"
reading_time: "7 min read"
summary: "Complete beginner user journey: start a blank project in OpenCircuit Studio, place measured parts, draw wires with bends, probe live signals, inject noise, and export audited Gerbers."
keywords: "first PCB tutorial, beginner PCB design browser, blank slate to Gerber, OpenCircuit Studio tutorial, interactive PCB wiring, spatial noise probe, offline iBOM"
cover: "cover-blank-slate-to-fab.webp"
cover_alt: "Compact matte-black prototype PCB with glowing indicator LED, 0603 resistors, tactile switch, and 45-degree bare copper traces"
cover_caption: "Every step from an empty project to audited factory Gerbers and an offline workbench parts checklist."
cover_credit: "OpenCircuit Studio Visual"
related: "design-a-4-layer-esp32-sensor-board-in-10-minutes,bench-bring-up-ibom-testpoints-and-print-packs"
---

<PostBrief kind="guide" audience="First-time OpenCircuit users, makers, and firmware engineers designing their first board" prerequisites="Any modern browser (WebGPU or WebGL2) or OpenCircuit Desktop v0.11.0">
Walk through the complete end-to-end hardware loop in OpenCircuit Studio: create a project from scratch, pick real measured parts, wire pins with custom bends, watch current and scope cursors move live, test noise sensitivity, and export a copper-audited fabrication pack.
</PostBrief>

You do not need to memorize YAML syntax to start designing in OpenCircuit. Every click, drag, wire bend, pour tweak, and BOM edit in Browser Studio writes clean, version-controlled `.oc.yaml` underneath—so you can work visually and still commit plain text to Git.

<MethodSteps title="The 7-step blank-slate hardware journey">
  <Step title="Start a new project & blank board">
    Open **Project → + New** in the left rail (or launch `/studio` and pick a blank board). Choose a 2-layer FR4 PCB (`50 × 36 mm`) or switch substrates (`breadboard`, `perfboard`, `flex_fpc`) at any time.
  </Step>
  <Step title="Pick real measured parts from the 100-part catalog">
    Press **`B`** to open the Parts Catalog. Add a `5 V` supply (`USB4105-GF-A` or `voltage_source`), a tactile switch (`B3F-1000`), a `330 Ω` 0603 resistor (`RC0603FR-07100RL`), and an indicator LED (`OSRAM-LS-T67K`). Every part lands with real KiCad 7 pad geometry and datasheet ratings.
  </Step>
  <Step title="Arrange parts and draw wires with bends">
    Switch to **Both** (`3D + 2D Split`) or **2D** view. Drag parts into a clean left-to-right signal flow (`M` or direct drag). Click any pin pad to start wiring, type a custom net name (`LED_ANODE`) in the wire bar, click empty grid space to drop bends (`Backspace` undoes a bend), and click the destination pin to finish.
  </Step>
  <Step title="Pick up and reshape copper traces">
    Click any routed trace in 2D to pick it up. Drag its glowing vertex handles to reshape copper around a mounting hole, switch its layer (`Top` / `Inner 1` / `Inner 2` / `Bottom`), lock its copper (`Lock`), or press `Backspace` to rip it up.
  </Step>
  <Step title="Simulate live & measure with dual scope cursors">
    Press **`S`** to open the oscilloscope and click your switch in the floating bench bar (or click `LED1` to inspect it). Toggle **Cursors (`T1` / `T2`)** to measure exact rise time (`Δt`), frequency (`f`), and voltage swing (`ΔV`), or edit the resistor value right inside the **Parts list** (`330` → `1k`) and watch LED current drop immediately.
  </Step>
  <Step title="Drop a spatial noise probe & tune your ground pour">
    Press **`N`** and click near your high-impedance node to place an `emi_ripple` or `thermal_hotspot` probe; drag it closer and further to see distance-weighted coupling on the scope. Then open **Copper pour gap & spokes** to add a `GND` pour with `0.30 mm` clearance and **Thermal spokes** enabled.
  </Step>
  <Step title="Verify rules, inspect Gerbers & export">
    Open the **Check** tab to confirm zero DRC/ERC errors, click **Look at the Gerbers first** to visually inspect each copper, mask, silk, outline, and drill layer, then click **Save the fabrication pack** (`.zip`) and **Interactive parts list** (`.html` offline iBOM) for your workbench.
  </Step>
</MethodSteps>

<Callout type="tip" title="Drag and drop existing files anytime">
Already have a `.oc.yaml`, KiCad `.kicad_pcb` / `.kicad_sch`, Altium ASCII `.PcbDoc`, or SPICE `.SUBCKT`? Drop it straight onto the Studio or Desktop window to open, simulate, and diff it immediately.
</Callout>

## Try editing a starter board live right now.

<LiveBoardCheck from="lamp" title="Change R1 or move a part and watch live validation" />

<KeyTakeaways>
  <Takeaway>Every visual edit in Studio stays 100% synced with plain-text `.oc.yaml`, 3D WebGPU copper, 2D schematic, and live MNA simulation.</Takeaway>
  <Takeaway>You can place wire bends, name nets, reshape picked traces, tune pour gap/spokes, and edit BOM values without leaving the canvas.</Takeaway>
  <Takeaway>Always inspect the generated layers in **Look at the Gerbers first** and verify `audit_copper` reports zero shorts before ordering copper.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Build your first board now." subtitle="Open Browser Studio with zero installation—or download the native macOS, Linux, or Windows app." href="/studio" button="Open Studio" />

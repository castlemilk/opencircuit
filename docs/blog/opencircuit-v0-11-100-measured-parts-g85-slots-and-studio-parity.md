---
title: "OpenCircuit v0.11.0: 100/100 parts, G85 slots, and Studio parity."
seo_title: "OpenCircuit v0.11.0 Release: 100/100 Parts & CAD Parity"
slug: "opencircuit-v0-11-100-measured-parts-g85-slots-and-studio-parity"
date: "2026-12-24"
category: "Release"
reading_time: "6 min read"
summary: "OpenCircuit v0.11.0 ships 100/100 measured fab parts with Excellon G85 slots, analytical SPICE & soak CI suites, and Dual-Cursor Scope, Copper Pours, and editable BOMs across Web & Desktop."
keywords: "OpenCircuit v0.11.0, Excellon G85 routed slots, 100 measured PCB footprints, SPICE accuracy test suite, dual cursor oscilloscope, copper pour thermal spokes, Rust PCB CAD"
cover: "cover-v011-release.webp"
cover_alt: "Matte-black 4-layer circuit board with bare copper pours, thermal spokes, VSON-14 footprint, and gold-plated USB-C shield slots"
cover_caption: "Every catalog part now carries measured datasheet pads, including Excellon G85 routed shield slots for USB-C."
cover_credit: "OpenCircuit Studio Visual"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
---

<PostBrief kind="essay" audience="Hardware engineers, firmware teams, and CI maintainers" prerequisites="OpenCircuit v0.11.0 CLI, Desktop App, or Browser Studio">
`v0.11.0` closes the last 4 unmeasured parts in our 100-part catalog, adds routed oblong Excellon `G85` drill slots, verifies MNA and mixed-signal physics against analytical SPICE equations in CI, and brings interactive CAD parity across both the Browser Studio and Native Desktop app.
</PostBrief>

<StatGroup>
  <Stat label="Measured catalog" value="100 / 100" unit="parts" context="Zero unmeasured parts left" />
  <Stat label="Slot drilling" value="G85" unit="Excellon" context="USB-C shield & oval pads" />
  <Stat label="Soak stress board" value="108" unit="parts" context="0 shorts · 250-step fuzz" />
  <Stat label="Native targets" value="5" unit="platforms" context="macOS, Linux & Windows" />
</StatGroup>

## 100/100 fab-ready parts and Excellon `G85` slots.

In `v0.10.0`, 96 of our 100 catalog components carried measured KiCad 7 land patterns while four parts (`TPS63020DSJR`, `BH1750FVI-TR`, `2N2222A`, and `USB4105-GF-A`) intentionally blocked fabrication export rather than emitting fake pads.

In `v0.11.0`, all four now ship exact datasheet land patterns and pin tables—and `USB4105-GF-A` drove a real geometry upgrade across the entire fabrication stack: **routed oblong slots**.

<Compare beforeTitle="v0.10.0 (96/100 measured)" afterTitle="v0.11.0 (100/100 measured)">
<Before>
- Four catalog parts blocked CAM export until overridden manually with `lands:`.
- Through-hole drills supported round holes only; USB-C shield tabs could not emit routed slots.
- KiCad import flattened oval slot drills to round holes.
</Before>
<After>
- All 100 catalog parts ship measured datasheet pad geometry and canonical pin tables.
- `opencircuit-core::cam` emits native Excellon **`G85`** routed slots (`X..Y..G85X..Y..`).
- KiCad `(drill oval w h)` round-trips cleanly and `audit_copper` verifies slot readback.
</After>
</Compare>

## Analytical SPICE accuracy and soak/fuzz verification.

A circuit simulator is only useful if you can trust its numbers when you change a resistor or a mixed-signal threshold. `v0.11.0` adds two permanent test suites wired into Cuttlefish CI:

- **`spice_accuracy.rs`**: cross-checks DC Thevenin dividers, RC exponential step response (`1 - e^(-t/τ)`), AC Bode `-3 dB` corner & `-20 dB/dec` slope, nonlinear Shockley diode KCL, and active `bridges[]` (`SchmittComparator` hysteresis + integer `sample_period_ns` + chained `DacDriver`).
- **`soak_fuzz.rs`**: routes and simulates a **108-component stress board** with zero shorts, hammers the YAML compiler with **11 corrupt-input panic-safety fixtures**, and runs a **250-step undo/redo & `sim_semantic_sha256` determinism fuzz**.

<EvidenceNote basis="measured" source="cargo test --workspace (153/153 passing)" limitations="Physical fab-house bring-up of unmodified 2L/4L exports remains a required gate before v1.0.0 GA.">
Every accuracy check compares `opencircuit-sim` output directly against closed-form analytical equations within explicit millivolt and decibel tolerances.
</EvidenceNote>

## Interactive CAD parity across Browser Studio and Desktop.

We also cleared nine major interactive workflow gaps between our design specification and both apps:

<MethodSteps title="What you can do interactively in v0.11.0">
  <Step title="Measure waveforms with dual cursors (T1 / T2)">
    Drop two vertical cursors on any live waveform in both Browser Studio (`web/dso.js`, plus Overlaid multi-channel lanes) and Native Desktop (`egui_plot`) to read exact `Δt`, frequency `f = 1/Δt`, and `ΔV`.
  </Step>
  <Step title="Tune copper pour gap and thermal spokes">
    Add, edit, or delete copper pours by net and layer (`Top`, `Inner 1`, `Inner 2`, `Bottom`), dial clearance gap (`0.15–2.0 mm`), and switch between **Thermal spokes** and **Solid pour** with live 3D, 2D, YAML, and Gerber updates.
  </Step>
  <Step title="Edit parts lists (BOM) in place">
    Change component values (`4.7k`, `100n`, `3.3V`) directly in the parts table and flip `DNP` / `Fit` per part—recalculating fitted BOM cost, simulation, and schematic overlays immediately.
  </Step>
  <Step title="Draw 2D wires with bends & pick up traces">
    Click empty space while wiring to drop grid-snapped bends, assign a custom net name before finishing, and pick up any existing trace to drag vertices live, switch copper layers, lock copper, or rip up.
  </Step>
  <Step title="Review agent edits, compare side-by-side & drop files">
    Stage live MCP agent edits behind an Accept / Reject / ECO bar, inspect Before vs Now boards side by side in the Compare modal, rebind single-key shortcuts in Settings, see named peers in collab rooms, and drop `.oc.yaml` / `.kicad_pcb` / `.kicad_sch` / `.PcbDoc` / `.subckt` files straight onto either app.
  </Step>
</MethodSteps>

## Try the live board checker right here.

<LiveBoardCheck from="lamp" title="Live OpenCircuit v0.11.0 board & rule check" />

<KeyTakeaways>
  <Takeaway>All 100 catalog parts now carry measured datasheet pads, including Excellon `G85` routed slots for USB-C shield tabs.</Takeaway>
  <Takeaway>Both Browser Studio and Native Rust Desktop now support Dual-Cursor Scope, Copper Pour gap/spokes, inline editable BOMs, and drag-and-drop CAD opening.</Takeaway>
  <Takeaway>Install `v0.11.0` via one-line `install.sh` / `install.ps1`, native macOS `.dmg`, Linux `.tar.gz`, Windows `.zip`, Homebrew, or WinGet.</Takeaway>
</KeyTakeaways>

<GithubLink url="https://github.com/castlemilk/opencircuit/releases/tag/v0.11.0" label="castlemilk/opencircuit — v0.11.0 binaries, SHA256SUMS & release notes" />

<StudioCTA title="Launch OpenCircuit v0.11.0." subtitle="Open the WebGPU Studio in your browser or grab the native macOS, Linux, or Windows build." href="/studio" button="Open the studio" />

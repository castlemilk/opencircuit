---
title: "Round-tripping KiCad 8 & 9 boards with OpenCircuit."
seo_title: "KiCad 8 & 9 Round-Trip Import and Export Guide | OpenCircuit"
slug: "round-tripping-kicad-8-and-9-boards-with-opencircuit"
date: "2026-12-24"
category: "Guide"
reading_time: "5 min read"
summary: "How to import existing KiCad 8/9 .kicad_pcb and .kicad_sch files into OpenCircuit for MNA simulation, 3D inspection, and CI verification—and export them back without losing zones, drills, or inner layers."
keywords: "KiCad 8 import export, KiCad 9 schematic converter, kicad_pcb to YAML, KiCad MNA simulation, open source EDA interop, OpenCircuit KiCad"
cover: "cover-portability.webp"
cover_alt: "Technical blueprint view of a multi-channel PCB exported identically across KiCad and Gerber"
cover_caption: "Real pad numbers, inner-layer traces, copper zones, oval G85 slots, and mounting holes round-trip cleanly with KiCad 8 & 9."
cover_credit: "Rendered by opencircuit-engine (TechnicalBlueprint)"
related: "portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581,why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
---

<PostBrief kind="guide" audience="KiCad 8 & 9 users adding simulation, CI, or MCP workflows" prerequisites="Existing .kicad_pcb or .kicad_sch project | OpenCircuit CLI or Studio">
You don't need to abandon KiCad to use OpenCircuit. Bidirectional `.kicad_pcb` and `.kicad_sch` support preserves real KiCad footprint names, pad numbers, copper zones, inner-layer traces, mounting holes, testpoints, and oval slotted drills in both directions.
</PostBrief>

Most hardware teams already have years of proven KiCad libraries and boards. OpenCircuit treats KiCad as a first-class peer rather than a one-way import wizard.

## What survives a round-trip in `v0.10.0+`.

<Compare beforeTitle="Lossy one-way converters" afterTitle="OpenCircuit bidirectional KiCad 8/9">
<Before>
- Rotated parts turn the wrong way; pads and drills flatten to one generic diameter.
- Copper pour `zones[]` drop or collapse onto the bottom layer.
- Inner-layer tracks flatten to top copper; mounting holes and testpoints import as dummy resistors.
</Before>
<After>
- Anticlockwise KiCad placement angles, real pad shapes, oval `(drill oval w h)` slots, and per-tool drill diameters stay exact.
- `zones[]` keep their net, layer, clearance, thermal spokes, and priority both ways.
- Inner layers (`In1.Cu`, `In2.Cu`), mounting holes, testpoints, and connector-only nets stay intact.
</After>
</Compare>

## Export and inspect in three commands.

<CodeTabs>
<CodeTab label="CLI Round-Trip" lang="sh">
# Export both KiCad 8/9 schematic and PCB from any .oc.yaml or preset
opencircuit-engine export board.oc.yaml --format kicad_sch --out board.kicad_sch
opencircuit-engine export board.oc.yaml --format kicad_pcb --out board.kicad_pcb

# Also export a ngspice-compatible subcircuit and STEP AP214 mechanical model
opencircuit-engine export board.oc.yaml --format spice_subckt --out board.subckt.cir
opencircuit-engine export board.oc.yaml --format step_ap214   --out board.step
</CodeTab>
<CodeTab label="MCP Tool Call" lang="json">
{
  "tool": "export_fabrication",
  "arguments": {
    "format": "kicad_pcb",
    "preset": "mosfet_led_driver"
  }
}
</CodeTab>
</CodeTabs>

<Callout type="note" title="Custom KiCad footprints stay verbatim">
When you import a `.kicad_pcb` containing a custom footprint that isn't in OpenCircuit's built-in library, OpenCircuit stores its exact pad coordinates, corner radii, drills, and oval slots in the part's `lands` metadata so re-exporting never overwrites your footprint geometry.
</Callout>

<KeyTakeaways>
  <Takeaway>OpenCircuit reads and writes native KiCad 8/9 `.kicad_sch` and `.kicad_pcb` S-expressions with zero external KiCad installation required.</Takeaway>
  <Takeaway>All 100 catalog parts map to real KiCad footprint names and datasheet pin tables.</Takeaway>
  <Takeaway>You can simulate, run 2D thermal FEM, or run MCP agent reviews on a KiCad board and push clean copper back into KiCad.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Try importing a KiCad board in Studio." subtitle="Drop a .kicad_pcb or .kicad_sch file into the browser studio or desktop app." href="/studio" button="Open the studio" />

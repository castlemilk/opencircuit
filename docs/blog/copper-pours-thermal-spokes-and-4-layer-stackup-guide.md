---
title: "Copper pours, thermal spokes, and 4-layer stackups."
seo_title: "Copper Pours, Thermal Spokes & 4-Layer PCB Stackup Guide"
slug: "copper-pours-thermal-spokes-and-4-layer-stackup-guide"
date: "2026-12-24"
category: "Fabrication"
reading_time: "6 min read"
summary: "Practical PCB guide to 4-layer return planes, copper pour clearance gaps, thermal relief spokes vs solid fills, and automated net-by-net copper auditing in OpenCircuit."
keywords: "PCB copper pour clearance, thermal relief spokes vs solid pour, 4 layer PCB stackup guide, ground plane return path, Gerber copper audit, OpenCircuit PCB layout"
cover: "cover-copper-pours.webp"
cover_alt: "Exploded isometric 4-layer matte-black PCB showing top copper traces, brass ground pour with thermal spokes, verdigris power plane, and cobalt bottom traces"
cover_caption: "Four layers separated: top signal copper, brass Inner 1 ground pour with thermal relief spokes, verdigris Inner 2 power plane, and cobalt bottom traces."
cover_credit: "OpenCircuit Studio Visual"
related: "design-a-4-layer-esp32-sensor-board-in-10-minutes,why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
---

<PostBrief kind="guide" audience="PCB designers moving from 2-layer breakouts to production 4-layer boards" prerequisites="OpenCircuit v0.11.0 Studio or CLI">
Good copper pours make a board quieter, cooler, and easier to route; sloppy pours short pads together or create tombstoned joints in reflow. Here is how to configure clearance gaps, thermal spokes, and 4-layer return planes cleanly in OpenCircuit.
</PostBrief>

A 2-layer board forces every signal trace to cut right through its own ground return path. Moving to a 4-layer stackup costs only a few dollars more at modern quick-turn fabs—and gives every high-speed trace a continuous reference plane millimeters underneath it.

<LayerStack title="Standard 4-layer signal / GND / PWR / signal stackup" />

## Why return planes matter more than trace width.

High-frequency edges—even a 10 MHz SPI clock with 3 ns rise times—return directly underneath the signal trace on the nearest reference plane to minimize loop inductance. When you dedicate **`Inner 1`** to an unbroken `GND` copper pour and **`Inner 2`** to `3V3` / `5V` power, you get:

- Predictable microstrip characteristic impedance (`Z₀`) for USB differential pairs and RF feeds.
- Dramatically lower radiated EMI and ground bounce under switching buck regulators.
- Short, low-inductance via drops from decoupling capacitors straight into the ground plane.

## Choosing pour clearance gap (`0.15–2.0 mm`).

Every copper pour must maintain an explicit isolation gap around pads, vias, traces, and cutouts belonging to *other* nets:

<StatGroup>
  <Stat label="Fine-pitch digital" value="0.20–0.25" unit="mm" context="QFN / LQFP / 0402" />
  <Stat label="General 5V / 12V" value="0.30" unit="mm" context="Default fab-safe gap" />
  <Stat label="High voltage / mains" value="1.00–2.00" unit="mm" context="Pair with milled slots" />
</StatGroup>

In OpenCircuit `v0.11.0`, you can dial `clearance_mm` directly in `.oc.yaml` or interactively in the **Copper pour gap & spokes** panel in both Browser Studio and Native Desktop:

<CodeTabs>
<CodeTab label="YAML (board.zones)" lang="yaml">
```yaml
board:
  width_mm: 64
  height_mm: 46
  layers: 4
  zones:
    - id: ZONE1
      net: GND
      layer: inner1
      clearance_mm: 0.30
      thermal_spokes: true
      outline:
        - [-29, -20]
        - [29, -20]
        - [29, 20]
        - [-29, 20]
```
</CodeTab>
<CodeTab label="CLI Copper Audit" lang="bash">
```bash
# Resolve copper pours, clip anti-pads, and verify 0 net-to-net shorts
opencircuit-engine verify board.oc.yaml --strict
opencircuit-engine export board.oc.yaml --format cam --out ./fab/
```
</CodeTab>
</CodeTabs>

## Thermal relief spokes vs. solid pour.

One of the most common assembly mistakes on a first production board is pouring solid copper straight into every ground pad.

<Compare beforeTitle="Solid pour on every pad" afterTitle="Thermal relief spokes">
<Before>
- Large ground plane wicks heat away during soldering and reflow.
- 0603 passives tombstone when one pad melts before the grounded pad.
- Rework with a hand iron requires cranking tip temperature dangerously high.
</Before>
<After>
- Four narrow copper spokes connect same-net pads cleanly to the pour while limiting heat conduction.
- Both ends of SMD passives reach liquidus together for reliable fillets.
- Reserve **Solid pour** for stitching vias and dedicated high-current thermal pads.
</After>
</Compare>

<Callout type="tip" title="Inspect before you order">
In Browser Studio, switch to **X-ray** render mode or open **Look at the Gerbers first** to inspect every clipped pour polygon, anti-pad clearance, and 4-spoke thermal relief directly from the generated RS-274X Gerber geometry.
</Callout>

## Automated net-by-net copper auditing.

Every time OpenCircuit exports a fabrication pack, `opencircuit-core::copper::audit_copper` rasterizes and checks every resolved copper pour, trace, pad, and drill hole net by net. If a pour clearance violation or unrouted open exists, the exporter flags the exact net and coordinates—and refuses to ship silent shorts.

<LiveBoardCheck from="lamp" title="Edit a board and run live rules & copper checks" />

<KeyTakeaways>
  <Takeaway>Dedicate `Inner 1` to an unbroken `GND` pour and `Inner 2` to power on 4-layer MCU and sensor boards.</Takeaway>
  <Takeaway>Use `0.25–0.30 mm` pour clearance for standard low-voltage boards, and keep **Thermal spokes** enabled for component pads to prevent tombstoning and cold joints.</Takeaway>
  <Takeaway>Adjust pour net, layer, gap, and spoke mode live in Browser Studio or Native Desktop, then verify zero shorts with `audit_copper` before ordering.</Takeaway>
</KeyTakeaways>

<GithubLink url="https://github.com/castlemilk/opencircuit/blob/main/crates/opencircuit-core/src/copper.rs" label="crates/opencircuit-core/src/copper.rs — geometric pour clipper & copper audit" />

<StudioCTA title="Try interactive copper pours in Studio." subtitle="Switch between Thermal spokes and Solid pour and inspect clipped 4-layer copper live in 3D X-ray." href="/studio" button="Open Studio" />

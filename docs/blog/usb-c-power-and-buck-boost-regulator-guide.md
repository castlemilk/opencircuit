---
title: "USB-C 5V power and buck-boost layout with G85 slots."
seo_title: "USB-C Power & Buck-Boost PCB Layout Guide | OpenCircuit"
slug: "usb-c-power-and-buck-boost-regulator-guide"
date: "2026-12-24"
category: "Fabrication"
reading_time: "6 min read"
summary: "Hands-on power-entry journey: wire USB4105-GF-A with 5.1k CC resistors and Excellon G85 shield slots into a TPS63020DSJR buck-boost, and verify thermal and copper clearances."
keywords: "USB-C PCB footprint G85 slots, 5.1k CC1 CC2 resistors, TPS63020DSJR VSON-14 layout, buck-boost PCB thermal pad, Excellon routed slots, OpenCircuit power guide"
cover: "cover-usbc-power-stage.webp"
cover_alt: "Matte-black 4-layer power PCB corner with USB-C receptacle in four gold-plated oblong shield slots, 0603 resistors, VSON-14 regulator, and power inductor"
cover_caption: "USB-C power entry with 5.1 kΩ CC pull-downs, plated G85 shield slots, and a VSON-14 buck-boost regulator."
cover_credit: "OpenCircuit Studio Visual"
related: "copper-pours-thermal-spokes-and-4-layer-stackup-guide,opencircuit-v0-11-100-measured-parts-g85-slots-and-studio-parity"
---

<PostBrief kind="guide" audience="Hardware engineers designing USB-C powered embedded boards" prerequisites="OpenCircuit v0.11.0 CLI or Browser Studio">
Power entry is where most prototype boards fail on the first spin: missing `5.1 kΩ` CC pull-downs leave USB-C chargers dark, unslotted shield holes won't fit the receptacle tabs, and long switching loops radiate noise. Here is the complete USB-C → `3.3 V` buck-boost journey in OpenCircuit `v0.11.0`.
</PostBrief>

<StatGroup>
  <Stat label="USB-C connector" value="USB4105" unit="16-pin" context="4 plated G85 shield slots" />
  <Stat label="CC pull-downs" value="5.1 kΩ" unit="×2" context="Separate CC1 & CC2 to GND" />
  <Stat label="Regulator" value="TPS63020" unit="VSON-14" context="1.8–5.5 V → 3.3 V · 4 A" />
  <Stat label="Drill command" value="G85" unit="Excellon" context="Verified by audit_copper" />
</StatGroup>

## Step 1: Never share one `5.1 kΩ` resistor across `CC1` and `CC2`.

A USB-C power sink requires **two independent `5.1 kΩ` (1%) resistors**—one from `CC1` to `GND` and one from `CC2` to `GND`. Sharing a single resistor breaks electronically marked (`eMarker`) USB-C cables.

In OpenCircuit `v0.11.0`, `usb4105_5v` ships the complete measured GCT `USB4105-GF-A` land pattern—including all 12 signal/power SMD fingers (`VBUS`, `GND`, `CC1`, `CC2`, `DP1/2`, `DN1/2`, `SBU1/2`) and all four plated oblong shield slots (`S1..S4`).

<CodeTabs>
<CodeTab label="usbc_power.oc.yaml" lang="yaml">
```yaml
opencircuit: v1
id: usbc_buckboost_3v3
name: USB-C 5V to 3.3V Buck-Boost Power Stage

board:
  width_mm: 52
  height_mm: 36
  layers: 4
  zones:
    - id: Z_GND
      net: GND
      layer: inner1
      clearance_mm: 0.25
      thermal_spokes: true
      outline: [[-23, -15], [23, -15], [23, 15], [-23, 15]]

components:
  J1:  { catalog: usb4105_5v, position: [-18, 0] }
  R_CC1: { type: resistor, value: 5.1k, footprint: smd0603, position: [-10, -6] }
  R_CC2: { type: resistor, value: 5.1k, footprint: smd0603, position: [-10,  6] }
  U1:  { catalog: tps63020, position: [4, 0] }
  L1:  { catalog: we_lhmi_10u, position: [4, 9] }
  CIN: { catalog: cl21a106k, position: [-3, -6] }
  COUT:{ catalog: cl21a106k, position: [14, -5] }

nets:
  VBUS: [J1.VBUS, CIN.+, U1.VIN, U1.VINA, U1.EN]
  CC1:  [J1.CC1, R_CC1.1]
  CC2:  [J1.CC2, R_CC2.1]
  SW1:  [U1.L1, L1.1]
  SW2:  [U1.L2, L1.2]
  3V3:  [U1.VOUT, COUT.+]
  GND:  [J1.GND, J1.SHIELD, R_CC1.2, R_CC2.2, CIN.-, COUT.-, U1.GND]
```
</CodeTab>
<CodeTab label="Verify G85 Slots & Copper" lang="bash">
```bash
# Verify DRC, ERC, and copper clearances
opencircuit-engine verify usbc_power.oc.yaml --strict

# Export CAM pack and inspect the Excellon G85 routed slots
opencircuit-engine export usbc_power.oc.yaml --format cam --out ./fab/
grep G85 ./fab/*.drl
```
</CodeTab>
</CodeTabs>

## Step 2: Check Excellon `G85` slots before fab.

Round drills cannot seat rectangular USB-C shield legs cleanly—either the hole is too small and the connector won't insert, or it is oversized and breaks annular rings. `opencircuit-core::cam` emits native Excellon **`G85`** slot strokes (`X..Y..G85X..Y..`) for every oblong pad (`slot_mm`) and verifies readback in `audit_copper` so the fab's router mills exact plated slots.

## Step 3: Keep the `TPS63020` hot loop tight and cool.

<MethodSteps title="Layout checklist for VSON-14 switching stages">
  <Step title="Hug CIN and COUT directly against VIN, VOUT, and GND">
    Keep input and output ceramic capacitors within `3–5 mm` of `U1` to shrink the high-di/dt switching loop.
  </Step>
  <Step title="Shorten SW1 / SW2 to the shielded inductor">
    Place `L1` immediately beside `U1.L1` and `U1.L2`; never route sensitive I2C or ADC traces underneath the switching node.
  </Step>
  <Step title="Use solid pour on thermal pads, spokes on 0603s">
    Switch the **Thermal** view in Studio to inspect `U1` junction rise under full load, and verify `Inner 1` GND pour clearance (`0.25 mm`) around `VBUS` and `SW1/SW2`.
  </Step>
</MethodSteps>

<LiveBoardCheck from="lamp" title="Run live rules and inspect copper in your browser" />

<KeyTakeaways>
  <Takeaway>Always use two separate `5.1 kΩ` 1% resistors on `CC1` and `CC2` for compliant USB-C 5V power negotiation.</Takeaway>
  <Takeaway>OpenCircuit `v0.11.0` ships measured `USB4105-GF-A` (`G85` routed slots) and `TPS63020DSJR` (VSON-14 + exposed thermal pad) footprints out of the box.</Takeaway>
  <Takeaway>Verify `grep G85 *.drl` and preview every layer in Studio's Gerber viewer before uploading to your PCB fab.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Inspect USB4105 & TPS63020 pads in the catalog." subtitle="Browse all 100/100 measured footprints with datasheet pin tables and tolerances." href="/components" button="Explore 100 parts" />

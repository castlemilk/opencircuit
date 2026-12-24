---
title: "Writing custom ocspec v2 components from datasheets."
seo_title: "Author Custom ocspec v2 Components & Padstacks | OpenCircuit"
slug: "writing-custom-ocspec-v2-components-from-datasheets"
date: "2026-12-24"
category: "Spec"
reading_time: "6 min read"
summary: "How to turn any manufacturer PDF datasheet into a validated ocspec: v2 YAML component with multi-unit symbols, measured padstacks, exposed thermal pads, and SPICE models."
keywords: "ocspec v2 component schema, custom PCB footprint YAML, datasheet to padstack, QFN exposed thermal pad YAML, multi-unit schematic symbol, OpenCircuit component spec"
cover: "cover-ocspec-datasheet.webp"
cover_alt: "Extreme macro photograph of an unpopulated matte-black PCB showing ENIG gold QFN-48 and SOIC-8 roundrect SMD pads and segmented central thermal pad"
cover_caption: "Measured datasheet land patterns, segmented thermal pads, and multi-unit pins live cleanly in one ocspec: v2 YAML file."
cover_credit: "OpenCircuit Spec Visual"
related: "inside-the-opencircuit-spec-three-schemas-one-board,why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
---

<PostBrief kind="guide" audience="Component librarians and hardware engineers adding custom ICs, connectors, and sensors" prerequisites="Manufacturer datasheet mechanical drawing | OpenCircuit v0.11.0">
OpenCircuit ships 100/100 measured catalog parts out of the box—and when your board needs a specialized ASIC, automotive sensor, or custom connector, `ocspec: v2` lets you define its exact pads, drills, slots, ratings, and SPICE model in plain, Git-reviewable YAML.
</PostBrief>

Why does `ocspec: v2` reject vague package strings like `"some_qfn"` during fabrication export? Because a wrong pad pitch of `0.05 mm` ruins an entire production run. Every custom part in `ocspec: v2` declares explicit millimetre geometry traced directly to the manufacturer's recommended land pattern.

<StatGroup>
  <Stat label="Schema" value="ocspec: v2" unit="2020-12" context="JSON Schema validated" />
  <Stat label="Units" value="mm" unit="exact" context="Pad centers, radii & slots" />
  <Stat label="Multi-unit" value="symbol_units[]" unit="split ICs" context="Dual op-amps & power gates" />
  <Stat label="Validation" value="13" unit="checks" context="Pin-to-pad & thermal EP guards" />
</StatGroup>

## Anatomy of an `ocspec: v2` component file.

A complete `ocspec: v2` component separates **logical symbol units** (how you wire it in schematic) from **physical padstacks** (what copper, solder mask, paste, and drills go to the factory):

<CodeTabs>
<CodeTab label="custom_reg.ocspec.yaml" lang="yaml">
```yaml
ocspec: v2
id: custom_ldo_qfn8
part_number: ACME-LDO33-QFN8
manufacturer: Acme Semiconductor
description: 3.3V 500mA Ultra-Low-Noise LDO with Exposed Thermal Pad
kind: voltage_regulator

package:
  name: QFN-8-EP
  body_mm: [3.0, 3.0, 0.8]
  pin1_corner: top_left

symbol_units:
  - id: U_PWR
    name: Power
    pins:
      - { number: "1", name: VIN,  electrical: power_in }
      - { number: "2", name: EN,   electrical: input }
      - { number: "4", name: GND,  electrical: power_in }
      - { number: "8", name: VOUT, electrical: power_out }
      - { number: "9", name: EP,   electrical: power_in }

padstacks:
  - { pad: "1", x_mm: -1.40, y_mm: -0.975, w_mm: 0.75, h_mm: 0.30, shape: roundrect, corner_radius_mm: 0.05 }
  - { pad: "2", x_mm: -1.40, y_mm: -0.325, w_mm: 0.75, h_mm: 0.30, shape: roundrect, corner_radius_mm: 0.05 }
  - { pad: "4", x_mm: -1.40, y_mm:  0.975, w_mm: 0.75, h_mm: 0.30, shape: roundrect, corner_radius_mm: 0.05 }
  - { pad: "8", x_mm:  1.40, y_mm: -0.975, w_mm: 0.75, h_mm: 0.30, shape: roundrect, corner_radius_mm: 0.05 }
  - { pad: "9", x_mm:  0.00, y_mm:  0.000, w_mm: 1.65, h_mm: 2.20, shape: rect, thermal_pad: true }

ratings:
  max_voltage_v: 6.5
  max_current_a: 0.5
  r_theta_ja_c_per_w: 48.0
  rated_power_w: 1.2
```
</CodeTab>
<CodeTab label="Validate with Spec Bench or CLI" lang="bash">
```bash
# Validate any ocspec: v2 component against the frozen JSON Schema
opencircuit-engine spec validate custom_reg.ocspec.yaml

# Or test interactively in the browser on https://opencircuit.beneb.systems/spec
```
</CodeTab>
</CodeTabs>

## Four rules `ocspec: v2` checks automatically.

<MethodSteps title="Built-in component safety checks">
  <Step title="Every logical pin maps to a real pad">
    Catches dangling pin numbers, duplicated pad IDs, and mismatches between `symbol_units[]` and `padstacks[]`.
  </Step>
  <Step title="Non-overlapping copper pads">
    Verifies minimum pad-to-pad clearance inside the footprint itself so fine-pitch QFNs never short during paste printing.
  </Step>
  <Step title="Slot and drill annular ring checks">
    For through-hole parts and oblong shield legs (`slot_mm`), verifies pad outer dimensions exceed drill/slot width with fab-safe annular rings.
  </Step>
  <Step title="Thermal & electrical rating bounds">
    Ensures `r_theta_ja`, `rated_power_w`, and tolerance ratios are finite and positive so MNA and thermal FEM never receive silent defaults.
  </Step>
</MethodSteps>

## Need a quick one-off override inside a board file?

If you only need a single custom mechanical land pattern for one board without creating a standalone library file, declare `lands:` directly on the component in `.oc.yaml`—OpenCircuit validates and emits those exact copper pads straight into Gerber, KiCad, and `audit_copper`.

<LiveBoardCheck from="lamp" title="Validate OpenCircuit YAML schemas live in your browser" />

<KeyTakeaways>
  <Takeaway>`ocspec: v2` puts datasheet pin tables, multi-unit symbols, measured padstacks, thermal EPs, and ratings into one diffable YAML file.</Takeaway>
  <Takeaway>Explicit millimetre geometry prevents silent placeholder pads from reaching your PCB fabricator.</Takeaway>
  <Takeaway>Browse all 100/100 built-in measured parts as reference templates on `/components` or validate custom specs live on `/spec`.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Explore the live Spec Bench." subtitle="Test opencircuit: v1, opencircuit.design/v2, and ocspec: v2 schemas interactively in WASM." href="/spec" button="Open Spec Bench" />

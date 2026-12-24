---
title: "Designing a 4-layer ESP32 sensor board in 10 minutes."
seo_title: "Design a 4-Layer ESP32 Sensor PCB in YAML | OpenCircuit"
slug: "design-a-4-layer-esp32-sensor-board-in-10-minutes"
date: "2026-12-24"
category: "Guide"
reading_time: "6 min read"
summary: "Step-by-step tutorial: author an ESP32-C3 + BME280 4-layer board in opencircuit: v1 with RF antenna keepouts, Hardware TDD assertions, maze routing, and audited Gerber export."
keywords: "ESP32 PCB design YAML, 4 layer PCB tutorial, RF antenna keepout DRC, BME280 schematic, circuits as code tutorial, OpenCircuit guide"
cover: "cover-esp32-sensor-board.webp"
cover_alt: "Compact matte-black 4-layer ESP32-C3 and BME280 USB-C sensor PCB on dark obsidian bench"
cover_caption: "A complete 4-layer ESP32 sensor board with RF keepout, measured datasheet pads, and clearance-aware routing."
cover_credit: "OpenCircuit Studio Visual"
related: "inside-the-opencircuit-spec-three-schemas-one-board,hardware-ci-mna-drc-copper-audits-and-eco-diffs"
---

<PostBrief kind="guide" audience="Embedded engineers building Wi-Fi / BLE sensor boards" prerequisites="OpenCircuit v0.11.0 CLI or Browser Studio | Basic 3.3V power & I2C">
Go from an empty `.oc.yaml` file to a simulated, 4-layer routed, copper-audited ESP32-C3 + BME280 sensor board with real KiCad 7 land patterns, an RF antenna keepout zone, and factory CAM files.
</PostBrief>

Every wireless sensor board starts with the same checklist: regulate 5V down to 3.3V cleanly, keep copper away from the RF antenna, pull up I2C cleanly, and verify every pin matches the maker's datasheet.

## Step 1: Declare the 4-layer board & RF keepout.

OpenCircuit models real 4-layer stackups (`Top`, `Inner1` GND, `Inner2` PWR, `Bottom`) and first-class `RfAntenna` keepouts. Remember: the antenna end of an ESP32 module is explicitly permitted to project into an antenna keepout (`DRC-301`), while its solder pads and every other part are blocked.

<LayerStack title="4-layer stackup used on this ESP32 sensor board" />

## Step 2: Wire real catalog parts by datasheet pin names.

Every part in OpenCircuit's **100-part catalog** ships measured datasheet land patterns—so you write `U1.IO18`, `U1.EN`, and `U2.SDA` directly instead of memorizing raw pad numbers.

<CodeTabs>
<CodeTab label="esp32_sensor.oc.yaml" lang="yaml">
opencircuit: v1
id: esp32_env_node
name: ESP32-C3 Environmental Node
board:
  width_mm: 54
  height_mm: 36
  layers: 4
  keepouts:
    - id: KO_ANT
      label: 2.4GHz Antenna Keepout
      kind: rf_antenna
      center_mm: [0, -14]
      width_mm: 18
      height_mm: 8
components:
  U_USB: { part_id: usb4105_5v, position: [-20, 0] }
  U_REG: { part_id: ams1117_3v3, position: [-8, 0] }
  U1:    { part_id: esp32_c3_mini_1, position: [6, -3] }
  U_SEN: { part_id: bme280, position: [18, 6] }
  R_EN:  { type: resistor, value: 10k, footprint: smd0603, position: [-2, 8] }
nets:
  VBUS: [U_USB.VBUS, U_REG.VIN]
  VCC_3V3: [U_REG.VOUT, U1.3V3, U_SEN.VDD, U_SEN.VDDIO, R_EN.1]
  EN_NET: [R_EN.2, U1.EN]
  I2C_SDA: [U1.IO4, U_SEN.SDA]
  I2C_SCL: [U1.IO5, U_SEN.SCL]
  GND: [U_USB.GND, U_USB.SHIELD, U_REG.GND, U1.GND, U_SEN.GND]
assertions:
  - { name: rail_3v3, kind: net_voltage, target: VCC_3V3, min: 3.15, max: 3.45 }
  - { name: drc_zero, kind: drc_clean }
</CodeTab>
<CodeTab label="Verify & Export CLI" lang="sh">
opencircuit-engine review esp32_sensor.oc.yaml
opencircuit-engine export esp32_sensor.oc.yaml --format cam_zip        --out esp32.cam.zip
opencircuit-engine export esp32_sensor.oc.yaml --format print_pack_pdf --out esp32.printpack.pdf
opencircuit-engine export esp32_sensor.oc.yaml --format ibom_html      --out esp32.ibom.html
</CodeTab>
</CodeTabs>

## Step 3: Edit and validate live in your browser.

Try editing the starter board below—the real `opencircuit-spec-wasm` engine checks every key, pin name, and clearance right in this page.

<LiveBoardCheck from="lamp" title="Live WASM board bench — edit YAML and watch checks run" />

<KeyTakeaways>
  <Takeaway>Use `part_id:` from the 100-part measured catalog to wire chips by real datasheet pin names (`U1.EN`, `U_SEN.SDA`).</Takeaway>
  <Takeaway>Declare `rf_antenna` keepouts so `DRC-301` and the maze autorouter keep copper away from the 2.4 GHz radiator automatically.</Takeaway>
  <Takeaway>Pair `assertions:` (`net_voltage`, `drc_clean`) with `opencircuit-engine review` to turn every build into an automated sign-off check.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Open this workflow in the 3D WebGPU Studio." subtitle="Inspect all 4 copper layers, run thermal vision, and measure traces in real time." href="/studio" button="Open the studio" />

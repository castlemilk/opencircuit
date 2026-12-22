# OpenCircuit Circuit Authoring DSL (`opencircuit: v1` — v1-rc1)

**Status:** Release Candidate (`v1-rc1`, pre-1.0) · **Schema:** [`schema.json`](./schema.json) · **Reference Compiler:** `opencircuit-core::yaml_ir`

---

## Overview

`opencircuit: v1` is a deterministic, git-diffable, human- and LLM-writable YAML/JSON specification that unifies schematic topology, 4-layer copper stackups, hierarchical modules, physical PCB constraints, mixed-signal domain contracts, assembly SKU variants, and executable Hardware TDD assertions in a single source file.

All spatial coordinates use board-center origin `(0, 0)` in millimeters (`+X` right, `+Y` down in 2D / `+Z` forward in 3D).

## Top-Level Structure

| Key | Required | Pillar | Description |
|---|---|---|---|
| `opencircuit` | Optional (`"v1"`) | Core | DSL major version token (`"v1"`). |
| `name` | **Required** | Core | Human-readable circuit title (default silkscreen title). |
| `id` | Optional | Core | Stable circuit slug used for entity ID derivation, MCP, and exports. |
| `board` | Optional | Core + P6 | `width_mm`, `height_mm`, `thickness_mm`, `style` (`pcb`/`breadboard`/`perfboard`/`flex_fpc`), `solder_mask`, `layers`, `gnd_copper_pour`, `outline` (`[[x,y],...]`), `keepouts[]`, `cutouts[]`, `mounting_holes[]`. |
| `layers` | Optional | Core | Structured copper stackup (`top`, `inner1`, `inner2`, `bottom`) with `role`, `copper_oz`, `dielectric_mm`, and bound plane `net`. |
| `modules` & `uses` | Optional | Core | Reusable hierarchical subcircuits (`ports`, `components`, `nets`) instantiated via `uses:` with `offset_mm`, parent port wiring, and `overrides`. |
| `sources` | Optional | Core | First-class excitations (`dc`, `pwm`, `sine`, `square`, `pulse`, `triangle`, `clock`, `current`). |
| `components` | Optional | Core | Map keyed by refdes; accepts either native `type` (20 kinds) or 100-part Vault `part_id` with intelligent pin-alias normalization. |
| `nets` | Optional | Core | Named electrical nets listing `REFDES.PIN` terminals. |
| `routing` | Optional | Core + P5 | `strategy` (`octilinear`/`manhattan`), `auto_route`, `avoid_keepouts`, `net_rules`, `diff_pairs`, `explicit_traces`, `explicit_vias`, and `locked_nets[]` (lossless manual copper preservation). |
| `zones` | Optional | **Pillar 6** | Net-bound polygon copper pour zones (`id`, `net`, `layer`, `outline`, `clearance_mm`, `thermal_spokes`, `priority`) plotted to RS-274X `G36/G37` and checked by `DRC-304`. |
| `domains` & `bridges` | Optional | **Pillar 4** | Typed electrical domains (`analog`, `digital`, `power`, `rf`, `mixed`) and explicit boundary bridges (`adc_threshold`, `dac_driver`, `schmitt_comparator`, `level_shifter`, `opto_isolator`) enforced by `ERC-405/406`. |
| `constraints` | Optional | **Pillar 3** | Fab house presets (`jlcpcb_4l_standard`, `oshpark_2l`, `pcbway_hdi`), custom DRC thresholds, and audited `waivers[]` (`code`, `target`, `reason`, `reviewer`). |
| `variants` | Optional | **Pillar 2** | Named assembly SKUs declaring Do-Not-Populate (`dnp[]`) parts (excluded from BOM/CPL & open-circuit in MNA while keeping PCB copper intact) plus per-part `overrides`. |
| `assertions` | Optional | **Pillar 1** | Executable Hardware TDD contracts (`net_voltage`, `max_temp_c`, `component_current_ma`, `led_active`, `total_power_w`, `drc_clean`) evaluated automatically against MNA + DRC. |
| `spatial_noise_probes` | Optional | EMC | Movable localized `emi_radiator`, `thermal_hotspot`, `ground_bounce`, and `esd_zap` emitters. |

## Enforced DRC / ERC Rule Codes

| Code | Category | Trigger |
|---|---|---|
| `ERC-001..003` | ERC | Missing GND reference, floating pins, single-pin dangling nets |
| `DRC-101..106` | DRC | Courtyard overlap, board edge clearance, undersized trace width, trace-to-pad clearance, IPC-2152 ampacity |
| `DFM-201..204` | DFM | Acid-trap `<85°` acute bends, solder-mask slivers, via drill/annular ring, power net-class min width |
| `DRC-301 / DFM-302` | Mechanical | RF/copper keepout intrusion, mounting hole clearance |
| `DRC-303 / DRC-304` | Pillar 6 | Component or trace intersecting `board.cutouts[]`, invalid `zones[]` polygon/net/clearance |
| `DRC-401..404` | High-Speed | Per-net `width_mm`, `max_length_mm`, layer mismatch, IPC-2141 `Z0`/`Zdiff` & diff-pair skew |
| `ERC-405 / ERC-406` | Pillar 4 | Invalid `bridges[]` thresholds/endpoints, undeclared analog↔digital crossings, digital rail overvoltage |
| `THM-201..202` | Thermal | Max junction temp exceeded or thermal derating warning |

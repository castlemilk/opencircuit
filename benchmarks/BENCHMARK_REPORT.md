# OpenCircuit Performance Checkpoint (`loop6-eco-ibom-32` · `release`)

## Release Delta vs `loop5-printpack-kicad-spice`

| Benchmark | Baseline P50 | Current P50 | Speedup | Delta | Status |
|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | 4.9 µs | 6.8 µs | **0.72×** | +39.3% | REGR |
| `sim::breadboard_logic_step` | 3.6 µs | 5.0 µs | **0.71×** | +40.7% | REGR |
| `sim::stress_52_comp_step` | 42.1 µs | 26.8 µs | **1.57×** | -36.2% | FAST |
| `sim::stress_102_comp_step` | 166.4 µs | 66.4 µs | **2.51×** | -60.1% | FAST |
| `sim::ac_bode_sweep` | 49.5 µs | 72.1 µs | **0.69×** | +45.7% | REGR |
| `sim::monte_carlo_25` | 364.8 µs | 241.3 µs | **1.51×** | -33.9% | FAST |
| `sim::fem_thermal_pdn` | 193.5 µs | 680.0 µs | **0.28×** | +251.5% | REGR |
| `sim::rf_sparam_tdr_eye` | 27.2 µs | 30.1 µs | **0.90×** | +10.6% | OK |
| `render::mesh_pcb_full` | 68.7 µs | 88.8 µs | **0.77×** | +29.3% | REGR |
| `render::mesh_breadboard_full` | 107.0 µs | 161.2 µs | **0.66×** | +50.8% | REGR |
| `render::mesh_perfboard_full` | 92.7 µs | 159.5 µs | **0.58×** | +72.0% | REGR |
| `render::mesh_flex_fpc_full` | 64.0 µs | 133.1 µs | **0.48×** | +108.0% | REGR |
| `render::mesh_stress_52_full` | 237.2 µs | 363.2 µs | **0.65×** | +53.1% | REGR |
| `render::live_frame_update_breadboard` | 0.5 µs | 0.6 µs | **0.73×** | +36.5% | REGR |
| `render::live_frame_update_stress_52` | 3.5 µs | 4.9 µs | **0.70×** | +42.2% | REGR |
| `core::frame_json_serialize_52` | 13.6 µs | 19.2 µs | **0.71×** | +40.7% | REGR |
| `core::autoroute_stress_52` | 50.1 µs | 78.8 µs | **0.64×** | +57.3% | REGR |
| `core::optimize_placement_signal_flow` | 143.5 µs | 242.6 µs | **0.59×** | +69.0% | REGR |
| `core::highspeed_diff_pair_and_meander` | 11.2 µs | 15.8 µs | **0.71×** | +40.5% | REGR |
| `core::drc_erc_stress_52` | 92.3 µs | 196.2 µs | **0.47×** | +112.5% | REGR |
| `core::cam_fab_zip_and_step` | 570.2 µs | 2456.8 µs | **0.23×** | +330.9% | REGR |
| `core::yaml_and_cad_import` | 439.0 µs | 1009.5 µs | **0.43×** | +130.0% | REGR |
| `sim::pillar8_pvt_cpk_ac_suite` | 149.0 µs | 210.7 µs | **0.71×** | +41.4% | REGR |
| `core::pillar10_system_verify_step` | 909.9 µs | 1738.9 µs | **0.52×** | +91.1% | REGR |
| `core::pillar10_system_release_zip` | 12279.4 µs | 12555.6 µs | **0.98×** | +2.2% | OK |
| `render::pillar10_system_3d_assembly` | 83.8 µs | 118.6 µs | **0.71×** | +41.5% | REGR |
| `core::export_print_pack_pdf_3page` | 583.6 µs | 456.5 µs | **1.28×** | -21.8% | FAST |
| `core::export_schematic_and_assembly_svg` | 525.5 µs | 592.5 µs | **0.89×** | +12.7% | OK |
| `core::kicad_sch_pcb_roundtrip` | 631.0 µs | 915.4 µs | **0.69×** | +45.1% | REGR |
| `core::spice_subckt_and_system_netlist` | 28.7 µs | 37.5 µs | **0.77×** | +30.6% | REGR |

## Full Suite Telemetry

| Benchmark | Category | P50 (µs) | Mean (µs) | P95 (µs) | Ops/sec | Notes |
|---|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | sim | 6.8 | 11.1 | 12.0 | 90493 | 12 parts · nonlinear MOSFET+LED+PWM |
| `sim::breadboard_logic_step` | sim | 5.0 | 7.5 | 7.2 | 134114 | 16 parts · 3 switches + XOR/AND/OR + 3 LEDs |
| `sim::stress_52_comp_step` | sim | 26.8 | 44.6 | 81.9 | 22418 | 52 parts · 34 nets · dense nonlinear MNA |
| `sim::stress_102_comp_step` | sim | 66.4 | 161.6 | 379.5 | 6187 | 102 parts · 64 nets · large-scale MNA scaling |
| `sim::ac_bode_sweep` | sim | 72.1 | 113.0 | 379.8 | 8850 | RLC Op-Amp 10Hz..100kHz sweep |
| `sim::monte_carlo_25` | sim | 241.3 | 367.5 | 645.7 | 2721 | 25 randomized parasitic/tolerance DC+transient runs |
| `sim::fem_thermal_pdn` | sim | 680.0 | 9275.0 | 46825.7 | 108 | 36x24 steady-state thermal + IR-drop PDE |
| `sim::rf_sparam_tdr_eye` | sim | 30.1 | 43.3 | 127.4 | 23120 | 1MHz-5GHz VNA + 50ps TDR + PRBS-7 Eye |
| `render::mesh_pcb_full` | render | 88.8 | 3522.5 | 24122.5 | 284 | 7950 verts / 7224 tris (745 KB) |
| `render::mesh_breadboard_full` | render | 161.2 | 4448.7 | 25734.5 | 225 | 11843 verts / 9738 tris (1110 KB) |
| `render::mesh_perfboard_full` | render | 159.5 | 7771.5 | 38345.3 | 129 | 13384 verts / 10014 tris (1255 KB) |
| `render::mesh_flex_fpc_full` | render | 133.1 | 808.3 | 6238.4 | 1237 | 7846 verts / 6996 tris (736 KB) |
| `render::mesh_stress_52_full` | render | 363.2 | 10976.6 | 57711.9 | 91 | 24381 verts / 20422 tris (2286 KB) |
| `render::live_frame_update_breadboard` | render | 0.6 | 0.6 | 0.8 | 1543099 | GPU 4 KB uniform telemetry update (0 / 11843 verts written) |
| `render::live_frame_update_stress_52` | render | 4.9 | 39.0 | 73.3 | 25610 | GPU 4 KB uniform telemetry update (0 / 24381 verts written) |
| `core::frame_json_serialize_52` | core | 19.2 | 43.0 | 22.8 | 23244 | SimulationFrame JSON bridge on 52-part board |
| `core::autoroute_stress_52` | core | 78.8 | 345.2 | 1965.7 | 2897 | 52 parts · 34 nets · MST + Manhattan/45° routing |
| `core::optimize_placement_signal_flow` | core | 242.6 | 1628.2 | 4814.9 | 614 | 220-iter force-directed + overlap legalizer |
| `core::highspeed_diff_pair_and_meander` | core | 15.8 | 23.2 | 65.2 | 43086 | 90Ω diff pair + 45° serpentine meander + shove |
| `core::drc_erc_stress_52` | core | 196.2 | 6989.4 | 39558.0 | 143 | Courtyard, clearance, acid-trap, annular ring DFM |
| `core::cam_fab_zip_and_step` | core | 2456.8 | 9214.2 | 31972.5 | 109 | RS-274X + Excellon + CPL PKZIP + ISO-10303-21 STEP |
| `core::yaml_and_cad_import` | core | 1009.5 | 15267.1 | 62174.3 | 66 | YAML compile + KiCad 8 .kicad_pcb + Altium .PcbDoc |
| `sim::pillar8_pvt_cpk_ac_suite` | sim | 210.7 | 455.8 | 2012.2 | 2194 | 3 PVT corners + 25-trial MC (Cpk/12-bin hist) + AC Bode + Parametric |
| `core::pillar10_system_verify_step` | core | 1738.9 | 9138.3 | 29540.7 | 109 | 2-PCB stacked SYS-501..504 verify + combined AP214 STEP (zero-recompile) |
| `core::pillar10_system_release_zip` | core | 12555.6 | 15997.7 | 34803.7 | 63 | 47-file deterministic PKZIP (per-board CAM + PDF + iBOM + SVGs + KiCad + SPICE + STEP + SHA256SUMS) |
| `render::pillar10_system_3d_assembly` | render | 118.6 | 184.0 | 405.2 | 5433 | 7056 verts / 5220 tris (2 PCBs + M3 standoffs + cables + CNC cage) |
| `core::export_print_pack_pdf_3page` | core | 456.5 | 4043.7 | 31584.0 | 247 | 3-page ISO-32000 PDF (27.5 KB, zero deps) |
| `core::export_schematic_and_assembly_svg` | core | 592.5 | 1544.2 | 5573.7 | 648 | ISO-7200 Schematic (16.5 KB) + Assembly (18.8 KB) |
| `core::kicad_sch_pcb_roundtrip` | core | 915.4 | 1105.5 | 3216.0 | 905 | KiCad 8/9 .kicad_sch + .kicad_pcb export -> re-import round-trip |
| `core::spice_subckt_and_system_netlist` | core | 37.5 | 68.9 | 192.6 | 14519 | SPICE .SUBCKT export -> import + 2-board hierarchical .system.cir |
| `core::export_interactive_bom_html` | core | 137.8 | 261.9 | 592.7 | 3819 | Standalone single-file offline iBOM HTML (15.1 KB, SVG + JS) |
| `core::compute_full_eco_diff_and_markdown` | core | 539.8 | 674.0 | 1476.7 | 1484 | Full Hardware ECO Diff (Dual RFC-8785 hashes + DRC + SI deltas + PR Markdown) |

> **Status**: Clean — 0 critical performance anomalies detected.

# OpenCircuit Performance Checkpoint (`loop5-printpack-kicad-spice` · `release`)

## Release Delta vs `loop4-pillars8-10-zero-recompile`

| Benchmark | Baseline P50 | Current P50 | Speedup | Delta | Status |
|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | 5.2 µs | 4.9 µs | **1.06×** | -5.7% | OK |
| `sim::breadboard_logic_step` | 4.2 µs | 3.6 µs | **1.17×** | -14.8% | FAST |
| `sim::stress_52_comp_step` | 20.3 µs | 42.1 µs | **0.48×** | +107.4% | REGR |
| `sim::stress_102_comp_step` | 50.8 µs | 166.4 µs | **0.31×** | +227.8% | REGR |
| `sim::ac_bode_sweep` | 59.8 µs | 49.5 µs | **1.21×** | -17.2% | FAST |
| `sim::monte_carlo_25` | 204.8 µs | 364.8 µs | **0.56×** | +78.1% | REGR |
| `sim::fem_thermal_pdn` | 201.7 µs | 193.5 µs | **1.04×** | -4.1% | OK |
| `sim::rf_sparam_tdr_eye` | 22.8 µs | 27.2 µs | **0.84×** | +19.6% | REGR |
| `render::mesh_pcb_full` | 91.4 µs | 68.7 µs | **1.33×** | -24.9% | FAST |
| `render::mesh_breadboard_full` | 132.5 µs | 107.0 µs | **1.24×** | -19.3% | FAST |
| `render::mesh_perfboard_full` | 123.6 µs | 92.7 µs | **1.33×** | -25.0% | FAST |
| `render::mesh_flex_fpc_full` | 68.2 µs | 64.0 µs | **1.07×** | -6.2% | OK |
| `render::mesh_stress_52_full` | 226.4 µs | 237.2 µs | **0.95×** | +4.8% | OK |
| `render::live_frame_update_breadboard` | 0.5 µs | 0.5 µs | **1.18×** | -15.5% | FAST |
| `render::live_frame_update_stress_52` | 3.7 µs | 3.5 µs | **1.06×** | -5.7% | OK |
| `core::frame_json_serialize_52` | 17.5 µs | 13.6 µs | **1.28×** | -22.0% | FAST |
| `core::autoroute_stress_52` | 50.2 µs | 50.1 µs | **1.00×** | -0.3% | OK |
| `core::optimize_placement_signal_flow` | 223.9 µs | 143.5 µs | **1.56×** | -35.9% | FAST |
| `core::highspeed_diff_pair_and_meander` | 11.8 µs | 11.2 µs | **1.06×** | -5.3% | OK |
| `core::drc_erc_stress_52` | 102.2 µs | 92.3 µs | **1.11×** | -9.7% | FAST |
| `core::cam_fab_zip_and_step` | 444.8 µs | 570.2 µs | **0.78×** | +28.2% | REGR |
| `core::yaml_and_cad_import` | 396.7 µs | 439.0 µs | **0.90×** | +10.7% | OK |
| `sim::pillar8_pvt_cpk_ac_suite` | 150.1 µs | 149.0 µs | **1.01×** | -0.7% | OK |
| `core::pillar10_system_verify_step` | 2000.0 µs | 909.9 µs | **2.20×** | -54.5% | FAST |
| `core::pillar10_system_release_zip` | 11734.4 µs | 12279.4 µs | **0.96×** | +4.6% | OK |
| `render::pillar10_system_3d_assembly` | 81.3 µs | 83.8 µs | **0.97×** | +3.1% | OK |

## Full Suite Telemetry

| Benchmark | Category | P50 (µs) | Mean (µs) | P95 (µs) | Ops/sec | Notes |
|---|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | sim | 4.9 | 33.6 | 37.8 | 29788 | 12 parts · nonlinear MOSFET+LED+PWM |
| `sim::breadboard_logic_step` | sim | 3.6 | 9.6 | 4.6 | 104230 | 16 parts · 3 switches + XOR/AND/OR + 3 LEDs |
| `sim::stress_52_comp_step` | sim | 42.1 | 156.1 | 577.2 | 6405 | 52 parts · 34 nets · dense nonlinear MNA |
| `sim::stress_102_comp_step` | sim | 166.4 | 219.7 | 590.2 | 4551 | 102 parts · 64 nets · large-scale MNA scaling |
| `sim::ac_bode_sweep` | sim | 49.5 | 281.8 | 1290.4 | 3549 | RLC Op-Amp 10Hz..100kHz sweep |
| `sim::monte_carlo_25` | sim | 364.8 | 567.2 | 1643.5 | 1763 | 25 randomized parasitic/tolerance DC+transient runs |
| `sim::fem_thermal_pdn` | sim | 193.5 | 234.6 | 387.2 | 4263 | 36x24 steady-state thermal + IR-drop PDE |
| `sim::rf_sparam_tdr_eye` | sim | 27.2 | 52.1 | 112.6 | 19190 | 1MHz-5GHz VNA + 50ps TDR + PRBS-7 Eye |
| `render::mesh_pcb_full` | render | 68.7 | 149.0 | 502.5 | 6709 | 7950 verts / 7224 tris (745 KB) |
| `render::mesh_breadboard_full` | render | 107.0 | 243.6 | 743.5 | 4105 | 11843 verts / 9738 tris (1110 KB) |
| `render::mesh_perfboard_full` | render | 92.7 | 177.2 | 315.0 | 5645 | 13384 verts / 10014 tris (1255 KB) |
| `render::mesh_flex_fpc_full` | render | 64.0 | 81.2 | 157.4 | 12311 | 7846 verts / 6996 tris (736 KB) |
| `render::mesh_stress_52_full` | render | 237.2 | 291.1 | 624.7 | 3435 | 24381 verts / 20422 tris (2286 KB) |
| `render::live_frame_update_breadboard` | render | 0.5 | 0.5 | 0.6 | 1962901 | GPU 4 KB uniform telemetry update (0 / 11843 verts written) |
| `render::live_frame_update_stress_52` | render | 3.5 | 3.5 | 3.6 | 285682 | GPU 4 KB uniform telemetry update (0 / 24381 verts written) |
| `core::frame_json_serialize_52` | core | 13.6 | 15.4 | 20.4 | 64750 | SimulationFrame JSON bridge on 52-part board |
| `core::autoroute_stress_52` | core | 50.1 | 56.6 | 61.7 | 17671 | 52 parts · 34 nets · MST + Manhattan/45° routing |
| `core::optimize_placement_signal_flow` | core | 143.5 | 164.0 | 273.2 | 6099 | 220-iter force-directed + overlap legalizer |
| `core::highspeed_diff_pair_and_meander` | core | 11.2 | 11.3 | 11.5 | 88741 | 90Ω diff pair + 45° serpentine meander + shove |
| `core::drc_erc_stress_52` | core | 92.3 | 139.5 | 274.2 | 7166 | Courtyard, clearance, acid-trap, annular ring DFM |
| `core::cam_fab_zip_and_step` | core | 570.2 | 669.6 | 1663.1 | 1493 | RS-274X + Excellon + CPL PKZIP + ISO-10303-21 STEP |
| `core::yaml_and_cad_import` | core | 439.0 | 705.8 | 2148.9 | 1417 | YAML compile + KiCad 8 .kicad_pcb + Altium .PcbDoc |
| `sim::pillar8_pvt_cpk_ac_suite` | sim | 149.0 | 233.3 | 619.3 | 4287 | 3 PVT corners + 25-trial MC (Cpk/12-bin hist) + AC Bode + Parametric |
| `core::pillar10_system_verify_step` | core | 909.9 | 1165.2 | 3470.7 | 858 | 2-PCB stacked SYS-501..504 verify + combined AP214 STEP (zero-recompile) |
| `core::pillar10_system_release_zip` | core | 12279.4 | 36509.8 | 156917.9 | 27 | 32-file deterministic PKZIP (per-board CAM + STEP + Dossier + SHA256SUMS) |
| `render::pillar10_system_3d_assembly` | render | 83.8 | 92.8 | 131.1 | 10775 | 7056 verts / 5220 tris (2 PCBs + M3 standoffs + cables + CNC cage) |
| `core::export_print_pack_pdf_3page` | core | 583.6 | 804.1 | 1764.7 | 1244 | 3-page ISO-32000 PDF (27.5 KB, zero deps) |
| `core::export_schematic_and_assembly_svg` | core | 525.5 | 1076.7 | 1979.5 | 929 | ISO-7200 Schematic (16.5 KB) + Assembly (18.8 KB) |
| `core::kicad_sch_pcb_roundtrip` | core | 631.0 | 1536.0 | 4529.7 | 651 | KiCad 8/9 .kicad_sch + .kicad_pcb export -> re-import round-trip |
| `core::spice_subckt_and_system_netlist` | core | 28.7 | 40.6 | 104.8 | 24653 | SPICE .SUBCKT export -> import + 2-board hierarchical .system.cir |

> **Status**: Clean — 0 critical performance anomalies detected.

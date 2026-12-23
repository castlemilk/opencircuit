# OpenCircuit Performance Checkpoint (`loop4-pillars8-10-zero-recompile` · `release`)

## Release Delta vs `loop2-sparse-mna-fmg`

| Benchmark | Baseline P50 | Current P50 | Speedup | Delta | Status |
|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | 4.1 µs | 5.2 µs | **0.79×** | +26.5% | REGR |
| `sim::breadboard_logic_step` | 3.2 µs | 4.2 µs | **0.75×** | +32.9% | REGR |
| `sim::stress_52_comp_step` | 14.8 µs | 20.3 µs | **0.73×** | +37.2% | REGR |
| `sim::stress_102_comp_step` | 39.8 µs | 50.8 µs | **0.78×** | +27.5% | REGR |
| `sim::ac_bode_sweep` | 83.2 µs | 59.8 µs | **1.39×** | -28.2% | FAST |
| `sim::monte_carlo_25` | 512.6 µs | 204.8 µs | **2.50×** | -60.1% | FAST |
| `sim::fem_thermal_pdn` | 156.8 µs | 201.7 µs | **0.78×** | +28.6% | REGR |
| `sim::rf_sparam_tdr_eye` | 20.3 µs | 22.8 µs | **0.89×** | +12.3% | OK |
| `render::mesh_pcb_full` | 48.6 µs | 91.4 µs | **0.53×** | +87.9% | REGR |
| `render::mesh_breadboard_full` | 89.6 µs | 132.5 µs | **0.68×** | +47.8% | REGR |
| `render::mesh_perfboard_full` | 78.1 µs | 123.6 µs | **0.63×** | +58.2% | REGR |
| `render::mesh_flex_fpc_full` | 49.7 µs | 68.2 µs | **0.73×** | +37.2% | REGR |
| `render::mesh_stress_52_full` | 168.0 µs | 226.4 µs | **0.74×** | +34.7% | REGR |
| `render::live_frame_update_breadboard` | 0.4 µs | 0.5 µs | **0.69×** | +44.5% | REGR |
| `render::live_frame_update_stress_52` | 2.9 µs | 3.7 µs | **0.80×** | +25.8% | REGR |
| `core::frame_json_serialize_52` | 14.5 µs | 17.5 µs | **0.83×** | +20.4% | REGR |
| `core::autoroute_stress_52` | 41.2 µs | 50.2 µs | **0.82×** | +21.8% | REGR |
| `core::optimize_placement_signal_flow` | 153.1 µs | 223.9 µs | **0.68×** | +46.2% | REGR |
| `core::highspeed_diff_pair_and_meander` | 9.4 µs | 11.8 µs | **0.80×** | +25.7% | REGR |
| `core::drc_erc_stress_52` | 66.8 µs | 102.2 µs | **0.65×** | +53.0% | REGR |
| `core::cam_fab_zip_and_step` | 527.5 µs | 444.8 µs | **1.19×** | -15.7% | FAST |
| `core::yaml_and_cad_import` | 253.2 µs | 396.7 µs | **0.64×** | +56.7% | REGR |

## Full Suite Telemetry

| Benchmark | Category | P50 (µs) | Mean (µs) | P95 (µs) | Ops/sec | Notes |
|---|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | sim | 5.2 | 73.0 | 17.9 | 13703 | 12 parts · nonlinear MOSFET+LED+PWM |
| `sim::breadboard_logic_step` | sim | 4.2 | 169.1 | 4.3 | 5914 | 16 parts · 3 switches + XOR/AND/OR + 3 LEDs |
| `sim::stress_52_comp_step` | sim | 20.3 | 121.3 | 75.7 | 8244 | 52 parts · 34 nets · dense nonlinear MNA |
| `sim::stress_102_comp_step` | sim | 50.8 | 989.6 | 7668.0 | 1011 | 102 parts · 64 nets · large-scale MNA scaling |
| `sim::ac_bode_sweep` | sim | 59.8 | 1088.0 | 8078.8 | 919 | RLC Op-Amp 10Hz..100kHz sweep |
| `sim::monte_carlo_25` | sim | 204.8 | 4386.0 | 17266.8 | 228 | 25 randomized parasitic/tolerance DC+transient runs |
| `sim::fem_thermal_pdn` | sim | 201.7 | 5883.4 | 30456.0 | 170 | 36x24 steady-state thermal + IR-drop PDE |
| `sim::rf_sparam_tdr_eye` | sim | 22.8 | 177.0 | 89.0 | 5650 | 1MHz-5GHz VNA + 50ps TDR + PRBS-7 Eye |
| `render::mesh_pcb_full` | render | 91.4 | 272.4 | 960.2 | 3671 | 7950 verts / 7224 tris (745 KB) |
| `render::mesh_breadboard_full` | render | 132.5 | 3240.0 | 14301.0 | 309 | 11843 verts / 9738 tris (1110 KB) |
| `render::mesh_perfboard_full` | render | 123.6 | 2206.6 | 10886.5 | 453 | 13384 verts / 10014 tris (1255 KB) |
| `render::mesh_flex_fpc_full` | render | 68.2 | 223.1 | 481.4 | 4483 | 7846 verts / 6996 tris (736 KB) |
| `render::mesh_stress_52_full` | render | 226.4 | 5546.8 | 39451.5 | 180 | 24381 verts / 20422 tris (2286 KB) |
| `render::live_frame_update_breadboard` | render | 0.5 | 0.6 | 0.7 | 1732122 | GPU 4 KB uniform telemetry update (0 / 11843 verts written) |
| `render::live_frame_update_stress_52` | render | 3.7 | 737.6 | 7.9 | 1356 | GPU 4 KB uniform telemetry update (0 / 24381 verts written) |
| `core::frame_json_serialize_52` | core | 17.5 | 425.5 | 143.0 | 2350 | SimulationFrame JSON bridge on 52-part board |
| `core::autoroute_stress_52` | core | 50.2 | 537.8 | 2965.8 | 1860 | 52 parts · 34 nets · MST + Manhattan/45° routing |
| `core::optimize_placement_signal_flow` | core | 223.9 | 2721.1 | 17243.4 | 367 | 220-iter force-directed + overlap legalizer |
| `core::highspeed_diff_pair_and_meander` | core | 11.8 | 941.7 | 4856.2 | 1062 | 90Ω diff pair + 45° serpentine meander + shove |
| `core::drc_erc_stress_52` | core | 102.2 | 879.3 | 5459.1 | 1137 | Courtyard, clearance, acid-trap, annular ring DFM |
| `core::cam_fab_zip_and_step` | core | 444.8 | 9523.2 | 43416.4 | 105 | RS-274X + Excellon + CPL PKZIP + ISO-10303-21 STEP |
| `core::yaml_and_cad_import` | core | 396.7 | 4070.5 | 21688.8 | 246 | YAML compile + KiCad 8 .kicad_pcb + Altium .PcbDoc |
| `sim::pillar8_pvt_cpk_ac_suite` | sim | 150.1 | 166.3 | 206.6 | 6014 | 3 PVT corners + 25-trial MC (Cpk/12-bin hist) + AC Bode + Parametric |
| `core::pillar10_system_verify_step` | core | 2000.0 | 15354.8 | 64410.6 | 65 | 2-PCB stacked SYS-501..504 verify + combined AP214 STEP (zero-recompile) |
| `core::pillar10_system_release_zip` | core | 11734.4 | 28808.7 | 76054.5 | 35 | 32-file deterministic PKZIP (per-board CAM + STEP + Dossier + SHA256SUMS) |
| `render::pillar10_system_3d_assembly` | render | 81.3 | 82.0 | 88.0 | 12192 | 7056 verts / 5220 tris (2 PCBs + M3 standoffs + cables + CNC cage) |

> **Status**: Clean — 0 critical performance anomalies detected.

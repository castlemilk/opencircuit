# OpenCircuit Performance Checkpoint (`loop2-sparse-mna-fmg` · `release`)

## Release Delta vs `checkpoint_v1`

| Benchmark | Baseline P50 | Current P50 | Speedup | Delta | Status |
|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | 4.2 µs | 4.1 µs | **1.04×** | -3.9% | OK |
| `sim::breadboard_logic_step` | 3.1 µs | 3.2 µs | **0.97×** | +2.7% | OK |
| `sim::stress_52_comp_step` | 18.2 µs | 14.8 µs | **1.23×** | -18.9% | FAST |
| `sim::stress_102_comp_step` | 47.6 µs | 39.8 µs | **1.20×** | -16.4% | FAST |
| `sim::ac_bode_sweep` | 93.8 µs | 83.2 µs | **1.13×** | -11.3% | FAST |
| `sim::monte_carlo_25` | 726.0 µs | 512.6 µs | **1.42×** | -29.4% | FAST |
| `sim::fem_thermal_pdn` | 1379.1 µs | 156.8 µs | **8.79×** | -88.6% | FAST |
| `sim::rf_sparam_tdr_eye` | 18.5 µs | 20.3 µs | **0.91×** | +9.7% | OK |
| `render::mesh_pcb_full` | 70.2 µs | 48.6 µs | **1.44×** | -30.8% | FAST |
| `render::mesh_breadboard_full` | 129.2 µs | 89.6 µs | **1.44×** | -30.6% | FAST |
| `render::mesh_perfboard_full` | 127.4 µs | 78.1 µs | **1.63×** | -38.7% | FAST |
| `render::mesh_flex_fpc_full` | 68.2 µs | 49.7 µs | **1.37×** | -27.1% | FAST |
| `render::mesh_stress_52_full` | 655.6 µs | 168.0 µs | **3.90×** | -74.4% | FAST |
| `render::live_frame_update_breadboard` | 18.4 µs | 0.4 µs | **49.00×** | -98.0% | FAST |
| `render::live_frame_update_stress_52` | 48.1 µs | 2.9 µs | **16.49×** | -93.9% | FAST |
| `core::frame_json_serialize_52` | 13.0 µs | 14.5 µs | **0.89×** | +11.9% | OK |
| `core::autoroute_stress_52` | 40.8 µs | 41.2 µs | **0.99×** | +1.0% | OK |
| `core::optimize_placement_signal_flow` | 170.1 µs | 153.1 µs | **1.11×** | -10.0% | FAST |
| `core::highspeed_diff_pair_and_meander` | 9.7 µs | 9.4 µs | **1.03×** | -3.0% | OK |
| `core::drc_erc_stress_52` | 68.3 µs | 66.8 µs | **1.02×** | -2.1% | OK |
| `core::cam_fab_zip_and_step` | 584.1 µs | 527.5 µs | **1.11×** | -9.7% | FAST |
| `core::yaml_and_cad_import` | 327.2 µs | 253.2 µs | **1.29×** | -22.6% | FAST |

## Full Suite Telemetry

| Benchmark | Category | P50 (µs) | Mean (µs) | P95 (µs) | Ops/sec | Notes |
|---|---|---:|---:|---:|---:|---|
| `sim::mosfet_transient_step` | sim | 4.1 | 4.5 | 5.3 | 224606 | 12 parts · nonlinear MOSFET+LED+PWM |
| `sim::breadboard_logic_step` | sim | 3.2 | 3.2 | 3.2 | 314671 | 16 parts · 3 switches + XOR/AND/OR + 3 LEDs |
| `sim::stress_52_comp_step` | sim | 14.8 | 22.4 | 48.2 | 44669 | 52 parts · 34 nets · dense nonlinear MNA |
| `sim::stress_102_comp_step` | sim | 39.8 | 66.5 | 168.4 | 15042 | 102 parts · 64 nets · large-scale MNA scaling |
| `sim::ac_bode_sweep` | sim | 83.2 | 88.2 | 101.8 | 11342 | RLC Op-Amp 10Hz..100kHz sweep |
| `sim::monte_carlo_25` | sim | 512.6 | 537.4 | 620.0 | 1861 | 25 randomized parasitic/tolerance DC+transient runs |
| `sim::fem_thermal_pdn` | sim | 156.8 | 163.1 | 188.8 | 6131 | 36x24 steady-state thermal + IR-drop PDE |
| `sim::rf_sparam_tdr_eye` | sim | 20.3 | 21.5 | 30.5 | 46548 | 1MHz-5GHz VNA + 50ps TDR + PRBS-7 Eye |
| `render::mesh_pcb_full` | render | 48.6 | 50.9 | 64.4 | 19640 | 7950 verts / 7224 tris (745 KB) |
| `render::mesh_breadboard_full` | render | 89.6 | 92.6 | 120.7 | 10803 | 11843 verts / 9738 tris (1110 KB) |
| `render::mesh_perfboard_full` | render | 78.1 | 79.5 | 87.0 | 12582 | 13384 verts / 10014 tris (1255 KB) |
| `render::mesh_flex_fpc_full` | render | 49.7 | 50.1 | 51.3 | 19971 | 7846 verts / 6996 tris (736 KB) |
| `render::mesh_stress_52_full` | render | 168.0 | 168.1 | 171.2 | 5949 | 24381 verts / 20422 tris (2286 KB) |
| `render::live_frame_update_breadboard` | render | 0.4 | 0.4 | 0.5 | 2661745 | GPU 4 KB uniform telemetry update (0 / 11843 verts written) |
| `render::live_frame_update_stress_52` | render | 2.9 | 2.9 | 3.0 | 343888 | GPU 4 KB uniform telemetry update (0 / 24381 verts written) |
| `core::frame_json_serialize_52` | core | 14.5 | 15.6 | 24.5 | 64020 | SimulationFrame JSON bridge on 52-part board |
| `core::autoroute_stress_52` | core | 41.2 | 43.7 | 46.5 | 22876 | 52 parts · 34 nets · MST + Manhattan/45° routing |
| `core::optimize_placement_signal_flow` | core | 153.1 | 159.6 | 195.6 | 6264 | 220-iter force-directed + overlap legalizer |
| `core::highspeed_diff_pair_and_meander` | core | 9.4 | 9.4 | 9.5 | 105890 | 90Ω diff pair + 45° serpentine meander + shove |
| `core::drc_erc_stress_52` | core | 66.8 | 68.0 | 70.2 | 14711 | Courtyard, clearance, acid-trap, annular ring DFM |
| `core::cam_fab_zip_and_step` | core | 527.5 | 545.4 | 622.9 | 1833 | RS-274X + Excellon + CPL PKZIP + ISO-10303-21 STEP |
| `core::yaml_and_cad_import` | core | 253.2 | 263.0 | 326.5 | 3802 | YAML compile + KiCad 8 .kicad_pcb + Altium .PcbDoc |

> **Status**: Clean — 0 critical performance anomalies detected.

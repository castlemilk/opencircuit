# OpenCircuit MCP Hardware Synthesis Benchmark Scorecard

- **Transport**: `stdio (./crates/target/release/opencircuit-engine mcp)`
- **MCP Tools**: `22`
- **Score**: **14/14 PASSED** (72.1 ms total, 5.1 ms/brief)

| Brief | Workflow | Status | Turns | DRC Errors | Latency | Verification Detail |
|---|---|---|---:|---:|---:|---|
| `01_voltage_divider_dc` | Precision 2:1 DC Voltage Divider | PASS | 1 | 0 | 5.2 ms | VOUT=6.000V (target 6.00V) |
| `02_esp32_4l_rf_keepout` | 4L ESP32-C3 Driver + RF Keepout + 6-Gate Review | PASS | 2 | 0 | 15.6 ms | L1:4/L2:3/L3:1 · READY_FOR_FAB (96) |
| `03_hierarchical_modules` | Hierarchical modules:/uses: Dual-Channel Driver | PASS | 1 | 0 | 1.7 ms | 10 parts · 2 module instances expanded |
| `04_breadboard_switch_lab` | 830-Tie Breadboard + Live Tactile Switch | PASS | 1 | 0 | 0.7 ms | style=breadboard · active_leds=1 · P=47.1mW |
| `05_rc_filter_emi_bode` | RC Low-Pass Filter + Spatial EMI Probe + Bode | PASS | 3 | 0 | 3.8 ms | emitters=1 · health=ok |
| `06_controlled_z0_diff_pair` | Controlled 50Ω / 90Ω Diff Pair + Explicit Copper | PASS | 2 | 0 | 1.6 ms | Z0=50.3Ω · explicit_traces=1 · vias=7 |
| `07_llm_pin_aliases_catalog` | LLM Ergonomics: Pin Aliases + Fuzzy Catalog ID | PASS | 1 | 0 | 1.7 ms | 10 pin aliases normalized · fuzzy esp32_c3_mini resolved |
| `08_autofix_keepout_detour` | Smart Auto-Fix DRC-301 Keepout Intrusion Recovery | PASS | 1 | 0 | 1.6 ms | DRC-301 cleared via autofix (1 actions) |
| `09_fmea_fault_and_cam` | FMEA Open Fault Injection + Gerber/BOM Export | PASS | 5 | 0 | 1.9 ms | FMEA open→normal + CAM manifest + BOM CSV |
| `10_adversarial_recovery` | Adversarial Error Guidance -> Spec Lookup -> Recovery | PASS | 4 | 0 | 2.6 ms | guided recovery from bad pin + bad part -> 0 DRC |
| `11_hardware_tdd_assertions` | Hardware TDD: Executable assertions: + constraints: | PASS | 1 | 0 | 3.4 ms | 5/5 assertions passed (V9, LED, temp, power, DRC) |
| `12_assembly_variants_dnp` | Assembly Variants: DNP BOM/CPL Exclusion + Overrides | PASS | 1 | 0 | 0.7 ms | variant=production_8v · 3/5 fitted BOM · VOUT=8.00V |
| `13_typed_domains_and_bridges` | Mixed-Signal Typed Domains + Explicit Boundary Bridges (ERC-405/406) | PASS | 1 | 0 | 0.6 ms | 3 domains · 1 bridge · ERC-405/406 clean · DIG_OUT=1.10V |
| `14_custom_outline_cutouts_zones` | Non-Rect Outline + Milling Cutouts + Multi-Layer Copper Zones (DRC-303/304) | PASS | 2 | 0 | 0.9 ms | 5-pt outline · 1 cutout · 2 zones · 11 CAM files · assertions 2/2 |

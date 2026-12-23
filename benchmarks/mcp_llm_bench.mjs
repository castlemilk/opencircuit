#!/usr/bin/env node
/**
 * OpenCircuit 10-Brief End-to-End MCP Hardware Synthesis Benchmark
 *
 * Benchmarks native Rust `opencircuit-engine mcp` (stdio) or Streamable HTTP (`/mcp`)
 * across 10 real hardware design workflows: precision DC, 4L RF keepout stackup,
 * hierarchical `modules:`/`uses:`, breadboard switches, EMC noise + Bode, controlled
 * impedance + diff pairs, LLM pin-alias/catalog ergonomics, Smart Auto-Fix DRC-301,
 * FMEA fault + CAM Gerber/BOM export, and adversarial error-recovery turns.
 *
 * Usage:
 *   node benchmarks/mcp_llm_bench.mjs
 *   node benchmarks/mcp_llm_bench.mjs --save
 *   node benchmarks/mcp_llm_bench.mjs --http http://127.0.0.1:8080/mcp
 */

import { spawn } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";

const args = process.argv.slice(2);
const saveReport = args.includes("--save");
const httpIdx = args.indexOf("--http");
const httpUrl = httpIdx >= 0 ? args[httpIdx + 1] || "http://127.0.0.1:8080/mcp" : null;
const binPath =
  process.env.OPENCIRCUIT_BIN ||
  (fs.existsSync("crates/target/release/opencircuit-engine")
    ? "./crates/target/release/opencircuit-engine"
    : "./crates/target/debug/opencircuit-engine");

function createStdioClient() {
  const proc = spawn(binPath, ["mcp"], { stdio: ["pipe", "pipe", "pipe"] });
  let buf = "";
  const pending = new Map();
  let nextId = 1;

  proc.stdout.on("data", (chunk) => {
    buf += chunk.toString("utf8");
    const lines = buf.split("\n");
    buf = lines.pop();
    for (const line of lines) {
      if (!line.trim()) continue;
      const msg = JSON.parse(line);
      if (msg.id && pending.has(msg.id)) {
        const resolve = pending.get(msg.id);
        pending.delete(msg.id);
        resolve(msg);
      }
    }
  });

  return {
    transport: `stdio (${binPath} mcp)`,
    rpc(method, params = {}) {
      return new Promise((resolve, reject) => {
        const id = nextId++;
        const timer = setTimeout(() => reject(new Error(`Timeout on ${method}`)), 15000);
        pending.set(id, (msg) => {
          clearTimeout(timer);
          resolve(msg);
        });
        proc.stdin.write(JSON.stringify({ jsonrpc: "2.0", id, method, params }) + "\n");
      });
    },
    close() {
      proc.kill();
    },
  };
}

function createHttpClient(url) {
  let nextId = 1;
  return {
    transport: `http (${url})`,
    async rpc(method, params = {}) {
      const id = nextId++;
      const resp = await fetch(url, {
        method: "POST",
        headers: { "Content-Type": "application/json", Accept: "application/json" },
        body: JSON.stringify({ jsonrpc: "2.0", id, method, params }),
      });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      return resp.json();
    },
    close() {},
  };
}

async function callTool(client, name, toolArgs = {}) {
  const res = await client.rpc("tools/call", { name, arguments: toolArgs });
  if (res.error) throw new Error(`JSON-RPC error on ${name}: ${res.error.message}`);
  return res.result;
}

const BRIEFS = [
  {
    id: "01_voltage_divider_dc",
    title: "Precision 2:1 DC Voltage Divider",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_01_divider
name: "Precision 12V to 6V Divider"
sources:
  V1: { kind: dc, voltage: 12V, position: [-28, 0] }
components:
  R1: { type: resistor, value: 10kohm, position: [-4, 8] }
  R2: { type: resistor, value: 10kohm, position: [18, -8] }
nets:
  VIN: [V1.+, R1.1]
  VOUT: [R1.2, R2.1]
  GND: [V1.-, R2.2]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const vout = sc.simulation.node_voltages_v.VOUT;
      const ok = !r.isError && sc.drc_errors === 0 && sc.simulation.converged && Math.abs(vout - 6.0) < 0.08;
      return { ok, drc_errors: sc.drc_errors, turns: 1, detail: `VOUT=${vout.toFixed(3)}V (target 6.00V)` };
    },
  },
  {
    id: "02_esp32_4l_rf_keepout",
    title: "4L ESP32-C3 Driver + RF Keepout + 6-Gate Review",
    async run(client) {
      const yaml = fs.readFileSync(path.join("sdks/yaml/examples/esp32_4layer_driver.oc.yaml"), "utf8");
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const rev = await callTool(client, "generate_design_review", { circuit_id: sc.circuit_id });
      const rsc = rev.structuredContent;
      const ok =
        !r.isError &&
        sc.drc_errors === 0 &&
        sc.simulation.converged &&
        (sc.routing.traces_by_layer.inner1 || 0) >= 1 &&
        (sc.routing.traces_by_layer.inner2 || 0) >= 1 &&
        rsc.gates.length === 6;
      return {
        ok,
        drc_errors: sc.drc_errors,
        turns: 2,
        detail: `L1:${sc.routing.traces_by_layer.top || 0}/L2:${sc.routing.traces_by_layer.inner1 || 0}/L3:${sc.routing.traces_by_layer.inner2 || 0} · ${rsc.sign_off_status} (${rsc.readiness_score})`,
      };
    },
  },
  {
    id: "03_hierarchical_modules",
    title: "Hierarchical modules:/uses: Dual-Channel Driver",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_03_modular
name: "Dual-Channel Modular Driver"
board: { width_mm: 110, height_mm: 72, layers: 4 }
sources:
  V1: { kind: dc, voltage: 12V, position: [-42, 0] }
  PWM1: { kind: pwm, amplitude: 3.3V, frequency: 10kHz, duty_cycle: 0.5, position: [-42, -18] }
modules:
  led_stage:
    ports: [VIN, CTRL, GND]
    components:
      RG: { type: resistor, value: 220ohm, position: [0, -6] }
      Q1: { part_id: ao3400a, position: [12, 0] }
      RL: { type: resistor, value: 220ohm, position: [12, 12] }
      D1: { type: led, value: 2.1V, color: emerald, position: [24, 12] }
    nets:
      CTRL: [RG.1]
      GATE: [RG.2, Q1.gate]
      VIN: [RL.1]
      ANODE: [RL.2, D1.anode]
      DRAIN: [D1.cathode, Q1.drain]
      GND: [Q1.source]
uses:
  CH1: { module: led_stage, offset_mm: [-12, -14], ports: { VIN: V12, CTRL: PWM_BUS, GND: GND }, overrides: { RL: { value: 180ohm }, D1: { color: cyan } } }
  CH2: { module: led_stage, offset_mm: [-12, 14], ports: { VIN: V12, CTRL: PWM_BUS, GND: GND }, overrides: { RL: { value: 330ohm }, D1: { color: amber } } }
nets:
  V12: [V1.+]
  PWM_BUS: [PWM1.+]
  GND: [V1.-, PWM1.-]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const ok = !r.isError && sc.counts.components === 10 && sc.drc_errors === 0 && sc.simulation.converged && sc.diagnostics.some((d) => d.includes("Expanded module instance 'CH1'"));
      return { ok, drc_errors: sc.drc_errors, turns: 1, detail: `10 parts · 2 module instances expanded` };
    },
  },
  {
    id: "04_breadboard_switch_lab",
    title: "830-Tie Breadboard + Live Tactile Switch",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_04_breadboard
name: "Breadboard Tactile Switch Bench"
board: { width_mm: 112, height_mm: 64, layers: 2, style: breadboard, solder_mask: arctic_white }
sources:
  V1: { kind: dc, voltage: 5V, position: [-38, 0] }
components:
  SW1: { type: switch, closed: true, position: [-14, 0] }
  R1: { type: resistor, value: 330ohm, footprint: axial_tht, position: [10, 0] }
  LED1: { type: led, value: 2.0V, color: emerald, footprint: led5mm, position: [34, 0] }
nets:
  VCC: [V1.+, SW1.1]
  SW_OUT: [SW1.2, R1.1]
  LED_A: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const ok = !r.isError && sc.board.style === "breadboard" && sc.drc_errors === 0 && sc.simulation.active_leds >= 1;
      return { ok, drc_errors: sc.drc_errors, turns: 1, detail: `style=breadboard · active_leds=${sc.simulation.active_leds} · P=${(sc.simulation.total_power_w * 1000).toFixed(1)}mW` };
    },
  },
  {
    id: "05_rc_filter_emi_bode",
    title: "RC Low-Pass Filter + Spatial EMI Probe + Bode",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_05_rc_emi
name: "RC Filter + Spatial EMI Stress"
board: { width_mm: 88, height_mm: 56, layers: 4, gnd_copper_pour: true }
sources:
  V1: { kind: sine, amplitude: 3.3V, frequency: 1kHz, position: [-26, 0] }
components:
  R1: { type: resistor, value: 1.5kohm, position: [-2, 0] }
  C1: { type: capacitor, value: 100nF, position: [20, 0] }
nets:
  VIN: [V1.+, R1.1]
  VOUT: [R1.2, C1.+]
  GND: [V1.-, C1.-]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      await callTool(client, "add_noise_emitter", { circuit_id: sc.circuit_id, kind: "emi_radiator", x_mm: 16, y_mm: 2, amplitude_v: 2.5, radius_mm: 18 });
      const perf = await callTool(client, "analyze_circuit_performance", { circuit_id: sc.circuit_id, bode_net: "VOUT" });
      const psc = perf.structuredContent;
      const ok = !r.isError && sc.drc_errors === 0 && psc.active_noise_emitters === 1 && Boolean(psc.bode);
      return { ok, drc_errors: sc.drc_errors, turns: 3, detail: `emitters=${psc.active_noise_emitters} · health=${psc.overall_health_score ?? "ok"}` };
    },
  },
  {
    id: "06_controlled_z0_diff_pair",
    title: "Controlled 50Ω / 90Ω Diff Pair + Explicit Copper",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_06_highspeed
name: "Controlled Impedance 4L Bus"
board: { width_mm: 96, height_mm: 64, layers: 4 }
layers:
  - { name: top, role: signal, copper_oz: 1.0, dielectric_mm: 0.2 }
  - { name: inner1, role: ground_plane, net: GND, copper_oz: 1.0 }
  - { name: inner2, role: power_plane, net: V3V3, copper_oz: 1.0 }
  - { name: bottom, role: signal, copper_oz: 1.0 }
sources:
  V1: { kind: dc, voltage: 3.3V, position: [-34, 14] }
  CLK1: { kind: square, amplitude: 3.3V, frequency: 1MHz, position: [-34, -12] }
components:
  R1: { type: resistor, value: 50ohm, position: [-8, -12] }
  R2: { type: resistor, value: 50ohm, position: [14, -12] }
  R3: { type: resistor, value: 1kohm, position: [14, 14] }
nets:
  V3V3: [V1.+, R3.1]
  DP: [CLK1.+, R1.1]
  DN: [R1.2, R2.1]
  GND: [V1.-, CLK1.-, R2.2, R3.2]
routing:
  strategy: octilinear
  net_rules:
    V3V3: { layer: inner2, width_mm: 0.9, via_stitch: true }
    DP: { layer: top, width_mm: 0.36, impedance_ohms: 50, max_length_mm: 80 }
  diff_pairs:
    - { name: HS_LINK, pos: DP, neg: DN, target_zdiff_ohms: 90, spacing_mm: 0.2, width_mm: 0.28, layer: top }
  explicit_traces:
    - { net: DN, layer: top, width_mm: 0.36, points: [[-8, -12], [14, -12]] }
  explicit_vias:
    - { net_name: GND, position_mm: { x: 0, y: 0 }, outer_diameter_mm: 1.0, drill_diameter_mm: 0.45 }
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: false, run_simulation: true });
      const sc = r.structuredContent;
      const imp = await callTool(client, "calculate_trace_impedance", { topology: "microstrip", width_mm: 0.36, dielectric_h_mm: 0.2 });
      const z0 = imp.structuredContent.z0_ohms;
      const ok = !r.isError && sc.drc_errors === 0 && sc.counts.diff_pairs === 1 && sc.counts.explicit_traces === 1 && z0 > 40 && z0 < 60;
      return { ok, drc_errors: sc.drc_errors, turns: 2, detail: `Z0=${z0.toFixed(1)}Ω · explicit_traces=${sc.counts.explicit_traces} · vias=${sc.counts.vias}` };
    },
  },
  {
    id: "07_llm_pin_aliases_catalog",
    title: "LLM Ergonomics: Pin Aliases + Fuzzy Catalog ID",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_07_aliases
name: "Pin Alias & Fuzzy Catalog Normalization"
sources:
  V1: { kind: dc, voltage: 12V, position: [-30, 12] }
  PWM1: { kind: pwm, amplitude: 3.3V, frequency: 5kHz, duty_cycle: 0.5, position: [-30, -12] }
components:
  U1: { part_id: esp32_c3_mini, position: [-10, -14] }
  R1: { type: resistor, value: 220ohm, position: [4, -10] }
  Q1: { part_id: AO3400A, position: [14, 0] }
  R2: { type: resistor, value: 220ohm, position: [14, 14] }
  LED1: { type: led, value: 2.1V, position: [28, 14] }
nets:
  V12: [V1.pos, R2.1]
  G_DRV: [PWM1.pos, R1.1]
  G_PIN: [R1.2, Q1.gate]
  LED_A: [R2.2, LED1.anode]
  DRAIN: [LED1.cathode, Q1.drain]
  GND: [V1.neg, PWM1.neg, Q1.source, U1.neg]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const aliasCount = sc.diagnostics.filter((d) => d.includes("Normalized pin alias")).length;
      const ok = !r.isError && sc.drc_errors === 0 && aliasCount >= 8;
      return { ok, drc_errors: sc.drc_errors, turns: 1, detail: `${aliasCount} pin aliases normalized · fuzzy esp32_c3_mini resolved` };
    },
  },
  {
    id: "08_autofix_keepout_detour",
    title: "Smart Auto-Fix DRC-301 Keepout Intrusion Recovery",
    async run(client) {
      // Deliberately drop R1 directly inside an RF Antenna keepout to force DRC-301, then verify auto_fix_drc clears it!
      const yaml = `opencircuit: v1
id: bench_08_autofix
name: "Keepout Conflict Auto-Fix Test"
board:
  width_mm: 96
  height_mm: 64
  layers: 4
  keepouts:
    - { id: KO1, label: "RF Antenna Zone", kind: rf_antenna, center_mm: { x: 0, y: 0 }, width_mm: 14, height_mm: 12 }
sources:
  V1: { kind: dc, voltage: 9V, position: [-30, 0] }
components:
  R1: { type: resistor, value: 330ohm, position: [0, 0] }
  LED1: { type: led, value: 2.1V, position: [26, 0] }
nets:
  VCC: [V1.+, R1.1]
  ANODE: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const ok = !r.isError && sc.drc_errors === 0 && sc.autofix !== null;
      return { ok, drc_errors: sc.drc_errors, turns: 1, detail: `DRC-301 cleared via autofix (${sc.autofix?.actions?.length || 0} actions)` };
    },
  },
  {
    id: "09_fmea_fault_and_cam",
    title: "FMEA Open Fault Injection + Gerber/BOM Export",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_09_fmea_cam
name: "FMEA & CAM Export Stage"
sources:
  V1: { kind: dc, voltage: 9V, position: [-26, 0] }
components:
  R1: { type: resistor, value: 270ohm, position: [0, 0] }
  LED1: { type: led, value: 2.0V, color: amber, position: [24, 0] }
nets:
  VCC: [V1.+, R1.1]
  LED_A: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const cid = r.structuredContent.circuit_id;
      const fmea = await callTool(client, "inject_component_fault", { circuit_id: cid, component_id: "R1", fault_mode: "open" });
      await callTool(client, "inject_component_fault", { circuit_id: cid, component_id: "R1", fault_mode: "normal" });
      const cam = await callTool(client, "export_fabrication", { circuit_id: cid, format: "cam_manifest" });
      const bom = await callTool(client, "export_fabrication", { circuit_id: cid, format: "bom_csv" });
      const ok = !fmea.isError && fmea.structuredContent.fault_mode === "open" && !cam.isError && !bom.isError;
      return { ok, drc_errors: r.structuredContent.drc_errors, turns: 5, detail: `FMEA open→normal + CAM manifest + BOM CSV` };
    },
  },
  {
    id: "10_adversarial_recovery",
    title: "Adversarial Error Guidance -> Spec Lookup -> Recovery",
    async run(client) {
      const badPin = await callTool(client, "build_and_verify_circuit", {
        yaml_source: `opencircuit: v1\nname: BadPin\nsources:\n  V1: { kind: dc, voltage: 5V, position: [-20, 0] }\ncomponents:\n  Q1: { part_id: ao3400a, position: [10, 0] }\nnets:\n  G1: [V1.+, Q1.banana]\n  GND: [V1.-, Q1.S]\n`,
      });
      const hasValidPins = (badPin.structuredContent?.diagnostics || []).some((d) => d.includes("valid pins: G, D, S"));
      const badPart = await callTool(client, "build_and_verify_circuit", {
        yaml_source: `opencircuit: v1\nname: BadPart\ncomponents:\n  U1: { part_id: bogus_ic_999, position: [0, 0] }\n`,
      });
      const hasCatalogHint = badPart.isError && (badPart.content?.[0]?.text || "").includes("search_component_catalog");
      const spec = await callTool(client, "get_opencircuit_spec", {});
      const rec = await callTool(client, "build_and_verify_circuit", {
        yaml_source: spec.structuredContent.canonical_example_yaml,
        auto_fix_drc: true,
        run_simulation: true,
      });
      const ok = hasValidPins && hasCatalogHint && !rec.isError && rec.structuredContent.drc_errors === 0;
      return { ok, drc_errors: rec.structuredContent.drc_errors, turns: 4, detail: `guided recovery from bad pin + bad part -> 0 DRC` };
    },
  },
  {
    id: "11_hardware_tdd_assertions",
    title: "Hardware TDD: Executable assertions: + constraints:",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_11_tdd
name: "Executable Assertions & Fab Profile Board"
constraints:
  fab_profile: jlcpcb_4l_standard
  min_trace_width_mm: 0.15
sources:
  V1: { kind: dc, voltage: 9V, position: [-28, 0] }
components:
  R1: { type: resistor, value: 330ohm, position: [0, 0] }
  LED1: { type: led, value: 2.0V, color: emerald, position: [24, 0] }
nets:
  V9: [V1.+, R1.1]
  LED_A: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]
assertions:
  - { id: rail_9v, kind: net_voltage, net: V9, target_v: 9.0, tolerance_pct: 1.0 }
  - { id: led_on, kind: led_active, component: LED1, min_luminance: 0.1 }
  - { id: r1_cool, kind: max_temp_c, component: R1, max_c: 95.0 }
  - { id: pwr_cap, kind: total_power_w, max_w: 0.5 }
  - { id: drc_zero, kind: drc_clean, max_errors: 0 }
`;
      const r = await callTool(client, "build_and_verify_circuit", { yaml_source: yaml, auto_fix_drc: true, run_simulation: true });
      const sc = r.structuredContent;
      const a = sc.assertions;
      const ok = !r.isError && sc.drc_errors === 0 && a.total === 5 && a.all_passed === true;
      return { ok, drc_errors: sc.drc_errors, turns: 1, detail: `${a.passed}/${a.total} assertions passed (V9, LED, temp, power, DRC)` };
    },
  },
  {
    id: "12_assembly_variants_dnp",
    title: "Assembly Variants: DNP BOM/CPL Exclusion + Overrides",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_12_variants
name: "Multi-SKU Variant Divider"
sources:
  V1: { kind: dc, voltage: 12V, position: [-28, 0] }
components:
  R1: { type: resistor, value: 10kohm, position: [-4, 8] }
  R2: { type: resistor, value: 10kohm, position: [14, -8] }
  R_DBG: { type: resistor, value: 470ohm, position: [24, 14] }
  LED_DBG: { type: led, value: 2.0V, position: [34, 14] }
nets:
  VIN: [V1.+, R1.1, R_DBG.1]
  VOUT: [R1.2, R2.1]
  DBG_A: [R_DBG.2, LED_DBG.A]
  GND: [V1.-, R2.2, LED_DBG.K]
variants:
  production_8v:
    description: "Production 8V tap, debug LED unpopulated"
    dnp: [R_DBG, LED_DBG]
    overrides:
      R2: { value: 20kohm }
assertions:
  - { id: tap_8v, kind: net_voltage, net: VOUT, target_v: 8.0, tolerance_pct: 2.0 }
  - { id: drc_zero, kind: drc_clean, max_errors: 0 }
`;
      const r = await callTool(client, "build_and_verify_circuit", {
        yaml_source: yaml,
        variant: "production_8v",
        auto_fix_drc: true,
        run_simulation: true,
      });
      const sc = r.structuredContent;
      const ok =
        !r.isError &&
        sc.active_variant === "production_8v" &&
        sc.counts.components === 5 &&
        sc.counts.fitted_bom_components === 3 &&
        sc.assertions.all_passed === true;
      return {
        ok,
        drc_errors: sc.drc_errors,
        turns: 1,
        detail: `variant=production_8v · 3/5 fitted BOM · VOUT=${sc.simulation.node_voltages_v.VOUT.toFixed(2)}V`,
      };
    },
  },
  {
    id: "13_typed_domains_and_bridges",
    title: "Mixed-Signal Typed Domains + Explicit Boundary Bridges (ERC-405/406)",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_13_domains_bridges
name: "Mixed-Signal Sense + Schmitt Interface"
domains:
  V3V3: { kind: power, voltage_nom_v: 3.3 }
  SENSE_ANALOG: { kind: analog, voltage_nom_v: 3.3 }
  DIG_OUT: { kind: digital, voltage_nom_v: 3.3, width_bits: 1, clock_domain: SYS_CLK }
bridges:
  - id: BR_CMP1
    kind: schmitt_comparator
    from_net: SENSE_ANALOG
    to_net: DIG_OUT
    v_il_v: 0.9
    v_ih_v: 2.1
    hysteresis_v: 0.4
    sample_period_ns: 25
sources:
  V1: { kind: dc, voltage: 3.3V, position: [-30, 0] }
components:
  R1: { type: resistor, value: 10kohm, position: [-10, 10] }
  R2: { type: resistor, value: 10kohm, position: [10, 10] }
  R3: { type: resistor, value: 10kohm, position: [24, -8] }
nets:
  V3V3: [V1.+, R1.1]
  SENSE_ANALOG: [R1.2, R2.1]
  DIG_OUT: [R2.2, R3.1]
  GND: [V1.-, R3.2]
assertions:
  - { id: drc_zero, kind: drc_clean, max_errors: 0 }
  - { id: dig_safe, kind: net_voltage, net: DIG_OUT, min_v: 0.5, max_v: 3.3 }
`;
      const r = await callTool(client, "build_and_verify_circuit", {
        yaml_source: yaml,
        auto_fix_drc: true,
        run_simulation: true,
      });
      const sc = r.structuredContent;
      const hasErc405or406 = (sc.drc_violations || []).some((v) => v.code === "ERC-405" || v.code === "ERC-406");
      const ok =
        !r.isError &&
        sc.drc_errors === 0 &&
        !hasErc405or406 &&
        sc.counts.domains === 3 &&
        sc.counts.bridges === 1 &&
        sc.assertions.all_passed === true;
      return {
        ok,
        drc_errors: sc.drc_errors,
        turns: 1,
        detail: `${sc.counts.domains} domains · ${sc.counts.bridges} bridge · ERC-405/406 clean · DIG_OUT=${sc.simulation.node_voltages_v.DIG_OUT.toFixed(2)}V`,
      };
    },
  },
  {
    id: "14_custom_outline_cutouts_zones",
    title: "Non-Rect Outline + Milling Cutouts + Multi-Layer Copper Zones (DRC-303/304)",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_14_outline_zones
name: "Chamfered Isolated 4L Board"
board:
  width_mm: 100
  height_mm: 64
  layers: 4
  outline: [[-50, -32], [50, -32], [50, 22], [40, 32], [-50, 32]]
  cutouts:
    - id: HV_SLOT1
      label: "Creepage Isolation Slot"
      center_mm: { x: 0, y: -22 }
      width_mm: 14
      height_mm: 2.5
      plated: false
layers:
  - { name: top, role: signal, copper_oz: 1.0 }
  - { name: inner1, role: ground_plane, net: GND, copper_oz: 1.0 }
  - { name: inner2, role: power_plane, net: V5, copper_oz: 1.0 }
  - { name: bottom, role: signal, copper_oz: 1.0 }
zones:
  - id: Z_AGND
    net: GND
    layer: inner1
    outline: [[-42, -14], [-6, -14], [-6, 22], [-42, 22]]
    clearance_mm: 0.30
    thermal_spokes: true
    priority: 1
  - id: Z_V5_ISLAND
    net: V5
    layer: inner2
    outline: [[6, -14], [42, -14], [42, 22], [6, 22]]
    clearance_mm: 0.30
    thermal_spokes: true
    priority: 2
sources:
  V1: { kind: dc, voltage: 5V, position: [-28, 6] }
components:
  R1: { type: resistor, value: 330ohm, position: [0, 8] }
  D1: { type: led, value: 2.0V, color: emerald, position: [24, 8] }
nets:
  V5: [V1.+, R1.1]
  LED_A: [R1.2, D1.A]
  GND: [V1.-, D1.K]
assertions:
  - { id: drc_zero, kind: drc_clean, max_errors: 0 }
  - { id: led_lit, kind: led_active, component: D1, min_luminance: 0.1 }
`;
      const r = await callTool(client, "build_and_verify_circuit", {
        yaml_source: yaml,
        auto_fix_drc: true,
        run_simulation: true,
      });
      const sc = r.structuredContent;
      const cam = await callTool(client, "export_fabrication", {
        circuit_id: sc.circuit_id,
        format: "cam_manifest",
      });
      const files = cam.structuredContent.files || [];
      const ok =
        !r.isError &&
        sc.drc_errors === 0 &&
        sc.board.outline_vertices === 5 &&
        sc.board.cutouts === 1 &&
        sc.board.zones === 2 &&
        sc.assertions.all_passed === true &&
        files.length === 11;
      return {
        ok,
        drc_errors: sc.drc_errors,
        turns: 2,
        detail: `5-pt outline · 1 cutout · 2 zones · ${files.length} CAM files · assertions ${sc.assertions.passed}/${sc.assertions.total}`,
      };
    },
  },
  {
    id: "15_canonical_v2_dual_hashes",
    title: "RFC-8785 Canonical v2 Snapshot: Dual SHA-256 Invariance + Locked Copper",
    async run(client) {
      const makeYaml = (title, silk) => `opencircuit: v1
id: bench_15_canonical
name: "${title}"
board:
  width_mm: 88
  height_mm: 56
  silkscreen: "${silk}"
sources:
  V1: { kind: dc, voltage: 9V, position: [-28, 0] }
components:
  R1: { type: resistor, value: 1kohm, position: [-4, 0] }
  R2: { type: resistor, value: 2kohm, position: [20, 0] }
nets:
  VIN: [V1.+, R1.1]
  VMID: [R1.2, R2.1]
  GND: [V1.-, R2.2]
routing:
  locked_nets: [VMID]
  explicit_traces:
    - { net: VMID, layer: top, width_mm: 0.65, points: [[-4, 0], [8, 0], [20, 0]] }
`;
      const r1 = await callTool(client, "build_and_verify_circuit", {
        yaml_source: makeYaml("Canonical Receipt Rev A", "REV A"),
        run_simulation: true,
      });
      const r2 = await callTool(client, "build_and_verify_circuit", {
        yaml_source: makeYaml("Canonical Receipt Rev B Cosmetic", "REV B"),
        run_simulation: true,
      });
      const snap = await callTool(client, "export_fabrication", {
        circuit_id: r2.structuredContent.circuit_id,
        format: "canonical_v2",
      });
      const c1 = r1.structuredContent.canonical;
      const c2 = r2.structuredContent.canonical;
      const ok =
        !r1.isError &&
        !r2.isError &&
        !snap.isError &&
        c1.schema === "opencircuit.design/v2" &&
        c1.source_sha256.length === 64 &&
        c1.source_sha256 !== c2.source_sha256 &&
        c1.sim_semantic_sha256 === c2.sim_semantic_sha256 &&
        snap.structuredContent.source_sha256 === c2.source_sha256 &&
        c2.locked_nets.includes("VMID");
      return {
        ok,
        drc_errors: r2.structuredContent.drc_errors,
        turns: 3,
        detail: `src_sha changed · sim_sha invariant (${c1.sim_semantic_sha256.slice(0, 10)}…) · ${snap.structuredContent.bytes}B JCS`,
      };
    },
  },
  {
    id: "16_ocspec_v2_multiunit_padstacks",
    title: "ocspec v2: Multi-Unit Dual Op-Amp + Pin-to-Pad Map + Exposed Thermal Pad",
    async run(client) {
      const ocspecV2 = `ocspec: v2
part_id: lm358_dual_wson8_ep
mpn: LM358DR-EP
manufacturer: Texas Instruments
name: Dual Op-Amp WSON-8-EP
category: Analog IC
summary: Dual op-amp with Unit A/B/PWR partitions and exposed thermal pad.
datasheet_url: https://www.ti.com/lit/ds/symlink/lm358.pdf
simulation: { kind: op_amp, primary_value: 100000, gain: 100000 }
ratings: { v_supply_min_v: 3.0, v_supply_nom_v: 5.0, v_supply_max_v: 32.0, v_abs_max_v: 36.0, i_max_a: 0.04, p_max_w: 0.8, temp_min_c: -40, temp_max_c: 125, r_theta_ja_c_w: 62.0, esd_hbm_kv: 2.0 }
tolerances: { tolerance_pct: 1.0, tempco_ppm: 15 }
package: { name: WSON-8-EP, footprint: soic8, body_style: ic_package, dimensions_mm: [4.0, 4.0, 0.8] }
pins:
  - { number: 1, name: OUT1, pin_type: output, description: "Ch A Out", sim_pin: OUT }
  - { number: 2, name: IN1-, pin_type: input, description: "Ch A -", sim_pin: IN- }
  - { number: 3, name: IN1+, pin_type: input, description: "Ch A +", sim_pin: IN+ }
  - { number: 4, name: GND, pin_type: power, description: "Ground" }
  - { number: 5, name: IN2+, pin_type: input, description: "Ch B +" }
  - { number: 6, name: IN2-, pin_type: input, description: "Ch B -" }
  - { number: 7, name: OUT2, pin_type: output, description: "Ch B Out" }
  - { number: 8, name: VCC, pin_type: power, description: "Supply" }
  - { number: 9, name: EP, pin_type: thermal, description: "Exposed Thermal Pad" }
symbol_units:
  - { unit_id: A, name: "Channel A", pins: [IN1+, IN1-, OUT1] }
  - { unit_id: B, name: "Channel B", pins: [IN2+, IN2-, OUT2] }
  - { unit_id: PWR, name: "Power + Thermal", pins: [VCC, GND, EP] }
padstacks:
  - { pad_id: "1", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, -1.2] }
  - { pad_id: "2", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, -0.4] }
  - { pad_id: "3", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, 0.4] }
  - { pad_id: "4", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [-1.8, 1.2] }
  - { pad_id: "5", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, 1.2] }
  - { pad_id: "6", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, 0.4] }
  - { pad_id: "7", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, -0.4] }
  - { pad_id: "8", shape: round_rect, size_mm: [0.4, 0.8], pos_mm: [1.8, -1.2] }
  - { pad_id: "EP", shape: thermal_exposed, size_mm: [2.2, 2.2], pos_mm: [0.0, 0.0], paste_ratio: 0.65 }
pin_to_pad: { OUT1: "1", IN1-: "2", IN1+: "3", GND: "4", IN2+: "5", IN2-: "6", OUT2: "7", VCC: "8", EP: "EP" }
`;
      const r = await callTool(client, "ingest_datasheet_to_spec", {
        raw_content: ocspecV2,
        place_on_circuit: false,
      });
      const sc = r.structuredContent;
      const ok =
        !r.isError &&
        sc.validation.valid === true &&
        sc.validation.compliance_score_pct === 100 &&
        sc.spec.ocspec === "v2" &&
        sc.spec.symbol_units.length === 3 &&
        sc.spec.padstacks.length === 9 &&
        sc.spec.pin_to_pad.EP === "EP";
      return {
        ok,
        drc_errors: 0,
        turns: 1,
        detail: `ocspec v2 · ${sc.validation.checks_passed}/${sc.validation.checks_total} checks · 3 units · 9 padstacks (incl. EP)`,
      };
    },
  },
  {
    id: "17_pvt_corners_mc_and_dft_testpoints",
    title: "Pillar 8: PVT Corners, Monte Carlo Cpk, AC BW & DFT Testpoints",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_pillar8_dft
name: "Pillar 8 PVT & DFT Filter"
board:
  width_mm: 92
  height_mm: 64
  layers: 4
components:
  V1: { type: voltage_source, value: 10V, position: [-30, 0] }
  R1: { type: resistor, value: 1k, tolerance: 0.01, position: [-10, 6] }
  R2: { type: resistor, value: 1k, tolerance: 0.01, position: [8, 6] }
  C1: { type: capacitor, value: 10nF, position: [8, -10] }
nets:
  VCC: [V1.+, R1.1]
  OUT: [R1.2, R2.1, C1.+]
  GND: [V1.-, R2.2, C1.-]
testpoints:
  - { id: TP_VCC, net: VCC, pos: [-20, 18], diameter_mm: 1.2, side: top, kind: ict_nail, label: "10V Rail" }
  - { id: TP_OUT, net: OUT, pos: [0, 18], diameter_mm: 1.2, side: top, kind: dso_probe, label: "Filter Out" }
assertions:
  - { id: out_band, kind: net_voltage, net: OUT, min_v: 4.2, max_v: 5.8 }
  - { id: drc_zero, kind: drc_clean, max_errors: 0 }
analyses:
  corners:
    - { name: cold_low, ambient_temp_c: -20, supply_scale: 0.92, tolerance_sigma: -2.0 }
    - { name: hot_high, ambient_temp_c: 75, supply_scale: 1.08, tolerance_sigma: 2.0 }
  monte_carlo: { trials: 25, seed: 42, target_net: OUT, min_v: 4.85, max_v: 5.15 }
  ac_sweep: { start_hz: 10, stop_hz: 200000, target_net: OUT, min_bw_hz: 20000, max_peaking_db: 1.0 }
  parametric: { component: R1, start_value: 500, stop_value: 2000, steps: 5, target_net: OUT }
`;
      const build = await callTool(client, "build_and_verify_circuit", {
        yaml_source: yaml,
        auto_fix_drc: true,
        run_simulation: true,
        sim_steps: 20,
      });
      const sc = build.structuredContent;
      const cid = sc.circuit_id;
      const an = await callTool(client, "run_declared_analyses", { circuit_id: cid });
      const asc = an.structuredContent;
      const cam = await callTool(client, "export_fabrication", { circuit_id: cid, format: "cam_manifest" });
      const hasTpCsv = (cam.structuredContent.files || []).some((f) => String(f.filename).endsWith(".testpoints.csv"));
      const ok =
        !build.isError &&
        !an.isError &&
        sc.drc_errors === 0 &&
        sc.board.testpoints === 2 &&
        asc.all_passed === true &&
        asc.passed_checks === 4 &&
        asc.corners.length === 2 &&
        asc.monte_carlo.cpk > 1.5 &&
        hasTpCsv;
      return {
        ok,
        drc_errors: sc.drc_errors ?? 99,
        turns: 3,
        detail: `${asc.passed_checks}/${asc.total_checks} analyses · Cpk=${(asc.monte_carlo?.cpk ?? 0).toFixed(2)} · 2 TPs + testpoints.csv`,
      };
    },
  },
  {
    id: "18_connectors_harnesses_wirelist_and_histogram",
    title: "Pillar 9: Multi-Board Connectors, Shielded Harness Wirelist & MC Histogram",
    async run(client) {
      const yaml = `opencircuit: v1
id: bench_pillar9_harness
name: "Pillar 9 Harness Interconnect & Cpk Bench"
board:
  width_mm: 96
  height_mm: 64
  layers: 4
components:
  V1: { type: voltage_source, value: 5V, position: [-28, 4] }
  R1: { type: resistor, value: 1k, tolerance: 0.01, position: [-8, 4] }
  R2: { type: resistor, value: 1k, tolerance: 0.01, position: [10, 4] }
nets:
  VCC_5V: [V1.+, R1.1]
  SENS_OUT: [R1.2, R2.1]
  GND: [V1.-, R2.2]
connectors:
  - id: J1_IN
    label: "Board A Edge"
    family: jst_xh
    mpn: B3B-XH-A
    pos: [-42, -14]
    side: edge
    pins:
      - { pin: 1, name: 5V, net: VCC_5V, max_current_a: 1.5 }
      - { pin: 2, name: SENS, net: SENS_OUT, max_current_a: 0.5 }
      - { pin: 3, name: GND, net: GND, max_current_a: 1.5 }
  - id: J2_OUT
    label: "Board B Edge"
    family: jst_xh
    mpn: B3B-XH-A
    pos: [42, -14]
    side: edge
    pins:
      - { pin: 1, name: 5V, net: VCC_5V, max_current_a: 1.5 }
      - { pin: 2, name: SENS, net: SENS_OUT, max_current_a: 0.5 }
      - { pin: 3, name: GND, net: GND, max_current_a: 1.5 }
harnesses:
  - id: H1_LOOM
    name: "250mm Shielded Loom"
    length_mm: 250
    shielded: true
    shield_net: GND
    jacket: Silicone-24AWG
    wires:
      - { id: W1, from_connector: J1_IN, from_pin: 1, to_connector: J2_OUT, to_pin: 1, net: VCC_5V, awg: 24, color: RD, twisted_pair_group: PWR }
      - { id: W2, from_connector: J1_IN, from_pin: 2, to_connector: J2_OUT, to_pin: 2, net: SENS_OUT, awg: 24, color: YE }
      - { id: W3, from_connector: J1_IN, from_pin: 3, to_connector: J2_OUT, to_pin: 3, net: GND, awg: 24, color: BK, twisted_pair_group: PWR }
analyses:
  corners:
    - { name: cold_low, ambient_temp_c: -10, supply_scale: 0.95, tolerance_sigma: -2.0 }
    - { name: hot_high, ambient_temp_c: 70, supply_scale: 1.05, tolerance_sigma: 2.0 }
  monte_carlo: { trials: 25, seed: 7, target_net: SENS_OUT, min_v: 2.40, max_v: 2.60 }
`;
      const build = await callTool(client, "build_and_verify_circuit", {
        yaml_source: yaml,
        auto_fix_drc: true,
        run_simulation: true,
        sim_steps: 15,
      });
      const sc = build.structuredContent;
      const cid = sc.circuit_id;
      const wl = await callTool(client, "inspect_harness_wirelist", { circuit_id: cid });
      const wsc = wl.structuredContent;
      const an = await callTool(client, "run_declared_analyses", { circuit_id: cid });
      const asc = an.structuredContent;
      const cam = await callTool(client, "export_fabrication", { circuit_id: cid, format: "cam_manifest" });
      const hasWlCsv = (cam.structuredContent.files || []).some((f) => String(f.filename).endsWith(".wirelist.csv"));
      const histBins = asc.monte_carlo?.histogram?.length ?? 0;
      const ok =
        !build.isError &&
        !wl.isError &&
        !an.isError &&
        sc.drc_errors === 0 &&
        wsc.connector_count === 2 &&
        wsc.harness_count === 1 &&
        wsc.total_wires === 3 &&
        wsc.erc_drc_clean === true &&
        hasWlCsv &&
        histBins === 12 &&
        asc.monte_carlo?.yield_pct === 100;
      return {
        ok,
        drc_errors: sc.drc_errors ?? 99,
        turns: 4,
        detail: `${wsc.connector_count} conn · ${wsc.total_wires}W wirelist.csv · MC ${histBins}-bin hist (${asc.monte_carlo?.yield_pct ?? 0}% yield)`,
      };
    },
  },
  {
    id: "19_multiboard_system_assembly_ir_drop_bom",
    title: "Pillar 10: Multi-Board System Assembly, SYS-501/502 IR Drop & Unified BOM",
    async run(client) {
      // 1. Verify built-in 2-board showcase system + AP214 STEP + 5-gate Dossier + Release .ZIP audit bundle
      const okRes = await callTool(client, "verify_system_assembly", {
        include_step: true,
        include_dossier: true,
        include_release_bundle: true,
      });
      const s = okRes.structuredContent;
      const stepStr = String(s.system_step_ap214 || "");
      const hasStep =
        stepStr.startsWith("ISO-10303-21;") &&
        stepStr.includes("carrier_main_PCB_SUBSTRATE") &&
        stepStr.includes("remote_sensor_PCB_SUBSTRATE") &&
        stepStr.includes("carrier_main_CONN_J_REMOTE_JstXh");
      const dossierStr = String(s.system_signoff_md || "");
      const hasDossier =
        // The showcase boards short when their exported copper is checked by net, so the dossier must not call them ready.
        dossierStr.includes("Release Verdict") &&
        !dossierStr.includes("READY FOR SYSTEM RELEASE") &&
        dossierStr.includes("SYS-501") &&
        dossierStr.includes("SYS-504") &&
        dossierStr.includes(String(s.system_sha256 || ""));
      const rb = s.release_bundle || {};
      const hasBundle =
        Number(rb.file_count || 0) >= 25 &&
        String(rb.zip_sha256 || "").length === 64 &&
        String(rb.sha256sums_txt || "").includes("system_signoff.md");
      // 2. Verify adversarial polarity short + thin 30 AWG overload + tight lid + sealed overheat triggers SYS-501/502/503/504
      const badYaml = `opencircuit_system: v1
id: sys_bad_test
name: "Adversarial System Fault Test"
ambient_temp_c: 55.0
enclosure:
  name: "Tight Sealed ABS Housing"
  inner_width_mm: 108.0
  inner_depth_mm: 78.0
  inner_height_mm: 24.0
  origin_mm: [0, 0, -2.0]
  material: abs_plastic
  airflow_cfm: 0.0
  max_cavity_temp_c: 70.0
boards:
  - { id: b1, position_3d_mm: [0, 0, 0], power_w: 8.0, preset_id: mixed_signal_pvt_dft }
  - { id: b2, position_3d_mm: [0, 0, 26], power_w: 4.0, preset_id: mixed_signal_pvt_dft }
interconnects:
  - id: H_BAD
    from_board: b1
    from_connector: J1_SENS
    to_board: b2
    to_connector: J1_SENS
    length_mm: 600.0
    wires:
      - { id: W_SHORT, from_pin: 3, to_pin: 1, net: VCC_3V3, awg: 30, color: RD, estimated_current_a: 1.5, max_vdrop_mv: 30.0 }
`;
      const badRes = await callTool(client, "verify_system_assembly", { system_yaml: badYaml });
      const b = badRes.structuredContent;
      const hasSys501 = (b.issues || []).some((i) => i.code === "SYS-501");
      const hasSys502 = (b.issues || []).some((i) => i.code === "SYS-502");
      const hasSys503 = (b.issues || []).some((i) => i.code === "SYS-503") && b.enclosure?.passed === false;
      const hasSys504 = (b.issues || []).some((i) => i.code === "SYS-504") && b.thermal?.passed === false;
      const ok =
        !okRes.isError &&
        !badRes.isError &&
        s.passed === true &&
        s.board_count === 2 &&
        s.total_wires === 3 &&
        s.error_count === 0 &&
        String(s.system_sha256 || "").length === 64 &&
        String(s.system_bom_csv || "").includes("B3B-XH-A") &&
        String(s.system_wirelist_csv || "").includes("H_SYS_1,W_3V3") &&
        hasStep &&
        hasDossier &&
        hasBundle &&
        b.passed === false &&
        hasSys501 &&
        hasSys502 &&
        hasSys503 &&
        hasSys504;
      return {
        ok,
        drc_errors: s.error_count ?? 99,
        turns: 2,
        detail: `${s.board_count} PCBs · ΔVmax=${s.worst_vdrop_mv}mV · ${rb.file_count} ZIP files (${(Number(rb.zip_bytes_len || 0) / 1024).toFixed(0)}KB) · SYS-501..504`,
      };
    },
  },

  {
    id: "20_kicad_spice_printpack_interchange",
    title: "Bidirectional KiCad 8/9, Hierarchical SPICE .SUBCKT & ISO-32000 PDF/SVG Print Pack",
    async run(client) {
      const pdfRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "printpack_pdf",
      });
      const schSvgRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "schematic_svg",
      });
      const asmSvgRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "assembly_svg",
      });
      const subcktRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "spice_subckt",
      });
      const kschRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "kicad_sch",
      });
      const kpcbRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "kicad_pcb",
      });
      const ibomRes = await callTool(client, "export_fabrication", {
        circuit_id: "mixed_signal_pvt_dft",
        format: "ibom_html",
      });
      const sysSpiceRes = await callTool(client, "verify_system_assembly", {
        include_spice: true,
      });

      const pdf = pdfRes.structuredContent || {};
      const schSvg = schSvgRes.structuredContent || {};
      const asmSvg = asmSvgRes.structuredContent || {};
      const sub = subcktRes.structuredContent || {};
      const ksch = kschRes.structuredContent || {};
      const kpcb = kpcbRes.structuredContent || {};
      const ibom = ibomRes.structuredContent || {};
      const sysCir = String(sysSpiceRes.structuredContent?.system_spice_cir || "");

      const diffRes = await callTool(client, "diff_circuits", {
        base_preset: "mosfet_led_driver",
        head_preset: "mixed_signal_pvt_dft",
        include_markdown: true,
      });
      const diffSc = diffRes.structuredContent || {};

      const ok =
        !pdfRes.isError &&
        pdf.pages === 3 &&
        String(pdf.header || "").startsWith("%PDF-1.4") &&
        String(pdf.sha256 || "").length === 64 &&
        String(schSvg.content || "").includes("OPENCIRCUIT · SCHEMATIC PRINT SHEET") &&
        String(asmSvg.content || "").includes("OPENCIRCUIT · ASSEMBLY PRINT PACK") &&
        String(sub.content || "").includes(".SUBCKT ") &&
        String(sub.content || "").includes(".ENDS ") &&
        String(ksch.content || "").startsWith("(kicad_sch\n") &&
        String(kpcb.content || "").startsWith("(kicad_pcb\n") &&
        String(ibom.content || "").startsWith("<!DOCTYPE html>") &&
        String(ibom.content || "").includes("OpenCircuit Interactive BOM") &&
        sysCir.includes(".SUBCKT OC_BRD_CARRIER_MAIN") &&
        sysCir.includes("R_H_") &&
        !diffRes.isError &&
        diffSc.impact_class === "ELECTRICAL_CHANGE" &&
        String(diffSc.markdown || "").includes("## OpenCircuit Hardware ECO Diff");

      return {
        ok,
        drc_errors: 0,
        turns: 9,
        detail: `PDF 3p (${(Number(pdf.bytes || 0) / 1024).toFixed(1)}KB) · iBOM (${(Number(ibom.bytes || 0) / 1024).toFixed(1)}KB) · SVGs · .SUBCKT · KiCad 8/9 · System .CIR · ECO Diff`,
      };
    },
  },
];

async function main() {
  const client = httpUrl ? createHttpClient(httpUrl) : createStdioClient();
  const tAll = performance.now();
  try {
    const init = await client.rpc("initialize", {
      protocolVersion: "2025-03-26",
      capabilities: {},
      clientInfo: { name: "opencircuit-mcp-bench", version: "1.0" },
    });
    const tools = await client.rpc("tools/list");
    const toolCount = tools.result.tools.length;

    console.log(`\n◈ OpenCircuit ${BRIEFS.length}-Brief MCP Hardware Synthesis Benchmark`);
    console.log(`  Transport: ${client.transport} · Server: ${init.result.serverInfo.name} · Tools: ${toolCount}`);
    console.log("─".repeat(108));
    console.log(
      `${"BRIEF".padEnd(28)} ${"STATUS".padEnd(7)} ${"TURNS".padStart(5)} ${"DRC".padStart(4)} ${"TIME".padStart(8)}  DETAIL`,
    );
    console.log("─".repeat(108));

    const results = [];
    for (const b of BRIEFS) {
      const t0 = performance.now();
      try {
        const r = await b.run(client);
        const ms = performance.now() - t0;
        results.push({ id: b.id, title: b.title, ...r, latency_ms: Number(ms.toFixed(1)) });
        console.log(
          `${b.id.padEnd(28)} ${(r.ok ? "PASS" : "FAIL").padEnd(7)} ${String(r.turns).padStart(5)} ${String(r.drc_errors).padStart(4)} ${(ms.toFixed(1) + "ms").padStart(8)}  ${r.detail}`,
        );
      } catch (err) {
        const ms = performance.now() - t0;
        results.push({ id: b.id, title: b.title, ok: false, drc_errors: -1, turns: 0, latency_ms: Number(ms.toFixed(1)), detail: err.message });
        console.log(`${b.id.padEnd(28)} ${"FAIL".padEnd(7)} ${"0".padStart(5)} ${"-".padStart(4)} ${(ms.toFixed(1) + "ms").padStart(8)}  ${err.message}`);
      }
    }

    const totalMs = performance.now() - tAll;
    const passed = results.filter((r) => r.ok).length;
    console.log("─".repeat(108));
    console.log(
      `Summary: ${passed}/${results.length} briefs PASSED · Total wall time: ${totalMs.toFixed(1)}ms · Avg: ${(totalMs / results.length).toFixed(1)}ms/brief\n`,
    );

    if (saveReport) {
      const report = {
        timestamp: new Date().toISOString(),
        transport: client.transport,
        tool_count: toolCount,
        passed,
        total: results.length,
        total_ms: Number(totalMs.toFixed(1)),
        briefs: results,
      };
      fs.writeFileSync("benchmarks/mcp_bench_report.json", JSON.stringify(report, null, 2) + "\n");
      const mdLines = [
        "# OpenCircuit MCP Hardware Synthesis Benchmark Scorecard",
        "",
        `- **Transport**: \`${client.transport}\``,
        `- **MCP Tools**: \`${toolCount}\``,
        `- **Score**: **${passed}/${results.length} PASSED** (${totalMs.toFixed(1)} ms total, ${(totalMs / results.length).toFixed(1)} ms/brief)`,
        "",
        "| Brief | Workflow | Status | Turns | DRC Errors | Latency | Verification Detail |",
        "|---|---|---|---:|---:|---:|---|",
        ...results.map(
          (r) =>
            `| \`${r.id}\` | ${r.title} | ${r.ok ? "PASS" : "FAIL"} | ${r.turns} | ${r.drc_errors} | ${r.latency_ms} ms | ${r.detail} |`,
        ),
        "",
      ];
      fs.writeFileSync("benchmarks/MCP_BENCHMARK.md", mdLines.join("\n"));
      console.log("Saved benchmarks/mcp_bench_report.json and benchmarks/MCP_BENCHMARK.md");
    }

    if (passed !== results.length) {
      process.exitCode = 1;
    }
  } finally {
    client.close();
  }
}

await main();

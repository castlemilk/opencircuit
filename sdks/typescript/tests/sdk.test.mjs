import assert from "node:assert/strict";
import test from "node:test";
import {
  CircuitBuilder,
  OpenCircuitClient,
  PackageFootprint,
  SolderMaskColor,
} from "../dist/index.js";

test("CircuitBuilder builds valid Protobuf Circuit and exports YAML", () => {
  const builder = new CircuitBuilder("ts-led-demo", "TypeScript LED Stage")
    .board({ widthMm: 86, heightMm: 54, solderMask: SolderMaskColor.COBALT })
    .addVoltageSource("V1", 12, [-28, 0])
    .addResistor("R1", 330, [0, 0], PackageFootprint.AXIAL_THT)
    .addLed("LED1", 2.2, [0.1, 0.9, 1.0], [26, 0], "CYAN")
    .connect("VCC", "V1.+", "R1.1")
    .connect("ANODE", "R1.2", "LED1.A")
    .connect("GND", "V1.-", "LED1.K");

  const circuit = builder.build();
  assert.equal(circuit.components.length, 3);
  assert.equal(circuit.nets.length, 3);
  assert.equal(circuit.components[1].pins[0].netName, "VCC");

  const yaml = builder.toYaml();
  assert.match(yaml, /opencircuit: v1/);
  assert.match(yaml, /TypeScript LED Stage/);
});

test("OpenCircuitClient invokes Streamable HTTP MCP & REST impedance endpoints", async () => {
  const origFetch = globalThis.fetch;
  globalThis.fetch = async (url, init) => {
    const u = String(url);
    if (u.endsWith("/api/v1/impedance")) {
      return new Response(JSON.stringify({ topology: "microstrip", z0_ohms: 51.0, z_diff_ohms: 83.3 }), { status: 200 });
    }
    if (u.endsWith("/api/v1/export")) {
      return new Response("%PDF-1.4\n%%EOF\n", {
        status: 200,
        headers: {
          "Content-Type": "application/pdf",
          "X-OpenCircuit-Sha256": "a".repeat(64),
          "X-OpenCircuit-Format": "pdf",
        },
      });
    }
    if (u.endsWith("/api/v1/diff")) {
      const payload = JSON.parse(String(init?.body || "{}"));
      if (payload.format === "markdown") {
        return new Response("## OpenCircuit ECO Diff\n- Impact: ELECTRICAL_CHANGE\n", {
          status: 200,
          headers: { "Content-Type": "text/markdown; charset=utf-8" },
        });
      }
      return new Response(JSON.stringify({ impact_class: "ELECTRICAL_CHANGE", components_added: 2 }), {
        status: 200,
        headers: { "Content-Type": "application/json" },
      });
    }
    if (u.endsWith("/mcp")) {
      const rpc = JSON.parse(String(init?.body || "{}"));
      if (rpc.method === "tools/list") {
        return new Response(
          JSON.stringify({ jsonrpc: "2.0", id: rpc.id, result: { tools: [{ name: "calculate_trace_impedance", description: "IPC-2141" }] } }),
          { status: 200 },
        );
      }
      return new Response(
        JSON.stringify({ jsonrpc: "2.0", id: rpc.id, result: { isError: false, structuredContent: { z0_ohms: 50.2 } } }),
        { status: 200 },
      );
    }
    return new Response("{}", { status: 404 });
  };
  try {
    const client = new OpenCircuitClient("http://opencircuit.local");
    const imp = await client.calculateImpedance({ width_mm: 0.35, dielectric_h_mm: 0.2 });
    assert.equal(imp.z0_ohms, 51.0);
    const tools = await client.listMcpTools();
    assert.equal(tools[0].name, "calculate_trace_impedance");
    const out = await client.callMcpTool("calculate_trace_impedance", { width_mm: 0.36 });
    assert.equal(out.z0_ohms, 50.2);

    const spec = await client.getOpenCircuitSpec();
    assert.ok(spec);
    const built = await client.buildAndVerify("opencircuit: v1\nname: Test\n");
    assert.ok(built);

    const artifact = await client.exportArtifact({ preset: "mosfet_led_driver", format: "pdf" });
    assert.equal(artifact.contentType, "application/pdf");
    assert.equal(artifact.sha256.length, 64);
    assert.match(new TextDecoder().decode(artifact.bytes), /^%PDF-1\.4/);

    const diffJson = await client.diffCircuits({ base_preset: "mosfet_led_driver", head_preset: "mixed_signal_pvt_dft" });
    assert.equal(typeof diffJson, "object");
    assert.equal(diffJson.impact_class, "ELECTRICAL_CHANGE");

    const diffMd = await client.diffCircuits({
      base_preset: "mosfet_led_driver",
      head_preset: "mixed_signal_pvt_dft",
      format: "markdown",
    });
    assert.equal(typeof diffMd, "string");
    assert.match(diffMd, /ELECTRICAL_CHANGE/);
  } finally {
    globalThis.fetch = origFetch;
  }
});

test("CircuitBuilder emits extended opencircuit: v1 layers, sources, catalog part_id, and routing rules", () => {
  const yaml = new CircuitBuilder("ts-4l-driver", "TS 4-Layer Driver")
    .board({ widthMm: 100, heightMm: 68, style: "pcb", gndCopperPour: true })
    .addLayer({ name: "top", role: "signal", copper_oz: 1.0, dielectric_mm: 0.2 })
    .addLayer({ name: "inner1", role: "ground_plane", net: "GND" })
    .addLayer({ name: "inner2", role: "power_plane", net: "V12" })
    .addLayer({ name: "bottom", role: "signal" })
    .addSource("V1", { kind: "dc", voltage: "12V", position: [-34, 14] })
    .addSource("PWM1", { kind: "pwm", amplitude: "3.3V", frequency: "15kHz", duty_cycle: 0.5, position: [-34, -14] })
    .addCatalogPart("U1", "esp32_c3_mini_1", [-14, -14])
    .addCatalogPart("Q1", "ao3400a", [12, 0])
    .addKeepout({ id: "KO1", label: "BLE Antenna", kind: "rf_antenna", center_mm: { x: 38, y: -22 }, width_mm: 14, height_mm: 10 })
    .addNetRule("V12", { layer: "inner2", width_mm: 1.15, via_stitch: true })
    .addDiffPair({ name: "RF_BUS", pos: "GATE_SIG", neg: "MOS_GATE", target_zdiff_ohms: 90 })
    .addExplicitTrace({ net: "MOS_DRAIN", layer: "top", width_mm: 1.05, points: [[26, 16], [12, 0]] })
    .connect("V12", "V1.pos", "Q1.drain")
    .connect("GND", "V1.neg", "Q1.source")
    .toYaml();

  assert.match(yaml, /layers:/);
  assert.match(yaml, /ground_plane/);
  assert.match(yaml, /sources:/);
  assert.match(yaml, /part_id: esp32_c3_mini_1/);
  assert.match(yaml, /routing:/);
  assert.match(yaml, /net_rules:/);
  assert.match(yaml, /diff_pairs:/);
  assert.match(yaml, /explicit_traces:/);
  assert.match(yaml, /rf_antenna/);
});

test("CircuitBuilder emits all 7 Spec v2 pillars (constraints, variants, assertions, domains, bridges, outline, cutouts, zones, locked_nets)", () => {
  const yaml = new CircuitBuilder("ts-v2-full", "TS 7-Pillar Board")
    .setBoardOutline([[-45, -28], [45, -28], [45, 20], [35, 28], [-45, 28]])
    .addCutout({ id: "HV_SLOT", label: "Creepage Slot", center_mm: { x: 0, y: -20 }, width_mm: 12, height_mm: 2.5 })
    .addZone({ id: "Z_GND", net: "GND", layer: "inner1", outline: [[-40, -14], [40, -14], [40, 20], [-40, 20]], clearance_mm: 0.3 })
    .addDomain("SENSE_A", { kind: "analog", voltage_nom_v: 3.3 })
    .addDomain("DIG_OUT", { kind: "digital", voltage_nom_v: 3.3, width_bits: 1 })
    .addBridge({ id: "BR1", kind: "schmitt_comparator", from_net: "SENSE_A", to_net: "DIG_OUT", v_il_v: 0.9, v_ih_v: 2.1 })
    .setConstraints({ fab_profile: "jlcpcb_4l_standard", min_trace_width_mm: 0.15 })
    .addVariant("prod", { description: "Production SKU", dnp: ["LED_DBG"] })
    .addAssertion({ id: "drc0", kind: "drc_clean", max_errors: 0 })
    .lockNet("SENSE_A")
    .toYaml();

  for (const needle of ["outline:", "cutouts:", "zones:", "domains:", "bridges:", "constraints:", "variants:", "assertions:", "locked_nets:"]) {
    assert.ok(yaml.includes(needle), `expected ${needle} in TS YAML`);
  }
});

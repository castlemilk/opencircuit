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
  } finally {
    globalThis.fetch = origFetch;
  }
});

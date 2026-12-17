import assert from "node:assert/strict";
import test from "node:test";
import {
  CircuitBuilder,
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

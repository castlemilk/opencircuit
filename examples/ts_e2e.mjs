import { writeFileSync } from "node:fs";
import {
  AnalysisMode,
  CircuitBuilder,
  OpenCircuitClient,
  PackageFootprint,
  RenderMode,
  SolderMaskColor,
} from "../sdks/typescript/dist/index.js";

const client = new OpenCircuitClient("http://127.0.0.1:8080");

const circuit = new CircuitBuilder("ts-sdk-e2e", "TypeScript SDK PWM Indicator")
  .board({ widthMm: 86, heightMm: 54, solderMask: SolderMaskColor.COBALT })
  .addVoltageSource("V1", 12, [-30, 0])
  .addResistor("R1", 220, [0, 0], PackageFootprint.AXIAL_THT)
  .addLed("LED1", 2.2, [0.1, 0.9, 1.0], [26, 0], "TS-CYAN")
  .connect("VCC", "V1.+", "R1.1")
  .connect("ANODE", "R1.2", "LED1.A")
  .connect("GND", "V1.-", "LED1.K")
  .build();

const created = await client.createCircuit(circuit);
console.log(`[TS SDK] Created '${created.name}' (traces=${created.traces.length})`);

const sim = await client.runSimulation(
  { circuitId: created.id },
  { mode: AnalysisMode.DC_OPERATING_POINT },
);
const f = sim.frames[0];
console.log(
  `[TS SDK] DC Op: power=${f.totalPowerW.toFixed(3)}W peakTemp=${f.peakTemperatureC.toFixed(1)}°C LED1_lum=${f.componentStates["LED1"].luminance.toFixed(2)}`,
);

let streamCount = 0;
for await (const msg of client.streamSimulation(created.id, 8, 0.004)) {
  streamCount++;
  if (msg.frameIndex === 7 && msg.frame) {
    console.log(`[TS SDK] Streamed ${streamCount} frames (last t=${msg.frame.timeS.toFixed(3)}s)`);
  }
}

if (process.env.RENDER_OUT) {
  const png = await client.renderSnapshot(created.id, RenderMode.TECHNICAL_BLUEPRINT, 1024, 576);
  writeFileSync(process.env.RENDER_OUT, png);
  console.log(`[TS SDK] Saved Blueprint render (${png.byteLength} bytes) -> ${process.env.RENDER_OUT}`);
}

import { create } from "@bufbuild/protobuf";
import { createClient, type Client, type Transport } from "@connectrpc/connect";
import { createConnectTransport } from "@connectrpc/connect-web";
import { type Circuit } from "./gen/opencircuit/v1/circuit_pb.js";
import { RenderMode, RenderSettingsSchema } from "./gen/opencircuit/v1/render_pb.js";
import {
  CircuitService,
  RenderService,
  SimulationService,
  type StreamSimulationResponse,
} from "./gen/opencircuit/v1/service_pb.js";
import {
  AnalysisMode,
  SimulationConfigSchema,
  type SimulationConfig,
  type SimulationResult,
} from "./gen/opencircuit/v1/simulation_pb.js";

export class OpenCircuitClient {
  public readonly circuits: Client<typeof CircuitService>;
  public readonly simulation: Client<typeof SimulationService>;
  public readonly render: Client<typeof RenderService>;

  constructor(baseUrl = "http://127.0.0.1:8080", transport?: Transport) {
    const t =
      transport ??
      createConnectTransport({
        baseUrl,
        useBinaryFormat: true,
      });
    this.circuits = createClient(CircuitService, t);
    this.simulation = createClient(SimulationService, t);
    this.render = createClient(RenderService, t);
  }

  async createCircuit(circuit: Circuit): Promise<Circuit> {
    const res = await this.circuits.createCircuit({ circuit });
    if (!res.circuit) throw new Error("Server returned empty circuit");
    return res.circuit;
  }

  async compileYaml(yamlSource: string, persist = true) {
    return this.circuits.compileYaml({ yamlSource, persist });
  }

  async loadPreset(presetId: string): Promise<Circuit> {
    const res = await this.circuits.loadPreset({ presetId });
    if (!res.circuit) throw new Error(`Preset '${presetId}' returned empty circuit`);
    return res.circuit;
  }

  async runSimulation(
    target: { circuitId?: string; inlineCircuit?: Circuit },
    config?: Partial<SimulationConfig>,
  ): Promise<SimulationResult> {
    const cfg = create(SimulationConfigSchema, {
      mode: config?.mode ?? AnalysisMode.TRANSIENT,
      timeStepS: config?.timeStepS ?? 0.002,
      durationS: config?.durationS ?? 0.2,
      ambientTempC: config?.ambientTempC ?? 25,
      includeParasitics: config?.includeParasitics ?? true,
      includeThermal: config?.includeThermal ?? true,
      acStartHz: config?.acStartHz ?? 10,
      acStopHz: config?.acStopHz ?? 100_000,
      acPointsPerDecade: config?.acPointsPerDecade ?? 10,
    });
    const res = await this.simulation.runSimulation({
      circuitId: target.circuitId ?? "",
      inlineCircuit: target.inlineCircuit,
      config: cfg,
    });
    if (!res.result) throw new Error("Empty simulation result");
    return res.result;
  }

  streamSimulation(
    circuitId: string,
    frameCount = 60,
    timeStepS = 0.004,
  ): AsyncIterable<StreamSimulationResponse> {
    return this.simulation.streamSimulation({
      circuitId,
      frameCount,
      config: create(SimulationConfigSchema, {
        mode: AnalysisMode.TRANSIENT,
        timeStepS,
        includeParasitics: true,
        includeThermal: true,
      }),
    });
  }

  async renderSnapshot(
    circuitId: string,
    mode: RenderMode = RenderMode.STUDIO_PBR,
    widthPx = 1280,
    heightPx = 720,
  ): Promise<Uint8Array> {
    const res = await this.render.renderSnapshot({
      circuitId,
      settings: create(RenderSettingsSchema, {
        mode,
        showCurrentFlow: true,
        currentFlowIntensity: 1.1,
        showGrid: true,
        showSilkscreen: true,
        bloomIntensity: 0.9,
        exposure: 1.15,
        widthPx,
        heightPx,
      }),
    });
    return res.pngBytes;
  }
}

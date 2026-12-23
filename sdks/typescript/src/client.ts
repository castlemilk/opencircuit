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

export interface ImpedanceInput {
  topology?: "microstrip" | "stripline";
  width_mm?: number;
  spacing_mm?: number;
  dielectric_h_mm?: number;
  copper_oz?: number;
  epsilon_r?: number;
}

export interface ImpedanceResult {
  topology: string;
  width_mm: number;
  spacing_mm: number;
  dielectric_h_mm: number;
  copper_t_mm: number;
  epsilon_r: number;
  z0_ohms: number;
  z_diff_ohms: number;
  epsilon_eff: number;
  prop_delay_ps_per_mm: number;
  ampacity_10c_a: number;
}

export type ExportFormat =
  | "pdf"
  | "ibom"
  | "schematic-svg"
  | "assembly-svg"
  | "kicad-sch"
  | "kicad-pcb"
  | "spice"
  | "spice-subckt"
  | "step"
  | "ipc2581"
  | "bom"
  | "cam-zip"
  | "canonical-v2";

export interface ExportArtifactRequest {
  preset?: string;
  source?: string;
  format?: ExportFormat | string;
  filename?: string;
}

export interface ExportArtifactResult {
  bytes: Uint8Array;
  contentType: string;
  sha256: string;
  format: string;
}

export interface DiffCircuitsRequest {
  base_preset?: string;
  head_preset?: string;
  base_source?: string;
  head_source?: string;
  format?: "json" | "markdown";
}

export interface DiffCircuitsResult {
  impact_class: string;
  [key: string]: unknown;
}

export class OpenCircuitClient {
  public readonly baseUrl: string;
  public readonly circuits: Client<typeof CircuitService>;
  public readonly simulation: Client<typeof SimulationService>;
  public readonly render: Client<typeof RenderService>;

  constructor(baseUrl = "http://127.0.0.1:8080", transport?: Transport) {
    this.baseUrl = baseUrl.replace(/\/+$/, "");
    const t =
      transport ??
      createConnectTransport({
        baseUrl: this.baseUrl,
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

  /** Fetches the OpenAPI 3.1 schema from the Connect-Go REST/MCP gateway. */
  async getOpenApiSpec(): Promise<Record<string, unknown>> {
    const res = await fetch(`${this.baseUrl}/openapi.json`);
    if (!res.ok) throw new Error(`GET /openapi.json failed: HTTP ${res.status}`);
    return (await res.json()) as Record<string, unknown>;
  }

  /** Computes IPC-2141 Microstrip/Stripline impedance & IPC-2221 ampacity via REST API. */
  async calculateImpedance(input: ImpedanceInput = {}): Promise<ImpedanceResult> {
    const res = await fetch(`${this.baseUrl}/api/v1/impedance`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(input),
    });
    if (!res.ok) throw new Error(`POST /api/v1/impedance failed: HTTP ${res.status}`);
    return (await res.json()) as ImpedanceResult;
  }

  /** Exports any of the 13 production hardware formats via POST /api/v1/export with SHA-256 provenance. */
  async exportArtifact(req: ExportArtifactRequest): Promise<ExportArtifactResult> {
    const res = await fetch(`${this.baseUrl}/api/v1/export`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    });
    if (!res.ok) {
      const detail = await res.text().catch(() => "");
      throw new Error(`POST /api/v1/export failed: HTTP ${res.status}${detail ? ` (${detail})` : ""}`);
    }
    const buf = new Uint8Array(await res.arrayBuffer());
    return {
      bytes: buf,
      contentType: res.headers.get("content-type") ?? "application/octet-stream",
      sha256: res.headers.get("x-opencircuit-sha256") ?? "",
      format: res.headers.get("x-opencircuit-format") ?? String(req.format ?? "pdf"),
    };
  }

  /** Runs a Structural Hardware ECO Diff & Dual RFC-8785 Hash Impact Report via POST /api/v1/diff. */
  async diffCircuits(req: DiffCircuitsRequest): Promise<DiffCircuitsResult | string> {
    const res = await fetch(`${this.baseUrl}/api/v1/diff`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(req),
    });
    if (!res.ok) {
      const detail = await res.text().catch(() => "");
      throw new Error(`POST /api/v1/diff failed: HTTP ${res.status}${detail ? ` (${detail})` : ""}`);
    }
    if (req.format === "markdown") {
      return await res.text();
    }
    return (await res.json()) as DiffCircuitsResult;
  }

  /** Lists available Streamable HTTP MCP tools on POST /mcp. */
  async listMcpTools(): Promise<Array<{ name: string; description: string }>> {
    const res = await fetch(`${this.baseUrl}/mcp`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/list", params: {} }),
    });
    if (!res.ok) throw new Error(`POST /mcp tools/list failed: HTTP ${res.status}`);
    const body = (await res.json()) as { result?: { tools?: Array<{ name: string; description: string }> } };
    return body.result?.tools ?? [];
  }

  /** Invokes any OpenCircuit MCP tool over Streamable HTTP JSON-RPC 2.0 (POST /mcp). */
  async callMcpTool<T = unknown>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    const res = await fetch(`${this.baseUrl}/mcp`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: { name, arguments: args },
      }),
    });
    if (!res.ok) throw new Error(`POST /mcp tools/call failed: HTTP ${res.status}`);
    const body = (await res.json()) as {
      error?: { message: string };
      result?: { isError?: boolean; structuredContent?: T; content?: Array<{ text: string }> };
    };
    if (body.error) throw new Error(body.error.message);
    if (body.result?.isError) {
      throw new Error(body.result.content?.[0]?.text ?? `MCP tool '${name}' failed`);
    }
    return (body.result?.structuredContent ?? body.result) as T;
  }

  /** Fetches the machine-readable `opencircuit: v1` authoring schema & canonical YAML example via MCP. */
  async getOpenCircuitSpec(): Promise<Record<string, unknown>> {
    return this.callMcpTool<Record<string, unknown>>("get_opencircuit_spec", {});
  }

  /** Single-call compile, route, transient MNA sim, DRC/ERC & optional auto-fix via MCP. */
  async buildAndVerify(
    yamlSource: string,
    opts?: { autoFixDrc?: boolean; runSimulation?: boolean; simSteps?: number },
  ): Promise<Record<string, unknown>> {
    return this.callMcpTool<Record<string, unknown>>("build_and_verify_circuit", {
      yaml_source: yamlSource,
      auto_fix_drc: opts?.autoFixDrc ?? true,
      run_simulation: opts?.runSimulation ?? true,
      sim_steps: opts?.simSteps ?? 40,
    });
  }
}

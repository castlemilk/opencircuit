import { create } from "@bufbuild/protobuf";
import { stringify as stringifyYaml } from "yaml";
import {
  BoardConfigSchema,
  CircuitSchema,
  ColorRgbaSchema,
  ComponentKind,
  ComponentParamsSchema,
  ComponentSchema,
  NetSchema,
  PackageFootprint,
  ParasiticSpecSchema,
  PinSchema,
  SolderMaskColor,
  ThermalSpecSchema,
  Vec2Schema,
  WaveformKind,
  type Circuit,
  type Component,
} from "./gen/opencircuit/v1/circuit_pb.js";

export interface BoardOptions {
  widthMm?: number;
  heightMm?: number;
  thicknessMm?: number;
  style?: "pcb" | "breadboard" | "perfboard" | "flex_fpc";
  solderMask?: SolderMaskColor;
  layers?: number;
  gndCopperPour?: boolean;
  ambientTempC?: number;
  silkscreenTitle?: string;
}

export type CopperLayerName = "top" | "inner1" | "inner2" | "bottom";

export interface LayerSpec {
  name: CopperLayerName;
  role?: "signal" | "ground_plane" | "power_plane" | "mixed";
  copper_oz?: number;
  dielectric_mm?: number;
  net?: string;
}

export interface SourceSpec {
  kind: "dc" | "pwm" | "sine" | "square" | "pulse" | "triangle" | "clock" | "current";
  voltage?: number | string;
  amplitude?: number | string;
  current?: number | string;
  frequency?: number | string;
  duty_cycle?: number;
  offset?: number | string;
  position?: [number, number];
  label?: string;
}

export interface KeepoutSpec {
  id: string;
  label?: string;
  kind: "rf_antenna" | "copper_keepout" | "courtyard_keepout" | "mechanical" | "high_voltage";
  center_mm: { x: number; y: number };
  width_mm: number;
  height_mm: number;
}

export interface MountingHoleSpec {
  id: string;
  position_mm: { x: number; y: number };
  drill_mm?: number;
  pad_mm?: number;
  plated?: boolean;
}

export interface NoiseProbeSpec {
  id: string;
  label?: string;
  kind: "emi_radiator" | "thermal_hotspot" | "ground_bounce" | "esd_zap";
  position_mm: { x: number; y: number };
  radius_mm?: number;
  amplitude_v?: number;
  frequency_hz?: number;
  enabled?: boolean;
}

export interface NetRuleSpec {
  layer?: CopperLayerName;
  width_mm?: number;
  clearance_mm?: number;
  impedance_ohms?: number;
  max_length_mm?: number;
  class?: string;
  via_stitch?: boolean;
}

export interface DiffPairSpec {
  name: string;
  pos: string;
  neg: string;
  target_zdiff_ohms?: number;
  spacing_mm?: number;
  width_mm?: number;
  layer?: CopperLayerName;
}

export interface ExplicitTraceSpec {
  net: string;
  layer?: CopperLayerName;
  width_mm?: number;
  points: Array<[number, number]>;
}

export interface ExplicitViaSpec {
  net_name: string;
  position_mm: { x: number; y: number };
  outer_diameter_mm?: number;
  drill_diameter_mm?: number;
}

export interface BoardCutoutSpec {
  id: string;
  label?: string;
  center_mm: { x: number; y: number };
  width_mm: number;
  height_mm: number;
  plated?: boolean;
}

export interface CopperZoneSpec {
  id: string;
  net: string;
  layer?: CopperLayerName;
  outline: Array<[number, number]>;
  clearance_mm?: number;
  thermal_spokes?: boolean;
  priority?: number;
}

export interface NetDomainSpec {
  kind: "analog" | "digital" | "power" | "rf" | "mixed";
  voltage_nom_v?: number;
  width_bits?: number;
  clock_domain?: string;
  target_z0_ohms?: number;
}

export interface DomainBridgeSpec {
  id: string;
  kind: "adc_threshold" | "dac_driver" | "schmitt_comparator" | "level_shifter" | "opto_isolator";
  from_net: string;
  to_net: string;
  v_ref_v?: number;
  v_ih_v?: number;
  v_il_v?: number;
  hysteresis_v?: number;
  sample_period_ns?: number;
  isolation_kv?: number;
}

export interface BoardConstraintsSpec {
  fab_profile?: "jlcpcb_4l_standard" | "oshpark_2l" | "pcbway_hdi";
  min_trace_width_mm?: number;
  min_clearance_mm?: number;
  min_edge_clearance_mm?: number;
  power_net_min_width_mm?: number;
  min_via_drill_mm?: number;
  min_annular_ring_mm?: number;
  check_acid_traps?: boolean;
  waivers?: Array<{ code: string; target?: string; reason: string; reviewer: string }>;
}

export interface VariantSpec {
  description?: string;
  dnp?: string[];
  overrides?: Record<string, { value?: number | string; color?: string; label?: string; part_id?: string; closed?: boolean }>;
}

export interface AssertionSpec {
  id: string;
  kind: "net_voltage" | "max_temp_c" | "component_current_ma" | "led_active" | "total_power_w" | "drc_clean";
  net?: string;
  component?: string;
  target_v?: number;
  tolerance_pct?: number;
  min_v?: number;
  max_v?: number;
  max_c?: number;
  min_ma?: number;
  max_ma?: number;
  min_luminance?: number;
  max_w?: number;
  max_errors?: number;
}

export interface TestpointSpec {
  id: string;
  net: string;
  pos: [number, number];
  diameter_mm?: number;
  side?: "top" | "bottom";
  kind?: "ict_nail" | "dso_probe" | "pogo_pin" | "gnd_clip";
  label?: string;
}

export interface PvtCornerSpec {
  name: string;
  ambient_temp_c?: number;
  supply_scale?: number;
  tolerance_sigma?: number;
}

export interface DeclaredAnalysesSpec {
  corners?: PvtCornerSpec[];
  monte_carlo?: { trials?: number; seed?: number; target_net?: string; min_v?: number; max_v?: number; max_temp_c?: number };
  ac_sweep?: { start_hz?: number; stop_hz?: number; target_net: string; min_bw_hz?: number; max_peaking_db?: number };
  parametric?: { component: string; start_value: number; stop_value: number; steps?: number; target_net?: string };
}

export interface ConnectorPinSpec {
  pin: number;
  name?: string;
  net: string;
  max_current_a?: number;
}

export interface ConnectorSpec {
  id: string;
  label?: string;
  family?: "jst_xh" | "molex_micro_fit" | "pin_header" | "usb_c" | "xt60" | "terminal_block" | "sma_rf" | "custom";
  mpn?: string;
  pos: [number, number];
  rotation_deg?: number;
  side?: "top" | "bottom" | "edge";
  pins: ConnectorPinSpec[];
}

export interface WireSpec {
  id: string;
  from_connector: string;
  from_pin: number;
  to_connector: string;
  to_pin: number;
  net: string;
  awg?: number;
  color?: string;
  twisted_pair_group?: string;
}

export interface HarnessSpec {
  id: string;
  name?: string;
  length_mm?: number;
  shielded?: boolean;
  shield_net?: string;
  jacket?: string;
  wires: WireSpec[];
}

/**
 * Fluent TypeScript Circuit-as-Code Builder producing strongly typed Protobuf
 * `Circuit` messages and full `opencircuit: v1` YAML documents (with layers,
 * sources, 100-part catalog `part_id`, keepouts, noise probes, and routing rules).
 */
export class CircuitBuilder {
  private readonly circuit: Circuit;
  private boardStyle?: "pcb" | "breadboard" | "perfboard" | "flex_fpc";
  private gndCopperPour?: boolean;
  private readonly layerStackup: LayerSpec[] = [];
  private readonly sources: Record<string, SourceSpec> = {};
  private readonly catalogParts: Record<string, { part_id: string; position: [number, number]; label?: string; value?: number | string }> = {};
  private readonly keepouts: KeepoutSpec[] = [];
  private readonly mountingHoles: MountingHoleSpec[] = [];
  private readonly noiseProbes: NoiseProbeSpec[] = [];
  private routingStrategy: "octilinear" | "manhattan" = "octilinear";
  private avoidKeepouts = true;
  private readonly netRules: Record<string, NetRuleSpec> = {};
  private readonly diffPairs: DiffPairSpec[] = [];
  private readonly explicitTraces: ExplicitTraceSpec[] = [];
  private readonly explicitVias: ExplicitViaSpec[] = [];
  private readonly lockedNets: string[] = [];
  private boardOutline: Array<[number, number]> = [];
  private readonly cutouts: BoardCutoutSpec[] = [];
  private readonly zones: CopperZoneSpec[] = [];
  private readonly domains: Record<string, NetDomainSpec> = {};
  private readonly bridges: DomainBridgeSpec[] = [];
  private boardConstraints?: BoardConstraintsSpec;
  private readonly variants: Record<string, VariantSpec> = {};
  private readonly assertions: AssertionSpec[] = [];
  private readonly testpoints: TestpointSpec[] = [];
  private analyses?: DeclaredAnalysesSpec;
  private readonly connectors: ConnectorSpec[] = [];
  private readonly harnesses: HarnessSpec[] = [];

  constructor(id: string, name: string, description = "") {
    this.circuit = create(CircuitSchema, {
      id,
      name,
      description,
      revision: 1n,
      board: create(BoardConfigSchema, {
        widthMm: 92,
        heightMm: 64,
        thicknessMm: 1.6,
        solderMask: SolderMaskColor.MATTE_OBSIDIAN,
        layerCount: 4,
        ambientTempC: 25,
        silkscreenTitle: name.toUpperCase(),
      }),
      components: [],
      nets: [],
      traces: [],
      vias: [],
    });
  }

  board(opts: BoardOptions): this {
    const b = this.circuit.board!;
    if (opts.widthMm !== undefined) b.widthMm = opts.widthMm;
    if (opts.heightMm !== undefined) b.heightMm = opts.heightMm;
    if (opts.thicknessMm !== undefined) b.thicknessMm = opts.thicknessMm;
    if (opts.style !== undefined) this.boardStyle = opts.style;
    if (opts.solderMask !== undefined) b.solderMask = opts.solderMask;
    if (opts.layers !== undefined) b.layerCount = opts.layers;
    if (opts.gndCopperPour !== undefined) this.gndCopperPour = opts.gndCopperPour;
    if (opts.ambientTempC !== undefined) b.ambientTempC = opts.ambientTempC;
    if (opts.silkscreenTitle !== undefined) b.silkscreenTitle = opts.silkscreenTitle;
    return this;
  }

  addLayer(spec: LayerSpec): this {
    this.layerStackup.push({ role: "signal", copper_oz: 1.0, ...spec });
    return this;
  }

  addSource(id: string, spec: SourceSpec): this {
    this.sources[id] = { ...spec };
    return this;
  }

  addCatalogPart(id: string, partId: string, pos: [number, number], opts?: { label?: string; value?: number | string }): this {
    this.catalogParts[id] = { part_id: partId, position: pos, ...opts };
    return this;
  }

  addKeepout(spec: KeepoutSpec): this {
    this.keepouts.push({ ...spec });
    return this;
  }

  addMountingHole(spec: MountingHoleSpec): this {
    this.mountingHoles.push({ drill_mm: 3.2, pad_mm: 6.2, plated: true, ...spec });
    return this;
  }

  addNoiseProbe(spec: NoiseProbeSpec): this {
    this.noiseProbes.push({ radius_mm: 18, amplitude_v: 1.2, frequency_hz: 120000, enabled: true, ...spec });
    return this;
  }

  routing(opts: { strategy?: "octilinear" | "manhattan"; avoidKeepouts?: boolean }): this {
    if (opts.strategy) this.routingStrategy = opts.strategy;
    if (opts.avoidKeepouts !== undefined) this.avoidKeepouts = opts.avoidKeepouts;
    return this;
  }

  addNetRule(netName: string, rule: NetRuleSpec): this {
    this.netRules[netName] = { ...rule };
    return this;
  }

  addDiffPair(rule: DiffPairSpec): this {
    this.diffPairs.push({ target_zdiff_ohms: 90, spacing_mm: 0.2, width_mm: 0.3, layer: "top", ...rule });
    return this;
  }

  addExplicitTrace(spec: ExplicitTraceSpec): this {
    this.explicitTraces.push({ layer: "top", width_mm: 0.5, ...spec });
    return this;
  }

  addExplicitVia(spec: ExplicitViaSpec): this {
    this.explicitVias.push({ outer_diameter_mm: 1.0, drill_diameter_mm: 0.45, ...spec });
    return this;
  }

  lockNet(netName: string): this {
    if (!this.lockedNets.includes(netName)) this.lockedNets.push(netName);
    return this;
  }

  setBoardOutline(points: Array<[number, number]>): this {
    this.boardOutline = points.map(([x, y]) => [x, y]);
    return this;
  }

  addCutout(spec: BoardCutoutSpec): this {
    this.cutouts.push({ plated: false, ...spec });
    return this;
  }

  addZone(spec: CopperZoneSpec): this {
    this.zones.push({ layer: "top", clearance_mm: 0.25, thermal_spokes: true, priority: 0, ...spec });
    return this;
  }

  addDomain(netName: string, spec: NetDomainSpec): this {
    this.domains[netName] = { ...spec };
    return this;
  }

  addBridge(spec: DomainBridgeSpec): this {
    this.bridges.push({ ...spec });
    return this;
  }

  setConstraints(spec: BoardConstraintsSpec): this {
    this.boardConstraints = { ...spec };
    return this;
  }

  addVariant(name: string, spec: VariantSpec): this {
    this.variants[name] = { ...spec };
    return this;
  }

  addAssertion(spec: AssertionSpec): this {
    this.assertions.push({ ...spec });
    return this;
  }

  addTestpoint(spec: TestpointSpec): this {
    this.testpoints.push({ diameter_mm: 1.2, side: "top", kind: "ict_nail", ...spec });
    return this;
  }

  setAnalyses(spec: DeclaredAnalysesSpec): this {
    this.analyses = { ...spec };
    return this;
  }

  addConnector(spec: ConnectorSpec): this {
    this.connectors.push({ family: "jst_xh", side: "edge", rotation_deg: 0, ...spec });
    return this;
  }

  addHarness(spec: HarnessSpec): this {
    this.harnesses.push({ length_mm: 200, shielded: false, jacket: "PVC", ...spec });
    return this;
  }

  addVoltageSource(
    id: string,
    volts: number,
    pos: [number, number],
    opts?: { waveform?: WaveformKind; frequencyHz?: number; offsetV?: number; label?: string },
  ): this {
    this.circuit.components.push(
      create(ComponentSchema, {
        id,
        label: opts?.label ?? `${volts}V`,
        kind: ComponentKind.VOLTAGE_SOURCE,
        footprint: PackageFootprint.TERMINAL_2P,
        positionMm: create(Vec2Schema, { x: pos[0], y: pos[1] }),
        params: create(ComponentParamsSchema, {
          primaryValue: volts,
          secondaryValue: opts?.frequencyHz ?? 0,
          offsetValue: opts?.offsetV ?? 0,
          waveform: opts?.waveform ?? WaveformKind.DC,
        }),
        pins: [
          create(PinSchema, { name: "+", localPositionMm: create(Vec2Schema, { x: 0, y: -2.54 }) }),
          create(PinSchema, { name: "-", localPositionMm: create(Vec2Schema, { x: 0, y: 2.54 }) }),
        ],
      }),
    );
    return this;
  }

  addClock(id: string, volts: number, freqHz: number, dutyCycle: number, pos: [number, number]): this {
    this.circuit.components.push(
      create(ComponentSchema, {
        id,
        label: `${freqHz}Hz PWM`,
        kind: ComponentKind.CLOCK,
        footprint: PackageFootprint.TERMINAL_2P,
        positionMm: create(Vec2Schema, { x: pos[0], y: pos[1] }),
        params: create(ComponentParamsSchema, {
          primaryValue: volts,
          secondaryValue: freqHz,
          dutyCycle,
          waveform: WaveformKind.PWM,
        }),
        pins: [
          create(PinSchema, { name: "+", localPositionMm: create(Vec2Schema, { x: 0, y: -2.54 }) }),
          create(PinSchema, { name: "-", localPositionMm: create(Vec2Schema, { x: 0, y: 2.54 }) }),
        ],
      }),
    );
    return this;
  }

  addResistor(
    id: string,
    ohms: number,
    pos: [number, number],
    footprint: PackageFootprint = PackageFootprint.SMD_1206,
  ): this {
    // The engine puts the pins on the pads of the real package; these are where they end up.
    const span = footprint === PackageFootprint.AXIAL_THT ? 5.08 : 1.4625;
    this.circuit.components.push(
      create(ComponentSchema, {
        id,
        label: `${ohms}Ω`,
        kind: ComponentKind.RESISTOR,
        footprint,
        positionMm: create(Vec2Schema, { x: pos[0], y: pos[1] }),
        params: create(ComponentParamsSchema, {
          primaryValue: ohms,
          thermal: create(ThermalSpecSchema, {
            rThetaJa: 120,
            thermalCapacitance: 0.08,
            maxTempC: 125,
            ratedPowerW: 0.5,
          }),
        }),
        pins: [
          create(PinSchema, { name: "1", localPositionMm: create(Vec2Schema, { x: -span, y: 0 }) }),
          create(PinSchema, { name: "2", localPositionMm: create(Vec2Schema, { x: span, y: 0 }) }),
        ],
      }),
    );
    return this;
  }

  addCapacitor(id: string, farads: number, pos: [number, number], esrOhms = 0.15): this {
    this.circuit.components.push(
      create(ComponentSchema, {
        id,
        label: `${(farads * 1e6).toFixed(1)}µF`,
        kind: ComponentKind.CAPACITOR,
        footprint: PackageFootprint.ELECTROLYTIC_RADIAL,
        positionMm: create(Vec2Schema, { x: pos[0], y: pos[1] }),
        params: create(ComponentParamsSchema, {
          primaryValue: farads,
          parasitics: create(ParasiticSpecSchema, { esrOhms }),
        }),
        pins: [
          create(PinSchema, { name: "+", localPositionMm: create(Vec2Schema, { x: -1.75, y: 0 }) }),
          create(PinSchema, { name: "-", localPositionMm: create(Vec2Schema, { x: 1.75, y: 0 }) }),
        ],
      }),
    );
    return this;
  }

  addLed(
    id: string,
    vf: number,
    rgb: [number, number, number],
    pos: [number, number],
    label = "LED",
  ): this {
    this.circuit.components.push(
      create(ComponentSchema, {
        id,
        label,
        kind: ComponentKind.LED,
        footprint: PackageFootprint.LED_5MM,
        positionMm: create(Vec2Schema, { x: pos[0], y: pos[1] }),
        params: create(ComponentParamsSchema, {
          primaryValue: vf,
          secondaryValue: 0.02,
          emissionColor: create(ColorRgbaSchema, { r: rgb[0], g: rgb[1], b: rgb[2], a: 1 }),
        }),
        pins: [
          create(PinSchema, { name: "A", localPositionMm: create(Vec2Schema, { x: -1.27, y: 0 }) }),
          create(PinSchema, { name: "K", localPositionMm: create(Vec2Schema, { x: 1.27, y: 0 }) }),
        ],
      }),
    );
    return this;
  }

  addMosfetN(id: string, vth: number, gain: number, pos: [number, number]): this {
    this.circuit.components.push(
      create(ComponentSchema, {
        id,
        label: "N-MOS",
        kind: ComponentKind.MOSFET_N,
        footprint: PackageFootprint.TO_220,
        positionMm: create(Vec2Schema, { x: pos[0], y: pos[1] }),
        params: create(ComponentParamsSchema, {
          primaryValue: vth,
          secondaryValue: 0.05,
          gain,
        }),
        pins: [
          create(PinSchema, { name: "G", localPositionMm: create(Vec2Schema, { x: -2.54, y: 0 }) }),
          create(PinSchema, { name: "D", localPositionMm: create(Vec2Schema, { x: 0, y: 0 }) }),
          create(PinSchema, { name: "S", localPositionMm: create(Vec2Schema, { x: 2.54, y: 0 }) }),
        ],
      }),
    );
    return this;
  }

  connect(netName: string, ...endpoints: string[]): this {
    this.circuit.nets.push(
      create(NetSchema, {
        name: netName,
        connections: endpoints,
        isGround: netName.toUpperCase() === "GND" || netName === "0",
      }),
    );
    for (const ep of endpoints) {
      const [compId, pinName] = ep.split(".");
      const comp = this.circuit.components.find((c: Component) => c.id === compId);
      const pin = comp?.pins.find((p) => p.name.toLowerCase() === pinName?.toLowerCase());
      if (pin) {
        pin.netName = netName;
      }
    }
    return this;
  }

  build(): Circuit {
    return this.circuit;
  }

  /** Serializes this builder's circuit cleanly into OpenCircuit YAML v1 syntax. */
  toYaml(): string {
    const kindMap: Record<number, string> = {
      [ComponentKind.RESISTOR]: "resistor",
      [ComponentKind.CAPACITOR]: "capacitor",
      [ComponentKind.INDUCTOR]: "inductor",
      [ComponentKind.VOLTAGE_SOURCE]: "voltage_source",
      [ComponentKind.CURRENT_SOURCE]: "current_source",
      [ComponentKind.DIODE]: "diode",
      [ComponentKind.LED]: "led",
      [ComponentKind.MOSFET_N]: "mosfet_n",
      [ComponentKind.MOSFET_P]: "mosfet_p",
      [ComponentKind.BJT_NPN]: "bjt_npn",
      [ComponentKind.OP_AMP]: "op_amp",
      [ComponentKind.SWITCH]: "switch",
      [ComponentKind.CLOCK]: "clock",
    };

    const comps: Record<string, unknown> = {};
    for (const c of this.circuit.components) {
      comps[c.id] = {
        type: kindMap[c.kind] ?? "resistor",
        value: c.params?.primaryValue ?? 0,
        position: [c.positionMm?.x ?? 0, c.positionMm?.y ?? 0],
        label: c.label,
      };
    }
    for (const [id, cp] of Object.entries(this.catalogParts)) {
      comps[id] = { ...cp };
    }

    const nets: Record<string, string[]> = {};
    for (const n of this.circuit.nets) {
      nets[n.name] = [...n.connections];
    }

    const boardDoc: Record<string, unknown> = {
      width_mm: this.circuit.board?.widthMm ?? 92,
      height_mm: this.circuit.board?.heightMm ?? 64,
      layers: this.layerStackup.length > 0 ? this.layerStackup.length : (this.circuit.board?.layerCount ?? 4),
    };
    if (this.boardStyle) boardDoc.style = this.boardStyle;
    if (this.gndCopperPour !== undefined) boardDoc.gnd_copper_pour = this.gndCopperPour;
    if (this.boardOutline.length >= 3) boardDoc.outline = this.boardOutline;
    if (this.keepouts.length > 0) boardDoc.keepouts = this.keepouts;
    if (this.cutouts.length > 0) boardDoc.cutouts = this.cutouts;
    if (this.mountingHoles.length > 0) boardDoc.mounting_holes = this.mountingHoles;

    const doc: Record<string, unknown> = {
      opencircuit: "v1",
      id: this.circuit.id,
      name: this.circuit.name,
      description: this.circuit.description,
      board: boardDoc,
    };
    if (this.layerStackup.length > 0) doc.layers = this.layerStackup;
    if (this.zones.length > 0) doc.zones = this.zones;
    if (Object.keys(this.domains).length > 0) doc.domains = this.domains;
    if (this.bridges.length > 0) doc.bridges = this.bridges;
    if (Object.keys(this.sources).length > 0) doc.sources = this.sources;
    doc.components = comps;
    doc.nets = nets;

    const hasRouting =
      this.routingStrategy !== "octilinear" ||
      !this.avoidKeepouts ||
      Object.keys(this.netRules).length > 0 ||
      this.diffPairs.length > 0 ||
      this.explicitTraces.length > 0 ||
      this.explicitVias.length > 0 ||
      this.lockedNets.length > 0;
    if (hasRouting) {
      const routingDoc: Record<string, unknown> = {
        strategy: this.routingStrategy,
        avoid_keepouts: this.avoidKeepouts,
      };
      if (Object.keys(this.netRules).length > 0) routingDoc.net_rules = this.netRules;
      if (this.diffPairs.length > 0) routingDoc.diff_pairs = this.diffPairs;
      if (this.explicitTraces.length > 0) routingDoc.explicit_traces = this.explicitTraces;
      if (this.explicitVias.length > 0) routingDoc.explicit_vias = this.explicitVias;
      if (this.lockedNets.length > 0) routingDoc.locked_nets = this.lockedNets;
      doc.routing = routingDoc;
    }
    if (this.boardConstraints) doc.constraints = this.boardConstraints;
    if (Object.keys(this.variants).length > 0) doc.variants = this.variants;
    if (this.assertions.length > 0) doc.assertions = this.assertions;
    if (this.testpoints.length > 0) doc.testpoints = this.testpoints;
    if (this.analyses) doc.analyses = this.analyses;
    if (this.connectors.length > 0) doc.connectors = this.connectors;
    if (this.harnesses.length > 0) doc.harnesses = this.harnesses;
    if (this.noiseProbes.length > 0) doc.spatial_noise_probes = this.noiseProbes;

    return stringifyYaml(doc);
  }
}

export interface SystemBoardNodeSpec {
  id: string;
  name?: string;
  position_3d_mm?: [number, number, number];
  rotation_deg?: [number, number, number];
  preset_id?: string;
  circuit_yaml?: string;
  quantity?: number;
  power_w?: number;
}

export interface SystemWireLinkSpec {
  id: string;
  from_pin: number;
  to_pin: number;
  net: string;
  awg?: number;
  color?: string;
  estimated_current_a?: number;
  max_vdrop_mv?: number;
  twisted_pair_group?: string;
}

export interface SystemInterconnectSpec {
  id: string;
  name?: string;
  from_board: string;
  from_connector: string;
  to_board: string;
  to_connector: string;
  length_mm?: number;
  shielded?: boolean;
  shield_net?: string;
  jacket?: string;
  wires: SystemWireLinkSpec[];
}

export interface SystemAssertionSpec {
  id: string;
  kind: "max_wire_vdrop_mv" | "max_wire_ampacity_pct" | "max_harness_loss_mw" | "zero_interconnect_errors" | "enclosure_fit" | "max_cavity_temp_c";
  target?: string;
  limit: number;
}

export interface SystemEnclosureSpec {
  name?: string;
  inner_width_mm: number;
  inner_depth_mm: number;
  inner_height_mm: number;
  wall_thickness_mm?: number;
  min_clearance_mm?: number;
  origin_mm?: [number, number, number];
  material?: "aluminum_cnc" | "steel_sheet" | "abs_plastic" | "polycarbonate";
  airflow_cfm?: number;
  max_cavity_temp_c?: number;
  max_board_junction_c?: number;
}

/**
 * Fluent TypeScript Multi-Board System Assembly Builder (`opencircuit_system: v1` — Pillar 10).
 */
export class SystemBuilder {
  private readonly boards: SystemBoardNodeSpec[] = [];
  private readonly interconnects: SystemInterconnectSpec[] = [];
  private readonly systemAssertions: SystemAssertionSpec[] = [];
  private enclosure?: SystemEnclosureSpec;
  private ambientTempC = 25;

  constructor(
    private readonly id: string,
    private readonly name: string,
    private readonly description = "",
  ) {}

  ambientTemp(tempC: number): this {
    this.ambientTempC = tempC;
    return this;
  }

  setEnclosure(enc: SystemEnclosureSpec): this {
    this.enclosure = { wall_thickness_mm: 2.0, min_clearance_mm: 1.0, origin_mm: [0, 0, -2.0], ...enc };
    return this;
  }

  addBoard(board: SystemBoardNodeSpec): this {
    this.boards.push({ quantity: 1, ...board });
    return this;
  }

  addInterconnect(ic: SystemInterconnectSpec): this {
    this.interconnects.push({ length_mm: 300, shielded: false, jacket: "Silicone", ...ic });
    return this;
  }

  addAssertion(assertion: SystemAssertionSpec): this {
    this.systemAssertions.push({ ...assertion });
    return this;
  }

  toYaml(): string {
    const doc: Record<string, unknown> = {
      opencircuit_system: "v1",
      id: this.id,
      name: this.name,
      description: this.description,
      ambient_temp_c: this.ambientTempC,
      boards: this.boards,
      interconnects: this.interconnects,
    };
    if (this.enclosure) doc.enclosure = this.enclosure;
    if (this.systemAssertions.length > 0) doc.system_assertions = this.systemAssertions;
    return stringifyYaml(doc);
  }
}

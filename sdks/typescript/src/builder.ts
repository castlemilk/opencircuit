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
  solderMask?: SolderMaskColor;
  layers?: number;
  ambientTempC?: number;
  silkscreenTitle?: string;
}

/**
 * Fluent TypeScript Circuit-as-Code Builder producing strongly typed Protobuf
 * `Circuit` messages and human-readable OpenCircuit YAML documents.
 */
export class CircuitBuilder {
  private readonly circuit: Circuit;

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
    if (opts.solderMask !== undefined) b.solderMask = opts.solderMask;
    if (opts.layers !== undefined) b.layerCount = opts.layers;
    if (opts.ambientTempC !== undefined) b.ambientTempC = opts.ambientTempC;
    if (opts.silkscreenTitle !== undefined) b.silkscreenTitle = opts.silkscreenTitle;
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
    const span = footprint === PackageFootprint.AXIAL_THT ? 5.0 : 2.2;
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
          create(PinSchema, { name: "+", localPositionMm: create(Vec2Schema, { x: -1.8, y: 0 }) }),
          create(PinSchema, { name: "-", localPositionMm: create(Vec2Schema, { x: 1.8, y: 0 }) }),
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
          create(PinSchema, { name: "A", localPositionMm: create(Vec2Schema, { x: -1.6, y: 0 }) }),
          create(PinSchema, { name: "K", localPositionMm: create(Vec2Schema, { x: 1.6, y: 0 }) }),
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
          create(PinSchema, { name: "G", localPositionMm: create(Vec2Schema, { x: -2.54, y: 1.8 }) }),
          create(PinSchema, { name: "D", localPositionMm: create(Vec2Schema, { x: 0, y: -1.8 }) }),
          create(PinSchema, { name: "S", localPositionMm: create(Vec2Schema, { x: 2.54, y: 1.8 }) }),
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

    const nets: Record<string, string[]> = {};
    for (const n of this.circuit.nets) {
      nets[n.name] = [...n.connections];
    }

    return stringifyYaml({
      opencircuit: "v1",
      id: this.circuit.id,
      name: this.circuit.name,
      description: this.circuit.description,
      board: {
        width_mm: this.circuit.board?.widthMm ?? 92,
        height_mm: this.circuit.board?.heightMm ?? 64,
        layers: this.circuit.board?.layerCount ?? 4,
      },
      components: comps,
      nets,
    });
  }
}

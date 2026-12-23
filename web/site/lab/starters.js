// Files to start from, ways to break them, and what each part of the format is for.
import { SHOW_BOARD } from "../data/specs.js";

export const STARTERS = [
  ["lamp", "Lamp", `# A lamp, the resistor that protects it, and two tests.
opencircuit: v1
id: lamp
name: Lamp
board: { width_mm: 46, height_mm: 30, layers: 2 }
components:
  V1: { type: voltage_source, value: 5, position: [-14, 0] }
  R1: { type: resistor, value: 330R, position: [0, -6] }
  D1: { type: led, color: red, position: [13, 0], rotation: 90 }
nets:
  VCC: [V1.+, R1.1]
  LAMP: [R1.2, D1.A]
  GND: [V1.-, D1.K]
assertions:
  - id: lamp_is_lit
    kind: led_active
    component: D1
  - id: lamp_is_safe
    kind: component_current_ma
    component: D1
    max_ma: 20
`],
  ["blinker", "Blinker", `# A clock that ticks twice a second.
opencircuit: v1
id: blinker
name: Blinker
board: { width_mm: 46, height_mm: 30, layers: 2, solder_mask: cobalt }
components:
  CLK1: { type: clock, value: 5, frequency: 2, position: [-14, 0] }
  R1: { type: resistor, value: 330R, position: [0, -6] }
  D1: { type: led, color: green, position: [13, 0], rotation: 90 }
nets:
  TICK: [CLK1.+, R1.1]
  LAMP: [R1.2, D1.A]
  GND: [CLK1.-, D1.K]
assertions:
  - id: stays_cool
    kind: max_temp_c
    component: D1
    max_c: 60
`],
  ["half", "Half the voltage", `# Two equal resistors share five volts.
opencircuit: v1
id: half
name: Half the voltage
board: { width_mm: 50, height_mm: 34, layers: 2, solder_mask: emerald }
components:
  V1: { type: voltage_source, value: 5, position: [-16, 0] }
  R1: { type: resistor, value: 10k, position: [0, -9] }
  R2: { type: resistor, value: 10k, position: [2, 7], rotation: 180 }
  C1: { type: capacitor, value: 100n, position: [15, 0], rotation: 90 }
nets:
  VCC: [V1.+, R1.1]
  HALF: [R1.2, R2.1, C1.+]
  GND: [V1.-, R2.2, C1.-]
assertions:
  - id: half_of_five
    kind: net_voltage
    net: HALF
    target_v: 2.5
    tolerance_pct: 2
`],
  ["coil", "Coil driver", `# A switch that drives a coil, with a diode to catch its kick.
opencircuit: v1
id: coil-driver
name: Coil driver
board: { width_mm: 68, height_mm: 44, layers: 2, solder_mask: crimson }
sources:
  PWM1: { kind: pwm, voltage: 5, frequency: 1000, duty_cycle: 0.6, position: [-24, 7] }
components:
  V1: { type: voltage_source, value: 12, position: [-25, -9] }
  L1: { type: inductor, value: 10m, position: [-6, -14] }
  R2: { type: resistor, value: 470R, position: [12, -14], label: Coil }
  D1: { type: diode, position: [4, -3], rotation: 180 }
  Q1: { type: mosfet_n, position: [21, 5] }
  R1: { type: resistor, value: 100R, position: [-6, 12] }
nets:
  V12: [V1.+, L1.1, D1.K]
  COIL: [L1.2, R2.1]
  DRAIN: [R2.2, D1.A, Q1.D]
  PWM: [PWM1.+, R1.1]
  GATE: [R1.2, Q1.G]
  GND: [V1.-, PWM1.-, Q1.S]
assertions:
  - id: switch_stays_cool
    kind: max_temp_c
    component: Q1
    max_c: 70
`],
  ["six", "This page's board", SHOW_BOARD],
  ["empty", "Empty board", `opencircuit: v1
id: my-board
name: My board
board: { width_mm: 46, height_mm: 30, layers: 2 }
components: {}
nets: {}
`],
];

/* Each part of the format: what it holds, in a sentence, and something real to put in it. `on` gives names from the board in hand. */
const edge = ({ w, h }) => [[-w / 2 + 3, -h / 2 + 3], [w / 2 - 3, -h / 2 + 3], [w / 2 - 3, h / 2 - 3], [-w / 2 + 3, h / 2 - 3]];
export const KEYS = {
  "The board": {
    name: ["What the board is called. The only key every file must have."],
    board: ["Its size, its layers, what colour it is and what kind of board it is."],
    layers: ["What each sheet of copper is for, and which net a plane belongs to.", (on) => [{ name: "top", role: "signal" }, { name: "inner1", role: "ground_plane", net: on.ground }, { name: "inner2", role: "power_plane", net: on.supply }, { name: "bottom", role: "signal" }], , , { zones: (on) => [["ground", on.ground, "inner1"], ["power", on.supply, "inner2"]].map(([id, net, layer]) => ({ id, net, layer, outline: edge(on), clearance_mm: 0.3 })) }],
    routing: ["How traces are drawn: their angles, their widths and the ones you've locked."],
    zones: ["Areas of copper tied to one net, like a ground pour under a hot part.", (on) => [{ id: "pour", net: on.ground, layer: "bottom", outline: edge(on), clearance_mm: 0.4 }]],
    constraints: ["The rules your board house works to. Pick one, or set your own."],
  },
  "The circuit": {
    components: ["Every part, by name. A plain kind like a resistor, or one of 100 real parts."],
    nets: ["Which pins are joined. Each net is a name and a list of pins."],
    sources: ["What drives the circuit: a supply, a sine wave, pulses or a clock.", (on) => ({ [on.free("SINE")]: { kind: "sine", amplitude: 1, frequency: 1000, position: on.spot } }), , [4.8, 6.2]],
    modules: ["A circuit you can use again. It has parts and nets of its own, and ports to join it by.", () => ({ indicator: { ports: ["IN", "GND"], components: { R: { type: "resistor", value: "330R", position: [0, 0] }, LED: { type: "led", color: "green", position: [8, 0] } }, nets: { IN: ["R.1"], MID: ["R.2", "LED.A"], GND: ["LED.K"] } } })],
    uses: ["Where each copy of a module goes, and what its ports join.", (on) => ({ [on.free("LAMP")]: { module: "indicator", offset_mm: [on.spot[0] - 4, on.spot[1]], ports: { IN: on.supply, GND: on.ground } } }), "modules", [8.4, 4]],
  },
  "The proof": {
    assertions: ["Tests the board has to pass each time it is checked, kept beside the design."],
    domains: ["What each net carries: analog, digital, power or radio. Crossing from one to another needs a bridge.", (on) => ({ [on.supply]: { kind: "power", voltage_nom_v: on.volts } })],
    bridges: ["Where a signal is allowed to cross, and the levels it crosses at.", (on) => [{ id: "sense", kind: "schmitt_comparator", from_net: on.signal, to_net: on.supply, v_ih_v: 2, v_il_v: 0.8 }]],
    spatial_noise_probes: ["Noise you place on the board, to see what it reaches.", (on) => [{ id: "radio", label: "Radio nearby", kind: "emi_radiator", position_mm: { x: on.spot[0], y: on.spot[1] }, radius_mm: 12, amplitude_v: 0.4, frequency_hz: 120000 }]],
  },
  "The record": {
    opencircuit: ["The version of the format this file is written in."],
    id: ["A short name that stays the same when the title changes."],
    description: ["What the board is for, in your own words."],
    variants: ["Other builds of the same board, with parts left off or swapped.", (on) => ({ lite: { description: "Without the last part", dnp: [on.last] } })],
  },
};

/* Every kind the engine draws and runs. */
export const KINDS = { resistor: ["R", "resistor", { value: "1k" }], capacitor: ["C", "capacitor", { value: "10u" }], inductor: ["L", "inductor", { value: "10u" }], diode: ["D", "diode", {}], led: ["D", "led", { color: "green" }], mosfet_n: ["Q", "mosfet", {}], bjt_npn: ["Q", "bjt", {}], op_amp: ["U", "opamp", {}], switch: ["SW", "switch", { closed: true }], voltage_source: ["V", "source", { value: 5 }], clock: ["CLK", "clock", { value: 5, frequency: 2 }], logic_and: ["U", "gate", {}] };

export const PARTKEYS = {
  "Who it is": { part_id: "A short name to use in a board file.", mpn: "The number on the reel.", manufacturer: "Who makes it.", name: "What people call it.", category: "The shelf it sits on.", summary: "One line on what it's for.", lifecycle: "Whether it is still made.", datasheet_url: "Where its figures come from." },
  "How it behaves": { simulation: "The model the engine runs in its place, and the values it starts from.", ratings: "What it can take: volts, amps, watts and heat.", tolerances: "How far one can be from the next.", key_specs: "The figures worth printing on a parts list." },
  "What it's made of": { package: "The shape and size of its body.", pins: "Each pin, by number, name and what it does.", symbol_units: "For a chip with several of the same thing inside, which pins go with which.", pin_to_pad: "Which pad each pin lands on.", padstacks: "The exact copper under it, pad by pad." },
};
export const RECORDKEYS = { schema: "The version of the record.", circuit_id: "The board's own id.", name: "Its title.", active_variant: "Which build this is.", source_sha256: "A hash of the whole design. Move a part and it changes.", sim_semantic_sha256: "A hash of the circuit alone. It changes only when the circuit does.", board: "The board, with every length in whole nanometres.", parts: "Each part, in order, with an id that never changes.", nets: "Each net and its pins, in order.", traces: "Each trace, corner by corner.", domains: "What each net carries.", bridges: "Where signals cross.", locked_nets: "Traces the router must leave alone." };

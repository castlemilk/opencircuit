// The studio's icons. The drawings are in design/icons.js; this file says which one stands for what.
import { icon } from "./design/icons.js";
import { tone } from "./design/tokens.js";

export const COMPONENT_THUMBS = {
  resistor: "./assets/components/resistor.png",
  capacitor: "./assets/components/capacitor.png",
  inductor: "./assets/components/inductor.png",
  led: "./assets/components/led.png",
  diode: "./assets/components/diode.png",
  mosfet_n: "./assets/components/mosfet_n.png",
  mosfet_p: "./assets/components/mosfet_n.png",
  bjt_npn: "./assets/components/bjt_npn.png",
  op_amp: "./assets/components/op_amp.png",
  voltage_source: "./assets/components/voltage_source.png",
  clock: "./assets/components/clock.png",
  switch: "./assets/components/switch.png",
  logic_xor: "./assets/components/logic_xor.png",
  logic_and: "./assets/components/logic_xor.png",
  logic_or: "./assets/components/logic_xor.png",
  logic_not: "./assets/components/logic_xor.png",
  logic_nand: "./assets/components/logic_xor.png",
  subcircuit: "./assets/components/subcircuit_module.png",
};

export function componentThumbSrc(kind) {
  return COMPONENT_THUMBS[kind] || COMPONENT_THUMBS.logic_xor;
}

export const EYE_OPEN_SVG = icon("eye", { size: 15 });
export const EYE_OFF_SVG = icon("eye-off", { size: 15 });

// Copper layers show their metal; everything else is drawn in the text colour.
const LAYER_METAL = { top: "copper", inner1: "brass", inner2: "verdigris", bot: "cobalt" };
const LAYER_ICONS = { pour: "pour", comp: "parts", flow: "route", enc: "module", labels: "text", ratsnest: "nets", courtyards: "keepout", hm_thermal: "heat", hm_pdn: "scope" };
export function layerTypeIcon(key) {
  if (LAYER_METAL[key]) return `<span class="oc-metal" style="--c:var(--${LAYER_METAL[key]})"></span>`;
  return icon(LAYER_ICONS[key] || "layers", { size: 15 });
}

const DEVICE_ICONS = { resistor: "resistor", capacitor: "capacitor", inductor: "inductor", led: "led", diode: "diode", mosfet_n: "mosfet", mosfet_p: "mosfet", bjt_npn: "bjt", op_amp: "opamp", voltage_source: "source", clock: "clock", switch: "switch", logic_xor: "gate", logic_and: "gate", logic_or: "gate", logic_not: "gate", logic_nand: "gate" };
export function deviceIconSvg(kind) {
  return icon(DEVICE_ICONS[kind] || "module", { size: 15 });
}

export const NOISE_META = {
  emi_radiator: {
    label: "EMI Spot",
    full: "EMI Near-Field Emitter",
    sub: "60Hz · 2.0V",
    color: tone("caution"),
    bg: "var(--wash-1)",
    defaultAmp: 2.0,
    defaultRad: 14,
    defaultFreq: 60,
  },
  thermal_hotspot: {
    label: "Thermal",
    full: "Thermal Noise Hotspot",
    sub: "Johnson Heat",
    color: tone("fault"),
    bg: "var(--wash-1)",
    defaultAmp: 1.8,
    defaultRad: 15,
    defaultFreq: 120,
  },
  ground_bounce: {
    label: "Gnd Bounce",
    full: "Ground Bounce Emitter",
    sub: "120Hz Ripple",
    color: tone("orchid"),
    bg: "var(--wash-1)",
    defaultAmp: 2.2,
    defaultRad: 14,
    defaultFreq: 120,
  },
  esd_zap: {
    label: "ESD Arc",
    full: "ESD Arc Impulse Emitter",
    sub: "4Hz · 3.5V",
    color: tone("tin"),
    bg: "var(--wash-1)",
    defaultAmp: 3.5,
    defaultRad: 12,
    defaultFreq: 4,
  },
};

const NOISE_ICONS = { emi_radiator: "spot", thermal_hotspot: "heat", ground_bounce: "ground", esd_zap: "bolt" };
export function noiseIconSvg(kind, size = 15) {
  const m = NOISE_META[kind] || NOISE_META.emi_radiator;
  return `<span style="color:${m.color};display:inline-flex">${icon(NOISE_ICONS[kind] || "spot", { size })}</span>`;
}

// Circuit topology signature components shown as tactile micro-emblems in the Circuit Library Index
export const PRESET_SIGNATURE_PARTS = {
  mosfet_led_driver: ["mosfet_n", "led", "clock", "capacitor"],
  rlc_opamp_filter: ["inductor", "op_amp", "capacitor", "clock"],
  cmos_logic_clock: ["logic_xor", "clock", "led", "resistor"],
  thermal_stress_array: ["resistor", "mosfet_n", "voltage_source", "led"],
  buck_converter_stage: ["inductor", "mosfet_n", "diode", "capacitor"],
  bjt_amplifier_stage: ["bjt_npn", "resistor", "capacitor", "voltage_source"],
  wheatstone_sensor_bridge: ["resistor", "op_amp", "voltage_source", "led"],
  dual_rc_cascade: ["switch", "capacitor", "resistor", "clock"],
  h_bridge_switch_bench: ["switch", "mosfet_n", "led", "capacitor"],
  breadboard_logic_switches: ["switch", "logic_xor", "led", "voltage_source"],
};

// OpenCircuit Bespoke Swiss Technical Drafting Iconography & Component Asset Registry
// Uniform 1.35px monochrome strokes with subtle architectural duotone depth + verified studio hardware thumbnails.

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

export const EYE_OPEN_SVG = `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="M1.6 8s2.4-4 6.4-4 6.4 4 6.4 4-2.4 4-6.4 4-6.4-4-6.4-4z" fill="currentColor" fill-opacity="0.06"/><circle cx="8" cy="8" r="1.8"/></svg>`;

export const EYE_OFF_SVG = `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><path d="M2.2 2.2l11.6 11.6"/><path d="M6.4 4.2A6.5 6.5 0 0 1 8 4c4 0 6.4 4 6.4 4a11.4 11.4 0 0 1-2.1 2.5"/><path d="M4.3 5.5A11.3 11.3 0 0 0 1.6 8s2.4 4 6.4 4c.9 0 1.7-.2 2.5-.5"/></svg>`;

// Custom Swiss Drafting PCB Layer Icons (replaces generic dots in Left Layers tree)
export function layerTypeIcon(key) {
  switch (key) {
    case "top":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#c96f32" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><circle cx="3.2" cy="12" r="1.5" fill="#c96f32" fill-opacity="0.18"/><circle cx="12.8" cy="4" r="1.5" fill="#c96f32" fill-opacity="0.18"/><polyline points="4.5,11 7.2,8.5 7.2,5.5 11.4,4.3"/></svg>`;
    case "inner1":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#18a07a" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3.2" width="11.6" height="9.6" rx="1.4" fill="#18a07a" fill-opacity="0.14"/><line x1="4.4" y1="8" x2="11.6" y2="8"/><line x1="8" y1="5.2" x2="8" y2="10.8"/></svg>`;
    case "inner2":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#d4831a" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3.2" width="11.6" height="9.6" rx="1.4" fill="#d4831a" fill-opacity="0.14"/><polyline points="4.5,10 7.5,6 11.5,6"/></svg>`;
    case "pour":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#a65a28" stroke-width="1.3" stroke-linecap="round"><rect x="2.2" y="2.2" width="11.6" height="11.6" rx="1.6" fill="#a65a28" fill-opacity="0.10"/><circle cx="8" cy="8" r="2.1" fill="#ffffff"/><line x1="8" y1="2.2" x2="8" y2="5.9"/><line x1="8" y1="10.1" x2="8" y2="13.8"/><line x1="2.2" y1="8" x2="5.9" y2="8"/><line x1="10.1" y1="8" x2="13.8" y2="8"/></svg>`;
    case "bot":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#3672b5" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><circle cx="3.2" cy="4" r="1.5" fill="#3672b5" fill-opacity="0.18"/><circle cx="12.8" cy="12" r="1.5" fill="#3672b5" fill-opacity="0.18"/><polyline points="4.6,4.5 8.5,8 11.4,11.3" stroke-dasharray="2.1 1.6"/></svg>`;
    case "comp":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#2c2c29" stroke-width="1.3" stroke-linejoin="round"><polygon points="8,2 13.5,5.1 8,8.2 2.5,5.1" fill="#2c2c29" fill-opacity="0.09"/><polyline points="2.5,5.1 2.5,10.9 8,14 13.5,10.9 13.5,5.1"/><line x1="8" y1="8.2" x2="8" y2="14"/></svg>`;
    case "flow":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#0b84bd" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M1.8 8h8.8"/><polyline points="8.3,5.2 11.3,8 8.3,10.8"/><circle cx="13.5" cy="8" r="1.1" fill="#0b84bd" stroke="none"/></svg>`;
    case "enc":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#5f6672" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="3.2" width="11.6" height="9.6" rx="1.5" stroke-dasharray="2.4 1.6"/><line x1="5" y1="3.2" x2="5" y2="12.8" opacity="0.45"/><line x1="11" y1="3.2" x2="11" y2="12.8" opacity="0.45"/></svg>`;
    case "labels":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#dc3826" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="12" height="8" rx="1.6" fill="#dc3826" fill-opacity="0.08"/><line x1="4.8" y1="8" x2="11.2" y2="8"/><circle cx="11.2" cy="8" r="0.8" fill="#dc3826"/></svg>`;
    case "ratsnest":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#0284c7" stroke-width="1.3" stroke-linecap="round"><circle cx="3" cy="11.5" r="1.4" fill="#0284c7" stroke="none"/><circle cx="13" cy="11.5" r="1.4" fill="#0284c7" stroke="none"/><circle cx="8" cy="4" r="1.4" fill="#0284c7" stroke="none"/><path d="M3 11.5Q8 2 13 11.5" stroke-dasharray="2.2 1.6"/><line x1="3" y1="11.5" x2="8" y2="4" stroke-opacity="0.6"/></svg>`;
    case "courtyards":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#10b981" stroke-width="1.35" stroke-linecap="round"><rect x="2.2" y="3" width="11.6" height="10" rx="1.2" stroke-dasharray="2.6 1.8"/><rect x="5" y="5.6" width="6" height="4.8" rx="0.7" fill="#10b981" fill-opacity="0.16" stroke="none"/></svg>`;
    case "hm_thermal":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#ea580c" stroke-width="1.35" stroke-linecap="round"><circle cx="8" cy="8.5" r="5.2" fill="#ea580c" fill-opacity="0.15"/><circle cx="8" cy="8.5" r="2.6" fill="#dc2626" fill-opacity="0.55" stroke="none"/><path d="M8 2.2v1.8"/></svg>`;
    case "hm_pdn":
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="#0284c7" stroke-width="1.35" stroke-linecap="round"><rect x="2.2" y="2.8" width="11.6" height="10.4" rx="1.5" fill="#0284c7" fill-opacity="0.12"/><path d="M4.2 10.6L7 7.2l2.2 2 2.6-3.8"/></svg>`;
    default:
      return `<svg width="13.5" height="13.5" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><circle cx="8" cy="8" r="3"/></svg>`;
  }
}

// Bespoke Swiss Technical Drafting IEEE/IEC Component Schematic Icons (14x14)
export function deviceIconSvg(kind) {
  switch (kind) {
    case "resistor":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><line x1="1" y1="8" x2="3.2" y2="8"/><polyline points="3.2,8 4.4,4.8 6.2,11.2 8,4.8 9.8,11.2 11.6,4.8 12.8,8"/><line x1="12.8" y1="8" x2="15" y2="8"/><circle cx="1.6" cy="8" r="0.8" fill="currentColor" stroke="none"/><circle cx="14.4" cy="8" r="0.8" fill="currentColor" stroke="none"/></svg>`;
    case "capacitor":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"><line x1="1.2" y1="8" x2="6.3" y2="8"/><line x1="9.7" y1="8" x2="14.8" y2="8"/><line x1="6.3" y1="3.3" x2="6.3" y2="12.7" stroke-width="1.6"/><line x1="9.7" y1="3.3" x2="9.7" y2="12.7" stroke-width="1.6"/><circle cx="1.8" cy="8" r="0.8" fill="currentColor" stroke="none"/><circle cx="14.2" cy="8" r="0.8" fill="currentColor" stroke="none"/></svg>`;
    case "inductor":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"><path d="M1.2 10h1.6a1.8 1.8 0 0 1 3.6 0 1.8 1.8 0 0 1 3.6 0 1.8 1.8 0 0 1 3.6 0h1.2"/><line x1="3.2" y1="5.2" x2="12.8" y2="5.2" stroke-width="1" opacity="0.55"/></svg>`;
    case "led":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><line x1="1.2" y1="9" x2="4.6" y2="9"/><polygon points="4.6,5.8 4.6,12.2 10,9" fill="currentColor" fill-opacity="0.12"/><line x1="10.2" y1="5.8" x2="10.2" y2="12.2"/><line x1="10.2" y1="9" x2="14.6" y2="9"/><path d="M8.6 4.4l2.1-2.1M11 5.4l2.1-2.1" stroke-width="1.15"/></svg>`;
    case "diode":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"><line x1="1.2" y1="8" x2="4.8" y2="8"/><polygon points="4.8,4.4 4.8,11.6 10.6,8" fill="currentColor" fill-opacity="0.12"/><path d="M11.6 4.4h-1v7.2h-1"/><line x1="10.6" y1="8" x2="14.8" y2="8"/></svg>`;
    case "mosfet_n":
    case "mosfet_p":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><line x1="1.5" y1="8" x2="5.2" y2="8"/><line x1="5.5" y1="3.8" x2="5.5" y2="12.2"/><line x1="7.8" y1="3.5" x2="7.8" y2="5.6"/><line x1="7.8" y1="6.9" x2="7.8" y2="9.1"/><line x1="7.8" y1="10.4" x2="7.8" y2="12.5"/><polyline points="7.8,4.6 12.6,4.6 12.6,1.8"/><polyline points="7.8,11.4 12.6,11.4 12.6,14.2"/><line x1="8" y1="8" x2="12.6" y2="8"/></svg>`;
    case "bjt_npn":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><circle cx="8.6" cy="8" r="5.5" stroke-opacity="0.35"/><line x1="1.6" y1="8" x2="6.2" y2="8"/><line x1="6.4" y1="4.4" x2="6.4" y2="11.6" stroke-width="1.55"/><polyline points="6.5,6.4 11.4,3.4 11.4,1.6"/><polyline points="6.5,9.6 11.4,12.6 11.4,14.4"/></svg>`;
    case "op_amp":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><polygon points="3.6,2.8 3.6,13.2 13.4,8" fill="currentColor" fill-opacity="0.08"/><line x1="1.2" y1="5.8" x2="3.6" y2="5.8"/><line x1="1.2" y1="10.2" x2="3.6" y2="10.2"/><line x1="13.4" y1="8" x2="15" y2="8"/><line x1="5.2" y1="6" x2="7" y2="6" stroke-width="1.1"/><line x1="6.1" y1="5.1" x2="6.1" y2="6.9" stroke-width="1.1"/><line x1="5.2" y1="10.1" x2="7" y2="10.1" stroke-width="1.1"/></svg>`;
    case "voltage_source":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><circle cx="8" cy="8" r="5.4" fill="currentColor" fill-opacity="0.06"/><line x1="8" y1="4.9" x2="8" y2="7.5"/><line x1="6.7" y1="6.2" x2="9.3" y2="6.2"/><line x1="6.7" y1="10.4" x2="9.3" y2="10.4"/></svg>`;
    case "clock":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"><rect x="2.2" y="2.8" width="11.6" height="10.4" rx="2" fill="currentColor" fill-opacity="0.06"/><polyline points="4.3,9.6 6,9.6 6,6.4 8.5,6.4 8.5,9.6 10.6,9.6 10.6,6.4 11.8,6.4"/></svg>`;
    case "switch":
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round"><line x1="1.2" y1="9.8" x2="3.4" y2="9.8"/><line x1="12.6" y1="9.8" x2="14.8" y2="9.8"/><circle cx="4.5" cy="9.8" r="1.3" fill="currentColor" fill-opacity="0.14"/><circle cx="11.5" cy="9.8" r="1.3" fill="currentColor" fill-opacity="0.14"/><line x1="5.6" y1="8.9" x2="11.2" y2="5.1"/></svg>`;
    default:
      return `<svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><rect x="4" y="3.8" width="8" height="8.4" rx="1.4" fill="currentColor" fill-opacity="0.08"/><line x1="1.4" y1="6.2" x2="4" y2="6.2"/><line x1="1.4" y1="9.8" x2="4" y2="9.8"/><line x1="12" y1="6.2" x2="14.6" y2="6.2"/><line x1="12" y1="9.8" x2="14.6" y2="9.8"/><circle cx="6.1" cy="5.9" r="0.7" fill="#dc3826" stroke="none"/></svg>`;
  }
}

export const NOISE_META = {
  emi_radiator: {
    label: "EMI Spot",
    full: "EMI Near-Field Emitter",
    sub: "60Hz · 2.0V",
    color: "#ea580c",
    bg: "rgba(234, 88, 12, 0.10)",
    defaultAmp: 2.0,
    defaultRad: 14,
    defaultFreq: 60,
  },
  thermal_hotspot: {
    label: "Thermal",
    full: "Thermal Noise Hotspot",
    sub: "Johnson Heat",
    color: "#dc2626",
    bg: "rgba(220, 38, 38, 0.10)",
    defaultAmp: 1.8,
    defaultRad: 15,
    defaultFreq: 120,
  },
  ground_bounce: {
    label: "Gnd Bounce",
    full: "Ground Bounce Emitter",
    sub: "120Hz Ripple",
    color: "#9333ea",
    bg: "rgba(147, 51, 234, 0.10)",
    defaultAmp: 2.2,
    defaultRad: 14,
    defaultFreq: 120,
  },
  esd_zap: {
    label: "ESD Arc",
    full: "ESD Arc Impulse Emitter",
    sub: "4Hz · 3.5V",
    color: "#0891b2",
    bg: "rgba(8, 145, 178, 0.10)",
    defaultAmp: 3.5,
    defaultRad: 12,
    defaultFreq: 4,
  },
};

export function noiseIconSvg(kind, size = 14) {
  const m = NOISE_META[kind] || NOISE_META.emi_radiator;
  const c = m.color;
  switch (kind) {
    case "thermal_hotspot":
      return `<svg width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="${c}" stroke-width="1.4" stroke-linecap="round"><path d="M8.5 1.8C8.5 4.8 5.2 6.2 5.2 9.4a3.3 3.3 0 0 0 6.6 0c0-2-1.4-3.3-1.4-5.2" fill="${c}" fill-opacity="0.14"/><circle cx="8.5" cy="10.2" r="1.2" fill="${c}" stroke="none"/></svg>`;
    case "ground_bounce":
      return `<svg width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="${c}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="1.8,8.5 4.2,8.5 5.6,4.2 7.4,12 9.2,5.6 10.8,9.8 12.2,8.5 14.2,8.5"/><line x1="4" y1="13.8" x2="12" y2="13.8" stroke-opacity="0.45"/></svg>`;
    case "esd_zap":
      return `<svg width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="${c}" stroke-width="1.45" stroke-linejoin="round"><polygon points="9.2,1.6 3.8,8.8 8.0,8.8 6.8,14.4 12.2,7.2 8.0,7.2" fill="${c}" fill-opacity="0.16"/></svg>`;
    default:
      return `<svg width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="${c}" stroke-width="1.35"><circle cx="8" cy="8" r="1.7" fill="${c}" stroke="none"/><circle cx="8" cy="8" r="4.2" stroke-dasharray="2.4 1.6"/><circle cx="8" cy="8" r="6.5" stroke-dasharray="2.8 2.1" stroke-opacity="0.72"/></svg>`;
  }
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

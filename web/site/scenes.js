// The air sensor board as it is, moved about, and broken three ways. Each takes the file's text and gives back a file.
const MOVED = {V1: [-29, -8, 0], C1: [-21, 6, 90], U2: [-14, 9, 0], C2: [-7, 6, 90], U1: [8, 11, 180], U3: [-14, -14, 0], R1: [-6, -10, 90], R2: [-2, -10, 90], C3: [-22, -18, 90], R3: [20, 0, 90], C4: [24, 1, 90], S1: [25, 11, 90], R4: [12, -14, 0], D1: [24, -14, 180]};
const drawn = (net, points) => (t) => `${t}routing:\n  explicit_traces:\n    - { net: ${net}, layer: top, width_mm: 0.3, points: ${points} }\n`;

export const SCENES = {
  air: (t) => t,
  moved: (t) => t.replace(/^( {2}(\w+): \{.*?position: )\[[^\]]*\](?:, rotation: \d+)?/gm, (all, head, id) => (MOVED[id] ? `${head}[${MOVED[id][0]}, ${MOVED[id][1]}], rotation: ${MOVED[id][2]}` : all)),
  // A trace someone drew by hand and stopped too soon.
  open: drawn("GLOW", "[[20.83, 12], [25, 12]]"),
  // One that runs straight on, across the lamp's other pad.
  short: drawn("GLOW", "[[20.83, 12], [29.5, 12]]"),
  // A light sensor whose maker gives no pad sizes.
  blank: (t) => t.replace("part_id: bme280", "part_id: bh1750").replace("U3.VDD, U3.VDDIO, U3.CSB", "U3.1").replace("U3.GND, U3.SDO", "U3.2").replace("U3.SDI, ", "").replace("U3.SCK, ", ""),
};

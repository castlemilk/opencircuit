// OpenCircuit icons. One 16 px grid, one 1.5 px line, square ends, and only the angles copper is drawn at: 0, 45 and 90.
// A filled dot is always a pad or a connection. `s` is stroked, `f` is filled.
const dot = (x, y, r = 1.5) => `M${x - r} ${y}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0z`;

export const ICONS = {
  // tools
  select: { s: "M3.5 2.5v10l3-3h4.5zM7.5 9.5l3 4" },
  move: { s: "M8 2v12M2 8h12M6 4l2-2 2 2M6 12l2 2 2-2M4 6L2 8l2 2M12 6l2 2-2 2" },
  route: { s: "M4 12h2l4-8h2", f: dot(3, 12) + dot(13, 4) },
  via: { s: "M8 2.5L11.9 4.1 13.5 8l-1.6 3.9L8 13.5l-3.9-1.6L2.5 8l1.6-3.9z", f: dot(8, 8, 2) },
  pour: { s: "M5 2.5h8.5v11h-11V5zM6 13l7-7M3 11l7.5-7.5", },
  keepout: { s: "M5 2.5h6L13.5 5v6L11 13.5H5L2.5 11V5zM4 12l8-8" },
  measure: { s: "M2.5 5.5h11v5h-11zM5.5 5.5v2M8 5.5V8M10.5 5.5v2" },
  probe: { s: "M9.5 2.5l4 4-6 6H3.5v-4zM3.5 12.5L2 14M8 5l3 3" },
  text: { s: "M3.5 5V3.5h9V5M8 3.5v9M6 12.5h4" },
  fit: { s: "M2.5 6V2.5H6M10 2.5h3.5V6M13.5 10v3.5H10M6 13.5H2.5V10", f: "M6 6h4v4H6z" },
  grid: { s: "M2.5 2.5h11v11h-11zM6.2 2.5v11M9.8 2.5v11M2.5 6.2h11M2.5 9.8h11" },
  align: { s: "M2.5 2v12M5.5 5h8M5.5 11h5" },
  rotate: { s: "M12.5 8v3L10 13.5H6L3.5 11V6.5L6 4h5M9 1.8L11.2 4 9 6.2" },
  // run
  play: { f: "M4.5 2.5L13 8l-8.5 5.5z" },
  pause: { f: "M4 3h3v10H4zM9 3h3v10H9z" },
  step: { f: "M3 3l7 5-7 5zM11 3h2v10h-2z" },
  reset: { s: "M3.5 8v2.5L6 13h4l2.5-2.5v-5L10 3H4M6 1L4 3l2 2" },
  scope: { s: "M1.5 10.5h3v-6h3.5v6h3.5v-6h3" },
  heat: { s: "M4.5 13.5v-3L7 8 4.5 5.5v-3M9.5 13.5v-3L12 8 9.5 5.5v-3" },
  bolt: { f: "M9.5 1L3.5 9H7l-1 6 6.5-8.5H8.8z" },
  spot: { s: "M5.2 1.5h5.6l3.7 3.7v5.6l-3.7 3.7H5.2l-3.7-3.7V5.2zM6.5 4.8h3l1.7 1.7v3l-1.7 1.7h-3L4.8 9.5v-3z", f: dot(8, 8, 1.2) },
  noise: { s: "M1.5 8h2l1.5-4 2 8 2-8 2 8 1.5-4h2" },
  check: { s: "M2.5 8.5l3.5 3.5 7.5-7.5" },
  fault: { s: "M5.5 2.5h5L13.5 5.5v5L10.5 13.5h-5L2.5 10.5v-5zM8 5v3.5", f: "M7.2 10h1.6v1.6H7.2z" },
  // views
  board: { s: "M2 6l6-3 6 3-6 3zM2 10l6 3 6-3" },
  schematic: { s: "M1.5 8h3M11.5 8h3M4.5 5h7v6h-7z", f: "M4.5 5H7L4.5 7.5z" },
  layers: { s: "M8 2l6 3-6 3-6-3zM2 8l6 3 6-3M2 11l6 3 6-3" },
  parts: { s: "M4.5 4.5h7v7h-7zM2 6.5h2.5M2 9.5h2.5M11.5 6.5H14M11.5 9.5H14M6.5 2v2.5M9.5 2v2.5M6.5 11.5V14M9.5 11.5V14" },
  nets: { s: "M4 4h3v8h5M7 8h5", f: dot(3, 4) + dot(13, 8) + dot(13, 12) },
  eye: { s: "M1.5 8L5 4.5h6L14.5 8 11 11.5H5z", f: dot(8, 8, 1.7) },
  "eye-off": { s: "M1.5 8L5 4.5h6L14.5 8 11 11.5H5zM3 13L13 3" },
  lock: { s: "M3.5 7.5h9v6h-9zM5.5 7.5v-3l2-2h1l2 2v3" },
  unlock: { s: "M3.5 7.5h9v6h-9zM5.5 7.5v-3l2-2h1l2 2" },
  "left-side": { s: "M2.5 2.5h11v11h-11zM6.5 2.5v11", f: "M3 3h3v10H3z" },
  "right-side": { s: "M2.5 2.5h11v11h-11zM9.5 2.5v11", f: "M10 3h3v10h-3z" },
  split: { s: "M2.5 2.5h11v11h-11zM8 2.5v11" },
  orbit: { s: "M4.5 5.5h7l3 2.5-3 2.5h-7L1.5 8zM8 1.5v2.8M8 11.7v2.8", f: dot(8, 8) },
  stipple: { f: "M2 2h2.4v2.4H2zM6.8 2h2.4v2.4H6.8zM11.6 2H14v2.4h-2.4zM2 6.8h2.4v2.4H2zM6.8 6.8h2.4v2.4H6.8zM11.6 6.8H14v2.4h-2.4zM2 11.6h2.4V14H2zM6.8 11.6h2.4V14H6.8zM11.6 11.6H14V14h-2.4z" },
  sun: { s: "M6 5h4l1 1v4l-1 1H6l-1-1V6zM8 1v2M8 13v2M1 8h2M13 8h2" },
  drawing: { s: "M5 2.5h8.5v11h-11V5zM2.5 6.5h11M6.5 2.5v11", f: "M9 9h2v2H9z" },
  // places
  home: { s: "M2.5 7.5L8 2.5l5.5 5v6h-11zM6.5 13.5v-4h3v4" },
  history: { s: "M3.5 5.5L6 3h4l3 3v4l-3 3H6l-2.5-2.5M2 3.5v2.5h2.5M8 5.5V8l2 2" },
  bell: { s: "M4 11.5V6l2-2.5h4L12 6v5.5zM2.5 11.5h11M7 14h2" },
  branch: { s: "M4.5 5v6M11.5 5v1.5L9 9H4.5", f: dot(4.5, 3.5) + dot(4.5, 12.5) + dot(11.5, 3.5) },
  dots: { f: dot(3, 8, 1.3) + dot(8, 8, 1.3) + dot(13, 8, 1.3) },
  filter: { s: "M2.5 4h11M4.5 8h7M6.5 12h3" },
  sort: { s: "M5 3v10M2.5 10.5L5 13l2.5-2.5M11 13V3M8.5 5.5L11 3l2.5 2.5" },
  star: { s: "M8 2l1.8 4H14l-3.2 3 1.2 4.5L8 11l-4 2.5L5.2 9 2 6h4.2z" },
  person: { s: "M6 2.5h4l1 1v3l-1 1H6l-1-1v-3zM3 13.5v-2l1.5-1.5h7L13 11.5v2" },
  comment: { s: "M4.5 2.5h9v8H7l-3 3v-3H2.5v-6z" },
  dock: { s: "M2.5 2.5h11v11h-11zM2.5 9.5h11", f: "M3 10h10v3H3z" },
  float: { s: "M5.5 2.5h8v8h-8zM5.5 5.5h-3v8h8v-3" },
  link: { s: "M7 4.5L9 2.5h2.5l2 2V7l-2 2M9 11.5l-2 2H4.5l-2-2V9l2-2M6 10l4-4" },
  spark: { s: "M8 1.5v4M8 10.5v4M1.5 8h4M10.5 8h4M3.5 3.5l2 2M10.5 10.5l2 2M12.5 3.5l-2 2M5.5 10.5l-2 2" },
  package: { s: "M2.5 5L8 2.5 13.5 5v6L8 13.5 2.5 11zM2.5 5L8 7.5 13.5 5M8 7.5v6" },
  tag: { s: "M2.5 5l2.5-2.5h8.5v8.5H5L2.5 8.5z", f: dot(6, 6, 1.2) },
  keyboard: { s: "M1.5 4h13v8h-13zM5 9.5h6M4 6.5h1M7.5 6.5h1M11 6.5h1" },
  send: { s: "M8 13.5v-11M3.5 7L8 2.5 12.5 7" },
  // boards
  pcb: { s: "M5 2.5h8.5v11h-11V5zM5.5 10.5h2l3-5", f: dot(5, 10.5, 1.3) + dot(11, 5, 1.3) },
  breadboard: { s: "M1.5 3h13v10h-13zM1.5 8h13", f: "M4 4.8h1.5v1.5H4zM7.2 4.8h1.5v1.5H7.2zM10.5 4.8H12v1.5h-1.5zM4 9.7h1.5v1.5H4zM7.2 9.7h1.5v1.5H7.2zM10.5 9.7H12v1.5h-1.5z" },
  perfboard: { s: "M2.5 2.5h11v11h-11z", f: dot(5.6, 5.6, 1.1) + dot(10.4, 5.6, 1.1) + dot(5.6, 10.4, 1.1) + dot(10.4, 10.4, 1.1) },
  flex: { s: "M1.5 10.5h3l3-5h1l3 5h3M1.5 13.5h4l2-3h1l2 3h4" },
  // app
  search: { s: "M5.2 2.5h3.6L11.5 5.2v3.6L8.8 11.5H5.2L2.5 8.8V5.2zM10.2 10.2l3.8 3.8" },
  settings: { s: "M2 4.5h6M12 4.5h2M2 11.5h2M8 11.5h6M8 2.8h4v3.4H8zM4 9.8h4v3.4H4z" },
  close: { s: "M3.5 3.5l9 9M12.5 3.5l-9 9" },
  plus: { s: "M8 2.5v11M2.5 8h11" },
  minus: { s: "M2.5 8h11" },
  more: { f: "M2.2 7.2h1.8V9H2.2zM7.1 7.2h1.8V9H7.1zM12 7.2h1.8V9H12z" },
  down: { s: "M4 6l4 4 4-4" },
  right: { s: "M6 4l4 4-4 4" },
  left: { s: "M10 3L5 8l5 5" },
  undo: { s: "M5.5 3L2.5 6l3 3M2.5 6h8L13 8.5V13" },
  redo: { s: "M10.5 3l3 3-3 3M13.5 6h-8L3 8.5V13" },
  copy: { s: "M5.5 5.5h8v8h-8zM3.5 10.5h-1v-8h8v1" },
  file: { s: "M6 2.5h7.5v11h-11V6zM5.5 8h5M5.5 10.8h5" },
  folder: { s: "M2.5 13.5v-10H7l1.5 2h5v8z" },
  import: { s: "M8 2v8M5 7l3 3 3-3M2.5 10.5v3h11v-3" },
  export: { s: "M8 10V2M5 5l3-3 3 3M2.5 10.5v3h11v-3" },
  code: { s: "M5 4L1.5 8 5 12M11 4l3.5 4L11 12M9 3L7 13" },
  agent: { s: "M4 2.5h9.5v8H8L5 13.5v-3H2.5V4zM6 6.5h4" },
  share: { s: "M4 8h3l3-4h1.5M7 8l3 4h1.5", f: dot(3, 8) + dot(13, 4) + dot(13, 12) },
  // parts
  resistor: { s: "M1 8h2.5M12.5 8H15M3.5 5.5h9v5h-9z" },
  capacitor: { s: "M1 8h5.5M9.5 8H15M6.5 3v10M9.5 3v10" },
  inductor: { s: "M1 9.5h2V6h2.5v3.5H8V6h2.5v3.5H13V6M13 9.5h2" },
  diode: { s: "M1 8h4M11 8h4M5 3.5v9L11 8zM11 3.5v9" },
  led: { s: "M1 10h4M11 10h4M5 6v8l6-4zM11 6v8M9 4.5L11.5 2M12 5.5L14.5 3" },
  mosfet: { s: "M1.5 8H5M5 4v8M7.5 3v10M7.5 5h4V2M7.5 11h4v3M7.5 8h4v3" },
  bjt: { s: "M1.5 8H6M6 3.5v9M6 6.5L11 3V1.5M6 9.5l5 3.5v1.5" },
  opamp: { s: "M4 2.5v11L13 8zM1 5.5h3M1 10.5h3M13 8h2M5.5 5.5h2M5.5 10.5h2M6.5 9.5v2" },
  source: { s: "M8 1v2.5M8 12.5V15M5.5 3.5h5l2 2v5l-2 2h-5l-2-2v-5zM8 5.2v2.4M6.8 6.4h2.4M6.8 10h2.4" },
  clock: { s: "M2.5 2.5h11v11h-11zM4.5 10H6V6h2.5v4H11V6h.8" },
  switch: { s: "M1 10h3M12 10h3M4.5 9.5L11 5", f: dot(4.4, 10) + dot(11.6, 10) },
  gate: { s: "M3.5 3.5H8L12 8l-4 4.5H3.5zM1 6h2.5M1 10h2.5M12 8h3" },
  module: { s: "M5 2.5h8.5v11h-11V5zM5.5 6h5M5.5 8.5h5M5.5 11H8" },
  ground: { s: "M8 2v6M2.5 8h11M4.8 10.8h6.4M7 13.5h2" },
};

// The mark, as drawn in assets/brand. Pages that carry it inline use this same drawing; design-tokens.mjs --check compares them.
export const MARK = `<path d="M58 24.5V21.2L42.8 6H21.2L6 21.2v21.6L21.2 58h21.6L58 42.8v-3.3h-8L39.5 50h-15L14 39.5v-15L24.5 14h15L50 24.5z"/><circle cx="54" cy="32" r="5.6"/>`;
export const mark = (size = 22) => `<svg width="${size}" height="${size}" viewBox="3 4 60 56" fill="currentColor" aria-hidden="true">${MARK}</svg>`;

export const ICON_NAMES = Object.keys(ICONS);

/** An inline SVG string. It takes the colour of the text around it. Pass a label only when no words sit beside it. */
export function icon(name, { size = 16, label = "", cls = "" } = {}) {
  const i = ICONS[name];
  if (!i) return "";
  const say = label ? `role="img" aria-label="${label.replace(/"/g, "&quot;")}"` : 'aria-hidden="true"';
  return `<svg class="oc-i${cls ? " " + cls : ""}" width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" ${say}>${i.s ? `<path d="${i.s}" stroke="currentColor" stroke-width="1.5" stroke-miterlimit="10"/>` : ""}${i.f ? `<path d="${i.f}" fill="currentColor"/>` : ""}</svg>`;
}

// A board from above, drawn from what the engine built. Parts, pads and the board's corner can be picked up.
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]), n = (v) => +(+v).toFixed(2);
const at = (p) => (Array.isArray(p) ? p : [p.x, p.y]), line = (ps, shut) => ps.map((p, i) => { const [x, y] = at(p); return `${i ? "L" : "M"}${n(x)} ${n(y)}`; }).join("") + (shut ? "Z" : "");
const rgb = (c) => (c ? `rgb(${[c.r, c.g, c.b].map((v) => Math.round(Math.sqrt(Math.max(0, v)) * 255)).join(" ")})` : "var(--light)"); // not-look: the light a real lamp gives off, from the file

/** The pads the engine laid down, by part and then by pin. Pads no pin uses keep their number. */
const sorted = (list) => { const all = new Map(); for (const q of list || []) { const [, id, , pin] = q[0].match(/^([^. ]+)(\.| )?(.*)$/); all.has(id) || all.set(id, new Map()); all.get(id).set(pin, q); } return all; };
/** A chip's body sits just inside its outer pads. */
function chip(P, c) {
  const a = (-(c.rotation_deg || 0) * Math.PI) / 180, [cx, cy] = at(c.position_mm), L = [...P.values()].map((q) => { const x = q[2] - cx, y = q[3] - cy, t = ((q[7] - (c.rotation_deg || 0)) * Math.PI) / 180, k = Math.abs(Math.cos(t)) > 0.7; return [Math.abs(x * Math.cos(a) - y * Math.sin(a)), Math.abs(x * Math.sin(a) + y * Math.cos(a)), (k ? q[4] : q[5]) / 2, (k ? q[5] : q[4]) / 2]; });
  const X = Math.max(...L.map((q) => q[0] + q[2])), Y = Math.max(...L.map((q) => q[1] + q[3])), side = L.filter((q) => q[0] + q[2] > X - 0.05), end = L.filter((q) => q[1] + q[3] > Y - 0.05), wide = side.some((q) => q[2] > q[3] * 1.15), tall = end.some((q) => q[3] > q[2] * 1.15);
  return [wide ? Math.min(...side.map((q) => q[0] - q[2])) + 0.3 : X + 0.2, tall ? Math.min(...end.map((q) => q[1] - q[3])) + 0.3 : Y + 0.2, X, Y];
}

function body(c, P) {
  const p = c.pins.map((q) => at(q.local_position_mm)), f = c.footprint || "", X = p.map((q) => q[0]), Y = p.map((q) => q[1]);
  const w = Math.max(...X, 0) - Math.min(...X, 0), h = Math.max(...Y, 0) - Math.min(...Y, 0), box = (a, b, cut = 0) => `<path class="b" d="M${-a / 2 + cut} ${-b / 2}H${a / 2}V${b / 2}H${-a / 2}V${-b / 2 + cut}Z"/>`;
  if (c.kind === "led") { const r = f === "led_smd" ? 1.5 : 2.5; return [`<circle class="b" r="${r + 0.5}"/><circle class="lens" r="${r}" fill="${rgb(c.params?.emission_color)}"/>`, r + 0.6, r + 0.6, true]; }
  if (/^terminal/.test(f)) return [`${box(7.4, h + 5.4)}${p.map(([x, y]) => `<circle class="screw" cx="${x}" cy="${y}" r="1.75"/><path class="slot" d="M${x - 1.1} ${y - 1.1}L${x + 1.1} ${y + 1.1}"/>`).join("")}`, 3.7, (h + 5.4) / 2, true];
  if (f === "electrolytic_radial") return [`<circle class="b" r="${w / 2 + 1.7}"/><path class="mark" d="M${w / 2 + 0.2} -1.8V1.8"/>`, w / 2 + 1.7, w / 2 + 1.7, true];
  if (f === "inductor_shielded") return [`${box(w + 1.4, w + 1.4, 1.4)}<circle class="mark" r="${w / 2 - 0.6}"/>`, w / 2 + 0.7, w / 2 + 0.7];
  if (p.length === 2 && h < 1) return [`${box(Math.max(1.2, w - 1.1), f.includes("1206") ? 2.3 : 1.5)}`, w / 2 + 0.9, 1.4];
  if (p.length === 2 && w < 1) return [box(2.3, h - 1.1), 1.4, h / 2 + 0.9];
  if (P?.size > 2 && f !== "to220") { const [bx, by, X, Y] = chip(P, c); return [box(2 * bx, 2 * by, Math.min(0.9, bx / 3)), X, Y]; }
  const a = f === "to220" ? 9 : Math.max(3, w - 1.2), b = f === "to220" ? 5.8 : Math.max(3, h - 1.2);
  return [box(a, b, Math.min(1, a / 5)), Math.max(a, w + 1.4) / 2, Math.max(b, h + 1.4) / 2, f === "to220"];
}
export const size = (c, P) => { const [, x, y] = body(c, P); return Math.abs(Math.sin(((c.rotation_deg || 0) * Math.PI) / 180)) > 0.7 ? [y, x] : [x, y]; };

// Half the room each package needs around it, as the rule check counts it (component_courtyard_half in the engine).
const COURT = { smd0603: [2.4, 1.8], smd0805: [3, 2.2], smd1206: [3.8, 2.6], axial_tht: [6.6, 3], electrolytic_radial: [4.6, 4.6], led5mm: [3.8, 3.8], led_smd: [2.8, 2.4], sot23: [3.2, 2.8], to220: [6.2, 4.4], soic8: [5.2, 4.6], dip8: [6.2, 4.8], qfp32: [7.2, 7.2], terminal2_p: [4.8, 6.2], terminal2p: [4.8, 6.2], inductor_shielded: [5.6, 5.6] };
export const court = (c) => { const [w, h] = COURT[c.footprint] || [5.2, 4.6], r = Math.abs((((c.rotation_deg || 0) % 180) + 180) % 180 - 90); return r < 45 ? [h, w] : [w, h]; };

export function frame(b, room = 5) { return [-b.width_mm / 2 - room, -b.height_mm / 2 - room, b.width_mm + 2 * room, b.height_mm + 2 * room + 3.4]; }

export function draw(circuit, run, { pads: laid = [], sel = "", from = "", faults = new Set(), near = new Set() } = {}) {
  const b = circuit.board, W = b.width_mm, H = b.height_mm, last = run?.last || {}, flows = Object.fromEntries((last.trace_flows || []).map((t) => [t.net_name, Math.abs(t.current_a)]));
  const edge = b.outline?.length > 2 ? line(b.outline, true) : `M${-W / 2 + 1} ${-H / 2}H${W / 2 - 1}L${W / 2} ${-H / 2 + 1}V${H / 2 - 1}L${W / 2 - 1} ${H / 2}H${-W / 2 + 1}L${-W / 2} ${H / 2 - 1}V${-H / 2 + 1}Z`;
  const grid = b.style === "breadboard" || b.style === "perfboard", tone = b.style === "pcb" ? `var(--mask-${String(b.solder_mask || "matte_obsidian").replaceAll("_", "-")})` : b.style === "flex_fpc" ? "var(--mask-amber-polyimide)" : b.style === "breadboard" ? "var(--mask-arctic-white)" : "var(--mask-amber-polyimide)";
  const crowd = circuit.components.length > 30, order = { bottom: 0, inner2: 1, inner1: 2, top: 3 }, real = sorted(laid), pads = [], parts = [], names = [];
  for (const c of circuit.components) {
    const P = real.get(c.id), [shape, hx, hy, over] = body(c, P), [x, y] = at(c.position_mm), st = last.component_states?.[c.id] || {}, a = ((c.rotation_deg || 0) * Math.PI) / 180, cos = Math.cos(a), sin = Math.sin(a);
    const [sx, sy] = size(c, P), many = c.pins.length > 8, lamp = c.kind === "led";
    const shaped = (q) => { const [, , , , w, h, r, turn, drill] = q; return `<rect class="cu" x="${n(-w / 2)}" y="${n(-h / 2)}" width="${n(w)}" height="${n(h)}" rx="${n(Math.min(r, w / 2, h / 2))}" transform="rotate(${n(turn)})"/>${drill ? `<circle class="hole" r="${n(drill / 2)}"/>` : ""}`; }, used = new Set(c.pins.map((p) => p.name));
    const spare = P ? [...P].filter(([k]) => !used.has(k)).map(([, q]) => `<g class="pad spare" data-of="${esc(c.id)}" transform="translate(${n(q[2])} ${n(q[3])})"><title>${esc(q[0])}${q[1] ? `, on ${esc(q[1])}` : ""}</title>${shaped(q)}</g>`).join("") : "";
    const pin = spare + c.pins.map((p, i) => { const [px, py] = at(p.local_position_mm), own = P?.get(p.name), qx = own ? n(own[2]) : n(x + px * cos - py * sin), qy = own ? n(own[3]) : n(y + px * sin + py * cos), id = `${c.id}.${p.name}`, small = c.pins.length > 2 && !/to220|terminal/.test(c.footprint); return `<g class="pad${p.net_name ? "" : " open"}${from === id ? " from" : ""}" data-of="${esc(c.id)}" data-pad="${esc(id)}" data-net="${esc(p.net_name)}" transform="translate(${qx} ${qy})"><title>${esc(id)}${p.net_name ? `, on ${esc(p.net_name)}` : ", not joined to anything"}</title><circle class="hit" r="${many ? 0.5 : small ? 0.8 : 1.7}"/>${own ? shaped(own) : /terminal|to220|radial|led5mm|axial|dip/.test(c.footprint) ? `<circle class="cu" r="1.15"/><circle class="hole" r=".5"/>` : `<rect class="cu" x="${small ? -0.7 : -0.8}" y="${small ? -0.55 : -1.05}" width="${small ? 1.4 : 1.6}" height="${small ? 1.1 : 2.1}" transform="rotate(${n(c.rotation_deg || 0)})"/>`}</g>`; }).join("");
    const cls = `part${lamp ? " lamp" : ""}${sel === c.id ? " on" : ""}${faults.has(c.id) ? " bad" : near.has(c.id) ? " near" : ""}`;
    const g = `<g class="${cls}" data-part="${esc(c.id)}" tabindex="0" role="button" aria-label="${esc(`${c.id}, ${c.label || c.kind}`)}" ${lamp ? `style="--lamp:${rgb(c.params?.emission_color)};--lum:${n(Math.min(1, (st.luminance || 0) * 1.5))}"` : ""}>${lamp ? `<circle class="glow" fill="url(#lab-glow-${esc(c.id)})" cx="${n(x)}" cy="${n(y)}" r="15"/>` : ""}<g transform="translate(${n(x)} ${n(y)}) rotate(${n(c.rotation_deg || 0)})">${shape}</g><rect class="grab" x="${n(x - sx)}" y="${n(y - sy)}" width="${n(2 * sx)}" height="${n(2 * sy)}"/></g>`;
    (over ? parts : pads).push(over ? pin + g : g + pin); if (!crowd || lamp || sel === c.id || faults.has(c.id) || !c.id.includes("_")) names.push(`<text x="${n(x)}" y="${n(y + (sy < 2.6 ? -sy - 0.9 : sy + 2.3))}">${esc(c.id)}</text>`);
  }
  const hole = (h) => { const [x, y] = at(h.position_mm); return `<circle class="cu" cx="${n(x)}" cy="${n(y)}" r="${n((h.pad_mm || h.pad_diameter_mm || 6.2) / 2)}"/><circle class="hole" cx="${n(x)}" cy="${n(y)}" r="${n((h.drill_mm || h.drill_diameter_mm || 3.2) / 2)}"/>`; };
  const area = (k, cls) => { const [x, y] = at(k.center_mm); return `<rect class="${cls}" x="${n(x - k.width_mm / 2)}" y="${n(y - k.height_mm / 2)}" width="${n(k.width_mm)}" height="${n(k.height_mm)}"/>`; };
  return `<defs>${circuit.components.filter((c) => c.kind === "led").map((c) => `<radialGradient id="lab-glow-${esc(c.id)}"><stop offset="0" stop-color="${rgb(c.params?.emission_color)}" stop-opacity=".75"/><stop offset=".35" stop-color="${rgb(c.params?.emission_color)}" stop-opacity=".22"/><stop offset="1" stop-color="${rgb(c.params?.emission_color)}" stop-opacity="0"/></radialGradient>`).join("")}${grid ? `<pattern id="lab-holes" width="2.54" height="2.54" patternUnits="userSpaceOnUse" x="-1.27" y="-1.27"><circle cx="1.27" cy="1.27" r=".5"/></pattern>` : ""}</defs>
<g class="face" style="--mask:${tone}"><path class="under" d="${edge}" transform="translate(0 .7)"/><path class="top" d="${edge}"/>${b.gnd_copper_pour ? `<path class="pour" d="${edge}"/>` : ""}${grid ? `<path fill="url(#lab-holes)" class="holes" d="${edge}"/>` : ""}</g>
${(circuit.zones || []).map((z) => `<path class="zone ${esc(z.layer)}" d="${line(z.outline || z.outline_mm || [], true)}"/>`).join("")}${(b.keepouts || []).map((k) => area(k, "keep")).join("")}${(b.cutouts || []).map((k) => area(k, "cutout")).join("")}
<g class="cu-all">${[...circuit.traces].sort((p, q) => order[p.layer] - order[q.layer]).map((t) => { const I = flows[t.net_name] || 0, d = line(t.points_mm); return `<g class="net ${esc(t.layer)}" data-net="${esc(t.net_name)}"><path class="hit" d="${d}"/><path class="cu" d="${d}" stroke-width="${n(t.width_mm)}"/><path class="live" d="${d}" stroke-width="${n(t.width_mm * 0.34)}" style="opacity:${n(I > 1e-6 ? Math.min(1, 0.35 + Math.log10(I * 1e6) / 7) : 0)}"/></g>`; }).join("")}
${(circuit.vias || []).map((v) => { const [x, y] = at(v.position_mm); return `<circle class="via" cx="${n(x)}" cy="${n(y)}" r="${n(v.outer_diameter_mm / 2)}"/><circle class="hole" cx="${n(x)}" cy="${n(y)}" r="${n(v.drill_diameter_mm / 2)}"/>`; }).join("")}</g>
${(b.mounting_holes || []).map(hole).join("")}${parts.join("")}${pads.join("")}<g class="names">${names.join("")}</g>
${(circuit.spatial_noise_probes || []).map((p) => { const [x, y] = at(p.position_mm); return `<circle class="noise" cx="${n(x)}" cy="${n(y)}" r="${n(p.radius_mm || 18)}"/>`; }).join("")}
<g class="size"><path d="M${-W / 2} ${H / 2 + 3.2}v1.6M${W / 2} ${H / 2 + 3.2}v1.6M${-W / 2} ${H / 2 + 4}H-6M6 ${H / 2 + 4}H${W / 2}"/><text x="0" y="${H / 2 + 4.8}">${n(W)} × ${n(H)} mm</text></g>
<g class="corner" data-corner tabindex="0" role="button" aria-label="Board size. Drag, or use the arrow keys." transform="translate(${W / 2} ${H / 2})"><rect class="grab" x="-3.5" y="-3.5" width="7" height="7"/><path d="M1.6 -3V1.6H-3"/></g>`;
}

/** A part's own drawing: its body to scale, with its pins along the sides. */
export function drawPart(p) {
  const [w, h] = p.package?.dimensions_mm || [5, 5], pins = (p.pins || []).slice(0, 64), k = pins.length, two = k <= 2, L = Math.ceil(k / 2), s = Math.max(w, h, 4), gap = Math.min((h * 0.86) / Math.max(1, L - (two ? 0 : 1)), h * 0.5), fs = s * Math.min(0.058, 0.62 / Math.max(L, 8));
  const mark = pins.map((q, i) => { const left = i < L, r = left ? i : k - 1 - i, y = two ? 0 : (r - (L - 1) / 2) * gap, x = (left ? -1 : 1) * (w / 2); return `<g class="pin"><rect x="${n(left ? x - s * 0.09 : x - s * 0.02)}" y="${n(y - Math.min(gap * 0.3, s * 0.035))}" width="${n(s * 0.11)}" height="${n(Math.min(gap * 0.6, s * 0.07))}"/><text x="${n(x + (left ? -1 : 1) * s * 0.13)}" y="${n(y + fs * 0.35)}" style="font-size:${n(fs)}px" text-anchor="${left ? "end" : "start"}">${esc(q.name)}</text></g>`; }).join("");
  const lamp = p.package?.body_style === "led_dome", c = Math.min(w, h) * 0.14, dome = /dome|can/.test(p.package?.body_style || "");
  const view = [-w / 2 - s * 0.72, -h / 2 - s * 0.2, w + s * 1.44, h + s * 0.46];
  return [view, `<g class="chip" ${lamp && /^#[0-9a-f]{6}$/i.test(p.simulation?.emission_color || "") ? `style="--lamp:${p.simulation.emission_color};--lum:.8"` : ""}>${dome ? `<ellipse class="b" rx="${w / 2}" ry="${h / 2}"/>${lamp ? `<ellipse class="lens" fill="${esc(p.simulation?.emission_color || "currentColor")}" rx="${w * 0.4}" ry="${h * 0.4}"/>` : ""}` : `<path class="b" d="M${-w / 2 + c} ${-h / 2}H${w / 2}V${h / 2}H${-w / 2}V${-h / 2 + c}Z"/>`}${mark}${dome ? "" : `<text class="nm" style="font-size:${n(Math.min(s * 0.07, (w * 0.62 * 1.8) / Math.max(6, String(p.mpn || "").length)))}px">${esc(p.mpn)}</text>`}<text class="dim" y="${n(h / 2 + s * 0.17)}" style="font-size:${n(s * 0.05)}px">${n(w)} × ${n(h)} mm</text></g>`];
}

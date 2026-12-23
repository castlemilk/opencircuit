// What the routing part of the page keeps of an engine answer, and the plain words for what it found.
const n = (v) => Math.round(v * 100) / 100;

/** pads: [part, pin, net, x, y, w, h, corner, turn]. nets: [name, traces [[metal, width, x1, y1, …]], vias [[x, y, d]]], in the order they were drawn. */
export function routed(r) {
  const c = r.circuit, nets = new Map(), of = (k) => nets.get(k) || (nets.set(k, [k, [], []]), nets.get(k));
  for (const t of c.traces) of(t.net_name)[1].push([t.layer, n(t.width_mm), ...t.points_mm.flatMap((p) => [n(p.x), n(p.y)])]);
  for (const v of c.vias) of(v.net_name)[2].push([n(v.position_mm.x), n(v.position_mm.y), n(v.outer_diameter_mm)]);
  return {
    w: c.board.width_mm, h: c.board.height_mm,
    parts: c.components.map((p) => [p.id, n(p.position_mm.x), n(p.position_mm.y), Math.round(p.rotation_deg || 0), p.part_number || p.label || ""]),
    pads: r.pads.map(([label, net, ...m]) => { const [, part, pin] = label.match(/^([^. ]+)[. ]?(.*)$/); return [part, pin, net, ...m.slice(0, 6).map(n)]; }),
    nets: [...nets.values()], ok: r.order.ok, faults: r.order.faults.map((f) => ({ kind: f.kind, nets: f.nets, at: f.at_mm || null, say: words(f) })),
  };
}

export function words(f) {
  const [a, b] = f.nets, pin = f.detail.match(/([A-Z]+\d+)\.\S+?\.?$/), rest = f.detail.match(/joined to the rest: ([^.]+\.\S+?)\.?$/);
  if (f.kind === "short") return `${a} touches ${b}${pin ? ` at ${pin[1]}` : ""}.`;
  if (f.kind === "open_net" && rest) return `${rest[1]} isn't joined to the rest of ${a}.`;
  const blank = f.detail.match(/^(\S+) \(([^)]+)\) has only placeholder pads: (.*)$/);
  if (blank) return `Nobody has measured pads for ${blank[1]}, a ${blank[2]}. ${blank[3][0].toUpperCase()}${blank[3].slice(1)}`;
  return f.detail;
}

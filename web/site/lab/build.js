// The map of the format, which is also how you build a file: pick a key, see what it holds, and set it.
import { icon } from "../../design/icons.js";
import { SPECS, NEXT } from "../data/specs.js";
import { fields } from "./schema.js";
import { court } from "./board.js";
import { KEYS, KINDS, PARTKEYS, RECORDKEYS } from "./starters.js";

const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const nice = (s) => String(s).replaceAll("_", " ").replace(/^\w/, (c) => c.toUpperCase());
const NAMES = { mosfet_n: "MOSFET", bjt_npn: "Transistor", op_amp: "Op amp", led: "Lamp", voltage_source: "Supply", logic_and: "AND gate", flex_fpc: "Flex", pcb: "Board", jlcpcb_4l_standard: "JLCPCB, 4 layer", oshpark_2l: "OSH Park, 2 layer", pcbway_hdi: "PCBWay HDI" };
const TESTS = { led_active: "A lamp is lit", component_current_ma: "Current stays under", max_temp_c: "A part stays cool", net_voltage: "A net holds its voltage", total_power_w: "Power stays under", drc_clean: "No rule is broken" };

export function builder(side, api) {
  const { S } = api; let parts = null, find = "", open = false;
  const V = () => api.f?.value || {}, C = () => api.out?.good?.circuit, comp = (id) => C()?.components.find((c) => c.id === id);
  const nets = () => C()?.nets || [], ground = () => nets().find((n) => n.is_ground)?.name || Object.keys(V().nets || {}).find((k) => /gnd|ground/i.test(k)) || "GND";
  const supply = () => { for (const c of C()?.components || []) if (c.kind === "voltage_source") { const p = c.pins.find((x) => x.name === "+"); if (p?.net_name) return p.net_name; } return nets().find((n) => !n.is_ground)?.name || ""; };
  const on = (big) => { const spot = clear([0, 0], big), b = C()?.board || { width_mm: 46, height_mm: 30 }, s = supply(); return { ground: ground(), supply: s, volts: Math.round((api.out?.good?.run.last.node_voltages_v[s] || 5) * 10) / 10, signal: nets().find((n) => !n.is_ground && n.name !== s)?.name || s, w: b.width_mm, h: b.height_mm, spot, free: api.free, last: C()?.components.filter((c) => c.kind !== "voltage_source").at(-1)?.id || "R1" }; };

  const field = (n, inner) => `<div class="oc-field"><span>${n}</span>${inner}</div>`;
  const seg = (path, opts, now, name) => `<div class="oc-seg wide" role="group" aria-label="${name}">${opts.map((o) => `<button type="button" data-set="${path}" data-v="${o}" aria-pressed="${String(now) === String(o)}">${NAMES[o] || nice(o)}</button>`).join("")}</div>`;
  const slide = (path, now, lo, hi, step, unit, name) => `<label class="slide"><span>${name}</span><input type="range" min="${lo}" max="${hi}" step="${step}" value="${now}" data-slide="${path}" style="--at:${((now - lo) / (hi - lo)) * 100}%" /><output class="oc-num">${now} ${unit}</output></label>`;
  const word = (path, now, name) => `<label class="oc-box words"><input value="${esc(now ?? "")}" data-word="${path}" aria-label="${name}" placeholder="${name}" /></label>`;
  const flip = (path, now, name) => `<label class="flip"><span>${name}</span><input type="checkbox" class="oc-switch" data-flip="${path}" ${now ? "checked" : ""} /></label>`;
  const opt = (a, now) => a.map((x) => `<option${x === now ? " selected" : ""}>${esc(x)}</option>`).join("");

  const show = {
    name: () => word("name", V().name, "Name"), id: () => word("id", V().id, "Short name"), description: () => word("description", V().description, "Description"),
    opencircuit: () => `<p class="oc-help">Version 1 is the only one so far. A file that leaves this out is read as version 1.</p>`,
    board: () => { const b = V().board || {}, d = C()?.board || {}; return slide("board.width_mm", b.width_mm ?? 92, 16, 160, 2, "mm", "Width") + slide("board.height_mm", b.height_mm ?? 64, 12, 120, 2, "mm", "Height") + seg("board.style", ["pcb", "breadboard", "perfboard", "flex_fpc"], b.style || "pcb", "Kind of board").replace("oc-seg wide", "oc-seg wide two") + `<div class="masks" role="group" aria-label="Colour">${["matte_obsidian", "emerald", "cobalt", "crimson", "arctic_white", "amber_polyimide"].map((m) => `<button type="button" data-set="board.solder_mask" data-v="${m}" aria-pressed="${(b.solder_mask || d.solder_mask) === m}" aria-label="${nice(m)}" title="${nice(m)}" style="--c:var(--mask-${m.replaceAll("_", "-")})"></button>`).join("")}</div>` + field("Copper layers", seg("board.layers", [1, 2, 4, 6, 8], b.layers ?? 4, "Copper layers")) + flip("board.gnd_copper_pour", b.gnd_copper_pour, "Flood the empty space with ground"); },
    constraints: () => seg("constraints.fab_profile", ["jlcpcb_4l_standard", "oshpark_2l", "pcbway_hdi"], V().constraints?.fab_profile, "Board house").replace("oc-seg wide", "oc-seg wide tall"),
    routing: () => { const r = V().routing || {}; return seg("routing.strategy", ["octilinear", "manhattan"], r.strategy || "octilinear", "Angles") + slide("routing.default_signal_width_mm", r.default_signal_width_mm ?? 0.45, 0.1, 1.5, 0.05, "mm", "Signal trace") + slide("routing.default_power_width_mm", r.default_power_width_mm ?? 0.85, 0.2, 3, 0.05, "mm", "Power trace") + flip("routing.auto_route", r.auto_route ?? true, "Draw the traces for me"); },
    components: () => {
      const c = S.sel && comp(S.sel), own = V()[S.key]?.[S.sel], list = Object.entries(V().components || {});
      if (c && own) { const u = { resistor: "ohm", capacitor: "farad", inductor: "henry", voltage_source: "volt", clock: "volt" }[c.kind]; return `<div class="oc-head sub">${icon(KINDS[c.kind]?.[1] || "parts")}<span class="cut">${esc(S.sel)}, ${esc(NAMES[c.kind] || nice(c.kind))}</span><button type="button" class="oc-btn bare right" data-do="back" aria-label="All parts">${icon("close")}</button></div>
        ${u && !own.part_id ? field("Value", `<label class="oc-box"><input value="${esc(own.value ?? own.voltage ?? "")}" data-word="${S.key}.${S.sel}.${own.voltage !== undefined ? "voltage" : "value"}" aria-label="Value" /><i>${u}</i></label>`) : ""}${c.kind === "clock" ? field("Ticks a second", `<label class="oc-box"><input value="${esc(own.frequency ?? "")}" data-word="${S.key}.${S.sel}.frequency" aria-label="Frequency" /><i>Hz</i></label>`) : ""}${c.kind === "led" ? field("Colour", seg(`components.${S.sel}.color`, ["red", "amber", "green", "blue"], own.color, "Colour")) : ""}
        ${field("Turn", seg(`${S.key}.${S.sel}.rotation`, [0, 90, 180, 270], own.rotation || 0, "Rotation"))}
        <div class="pins">${c.pins.map((p) => field(`<code>${esc(p.name)}</code>`, `<label class="oc-box pick"><span>${esc(p.net_name || "Not joined")}</span>${icon("down")}<select data-pin="${esc(`${c.id}.${p.name}`)}" aria-label="Net for ${esc(p.name)}"><option value="">Not joined</option>${opt([...new Set([...Object.keys(V().nets || {}), ...(p.net_name ? [p.net_name] : [])])], p.net_name)}<option value="+">New net</option></select></label>`)).join("")}</div><button type="button" class="oc-btn line" data-do="remove">${icon("minus")}Take it off</button>`; }
      const found = find.length > 1 ? catalogue().filter((p) => `${p.name} ${p.mpn} ${p.maker} ${p.category}`.toLowerCase().includes(find.toLowerCase())).slice(0, 6) : [];
      return `<h4>Ready wired</h4><div class="adds two"><button type="button" data-do="lamp">${icon("led")}Lamp</button><button type="button" data-do="divider">${icon("resistor")}Divider</button><button type="button" data-do="smooth">${icon("capacitor")}Smoothing</button><button type="button" data-do="switched">${icon("switch")}Switch</button></div>
        <h4>One part</h4><div class="adds">${Object.entries(KINDS).map(([k, [, i]]) => `<button type="button" data-add="${k}" title="${NAMES[k] || nice(k)}" aria-label="Add: ${NAMES[k] || nice(k)}">${icon(i, { size: 18 })}</button>`).join("")}</div>
        <label class="oc-box find">${icon("search")}<input value="${esc(find)}" data-find placeholder="Find one of 100 real parts" aria-label="Find a real part" /></label>${found.map((p) => `<button type="button" class="oc-row" data-real="${esc(p.part_id)}"><span class="cut">${esc(p.name)}</span><span class="oc-num">${icon("plus", { size: 14 })}</span></button>`).join("")}${find.length > 1 && !found.length ? `<p class="oc-help">No part by that name.</p>` : ""}
        ${list.length ? `<h4>On the board</h4>${list.slice(0, 40).map(([id, p]) => `<button type="button" class="oc-row" data-sel="${esc(id)}">${icon(KINDS[p?.type]?.[1] || "parts")}<span class="cut">${esc(id)}</span><span class="oc-num">${esc(p?.part_id || p?.value || p?.color || "")}</span></button>`).join("")}` : ""}`;
    },
    nets: () => { const free = (C()?.components || []).flatMap((c) => c.pins.filter((p) => !p.net_name).map((p) => `${c.id}.${p.name}`)); return Object.entries(V().nets || {}).slice(0, 40).map(([k, l]) => `<div class="net-row"><b class="oc-num">${esc(k)}</b><span>${(Array.isArray(l) ? l : []).map((p) => `<button type="button" class="oc-chip net" data-off="${esc(k)}" data-p="${esc(p)}" title="Take ${esc(p)} off ${esc(k)}">${esc(p)}${icon("close", { size: 10 })}</button>`).join("")}</span></div>`).join("") + (free.length ? `<h4>Not joined yet</h4><div class="free">${free.slice(0, 24).map((p) => `<button type="button" class="oc-chip net" data-from="${esc(p)}">${esc(p)}</button>`).join("")}</div><p class="oc-help">Pick one, then pick the pin it joins on the board.</p>` : ""); },
    assertions: () => { const a = V().assertions || [], o = api.out?.good?.assertions.outcomes || []; return (a.length ? a.map((t, i) => `<div class="test ${o[i]?.passed ? "ok" : "bad"}">${icon(o[i]?.passed ? "check" : "fault")}<span class="cut">${esc(nice(t.id || ""))}</span><button type="button" class="oc-btn bare" data-untest="${i}" aria-label="Remove this test">${icon("close")}</button></div>`).join("") : "") + `<h4>Add a test</h4><div class="adds one">${Object.entries(TESTS).map(([k, n]) => `<button type="button" data-test="${k}">${icon("plus")}${n}</button>`).join("")}</div>`; },
  };
  show.sources = () => (S.sel && V().sources?.[S.sel] ? show.components() : "");

  const table = (schema) => { const rows = fields(schema, 2); return `<details class="fields"${open ? " open" : ""}><summary>${icon("right")}${rows.length === 1 && !rows[0].name ? "What it takes" : `Every field <i class="oc-num">${rows.length}</i>`}</summary><dl>${rows.map((r) => `<div class="d${r.depth}">${r.name ? `<dt class="oc-num">${esc(r.name)}${r.needed ? "<b>needed</b>" : ""}</dt>` : ""}<dd>${[r.takes, r.limits, r.left !== undefined && `${r.left} if left out`].filter(Boolean).map(esc).join(". ").replace(/^\w/, (c) => c.toUpperCase())}</dd></div>`).join("")}</dl></details>`; };
  const map = (groups, has) => Object.entries(groups).map(([g, ks]) => `<div class="keys"><h3>${g}</h3>${Object.keys(ks).map((k) => `<button type="button" data-key="${k}" class="${has(k) ? "has" : ""}" aria-pressed="${S.key === k}">${k}</button>`).join("")}</div>`).join("");

  function draw() {
    if (S.tab !== "record" && !api.f) return;
    const T = S.tab, spec = SPECS[{ board: "opencircuit", part: "ocspec", record: "design-ir" }[T]].schema, k = S.key;
    if (T === "board") {
      const [says, make, first] = Object.values(KEYS).find((g) => g[k])?.[k] || [""], inside = api.f.has([k]), body = show[k]?.() || "", extra = make && !(S.sel && k === "sources");
      side.innerHTML = `<div class="map">${map(KEYS, (x) => api.f.has([x]))}</div><section class="key"><h3 class="oc-num">${k}</h3><p>${says}</p>${body}
        ${extra ? `<button type="button" class="oc-btn" data-do="example">${icon(inside ? "undo" : "plus")}${inside ? "Put the example in again" : "Put one in"}</button>${inside ? `<button type="button" class="oc-btn line" data-do="drop">${icon("minus")}Take it out</button>` : ""}${first && !api.f.has([first]) ? `<p class="oc-help">This also puts in the module it copies.</p>` : ""}` : ""}
        ${!extra && inside && ["constraints", "routing", "description", "id"].includes(k) ? `<button type="button" class="oc-btn line" data-do="drop">${icon("minus")}Take it out</button>` : ""}${table(spec.properties[k])}</section>
        ${Object.keys(NEXT).length ? `<p class="soon">Coming to the format, and already read by the engine: ${Object.keys(NEXT).map((x) => `<code>${x}</code>`).join(", ")}.</p>` : ""}`;
    } else {
      const says = T === "part" ? Object.values(PARTKEYS).find((g) => g[k])?.[k] : RECORDKEYS[k], v = T === "part" ? api.f.value : {};
      side.innerHTML = `<div class="map">${T === "part" ? map(PARTKEYS, (x) => v && x in v) : `<div class="keys"><h3>In the record</h3>${Object.keys(RECORDKEYS).map((x) => `<button type="button" data-key="${x}" class="has" aria-pressed="${k === x}">${x}</button>`).join("")}</div>`}</div><section class="key"><h3 class="oc-num">${k}</h3><p>${says || ""}</p>${T === "part" ? limits(k) : ""}${table(spec.properties[k] || {})}</section>
        ${T === "record" ? `<p class="soon">Nobody writes this one by hand. The engine writes it from the board file, the same way every time.</p>` : ""}`;
    }
    side.dataset.key = k;
  }
  const limits = (k) => { if (k !== "ratings") return ""; const r = api.f?.value?.ratings || {}, b = (n, l, u, step, hi) => (typeof r[l] === "number" ? slide(`ratings.${l}`, r[l], 0, Math.max(hi, r[l]), step, u, n) : ""); return b("Lowest supply", "v_supply_min_v", "V", 0.1, 12) + b("Usual supply", "v_supply_nom_v", "V", 0.1, 12) + b("Highest supply", "v_supply_max_v", "V", 0.1, 12) + b("Breaks at", "v_abs_max_v", "V", 0.1, 20); };
  const catalogue = () => (parts ??= api.E?.parts() || []);

  /* ---- making changes ---- */
  const split = (p) => p.split(".").map((x) => (/^\d+$/.test(x) ? +x : x)), cast = (v) => (v === "true" ? true : v === "false" ? false : v !== "" && !Number.isNaN(+v) ? +v : v);
  /** A clear place near `want`. The board grows if it has none. */
  const clear = (want, big, skip) => { let at = api.spot(want, big, skip); for (let i = 0; !at && i < 8; i++) { const b = C()?.board; if (!b) break; i % 2 ? api.set(["board", "width_mm"], b.width_mm + 8) : api.set(["board", "height_mm"], b.height_mm + 8); at = api.spot(want, big, skip); } return at || [0, 0]; };
  const add = (p, body, want = [0, 0]) => { const id = api.free(p); api.set(["components", id], { ...body, position: want }); if (comp(id)) api.set(["components", id, "position"], clear(want, court(comp(id)), id)); return id; };
  const from = (id, x, y) => { const p = comp(id)?.position_mm || { x: 0, y: 0 }; return [p.x + x, p.y + y]; }, feed = () => (C()?.components || []).find((c) => ["voltage_source", "clock"].includes(c.kind))?.id;
  const wire = (pin, net) => { const l = (V().nets || {})[net]; api.set(["nets", net], [...(Array.isArray(l) ? l : []), pin]); };
  const unwire = (pin) => { for (const [k, l] of Object.entries(V().nets || {})) if (Array.isArray(l) && l.includes(pin)) { const r = l.filter((x) => x !== pin); r.length ? api.set(["nets", k], r) : api.drop(["nets", k]); } };
  const fresh = (n) => { const has = V().nets || {}; if (!(n in has)) return n; let i = 2; while (`${n}${i}` in has) i++; return n + i; };
  const power = () => { let s = supply(), g = ground(); if (!(C()?.components || []).some((c) => ["voltage_source", "clock"].includes(c.kind))) { const v = add("V", { type: "voltage_source", value: 5 }, [-(C()?.board.width_mm || 46) * 0.3, 0]); s = fresh("VCC"); wire(`${v}.+`, s); wire(`${v}.-`, g); } return [s, g]; };
  /** Several edits, one step back. */
  const once = (f) => { const n = S.back.length, was = S.text; f(); if (S.back.length > n) S.back.splice(n, S.back.length - n, ["board", was]); };
  const ready = {
    lamp: () => { const [s, g] = power(), r = add("R", { type: "resistor", value: "330R" }, from(feed(), 14, -6)), d = add("D", { type: "led", color: "green", rotation: 90 }, from(r, 13, 5)), n = fresh("LAMP"); wire(`${r}.1`, s); wire(`${r}.2`, n); wire(`${d}.A`, n); wire(`${d}.K`, g); return d; },
    divider: () => { const [s, g] = power(), a = add("R", { type: "resistor", value: "10k" }, from(feed(), 14, 4)), b = add("R", { type: "resistor", value: "10k" }, from(a, 0, 7)), n = fresh("HALF"); wire(`${a}.1`, s); wire(`${a}.2`, n); wire(`${b}.1`, n); wire(`${b}.2`, g); return a; },
    smooth: () => { const [s, g] = power(), c = add("C", { type: "capacitor", value: "10u" }, from(feed(), 0, 13)); wire(`${c}.+`, s); wire(`${c}.-`, g); return c; },
    switched: () => { const [s, g] = power(), w = add("SW", { type: "switch", closed: true }, from(feed(), 0, 14)), r = add("R", { type: "resistor", value: "330R" }, from(w, 13, 0)), d = add("D", { type: "led", color: "amber", rotation: 90 }, from(r, 13, 0)), a = fresh("SWITCHED"), n = fresh("LAMP"); const p = comp(w)?.pins.map((x) => x.name) || ["1", "2"]; wire(`${w}.${p[0]}`, s); wire(`${w}.${p[1]}`, a); wire(`${r}.1`, a); wire(`${r}.2`, n); wire(`${d}.A`, n); wire(`${d}.K`, g); return w; },
  };
  const test = (kind) => {
    const g = api.out?.good, lamp = C()?.components.find((c) => c.kind === "led"), hot = [...(C()?.components || [])].sort((a, b) => (g.run.last.component_states[b.id]?.temperature_c || 0) - (g.run.last.component_states[a.id]?.temperature_c || 0))[0], part = S.sel || lamp?.id || hot?.id, net = nets().find((n) => !n.is_ground && n.name !== supply())?.name || supply(), v = g?.run.last.node_voltages_v[net] || 0, up = (x, s) => Math.ceil((x * 1.5) / s) * s || s;
    const st = g?.run.last.component_states[part] || {}, has = new Set((V().assertions || []).map((a) => a.id)), id = (n) => { let i = 2, m = n; while (has.has(m)) m = `${n}_${i++}`; return m; };
    const t = { led_active: lamp && { id: id("lamp_is_lit"), kind, component: lamp.id }, component_current_ma: part && { id: id(`${part}_current`), kind, component: part, max_ma: up(Math.abs(st.current_a || 0) * 1000, 5) }, max_temp_c: hot && { id: id(`${hot.id}_stays_cool`), kind, component: hot.id, max_c: 60 }, net_voltage: net && { id: id(`${net}_voltage`), kind, net, target_v: +v.toFixed(2), tolerance_pct: 5 }, total_power_w: { id: id("low_power"), kind, max_w: +up(g?.run.last.total_power_w || 0.1, 0.05).toFixed(2) }, drc_clean: { id: id("no_rule_broken"), kind, max_errors: 0 } }[kind];
    if (t) api.set(["assertions"], [...(V().assertions || []), t]);
  };
  const remove = (id) => once(() => { for (const p of comp(id)?.pins || []) unwire(`${id}.${p.name}`); S.sel = ""; const k = api.f.has(["sources", id]) ? "sources" : "components", left = Object.keys(V()[k] || {}).length; left > 1 || k === "components" ? api.drop([k, id]) : api.drop([k]); });

  side.addEventListener("click", (e) => {
    const b = e.target.closest("button"); if (!b) return; const d = b.dataset; let keep = true;
    if (d.key) api.key(d.key);
    else if (d.set) { const p = split(d.set); if (S.tab === "board" && p.at(-1) === "rotation" && d.v === "0") api.drop(p); else api.set(p, cast(d.v)); }
    else if (d.add) { const [p, , body] = KINDS[d.add]; api.select(add(p, { type: d.add, ...body })); }
    else if (d.real) { const p = catalogue().find((x) => x.part_id === d.real); find = ""; api.select(add(KINDS[p.kind]?.[0] || "U", { part_id: p.part_id })); }
    else if (d.sel) api.select(d.sel);
    else if (d.off) once(() => { const l = V().nets[d.off].filter((x) => x !== d.p); l.length ? api.set(["nets", d.off], l) : api.drop(["nets", d.off]); });
    else if (d.from) { S.from = S.from === d.from ? "" : d.from; api.key("nets"); }
    else if (d.test) test(d.test);
    else if (d.untest) { const a = (V().assertions || []).filter((_, i) => i !== +d.untest); a.length ? api.set(["assertions"], a) : api.drop(["assertions"]); }
    else if (d.do === "back") api.select("");
    else if (d.do === "remove") remove(S.sel);
    else if (d.do === "drop") api.drop([S.key]);
    else if (d.do === "example") { const k = S.key, [, make, first, big, also] = Object.values(KEYS).find((g) => g[k])[k]; once(() => { if (first && !api.f.has([first])) api.set([first], Object.values(KEYS).find((g) => g[first])[first][1](on())); const o = on(big); api.set([k], make(o)); for (const [x, f] of Object.entries(also || {})) if (!api.f.has([x])) api.set([x], f(o)); }); api.key(k); }
    else if (ready[d.do]) { let id = ""; once(() => { id = ready[d.do](); }); api.select(""); S.key = "components"; }
    else keep = false;
    if (keep) { const again = d.set ? `[data-set="${d.set}"][data-v="${d.v}"]` : d.key ? `[data-key="${d.key}"]` : ""; if (again) side.querySelector(again)?.focus({ preventScroll: true }); }
  });
  let mark = 0;
  side.addEventListener("input", (e) => {
    const t = e.target;
    if (t.dataset.slide) { t.nextElementSibling.textContent = `${t.value} ${t.nextElementSibling.textContent.split(" ")[1]}`; t.style.setProperty("--at", `${((t.value - t.min) / (t.max - t.min)) * 100}%`); const p = split(t.dataset.slide); const was = S.tab === "part" ? S.part : S.text; if (!mark) { S.back.push([S.tab, was]); S.ahead = []; } clearTimeout(mark); mark = setTimeout(() => (mark = 0), 500); api.set(p, +t.value, { keep: true, quiet: true }); }
    else if (t.dataset.find !== undefined) { find = t.value; draw(); const i = side.querySelector("[data-find]"); i.focus(); i.setSelectionRange(find.length, find.length); }
  });
  side.addEventListener("change", (e) => {
    const t = e.target;
    if (t.dataset.word) { const v = t.value.trim(); v ? api.set(split(t.dataset.word), ["name", "id", "description"].includes(t.dataset.word) ? v : cast(v)) : api.drop(split(t.dataset.word)); }
    else if (t.dataset.slide) { api.again(); side.querySelector(`[data-slide="${t.dataset.slide}"]`)?.focus({ preventScroll: true }); }
    else if (t.dataset.flip) api.set(split(t.dataset.flip), t.checked);
    else if (t.dataset.pin) once(() => { const p = t.dataset.pin, v = t.value; unwire(p); if (v) wire(p, v === "+" ? fresh("N1") : v); });
  });
  side.addEventListener("toggle", (e) => { if (e.target.matches?.("details.fields")) open = e.target.open; }, true);
  return { draw, remove, list: catalogue };
}

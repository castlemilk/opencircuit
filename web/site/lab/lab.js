// The bench: a file, the board it makes and what the engine says about it, side by side. Everything runs in the page.
import { icon } from "../../design/icons.js";
import { SPECS, NEXT, RELEASE } from "../data/specs.js";
import { engine } from "./engine.js";
import { check } from "./schema.js";
import { read, set, drop } from "./file.js";
import { draw, drawPart, frame, court } from "./board.js";
import { STARTERS, KINDS } from "./starters.js";
import { builder } from "./build.js";
import { words as fault } from "../routed.js";

const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const calm = matchMedia("(prefers-reduced-motion: reduce)"), round = (v, s = 0.5) => Math.round(v / s) * s, many = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
const FORMATS = [["board", "Board file", "opencircuit"], ["part", "Part file", "ocspec"], ["record", "Design record", "design-ir"]];
const STATUS = { rc: "Release candidate", alpha: "Alpha" };
const tidy = (m) => String(m).replace(/ ?\((run|try|use) [^)]*\)/g, "").replace(/ — try [^)]*/g, "").replaceAll(" — ", ", ").replace(/ at line \d+ column \d+/g, "").replace(/^\w/, (c) => c.toUpperCase());

const num = (v) => String(+(+v).toPrecision(3)), one = (m, r, f) => { const x = m.match(r); return x && f(...x.slice(1)); };
/* The engine's findings in plain words. Its own sentence stays as the tooltip, and is shown whole when there is no plain one here. */
const PLAIN = {
  "DFM-202": (m) => { const x = m.match(/between (\S+) and (\S+) pads \(([\d.]+)mm/); return x ? (+x[3] ? `Pads of ${x[1]} and ${x[2]} are ${x[3]} mm apart, so solder can bridge them.` : `Pads of ${x[1]} and ${x[2]} touch.`) : null; },
  "THM-201": (m) => one(m, /^(\S+) exceeds.*?: ([\d.]+)°C \/ ([\d.]+)°C/, (p, t, max) => `${p} would reach ${Math.round(t)} °C. It's rated for ${num(max)} °C.`),
  "THM-202": (m) => one(m, /^(\S+) thermal.*?: ([\d.]+)°C \(([\d.]+)W vs ([\d.]+)W/, (p, t, w, max) => (+w > +max ? `${p} runs hot, at ${Math.round(t)} °C. It takes ${num(w)} W and is rated for ${num(max)} W.` : `${p} runs hot, at ${Math.round(t)} °C.`)),
  "DRC-101": (m) => one(m, /between (\S+) and (\S+)/, (a, b) => `${a} and ${b} are too close together.`),
  "DRC-102": (m) => one(m, /^Component (\S+) .*?within ([\d.]+)mm/, (p, d) => `${p} is too close to the edge of the board. Leave ${num(d)} mm.`),
  "DRC-103": (m) => one(m, /^Component (\S+) .*?\(([\d.]+)mm\)/, (p, d) => `${p} is too close to a corner mounting hole, ${num(d)} mm away.`),
  "DRC-105": (m) => one(m, /^Net '([^']+)' carries ([\d.]+)A on ([\d.]+)mm/, (p, a, w) => `${p} carries ${num(a)} A on a trace ${num(w)} mm wide. Make it wider.`),
  "DRC-106": (m) => one(m, /^Trace '([^']+)' passes within ([\d.]+)mm of (\S+) pad \(rule ([\d.]+)mm/, (t, d, p, r) => (+d ? `The ${t} trace runs ${num(d)} mm from another pad on ${p}. Leave ${num(r)} mm.` : `The ${t} trace runs over another pad on ${p}.`)),
  "ERC-001": () => "There's no ground yet. Name one net GND.",
  "ERC-002": (m) => one(m, /'([^']+)'/, (p) => `${p} isn't joined to anything.`),
  "ERC-003": (m) => one(m, /'([^']+)'/, (p) => `${p} has only one pin on it.`),
};
const partly = (m) => one(m, /^Operating voltage ordering invalid: min \(([\d.-]+)V\) <= nom \(([\d.-]+)V\) <= max \(([\d.-]+)V\)/, (a, b, c) => `The usual supply, ${num(b)} V, should sit between the lowest, ${num(a)} V, and the highest, ${num(c)} V.`) || one(m, /^Dimensions \[(.*?)\]mm/, (d) => `A body of ${d.split(", ").join(" × ")} mm can't be made.`) || tidy(m);
/* What a test found, from the test itself and what the engine measured. */
const found = (t, o) => {
  const v = parseFloat(String(o.measured).replace("lum=", "")), who = t.component || t.net, no = !o.passed; if (o.measured === "missing") return `There's no ${who || "part"} on the board to test.`;
  switch (t.kind) {
    case "led_active": return no ? `${who} isn't lit.` : `${who} is lit.`;
    case "component_current_ma": return `${who} carries ${num(v)} mA. ${t.max_ma !== undefined ? `The limit is ${t.max_ma} mA.` : ""}`.trim();
    case "max_temp_c": return `${who} reaches ${Math.round(v)} °C. The limit is ${t.max_c} °C.`;
    case "net_voltage": return `${who} is at ${num(v)} V. ${t.target_v !== undefined ? `It should be ${t.target_v} V, give or take ${t.tolerance_pct ?? 5}%.` : `It should be between ${t.min_v ?? 0} and ${t.max_v} V.`}`;
    case "total_power_w": return `The board takes ${num(v)} W. The limit is ${t.max_w} W.`;
    case "drc_clean": return no ? `${many(v, "rule")} ${v === 1 ? "is" : "are"} broken.` : "No rule is broken.";
    default: return `${o.measured}, expected ${o.expected}`;
  }
};
/* Real mistakes. Each takes the file and gives back a broken one, or null when there is nothing in it to break that way. */
const BREAKS = [
  ["Misspell a key", (t) => (/width_mm:/.test(t) ? t.replace("width_mm:", "widht_mm:") : null)],
  ["Put a part in backwards", (t) => { const a = t.match(/\b(\w+)\.A\b/), b = a && t.includes(`${a[1]}.K`); return b ? t.replaceAll(`${a[1]}.A`, "\u0001").replaceAll(`${a[1]}.K`, `${a[1]}.A`).replaceAll("\u0001", `${a[1]}.K`) : null; }],
  ["Use a 10 ohm resistor", (t) => (/value: 330R|value: 10k|value: 470R/.test(t) ? t.replace(/value: (330R|10k|470R)/, "value: 10R") : null)],
  ["Cut a wire", (t) => { const m = t.match(/\[([A-Za-z]\w*\.[\w+-]+), ([A-Za-z]\w*\.[\w+-]+)\]/); return m ? t.replace(m[0], `[${m[2]}]`) : null; }],
  ["Put two parts in one place", (t, c) => { const [a, b] = (c?.components || []).slice(-2); return a && b && read(t).has(["components", a.id]) && read(t).has(["components", b.id]) ? set(t, ["components", a.id, "position"], [b.position_mm.x + 1, b.position_mm.y + 1]) : null; }],
  ["Lose a bracket", (t) => { const i = t.lastIndexOf("]"); return i > 0 && /nets:/.test(t) ? t.replace(/(nets:\n[^\n]*?)\]/, "$1") : null; }],
];
const PARTBREAKS = [
  ["Mix up its voltages", (t) => t.replace(/v_supply_nom_v: .*/, "v_supply_nom_v: 99")],
  ["Lose a figure", (t) => t.replace(/\n +i_max_a: .*/, "")],
  ["Flatten its body", (t) => t.replace(/(dimensions_mm:\n +- ).*/, "$10")],
];

export async function bench(box, { from = "lamp" } = {}) {
  const S = { tab: "board", text: STARTERS.find((s) => s[0] === from)[2], part: "", partId: "mcp6002", sel: "", from: "", key: "board", stage: "", back: [], ahead: [], broke: "", moved: null, view: "build" };
  box.innerHTML = `<div class="lab oc oc-plate" data-tab="board" data-view="board">
    <div class="lab-top"><div class="oc-files" role="tablist" aria-label="The three formats">${FORMATS.map(([k, n, s]) => `<button type="button" role="tab" data-tab="${k}"><b>${n}</b><code>${k === "part" ? "ocspec: v1, v2" : SPECS[s].identifier}</code></button>`).join("")}</div>
      <div class="lab-acts"><label class="oc-box pick start"><span></span>${icon("down")}<select aria-label="Start from"></select></label>
        <button type="button" class="oc-btn bare" data-act="undo" aria-label="Undo">${icon("undo")}</button><button type="button" class="oc-btn bare" data-act="redo" aria-label="Redo">${icon("redo")}</button>
        <button type="button" class="oc-btn" data-act="copy" aria-label="Copy the file">${icon("copy")}<span>Copy</span></button><button type="button" class="oc-btn" data-act="save" aria-label="Save the file">${icon("export")}<span>Save</span></button><button type="button" class="oc-btn main" data-act="open">Open in the studio</button></div></div>
    <ol class="trail"></ol>
    <div class="oc-seg wide views" role="group" aria-label="Show"><button type="button" data-view="board">Board</button><button type="button" data-view="build">Build</button><button type="button" data-view="file">File</button></div>
    <div class="lab-in"><div class="lab-build"></div>
      <div class="lab-file oc-well"><div class="sheet"><pre aria-hidden="true"></pre><textarea spellcheck="false" autocomplete="off" autocapitalize="off" aria-label="The file"></textarea></div></div>
      <div class="lab-out"><div class="lab-board"><svg role="group" aria-label="The board from above"></svg><p class="tip oc-num"></p></div><div class="lab-says" aria-live="polite"></div></div></div>
    <p class="lab-foot"><span></span><span class="oc-num ver"></span></p></div>`;
  const q = (s) => box.querySelector(s), lab = q(".lab"), pre = q("pre"), area = q("textarea"), svg = q("svg[role=group]"), says = q(".lab-says"), tip = q(".tip"), trail = q(".trail"), side = q(".lab-build"), sheet = q(".lab-file"), pick = q(".start select");
  let E = null, out = null, f = read(S.text), timer = 0, dragging = null, held = null, failed = "", took = 0;

  /* ---- the file ---- */
  const text = () => (S.tab === "board" ? S.text : S.tab === "part" ? S.part : out?.recordText || "");
  const paint = () => {
    const t = text(), marks = {}; for (const i of out?.items || []) if (i.line && i.level !== "ok") marks[i.line] = marks[i.line] === "bad" ? "bad" : i.level;
    const p = S.tab === "board" && S.sel && (f.span(["components", S.sel]) || f.span(["sources", S.sel])), k = !p && S.key && S.tab !== "record" ? (S.tab === "board" ? f : out?.f)?.span([S.key]) : null, [a, b] = p || k || [0, -1];
    pre.innerHTML = t.split("\n").map((l, i) => `<span class="ln${marks[i + 1] ? ` ${marks[i + 1]}` : ""}${i + 1 >= a && i + 1 <= b ? " pick" : ""}">${tint(l)}\n</span>`).join("");
    if (area.value !== t) area.value = t; area.readOnly = S.tab === "record"; more();
  };
  const show = (n, soft) => { const r = pre.children[n - 1]; if (!r) return; const y = r.offsetTop; if (soft && y > sheet.scrollTop + 20 && y < sheet.scrollTop + sheet.clientHeight - 60) return; sheet.scrollTo({ top: Math.max(0, y - sheet.clientHeight * 0.3), behavior: calm.matches ? "auto" : "smooth" }); };
  const more = () => sheet.classList.toggle("more", sheet.scrollWidth - sheet.clientWidth - sheet.scrollLeft > 4); sheet.addEventListener("scroll", more, { passive: true }); new ResizeObserver(more).observe(sheet);
  const change = (t, { keep = false, broke = "", quiet = false } = {}) => {
    const k = S.tab === "part" ? "part" : "text"; if (t === S[k]) return;
    if (!keep) { S.back.push([S.tab, S[k]]); if (S.back.length > 200) S.back.shift(); S.ahead = []; }
    S[k] = t; S.broke = broke; S.moved = null; run(quiet);
  };
  const step = (a, b) => { const s = a.pop(); if (!s) return; const [tab, t] = s, k = tab === "part" ? "part" : "text"; b.push([tab, S[k]]); S.tab = tab; S[k] = t; S.broke = ""; run(); };

  /* ---- what the engine says ---- */
  const judge = () => {
    if (S.tab === "part") return judgePart();
    f = read(S.text);
    const items = [], add = (stage, level, message, line, code = "", who = "") => items.push({ stage, level, message, line, code, who }), strays = [], doc = f.value;
    const faults = f.fault || !doc || typeof doc !== "object" ? [] : check(SPECS.opencircuit.schema, doc, { strays });
    const R = E.board(S.text, 1.2, dragging ? 24 : 160);
    if (f.fault) { const raw = R.ok ? f.fault.message : R.error.message, open = raw.match(/expected ',' or '([\]}])'.*while parsing a flow \w+ at line (\d+)/); open ? add("format", "bad", `This line opens a ${open[1] === "]" ? "[" : "{"} and never closes it.`, +open[2]) : add("format", "bad", tidy(raw), R.error?.line || f.fault.line); }
    for (const x of faults) add("format", "bad", x.message, f.line(x.path));
    for (const x of strays) { const top = x.path.length === 1 && NEXT[x.key]; add("format", "near", top ? `${x.key} isn't in the published format yet. The engine reads it, so it may change.` : `The format has no key called ${x.path.join(".")}.${x.meant ? ` Did you mean ${x.meant}?` : ""} The engine skips it.`, f.line(x.path)); }
    const bad = items.some((i) => i.level === "bad");
    if (!R.ok) { const e = R.error, l = e.line || (e.component ? f.line([f.has(["components", e.component]) ? "components" : "sources", e.component]) : e.net ? f.line(["nets", e.net]) : 1); if (!items.some((i) => i.level === "bad" && Math.abs(i.line - l) < 2)) add("build", "bad", tidy(e.message), l, "", e.component || ""); }
    else {
      const place = (id, net) => (id ? f.line(f.has(["components", id]) ? ["components", id] : f.has(["sources", id]) ? ["sources", id] : ["uses", id.split("_")[0]]) : net ? f.line(["nets", net]) : f.line(["board"]));
      for (const n of R.notes) {
        const gap = n.match(/^Not routed: (.+): (\S+) to (\S+) \((.+)\)$/); if (!gap) continue;
        const id = gap[2].split(".")[0], net = f.has(["nets", gap[1]]);
        items.push({ stage: "build", level: "near", message: /locked or drawn by hand/.test(gap[4]) ? `The trace drawn for ${gap[1]} doesn't join ${gap[2]} to ${gap[3]}.` : `${gap[2]} isn't joined to ${gap[3]}. ${gap[4][0].toUpperCase()}${gap[4].slice(1)}.`, line: net ? place("", gap[1]) : place(id), code: "", who: id, raw: n });
      }
      for (const n of R.notes) if (!/^(Expanded|Normalized|Not routed)/.test(n)) { const m = n.match(/^Net '([^']+)'/); add("build", "near", tidy(n).replace(/'/g, ""), m ? f.line(["nets", m[1]]) : 1); }
      for (const v of R.rules.violations) if (v.severity !== "info") items.push({ stage: "rules", level: v.severity === "error" ? "bad" : "near", message: PLAIN[v.code]?.(v.message) || tidy(v.message), line: place(v.component_id, v.net_name), code: v.code, who: v.component_id || "", raw: v.message });
      for (const x of R.order.faults) { const id = (x.detail.match(/([A-Za-z]\w*)\.\S+?\.?$/) || x.detail.match(/^(\w+) \(/) || [])[1] || ""; items.push({ stage: "order", level: "bad", message: fault(x), line: place(id && R.circuit.components.some((c) => c.id === id) ? id : "", f.has(["nets", x.nets[0]]) ? x.nets[0] : ""), code: "", who: id, raw: x.detail }); }
      R.assertions.outcomes.forEach((o, i) => { const t = doc.assertions?.[i] || {}; items.push({ stage: "tests", level: o.passed ? "ok" : "bad", message: found(t, o), line: f.line(["assertions", i]), code: o.id, who: o.passed ? "" : t.component || "", raw: o.detail }); });
    }
    let rec = "", recFaults = [];
    if (R.ok) { rec = R.record ? JSON.stringify(JSON.parse(R.record), null, 2) : ""; if (rec) recFaults = check(SPECS["design-ir"].schema, JSON.parse(rec)); for (const x of recFaults) add("record", "bad", x.message, 1); }
    out = { ...out, R, ok: R.ok, good: R.ok ? R : out?.good, items, recordText: rec, bad };
    if (S.tab === "record") out.items = items.filter((i) => i.stage === "record");
    const n = (s, l) => items.filter((i) => i.stage === s && i.level === l).length, st = (s, say, reached = true) => ({ s, level: !reached ? "wait" : n(s, "bad") ? "bad" : n(s, "near") ? "near" : "ok", say: !reached ? "Not reached" : n(s, "bad") ? many(n(s, "bad"), "fault") : n(s, "near") ? many(n(s, "near"), "warning") : say });
    const c = R.circuit;
    out.stages = [["Format", "format", st("format", "Matches the schema")], ["Build", "build", !R.ok && !n("build", "bad") ? { level: "wait", say: "Waits on the format" } : st("build", c ? `${many(c.components.length, "part")}, ${many(c.nets.length, "net")}` : "")], ["Rules", "rules", st("rules", "Nothing broken", R.ok)], ["Tests", "tests", st("tests", R.ok && !R.assertions.total ? "None written" : R.ok ? `${R.assertions.passed} of ${R.assertions.total} pass` : "", R.ok)], ["Record", "record", st("record", R.ok ? R.hash.source.slice(0, 8) : "", R.ok && !!rec)], ["Order", "order", st("order", "Safe to make", R.ok)]];
  };
  const judgePart = () => {
    const F = read(S.part), items = [], strays = [], faults = F.fault ? [] : check(SPECS.ocspec.schema, F.value, { strays }), R = E.part(S.part);
    if (F.fault) items.push({ stage: "format", level: "bad", message: tidy(F.fault.message), line: F.fault.line });
    for (const x of faults) items.push({ stage: "format", level: "bad", message: x.message, line: F.line(x.path) });
    for (const x of strays) items.push({ stage: "format", level: "near", message: `The format has no key called ${x.path.join(".")}.${x.meant ? ` Did you mean ${x.meant}?` : ""}`, line: F.line(x.path) });
    if (!R.ok && !items.some((i) => i.level === "bad")) items.push({ stage: "checks", level: "bad", message: tidy(R.error.message), line: 1 });
    for (const x of R.report?.issues || []) { const v = F.value?.ratings || {}, named = x.field === "ratings.v_supply" ? (v.v_supply_nom_v >= v.v_supply_min_v && v.v_supply_nom_v <= v.v_supply_max_v ? "ratings.v_supply_min_v" : "ratings.v_supply_nom_v") : x.field, p = named.split(/[.[\]]+/).filter(Boolean).map((k) => (/^\d+$/.test(k) ? +k : k)), path = F.has(p) ? p : [p[0], ...Object.keys(F.value?.[p[0]] || {}).filter((k) => k.startsWith(p[1] || "\0")).slice(0, 1)]; items.push({ stage: "checks", level: x.severity === "error" ? "bad" : "near", message: partly(x.message), line: F.line(path), raw: `${x.message} ${x.remediation || ""}` }); }
    const n = (s, l) => items.filter((i) => i.stage === s && i.level === l).length, r = R.report;
    out = { ...out, part: R.part || F.value, P: R, f: F, items, stages: [["Format", "format", { level: n("format", "bad") ? "bad" : n("format", "near") ? "near" : "ok", say: n("format", "bad") ? many(n("format", "bad"), "fault") : "Matches the schema" }], ["Checks", "checks", r ? { level: r.valid ? (n("checks", "near") ? "near" : "ok") : "bad", say: `${r.checks_passed} of ${r.checks_total} pass` } : { level: "wait", say: "Not reached" }], ["Ready", "ready", r?.valid ? { level: "ok", say: "Can go on a board" } : { level: "wait", say: "Not reached" }]] };
  };

  const words = () => {
    const last = out.stages.findIndex(([, , s]) => s.level === "bad"), html = out.stages.map(([n, k, s], i) => `<li class="${s.level}${S.stage === k ? " on" : ""}"><button type="button" data-stage="${k}" aria-pressed="${S.stage === k}"><i></i><b>${n}</b><span class="oc-num">${esc(s.say)}</span></button></li>`).join("");
    if (trail.innerHTML !== html) trail.innerHTML = html; trail.style.setProperty("--n", out.stages.length); trail.dataset.last = last;
    const every = out.items.filter((i) => !S.stage || i.stage === S.stage), rank = { bad: 0, near: 1, ok: 2 }, items = [...every].sort((a, b) => rank[a.level] - rank[b.level]);
    const breaks = S.tab === "board" ? BREAKS : S.tab === "part" ? PARTBREAKS : [];
    const row = (i) => `<li class="${i.level}"><button type="button" data-line="${i.line || 1}" data-who="${esc(i.who || "")}" title="${esc(i.raw || "")}">${icon(i.level === "ok" ? "check" : i.level === "bad" ? "fault" : "spot")}<span>${esc(i.message)}</span><em class="oc-num">${i.code ? `${esc(i.code)}<br />` : ""}line ${i.line || 1}</em></button></li>`;
    // One cause can say the same thing about every part. Past three, the rest fold away under the first.
    const kinds = new Map(), said = new Set(); for (const i of items) { const once = `${i.stage} ${i.line} ${i.message}`; if (i.level !== "ok" && said.has(once)) continue; said.add(once); const k = i.level === "ok" ? i : `${i.stage} ${i.level} ${i.code || i.message.replace(/\S*[\d.]\S*/g, "")}`; kinds.set(k, [...(kinds.get(k) || []), i]); }
    const rows = [...kinds.values()].map((g) => (g.length > 3 ? `${row(g[0])}<li class="rest"><details><summary>${g.length - 1} more like it</summary><ul>${g.slice(1).map(row).join("")}</ul></details></li>` : g.map(row).join(""))).join("");
    const h = out.good?.hash, was = S.moved;
    says.innerHTML = S.tab === "record"
      ? `<div class="proof"><p>Two hashes, so two people can prove they have the same design, or the same circuit on a different board.</p><dl>${[["Design", h?.source, was?.source], ["Circuit", h?.circuit, was?.circuit]].map(([n, now, old]) => `<div class="${old && old !== now ? "changed" : ""}"><dt>${n}</dt><dd class="oc-num">${esc(now || "")}</dd><dd class="how">${!old ? "" : old === now ? "The same" : "Changed"}</dd></div>`).join("")}</dl><div class="tries"><button type="button" class="oc-btn" data-act="shift">Move a part</button><button type="button" class="oc-btn" data-act="swap">Change a value</button></div></div>`
      : `<ul>${rows || `<li class="ok"><p>${icon("check")}<span>${S.stage ? "Nothing to say here." : S.tab === "part" ? "Every check passes. A board can use this part." : "Nothing wrong. This board is ready to go on."}</span></p></li>`}</ul>
         <div class="tries"><b>${S.broke ? "That broke it." : "Break it:"}</b>${S.broke ? `<button type="button" class="oc-btn" data-act="undo">${icon("undo")}Put it back</button>` : breaks.map(([n, fn], i) => { let can = null; try { can = fn(text(), out.good?.circuit); } catch { /* nothing to break */ } return can && can !== text() ? `<button type="button" class="oc-btn" data-break="${i}">${n}</button>` : ""; }).join("")}</div>`;
  };

  /* ---- the board ---- */
  const picture = () => {
    if (S.tab === "part") { if (out.part?.package?.dimensions_mm) { const [v, h] = drawPart(out.part); svg.setAttribute("viewBox", v.join(" ")); svg.innerHTML = h; } tip.textContent = [out.part?.name, out.part?.manufacturer].filter(Boolean).join(", "); return; }
    const g = out.good; if (!g) return;
    if (!dragging) svg.setAttribute("viewBox", frame(g.circuit.board).join(" "));
    const hit = (l) => new Set(out.items.filter((i) => i.level === l && i.who).map((i) => i.who));
    svg.innerHTML = draw(g.circuit, g.run, { pads: g.pads, sel: S.sel, from: S.from, faults: hit("bad"), near: hit("near") });
    lab.classList.toggle("stale", !out.ok); hint();
  };
  const val = (v, u) => { const a = Math.abs(v), [m, p] = a >= 1 || a === 0 ? [1, ""] : a >= 1e-3 ? [1e3, "m"] : [1e6, "µ"]; return `${+(v * m).toPrecision(3)} ${p}${u}`; };
  const hint = (id, net) => {
    const g = out?.good; if (!g || S.tab === "part") return; const c = g.circuit.components.find((x) => x.id === (id || S.sel)), s = c && g.run.last.component_states[c.id];
    tip.textContent = !out.ok ? "The last board that built" : S.from ? `${S.from}: now choose the pin it joins` : net ? `${net}: ${val(g.run.last.node_voltages_v[net] || 0, "V")}` : c ? `${c.id}, ${c.label || c.kind}: ${val(s?.voltage_drop_v || 0, "V")}, ${val(s?.current_a || 0, "A")}, ${(s?.temperature_c || 25).toFixed(0)} °C` : "Drag a part. Join two pins. Pull the corner.";
  };
  const live = () => { // Lamps that change with time play back what the engine worked out.
    const g = out?.good, L = g && S.tab !== "part" && Object.entries(g.run.lamps).filter(([, v]) => Math.max(...v) - Math.min(...v) > 0.05 && v.length > 4);
    if (L?.length && !dragging && !calm.matches && seen) { const T = (performance.now() / 1000) % g.run.seconds; for (const [id, v] of L) svg.querySelector(`[data-part="${CSS.escape(id)}"]`)?.style.setProperty("--lum", Math.min(1, v[Math.floor((T / g.run.seconds) * v.length)] * 1.5).toFixed(2)); }
    held = L?.length && seen ? requestAnimationFrame(live) : null;
  };
  const run = (quick) => {
    if (!E) { paint(); return; }
    const began = performance.now(); try { judge(); took = performance.now() - began; } catch (e) { console.error(e); out = { ...out, ok: false, stages: out?.stages || [], items: [{ stage: "format", level: "bad", message: "The page couldn't check this file.", line: 1 }] }; }
    if (S.sel && !out.good?.circuit.components.some((c) => c.id === S.sel)) S.sel = "";
    lab.dataset.tab = S.tab; paint(); words(); picture();
    if (!quick) { const y = side.scrollTop; panel.draw(); side.scrollTop = y; tabs(); }
    if (!held) held = requestAnimationFrame(live);
  };
  const tabs = () => {
    box.querySelectorAll("[role=tab]").forEach((b) => { b.setAttribute("aria-selected", b.dataset.tab === S.tab); b.tabIndex = b.dataset.tab === S.tab ? 0 : -1; });
    box.querySelectorAll(".views button").forEach((b) => b.setAttribute("aria-pressed", b.dataset.view === lab.dataset.view));
    const s = SPECS[FORMATS.find((x) => x[0] === S.tab)[2]];
    q(".lab-foot span").innerHTML = `<b>${STATUS[s.status]}</b> ${s.channel}. ${s.status === "alpha" ? "It will change." : "It changes only if something is wrong."} ${S.tab === "part" && out?.part?.ocspec === "v1" ? "This part is written in version 1, which version 2 still reads. " : ""}<a href="https://github.com/castlemilk/opencircuit/blob/main/${s.doc}">Read the spec</a> <a href="https://github.com/castlemilk/opencircuit/blob/main/${s.file}">JSON Schema</a>`;
    q(".ver").textContent = E ? `Engine ${E.version}, in this page. Checked in ${Math.max(1, Math.round(took))} ms` : `Engine ${RELEASE}`;
    const opts = S.tab === "part" ? panel.list().map((p) => [p.part_id, p.name]) : STARTERS.map(([k, n]) => [k, n]), now = S.tab === "part" ? S.partId : S.start || from;
    pick.innerHTML = opts.map(([k, n]) => `<option value="${esc(k)}"${k === now ? " selected" : ""}>${esc(n)}</option>`).join(""); q(".start span").textContent = opts.find((o) => o[0] === now)?.[1] || "Start from";
    q("[data-act=undo]").disabled = !S.back.length; q("[data-act=redo]").disabled = !S.ahead.length; q("[data-act=open]").hidden = S.tab === "part";
  };

  /* ---- hands ---- */
  const api = {
    S, get f() { return S.tab === "part" ? out?.f : f; }, get out() { return out; }, get E() { return E; }, change, again: () => run(),
    set: (path, v, o) => change(set(text(), path, v), o), drop: (path) => change(drop(text(), path)),
    key: (k) => { S.key = k; S.sel = ""; paint(); panel.draw(); picture(); const l = api.f?.has?.([k]) && api.f.line([k]); if (l) show(l, true); else if (S.tab === "record") { const i = text().split("\n").findIndex((x) => x.startsWith(`  "${k}"`)); if (i >= 0) { show(i + 1); pre.children[i].classList.add("pick"); } } },
    select: (id, scroll = true) => { S.sel = id; if (id) S.key = f.has(["sources", id]) ? "sources" : "components"; paint(); picture(); panel.draw(); if (id && scroll) show(f.line([S.key, id]), true); },
    load: (id) => { S.partId = id; change(E.source(id)); },
    /** The clear place nearest to `want` for a part this big, keeping off the edges, the corners and the other parts. Null when the board is full. */
    spot: (want = [0, 0], [hx, hy] = [3.8, 2.6], skip = "") => {
      const g = out?.good?.circuit, b = g?.board || { width_mm: 46, height_mm: 30 }, W = b.width_mm / 2, H = b.height_mm / 2, X = Math.floor(W - hx - 1.6), Y = Math.floor(H - hy - 1.6), big = Math.max(hx, hy) + 2.6; let best = null, far = 1e9;
      for (let y = -Y; y <= Y; y++) for (let x = -X; x <= X; x++) {
        const d = Math.hypot(x - want[0], y - want[1]); if (d >= far || Math.hypot(W - 5 - Math.abs(x), H - 5 - Math.abs(y)) < big) continue;
        if ((g?.components || []).every((c) => { if (c.id === skip) return true; const [sx, sy] = court(c); return Math.abs(x - c.position_mm.x) > sx + hx + 0.2 || Math.abs(y - c.position_mm.y) > sy + hy + 1.6; })) { far = d; best = [x, y]; }
      }
      return best;
    },
    free: (p) => { const has = new Set([...Object.keys(f.value.components || {}), ...Object.keys(f.value.sources || {}), ...Object.keys(f.value.uses || {})]); if (!/\d$/.test(p) && p.length > 2 && !has.has(p)) return p; let i = 1; while (has.has(p + i)) i++; return p + i; },
  };
  const panel = builder(side, api);
  /** Put a pin on another pin's net, starting a net when neither has one. */
  const join = (a, b) => {
    if (a === b) return; let t = S.text; const nets = f.value.nets || {}, on = (p) => Object.keys(nets).find((k) => (nets[k] || []).includes(p)) || out.good.circuit.nets.find((x) => x.connections.includes(p))?.name;
    const B = on(b), A = on(a); if (A && A === B) return;
    const take = (p, n) => { if (!n || !nets[n]) return; const l = nets[n].filter((x) => x !== p); t = l.length ? set(t, ["nets", n], l) : drop(t, ["nets", n]); };
    if (B) { take(a, A); t = set(t, ["nets", B], [...(read(t).value.nets?.[B] || []), a]); } else if (A) t = set(t, ["nets", A], [...nets[A], b]);
    else { let i = 1; while (nets[`N${i}`]) i++; t = set(t, ["nets", `N${i}`], [a, b]); }
    change(t);
  };
  const where = (e) => { const m = svg.getScreenCTM().inverse(), p = new DOMPoint(e.clientX, e.clientY).matrixTransform(m); return [p.x, p.y]; };
  const own = (id) => (f.has(["components", id]) ? ["components", id] : f.has(["sources", id]) ? ["sources", id] : null);
  svg.addEventListener("pointerdown", (e) => {
    if (S.tab === "part" || !out?.ok || e.button) return;
    const pad = e.target.closest("[data-pad]"), part = e.target.closest("[data-part]"), corner = e.target.closest("[data-corner]");
    if (pad && (S.from || !part)) { const p = pad.dataset.pad; if (S.from) { const a = S.from; S.from = ""; a === p ? picture() : join(a, p); } else { S.from = p; picture(); } e.preventDefault(); return; }
    S.from = "";
    if (corner) dragging = { corner: true, start: S.text };
    else if (part) { const id = part.dataset.part, c = out.good.circuit.components.find((x) => x.id === id), [x, y] = where(e); api.select(id); if (own(id)) dragging = { id, dx: c.position_mm.x - x, dy: c.position_mm.y - y, start: S.text }; }
    else { api.select(""); return; }
    if (dragging) { svg.setPointerCapture(e.pointerId); e.preventDefault(); }
  });
  let due = 0;
  svg.addEventListener("pointermove", (e) => {
    if (!dragging) { const p = e.target.closest("[data-part]"), t = e.target.closest("[data-net]"); svg.querySelectorAll(".net.hot").forEach((x) => x.classList.remove("hot")); if (t?.dataset.net) svg.querySelectorAll(`.net[data-net="${CSS.escape(t.dataset.net)}"]`).forEach((x) => x.classList.add("hot")); hint(p?.dataset.part, t?.dataset.net); return; }
    const [x, y] = where(e); cancelAnimationFrame(due);
    due = requestAnimationFrame(() => {
      if (!dragging) return; const b = out.good.circuit.board, lim = (v, m) => Math.max(-m, Math.min(m, v)); let t = S.text;
      if (dragging.corner) { t = set(t, ["board", "width_mm"], Math.max(16, Math.min(160, round(x * 2, 2)))); t = set(t, ["board", "height_mm"], Math.max(12, Math.min(120, round(y * 2, 2)))); }
      else t = set(t, [...own(dragging.id), "position"], [round(lim(x + dragging.dx, b.width_mm / 2)), round(lim(y + dragging.dy, b.height_mm / 2))]);
      if (t === S.text) return; S.text = t; S.broke = "";
      // A big board takes too long to route again on every move. Its part follows the pointer, and the rest catches up when it's let go.
      if (took < 90 || dragging.corner) return run(true);
      const c = out.good.circuit.components.find((p) => p.id === dragging.id), to = read(t).value, q = (to.components?.[c.id] || to.sources?.[c.id]).position; for (const e of svg.querySelectorAll(`[data-part="${CSS.escape(c.id)}"], [data-of="${CSS.escape(c.id)}"]`)) e.style.translate = `${q[0] - c.position_mm.x}px ${q[1] - c.position_mm.y}px`;
    });
  });
  const release = () => { if (!dragging) return; const d = dragging; dragging = null; if (S.text !== d.start) { S.back.push(["board", d.start]); S.ahead = []; } run(); };
  svg.addEventListener("pointerup", release); svg.addEventListener("pointercancel", release); svg.addEventListener("pointerleave", () => dragging || hint());
  svg.addEventListener("keydown", (e) => {
    const part = e.target.closest("[data-part]")?.dataset.part, corner = e.target.closest("[data-corner]"), d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]; if (!part && !corner) return;
    if (part && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); api.select(part); }
    const o = part && own(part), c = part && out.good.circuit.components.find((x) => x.id === part), b = out.good.circuit.board; let t = null;
    if (d && o) t = set(S.text, [...o, "position"], [c.position_mm.x + d[0], c.position_mm.y + d[1]]); else if (d && corner) t = set(set(S.text, ["board", "width_mm"], Math.max(16, b.width_mm + 2 * d[0])), ["board", "height_mm"], Math.max(12, b.height_mm + 2 * d[1]));
    else if (o && e.key.toLowerCase() === "r") t = set(S.text, [...o, "rotation"], ((c.rotation_deg || 0) + 90) % 360); else if (o && (e.key === "Delete" || e.key === "Backspace")) { panel.remove(part); e.preventDefault(); return; }
    if (t) { e.preventDefault(); change(t); svg.querySelector(corner ? "[data-corner]" : `[data-part="${CSS.escape(part)}"]`)?.focus(); }
  });
  area.addEventListener("input", () => { const t = area.value, k = S.tab === "part" ? "part" : "text"; const old = S[k]; S[k] = t; f = S.tab === "part" ? f : read(t); if (!area.dataset.mark) { S.back.push([S.tab, old]); S.ahead = []; area.dataset.mark = "1"; } pre.innerHTML = t.split("\n").map((l) => `<span class="ln">${tint(l)}\n</span>`).join(""); clearTimeout(timer); timer = setTimeout(() => { delete area.dataset.mark; S.broke = ""; S.moved = null; run(); }, 260); });
  area.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "z") { e.preventDefault(); clearTimeout(timer); delete area.dataset.mark; e.shiftKey ? step(S.ahead, S.back) : step(S.back, S.ahead); }
  });
  area.addEventListener("click", () => { if (S.tab !== "board") return; const l = area.value.slice(0, area.selectionStart).split("\n").length; for (const g of ["components", "sources"]) for (const id of Object.keys(f.value[g] || {})) { const s = f.span([g, id]); if (s && l >= s[0] && l <= s[1] && id !== S.sel) { api.select(id, false); return; } } });

  const say = (b, w) => { const s = b.querySelector("span") || b, t = s.textContent; s.textContent = w; setTimeout(() => (s.textContent = t), 1600); };
  const save = () => { const a = document.createElement("a"), id = S.tab === "part" ? out.part?.part_id || "part" : f.value.id || "board"; a.href = URL.createObjectURL(new Blob([text()], { type: "text/plain" })); a.download = S.tab === "part" ? `${id}.ocspec.yaml` : S.tab === "record" ? `${id}.design.json` : `${id}.oc.yaml`; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 4000); };
  const acts = {
    undo: () => step(S.back, S.ahead), redo: () => step(S.ahead, S.back), save,
    copy: async (b) => { try { await navigator.clipboard.writeText(text()); say(b, "Copied"); } catch { area.focus(); area.select(); say(b, "Press Ctrl C"); } },
    open: (b) => { const r = openInStudio(S.text, out.good?.circuit); if (r) location.href = r; else { save(); say(b, "Saved. Open it in the studio"); } },
    shift: () => { const c = out.good.circuit.components.find((x) => own(x.id)); if (!c) return; const h = out.good.hash; change(set(S.text, [...own(c.id), "position"], [c.position_mm.x, c.position_mm.y + (c.position_mm.y > 0 ? -1 : 1)])); S.moved = h; words(); },
    swap: () => { const c = out.good.circuit.components.find((x) => x.kind === "resistor" && own(x.id)); if (!c) return; const h = out.good.hash; change(set(S.text, [...own(c.id), "value"], c.params.primary_value === 470 ? "330R" : 470)); S.moved = h; words(); },
  };
  box.addEventListener("click", (e) => {
    const b = e.target.closest("button"); if (!b || !box.contains(b)) return; const d = b.dataset;
    if (d.act) acts[d.act]?.(b);
    else if (d.tab) go(d.tab);
    else if (d.view) { lab.dataset.view = d.view; tabs(); }
    else if (d.stage) { S.stage = S.stage === d.stage ? "" : d.stage; words(); }
    else if (d.line) { if (d.who) api.select(d.who, false); if (getComputedStyle(q(".views")).display !== "none") { lab.dataset.view = "file"; tabs(); } show(+d.line); const r = pre.children[+d.line - 1]; r?.classList.add("flash"); setTimeout(() => r?.classList.remove("flash"), 900); }
    else if (d.break) { const [n, fn] = (S.tab === "part" ? PARTBREAKS : BREAKS)[+d.break], t = fn(text(), out.good?.circuit); if (t) { S.stage = ""; change(t, { broke: n }); const i = out.items.find((x) => x.level !== "ok"); if (i) show(i.line, true); } }
  });
  const go = (t) => { S.tab = t; S.stage = ""; S.sel = ""; S.key = t === "part" ? "ratings" : t === "record" ? "source_sha256" : "board"; if (t === "part" && !S.part) S.part = E.source(S.partId); sheet.scrollTop = 0; run(); };
  q("[role=tablist]").addEventListener("keydown", (e) => { const i = FORMATS.findIndex((x) => x[0] === S.tab), k = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (k) { const t = FORMATS[(i + k + 3) % 3][0]; go(t); q(`[role=tab][data-tab=${t}]`).focus(); } });
  pick.addEventListener("change", () => {
    if (S.tab === "part") return api.load(pick.value);
    const s = STARTERS.find((x) => x[0] === pick.value); const t = s[2];
    S.start = s[0]; if (S.tab !== "board") S.tab = "board"; S.sel = ""; S.stage = ""; S.key = "board"; sheet.scrollTop = 0; change(t); });

  // The wall of parts further down the page can open one here.
  box.addEventListener("part", (e) => { S.tab = "part"; S.stage = ""; S.sel = ""; S.key = "ratings"; sheet.scrollTop = 0; S.part = ""; lab.dataset.view = "file"; tabs(); api.load(e.detail); });
  let seen = true; new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen && !held) held = requestAnimationFrame(live); }).observe(lab);
  paint(); tabs(); lab.classList.add("waking");
  try { E = await engine(); } catch (e) { console.warn("The engine didn't load", e); failed = "The engine didn't load, so nothing here is checked. You can still read the format and copy the file."; }
  lab.classList.remove("waking"); if (failed) { says.innerHTML = `<ul><li class="near"><p>${icon("spot")}<span>${failed}</span></p></li></ul>`; lab.classList.add("asleep"); return null; }
  run(); return api;
}

function tint(l) {
  const c = l.search(/(^|\s)#/), code = c < 0 ? l : l.slice(0, c), rest = c < 0 ? "" : l.slice(c);
  return esc(code).replace(/^(\s*(?:- )?)([\w.+-]+|&quot;[^&]*&quot;)(:)/, '$1<b>$2</b><i>$3</i>').replace(/([{,] *)([\w.+-]+)(:)/g, '$1<b>$2</b><i>$3</i>').replace(/([{}[\],])/g, "<i>$1</i>") + (rest ? `<s>${esc(rest)}</s>` : "");
}

/** The studio keeps work in this browser. Add this board to it and give back the studio's address, or nothing when the studio lives elsewhere. */
function openInStudio(yaml, c) {
  const link = document.querySelector("a[data-studio]"), to = new URL(link ? link.href : "./index.html", location.href); if (to.origin !== location.origin) return "";
  try {
    const key = "opencircuit_projects_v2", saved = JSON.parse(localStorage.getItem(key) || "null"), now = Date.now(), id = `c_${Date.now().toString(36)}`;
    const it = { id, name: c?.name || "My board", presetId: null, style: c?.board.style || "pcb", mask: c?.board.solder_mask || "matte_obsidian", partsCount: c?.components.length || 0, netsCount: c?.nets.length || 0, widthMm: c?.board.width_mm || 46, heightMm: c?.board.height_mm || 30, layers: c?.board.layer_count || 2, yaml, storyId: "", storyDone: [], snapshots: [], updatedAt: now };
    const all = saved?.projects?.length ? saved : { version: 3, projects: [] }; let p = all.projects.find((x) => x.id === "p_from_site");
    if (!p) { p = { id: "p_from_site", name: "From the website", description: "Boards you started on the landing page.", storyId: "", createdAt: now, updatedAt: now, activeCircuitId: id, circuits: [] }; all.projects.unshift(p); }
    p.circuits.unshift(it); p.activeCircuitId = id; p.updatedAt = now; all.activeProjectId = p.id; localStorage.setItem(key, JSON.stringify(all)); return to.href;
  } catch { return ""; }
}

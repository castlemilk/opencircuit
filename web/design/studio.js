// The frame round the studio: the rail, the stack of layers, the status line and the side panels' widths.
// It drives the studio through its own buttons and tabs, so a place on the rail does nothing a person could not do by hand.
import { stack } from "./draw.js";
const $ = (s) => document.querySelector(s), tap = (s) => $(s)?.click(), stage = $("#stage"), app = $("#app");
const view = (v) => { const b = $(`#view-tab-group [data-view="${v}"]`); if (b && !b.classList.contains("active")) b.click(); };
const left = (t) => { if (stage.dataset.leftOpen !== "true") tap("#btn-toggle-left"); tap(`#left-tabs [data-left-tab="${t}"]`); };
const right = (t) => { if (stage.dataset.rightOpen !== "true") tap("#btn-toggle-right"); tap(`#tools-tabs [data-tool="${t}"]`); };
const bench = (on) => { if ($("#scope-bench").classList.contains("hidden") === on) tap("#btn-scope-bench"); };
const PLACES = {
  boards: { once: true, go: () => tap("#btn-project-switcher") },
  draw: { go: () => { view("2d"); left("insert"); } },
  board: { go: () => { view("3d"); left("layers"); right("layout"); } },
  run: { go: () => { bench(true); right("perf"); } },
  check: { go: () => right("drc") },
  make: { go: () => right("bom") },
  agent: { once: true, go: () => tap("#btn-mcp-modal") },
  system: { go: () => { right("drc"); $("#btn-verify-system")?.scrollIntoView({ block: "center" }); } },
  history: { go: () => { left("project"); $("#project-snapshots-list")?.scrollIntoView({ block: "center" }); } },
};
let at = "board";
const paint = () => { const all = [...document.querySelectorAll(".wb-rail [data-place]")], k = all.findIndex((b) => b.dataset.place === at); all.forEach((b, i) => { b.toggleAttribute("aria-current", i === k); if (i === k) b.setAttribute("aria-current", "page"); b.classList.toggle("past", i < k); }); };
const be = (p) => { if (at !== p) { at = p; paint(); } };
for (const b of document.querySelectorAll(".wb-rail [data-place]")) b.addEventListener("click", () => { const p = PLACES[b.dataset.place]; p.go(); if (!p.once) be(b.dataset.place); });
$("#btn-make")?.addEventListener("click", () => { PLACES.make.go(); be("make"); });
$("#st-faults")?.addEventListener("click", () => { PLACES.check.go(); be("check"); });
/* moving by hand keeps the rail honest */
$("#view-tab-group")?.addEventListener("click", (e) => { const v = e.target.closest("[data-view]")?.dataset.view; if (e.isTrusted && v) be(v === "2d" ? "draw" : "board"); });
$("#tools-tabs")?.addEventListener("click", (e) => { const t = e.target.closest("[data-tool]")?.dataset.tool; if (e.isTrusted && t) be({ drc: "check", bom: "make", perf: "run", layout: "board" }[t] || at); });
paint();

/* a small screen shows one sheet at a time, and starts with none */
const small = matchMedia("(max-width: 780px)"), shut = (side) => { if (stage.dataset[side + "Open"] === "true") tap("#btn-toggle-" + side); };
const tidy = () => { if (small.matches) { shut("left"); shut("right"); } }; tidy(); small.addEventListener?.("change", tidy);
new MutationObserver((l) => { if (!small.matches) return; for (const m of l) { const s = m.attributeName === "data-left-open" ? "left" : "right"; if (stage.dataset[s + "Open"] === "true") shut(s === "left" ? "right" : "left"); } }).observe(stage, { attributes: true, attributeFilter: ["data-left-open", "data-right-open"] });
document.querySelector("#viewport-area")?.addEventListener("pointerdown", tidy);

/* the stack is a picture of the layer list, and a way to switch a layer on or off */
const LAYERS = ["top", "inner1", "inner2", "bot"], box = $("#layer-stack");
const rowOf = (l) => $(`.layer-row[data-layer-toggle="${l}"]`), eye = (l) => rowOf(l)?.querySelector(".eye-btn");
let up = 1, shown = "";
const drawStack = () => { const off = LAYERS.map((l, i) => (eye(l) && !eye(l).classList.contains("active") ? i + 1 : 0)).filter(Boolean), key = up + ":" + off; if (key === shown || !box) return; shown = key; box.innerHTML = stack(up, { off }); };
LAYERS.forEach((l, i) => rowOf(l)?.addEventListener("pointerenter", () => { up = i + 1; drawStack(); }));
box?.addEventListener("click", (e) => { const r = box.querySelector("svg").getBoundingClientRect(), y = (e.clientY - r.top) / r.height * 116, i = Math.min(3, Math.max(0, Math.round((y - 40) / 17))); up = i + 1; eye(LAYERS[i])?.click(); requestAnimationFrame(drawStack); });

/* status line */
const set = (id, t) => { const e = document.getElementById(id); if (e && e.textContent !== t) e.textContent = t; };
const n = (v, one, many) => `${v} ${v === 1 ? one : many}`;
const tick = () => {
  drawStack(); const s = window.__opencircuitState, c = s?.circuit; if (!c) return;
  set("st-parts", n(c.components?.length || 0, "part", "parts")); set("st-nets", n(c.nets?.length || 0, "net", "nets"));
  const bad = s.drcReport?.error_count ?? 0, f = $("#st-faults"), b = $("#rail-faults"); set("st-faults", s.drcReport ? (bad ? n(bad, "fault", "faults") : "No faults") : ""); f.classList.toggle("bad", bad > 0); b.hidden = !bad; b.textContent = bad;
  const w = c.board?.width_mm, h = c.board?.height_mm; set("st-board", w && h ? `${Math.round(w)} × ${Math.round(h)} mm` : "");
  const p = stage.dataset.inspecting === "true" ? s.engine?.selected_component?.() : ""; set("st-pick", p ? `${p} picked` : "Nothing picked");
  set("st-layer", { "3d": "Board", "2d": "Schematic", split: "Board and schematic" }[s.activeView] || "");
};
setInterval(tick, 400);

/* panel widths, kept between visits */
const KEY = "oc-panel-widths"; let w = {}; try { w = JSON.parse(localStorage.getItem(KEY)) || {}; } catch {}
const put = () => { for (const k of ["left", "side"]) if (w[k]) app.style.setProperty("--" + k, w[k] + "px"); }; put();
for (const g of document.querySelectorAll("[data-grip]")) {
  const k = g.dataset.grip === "left" ? "left" : "side", panel = $(k === "left" ? "#left-panel" : "#right-panel"), dir = k === "left" ? 1 : -1;
  const size = (v) => { w[k] = Math.round(Math.min(480, Math.max(220, v))); put(); };
  g.tabIndex = 0; g.setAttribute("aria-orientation", "vertical");
  g.addEventListener("pointerdown", (e) => { e.preventDefault(); const x = e.clientX, a = panel.offsetWidth; stage.classList.add("is-sizing"); g.setPointerCapture(e.pointerId); const mv = (m) => size(a + dir * (m.clientX - x)); g.addEventListener("pointermove", mv); g.addEventListener("pointerup", () => { g.removeEventListener("pointermove", mv); stage.classList.remove("is-sizing"); try { localStorage.setItem(KEY, JSON.stringify(w)); } catch {} }, { once: true }); });
  g.addEventListener("keydown", (e) => { const s = { ArrowLeft: -16, ArrowRight: 16 }[e.key]; if (s) { e.preventDefault(); size(panel.offsetWidth + dir * s); } });
  g.addEventListener("dblclick", () => { delete w[k]; app.style.removeProperty("--" + k); try { localStorage.setItem(KEY, JSON.stringify(w)); } catch {} });
}

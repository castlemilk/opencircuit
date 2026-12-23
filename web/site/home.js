// The landing page. Each part starts on its own, so one that fails leaves the rest working.
import { relight } from "./relight.js";
import "./chrome.js";

const $ = (q, el = document) => el.querySelector(q), $$ = (q, el = document) => [...el.querySelectorAll(q)];
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
const part = (name, f) => { try { const r = f(); r?.catch?.((e) => console.warn(name, e)); } catch (e) { console.warn(name, e); } };
const phone = matchMedia("(max-width: 900px)").matches;
/** Runs `f` once, when someone gets near the element. */
const near = (sel, margin, f) => { const el = $(sel); if (!el) return; if (!("IntersectionObserver" in window)) return f(el); new IntersectionObserver((e, o) => { if (e.some((x) => x.isIntersecting)) { o.disconnect(); f(el); } }, { rootMargin: `${margin} 0px` }).observe(el); };
/** Runs `f` on scroll, but only while its section is on screen or about to be. */
const scrolls = new Set();
const whileNear = (el, f) => { if (!("IntersectionObserver" in window)) return scrolls.add(f); new IntersectionObserver((e) => { if (e.at(-1).isIntersecting) { scrolls.add(f); f(); } else { scrolls.delete(f); f(); } }, { rootMargin: "25% 0px" }).observe(el); };
const onScroll = () => scrolls.forEach((f) => f());
let queued = false;
addEventListener("scroll", () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; onScroll(); }); } }, { passive: true });
addEventListener("resize", onScroll);
let asked; const board = () => (asked ??= fetch(new URL("./data/show-board.json", import.meta.url)).then((r) => r.json()));
const RATES = [2, 3, 5, 7, 11, 13];

/* ---------- hero: the lamps follow the board's own six clocks, at a tenth of their real speed ---------- */
part("hero", async () => {
  const box = $(".shot"), rates = RATES.map((r) => r / 10), field = $(".lamps");
  field.insertAdjacentHTML("beforeend", RATES.map((r, i) => `<button type="button" aria-pressed="true" data-i="${i}" title="${r} Hz, shown at a tenth of its speed"><i></i>CH${i + 1}</button>`).join(""));
  const lit = await relight(box, { base: new URL(phone ? "./board/small/" : "./board/", import.meta.url).href, hz: rates, ends: [135.9, 119.7, 103.5, 105.1, 121.3, 137.4], calm });
  field.addEventListener("click", (e) => { const b = e.target.closest("button"); if (!b) return; const on = b.getAttribute("aria-pressed") !== "true"; b.setAttribute("aria-pressed", on); lit?.set(+b.dataset.i, on); });
  $("#hero").addEventListener("pointermove", (e) => { if (e.pointerType !== "touch") lit?.aim(e.clientX / innerWidth); });
});

/* ---------- the file and the plan ---------- */
const CHUNKS = [
  ["Start with a board", "Its size, its layers and the job each layer does.", `opencircuit: v1
name: "Six Channel Sense and Drive"
board:
  width_mm: 144
  height_mm: 80
  layers: 4
  solder_mask: matte_obsidian
layers:
  - { name: top,    role: signal }
  - { name: inner1, role: ground_plane, net: GND }
  - { name: inner2, role: power_plane,  net: VCC }
  - { name: bottom, role: signal }`],
  ["Describe one channel", "Real parts by part number, with the pins they share.", `modules:
  channel:
    ports: [VCC, SENSE, GND]
    components:
      RA:  { part_id: rc0603_10k,  position: [-21.5, 0] }
      CF:  { part_id: cl10b104kb8, position: [-12.6, 3], rotation: 90 }
      U:   { part_id: mcp6002,     position: [-5.6, 0] }
      Q:   { part_id: ao3400a,     position: [15.4, 0], rotation: 90 }
      LED: { type: led, color: white, position: [28.4, 0] }
    nets:
      MID:   [RA.2, RB.1, CF.+, U.IN+]
      OUT:   [U.OUT, RS.1]
      DRAIN: [Q.D, LED.K]`],
  ["Use it six times", "Change the channel once and all six change with it.", `uses:
  CH1: { module: channel, offset_mm: [32, -28.5], ports: { SENSE: S1 } }
  CH2: { module: channel, offset_mm: [32, -17.1], ports: { SENSE: S2 } }
  CH3: { module: channel, offset_mm: [32, -5.7],  ports: { SENSE: S3 } }
  CH4: { module: channel, offset_mm: [32, 5.7],   ports: { SENSE: S4 } }
  CH5: { module: channel, offset_mm: [32, 17.1],  ports: { SENSE: S5 } }
  CH6: { module: channel, offset_mm: [32, 28.5],  ports: { SENSE: S6 } }`],
  ["Draw the routes that matter", "Lock the traces you care about and let the router do the rest.", `routing:
  strategy: octilinear
  locked_nets: [S1, S2, S3, S4, S5, S6]
  explicit_traces:
    - net: S1
      layer: top
      width_mm: 0.3
      points: [[-49.35, -22.6], [-43.72, -22.6], [-23, -1.88],
               [-20, -1.88], [6.63, -28.5], [9.68, -28.5]]`],
  ["Fill the planes", "Ground and power become whole sheets of copper.", `zones:
  - id: GND_PLANE
    net: GND
    layer: inner1
    clearance_mm: 0.3
    outline: [[-71, -39], [71, -39], [71, 39], [-71, 39]]
  - id: VCC_PLANE
    net: VCC
    layer: inner2
    clearance_mm: 0.3
    outline: [[-71, -39], [71, -39], [71, 39], [-71, 39]]`],
];
const SAY = ["144 × 80 mm, four layers, four plated holes", "One channel: ten parts, seven nets", "Six channels, side by side", "Six sense lines, 0.75 mm apart where they pass", "Ground in brass, power in verdigris"];
const SIZE = { smd0603: [1.6, 0.8], sot23: [2.9, 1.3], soic8: [3.9, 4.9], led_smd: [3.4, 3], electrolytic_radial: [8, 8], inductor_shielded: [7.3, 7], terminal2_p: [7.6, 10.4] };
part("file", async () => {
  $("#code").innerHTML = CHUNKS.map(([t, p, c]) => `<div><h3>${t}</h3><p>${p}</p><pre tabindex="0">${esc(c).replace(/^(\s*(?:- )?)([\w]+:)/gm, '$1<span class="k">$2</span>')}</pre></div>`).join("");
  const pres = $$("#code pre"), plan = $("#plan"), say = $("#plansay");
  let step = -1;
  const set = (i) => { if (i === step) return; step = i; plan.dataset.step = i; say.textContent = SAY[i]; pres.forEach((p, k) => p.classList.toggle("on", k === i)); };
  set(4);
  await new Promise((ok) => near("#file", "1200px", ok));
  const d = await board();
  const line = (p) => { let s = `M${p[0]} ${p[1]}`; for (let i = 2; i < p.length; i += 2) s += `L${p[i]} ${p[i + 1]}`; return s; };
  const chan = (n) => (/^CH\d/.test(n) ? `ch ${n.slice(0, 3).toLowerCase()}` : "");
  plan.innerHTML = `<rect class="edge" x="-72" y="-40" width="144" height="80" rx="2.2"/><rect class="plane" x="-71" y="-39" width="142" height="78" rx="1.6"/><rect class="plane p2" x="-71" y="-39" width="142" height="78" rx="1.6"/>`
    + d.traces.sort((a, b) => b.l - a.l).map((t) => `<g class="net l${t.l} ${chan(t.n)} ${/^S\d$/.test(t.n) ? "bus" : ""}">${t.p.map((p) => `<path stroke-width="${t.w}" d="${line(p)}"/>`).join("")}</g>`).join("")
    + d.parts.map((p) => {
      if (p.k === "hole") return `<circle class="hole" cx="${p.x}" cy="${p.y}" r="2.2"/>`;
      const [w, h] = p.id[0] === "X" ? [5.3, 5.3] : SIZE[p.k] || [3, 2], short = p.id.replace(/^CH\d_/, "");
      return `<g class="part ${chan(p.id)}"><title>${p.id}, ${p.m}</title>${p.p.map((q) => `<rect class="pad" x="${-q[2] / 2}" y="${-q[3] / 2}" width="${q[2]}" height="${q[3]}" transform="translate(${q[0]} ${q[1]}) rotate(${q[4]})"/>`).join("")}<rect class="b" x="${-w / 2}" y="${-h / 2}" width="${w}" height="${h}" rx=".3" transform="translate(${p.x} ${p.y}) rotate(${p.r})"/>${w > 3 ? `<text x="${p.x}" y="${p.y + 0.5}">${short}</text>` : ""}</g>`;
    }).join("");
  whileNear($("#file"), () => { const line = innerWidth < 900 ? innerHeight * 0.74 : innerHeight * 0.52; let i = 0; pres.forEach((p, k) => { if (p.parentNode.getBoundingClientRect().top < line) i = k; }); set(i); });
  onScroll();
});

/* ---------- parts and routing, each fetched when someone gets near it ---------- */
part("parts", () => near("#parts", "700px", (el) => import("./parts.js").then((m) => m.parts(el)).catch((e) => console.warn("parts", e))));
part("route", () => near("#route", "700px", (el) => import("./route.js").then((m) => m.route(el)).catch((e) => console.warn("route", e))));

/* ---------- the layers come apart as you scroll ---------- */
const FRAMES = phone ? 24 : 48; // a phone gets every second picture, at a size that fits it
part("apart", () => {
  if (calm.matches) return;
  const sec = $(".apart"), pin = $(".pinned"), cv = $("canvas", pin), ctx = cv.getContext("2d"), items = $$(".stack li"), pics = [];
  let shown = -1, aim = 0, at = 0, moving = false;
  const nearest = (i) => { for (let k = 0; k < FRAMES; k++) for (const j of [i - k, i + k]) if (pics[j]?.done) return j; return -1; };
  const paint = () => { const j = nearest(Math.round(at * (FRAMES - 1))); if (j >= 0 && j !== shown) { shown = j; ctx.drawImage(pics[j].img, 0, 0, cv.width, cv.height); pin.classList.add("live"); } };
  const move = () => { at += (aim - at) * 0.16; paint(); if (Math.abs(aim - at) > 0.002) requestAnimationFrame(move); else { at = aim; paint(); moving = false; } };
  new IntersectionObserver((es, io) => {
    if (!es.some((e) => e.isIntersecting)) return;
    io.disconnect();
    const order = [...Array(FRAMES).keys()].sort((a, b) => (a % 8 ? 1 : 0) - (b % 8 ? 1 : 0) || a - b); // every eighth picture first
    for (const i of order) { const img = new Image(); pics[i] = { img, done: false }; img.src = new URL(`./board/${phone ? "small/" : ""}apart/${String(phone ? i * 2 : i).padStart(2, "0")}.webp`, import.meta.url).href; img.decode().then(() => { pics[i].done = true; paint(); }, () => {}); } // unpacked ahead, so scrolling never waits for one
  }, { rootMargin: "1200px" }).observe(sec);
  whileNear(sec, () => {
    const r = sec.getBoundingClientRect(), t = clamp(-r.top / (r.height - innerHeight));
    aim = clamp(t / 0.62);
    const i = t < 0.3 ? -1 : Math.min(3, Math.floor((t - 0.3) / 0.17));
    items.forEach((li, k) => li.classList.toggle("on", k === i));
    if (!moving && Math.abs(aim - at) > 0.002) { moving = true; requestAnimationFrame(move); }
  });
});

/* ---------- scope: one second of the board, from the solver ---------- */
part("scope", async () => {
  await new Promise((ok) => near("#scope", "900px", ok));
  const d = await board(), box = $("#scope"), cv = $("canvas", box), ctx = cv.getContext("2d"), seg = $(".seg", box), say = $("#scopesay"), css = getComputedStyle(document.documentElement);
  const colour = (n) => css.getPropertyValue(n).trim(), TR = [["Sense", (c) => `S${c}`, "copper"], ["Divided", (c) => `CH${c}__MID`, "brass"], ["Compared", (c) => `CH${c}__OUT`, "verdigris"], ["Lamp switch", (c) => `CH${c}__DRAIN`, "cobalt"]];
  let ch = 3, t = 0.42, hold = calm.matches, W = 0, H = 0, dpr = 1;
  seg.innerHTML = RATES.map((_, i) => `<button type="button" aria-pressed="${i + 1 === ch}">CH${i + 1}</button>`).join("");
  say.innerHTML = TR.map(([n, , c]) => `<span style="--c:var(--${c})"><i></i>${n} <b></b></span>`).join("") + `<span>at <b></b></span>`;
  const out = $$("b", say), N = d.wave.v.S1.length;
  const draw = () => {
    if (!W) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0); ctx.clearRect(0, 0, W, H);
    const L = 38, lane = H / TR.length, X = (s) => L + s * (W - L - 6);
    ctx.lineWidth = 1; ctx.strokeStyle = colour("--line"); ctx.fillStyle = colour("--ink-3"); ctx.font = `12px ${css.getPropertyValue("--figures")}`;
    ctx.beginPath(); for (let i = 0; i <= 10; i++) { ctx.moveTo(X(i / 10), 0); ctx.lineTo(X(i / 10), H - 20); } ctx.stroke();
    TR.forEach(([, key, c], k) => {
      const v = d.wave.v[key(ch)], y = (u) => lane * (k + 1) - 24 - (u / 5) * (lane - 42);
      ctx.fillText("5 V", 0, y(5) + 4); ctx.fillText("0", 0, y(0) + 4);
      const path = (upto) => { ctx.beginPath(); for (let i = 0; i < N && i / (N - 1) <= upto; i++) { const x = X(i / (N - 1)); i ? ctx.lineTo(x, y(v[i])) : ctx.moveTo(x, y(v[i])); } ctx.stroke(); };
      ctx.lineJoin = "round"; ctx.strokeStyle = colour(`--${c}`); ctx.globalAlpha = 0.26; ctx.lineWidth = 1.5; path(1); ctx.globalAlpha = 1; ctx.lineWidth = 2; path(t);
      const u = v[Math.round(t * (N - 1))]; ctx.fillStyle = colour("--light"); ctx.beginPath(); ctx.arc(X(t), y(u), 3.5, 0, 7); ctx.fill(); ctx.fillStyle = colour("--ink-3"); out[k].textContent = `${u.toFixed(2)} V`;
    });
    ctx.strokeStyle = colour("--wash-6"); ctx.lineWidth = 1; ctx.beginPath(); ctx.moveTo(X(t), 0); ctx.lineTo(X(t), H - 20); ctx.stroke();
    ctx.fillText("0 ms", X(0), H - 3); ctx.textAlign = "right"; ctx.fillText("1,000 ms", X(1), H - 3); ctx.textAlign = "left";
    out[4].textContent = `${Math.round(t * 1000)} ms`; cv.setAttribute("aria-valuenow", Math.round(t * 1000)); cv.setAttribute("aria-valuetext", `${Math.round(t * 1000)} milliseconds. ${TR.map(([n], k) => `${n} ${out[k].textContent}`).join(", ")}`);
  };
  const size = () => { const r = cv.getBoundingClientRect(); W = r.width; H = r.height; dpr = Math.min(devicePixelRatio || 1, 2); cv.width = W * dpr; cv.height = H * dpr; draw(); };
  new ResizeObserver(size).observe(cv);
  seg.addEventListener("click", (e) => { const b = e.target.closest("button"); if (!b) return; ch = [...seg.children].indexOf(b) + 1; [...seg.children].forEach((x) => x.setAttribute("aria-pressed", x === b)); draw(); });
  const point = (e) => { const r = cv.getBoundingClientRect(); t = clamp((e.clientX - r.left - 38) / (r.width - 44)); hold = true; draw(); };
  cv.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse" || e.buttons) point(e); }); cv.addEventListener("pointerdown", point); cv.addEventListener("pointerleave", () => { hold = calm.matches || document.activeElement === cv; });
  cv.addEventListener("keydown", (e) => { const s = { ArrowRight: 0.004, ArrowLeft: -0.004, PageUp: 0.1, PageDown: -0.1, Home: -1, End: 1 }[e.key]; if (s === undefined) return; e.preventDefault(); hold = true; t = clamp(t + s); draw(); });
  let seen = false, last = 0;
  const loop = (now) => { if (!seen) return; const dt = Math.min(0.1, (now - last) / 1000); last = now; if (!hold) { t = (t + dt / 9) % 1; draw(); } requestAnimationFrame(loop); };
  new IntersectionObserver((es) => { const s = es[0].isIntersecting; if (s && !seen) { seen = true; last = performance.now(); requestAnimationFrame(loop); } seen = s; }).observe(cv);
});

/* ---------- pictures from the renderer, on a track you can drag ---------- */
const VIEWS = [["studio", "Studio", "Lit like a photograph, with current moving in the copper"], ["xray", "X-ray copper", "The parts fade and the copper stays"], ["thermal", "Thermal", "Where the heat is, and how far it spreads"], ["stipple", "Stipple", "Dots and ink lines, made for print"], ["blueprint", "Blueprint", "A line drawing of the same scene"], ["breadboard", "Breadboard", "The same circuit language on 830 tie points, with live switches"], ["perfboard", "Perfboard", "Copper rings, wire bridges and solder"], ["flex", "Flex", "Thin, bendable and gold-edged"]];
part("views", () => {
  const tr = $("#track");
  tr.innerHTML = VIEWS.map(([f, n, s]) => `<figure><div class="pic"><img src="./site/board/views/${f}.webp" width="1440" height="900" loading="lazy" alt="${n} view of a board from the OpenCircuit renderer" /></div><figcaption><b>${n}</b>${s}</figcaption></figure>`).join("");
  let down = null, v = 0, lastX = 0, id = 0;
  const lean = () => { if (calm.matches) return; for (const f of tr.children) { const r = f.getBoundingClientRect(); f.style.setProperty("--s", clamp((r.left + r.width / 2) / innerWidth, 0, 1).toFixed(3)); } };
  tr.addEventListener("scroll", lean, { passive: true }); lean();
  tr.addEventListener("pointerdown", (e) => { if (e.pointerType !== "mouse" || e.button) return; down = { x: e.clientX, s: tr.scrollLeft }; lastX = e.clientX; v = 0; cancelAnimationFrame(id); tr.classList.add("drag"); tr.setPointerCapture(e.pointerId); });
  tr.addEventListener("pointermove", (e) => { if (!down) return; tr.scrollLeft = down.s - (e.clientX - down.x); v = v * 0.6 + (lastX - e.clientX) * 0.4; lastX = e.clientX; });
  const up = () => { if (!down) return; down = null; const glide = () => { tr.scrollLeft += v; v *= 0.94; if (Math.abs(v) > 0.6 && !calm.matches) id = requestAnimationFrame(glide); else tr.classList.remove("drag"); }; glide(); };
  tr.addEventListener("pointerup", up); tr.addEventListener("pointercancel", up);
  tr.addEventListener("keydown", (e) => { const s = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!s) return; e.preventDefault(); tr.scrollBy({ left: s * tr.children[0].getBoundingClientRect().width, behavior: calm.matches ? "auto" : "smooth" }); });
});

/* ---------- agent: a real exchange with the server, shortened ---------- */
const TALK = [
  ["you", "Build this board and tell me if anything is wrong."],
  ["call", "build_and_verify_circuit", "yaml_source, 213 lines", `ok            true
components    70      nets   45
traces        155     vias   50
drc_errors    0       drc_warnings  0
source_sha256 1228bbe97143f4c4…`, true],
  ["me", "It builds. <b>70 parts, 45 nets, and no rule is broken.</b>"],
  ["you", "Move the filter capacitors 2 mm closer to the chips."],
  ["call", "build_and_verify_circuit", "yaml_source, with CF moved", `<span class="bad">drc_errors    6</span>
DRC-101  Courtyard collision between CH1_CF and CH1_U
DRC-101  Courtyard collision between CH2_CF and CH2_U
         and four more, one in each channel`, true],
  ["me", "That's too close. <b>The capacitor would touch the chip in all six channels</b>, so I put it back."],
  ["you", "What happens to channel 3 if RS comes loose?"],
  ["call", "inject_component_fault", `CH3_RS, open`, `CH3__OUT     5.00 V
CH3__GATE    0.05 V
CH3__DRAIN   4.50 V`, true],
  ["me", "The comparator still switches, but nothing reaches the driver. <b>Its gate sits at 0.05 V and lamp 3 stays dark.</b>"],
];
const TOOLS = [["Build", "build_and_verify_circuit compile_yaml_circuit export_circuit_yaml get_opencircuit_spec diff_circuits list_presets load_preset list_workspace_circuits"], ["Place and protect", "add_or_move_component search_component_catalog ingest_datasheet_to_spec optimize_layout_and_drc auto_fix_drc add_keepout_zone add_mounting_holes"], ["Measure", "analyze_circuit_performance run_declared_analyses run_monte_carlo analyze_si_and_thermal_fem calculate_trace_impedance add_noise_emitter inject_component_fault"], ["Release", "generate_design_review export_fabrication inspect_harness_wirelist verify_system_assembly"]];
part("agent", () => {
  $("#talk").innerHTML = TALK.map(([who, a, b, c, open]) => (who === "call" ? `<li class="call fig"><details${open ? " open" : ""} data-tool="${a}"><summary>${a}<span>${b}</span></summary><pre>${c}</pre></details></li>` : `<li class="${who}">${a}</li>`)).join("");
  $("#tools").innerHTML = TOOLS.map(([h, l]) => `<div><h3>${h}</h3><ul>${l.split(" ").map((t) => `<li data-t="${t}">${t}</li>`).join("")}</ul></div>`).join("");
  $("#toolcount").textContent = TOOLS.reduce((a, [, l]) => a + l.split(" ").length, 0);
  const calls = $$("#talk details");
  whileNear($("#talk"), () => { let now = ""; for (const c of calls) { const r = c.getBoundingClientRect(); if (r.top < innerHeight * 0.62 && r.bottom > 80) now = c.dataset.tool; } $$("#tools li").forEach((li) => li.classList.toggle("on", li.dataset.t === now)); });
});

/* ---------- export ---------- */
const SHEETS = [["gtp", "Solder paste"], ["gto", "Outlines"], ["gtl", "Top copper"], ["gbl", "Bottom copper"], ["drl", "Drill"]];
const OUT = [["Fabrication pack", "Gerber, drill, placement", "114.5 KB"], ["STEP model", "AP214", "528.5 KB"], ["IPC-2581", "one XML file", "294.7 KB"], ["KiCad schematic", ".kicad_sch", "98.2 KB"], ["KiCad board", ".kicad_pcb", "109.1 KB"], ["SPICE netlist", ".cir", "2.5 KB"], ["SPICE block", ".SUBCKT", "2.7 KB"], ["Parts list", ".csv", "1.9 KB"], ["Interactive list", "one offline page", "45.7 KB"], ["Print pack", "PDF, 3 pages", "138.0 KB"], ["Schematic sheet", "SVG", "89.8 KB"], ["Assembly sheet", "SVG", "93.6 KB"], ["Design record", "canonical JSON", "49.1 KB"]];
part("export", async () => {
  $("#fout").innerHTML = OUT.map(([n, f, s]) => `<li><b>${n}</b><span>${f} <span class="fig">${s}</span></span></li>`).join("");
  await new Promise((ok) => near("#sheets", "900px", ok));
  const d = await board(), box = $("#sheets");
  box.innerHTML = SHEETS.map(([k, n], i) => `<figure class="sheet" style="--i:${i - 2}"><svg viewBox="-73 -41 146 82" role="img" aria-label="${n}, plotted from the Gerber file"><rect x="-72" y="-40" width="144" height="80" fill="none" stroke="var(--ink)" stroke-width=".3"/>${Object.entries(d.gerber[k]).map(([w, p]) => (w === "fill" ? `<path d="${p}" fill="var(--ink)"/>` : `<path d="${p}" fill="none" stroke="var(--ink)" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`)).join("")}</svg><p>${n}<span class="fig">.${k}</span></p></figure>`).join("");
  whileNear(box, () => { const r = box.getBoundingClientRect(); box.style.setProperty("--g", calm.matches ? 1 : clamp((innerHeight * 0.98 - r.top) / (innerHeight * 0.75)).toFixed(3)); });
  onScroll();
});

/* ---------- write it ---------- */
const CODE = {
  TypeScript: `import { CircuitBuilder, OpenCircuitClient } from "@opencircuit/sdk";

const yaml = new CircuitBuilder("Indicator")
  .board({ widthMm: 40, heightMm: 24, solderMask: "matte_obsidian" })
  .addVoltageSource("V1", 5, { x: -14, y: 0 })
  .addResistor("R1", 220, { x: 0, y: -6 })
  .addLed("LED1", 2.1, { x: 14, y: 0 })
  .connect("VCC", "V1.+", "R1.1")
  .connect("LAMP", "R1.2", "LED1.A")
  .connect("GND", "V1.-", "LED1.K")
  .toYaml();

const api = new OpenCircuitClient("http://127.0.0.1:8080");
const result = await api.buildAndVerify(yaml);
console.log(result.drc_errors);`,
  Python: `from opencircuit import OpenCircuitClient

api = OpenCircuitClient("http://127.0.0.1:8080")
source = open("six-channel-sense-drive.oc.yaml").read()

built = api.call_mcp_tool(
    "build_and_verify_circuit", {"yaml_source": source}
)
print(built["counts"]["components"], built["drc_errors"])

loose = api.call_mcp_tool(
    "inject_component_fault",
    {"component_id": "CH3_RS", "fault_mode": "open"},
)
print(loose["node_voltages_v"]["CH3__GATE"])`,
  Go: `package main

import (
	"context"
	"fmt"
	"os"

	"github.com/opencircuit/opencircuit/sdks/go/opencircuit"
)

func main() {
	src, _ := os.ReadFile("six-channel-sense-drive.oc.yaml")
	api := opencircuit.NewClient("http://127.0.0.1:8080")
	built, err := api.BuildAndVerify(
		context.Background(), string(src), false, true)
	if err != nil {
		panic(err)
	}
	fmt.Println(built["drc_errors"])
}`,
  "Command line": `# check a board
opencircuit-engine review six-channel-sense-drive.oc.yaml

# make the fabrication pack
opencircuit-engine export six-channel-sense-drive.oc.yaml \\
  --format cam-zip --out board.zip

# take a picture of it
opencircuit-engine render six-channel-sense-drive.oc.yaml \\
  --mode xray --width 1600 --height 1000 --out board.png`,
};
part("code", () => {
  const box = $(".snip"), tabs = $(".seg", box), code = $("code", box);
  const show = (n) => { code.textContent = CODE[n]; $$("button", tabs).forEach((b) => { const on = b.textContent === n; b.setAttribute("aria-selected", on); b.tabIndex = on ? 0 : -1; }); };
  tabs.innerHTML = Object.keys(CODE).map((n) => `<button type="button" role="tab">${n}</button>`).join("");
  tabs.addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) show(b.textContent); });
  tabs.addEventListener("keydown", (e) => { const s = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!s) return; const l = $$("button", tabs), i = (l.indexOf(document.activeElement) + s + l.length) % l.length; show(l[i].textContent); l[i].focus(); });
  show("TypeScript");
});
part("copy", () => $$(".copy").forEach((b) => b.addEventListener("click", async () => { const t = b.parentNode.querySelector("code").textContent; try { await navigator.clipboard.writeText(t); b.textContent = "Copied"; } catch { b.textContent = "Select the text to copy"; } setTimeout(() => { b.textContent = "Copy"; }, 1800); })));

onScroll();

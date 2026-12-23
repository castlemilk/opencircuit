// Watch the router join a real board, move its parts, or break it and see what stops the order.
import { routed } from "./routed.js";
import { SCENES } from "./scenes.js";
const n = (v) => +v.toFixed(3), esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]), calm = matchMedia("(prefers-reduced-motion: reduce)");
const METAL = { top: 1, inner1: 2, inner2: 3, bottom: 4 };

/** The shortest set of straight lines that joins a net's pads, as a board looks before it's routed. */
function airwires(r) {
  const nets = new Map(); for (const [, , net, x, y] of r.pads) if (net) nets.set(net, [...(nets.get(net) || []), [x, y]]);
  return [...nets].map(([net, P]) => { const inn = [P[0]], out = P.slice(1), L = []; while (out.length) { let b = [1e9]; for (const p of inn) out.forEach((q, i) => { const d = Math.hypot(p[0] - q[0], p[1] - q[1]); if (d < b[0]) b = [d, p, q, i]; }); inn.push(b[2]); out.splice(b[3], 1); if (b[0] > 1.6) L.push(`M${b[1]}L${b[2]}`); } return [net, L.join("")]; });
}

function board(r, was) {
  const W = r.w, H = r.h, by = new Map(); for (const p of r.pads) by.set(p[0], [...(by.get(p[0]) || []), p]);
  const run = r.nets.map(([, t]) => t.reduce((a, q) => { for (let i = 4; i < q.length; i += 2) a += Math.hypot(q[i] - q[i - 2], q[i + 1] - q[i - 1]); return a; }, 0)), total = run.reduce((a, b) => a + b, 0) || 1; let t = 0; const wait = new Map();
  const nets = r.nets.map(([name, traces, vias], k) => { const d = t, span = (run[k] / total) * 2.6; wait.set(name, d); t += span * 0.72; return `<g class="net" data-net="${esc(name)}" style="--d:${d.toFixed(2)}s;--t:${Math.max(0.25, span).toFixed(2)}s">${[...traces].sort((a, b) => METAL[b[0]] - METAL[a[0]]).map(([m, w, ...p]) => `<path class="m${METAL[m] || 1}" pathLength="1" stroke-width="${w}" d="M${p.reduce((a, v, i) => a + (i ? (i % 2 ? " " : "L") : "") + v, "")}"/>`).join("")}${vias.map(([x, y, d2]) => `<circle class="via" cx="${x}" cy="${y}" r="${n(d2 / 2)}"/>`).join("")}</g>`; });
  const parts = r.parts.map(([id, x, y, turn, mpn]) => {
    const P = by.get(id) || [], xs = P.flatMap((p) => { const s = Math.abs(p[8] % 180) > 45, w = s ? p[6] : p[5]; return [p[3] - w / 2, p[3] + w / 2]; }), ys = P.flatMap((p) => { const s = Math.abs(p[8] % 180) > 45, h = s ? p[5] : p[6]; return [p[4] - h / 2, p[4] + h / 2]; }), a = Math.min(...xs), b = Math.min(...ys), c = Math.max(...xs), d = Math.max(...ys), o = was?.parts.find((q) => q[0] === id);
    return `<g class="part" data-id="${id}"${o ? ` style="transform-origin:${x}px ${y}px;--from:translate(${n(o[1] - x)}px, ${n(o[2] - y)}px) rotate(${(((o[3] - turn + 540) % 360) - 180)}deg)"` : ""}><title>${esc(`${id}, ${mpn}`)}</title><rect class="case" x="${n(a - 0.5)}" y="${n(b - 0.5)}" width="${n(c - a + 1)}" height="${n(d - b + 1)}" rx=".3"/>${P.map(([, , , px, py, w, h, cr, rot]) => `<rect class="pad" x="${n(-w / 2)}" y="${n(-h / 2)}" width="${w}" height="${h}" rx="${n(Math.min(cr, w / 2, h / 2))}" transform="translate(${px} ${py}) rotate(${rot})"/>`).join("")}<text x="${n((a + c) / 2)}" y="${n(b - 1.1)}">${id}</text></g>`;
  });
  const spot = (f) => { if (f.at) return f.at; const m = f.say.match(/^(\w+)\.(\S+)/), p = m && r.pads.find((q) => q[0] === m[1] && q[1] === m[2]); return p ? [p[3], p[4]] : null; };
  const marks = r.faults.map(spot).filter(Boolean).map(([x, y]) => `<g class="mark" transform="translate(${x} ${y})"><circle r="2.2"/><circle class="ping" r="2.2"/></g>`).join("");
  return [`${-W / 2 - 1.5} ${-H / 2 - 1.5} ${W + 3} ${H + 3}`, `<rect class="face" x="${-W / 2}" y="${-H / 2}" width="${W}" height="${H}" rx="1.6"/><g class="air">${airwires(r).map(([net, d]) => `<path style="--d:${(wait.get(net) ?? 0).toFixed(2)}s" d="${d}"/>`).join("")}</g>${nets.join("")}${parts.join("")}${marks}`, t];
}

export async function route(sec) {
  const { file, first } = await (await fetch(new URL("./data/route.json", import.meta.url))).json(), $ = (q) => sec.querySelector(q), svg = $(".bed svg"), says = $(".verdict"), keys = [...sec.querySelectorAll("[data-scene]")]; let now = null, busy = false, timer = 0;
  const figures = (r) => [[r.nets.reduce((a, x) => a + x[1].length, 0), "traces"], [r.nets.reduce((a, x) => a + x[2].length, 0), "plated holes"], [r.nets.length, "nets"]];
  const verdict = (r, took) => {
    says.dataset.ok = r.ok; says.innerHTML = `<p class="call-it"><i aria-hidden="true"></i>${r.ok ? "Ready to order" : "Don't order this"}</p>${r.ok ? "<p>Every net is joined, no two touch, and every hole is where the design has it.</p>" : `<ul>${r.faults.slice(0, 3).map((f) => `<li>${esc(f.say)}</li>`).join("")}</ul><p>The fabrication files are held back until this is fixed.</p>`}
      <dl>${figures(r).map(([v, k]) => `<div><dt>${k}</dt><dd>${v}</dd></div>`).join("")}</dl><p class="small">${took ? `Routed and checked in ${Math.round(took)} ms, in this page.` : "An ESP32-C3 radio, a weather sensor and what they need, on four layers."}</p>`;
  };
  const play = (r, took) => {
    const [view, art, long] = board(r, now?.r); clearTimeout(timer); svg.setAttribute("viewBox", view); svg.innerHTML = art; now = { r, took };
    const moved = svg.querySelector("[style*='--from']"); sec.classList.remove("go", "done"); says.classList.add("wait"); svg.getBoundingClientRect(); // start the drawing from nothing
    if (calm.matches) { sec.classList.add("go", "done"); says.classList.remove("wait"); verdict(r, took); return; }
    requestAnimationFrame(() => sec.classList.add("go")); says.innerHTML = '<p class="call-it"><i aria-hidden="true"></i>Routing</p>'; delete says.dataset.ok;
    timer = setTimeout(() => { sec.classList.add("done"); says.classList.remove("wait"); verdict(r, took); }, (long + (moved ? 1.1 : 0.7)) * 1000);
  };
  const choose = async (key) => {
    if (busy) return; const k = key.dataset.scene; keys.forEach((b) => b.setAttribute("aria-pressed", b === key));
    if (k === "air" && now?.k !== "air" && !now) return play(first);
    busy = true; sec.classList.add("busy");
    try { const { ask } = await import("./ask.js"), [r, took] = await ask("check_board", SCENES[k](file), 0.1, 1); if (!r.ok) throw Error(r.error?.message); play(routed(r), took); }
    catch (e) { console.warn("route", e); if (k === "air") play(first); else { says.dataset.ok = "false"; says.innerHTML = '<p class="call-it"><i aria-hidden="true"></i>The engine didn\'t load</p><p>Nothing here can be routed without it. You can still try this in the studio.</p>'; } }
    busy = false; sec.classList.remove("busy");
  };
  keys.forEach((b) => b.addEventListener("click", () => choose(b)));
  const start = () => { if (!now) { keys[0].setAttribute("aria-pressed", "true"); play(first); } };
  if (calm.matches || !("IntersectionObserver" in window)) start(); else new IntersectionObserver((e, o) => { if (e.some((x) => x.isIntersecting)) { o.disconnect(); start(); } }, { threshold: 0.35 }).observe($(".bed"));
}

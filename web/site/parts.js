// The wall of real parts: every package at one scale, with the pads and pin names of its data sheet.
const NS = "http://www.w3.org/2000/svg", n = (v) => +v.toFixed(3), esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

const pad = ([, , x, y, w, h, c]) => { const a = w / 2, b = h / 2, r = Math.min(c, a, b); return r > 0.01 ? `M${n(x - a + r)} ${n(y - b)}h${n(w - 2 * r)}a${r} ${r} 0 0 1 ${r} ${r}v${n(h - 2 * r)}a${r} ${r} 0 0 1 ${-r} ${r}h${n(2 * r - w)}a${r} ${r} 0 0 1 ${-r} ${-r}v${n(2 * r - h)}a${r} ${r} 0 0 1 ${r} ${-r}Z` : `M${n(x - a)} ${n(y - b)}h${w}v${h}h${-w}Z`; };
const hole = ([, , x, y, , , , d]) => (d ? `M${n(x - d / 2)} ${n(y)}a${d / 2} ${d / 2} 0 1 0 ${d} 0a${d / 2} ${d / 2} 0 1 0 ${-d} 0Z` : "");
const bounds = (p) => { let a = 1e9, b = 1e9, c = -1e9, d = -1e9; for (const [, , x, y, w, h] of p[6]) { a = Math.min(a, x - w / 2); b = Math.min(b, y - h / 2); c = Math.max(c, x + w / 2); d = Math.max(d, y + h / 2); } if (p[5]) { a = Math.min(a, p[5][0]); b = Math.min(b, p[5][1]); c = Math.max(c, p[5][2]); d = Math.max(d, p[5][3]); } return [a, b, c, d]; };

/** Lowest free place first, tallest part first. Gives back the height used. */
function pack(items, W, gap) {
  let line = [[0, 0, W]], tall = 0;
  for (const it of [...items].sort((a, b) => b.h - a.h)) {
    const w = it.w + gap, h = it.h + gap; let best = null;
    for (let i = 0; i < line.length; i++) { const x = line[i][0]; if (x + w > W + gap) break; let y = 0; for (const [sx, sy, sw] of line) if (sx < x + w && sx + sw > x) y = Math.max(y, sy); if (!best || y < best[1] - 1e-6) best = [x, y]; }
    const [x, y] = best || [0, tall]; it.at = [x, y]; tall = Math.max(tall, y + h);
    const cut = []; for (const [sx, sy, sw] of line) { if (sx + sw <= x || sx >= x + w) cut.push([sx, sy, sw]); else { if (sx < x) cut.push([sx, sy, x - sx]); if (sx + sw > x + w) cut.push([x + w, sy, sx + sw - x - w]); } }
    cut.push([x, y + h, w]); line = cut.sort((a, b) => a[0] - b[0]);
  }
  return tall - gap;
}

/** One part, large, with a name on every pad that has room for one. */
function portrait(p) {
  const [a, b, c, d] = bounds(p), all = p[6], pitch = all.length > 1 ? Math.min(...all.map((q, i) => Math.min(...all.map((r, k) => (k === i ? 1e9 : Math.hypot(q[2] - r[2], q[3] - r[3])))))) : 2, fs = Math.max(Math.min(pitch * 0.74, (c - a) / 9, 1.9), (c - a) / 48);
  const first = (q) => q[1].split("/")[0].slice(0, 9), long = Math.max(...all.map((q) => first(q).length), 1) * fs * 0.58 + fs * 0.8, mx = (a + c) / 2, my = (b + d) / 2; let words = "", L = 0, T = 0;
  for (const q of all) {
    const t = first(q); if (!t) continue; const [, , x, y, w, h] = q, ex = Math.min(x - w / 2 - a, c - x - w / 2), ey = Math.min(y - h / 2 - b, d - y - h / 2);
    if (Math.min(ex, ey) > Math.max(0.9, pitch * 0.6)) continue;
    const side = ex <= ey + 1e-6 && !(all.length < 4 && all.every((r) => Math.abs(r[3] - y) < 0.1) && all.length > 2);
    if (side) { L = 1; const l = x < mx; words += `<text x="${n(l ? Math.min(a, x - w / 2) - fs * 0.5 : Math.max(c, x + w / 2) + fs * 0.5)}" y="${n(y + fs * 0.35)}" text-anchor="${l ? "end" : "start"}">${esc(t)}</text>`; }
    else { T = 1; const u = y < my, X = x + fs * 0.35, Y = u ? Math.min(b, y - h / 2) - fs * 0.5 : Math.max(d, y + h / 2) + fs * 0.5; words += `<text transform="translate(${n(X)} ${n(Y)}) rotate(-90)" text-anchor="${u ? "start" : "end"}">${esc(t)}</text>`; }
  }
  const x0 = a - (L ? long : fs), y0 = b - (T ? long : fs), w = c - a + 2 * (L ? long : fs), h = d - b + 2 * (T ? long : fs), one = all.find((q) => q[0] === "1") || all[0];
  return [`${n(x0)} ${n(y0)} ${n(w)} ${n(h)}`, `<rect class="case" x="${n(a)}" y="${n(b)}" width="${n(c - a)}" height="${n(d - b)}"/><path class="gold" d="${all.map(pad).join("")}"/><path class="drill" d="${all.map(hole).join("")}"/><circle class="one" cx="${n(one[2])}" cy="${n(one[3])}" r="${n(Math.min(one[4], one[5]) * 0.18)}"/><g class="pins" style="font-size:${n(fs)}px">${words}</g>`];
}

export async function parts(sec) {
  const { known, all, wall } = await (await fetch(new URL("./data/parts.json", import.meta.url))).json(), $ = (q) => sec.querySelector(q), box = $(".wall"), big = $(".one-part svg"), tell = $(".one-part .tell");
  sec.querySelectorAll("[data-known]").forEach((e) => (e.textContent = known)); sec.querySelectorAll("[data-all]").forEach((e) => (e.textContent = all));
  const items = wall.map((p) => { const [a, b, c, d] = bounds(p); return { p, a, b, w: c - a, h: d - b }; });
  box.innerHTML = `<svg role="listbox" aria-label="Real parts, all at one scale"><defs><radialGradient id="torch" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="30"><stop class="t0" offset="0"/><stop class="t1" offset=".3"/><stop class="t2" offset="1"/></radialGradient></defs>${items.map(({ p }, i) => `<g role="option" aria-selected="false" tabindex="${i ? -1 : 0}" data-i="${i}" aria-label="${esc(`${p[1]}, ${p[4]}`)}"><rect class="grab"/><path fill="url(#torch)" d="${p[6].map(pad).join("")}"/>${p[6].some((q) => q[7]) ? `<path class="drill" d="${p[6].map(hole).join("")}"/>` : ""}</g>`).join("")}</svg>`;
  const svg = $(".wall svg"), torch = $("#torch"), gs = [...svg.querySelectorAll("g[data-i]")]; let W = 0, H = 0, now = -1;
  const lay = () => {
    const w = box.clientWidth, tall = innerWidth < 900 ? 420 : 640; if (!w) return;
    let s = 13; for (; s > 3; s -= 0.25) { if (Math.max(...items.map((i) => i.w)) * s > w) continue; if (pack(items, w / s, 2.6) * s <= tall) break; }
    H = pack(items, w / s, 2.6); W = w / s; svg.setAttribute("viewBox", `0 0 ${n(W)} ${n(H)}`); svg.style.aspectRatio = `${n(W)} / ${n(H)}`;
    items.forEach((it, i) => { const [x, y] = it.at; gs[i].setAttribute("transform", `translate(${n(x - it.a)} ${n(y - it.b)})`); gs[i].style.setProperty("--d", `${Math.round((x / W + y / H) * 420)}ms`); const g = gs[i].firstChild; g.setAttribute("x", n(it.a - 1.2)); g.setAttribute("y", n(it.b - 1.2)); g.setAttribute("width", n(it.w + 2.4)); g.setAttribute("height", n(it.h + 2.4)); });
    torch.setAttribute("r", n(Math.max(W * 0.34, 22)));
  };
  const light = (x, y) => { torch.setAttribute("cx", n(x)); torch.setAttribute("cy", n(y)); };
  const show = (i, focus) => {
    if (i === now) return; now = i; const p = wall[i], [view, art] = portrait(p); gs.forEach((g, k) => { g.setAttribute("aria-selected", k === i); g.tabIndex = k === i ? 0 : -1; }); if (focus) gs[i].focus();
    big.setAttribute("viewBox", view); big.innerHTML = art; const [a, b, c, d] = bounds(p), pins = p[6].map((q) => q[1].split("/")[0]), pick = pins.find((t) => t === "IO18") || pins.find((t) => /^(IO\d|SDA|OUT|PA|PB|DO|TX|S?DI|A\d|G$|D\+)/.test(t)) || pins.find(Boolean) || "1";
    tell.innerHTML = `<h3>${esc(p[1])}</h3><p>${esc(p[2])}<br />${esc(p[3])}, ${esc(p[4])}</p><dl><div><dt>Pads</dt><dd>${p[6].length}</dd></div><div><dt>Across them</dt><dd>${(c - a).toFixed(1)} × ${(d - b).toFixed(1)} mm</dd></div></dl><pre tabindex="0">U1:  { part_id: ${esc(p[0])} }\nWIRE: [U1.${esc(pick)}, R1.1]</pre><button type="button" class="btn small quiet" data-part="${esc(p[0])}">Read its part file</button>`;
  };
  lay(); show(0); let lw = box.clientWidth; new ResizeObserver(() => { if (box.clientWidth !== lw) { lw = box.clientWidth; lay(); } }).observe(box);
  const hit = (e) => e.target.closest("g[data-i]"); let held = 0;
  svg.addEventListener("pointermove", (e) => { const r = svg.getBoundingClientRect(); held = performance.now(); light(((e.clientX - r.left) / r.width) * W, ((e.clientY - r.top) / r.height) * H); if (e.pointerType === "mouse") { const g = hit(e); if (g) show(+g.dataset.i); } });
  svg.addEventListener("click", (e) => { const g = hit(e); if (g) { held = performance.now(); show(+g.dataset.i); } });
  svg.addEventListener("keydown", (e) => { const k = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key]; if (!k) return; e.preventDefault(); const i = (now + k + wall.length) % wall.length; held = performance.now() + 6000; show(i, true); const it = items[i]; light(it.at[0] + it.w / 2, it.at[1] + it.h / 2); });
  tell.addEventListener("click", (e) => { const b = e.target.closest("[data-part]"); if (b) { document.querySelector("#bench")?.dispatchEvent(new CustomEvent("part", { detail: b.dataset.part })); document.querySelector("#spec")?.scrollIntoView({ behavior: calm.matches ? "auto" : "smooth" }); } });

  // A light crosses the wall by itself until a pointer takes it, at 30 pictures a second and only on screen.
  light(W * 0.3, H * 0.3); if (calm.matches) { box.classList.add("up"); return; }
  let seen = false, last = 0, id = 0; const wander = (t) => { id = seen ? requestAnimationFrame(wander) : 0; if (t - last < 32 || t - held < 2600) return; last = t; light(W * (0.5 + 0.46 * Math.sin(t / 3700)), H * (0.5 + 0.42 * Math.sin(t / 2300 + 1))); };
  new IntersectionObserver((es) => { seen = es.at(-1).isIntersecting; if (seen) { box.classList.add("up"); id ||= requestAnimationFrame(wander); } }, { rootMargin: "-8% 0px" }).observe(box);
}

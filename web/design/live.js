// Makes the drawn screens respond: places, tabs, segments, rows, layers, grips, sliders and the things that open on top.
import { SCREENS, OVER } from "./screens.js";
import { ruler } from "./draw.js";
import { AHEAD } from "./ahead.js";
export function start(app, board, pics) {
  let at = "board", over = "", wide = {};
  const VIEW = { Copper: "board", "3D": "solid", Heat: "heat", Sheet: "draw" };
  const go = (id, open = "") => {
    if (!SCREENS[id]) id = "board";
    const same = id === at && app.firstElementChild; at = id; over = open;
    app.innerHTML = SCREENS[id](board, pics);
    const wb = app.querySelector(".wb"); if (wb && open && OVER[open]) wb.insertAdjacentHTML("beforeend", OVER[open](board, pics));
    if (AHEAD.screens[id]) app.querySelector(".oc-status .grow")?.insertAdjacentHTML("afterend", `<details class="wb-ahead"><summary>Not all of this is built yet</summary><p>${AHEAD.screens[id]}</p></details>`);
    if (wb) for (const [k, v] of Object.entries(wide)) wb.style.setProperty(k, v + "px");
    try { if (location.hash.slice(1) !== id) history.replaceState(null, "", "#" + id); } catch { location.hash = id; }
    if (!same) scrollTo(0, 0);
    app.querySelector(".wb-palette input")?.focus(); requestAnimationFrame(rule);
  };
  /* rulers follow what the board is really showing */
  const rule = () => { for (const st of app.querySelectorAll(".wb-stage")) { const svg = st.querySelector(".plan"), t = st.querySelector(".ruler.top"), l = st.querySelector(".ruler.left"); if (!svg || !t || !l || !svg.getScreenCTM) continue; const m = svg.getScreenCTM(); if (!m || !m.a) continue; const r = st.getBoundingClientRect(), by = [1, 2, 5, 10, 20, 50].find((n) => n * m.a > 46) || 50, x0 = (r.left + 18 - m.e) / m.a, y0 = (r.top + 18 - m.f) / m.d; const mk = (side, s0, len) => { const first = Math.ceil(s0 / by) * by, off = (first - s0) * m.a; const h = ruler(len + by * m.a, { side, step: by * m.a, from: first - by, by }); const d = document.createElement("div"); d.innerHTML = h; const e = d.firstElementChild; e.style[side === "top" ? "left" : "top"] = 18 + off - by * m.a + "px"; return e; }; t.replaceWith(mk("top", x0, r.width)); l.replaceWith(mk("left", y0, r.height)); } };
  addEventListener("resize", rule);
  document.addEventListener("click", (e) => {
    const q = (s) => e.target.closest(s); let x;
    if ((x = q("[data-go]"))) { e.preventDefault(); return go(x.dataset.go); }
    if ((x = q("[data-open]"))) return go(at, over === x.dataset.open ? "" : x.dataset.open);
    if (e.target.classList.contains("wb-over")) return go(at);
    if (over === "switch" && !q(".oc-plate")) return go(at);
    if ((x = q(".oc-seg > button"))) { const t = VIEW[x.textContent.trim()]; if (t && ["board", "solid", "heat", "draw", "focus"].includes(at) && t !== "draw") return go(t); for (const b of x.parentElement.children) b.setAttribute("aria-pressed", b === x); return; }
    if ((x = q(".oc-files > button"))) { const t = x.textContent.trim(); return t === "Board" ? go("board") : t.startsWith("Channel") ? go("draw") : undefined; }
    if ((x = q("[role=tab]"))) { for (const b of x.parentElement.children) if (b.matches("[role=tab]")) b.setAttribute("aria-selected", b === x); return; }
    if ((x = q(".wb-tools .oc-btn, .held"))) { for (const b of x.parentElement.children) b.classList?.toggle("is-on", b === x); return; }
    if ((x = q('[aria-label="Open the panels"]'))) return go("board");
    if ((x = q(".oc-row, .oc-table > div:not(.h), .oc-check")) && !q("a")) { if (q(".oc-row .oc-btn")) { x.classList.toggle("is-off"); return; } for (const b of x.parentElement.children) b.classList?.remove("is-on"); x.classList.add("is-on"); }
  });
  document.addEventListener("keydown", (e) => {
    const typing = /INPUT|TEXTAREA/.test(document.activeElement?.tagName || "");
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); return go(at, over ? "" : "palette"); }
    if (e.key === "Escape" && over) return go(at);
    if (!typing && /^[1-7]$/.test(e.key)) return go(["home", "draw", "board", "run", "check", "make", "agent"][e.key - 1]);
  });
  document.addEventListener("pointerdown", (e) => {
    const grip = e.target.closest(".wb-grip"), sl = e.target.closest(".oc-slide:not(.is-off)");
    if (grip) { const wb = grip.closest(".wb"), side = grip.nextElementSibling?.classList.contains("side"), k = side ? "--side" : "--left", dock = side ? grip.nextElementSibling : grip.previousElementSibling, w0 = dock.offsetWidth, x0 = e.clientX; grip.classList.add("is-hover"); const mv = (m) => { wide[k] = Math.round(Math.min(460, Math.max(200, w0 + (side ? -1 : 1) * (m.clientX - x0)))); wb.style.setProperty(k, wide[k] + "px"); }, up = () => { removeEventListener("pointermove", mv); removeEventListener("pointerup", up); grip.classList.remove("is-hover"); rule(); }; addEventListener("pointermove", mv); addEventListener("pointerup", up); e.preventDefault(); }
    else if (sl && sl.querySelectorAll("u").length === 1) { const mv = (m) => { const r = sl.getBoundingClientRect(), p = Math.min(100, Math.max(0, (m.clientX - r.left) / r.width * 100)); sl.querySelector("b").style.width = p + "%"; sl.querySelector("u").style.left = p + "%"; }, up = () => { removeEventListener("pointermove", mv); removeEventListener("pointerup", up); }; mv(e); addEventListener("pointermove", mv); addEventListener("pointerup", up); }
  });
  go(location.hash.slice(1) || "board"); return go;
}

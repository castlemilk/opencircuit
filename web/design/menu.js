// The site's menu (menu.css). It takes a bar whose links already work, and gives the ones with a `data-panel` a panel:
//   menu(document.querySelector(".menubar"), { studio: { rows: [[href, name, words, picture]], all: [href, words], big: [href, words, picture] } })
// Pictures are asked for the first time a panel is opened, so a page that is only read never loads them.
const ICON = { down: "M4 6l4 4 4-4", right: "M3 8h9M8.5 4.5L12 8l-3.5 3.5", out: "M4.5 11.5l7-7M6 4.5h5.5V10" };
export const icon = (n, cls = "") => `<svg class="mb-i ${cls}" viewBox="0 0 16 16" aria-hidden="true"><path d="${ICON[n]}"/></svg>`;

export function panel({ rows, all, big }, { small, large }) {
  return `<i class="mb-plate"></i><div class="mb-body"><div class="mb-rows">${rows.map(([href, name, words, pic]) => `<a class="mb-row" href="${href}" data-pic="${pic}"><img data-src="${small(pic)}" alt="" width="112" height="83" /><div><b>${name}</b><span>${words}</span></div></a>`).join("")}<a class="mb-all" href="${all[0]}">${all[1]}${icon("right")}</a></div>
    <a class="mb-big" href="${big[0]}"><div class="mb-pics">${[big[2], ...rows.map((r) => r[3])].map((p, i) => `<img data-src="${large(p)}" data-pic="${p}" class="${i ? "" : "on"}" alt="" />`).join("")}</div><div class="mb-say"><span>${big[1]}</span>${icon("out")}</div></a></div>`;
}

export function menu(bar, panels, where) {
  const nav = bar.querySelector("nav"), toggle = bar.querySelector(".mb-toggle"), run = bar.querySelector(".mb-run"), rest = [...document.body.children].filter((n) => !n.contains(bar) && !/SCRIPT|STYLE|svg/.test(n.tagName));
  const phone = matchMedia("(max-width: 1040px)"), mouse = matchMedia("(hover: hover) and (pointer: fine)");
  let open = null, timer = 0, pressed = 0;

  const items = [...nav.querySelectorAll("[data-panel]")].map((a) => {
    const p = panels[a.dataset.panel], li = a.parentElement, b = document.createElement("button"), drop = document.createElement("div");
    b.type = "button"; b.innerHTML = a.innerHTML; b.setAttribute("aria-expanded", "false"); b.setAttribute("aria-controls", (drop.id = `menu-${a.dataset.panel}`));
    if (a.hasAttribute("aria-current")) b.setAttribute("aria-current", "true");
    drop.className = "mb-drop"; drop.innerHTML = panel(p, where); a.replaceWith(b); li.append(drop);
    return { li, b, drop, p };
  });

  // The trace runs to the open item, or to the one for this page.
  const trace = (to = open?.b || nav.querySelector("[aria-current]")) => {
    if (!run || phone.matches) return; const r = bar.getBoundingClientRect(), t = to?.getBoundingClientRect();
    run.classList.toggle("on", !!t); if (!t) return; const x = t.left + t.width / 2 - r.left; run.style.setProperty("--to", `${x.toFixed(1)}px`); run.style.setProperty("--part", (x / r.width).toFixed(4));
  };
  const fetchPics = (it, big) => it.drop.querySelectorAll(big ? "img[data-src]" : ".mb-row img[data-src]").forEach((i) => { i.src = i.dataset.src; i.removeAttribute("data-src"); });
  const show = (it) => {
    clearTimeout(timer); if (open === it) return;
    if (open) { open.li.classList.remove("mb-shown"); open.b.setAttribute("aria-expanded", "false"); }
    open = it;
    if (it) {
      fetchPics(it, !phone.matches); it.li.classList.add("mb-shown"); it.b.setAttribute("aria-expanded", "true");
      if (!phone.matches) { const r = bar.getBoundingClientRect(), t = it.b.getBoundingClientRect(); it.drop.style.setProperty("--left", `${Math.max(0, Math.min(t.left - r.left - 24, r.width - it.drop.offsetWidth))}px`); }
    }
    if (!phone.matches) bar.classList.toggle("open", !!it);
    trace();
  };
  const sheet = (yes) => {
    bar.classList.toggle("open", yes); toggle.setAttribute("aria-expanded", yes); document.documentElement.style.overflow = yes ? "hidden" : ""; rest.forEach((n) => (n.inert = yes));
    if (yes) { nav.scrollTop = 0; show(items.find((i) => i.b.hasAttribute("aria-current")) || null); bar.classList.add("open"); } else show(null);
  };
  const shut = () => (phone.matches ? sheet(false) : show(null));

  for (const it of items) {
    it.b.addEventListener("click", () => { if (performance.now() - pressed < 350 && open === it) return; show(open === it ? null : it); });
    it.li.addEventListener("pointerenter", (e) => { if (e.pointerType !== "mouse" || phone.matches) return; clearTimeout(timer); timer = setTimeout(() => { if (open !== it) { pressed = performance.now(); show(it); } }, open ? 40 : 110); });
    it.li.addEventListener("pointerleave", (e) => { if (e.pointerType !== "mouse" || phone.matches) return; clearTimeout(timer); timer = setTimeout(() => show(null), 220); });
    // The big picture shows whichever row you are on.
    const big = it.drop.querySelector(".mb-big"), say = big.querySelector(".mb-say span"), look = (row) => {
      it.drop.querySelectorAll(".mb-big img").forEach((i) => i.classList.toggle("on", i.dataset.pic === (row ? row.dataset.pic : it.p.big[2]))); say.textContent = row ? row.querySelector("b").textContent : it.p.big[1]; big.href = row ? row.getAttribute("href") : it.p.big[0]; it.drop.querySelectorAll(".mb-row").forEach((r) => r.classList.toggle("mb-lit", r === row));
    };
    it.drop.querySelectorAll(".mb-row").forEach((r) => { r.addEventListener("pointerenter", () => look(r)); r.addEventListener("focus", () => look(r)); });
    it.b.addEventListener("pointerenter", () => look(null)); it.b.addEventListener("focus", () => look(null));
  }
  if (mouse.matches) nav.querySelectorAll(":scope > ul > li > a").forEach((a) => { a.addEventListener("pointerenter", () => { if (!phone.matches) { show(null); trace(a); } }); a.addEventListener("pointerleave", () => trace()); });
  toggle.addEventListener("click", () => sheet(!bar.classList.contains("open")));
  nav.addEventListener("click", (e) => { if (e.target.closest("a")) shut(); });
  bar.addEventListener("keydown", (e) => {
    const tops = [...nav.querySelectorAll(":scope > ul > li > :is(a, button)")], at = tops.indexOf(document.activeElement), links = open ? [...open.drop.querySelectorAll(".mb-row, .mb-all")] : [], in_ = links.indexOf(document.activeElement);
    if (e.key === "Escape" && bar.classList.contains("open")) { const back = phone.matches ? toggle : open?.b; shut(); back?.focus(); }
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") { const d = e.key === "ArrowDown" ? 1 : -1; if (in_ >= 0) { e.preventDefault(); (links[in_ + d] || (d < 0 ? open.b : links[in_])).focus(); } else if (at >= 0 && d > 0 && !phone.matches) { const it = items.find((i) => i.b === tops[at]); if (it) { e.preventDefault(); show(it); it.drop.querySelector(".mb-row").focus(); } } }
    else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && at >= 0 && !phone.matches) { e.preventDefault(); const to = tops[(at + (e.key === "ArrowRight" ? 1 : -1) + tops.length) % tops.length], was = open; to.focus(); if (was) show(items.find((i) => i.b === to) || null); }
  });
  bar.addEventListener("focusout", (e) => { if (!phone.matches && open && e.relatedTarget && !open.li.contains(e.relatedTarget)) show(null); });
  document.addEventListener("pointerdown", (e) => { if (open && !phone.matches && !bar.contains(e.target)) show(null); });
  phone.addEventListener("change", () => { sheet(false); trace(); });
  new ResizeObserver(() => trace()).observe(bar); document.fonts?.ready.then(() => trace());
  return { show: (n) => show(items.find((i) => i.drop.id === `menu-${n}`) || null), shut };
}

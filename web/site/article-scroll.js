(() => {
  "use strict";

  const article = document.querySelector(".post-body");
  if (!article) return;

  const headings = [...article.querySelectorAll("h2[id], h3[id]")].map((el) => ({
    el,
    id: el.id,
    level: el.tagName === "H3" ? 3 : 2,
    text: (el.dataset.plain || el.textContent || "").trim(),
  }));

  // Inject subtle copy-anchor buttons on headings
  for (const h of headings) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "oc-h-anchor";
    btn.setAttribute("aria-label", `Copy link to ${h.text}`);
    btn.textContent = "#";
    btn.addEventListener("click", async () => {
      const url = `${location.origin}${location.pathname}#${encodeURIComponent(h.id)}`;
      history.replaceState(null, "", `#${encodeURIComponent(h.id)}`);
      try {
        await navigator.clipboard.writeText(url);
        btn.textContent = "ok";
        setTimeout(() => (btn.textContent = "#"), 1200);
      } catch {
        // Fallback already updated URL hash
      }
    });
    h.el.appendChild(btn);
  }

  // 1. Top reading progress hairline
  const readBar = document.createElement("div");
  readBar.className = "oc-read-bar";
  readBar.setAttribute("aria-hidden", "true");
  const readFill = document.createElement("i");
  readBar.appendChild(readFill);
  document.body.appendChild(readBar);

  // 2. Left-edge Scrubbable SectionTrack (ArticleScroller, inspired by benebsworth.com)
  let track = null;
  let thumbEl = null;
  let panelEl = null;
  let triggerBtn = null;
  let countEl = null;
  let tickEls = [];
  let panelLinks = [];
  let openMode = null; // null | "hover" | "pinned"
  let drag = null;
  let skipClick = false;

  if (headings.length >= 2) {
    track = document.createElement("div");
    track.className = "oc-track";
    track.dataset.sectionScroller = "";

    const panelId = "oc-section-panel";
    track.innerHTML = `<button type="button" class="oc-track-handle" aria-label="Browse sections" aria-expanded="false" aria-controls="${panelId}">
        <span class="oc-track-thumb" aria-hidden="true"></span>
      </button>
      <nav class="oc-track-panel" id="${panelId}" aria-label="Article sections" hidden>
        <div class="oc-track-head">
          <span class="oc-track-title">Sections</span>
          <span class="oc-track-count">1 / ${headings.length}</span>
          <button type="button" class="oc-track-close" aria-label="Close sections">×</button>
        </div>
        <ol></ol>
        <div class="oc-track-foot">
          <span>Drag rail · J / K jump</span>
          <button type="button" class="oc-track-top">Top ↑</button>
        </div>
      </nav>`;
    document.body.appendChild(track);

    triggerBtn = track.querySelector(".oc-track-handle");
    thumbEl = track.querySelector(".oc-track-thumb");
    panelEl = track.querySelector(".oc-track-panel");
    countEl = track.querySelector(".oc-track-count");
    const ol = track.querySelector("ol");

    tickEls = headings.map((h) => {
      const t = document.createElement("span");
      t.className = "oc-track-tick";
      t.setAttribute("aria-hidden", "true");
      t.dataset.depth = String(h.level);
      triggerBtn.appendChild(t);
      return t;
    });

    panelLinks = headings.map((h, i) => {
      const li = document.createElement("li");
      li.dataset.depth = String(h.level);
      const a = document.createElement("a");
      a.href = `#${encodeURIComponent(h.id)}`;
      const num = document.createElement("span");
      num.setAttribute("aria-hidden", "true");
      num.textContent = String(i + 1).padStart(2, "0");
      a.append(num, document.createTextNode(h.text));
      a.addEventListener("click", (ev) => {
        if (ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey) return;
        ev.preventDefault();
        setOpen(null);
        jumpTo(h.id);
      });
      li.appendChild(a);
      ol.appendChild(li);
      return a;
    });

    function setOpen(mode) {
      openMode = mode;
      const isOpen = Boolean(mode);
      panelEl.hidden = !isOpen;
      triggerBtn.setAttribute("aria-expanded", String(isOpen));
    }

    track.addEventListener("pointerenter", (ev) => {
      if (ev.pointerType === "mouse" && !openMode) setOpen("hover");
    });
    track.addEventListener("pointerleave", () => {
      if (openMode === "hover") setOpen(null);
    });
    track.querySelector(".oc-track-close").addEventListener("click", () => {
      setOpen(null);
      triggerBtn.focus({ preventScroll: true });
    });
    track.querySelector(".oc-track-top").addEventListener("click", () => {
      setOpen(null);
      window.scrollTo({ top: 0, behavior: reducedMotion() ? "auto" : "smooth" });
    });

    document.addEventListener(
      "pointerdown",
      (ev) => {
        if (openMode && !track.contains(ev.target)) setOpen(null);
      },
      true
    );
    document.addEventListener("keydown", (ev) => {
      if (ev.key === "Escape" && openMode) {
        if (track.contains(document.activeElement)) triggerBtn.focus({ preventScroll: true });
        setOpen(null);
      }
    });

    // Pointer drag-to-scrub on the rail
    triggerBtn.addEventListener("pointerdown", (ev) => {
      if (ev.button !== 0 || !ev.isPrimary) return;
      skipClick = false;
      const rect = triggerBtn.getBoundingClientRect();
      const y = ev.clientY - rect.top;
      const g = measure();
      const grab = y >= g.thumbTop && y <= g.thumbTop + g.thumbH ? y - g.thumbTop : g.thumbH / 2;
      drag = { startY: ev.clientY, offset: rect.top + grab, moved: false };
      triggerBtn.setPointerCapture(ev.pointerId);
    });
    triggerBtn.addEventListener("pointermove", (ev) => {
      if (!drag || !ev.isPrimary) return;
      if (!drag.moved && Math.abs(ev.clientY - drag.startY) < 4) return;
      drag.moved = true;
      const g = measure();
      if (g.travel <= 0) return;
      const pct = Math.max(0, Math.min(1, (ev.clientY - drag.offset) / g.travel));
      window.scrollTo({ top: pct * g.maxScroll, behavior: "instant" });
    });
    triggerBtn.addEventListener("pointerup", (ev) => {
      if (!ev.isPrimary) return;
      skipClick = Boolean(drag?.moved);
      if (skipClick) setOpen(null);
      drag = null;
    });
    triggerBtn.addEventListener("lostpointercapture", () => {
      drag = null;
    });
    triggerBtn.addEventListener("click", (ev) => {
      if (skipClick && ev.detail) return;
      setOpen(openMode === "pinned" ? null : "pinned");
    });
  }

  // 3. Mobile collapsible ToC auto-collapse before scrolling
  const mobileToc = document.querySelector(".oc-mobile-toc");
  const mobileLinks = mobileToc ? [...mobileToc.querySelectorAll("a[href^='#']")] : [];
  for (const a of mobileLinks) {
    a.addEventListener("click", (ev) => {
      if (ev.metaKey || ev.ctrlKey || ev.shiftKey || ev.altKey) return;
      ev.preventDefault();
      mobileToc.open = false;
      jumpTo(decodeURIComponent(a.getAttribute("href").slice(1)));
    });
  }

  // 4. Desktop sticky ToC links & live percent readout
  const stickyToc = document.querySelector(".post-toc");
  const stickyLinks = stickyToc ? [...stickyToc.querySelectorAll("ul a[href^='#']")] : [];
  let tocPctEl = null;
  if (stickyToc) {
    const prog = document.createElement("div");
    prog.className = "post-toc-progress";
    prog.innerHTML = `<span>Reading progress</span><b id="oc-toc-pct">0%</b>`;
    stickyToc.insertBefore(prog, stickyToc.querySelector(".post-toc-cta"));
    tocPctEl = prog.querySelector("#oc-toc-pct");
  }

  function reducedMotion() {
    return matchMedia("(prefers-reduced-motion: reduce)").matches;
  }

  function jumpTo(id) {
    const target = document.getElementById(id);
    if (!target) return;
    history.replaceState(null, "", `#${encodeURIComponent(id)}`);
    target.scrollIntoView({ behavior: reducedMotion() ? "auto" : "smooth", block: "start" });
  }

  // J / K keyboard navigation between sections (when not typing in inputs)
  let activeIdx = 0;
  document.addEventListener("keydown", (ev) => {
    if (ev.metaKey || ev.ctrlKey || ev.altKey) return;
    const tag = document.activeElement?.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || document.activeElement?.isContentEditable) return;
    if (ev.key === "j" && activeIdx + 1 < headings.length) {
      jumpTo(headings[activeIdx + 1].id);
    } else if (ev.key === "k" && activeIdx > 0) {
      jumpTo(headings[activeIdx - 1].id);
    }
  });

  function measure() {
    const docH = Math.max(document.documentElement.scrollHeight, 1);
    const vh = window.innerHeight || 1;
    const maxScroll = Math.max(0, docH - vh);
    const scrollY = Math.max(0, window.scrollY || 0);
    const trackH = triggerBtn ? triggerBtn.clientHeight : 0;
    const thumbH = trackH ? Math.min(trackH, Math.max(32, (trackH * vh) / docH)) : 0;
    const travel = Math.max(0, trackH - thumbH);
    const ratio = maxScroll ? Math.min(1, scrollY / maxScroll) : 0;
    const thumbTop = travel * ratio;
    return { docH, vh, maxScroll, scrollY, trackH, thumbH, travel, ratio, thumbTop };
  }

  function layoutTicks() {
    if (!track) return;
    const g = measure();
    track.dataset.idle = String(g.maxScroll < 80);
    for (let i = 0; i < headings.length; i++) {
      const top = headings[i].el.getBoundingClientRect().top + window.scrollY;
      tickEls[i].style.top = `${(top / g.docH) * 100}%`;
    }
  }

  let raf = 0;
  function update() {
    raf = 0;
    const g = measure();
    readFill.style.transform = `scaleX(${g.ratio.toFixed(4)})`;
    if (tocPctEl) tocPctEl.textContent = `${Math.round(g.ratio * 100)}%`;

    if (thumbEl) {
      thumbEl.style.top = `${g.thumbTop}px`;
      thumbEl.style.height = `${g.thumbH}px`;
    }

    // Active section (last heading above 28% of viewport)
    const pivot = window.scrollY + Math.min(200, g.vh * 0.28);
    let idx = 0;
    for (let i = 0; i < headings.length; i++) {
      const y = headings[i].el.getBoundingClientRect().top + window.scrollY;
      if (y <= pivot) idx = i;
      else break;
    }
    activeIdx = idx;
    const activeId = headings[idx]?.id;

    if (countEl) countEl.textContent = `${idx + 1} / ${headings.length}`;
    for (let i = 0; i < tickEls.length; i++) {
      tickEls[i].dataset.current = String(i === idx);
    }
    for (let i = 0; i < panelLinks.length; i++) {
      if (i === idx) panelLinks[i].setAttribute("aria-current", "location");
      else panelLinks[i].removeAttribute("aria-current");
    }
    for (const a of [...stickyLinks, ...mobileLinks]) {
      const id = decodeURIComponent((a.getAttribute("href") || "").slice(1));
      if (id === activeId) a.setAttribute("aria-current", "location");
      else a.removeAttribute("aria-current");
    }
  }

  const schedule = () => {
    if (!raf) raf = requestAnimationFrame(update);
  };

  window.addEventListener("scroll", schedule, { passive: true });
  window.addEventListener("resize", () => {
    layoutTicks();
    schedule();
  });
  window.addEventListener("load", () => {
    layoutTicks();
    update();
  });

  layoutTicks();
  update();
})();

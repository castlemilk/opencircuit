(() => {
  "use strict";

  // 1. Copy buttons on standalone code blocks & CodeTabs
  document.addEventListener("click", async (e) => {
    const copyBtn = e.target.closest(".mdx-copy-btn");
    if (copyBtn) {
      const wrap = copyBtn.closest(".mdx-code-wrap, .mdx-codetabs");
      const activePanel = wrap?.querySelector(".mdx-codetab-panel:not([hidden])") || wrap;
      const code = activePanel?.querySelector("pre code");
      if (!code) return;
      try {
        await navigator.clipboard.writeText(code.textContent || "");
        const prev = copyBtn.textContent;
        copyBtn.textContent = "Copied";
        copyBtn.dataset.copied = "true";
        setTimeout(() => {
          copyBtn.textContent = prev;
          delete copyBtn.dataset.copied;
        }, 1600);
      } catch {
        copyBtn.textContent = "Failed";
      }
      return;
    }

    // 2. CodeTabs switching
    const tabBtn = e.target.closest(".mdx-codetab-btn");
    if (tabBtn) {
      const root = tabBtn.closest(".mdx-codetabs");
      if (!root) return;
      const idx = tabBtn.dataset.tab;
      for (const b of root.querySelectorAll(".mdx-codetab-btn")) {
        b.setAttribute("aria-selected", String(b === tabBtn));
      }
      for (const p of root.querySelectorAll(".mdx-codetab-panel")) {
        p.hidden = p.dataset.tab !== idx;
      }
      return;
    }

    // 3. LayerStack interactive inspection
    const layerRow = e.target.closest(".mdx-stack-row");
    if (layerRow) {
      const root = layerRow.closest(".mdx-stack");
      const detail = root?.querySelector(".mdx-stack-detail");
      if (!root || !detail) return;
      for (const r of root.querySelectorAll(".mdx-stack-row")) {
        r.setAttribute("aria-pressed", String(r === layerRow));
      }
      detail.textContent = layerRow.dataset.detail || "";
      return;
    }

    // 4. Figure lightbox open/close
    const figBtn = e.target.closest(".mdx-figure-btn");
    if (figBtn) {
      openLightbox(figBtn.dataset.src, figBtn.dataset.alt, figBtn.dataset.caption);
      return;
    }
    if (e.target.closest(".oc-lightbox-close") || e.target.classList.contains("oc-lightbox")) {
      closeLightbox();
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeLightbox();
  });

  let lightbox = null;
  function ensureLightbox() {
    if (lightbox) return lightbox;
    const el = document.createElement("div");
    el.className = "oc-lightbox";
    el.hidden = true;
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-modal", "true");
    el.setAttribute("aria-label", "Expanded figure");
    el.innerHTML = `<div class="oc-lightbox-inner">
      <div class="oc-lightbox-bar"><span>Figure preview · Press Esc to close</span><button type="button" class="oc-lightbox-close">Close</button></div>
      <img alt="" />
      <div class="oc-lightbox-cap"></div>
    </div>`;
    document.body.appendChild(el);
    lightbox = el;
    return el;
  }

  function openLightbox(src, alt, caption) {
    const el = ensureLightbox();
    const img = el.querySelector("img");
    const cap = el.querySelector(".oc-lightbox-cap");
    img.src = src || "";
    img.alt = alt || "";
    cap.textContent = caption || alt || "";
    cap.hidden = !cap.textContent;
    el.hidden = false;
    el.querySelector(".oc-lightbox-close")?.focus();
  }

  function closeLightbox() {
    if (lightbox && !lightbox.hidden) lightbox.hidden = true;
  }
})();

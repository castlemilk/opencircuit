(() => {
  "use strict";

  const sections = Array.from(document.querySelectorAll(".doc-section"));
  const navLinks = Array.from(document.querySelectorAll(".docs-sidebar .nav-link"));
  const tocNav = document.getElementById("docs-toc-nav");
  const searchInput = document.getElementById("docs-search");
  const searchCount = document.getElementById("docs-search-count");
  const sidebar = document.getElementById("docs-sidebar");
  const mobileBtn = document.getElementById("btn-docs-menu");

  // 1. Build Right TOC links from sections
  const tocLinks = [];
  if (tocNav) {
    for (const sec of sections) {
      const heading = sec.querySelector("h1, h2");
      if (!heading || !sec.id) continue;
      const a = document.createElement("a");
      a.href = `#${sec.id}`;
      a.textContent = heading.textContent.trim();
      tocNav.appendChild(a);
      tocLinks.push(a);
    }
  }

  // 2. Wrap every <pre> block with an accessible Copy button
  for (const pre of document.querySelectorAll(".docs-main pre")) {
    const wrap = document.createElement("div");
    wrap.className = "code-wrap";
    pre.parentNode.insertBefore(wrap, pre);
    wrap.appendChild(pre);

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "doc-copy-btn";
    btn.textContent = "Copy";
    btn.addEventListener("click", async () => {
      const txt = pre.textContent || "";
      try {
        await navigator.clipboard.writeText(txt);
        btn.textContent = "Copied";
        setTimeout(() => {
          btn.textContent = "Copy";
        }, 1400);
      } catch {
        btn.textContent = "Select";
      }
    });
    wrap.appendChild(btn);
  }

  // 3. Instant Full-Text Search across sections & '/' shortcut
  function applySearch() {
    const q = (searchInput?.value || "").trim().toLowerCase();
    let shown = 0;
    for (const sec of sections) {
      const hay = `${sec.dataset.search || ""} ${sec.textContent || ""}`.toLowerCase();
      const match = !q || hay.includes(q);
      sec.classList.toggle("search-hidden", !match);
      if (match) shown++;
    }
    if (searchCount) {
      searchCount.textContent = q ? `${shown}/${sections.length}` : "";
    }
  }

  searchInput?.addEventListener("input", applySearch);
  window.addEventListener("keydown", (e) => {
    if (e.key === "/" && !["INPUT", "TEXTAREA"].includes(document.activeElement?.tagName)) {
      e.preventDefault();
      searchInput?.focus();
    } else if (e.key === "Escape" && document.activeElement === searchInput) {
      searchInput.value = "";
      applySearch();
      searchInput.blur();
    }
  });

  // 4. Mobile drawer toggle
  mobileBtn?.addEventListener("click", () => {
    const open = sidebar?.classList.toggle("open");
    mobileBtn.setAttribute("aria-expanded", String(Boolean(open)));
  });

  for (const link of navLinks) {
    link.addEventListener("click", () => {
      sidebar?.classList.remove("open");
      mobileBtn?.setAttribute("aria-expanded", "false");
    });
  }

  // 5. Scroll-spy active highlighting for sidebar & right TOC
  if ("IntersectionObserver" in window) {
    const setActive = (id) => {
      for (const a of navLinks) a.classList.toggle("active", a.getAttribute("href") === `#${id}`);
      for (const a of tocLinks) a.classList.toggle("active", a.getAttribute("href") === `#${id}`);
    };
    const io = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((e) => e.isIntersecting)
          .sort((a, b) => b.intersectionRatio - a.intersectionRatio)[0];
        if (visible?.target?.id) setActive(visible.target.id);
      },
      { rootMargin: "-12% 0px -68% 0px", threshold: [0.05, 0.25, 0.6] },
    );
    for (const sec of sections) io.observe(sec);
  }
})();

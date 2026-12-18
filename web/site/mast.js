(() => {
  "use strict";

  const mast = document.querySelector(".oc-mast");
  if (!mast) return;

  const mobileMenu = mast.querySelector(".oc-mast-menu");
  const groups = Array.from(mast.querySelectorAll("details.oc-mast-group"));
  const mobileQ = window.matchMedia("(max-width: 860px)");

  // Sync top-level mobile menu state across viewport resizes
  const syncMenu = () => {
    if (!mobileMenu) return;
    if (!mobileQ.matches) {
      mobileMenu.open = true;
    } else {
      mobileMenu.open = false;
      for (const g of groups) g.open = false;
    }
  };
  syncMenu();
  mobileQ.addEventListener("change", syncMenu);

  // Ensure only one flyout opens at a time and wire hover-preview swapping
  for (const group of groups) {
    const rows = Array.from(group.querySelectorAll(".oc-fly-row"));
    const feature = group.querySelector(".oc-fly-feature");
    const previewImg = feature?.querySelector("img");
    const captionText = feature?.querySelector(".oc-fly-caption-text");

    const setPreview = (row) => {
      if (!row) return;
      for (const r of rows) r.classList.toggle("is-previewed", r === row);
      if (previewImg && row.dataset.previewImg) {
        previewImg.src = row.dataset.previewImg;
      }
      if (captionText && row.dataset.previewCaption) {
        captionText.textContent = row.dataset.previewCaption;
      }
      if (feature && row.getAttribute("href")) {
        feature.setAttribute("href", row.getAttribute("href"));
      }
    };

    if (rows[0]) setPreview(rows[0]);

    for (const row of rows) {
      row.addEventListener("pointerenter", () => setPreview(row));
      row.addEventListener("focus", () => setPreview(row));
      row.addEventListener("click", () => {
        group.open = false;
        if (mobileQ.matches && mobileMenu) mobileMenu.open = false;
      });
    }

    group.addEventListener("toggle", () => {
      if (group.open) {
        for (const other of groups) {
          if (other !== group) other.open = false;
        }
      }
    });
  }

  // Close flyouts on outside click or Escape
  document.addEventListener("click", (e) => {
    if (!mast.contains(e.target)) {
      for (const g of groups) g.open = false;
      if (mobileQ.matches && mobileMenu) mobileMenu.open = false;
    }
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      for (const g of groups) g.open = false;
      if (mobileQ.matches && mobileMenu) mobileMenu.open = false;
    }
  });
})();

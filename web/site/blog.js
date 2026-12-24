(() => {
  "use strict";
  const bar = document.getElementById("blog-filters");
  if (!bar) return;
  const buttons = [...bar.querySelectorAll("button[data-cat]")];
  const cards = [...document.querySelectorAll("#blog-grid .blog-card")];
  bar.addEventListener("click", (e) => {
    const btn = e.target.closest("button[data-cat]");
    if (!btn) return;
    const cat = btn.dataset.cat;
    for (const b of buttons) {
      const on = b === btn;
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    }
    for (const card of cards) {
      card.hidden = cat !== "all" && card.dataset.cat !== cat;
    }
  });
})();

(() => {
  "use strict";

  // Highlight active TOC item on scroll
  const tocLinks = Array.from(document.querySelectorAll(".spec-toc nav a"));
  const sections = tocLinks
    .map((a) => document.querySelector(a.getAttribute("href")))
    .filter(Boolean);

  if ("IntersectionObserver" in window && sections.length) {
    const io = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          const id = "#" + entry.target.id;
          for (const a of tocLinks) {
            a.classList.toggle("is-active", a.getAttribute("href") === id);
          }
        }
      }
    }, { rootMargin: "-20% 0px -65% 0px" });
    for (const s of sections) io.observe(s);
  }
})();

// Loads the bench when someone gets near it, so the top of the page stays light.
const box = document.querySelector("#bench");
const sheet = (href) => new Promise((ok) => { const l = document.createElement("link"); l.rel = "stylesheet"; l.href = new URL(href, import.meta.url).href; l.onload = l.onerror = ok; document.head.append(l); });
const open = () => Promise.all([import("./lab/lab.js"), sheet("../design/kit.css"), sheet("./lab/lab.css")]).then(([m]) => m).then((m) => m.bench(box, { from: box.dataset.from || "lamp" })).catch((e) => { console.warn("bench", e); box.innerHTML = '<p class="lead">The bench didn\'t load. You can still read <a href="https://github.com/castlemilk/opencircuit/tree/main/specs">the three formats</a>.</p>'; });
let opened; const once = () => (opened ??= open());
if (box) {
  box.addEventListener("part", (e) => { if (!opened) once().then((b) => b && box.dispatchEvent(new CustomEvent("part", { detail: e.detail }))); });
   if (["#spec", "#validator"].includes(location.hash) || !("IntersectionObserver" in window)) once(); else new IntersectionObserver((e, o) => { if (e.some((x) => x.isIntersecting)) { o.disconnect(); once(); } }, { rootMargin: "900px 0px" }).observe(box); }

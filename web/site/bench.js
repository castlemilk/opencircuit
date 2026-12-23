// Loads the bench when someone gets near it, so the top of the page stays light.
const box = document.querySelector("#bench");
const open = () => import("./lab/lab.js").then((m) => m.bench(box, { from: box.dataset.from || "lamp" })).catch((e) => { console.warn("bench", e); box.innerHTML = '<p class="lead">The bench didn\'t load. You can still read <a href="https://github.com/castlemilk/opencircuit/tree/main/specs">the three formats</a>.</p>'; });
if (box) { if (["#spec", "#validator"].includes(location.hash) || !("IntersectionObserver" in window)) open(); else new IntersectionObserver((e, o) => { if (e.some((x) => x.isIntersecting)) { o.disconnect(); open(); } }, { rootMargin: "900px 0px" }).observe(box); }

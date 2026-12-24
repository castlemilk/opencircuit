// Lazily mounts the real opencircuit-spec-wasm interactive board bench inside MDX <LiveBoardCheck> blocks.
const hosts = [...document.querySelectorAll(".mdx-bench-host")];
if (hosts.length) {
  const sheet = (href) =>
    new Promise((ok) => {
      const url = new URL(href, import.meta.url).href;
      if (document.querySelector(`link[href="${url}"]`)) return ok();
      const l = document.createElement("link");
      l.rel = "stylesheet";
      l.href = url;
      l.onload = l.onerror = ok;
      document.head.append(l);
    });

  let labMod;
  const loadLab = () =>
    (labMod ??= Promise.all([import("./lab/lab.js"), sheet("../design/kit.css"), sheet("./lab/lab.css")]).then(([m]) => m));

  const mount = (el) => {
    if (el.dataset.mounted) return;
    el.dataset.mounted = "1";
    el.innerHTML = "";
    loadLab()
      .then((m) => m.bench(el, { from: el.dataset.benchFrom || "lamp" }))
      .catch((err) => {
        console.warn("mdx-bench", err);
        el.innerHTML = `<p>Interactive WASM bench unavailable in this browser. Open the full <a href="/spec">specification page</a> to inspect the schema.</p>`;
      });
  };

  if ("IntersectionObserver" in window) {
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            io.unobserve(e.target);
            mount(e.target);
          }
        }
      },
      { rootMargin: "600px 0px" }
    );
    for (const h of hosts) io.observe(h);
  } else {
    for (const h of hosts) mount(h);
  }
}

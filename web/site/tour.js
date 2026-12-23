// A tour of the desktop app: five jobs, the real screen for each, and three things to look at on every one.
const STOPS = [
  ["draw", "Draw", "Real symbols, with the live current beside each name.", "The schematic, with a transistor picked and its lamps lit", [[12.5, 50, "Add a part", "Fifteen kinds, one click each"], [60, 18, "Symbols that react", "Copper brightens as its voltage rises, and lamps light"], [50, 87, "The scope stays open", "Four nets, in the colour each one wears everywhere"]]],
  ["board", "Board", "The same circuit in 3D, one layer at a time.", "The board in 3D with its layers pulled apart in the copper view", [[19.8, 8.6, "Layer stack", "Hide a layer, or pull the board apart"], [60.2, 11.5, "Five ways to see it", "Studio, copper, heat, drawing and stipple"], [96.5, 12.5, "The part you picked", "Its voltage, current, power and heat, as they change"]]],
  ["run", "Run", "Change a value and the waveform follows.", "A power stage running, with its switching waveform on the scope", [[50, 87, "Waveforms", "Each net you probe, against time"], [12.5, 45, "Nets", "Light one up on the board, or send it to the scope"], [89.5, 41, "Turn a value", "Supply, frequency and on time, while it runs"]]],
  ["check", "Check", "Every broken rule, by name and by part.", "The list of broken rules under the board and its schematic", [[50, 88, "What's wrong", "Rule number, the two parts, and what to try"], [2.4, 24.5, "A count that follows you", "Broken rules, from any screen"], [39.5, 7.4, "Board and schematic together", "Pick a part in one and it's marked in both"]]],
  ["make", "Make", "Parts, prices and files for the next tool.", "The parts list with prices, and the files to save", [[50, 80, "Files", "KiCad, SPICE, PDF and SVG, one click each"], [50, 91, "Parts list", "Every part, its number and what it costs"], [89.5, 24, "How it looks", "Light, glow, names and mask colour, for the picture you send"]]],
];
const calm = matchMedia("(prefers-reduced-motion: reduce)");
export function tour(box) {
  const id = box.id || "tour";
  box.innerHTML = `<div class="stops" role="tablist" aria-label="Jobs" aria-orientation="vertical">${STOPS.map(([k, n, s], i) => `<button type="button" role="tab" id="${id}-t${i}" aria-controls="${id}-p" aria-selected="false" tabindex="-1"><b>${n}</b><span><i>${s}</i></span></button>`).join("")}</div>
    <div role="tabpanel" id="${id}-p"><div class="app"><div class="film">${STOPS.map(([k, , , alt]) => `<img data-src="./site/shots/tour-${k}.webp" width="1600" height="1000" alt="${alt}" />`).join("")}</div></div><div class="finds"></div></div>`;
  const tabs = [...box.querySelectorAll("[role=tab]")], pics = [...box.querySelectorAll("img")], app = box.querySelector(".app"), film = box.querySelector(".film"), finds = box.querySelector(".finds"), panel = box.querySelector("[role=tabpanel]");
  let now = -1, timer = 0, held = calm.matches, seen = false, close = false;
  const load = (i) => { const p = pics[i]; if (p?.dataset.src) { p.src = p.dataset.src; delete p.dataset.src; } };
  const far = () => { app.classList.remove("near"); for (const b of finds.children) b.setAttribute("aria-pressed", "false"); };
  const show = (i) => {
    if (i === now) return;
    now = i; if (close) load(i); if (seen) load((i + 1) % STOPS.length);
    tabs.forEach((t, n) => { t.setAttribute("aria-selected", n === i); t.tabIndex = n === i ? 0 : -1; t.classList.toggle("past", n < i); });
    pics.forEach((p, n) => { p.classList.toggle("on", n === i); p.toggleAttribute("aria-hidden", n !== i); });
    panel.setAttribute("aria-labelledby", tabs[i].id);
    film.querySelectorAll(".at").forEach((a) => a.remove());
    far();
    finds.innerHTML = STOPS[i][4].map(([, , b, s], n) => `<button type="button" aria-pressed="false"><i>${n + 1}</i><b>${b}</b><span>${s}</span></button>`).join("");
    STOPS[i][4].forEach(([x, y], n) => {
      const a = document.createElement("span");
      a.className = "at"; a.textContent = n + 1; a.setAttribute("aria-hidden", "true"); a.style.setProperty("--px", x + "%"); a.style.setProperty("--py", y + "%");
      film.append(a);
      finds.children[n].onclick = () => { const on = finds.children[n].getAttribute("aria-pressed") === "true"; hold(); far(); if (on) return; app.style.setProperty("--x", x + "%"); app.style.setProperty("--y", y + "%"); app.classList.add("near"); finds.children[n].setAttribute("aria-pressed", "true"); };
    });
  };
  const hold = () => { held = true; clearInterval(timer); };
  tabs.forEach((t, i) => {
    t.onclick = () => { hold(); show(i); };
    t.onkeydown = (e) => { const to = { ArrowDown: i + 1, ArrowRight: i + 1, ArrowUp: i - 1, ArrowLeft: i - 1, Home: 0, End: STOPS.length - 1 }[e.key]; if (to === undefined) return; e.preventDefault(); hold(); const n = (to + STOPS.length) % STOPS.length; show(n); tabs[n].focus(); };
  });
  app.onclick = () => { hold(); far(); };
  // It moves on by itself until someone touches it, and only while it's on screen.
  let over = false;
  box.addEventListener("pointerenter", () => (over = true)); box.addEventListener("pointerleave", () => (over = false)); box.addEventListener("focusin", hold);
  show(0);
  new IntersectionObserver((es, o) => { if (!es.some((e) => e.isIntersecting)) return; o.disconnect(); close = true; load(now); }, { rootMargin: "900px 0px" }).observe(box);
  new IntersectionObserver((es) => { seen = es.at(-1).isIntersecting; clearInterval(timer); if (!seen) return; load((now + 1) % STOPS.length); if (!held) timer = setInterval(() => { if (!over && !document.hidden) show((now + 1) % STOPS.length); }, 5200); }, { threshold: 0.35 }).observe(box);
}
document.querySelectorAll(".tour .bench").forEach(tour);

// The bar at the top and the ring in the footer, shared by every page of the site.
import { ring } from "./ring.js";

const $ = (q) => document.querySelector(q);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

const top = $(".top"), menu = $(".menu");
const solid = () => top.classList.toggle("solid", scrollY > 30);
const open = (yes) => { top.classList.toggle("open", yes); menu.setAttribute("aria-expanded", yes); };
addEventListener("scroll", solid, { passive: true });
solid();
menu.addEventListener("click", () => open(!top.classList.contains("open")));
addEventListener("keydown", (e) => { if (e.key === "Escape" && top.classList.contains("open")) { open(false); menu.focus(); } });
document.querySelectorAll(".top nav a").forEach((a) => a.addEventListener("click", () => open(false)));

try {
  const f = ring($(".foot .scene"), { calm }), a = $("#closer");
  for (const [e, yes] of [["pointerenter", true], ["pointerleave", false], ["focus", true], ["blur", false]]) a.addEventListener(e, () => f.close(yes));
} catch (e) { console.warn("footer", e); }

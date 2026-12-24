// The menu at the top and the ring in the footer, shared by every page of the site.
import "./menu.js";
import { ring } from "./ring.js";

const $ = (q) => document.querySelector(q);
const calm = matchMedia("(prefers-reduced-motion: reduce)");

try {
  const f = ring($(".foot .scene"), { calm }), a = $("#closer");
  for (const [e, yes] of [["pointerenter", true], ["pointerleave", false], ["focus", true], ["blur", false]]) a.addEventListener(e, () => f.close(yes));
} catch (e) { console.warn("footer", e); }

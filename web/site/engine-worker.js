// The engine on a thread of its own, so the page keeps moving while it routes.
import init, * as m from "../src/spec-wasm/opencircuit_spec_wasm.js";
const ready = init();
addEventListener("message", async ({ data: { id, f, a } }) => {
  try { await ready; const began = performance.now(), text = m[f](...a); postMessage({ id, text, took: performance.now() - began }); }
  catch (e) { postMessage({ id, error: String(e?.message || e) }); }
});

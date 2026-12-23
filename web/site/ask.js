// Ask the engine something from another thread. Gives back its answer and how many milliseconds it took.
let worker, next = 0;
const waiting = new Map();
export function ask(f, ...a) {
  if (!worker) {
    worker = new Worker(new URL("./engine-worker.js", import.meta.url), { type: "module" });
    worker.onmessage = ({ data }) => { const w = waiting.get(data.id); waiting.delete(data.id); data.error ? w?.no(Error(data.error)) : w?.yes([JSON.parse(data.text), data.took]); };
    worker.onerror = (e) => { for (const w of waiting.values()) w.no(Error(e.message || "The engine didn't load")); waiting.clear(); worker = null; };
  }
  return new Promise((yes, no) => { const id = ++next; waiting.set(id, { yes, no }); worker.postMessage({ id, f, a }); });
}

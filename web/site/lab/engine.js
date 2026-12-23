// The Rust engine, built small for pages. It loads once, when someone gets near it.
let ready;
export function engine() {
  ready ??= import("../../src/spec-wasm/opencircuit_spec_wasm.js").then(async (m) => {
    await m.default();
    const ask = (f) => (...a) => JSON.parse(m[f](...a));
    return { version: m.engine_version(), board: ask("check_board"), record: ask("design_record"), part: ask("check_part"), parts: ask("list_parts"), source: (id) => m.part_source(id).replace(/\d+\.\d{5,}/g, (x) => String(+(+x).toFixed(4))) };
  }).catch((e) => { ready = undefined; throw e; });
  return ready;
}

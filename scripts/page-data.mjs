// Writes what the landing page shows of the parts and the router, by asking the engine built for pages.
//   task web:bench && node scripts/page-data.mjs
//   node scripts/page-data.mjs --check   fail if the pages are behind the engine (says so and passes when the engine isn't built)
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { routed } from "../web/site/routed.js";
import { SCENES } from "../web/site/scenes.js";

const at = (p) => path.join(path.dirname(fileURLToPath(import.meta.url)), "..", p), dir = "web/src/spec-wasm/opencircuit_spec_wasm", check = process.argv.includes("--check");
if (!existsSync(at(`${dir}_bg.wasm`))) { console.log("The page engine isn't built (task web:bench), so its data wasn't looked at."); process.exit(check ? 0 : 1); }
const m = await import(at(`${dir}.js`)); m.initSync({ module: readFileSync(at(`${dir}_bg.wasm`)) });

// One part for each package, and a few more of the well known ones.
const ALSO = new Set(["ne555", "lm358", "bme280", "irlz44n"]), seen = new Set(), wall = [];
let known = 0; const all = JSON.parse(m.list_parts());
for (const p of all) {
  const r = JSON.parse(m.part_pads(p.part_id)); if (!r) continue; known++;
  if (seen.has(r.package) && !ALSO.has(p.part_id)) continue; seen.add(r.package);
  wall.push([p.part_id, r.mpn, r.name, r.maker, r.package, r.body, r.pads.map(([no, name, ...q]) => [no, name, ...q.map((v) => Math.round(v * 1000) / 1000)])]);
}
const air = readFileSync(at("examples/boards/air-sensor.oc.yaml"), "utf8"), first = routed(JSON.parse(m.check_board(SCENES.air(air), 0.1, 1)));
if (!first.ok) { console.error("The air sensor board can't be ordered:", first.faults); process.exit(1); }
const files = { "web/site/data/parts.json": JSON.stringify({ known, all: all.length, wall }), "web/site/data/route.json": JSON.stringify({ file: air, first }) };
for (const [f, text] of Object.entries(files)) {
  let now = ""; try { now = readFileSync(at(f), "utf8"); } catch {}
  if (!check) { writeFileSync(at(f), text); console.log(`Wrote ${f}, ${text.length} characters.`); }
  else if (now !== text) { console.error(`${f} is out of date. Run: node scripts/page-data.mjs`); process.exit(1); }
}
if (check) console.log("The page's parts and its routed board match the engine.");

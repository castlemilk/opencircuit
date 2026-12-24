#!/usr/bin/env node
/**
 * OpenCircuit Web Studio & Static Server E2E Hardening Check
 * - Syntax-checks all browser JS modules (app.js, dso.js, icons.js, shadcn.js, tooltips.js, serve.mjs)
 * - Checks that no page or app sets a colour, a font or the mark for itself (scripts/design-tokens.mjs --check)
 * - Checks the spec bench: its schemas are the published ones, its starter files fit them, mistakes are caught on the right line, and edits leave the rest of a file alone
 * - Verifies zero missing DOM IDs referenced by web/app.js against web/index.html
 * - Verifies all local assets linked from web/*.html exist on disk
 * - Exercises web/serve.mjs `handleRequest` in-process (zero network/port flakiness):
 *     * All multi-page routes return 200 with COOP/COEP headers for WASM/WebGPU
 *     * Path traversal probes (/../VERSION, /%2e%2e/VERSION, malformed URI, null bytes) return 400/404
 *     * Byte Range requests (206 Partial Content & 416 Range Not Satisfiable) behave per RFC 7233
 */
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { Writable } from "node:stream";
import { fileURLToPath } from "node:url";
import { handleRequest } from "../web/serve.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const WEB_DIR = path.join(ROOT, "web");

// 1. JS syntax check across all browser modules
const jsFiles = ["app.js", "dso.js", "icons.js", "shadcn.js", "tooltips.js", "serve.mjs"];
for (const f of jsFiles) {
  execFileSync(process.execPath, ["--check", path.join(WEB_DIR, f)], { stdio: "pipe" });
}

// The look comes from web/design/tokens.json and nowhere else (web/design/README.md)
execFileSync(process.execPath, [path.join(ROOT, "scripts/design-tokens.mjs"), "--check"], { stdio: ["ignore", "pipe", "inherit"] });

// The spec bench on the landing and spec pages (web/site/lab)
execFileSync(process.execPath, [path.join(ROOT, "scripts/spec-data.mjs"), "--check"], { stdio: ["ignore", "pipe", "inherit"] });
// The parts wall and the routed board come from the engine, so they can only be compared where it has been built (task web:bench)
if (fs.existsSync(path.join(WEB_DIR, "src/spec-wasm/opencircuit_spec_wasm_bg.wasm"))) execFileSync(process.execPath, [path.join(ROOT, "scripts/page-data.mjs"), "--check"], { stdio: ["ignore", "pipe", "inherit"] });
for (const f of fs.readdirSync(path.join(WEB_DIR, "site")).filter((n) => n.endsWith(".js"))) execFileSync(process.execPath, ["--check", path.join(WEB_DIR, "site", f)], { stdio: "pipe" });
for (const f of fs.readdirSync(path.join(WEB_DIR, "site/lab")).filter((n) => n.endsWith(".js"))) execFileSync(process.execPath, ["--check", path.join(WEB_DIR, "site/lab", f)], { stdio: "pipe" });
{
  const { SPECS } = await import("../web/site/data/specs.js"), { check } = await import("../web/site/lab/schema.js"), { read, set, drop } = await import("../web/site/lab/file.js"), { STARTERS } = await import("../web/site/lab/starters.js");
  const faults = (text, strays = []) => { const f = read(text); assert.equal(f.fault, null); return check(SPECS.opencircuit.schema, f.value, { strays }).map((x) => [x.rule, f.line(x.path)]); };
  const files = STARTERS.map(([id, , text]) => [id, text]);
  for (const [id, text] of files) { const strays = []; assert.deepEqual(faults(text, strays), [], `The ${id} file doesn't fit the published schema`); assert.deepEqual(strays, [], `The ${id} file has keys the schema doesn't name`); }
  const lamp = files[0][1], line = (word) => lamp.split("\n").findIndex((l) => l.includes(word)) + 1;
  assert.deepEqual(faults(lamp.replace("type: led", "type: lamp")), [["enum", line("D1:")]]);
  assert.deepEqual(faults(lamp.replace("R1.1", "R1")), [["pattern", line("VCC:")]]);
  assert.deepEqual(faults(lamp.replace("name: Lamp\n", "")).map((x) => x[0]), ["required"]);
  const strays = []; faults(lamp.replace("width_mm", "widht_mm"), strays); assert.deepEqual(strays.map((x) => x.meant), ["width_mm"]);
  assert.equal(set(lamp, ["components", "D1", "position"], [1, 2]), lamp.replace("position: [13, 0]", "position: [1, 2]"), "Moving a part changed more than its position");
  assert.equal(drop(set(lamp, ["components", "C1"], { type: "capacitor", value: "10u" }), ["components", "C1"]), lamp, "Adding a part and taking it off again changed the file");
}

// 2. DOM ID integrity check (web/app.js vs web/index.html)
const appJs = fs.readFileSync(path.join(WEB_DIR, "app.js"), "utf8");
const indexHtml = fs.readFileSync(path.join(WEB_DIR, "index.html"), "utf8");
const htmlIds = new Set([...indexHtml.matchAll(/id="([^"]+)"/g)].map((m) => m[1]));
const missingIds = [...new Set([...appJs.matchAll(/getElementById\("([^"]+)"\)/g)].map((m) => m[1]).filter((id) => !htmlIds.has(id)))];
assert.deepEqual(missingIds, [], `Missing DOM IDs referenced in web/app.js: ${missingIds.join(", ")}`);

// 2b. Studio interactive controls, WASM export contract & 100/100 catalog verification
const requiredStudioIds = [
  "copper-zone-controls", "zone-net-input", "zone-layer-select", "zone-clearance-input", "zone-spokes-select",
  "sch-wire-hud", "sch-wire-net-input", "sch-wire-layer-sel",
  "net-layer-sel", "btn-net-lock", "btn-net-ripup",
  "drop-file-overlay", "shortcut-list", "btn-shortcuts-reset",
  "eco-svg-before", "eco-svg-after", "collab-name-input", "collab-peers-row",
  "agent-review-bar",
];
const missingStudioIds = requiredStudioIds.filter((id) => !htmlIds.has(id));
assert.deepEqual(missingStudioIds, [], `Missing required Studio interactive DOM IDs: ${missingStudioIds.join(", ")}`);

const wasmGluePath = path.join(WEB_DIR, "src/wasm/opencircuit_wasm.js");
if (fs.existsSync(wasmGluePath)) {
  const wasmGlue = fs.readFileSync(wasmGluePath, "utf8");
  for (const sym of ["set_copper_zone_json", "remove_copper_zone_json", "connect_pins_routed_json", "edit_trace_json"]) {
    assert.ok(wasmGlue.includes(sym), `Missing rebuilt WASM export: ${sym}`);
  }
}
const partsData = JSON.parse(fs.readFileSync(path.join(WEB_DIR, "site/data/parts.json"), "utf8"));
assert.equal(partsData.known, partsData.all, `Expected 100% measured catalog parts, got ${partsData.known}/${partsData.all}`);
assert.ok(partsData.all >= 100, `Expected >= 100 catalog parts, got ${partsData.all}`);

// 3. Static HTML local asset link check
const routePrefixes = ["/api/", "/studio", "/landing", "/docs", "/faq", "/mcp", "/spec", "/components", "/download", "/library", "/product", "/blog", "/rss.xml", "/manifest.webmanifest"];
for (const htmlFile of fs.readdirSync(WEB_DIR).filter((f) => f.endsWith(".html"))) {
  const html = fs.readFileSync(path.join(WEB_DIR, htmlFile), "utf8");
  for (const m of html.matchAll(/(?:src|href)="(\.?\/[^"#?]+)"/g)) {
    const p = m[1];
    if (p === "/" || routePrefixes.some((pfx) => p.startsWith(pfx))) continue;
    const diskPath = path.join(WEB_DIR, p.replace(/^\.?\//, ""));
    assert.ok(fs.existsSync(diskPath), `Broken local asset in web/${htmlFile}: ${p}`);
  }
}

// 4. Exercise web/serve.mjs handleRequest in-process
function invokeServe(urlPath, headers = {}) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let status = 200;
    const outHeaders = {};
    const res = new Writable({
      write(chunk, _enc, cb) {
        chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
        cb();
      },
    });
    res.headersSent = false;
    res.writeHead = (code, hdrs = {}) => {
      status = code;
      res.headersSent = true;
      for (const [k, v] of Object.entries(hdrs)) {
        outHeaders[k.toLowerCase()] = v;
      }
      return res;
    };
    res.on("finish", () => resolve({ status, headers: outHeaders, body: Buffer.concat(chunks) }));
    res.on("error", reject);
    handleRequest({ url: urlPath, headers }, res);
  });
}

const ready = await invokeServe("/_opencircuit_web_ready");
assert.equal(ready.status, 200);
assert.equal(JSON.parse(ready.body.toString()).ok, true);

for (const route of ["/", "/studio", "/landing", "/docs", "/faq", "/mcp", "/spec", "/components", "/studio-features", "/blog", "/blog/why-circuit-boards-should-be-written-down"]) {
  const r = await invokeServe(route);
  assert.equal(r.status, 200, `Expected 200 for ${route}, got ${r.status}`);
  assert.equal(r.headers["cross-origin-opener-policy"], "same-origin", `Missing COOP on ${route}`);
  assert.equal(r.headers["cross-origin-embedder-policy"], "require-corp", `Missing COEP on ${route}`);
}

for (const badPath of ["/../VERSION", "/%2e%2e/VERSION", "/%2e%2e/Cargo.toml", "/%c0%af", "/index.html%00.png"]) {
  const r = await invokeServe(badPath);
  assert.ok(r.status === 400 || r.status === 404, `Expected 400/404 for attack path ${badPath}, got ${r.status}`);
}

const partial = await invokeServe("/index.html", { range: "bytes=0-63" });
assert.equal(partial.status, 206);
assert.equal(partial.body.length, 64);

const oob = await invokeServe("/index.html", { range: "bytes=99999999-" });
assert.equal(oob.status, 416);

console.log(`Web E2E hardening check PASSED (${jsFiles.length} JS modules, 8 routes, traversal & RFC-7233 range guards verified)`);

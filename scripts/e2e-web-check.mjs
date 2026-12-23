#!/usr/bin/env node
/**
 * OpenCircuit Web Studio & Static Server E2E Hardening Check
 * - Syntax-checks all browser JS modules (app.js, dso.js, icons.js, shadcn.js, tooltips.js, serve.mjs)
 * - Checks that no page or app sets a colour, a font or the mark for itself (scripts/design-tokens.mjs --check)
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

// 2. DOM ID integrity check (web/app.js vs web/index.html)
const appJs = fs.readFileSync(path.join(WEB_DIR, "app.js"), "utf8");
const indexHtml = fs.readFileSync(path.join(WEB_DIR, "index.html"), "utf8");
const htmlIds = new Set([...indexHtml.matchAll(/id="([^"]+)"/g)].map((m) => m[1]));
const missingIds = [...new Set([...appJs.matchAll(/getElementById\("([^"]+)"\)/g)].map((m) => m[1]).filter((id) => !htmlIds.has(id)))];
assert.deepEqual(missingIds, [], `Missing DOM IDs referenced in web/app.js: ${missingIds.join(", ")}`);

// 3. Static HTML local asset link check
const routePrefixes = ["/api/", "/studio", "/landing", "/docs", "/mcp", "/spec", "/components", "/download", "/library", "/product"];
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

for (const route of ["/", "/studio", "/landing", "/docs", "/mcp", "/spec", "/components", "/studio-features"]) {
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

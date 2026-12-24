#!/usr/bin/env node
/**
 * Puts the public site together in dist/site, as plain files that any static host can serve.
 *
 *   node scripts/build-site.mjs            build and check it
 *   node scripts/build-site.mjs --serve    build it, then serve it at http://127.0.0.1:5180 the way Cloudflare does
 *
 * Build both browser engines first: task web:build. Setup, deploying and going back are in docs/deploy.md.
 *
 * The landing page is the front door, and the studio moves to /studio. Everything a page loads goes under one folder named after
 * its contents, so browsers can keep it for good and a new version is never mixed with an old one.
 */
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { buildBlog } from "./build-blog.mjs";
import { verifySiteSeo } from "./seo-check.mjs";

const SITE_ORIGIN = "https://opencircuit.beneb.systems";
const blogPosts = buildBlog();

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."), WEB = path.join(ROOT, "web"), OUT = path.join(ROOT, "dist/site");
const PAGES = { "landing.html": "index", "index.html": "studio", "studio.html": "studio-features", "components.html": "components", "spec.html": "spec", "docs.html": "docs", "mcp.html": "mcp", "blog.html": "blog", "faq.html": "faq" };
const LOADED = ["app.js", "dso.js", "icons.js", "shadcn.js", "tooltips.js", "styles.css", "assets", "design", "site", "src"];
const LEFT_OUT = [/^design\/(README\.md|screens\.html|live\.js|elements\.(js|css)|ahead\.js)$/, /\.d\.ts$/, /\.DS_Store$/, /\.map$/]; // the design system's own sheets and notes
const REDIRECTS = { "/landing": "/", "/library": "/components", "/download": "/studio-features", "/product": "/studio-features" };
const TYPES = { html: "text/html; charset=utf-8", css: "text/css; charset=utf-8", js: "text/javascript; charset=utf-8", json: "application/json; charset=utf-8", webmanifest: "application/manifest+json; charset=utf-8", wasm: "application/wasm", svg: "image/svg+xml", png: "image/png", webp: "image/webp", woff2: "font/woff2", txt: "text/plain; charset=utf-8", xml: "application/xml; charset=utf-8" };

const walk = (dir, at = "") => fs.readdirSync(path.join(dir, at), { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(dir, path.posix.join(at, e.name)) : [path.posix.join(at, e.name)]));
const loaded = LOADED.flatMap((n) => (fs.statSync(path.join(WEB, n), { throwIfNoEntry: false })?.isDirectory() ? walk(WEB, n) : [n])).filter((f) => !LEFT_OUT.some((r) => r.test(f))).sort();
for (const f of ["src/wasm/opencircuit_wasm_bg.wasm", "src/spec-wasm/opencircuit_spec_wasm_bg.wasm"]) if (!loaded.includes(f)) throw new Error(`web/${f} is missing. Build the browser engines first: task web:build`);

/* The studio looks for an engine on this computer when it opens. On a public address that only makes the browser ask a stranger for
   access to their network, so those calls stop here unless the address ends in ?local. */
const APART = `const local = /^https?:\\/\\/(127\\.0\\.0\\.1|localhost)[:/]/, real = window.fetch;
if (!new URLSearchParams(location.search).has("local")) {
  const no = () => new TypeError("This copy of the studio keeps to your browser. Add ?local to its address to use the engine on your computer.");
  window.fetch = (to, how) => (local.test(String(to?.url || to)) ? Promise.reject(no()) : real(to, how));
  const Live = window.EventSource;
  window.EventSource = class { constructor(to, how) { if (!local.test(String(to))) return new Live(to, how); this.readyState = 2; setTimeout(() => this.onerror?.(new Event("error"))); } close() {} addEventListener() {} removeEventListener() {} };
}
`;

const hash = createHash("sha256").update(APART);
for (const f of loaded) hash.update(f).update(fs.readFileSync(path.join(WEB, f)));
const base = `/_/${hash.digest("hex").slice(0, 12)}/`;

const page = (name) => (PAGES[name] === "index" ? "/" : `/${PAGES[name]}`);
const point = (text, inBlogDir = false) => text
  .replace(/(["'`(])(?:\.\.\/|\.\/)blog\/([a-z0-9-]+)\.html(?=["'`#?)])/g, "$1/blog/$2")
  .replace(/(["'`(])\.\/([a-z0-9-]+)\.html(?=["'`#?)])/g, (all, q, f) => {
    if (inBlogDir) return `${q}/blog/${f}`;
    return PAGES[`${f}.html`] ? q + page(`${f}.html`) : all;
  })
  .replace(/(["'`(])\.\.\/([a-z]+\.html)(?=["'`#?)])/g, (all, q, f) => (PAGES[f] ? q + page(f) : all))
  .replace(/(["'`(\s])(?:\.\.\/|\.\/)(site|design|assets|src)\//g, `$1${base}$2/`)
  .replace(/((?:src|href)=")(?:\.\.\/|\.\/)([a-z]+\.(?:js|css))"/g, `$1${base}$2"`);

fs.rmSync(OUT, { recursive: true, force: true });
const put = (to, bytes) => { fs.mkdirSync(path.dirname(path.join(OUT, to)), { recursive: true }); fs.writeFileSync(path.join(OUT, to), bytes); };
for (const f of loaded) {
  const bytes = fs.readFileSync(path.join(WEB, f));
  put(base.slice(1) + f, f.endsWith(".js") && !f.startsWith("src/") && !f.includes("/vendor/") ? point(bytes.toString()) : bytes);
}
put(`${base.slice(1)}apart.js`, APART);
for (const [from, to] of Object.entries(PAGES)) {
  let html = point(fs.readFileSync(path.join(WEB, from), "utf8"));
  if (to === "studio") html = html.replace("</title>", `</title>\n  <script src="${base}apart.js"></script>`);
  put(`${to}.html`, html);
}
for (const p of blogPosts) {
  const html = point(fs.readFileSync(path.join(WEB, "blog", `${p.slug}.html`), "utf8"), true);
  put(`blog/${p.slug}.html`, html);
}
const blogMediaDir = path.join(WEB, "site/blog-media");
if (fs.existsSync(blogMediaDir)) {
  for (const img of fs.readdirSync(blogMediaDir).filter((f) => f.endsWith(".webp"))) {
    put(`og/${img}`, fs.readFileSync(path.join(blogMediaDir, img)));
  }
}
put("404.html", point(`<!DOCTYPE html>
<html lang="en"><head><meta charset="UTF-8" /><meta name="viewport" content="width=device-width, initial-scale=1.0" /><meta name="robots" content="noindex" /><title>Page not found | OpenCircuit</title><link rel="icon" href="./assets/brand/opencircuit-mark.svg" type="image/svg+xml" /><link rel="stylesheet" href="./site/site.css" /></head>
<body><main class="wrap" style="min-height:100svh;display:grid;align-content:center;gap:24px"><h1 class="big">No page here.</h1><p class="lead">The address may have changed. Everything starts from the front page.</p><p><a class="btn" href="./landing.html">Go to the front page</a></p></main></body></html>
`));
const xmlEsc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const today = new Date().toISOString().slice(0, 10);
const version = fs.readFileSync(path.join(ROOT, "VERSION"), "utf8").trim();
const sitemapUrls = [
  ["/", "1.0", today, "cover-why-written-down.webp", "OpenCircuit six-channel sense and drive PCB"],
  ["/studio", "0.9", today, "cover-why-written-down.webp", "OpenCircuit Browser Studio"],
  ["/studio-features", "0.9", today, "cover-why-written-down.webp", "OpenCircuit Desktop Studio downloads"],
  ["/spec", "0.9", today, "cover-spec.webp", "OpenCircuit three versioned hardware schemas"],
  ["/components", "0.8", today, "cover-fabrication-pads.webp", "OpenCircuit 100-part hardware vault"],
  ["/mcp", "0.9", today, "cover-mcp-agents.webp", "OpenCircuit 26-tool MCP server"],
  ["/docs", "0.9", today, "cover-portability.webp", "OpenCircuit engineering documentation"],
  ["/faq", "0.9", today, "cover-why-written-down.webp", "OpenCircuit frequently asked questions"],
  ["/blog", "0.9", today, "cover-why-written-down.webp", "OpenCircuit Engineering Blog"],
  ...blogPosts.map((p) => [`/blog/${p.slug}`, "0.8", p.date, p.cover, p.title]),
];
put(
  "sitemap.xml",
  `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">\n${sitemapUrls
    .map(
      ([u, prio, mod, img, title]) =>
        `  <url><loc>${SITE_ORIGIN}${u}</loc><lastmod>${mod || today}</lastmod><priority>${prio}</priority>${
          img ? `<image:image><image:loc>${SITE_ORIGIN}/og/${xmlEsc(img)}</image:loc><image:title>${xmlEsc(title)}</image:title></image:image>` : ""
        }</url>`
    )
    .join("\n")}\n</urlset>\n`
);
put(
  "rss.xml",
  `<?xml version="1.0" encoding="UTF-8"?>\n<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom">\n  <channel>\n    <title>OpenCircuit Engineering Blog</title>\n    <link>${SITE_ORIGIN}/blog</link>\n    <description>Engineering notes on circuits as code, Rust MNA simulation, real PCB fabrication geometry, open specs, design tokens, and MCP hardware agents.</description>\n    <language>en</language>\n    <atom:link href="${SITE_ORIGIN}/rss.xml" rel="self" type="application/rss+xml" />\n${blogPosts
    .map(
      (p) =>
        `    <item>\n      <title>${xmlEsc(p.title)}</title>\n      <link>${SITE_ORIGIN}/blog/${p.slug}</link>\n      <guid isPermaLink="true">${SITE_ORIGIN}/blog/${p.slug}</guid>\n      <pubDate>${new Date(`${p.date}T00:00:00Z`).toUTCString()}</pubDate>\n      <category>${xmlEsc(p.category)}</category>\n      <description>${xmlEsc(p.summary)}</description>\n    </item>`
    )
    .join("\n")}\n  </channel>\n</rss>\n`
);
const tokens = JSON.parse(fs.readFileSync(path.join(WEB, "design/tokens.json"), "utf8"));
put(
  "manifest.webmanifest",
  JSON.stringify(
    {
      name: "OpenCircuit Studio",
      short_name: "OpenCircuit",
      description: "Define, edit, simulate, and export circuit boards from one plain text file.",
      start_url: "/studio",
      display: "standalone",
      background_color: tokens.surface.void.value,
      theme_color: tokens.surface.void.value,
      icons: [{ src: `${base}assets/brand/opencircuit-mark.svg`, sizes: "any", type: "image/svg+xml" }],
    },
    null,
    2
  ) + "\n"
);
put(
  "llms.txt",
  `# OpenCircuit (v${version})

> Open-source, text-first PCB CAD, nonlinear MNA circuit simulator, 3D WebGPU/native studio, 13-format CAM/CAD exporter, and 26-tool MCP server built in Rust.

## Primary Pages
- [Home](${SITE_ORIGIN}/): Interactive board walkthrough, live MNA scope, 5 shader views, and 4 substrates.
- [Browser Studio](${SITE_ORIGIN}/studio): Zero-install 3D WebGPU and 2D schematic CAD running locally via WebAssembly.
- [Desktop Studio & Downloads](${SITE_ORIGIN}/studio-features): Native Rust/wgpu binaries for macOS (Apple Silicon & Intel .dmg), Linux (x64 & arm64), and Windows (x64).
- [Specification](${SITE_ORIGIN}/spec): Live WASM schema checker for opencircuit: v1, opencircuit.design/v2 (RFC-8785 dual-hash IR), and ocspec: v2.
- [Parts Library](${SITE_ORIGIN}/components): 100 electronic components (100/100 measured KiCad 7 land patterns & datasheet pin tables).
- [Agent Tools (MCP)](${SITE_ORIGIN}/mcp): 26 native Rust EDA tools over Model Context Protocol 2025-03-26 for Claude Code & Cursor.
- [Documentation](${SITE_ORIGIN}/docs): Engine internals, CLI, REST/gRPC API, TypeScript/Python/Go SDKs, DRC/CAM, and profiling.
- [FAQ](${SITE_ORIGIN}/faq): Engineering answers on real PCB fabrication, Excellon G85 slots, nonlinear MNA accuracy, KiCad/Altium interop, and 26-tool MCP agents.
- [Engineering Blog](${SITE_ORIGIN}/blog): Architecture, specification, portability, design principles, and fabrication deep dives.

## Engineering Blog Articles
${blogPosts.map((p) => `- [${p.title}](${SITE_ORIGIN}/blog/${p.slug}): ${p.summary}`).join("\n")}

## Machine-Readable Feeds & Source
- Full context: ${SITE_ORIGIN}/llms-full.txt
- XML Sitemap: ${SITE_ORIGIN}/sitemap.xml
- RSS Feed: ${SITE_ORIGIN}/rss.xml
- GitHub Repository: https://github.com/castlemilk/opencircuit
- Latest Release: https://github.com/castlemilk/opencircuit/releases/tag/v${version}
`
);
put(
  "llms-full.txt",
  `# OpenCircuit v${version} — Complete Platform & Engineering Summary

Canonical URL: ${SITE_ORIGIN}/
Source Code: https://github.com/castlemilk/opencircuit
License: MIT OR Apache-2.0

## What OpenCircuit Does
OpenCircuit compiles one readable YAML circuit file (opencircuit: v1) into:
1. Interactive 3D hardware (wgpu Metal/Vulkan/DX12/WebGPU) & 2D schematic CAD.
2. Real-time nonlinear Newton-Raphson MNA simulation (6.8 us/step for 12 parts, 66 us/step for 102 parts), AC Bode, PVT corners, 12-bin Monte Carlo Cpk histograms, 2D thermal/PDN FEM, S-parameter VNA, TDR/Eye SI, and spatial EMI/ESD fault injection.
3. Clearance-aware maze autorouting, geometrically clipped copper pours with thermal spokes, real KiCad 7 land patterns (100/100 measured catalog parts), split PTH/NPTH Excellon drills including G85 routed slots, and net-by-net copper/drill readback audits (audit_copper).
4. 13 open export formats from one unified pad/hole model: RS-274X Gerber + Excellon CAM ZIP, IPC-2581 Rev B, bidirectional KiCad 8/9 (.kicad_sch & .kicad_pcb), SPICE .cir & .SUBCKT, STEP AP214, 3-page zero-dependency ISO-32000 PDF Print Pack, standalone offline Interactive HTML BOM, ISO-7200 Schematic/Assembly SVGs, BOM CSV, CPL, RFC-8785 Canonical v2 JSON, and 47-file multi-board System Release ZIP.
5. Structural Hardware ECO Diff with dual RFC-8785 SHA-256 hashes (source_sha256 vs cosmetic-rename-invariant sim_semantic_sha256).
6. 26 native Rust MCP tools (opencircuit-engine mcp) benchmarked across 20 end-to-end hardware synthesis briefs (20/20 pass, 97.8 ms/brief average).

## Install v${version}
- macOS / Linux: curl -fsSL https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.sh | sh
- Windows PowerShell: irm https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.ps1 | iex
- Claude Code MCP: claude mcp add opencircuit -- opencircuit-engine mcp

## Three Versioned JSON Schema 2020-12 Specifications
- opencircuit: v1 (v1-rc1): Declarative board authoring DSL (4L stackups, modules, assertions, variants, constraints, domains, bridges, outline/cutouts/zones, testpoints, harnesses).
- opencircuit.design/v2 (v2-alpha1): Nanometer-quantized RFC-8785 Canonical Design IR with dual SHA-256 receipts.
- ocspec: v2 (v2-alpha1): Component datasheet schema with multi-unit symbol_units[], pin_to_pad maps, and thermal padstacks[].

## Engineering Blog
${blogPosts.map((p) => `### ${p.title}\nURL: ${SITE_ORIGIN}/blog/${p.slug}\nCategory: ${p.category} | Published: ${p.date}\n${p.summary}`).join("\n\n")}
`
);
put("robots.txt", `User-agent: *\nAllow: /\nDisallow: /_/\nSitemap: ${SITE_ORIGIN}/sitemap.xml\n`);
put("_redirects", Object.entries(REDIRECTS).map(([a, b]) => `${a} ${b} 301\n`).join(""));
put("_headers", `/*
  Cross-Origin-Opener-Policy: same-origin
  Cross-Origin-Embedder-Policy: require-corp
  Cross-Origin-Resource-Policy: same-origin
  X-Content-Type-Options: nosniff
  Referrer-Policy: strict-origin-when-cross-origin
  X-Frame-Options: SAMEORIGIN

/_/*
  Cache-Control: public, max-age=31536000, immutable

/og/*
  Cache-Control: public, max-age=86400

/sitemap.xml
  Cache-Control: public, max-age=3600

/rss.xml
  Cache-Control: public, max-age=3600

/llms.txt
  Cache-Control: public, max-age=3600

/llms-full.txt
  Cache-Control: public, max-age=3600
`);

/* Every address in the pages and scripts has to be there, and nothing in the pages may still point next door. */
const files = new Set(walk(OUT)), wrong = [];
const there = (url) => { const p = url.split(/[?#]/)[0]; return p === "/" || p in REDIRECTS || files.has(p.slice(1)) || files.has(`${p.slice(1)}.html`); };
for (const f of files) {
  if (!/\.(html|js|css)$/.test(f) || f.includes("/vendor/") || f.includes("/src/")) continue;
  const text = fs.readFileSync(path.join(OUT, f), "utf8");
  for (const [, u] of text.matchAll(/(?:src|href|srcset)="(\/[^"$]*)"/g)) if (!there(u)) wrong.push(`${f}: ${u}`);
  for (const [, u] of text.matchAll(/(?:from|import)\s*\(?\s*"(\.{1,2}\/[^"$]+)"/g)) if (!files.has(path.posix.join(path.posix.dirname(f), u))) wrong.push(`${f}: ${u}`);
  if (f.endsWith(".css")) for (const [, u] of text.matchAll(/url\("?(?!data:|#|https?:)([^")]+)"?\)/g)) if (!files.has(path.posix.join(path.posix.dirname(f), u.split(/[?#]/)[0]))) wrong.push(`${f}: ${u}`);
  if (f.endsWith(".html") && /(?:src|href|srcset)="\.\.?\//.test(text)) wrong.push(`${f}: still has a relative address`);
}
if (wrong.length) { console.error(`These addresses lead nowhere:\n  ${wrong.join("\n  ")}`); process.exit(1); }
const bytes = [...files].reduce((n, f) => n + fs.statSync(path.join(OUT, f)).size, 0), big = [...files].filter((f) => fs.statSync(path.join(OUT, f)).size > 25 * 1024 * 1024);
if (big.length) { console.error(`Cloudflare takes files up to 25 MB: ${big.join(", ")}`); process.exit(1); }
console.log(`dist/site: ${files.size} files, ${(bytes / 1048576).toFixed(1)} MB, everything the pages load is under ${base}`);
verifySiteSeo();

if (process.argv.includes("--serve")) {
  const { createServer } = await import("node:http"), { gzipSync } = await import("node:zlib");
  createServer((q, a) => {
    const at = decodeURI(q.url.split("?")[0]), head = { "Cross-Origin-Opener-Policy": "same-origin", "Cross-Origin-Embedder-Policy": "require-corp", "Cross-Origin-Resource-Policy": "same-origin" };
    if (REDIRECTS[at]) return a.writeHead(302, { Location: REDIRECTS[at] }).end();
    const f = at === "/" ? "index.html" : [at.slice(1), `${at.slice(1)}.html`].find((x) => files.has(x)) || "404.html", ext = f.split(".").pop(), body = fs.readFileSync(path.join(OUT, f)), pack = /html|css|js|json|wasm|svg/.test(ext);
    a.writeHead(f === "404.html" ? 404 : 200, { ...head, "Content-Type": TYPES[ext] || "application/octet-stream", ...(pack ? { "Content-Encoding": "gzip" } : {}), "Cache-Control": at.startsWith("/_/") ? "public, max-age=31536000, immutable" : "no-cache" }).end(pack ? gzipSync(body) : body);
  }).listen(5180, "127.0.0.1", () => console.log("Serving it at http://127.0.0.1:5180"));
}

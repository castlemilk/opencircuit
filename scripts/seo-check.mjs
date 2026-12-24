#!/usr/bin/env node
/**
 * Automated SEO & AI-Search (GEO/AEO) audit for dist/site/.
 * Fails if any public HTML page is missing canonical, title, meta description,
 * OpenGraph, Twitter Card, valid JSON-LD, or referenced /og/* image, or if
 * sitemap.xml, rss.xml, robots.txt, llms.txt, llms-full.txt, or manifest.webmanifest are missing.
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const OUT = path.join(ROOT, "dist/site");
const SITE_ORIGIN = "https://opencircuit.beneb.systems";

const walk = (dir, at = "") =>
  fs.readdirSync(path.join(dir, at), { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? walk(dir, path.posix.join(at, e.name)) : [path.posix.join(at, e.name)]
  );

export function verifySiteSeo() {
  const files = new Set(walk(OUT));
  const errors = [];

  for (const req of ["robots.txt", "sitemap.xml", "rss.xml", "llms.txt", "llms-full.txt", "manifest.webmanifest", "_redirects", "_headers"]) {
    if (!files.has(req)) errors.push(`Missing required SEO/platform file: dist/site/${req}`);
  }

  // Validate manifest.webmanifest JSON
  if (files.has("manifest.webmanifest")) {
    try {
      const m = JSON.parse(fs.readFileSync(path.join(OUT, "manifest.webmanifest"), "utf8"));
      if (!m.name || !m.start_url) errors.push("manifest.webmanifest missing name or start_url");
    } catch (e) {
      errors.push(`Invalid manifest.webmanifest JSON: ${e.message}`);
    }
  }

  // Validate robots.txt advertises sitemap
  if (files.has("robots.txt")) {
    const robots = fs.readFileSync(path.join(OUT, "robots.txt"), "utf8");
    if (!robots.includes(`Sitemap: ${SITE_ORIGIN}/sitemap.xml`)) errors.push("robots.txt missing Sitemap directive");
  }

  // Validate 301 permanent redirects
  if (files.has("_redirects")) {
    const redir = fs.readFileSync(path.join(OUT, "_redirects"), "utf8");
    if (/\s302\b/.test(redir)) errors.push("_redirects uses temporary 302 instead of permanent 301");
  }

  const htmlPages = [...files].filter((f) => f.endsWith(".html") && f !== "404.html" && !f.startsWith("_/"));
  const sitemapText = files.has("sitemap.xml") ? fs.readFileSync(path.join(OUT, "sitemap.xml"), "utf8") : "";

  for (const f of htmlPages) {
    const html = fs.readFileSync(path.join(OUT, f), "utf8");
    const route = f === "index.html" ? "/" : `/${f.replace(/\.html$/, "")}`;
    const expectedCanonical = `${SITE_ORIGIN}${route}`;

    const title = html.match(/<title>([^<]+)<\/title>/i)?.[1]?.trim();
    if (!title) errors.push(`${f}: missing <title>`);
    else if (title.length > 82) errors.push(`${f}: <title> too long (${title.length} chars)`);

    const desc = html.match(/<meta\s+name="description"\s+content="([^"]+)"/i)?.[1]?.trim();
    if (!desc) errors.push(`${f}: missing <meta name="description">`);
    else if (desc.length < 50 || desc.length > 220) errors.push(`${f}: description length out of range (${desc.length} chars)`);

    const canonical = html.match(/<link\s+rel="canonical"\s+href="([^"]+)"/i)?.[1];
    if (canonical !== expectedCanonical) errors.push(`${f}: canonical mismatch (got ${canonical || "none"}, expected ${expectedCanonical})`);

    if (!sitemapText.includes(`<loc>${expectedCanonical}</loc>`)) {
      errors.push(`${f}: route ${expectedCanonical} missing from sitemap.xml`);
    }

    for (const prop of ["og:title", "og:description", "og:url", "og:image"]) {
      const m = html.match(new RegExp(`<meta\\s+property="${prop}"\\s+content="([^"]+)"`, "i"));
      if (!m) errors.push(`${f}: missing ${prop}`);
      if (prop === "og:image" && m) {
        const imgUrl = m[1];
        if (!imgUrl.startsWith(`${SITE_ORIGIN}/`)) errors.push(`${f}: og:image should be absolute on ${SITE_ORIGIN}`);
        else {
          const relImg = imgUrl.slice(SITE_ORIGIN.length + 1);
          if (!files.has(relImg)) errors.push(`${f}: og:image target missing in dist/site/${relImg}`);
        }
      }
    }

    for (const name of ["twitter:card", "twitter:title", "twitter:image"]) {
      if (!new RegExp(`<meta\\s+name="${name}"\\s+content="[^"]+"`, "i").test(html)) {
        errors.push(`${f}: missing ${name}`);
      }
    }

    // Validate every JSON-LD script block parses cleanly
    const ldBlocks = [...html.matchAll(/<script\s+type="application\/ld\+json">([\s\S]*?)<\/script>/gi)];
    if (!ldBlocks.length) errors.push(`${f}: missing JSON-LD structured data`);
    for (const [, rawJson] of ldBlocks) {
      try {
        JSON.parse(rawJson);
      } catch (e) {
        errors.push(`${f}: invalid JSON-LD (${e.message})`);
      }
    }

    // Single H1 check on content pages (Studio app canvas has no article H1)
    if (f !== "studio.html") {
      const h1Count = (html.match(/<h1[\s>]/gi) || []).length;
      if (h1Count !== 1) errors.push(`${f}: expected exactly 1 <h1>, found ${h1Count}`);
    }
  }

  if (errors.length) {
    console.error(`SEO audit failed with ${errors.length} issue(s):\n  - ${errors.join("\n  - ")}`);
    process.exit(1);
  }
  console.log(`SEO audit PASSED (${htmlPages.length} pages, canonicals, OG/Twitter, /og/* images, JSON-LD, sitemap.xml, rss.xml, llms.txt & manifest verified).`);
}

if (import.meta.url === `file://${process.argv[1]}`) {
  verifySiteSeo();
}

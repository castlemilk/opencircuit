#!/usr/bin/env node
/**
 * Builds OpenCircuit's SEO-ready Engineering Blog & MDX guides from docs/blog/*.{mdx,md} into:
 *   - web/blog.html         (index page with thumbnails, category filters & JSON-LD Blog)
 *   - web/blog/<slug>.html  (article pages with hero covers, MDX custom components, scrubbable
 *                            SectionTrack scroll rail, mobile collapsible ToC, OpenGraph, Twitter,
 *                            canonical URLs, TechArticle & BreadcrumbList JSON-LD)
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { expandMdxComponents } from "./mdx-components.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SRC_DIR = path.join(ROOT, "docs/blog");
const WEB_DIR = path.join(ROOT, "web");
const OUT_DIR = path.join(WEB_DIR, "blog");
const SITE_ORIGIN = "https://opencircuit.beneb.systems";
const VERSION = fs.readFileSync(path.join(ROOT, "VERSION"), "utf8").trim();

const MARK_PATHS = `<path fill="currentColor" d="M58 24.5V21.2L42.8 6H21.2L6 21.2v21.6L21.2 58h21.6L58 42.8v-3.3h-8L39.5 50h-15L14 39.5v-15L24.5 14h15L50 24.5z"/><circle class="dot" fill="currentColor" cx="54" cy="32" r="5.6"/><path class="bar" fill="currentColor" d="M50 24h8v16h-8z"/>`;

const esc = (s) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

const slugify = (s) =>
  s
    .toLowerCase()
    .replace(/`[^`]*`/g, (m) => m.slice(1, -1))
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");

function parseFrontmatter(raw, filename) {
  const m = raw.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n([\s\S]*)$/);
  if (!m) throw new Error(`Missing YAML frontmatter in ${filename}`);
  const meta = {};
  for (const line of m[1].split(/\r?\n/)) {
    const kv = line.match(/^([a-zA-Z0-9_]+):\s*(.*)$/);
    if (!kv) continue;
    let val = kv[2].trim();
    if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) {
      val = val.slice(1, -1);
    }
    meta[kv[1]] = val;
  }
  return { meta, body: m[2].trim() };
}

function renderInline(text, prefix) {
  let out = esc(text);
  const codes = [];
  out = out.replace(/`([^`]+)`/g, (_, c) => {
    const idx = codes.length;
    codes.push(`<code>${c}</code>`);
    return `\u0000CODE${idx}\u0000`;
  });
  out = out.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, label, href) => {
    let target = href;
    if (target === "/") target = `${prefix}landing.html`;
    else if (target === "/studio") target = `${prefix}index.html`;
    else if (target === "/studio-features") target = `${prefix}studio.html`;
    else if (target === "/components") target = `${prefix}components.html`;
    else if (target === "/spec") target = `${prefix}spec.html`;
    else if (target === "/mcp") target = `${prefix}mcp.html`;
    else if (target === "/blog") target = `${prefix}blog.html`;
    else if (target.startsWith("/docs")) target = `${prefix}docs.html${target.slice(5)}`;
    else if (target.startsWith("/blog/")) target = `${prefix}blog/${target.slice(6)}.html`;
    const ext = /^https?:\/\//.test(target) ? ` target="_blank" rel="noopener noreferrer"` : "";
    return `<a href="${target}"${ext}>${label}</a>`;
  });
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/\*([^*]+)\*/g, "<em>$1</em>");
  out = out.replace(/\u0000CODE(\d+)\u0000/g, (_, i) => codes[Number(i)]);
  return out;
}

function renderMarkdown(md, prefix, allowMdx = true) {
  let source = md;
  let mdxBlocks = [];
  if (allowMdx) {
    const expanded = expandMdxComponents(source, {
      prefix,
      renderMarkdown: (inner, pfx) => renderMarkdown(inner, pfx, false),
      renderInline,
    });
    source = expanded.text;
    mdxBlocks = expanded.blocks;
  }

  const lines = source.split(/\r?\n/);
  const html = [];
  const headings = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }

    // Protected MDX custom component block
    const bm = line.trim().match(/^@@MDX_BLOCK_(\d+)@@$/);
    if (bm) {
      html.push(mdxBlocks[Number(bm[1])]);
      i++;
      continue;
    }

    // Fenced code block with automatic Copy button
    if (line.startsWith("```")) {
      const lang = line.slice(3).trim();
      const buf = [];
      i++;
      while (i < lines.length && !lines[i].startsWith("```")) {
        buf.push(lines[i]);
        i++;
      }
      i++;
      const cls = lang ? ` class="language-${esc(lang)}"` : "";
      html.push(
        `<div class="mdx-code-wrap"><button type="button" class="mdx-copy-btn">Copy</button><pre><code${cls}>${esc(buf.join("\n"))}</code></pre></div>`
      );
      continue;
    }

    // Headings (H2 and H3 tracked for sticky ToC + scrubbable SectionTrack)
    const hm = line.match(/^(#{2,3})\s+(.+)$/);
    if (hm) {
      const level = hm[1].length;
      const rawText = hm[2].trim();
      const plain = rawText.replace(/`([^`]+)`/g, "$1");
      const id = slugify(rawText);
      headings.push({ id, level, text: plain });
      html.push(`<h${level} id="${id}" data-plain="${esc(plain)}">${renderInline(rawText, prefix)}</h${level}>`);
      i++;
      continue;
    }

    // Blockquote
    if (line.startsWith("> ")) {
      const buf = [];
      while (i < lines.length && lines[i].startsWith("> ")) {
        buf.push(lines[i].slice(2));
        i++;
      }
      html.push(`<blockquote><p>${renderInline(buf.join(" "), prefix)}</p></blockquote>`);
      continue;
    }

    // GFM Table
    if (line.includes("|") && i + 1 < lines.length && /^\s*\|?[\s:-]+\|/.test(lines[i + 1])) {
      const parseRow = (r) =>
        r
          .trim()
          .replace(/^\||\|$/g, "")
          .split("|")
          .map((c) => c.trim());
      const head = parseRow(line);
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].includes("|") && lines[i].trim()) {
        rows.push(parseRow(lines[i]));
        i++;
      }
      html.push(
        `<table><thead><tr>${head.map((h) => `<th>${renderInline(h, prefix)}</th>`).join("")}</tr></thead><tbody>${rows
          .map((r) => `<tr>${r.map((c) => `<td>${renderInline(c, prefix)}</td>`).join("")}</tr>`)
          .join("")}</tbody></table>`
      );
      continue;
    }

    // Unordered list
    if (/^[-*]\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^[-*]\s+/, ""));
        i++;
      }
      html.push(`<ul>${items.map((it) => `<li>${renderInline(it, prefix)}</li>`).join("")}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\d+\.\s+/, ""));
        i++;
      }
      html.push(`<ol>${items.map((it) => `<li>${renderInline(it, prefix)}</li>`).join("")}</ol>`);
      continue;
    }

    // Paragraph
    const p = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^@@MDX_BLOCK_\d+@@$/.test(lines[i].trim()) &&
      !lines[i].startsWith("```") &&
      !/^#{2,3}\s+/.test(lines[i]) &&
      !lines[i].startsWith("> ") &&
      !/^[-*]\s+/.test(lines[i]) &&
      !/^\d+\.\s+/.test(lines[i])
    ) {
      p.push(lines[i].trim());
      i++;
    }
    html.push(`<p>${renderInline(p.join(" "), prefix)}</p>`);
  }

  return { html: html.join("\n        "), headings };
}

function renderHeader(prefix) {
  return `<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>
  <symbol id="mark" viewBox="3 4 60 56">${MARK_PATHS}</symbol>
</defs></svg>
<header class="menubar" id="top"><i class="mb-plate"></i><div class="mb-run" aria-hidden="true"><i></i><b></b></div>
  <div class="mb-in">
    <a class="brand" href="${prefix}landing.html" aria-label="OpenCircuit home"><svg class="mark" viewBox="3 4 60 56" aria-hidden="true">${MARK_PATHS}</svg><span>opencircuit</span></a>
    <nav aria-label="Main"><ul>
      <li><a href="${prefix}studio.html" data-panel="studio"><span class="mb-word">Studio</span><svg class="mb-i mb-turn" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6l4 4 4-4"/></svg></a></li><li><a href="${prefix}spec.html" data-panel="spec"><span class="mb-word">Spec</span><svg class="mb-i mb-turn" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6l4 4 4-4"/></svg></a></li><li><a href="${prefix}components.html"><span class="mb-word">Parts</span></a></li><li><a href="${prefix}mcp.html"><span class="mb-word">Agents</span></a></li><li><a href="${prefix}docs.html" data-panel="docs"><span class="mb-word">Docs</span><svg class="mb-i mb-turn" viewBox="0 0 16 16" aria-hidden="true"><path d="M4 6l4 4 4-4"/></svg></a></li><li><a href="${prefix}blog.html" aria-current="page"><span class="mb-word">Blog</span></a></li><li><a class="mb-away" href="https://github.com/castlemilk/opencircuit"><span class="mb-word">GitHub</span><svg class="mb-i" viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 11.5l7-7M6 4.5h5.5V10"/></svg></a></li>
    </ul></nav>
    <a class="mb-go" href="${prefix}index.html"><span>Open <span class="mb-long">the </span>studio</span><svg class="mb-i" viewBox="0 0 16 16" aria-hidden="true"><path d="M4.5 11.5l7-7M6 4.5h5.5V10"/></svg></a>
    <button class="mb-toggle" type="button" aria-label="Menu" aria-expanded="false"><i></i></button>
  </div>
</header>`;
}

function renderFooter(prefix) {
  return `<footer class="foot">
  <div class="scene" aria-hidden="true"><canvas></canvas></div>
  <div class="wrap">
    <div><p class="big say">Close the circuit.</p><p>Free, open source and yours to change, under the MIT licence.</p><a class="btn" id="closer" href="${prefix}index.html">Open the studio</a></div>
    <div class="cols">
      <div><h3>Make</h3><ul><li><a href="${prefix}index.html">Browser studio</a></li><li><a href="${prefix}studio.html">Desktop app</a></li><li><a href="${prefix}components.html">Parts library</a></li></ul></div>
      <div><h3>Connect</h3><ul><li><a href="${prefix}mcp.html">Agent tools</a></li><li><a href="${prefix}docs.html#sdks-gateway">Libraries</a></li><li><a href="${prefix}docs.html">REST and gRPC</a></li></ul></div>
      <div><h3>Read</h3><ul><li><a href="${prefix}docs.html">Docs</a></li><li><a href="${prefix}faq.html">FAQ</a></li><li><a href="${prefix}spec.html">Spec</a></li><li><a href="${prefix}blog.html">Blog</a></li><li><a href="https://github.com/castlemilk/opencircuit/blob/main/CHANGELOG.md">Changelog</a></li></ul></div>
      <div><h3>Take part</h3><ul><li><a href="https://github.com/castlemilk/opencircuit">GitHub</a></li><li><a href="https://github.com/castlemilk/opencircuit/issues">Issues</a></li><li><a href="https://github.com/castlemilk/opencircuit/tree/main/docs/backlog">Backlog</a></li></ul></div>
    </div>
    <p class="fine"><span>MIT licence</span><span>v${esc(VERSION)}</span><span>Set in Hubot Sans and Martian Mono</span></p>
  </div>
  <div class="room"></div>
</footer>`;
}

export function loadPosts() {
  const ORDER = [
    "why-circuit-boards-should-be-written-down",
    "from-first-mna-step-to-v0-10-the-opencircuit-journey",
    "inside-the-opencircuit-spec-three-schemas-one-board",
    "portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581",
    "designing-opencircuit-copper-signals-and-the-pin-1-corner",
    "giving-ai-agents-a-real-physics-and-drc-loop-with-mcp",
    "why-we-stopped-pretending-placeholder-pads-were-ready-to-order",
  ];
  const files = fs
    .readdirSync(SRC_DIR)
    .filter((f) => /\.(md|mdx)$/.test(f) && f.toLowerCase() !== "readme.md")
    .sort();
  const posts = files.map((file) => {
    const raw = fs.readFileSync(path.join(SRC_DIR, file), "utf8");
    const { meta, body } = parseFrontmatter(raw, file);
    return {
      file,
      slug: meta.slug || file.replace(/\.(md|mdx)$/, ""),
      title: meta.title,
      seoTitle: meta.seo_title || `${meta.title} | OpenCircuit`,
      date: meta.date || "2026-12-24",
      category: meta.category || "Engineering",
      readingTime: meta.reading_time || "5 min read",
      summary: meta.summary || "",
      keywords: meta.keywords || "",
      cover: meta.cover || "",
      coverAlt: meta.cover_alt || meta.title || "",
      coverCaption: meta.cover_caption || "",
      coverCredit: meta.cover_credit || "",
      related: (meta.related || "").split(",").map((s) => s.trim()).filter(Boolean),
      body,
    };
  });
  posts.sort((a, b) => {
    const ia = ORDER.indexOf(a.slug), ib = ORDER.indexOf(b.slug);
    if (ia !== -1 || ib !== -1) return (ia === -1 ? 999 : ia) - (ib === -1 ? 999 : ib);
    return b.date.localeCompare(a.date);
  });
  return posts;
}

export function buildBlog() {
  const posts = loadPosts();
  fs.mkdirSync(OUT_DIR, { recursive: true });
  const expected = new Set(posts.map((p) => `${p.slug}.html`));
  for (const f of fs.readdirSync(OUT_DIR)) {
    if (f.endsWith(".html") && !expected.has(f)) fs.unlinkSync(path.join(OUT_DIR, f));
  }

  const bySlug = new Map(posts.map((p) => [p.slug, p]));
  const categories = [...new Set(posts.map((p) => p.category))];

  const indexLd = {
    "@context": "https://schema.org",
    "@type": "Blog",
    name: "OpenCircuit Engineering Blog",
    url: `${SITE_ORIGIN}/blog`,
    description:
      "Engineering essays on circuits as code, Rust MNA simulation, real PCB fabrication geometry, open interchange specs, CAD design systems, and MCP hardware agents.",
    publisher: { "@type": "Organization", name: "OpenCircuit", url: SITE_ORIGIN },
    blogPost: posts.map((p) => ({
      "@type": "BlogPosting",
      headline: p.title,
      description: p.summary,
      datePublished: p.date,
      url: `${SITE_ORIGIN}/blog/${p.slug}`,
      keywords: p.keywords,
    })),
  };

  const indexHtml = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>Engineering Blog — Circuits as Code, Spec, Portability &amp; Design | OpenCircuit</title>
  <meta name="description" content="Engineering essays and PCB guides from OpenCircuit: v0.11.0 release notes, 4-layer copper pours, mixed-signal SPICE co-simulation, KiCad round-trips, hardware CI, and 26-tool MCP agents." />
  <meta name="keywords" content="OpenCircuit blog, circuits as code, open source EDA, Rust PCB engine, KiCad interchange, hardware design IR, MCP server PCB" />
  <meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1" />
  <meta name="theme-color" content="#060607" />
  <link rel="canonical" href="${SITE_ORIGIN}/blog" />
  <link rel="manifest" href="/manifest.webmanifest" />
  <link rel="alternate" type="application/rss+xml" title="OpenCircuit Engineering Blog" href="/rss.xml" />
  <meta property="og:type" content="website" />
  <meta property="og:site_name" content="OpenCircuit" />
  <meta property="og:title" content="OpenCircuit Engineering Blog" />
  <meta property="og:description" content="Technical essays on circuits as code, real KiCad 7 land patterns, open hardware specs, CAD design systems, and closed-loop MCP agents." />
  <meta property="og:url" content="${SITE_ORIGIN}/blog" />
  <meta property="og:image" content="${SITE_ORIGIN}/og/cover-why-written-down.webp" />
  <meta name="twitter:card" content="summary_large_image" />
  <meta name="twitter:title" content="OpenCircuit Engineering Blog" />
  <meta name="twitter:description" content="Technical essays on circuits as code, Rust MNA simulation, portability, design principles, and MCP hardware agents." />
  <meta name="twitter:image" content="${SITE_ORIGIN}/og/cover-why-written-down.webp" />
  <link rel="icon" type="image/svg+xml" href="./assets/brand/opencircuit-mark.svg" />
  <link rel="preload" href="./design/fonts/hubot-sans.woff2" as="font" type="font/woff2" crossorigin />
  <link rel="stylesheet" href="./site/site.css" />
  <link rel="stylesheet" href="./site/pages.css" />
  <link rel="stylesheet" href="./site/blog.css" />
  <link rel="stylesheet" href="./site/mdx.css" />
  <script type="application/ld+json">${JSON.stringify(indexLd)}</script>
</head>
<body>
${renderHeader("./")}
<main class="blog-main">
  <div class="wrap">
    <section class="blog-hero">
      <div class="blog-kicker"><span>Engineering notes</span><span>·</span><span>${posts.length} articles</span></div>
      <h1>Notes from building OpenCircuit.</h1>
      <p class="lead">Why circuit boards belong in plain text, how the Rust engine and schemas work underneath, how we keep 13 open formats honest, and why every pixel in the studio comes from one token file.</p>
      <div class="blog-hero-row">
        <div class="blog-filters" id="blog-filters" role="group" aria-label="Filter articles by topic">
          <button type="button" class="blog-filter active" data-cat="all" aria-pressed="true">All (${posts.length})</button>
          ${categories.map((c) => `<button type="button" class="blog-filter" data-cat="${esc(c)}" aria-pressed="false">${esc(c)}</button>`).join("\n          ")}
        </div>
        <a class="blog-rss" href="/rss.xml">RSS feed</a>
      </div>
    </section>

    <section class="blog-grid" id="blog-grid" aria-label="Articles">
      ${posts
        .map(
          (p, idx) => `<a class="blog-card" href="./blog/${p.slug}.html" data-cat="${esc(p.category)}">
        ${
          p.cover
            ? `<div class="blog-card-media"><img src="./site/blog-media/${esc(p.cover)}" alt="${esc(p.coverAlt)}" width="1280" height="720" loading="${idx === 0 ? "eager" : "lazy"}" decoding="async" /></div>`
            : ""
        }
        <div class="blog-meta"><span class="blog-cat">${esc(p.category)}</span><time datetime="${esc(p.date)}">${esc(p.date)}</time><span>${esc(p.readingTime)}</span></div>
        <h2>${esc(p.title)}</h2>
        <p>${esc(p.summary)}</p>
        <div class="blog-card-foot"><span>Read article</span><span>→</span></div>
      </a>`
        )
        .join("\n      ")}
    </section>
  </div>
</main>
${renderFooter("./")}
<script src="./site/blog.js" defer></script>
<script type="module" src="./site/chrome.js"></script>
</body>
</html>
`;
  fs.writeFileSync(path.join(WEB_DIR, "blog.html"), indexHtml);

  for (const p of posts) {
    const { html, headings } = renderMarkdown(p.body, "../", true);
    const tocHeadings = headings.filter((h) => h.level === 2);
    const related = p.related
      .map((s) => bySlug.get(s))
      .filter(Boolean)
      .slice(0, 2);
    const fallbackRelated =
      related.length >= 2
        ? related
        : [...related, ...posts.filter((x) => x.slug !== p.slug && !related.includes(x))].slice(0, 2);

    const articleLd = {
      "@context": "https://schema.org",
      "@type": "TechArticle",
      headline: p.title,
      description: p.summary,
      datePublished: p.date,
      dateModified: p.date,
      keywords: p.keywords,
      mainEntityOfPage: `${SITE_ORIGIN}/blog/${p.slug}`,
      ...(p.cover ? { image: `${SITE_ORIGIN}/og/${p.cover}` } : {}),
      author: { "@type": "Organization", name: "OpenCircuit" },
      publisher: { "@type": "Organization", name: "OpenCircuit", url: SITE_ORIGIN },
    };
    const crumbLd = {
      "@context": "https://schema.org",
      "@type": "BreadcrumbList",
      itemListElement: [
        { "@type": "ListItem", position: 1, name: "Home", item: `${SITE_ORIGIN}/` },
        { "@type": "ListItem", position: 2, name: "Blog", item: `${SITE_ORIGIN}/blog` },
        { "@type": "ListItem", position: 3, name: p.title, item: `${SITE_ORIGIN}/blog/${p.slug}` },
      ],
    };

    const postHtml = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>${esc(p.seoTitle)}</title>
  <meta name="description" content="${esc(p.summary)}" />
  <meta name="keywords" content="${esc(p.keywords)}" />
  <meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1" />
  <meta name="theme-color" content="#060607" />
  <link rel="canonical" href="${SITE_ORIGIN}/blog/${p.slug}" />
  <link rel="manifest" href="/manifest.webmanifest" />
  <link rel="alternate" type="application/rss+xml" title="OpenCircuit Engineering Blog" href="/rss.xml" />
  <meta property="og:type" content="article" />
  <meta property="og:site_name" content="OpenCircuit" />
  <meta property="og:title" content="${esc(p.seoTitle)}" />
  <meta property="og:description" content="${esc(p.summary)}" />
  <meta property="og:url" content="${SITE_ORIGIN}/blog/${p.slug}" />
  ${p.cover ? `<meta property="og:image" content="${SITE_ORIGIN}/og/${esc(p.cover)}" />\n  <meta property="og:image:alt" content="${esc(p.coverAlt)}" />\n  <meta name="twitter:image" content="${SITE_ORIGIN}/og/${esc(p.cover)}" />` : ""}
  <meta property="article:published_time" content="${esc(p.date)}" />
  <meta property="article:section" content="${esc(p.category)}" />
  <meta name="twitter:card" content="summary_large_image" />
  <meta name="twitter:title" content="${esc(p.seoTitle)}" />
  <meta name="twitter:description" content="${esc(p.summary)}" />
  <link rel="icon" type="image/svg+xml" href="../assets/brand/opencircuit-mark.svg" />
  <link rel="preload" href="../design/fonts/hubot-sans.woff2" as="font" type="font/woff2" crossorigin />
  <link rel="stylesheet" href="../site/site.css" />
  <link rel="stylesheet" href="../site/pages.css" />
  <link rel="stylesheet" href="../site/blog.css" />
  <link rel="stylesheet" href="../site/mdx.css" />
  <script type="application/ld+json">${JSON.stringify(articleLd)}</script>
  <script type="application/ld+json">${JSON.stringify(crumbLd)}</script>
</head>
<body>
${renderHeader("../")}
<main class="blog-main">
  <div class="wrap">
    <nav class="post-crumb" aria-label="Breadcrumb">
      <a href="../landing.html">Home</a><span>/</span><a href="../blog.html">Blog</a><span>/</span><span>${esc(p.category)}</span>
    </nav>
    <header class="post-head">
      <div class="blog-meta"><span class="blog-cat">${esc(p.category)}</span><time datetime="${esc(p.date)}">${esc(p.date)}</time><span>${esc(p.readingTime)}</span></div>
      <h1>${esc(p.title)}</h1>
      <p class="lead">${esc(p.summary)}</p>
      ${
        p.cover
          ? `<figure class="post-hero-media">
        <img src="../site/blog-media/${esc(p.cover)}" alt="${esc(p.coverAlt)}" width="1280" height="720" loading="eager" decoding="async" />
        ${
          p.coverCaption || p.coverCredit
            ? `<figcaption class="post-hero-caption"><span>${esc(p.coverCaption || p.coverAlt)}</span>${p.coverCredit ? `<span>${esc(p.coverCredit)}</span>` : ""}</figcaption>`
            : ""
        }
      </figure>`
          : ""
      }
    </header>

    <details class="oc-mobile-toc">
      <summary>On this page (${tocHeadings.length} sections)</summary>
      <nav aria-label="Mobile table of contents">
        ${tocHeadings.map((h) => `<a href="#${h.id}">${esc(h.text)}</a>`).join("\n        ")}
      </nav>
    </details>

    <div class="post-shell">
      <article class="post-body">
        ${html}
      </article>
      <aside class="post-toc" aria-label="On this page">
        <div class="post-toc-title">On this page</div>
        <ul>
          ${tocHeadings.map((h) => `<li><a href="#${h.id}">${esc(h.text)}</a></li>`).join("\n          ")}
        </ul>
        <div class="post-toc-cta">
          <a class="btn small" href="../index.html">Open the studio</a>
          <a class="btn small quiet" href="../studio.html">Download v${esc(VERSION)}</a>
        </div>
      </aside>
    </div>

    <section class="post-related" aria-label="Keep reading">
      <h2>Keep reading.</h2>
      <div class="post-related-grid">
        ${fallbackRelated
          .map(
            (r) => `<a class="blog-card" href="./${r.slug}.html">
          ${r.cover ? `<div class="blog-card-media"><img src="../site/blog-media/${esc(r.cover)}" alt="${esc(r.coverAlt)}" width="1280" height="720" loading="lazy" decoding="async" /></div>` : ""}
          <div class="blog-meta"><span class="blog-cat">${esc(r.category)}</span><span>${esc(r.readingTime)}</span></div>
          <h2>${esc(r.title)}</h2>
          <p>${esc(r.summary)}</p>
          <div class="blog-card-foot"><span>Read article</span><span>→</span></div>
        </a>`
          )
          .join("\n        ")}
      </div>
    </section>
  </div>
</main>
${renderFooter("../")}
<script src="../site/mdx.js" defer></script>
<script src="../site/article-scroll.js" defer></script>
${html.includes("mdx-bench-host") ? `<script type="module" src="../site/mdx-bench.js"></script>\n` : ""}<script type="module" src="../site/chrome.js"></script>
</body>
</html>
`;
    fs.writeFileSync(path.join(OUT_DIR, `${p.slug}.html`), postHtml);
  }

  return posts;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const posts = buildBlog();
  console.log(`Built blog index (web/blog.html) and ${posts.length} articles under web/blog/.`);
}

/**
 * OpenCircuit Custom MDX Component Library (build-time static compiler).
 * Renders rich, accessible, design-system-compliant HTML blocks for blogs, guides & articles.
 * Every visual style lives in web/site/mdx.css using tokens from web/design/tokens.json.
 */

const esc = (s) =>
  String(s ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");

function parseAttrs(str = "") {
  const attrs = {};
  for (const m of str.matchAll(/([a-zA-Z0-9_-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|\{([^}]*)\})/g)) {
    attrs[m[1]] = m[2] ?? m[3] ?? m[4] ?? "";
  }
  return attrs;
}

function rewriteHref(href, prefix) {
  if (!href) return "#";
  if (href === "/") return `${prefix}landing.html`;
  if (href === "/studio") return `${prefix}index.html`;
  if (href === "/studio-features") return `${prefix}studio.html`;
  if (href === "/components") return `${prefix}components.html`;
  if (href === "/spec") return `${prefix}spec.html`;
  if (href === "/mcp") return `${prefix}mcp.html`;
  if (href === "/blog") return `${prefix}blog.html`;
  if (href.startsWith("/docs")) return `${prefix}docs.html${href.slice(5)}`;
  if (href.startsWith("/blog/")) return `${prefix}blog/${href.slice(6)}.html`;
  if (href.startsWith("/site/")) return `${prefix}${href.slice(1)}`;
  return href;
}

const CALLOUT_ICONS = {
  note: `<svg viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M2.5 2.5h11v11h-11zM8 7v3.5M8 4.8v.8" stroke="currentColor" stroke-width="1.5"/></svg>`,
  tip: `<svg viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M5 12h6M6 14h4M8 2L12 6v3l-2 2H6L4 9V6z" stroke="currentColor" stroke-width="1.5"/></svg>`,
  spec: `<svg viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M3 2.5h7l3 3v8H3zM10 2.5v3h3M5.5 8.5h5M5.5 11h3.5" stroke="currentColor" stroke-width="1.5"/></svg>`,
  warning: `<svg viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M8 2.2L14 13.5H2zM8 6.5v3.2M8 11.2v.8" stroke="currentColor" stroke-width="1.5"/></svg>`,
  fault: `<svg viewBox="0 0 16 16" fill="none" aria-hidden="true"><path d="M4.8 2.5h6.4l2.3 2.3v6.4l-2.3 2.3H4.8L2.5 11.2V4.8zM5.8 5.8l4.4 4.4M10.2 5.8l-4.4 4.4" stroke="currentColor" stroke-width="1.5"/></svg>`,
};

const CALLOUT_LABELS = {
  note: "Note",
  tip: "Practice",
  spec: "Specification",
  warning: "Caution",
  fault: "Rule fault",
};

const BRIEF_LABELS = {
  essay: "Essay",
  explainer: "Explainer",
  guide: "Practical guide",
  "deep-dive": "Engineering deep dive",
};

const EVIDENCE_LABELS = {
  measured: "Measured release benchmark",
  simulated: "MNA simulation",
  illustrative: "Illustrative example",
  spec: "Schema contract",
};

let codeTabCounter = 0;

/**
 * Expand custom JSX/MDX component blocks into protected HTML tokens before markdown parsing.
 * Returns { text, blocks } where `blocks` maps placeholder tokens to rendered HTML.
 */
export function expandMdxComponents(source, { prefix, renderMarkdown, renderInline }) {
  const blocks = [];
  const stash = (html) => {
    const id = blocks.length;
    blocks.push(html);
    return `\n\n@@MDX_BLOCK_${id}@@\n\n`;
  };

  let text = source;

  // 1. Self-closing components: Figure, LayerStack, TokenSwatches, GithubLink, StudioCTA
  text = text.replace(/<Figure\s+([^>]*?)\/>/g, (_, raw) => {
    const a = parseAttrs(raw);
    const src = rewriteHref(a.src, prefix);
    const alt = a.alt || a.caption || "";
    const placement = a.placement || "full";
    return stash(`<figure class="mdx-figure" data-placement="${esc(placement)}">
      <button type="button" class="mdx-figure-btn" data-src="${esc(src)}" data-alt="${esc(alt)}" data-caption="${esc(a.caption || "")}" aria-label="Expand figure: ${esc(alt)}">
        <img src="${esc(src)}" alt="${esc(alt)}" loading="lazy" decoding="async" />
      </button>
      ${
        a.caption || a.credit
          ? `<figcaption><span>${renderInline(a.caption || "", prefix)}</span>${a.credit ? `<span class="mdx-figure-credit">${esc(a.credit)}</span>` : ""}</figcaption>`
          : ""
      }
    </figure>`);
  });

  text = text.replace(/<LayerStack(?:\s+([^>]*?))?\/>/g, (_, raw) => {
    const a = parseAttrs(raw || "");
    const title = a.title || "4-layer stackup signal map (click a layer)";
    const layers = [
      ["copper", "L1 · Top copper", "Components, RF & high-speed signals", "35 µm · 1 oz", "Top copper (`--copper`) carries primary components, fine-pitch lead-outs, and Scope Channel 1."],
      ["brass", "L2 · Inner 1", "Continuous ground reference plane", "18 µm · 0.5 oz", "First inner layer (`--brass`) acts as low-impedance return plane and Scope Channel 2."],
      ["verdigris", "L3 · Inner 2", "Power rails & split supplies", "18 µm · 0.5 oz", "Second inner layer (`--verdigris`) distributes 3V3 / 5V rails and Scope Channel 3."],
      ["cobalt", "L4 · Bottom", "Secondary routes & thermal pours", "35 µm · 1 oz", "Bottom copper (`--cobalt`) closes dense escapes, bottom pours, and Scope Channel 4."],
    ];
    return stash(`<section class="mdx-stack" aria-label="${esc(title)}">
      <div class="mdx-kicker">${esc(title)}</div>
      <div class="mdx-stack-rows">
        ${layers
          .map(
            ([metal, name, role, dim, detail], i) => `<button type="button" class="mdx-stack-row" aria-pressed="${i === 0 ? "true" : "false"}" data-detail="${esc(detail)}">
          <span class="mdx-stack-swatch" data-metal="${metal}" aria-hidden="true"></span>
          <span class="mdx-stack-name">${esc(name)}</span>
          <span class="mdx-stack-role">${esc(role)}</span>
          <span class="mdx-stack-dim">${esc(dim)}</span>
        </button>`
          )
          .join("\n        ")}
      </div>
      <div class="mdx-stack-detail" aria-live="polite">${esc(layers[0][4])}</div>
    </section>`);
  });

  text = text.replace(/<TokenSwatches(?:\s+([^>]*?))?\/>/g, () => {
    const items = [
      ["void", "--void", "Bench & 3D stage"],
      ["panel", "--panel", "Cards & docks"],
      ["copper", "--copper", "L1 top · CH1"],
      ["brass", "--brass", "L2 inner · CH2"],
      ["verdigris", "--verdigris", "L3 inner · CH3"],
      ["cobalt", "--cobalt", "L4 bottom · CH4"],
      ["fault", "--fault", "Broken rule"],
      ["caution", "--caution", "Near limit"],
    ];
    return stash(`<div class="mdx-swatches" role="list" aria-label="OpenCircuit design tokens">
      ${items
        .map(
          ([tok, name, role]) => `<div class="mdx-swatch-card" role="listitem">
        <div class="mdx-swatch-chip" data-tok="${tok}" aria-hidden="true"></div>
        <div class="mdx-swatch-meta"><b>${esc(name)}</b><span>${esc(role)}</span></div>
      </div>`
        )
        .join("\n      ")}
    </div>`);
  });

  text = text.replace(/<GithubLink\s+([^>]*?)\/>/g, (_, raw) => {
    const a = parseAttrs(raw);
    const url = a.url || "https://github.com/castlemilk/opencircuit";
    const label = a.label || url.replace(/^https:\/\/github\.com\//, "");
    return stash(`<a class="mdx-gh-link" href="${esc(url)}" target="_blank" rel="noopener noreferrer">
      <svg width="16" height="16" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0016 8c0-4.42-3.58-8-8-8z"/></svg>
      <span>${esc(label)}</span><span aria-hidden="true">↗</span>
    </a>`);
  });

  text = text.replace(/<StudioCTA\s+([^>]*?)\/>/g, (_, raw) => {
    const a = parseAttrs(raw);
    const href = rewriteHref(a.href || "/studio", prefix);
    return stash(`<aside class="mdx-studio-cta">
      <div class="mdx-studio-cta-copy"><b>${esc(a.title || "Try it in OpenCircuit.")}</b><span>${esc(a.subtitle || "Runs locally in your browser via WebAssembly — nothing to install.")}</span></div>
      <a class="btn small" href="${esc(href)}">${esc(a.button || "Open the studio")}</a>
    </aside>`);
  });

  text = text.replace(/<LiveBoardCheck\s+([^>]*?)\/>/g, (_, raw) => {
    const a = parseAttrs(raw);
    const from = a.from || "lamp";
    const title = a.title || "Interactive WASM board checker — edit YAML live";
    return stash(`<section class="mdx-live-bench" aria-label="${esc(title)}">
      <div class="mdx-kicker">${esc(title)}</div>
      <div class="mdx-bench-host" data-bench-from="${esc(from)}"><p class="lead">Loading live opencircuit-spec-wasm engine…</p></div>
    </section>`);
  });

  // 2. Paired container components
  // PostBrief
  text = text.replace(/<PostBrief([^>]*)>([\s\S]*?)<\/PostBrief>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    const kind = BRIEF_LABELS[a.kind] || "Engineering note";
    const prereqs = (a.prerequisites || "")
      .split("|")
      .map((s) => s.trim())
      .filter(Boolean);
    return stash(`<aside class="mdx-brief" aria-label="${esc(kind)} brief">
      <div class="mdx-kicker">${esc(kind)}</div>
      <div class="mdx-brief-body">${renderMarkdown(inner.trim(), prefix).html}</div>
      ${
        a.audience || prereqs.length
          ? `<div class="mdx-brief-meta">
        ${a.audience ? `<span><strong>Written for</strong>${esc(a.audience)}</span>` : ""}
        ${prereqs.length ? `<div class="mdx-prereqs"><strong>Covers</strong>${prereqs.map((p) => `<span class="mdx-pill">${esc(p)}</span>`).join("")}</div>` : ""}
      </div>`
          : ""
      }
    </aside>`);
  });

  // StatGroup + Stat
  text = text.replace(/<StatGroup([^>]*)>([\s\S]*?)<\/StatGroup>/g, (_, _raw, inner) => {
    const stats = [];
    for (const m of inner.matchAll(/<Stat\s+([^>]*?)\/>/g)) {
      const a = parseAttrs(m[1]);
      stats.push(`<div class="mdx-stat">
        <dt>${esc(a.label)}</dt>
        <dd class="mdx-stat-val">${esc(a.value)}${a.unit ? `<i>${esc(a.unit)}</i>` : ""}</dd>
        ${a.context ? `<dd class="mdx-stat-ctx">${esc(a.context)}</dd>` : ""}
      </div>`);
    }
    return stash(`<dl class="mdx-stats">${stats.join("\n")}</dl>`);
  });

  // Callout
  text = text.replace(/<Callout([^>]*)>([\s\S]*?)<\/Callout>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    const type = CALLOUT_ICONS[a.type] ? a.type : "note";
    const label = CALLOUT_LABELS[type];
    return stash(`<aside class="mdx-callout" data-type="${type}">
      <div class="mdx-callout-head">
        ${CALLOUT_ICONS[type]}
        <span class="mdx-callout-tag">${esc(label)}</span>
        ${a.title ? `<span>· ${esc(a.title)}</span>` : ""}
      </div>
      <div class="mdx-callout-body">${renderMarkdown(inner.trim(), prefix).html}</div>
    </aside>`);
  });

  // EvidenceNote
  text = text.replace(/<EvidenceNote([^>]*)>([\s\S]*?)<\/EvidenceNote>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    const basis = EVIDENCE_LABELS[a.basis] || "Measured result";
    return stash(`<aside class="mdx-callout" data-type="spec">
      <div class="mdx-callout-head">
        ${CALLOUT_ICONS.spec}
        <span class="mdx-callout-tag">${esc(basis)}</span>
        ${a.source ? `<span>· ${esc(a.source)}</span>` : ""}
      </div>
      <div class="mdx-callout-body">${renderMarkdown(inner.trim(), prefix).html}</div>
      ${a.limitations ? `<div class="mdx-callout-foot"><strong>Limits:</strong> ${renderInline(a.limitations, prefix)}</div>` : ""}
    </aside>`);
  });

  // PullQuote
  text = text.replace(/<PullQuote([^>]*)>([\s\S]*?)<\/PullQuote>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    return stash(`<blockquote class="mdx-quote">
      <p>${renderInline(inner.trim(), prefix)}</p>
      ${a.cite ? `<cite>— ${esc(a.cite)}</cite>` : ""}
    </blockquote>`);
  });

  // MethodSteps + Step
  text = text.replace(/<MethodSteps([^>]*)>([\s\S]*?)<\/MethodSteps>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    const steps = [];
    let n = 1;
    for (const m of inner.matchAll(/<Step([^>]*)>([\s\S]*?)<\/Step>/g)) {
      const sa = parseAttrs(m[1]);
      steps.push(`<li>
        <span class="mdx-step-num" aria-hidden="true">${String(n++).padStart(2, "0")}</span>
        <div class="mdx-step-body">
          <h4>${esc(sa.title || `Step ${n - 1}`)}</h4>
          ${renderMarkdown(m[2].trim(), prefix).html}
        </div>
      </li>`);
    }
    return stash(`<section class="mdx-steps" aria-label="${esc(a.title || "Procedure")}">
      <div class="mdx-steps-title">${esc(a.title || "Procedure")}</div>
      <ol>${steps.join("\n")}</ol>
    </section>`);
  });

  // Compare (Before / After)
  text = text.replace(/<Compare([^>]*)>([\s\S]*?)<\/Compare>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    const bm = inner.match(/<Before>([\s\S]*?)<\/Before>/);
    const am = inner.match(/<After>([\s\S]*?)<\/After>/);
    return stash(`<div class="mdx-compare">
      <div class="mdx-compare-pane" data-side="before">
        <div class="mdx-compare-head"><span class="mdx-compare-tag">Before</span><span>${esc(a.beforeTitle || "Previous")}</span></div>
        <div class="mdx-compare-body">${bm ? renderMarkdown(bm[1].trim(), prefix).html : ""}</div>
      </div>
      <div class="mdx-compare-pane" data-side="after">
        <div class="mdx-compare-head"><span class="mdx-compare-tag">After</span><span>${esc(a.afterTitle || "v0.10.0")}</span></div>
        <div class="mdx-compare-body">${am ? renderMarkdown(am[1].trim(), prefix).html : ""}</div>
      </div>
    </div>`);
  });

  // CodeTabs + CodeTab
  text = text.replace(/<CodeTabs([^>]*)>([\s\S]*?)<\/CodeTabs>/g, (_, _raw, inner) => {
    const gid = ++codeTabCounter;
    const tabs = [];
    for (const m of inner.matchAll(/<CodeTab([^>]*)>([\s\S]*?)<\/CodeTab>/g)) {
      const ta = parseAttrs(m[1]);
      const code = m[2].replace(/^\r?\n/, "").replace(/\r?\n\s*$/, "");
      tabs.push({ label: ta.label || "Code", lang: ta.lang || "", code });
    }
    if (!tabs.length) return "";
    return stash(`<div class="mdx-codetabs" data-group="${gid}">
      <div class="mdx-codetabs-bar">
        <div class="mdx-codetabs-list" role="tablist">
          ${tabs.map((t, i) => `<button type="button" class="mdx-codetab-btn" role="tab" data-tab="${i}" aria-selected="${i === 0 ? "true" : "false"}">${esc(t.label)}</button>`).join("")}
        </div>
        <button type="button" class="mdx-copy-btn" style="position:static">Copy</button>
      </div>
      ${tabs
        .map(
          (t, i) => `<div class="mdx-codetab-panel" role="tabpanel" data-tab="${i}"${i === 0 ? "" : " hidden"}><pre><code${t.lang ? ` class="language-${esc(t.lang)}"` : ""}>${esc(t.code)}</code></pre></div>`
        )
        .join("")}
    </div>`);
  });

  // KeyTakeaways + Takeaway
  text = text.replace(/<KeyTakeaways([^>]*)>([\s\S]*?)<\/KeyTakeaways>/g, (_, raw, inner) => {
    const a = parseAttrs(raw);
    const items = [];
    for (const m of inner.matchAll(/<Takeaway>([\s\S]*?)<\/Takeaway>/g)) {
      items.push(`<li>${renderInline(m[1].trim(), prefix)}</li>`);
    }
    return stash(`<aside class="mdx-takeaways" aria-label="${esc(a.title || "Key takeaways")}">
      <h2>${esc(a.title || "Key takeaways.")}</h2>
      <ul>${items.join("\n")}</ul>
    </aside>`);
  });

  return { text, blocks };
}

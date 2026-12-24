# OpenCircuit Blog & MDX Component Library

Articles live in `docs/blog/*.md` or `docs/blog/*.mdx` and compile via `node scripts/build-blog.mjs` (also invoked automatically by `node scripts/build-site.mjs`).

## Frontmatter Fields

```yaml
---
title: "Sentence-case heading ending with a full stop."
seo_title: "SEO Title | OpenCircuit"
slug: "url-slug"
date: "2026-12-24"
category: "Story | Journey | Spec | Fabrication | Design | Agents"
reading_time: "6 min read"
summary: "1–2 sentence abstract used in cards, meta description, RSS, and JSON-LD."
keywords: "comma, separated, keywords"
cover: "cover-filename.webp" # under web/site/blog-media/ (also published at /og/cover-filename.webp)
cover_alt: "Accessible image description"
cover_caption: "Caption shown beneath the hero cover"
cover_credit: "Rendered by opencircuit-engine (StudioPbr)"
related: "slug-one,slug-two"
---
```

## Available Custom MDX Components (`scripts/mdx-components.mjs`)

| Component | Purpose |
| --- | --- |
| `<PostBrief kind="essay\|explainer\|guide\|deep-dive" audience="..." prerequisites="A \| B">...</PostBrief>` | Orientation brief with pin-1 chamfer, audience line, and topic pills. |
| `<StatGroup><Stat label="..." value="..." unit="..." context="..." /></StatGroup>` | Tabular Martian Mono telemetry / benchmark metric strip. |
| `<Callout type="note\|tip\|spec\|warning\|fault" title="...">...</Callout>` | Technical callout with 0/45/90° geometric icon and signal-colour border. |
| `<EvidenceNote basis="measured\|simulated\|illustrative\|spec" source="..." limitations="...">...</EvidenceNote>` | Explicit provenance block declaring measurement basis and limits. |
| `<PullQuote cite="...">...</PullQuote>` | High-contrast display quote with copper vertical signal rule. |
| `<Figure src="/site/..." caption="..." credit="..." placement="full\|inset" />` | Framed hardware figure with click-to-zoom lightbox. |
| `<MethodSteps title="..."><Step title="...">...</Step></MethodSteps>` | Numbered vertical trace-rail procedure (`01..NN`). |
| `<Compare beforeTitle="..." afterTitle="..."><Before>...</Before><After>...</After></Compare>` | Side-by-side before/after engineering comparison. |
| `<CodeTabs><CodeTab label="YAML" lang="yaml">...</CodeTab></CodeTabs>` | Interactive tabbed code switcher with one-click copy button. |
| `<LayerStack title="..." />` | Interactive 4-layer stackup cutaway (`copper`, `brass`, `verdigris`, `cobalt`). |
| `<TokenSwatches />` | Live CSS variable specimen sheet from `web/design/tokens.json`. |
| `<KeyTakeaways><Takeaway>...</Takeaway></KeyTakeaways>` | Ruled end-of-article recap block. |
| `<GithubLink url="..." label="..." />` | Clean source repository reference pill. |
| `<StudioCTA title="..." subtitle="..." href="/studio" button="Open the studio" />` | Action banner linking into Studio, Spec, Parts, or Docs. |
| `<LiveBoardCheck from="lamp" title="..." />` | Interactive live `opencircuit-spec-wasm` board checker embedded directly inside articles. |

## Built-in Article Scroll & Reading Helpers (`web/site/article-scroll.js`)

- **Top Reading Progress Hairline**: 2px copper trace pinned along the top viewport edge.
- **Left-Edge Scrubbable SectionTrack**: proportional scroll thumb, heading tick marks at exact document percentages, pointer drag-to-scrub, hover-to-preview / click-to-pin Sections drawer (`01..NN`, live counter, Escape dismissal), and `Top ↑`.
- **Sticky Desktop ToC & Collapsible Mobile ToC**: synchronized scroll-spy with live reading percentage and synchronous collapse-before-scroll on mobile.
- **Keyboard & Anchor Helpers**: `J` / `K` section jump shortcuts, hover `#` copy-anchor buttons on headings, copy buttons on every code block, and Esc-dismissible figure zoom lightbox.

---
title: "Designing OpenCircuit: copper signals and the pin 1 corner."
seo_title: "Designing OpenCircuit: Single-Source Tokens for Web & Native Rust egui | OpenCircuit"
slug: "designing-opencircuit-copper-signals-and-the-pin-1-corner"
date: "2026-12-24"
category: "Design"
reading_time: "6 min read"
summary: "How OpenCircuit derives every colour, size, icon, and chamfer across its website, browser studio, and native Rust egui desktop app from one JSON file—and fails CI if a single stray hex colour sneaks in."
keywords: "CAD UI design system, hardware tool typography, egui design tokens, dark mode engineering UI, single source design tokens Rust web, Hubot Sans Martian Mono"
cover: "cover-design-system.webp"
cover_alt: "Matte black anodized plate with a single 45-degree chamfered pin-1 top-left corner and four parallel bare metallic PCB traces in copper, brass, verdigris, and cobalt"
cover_caption: "OpenCircuit's visual language: black board, bare metal layer signals, straight 0/45/90-degree lines, and one 45-degree pin-1 corner."
cover_credit: "OpenCircuit design system plate"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,why-circuit-boards-should-be-written-down"
---

<PostBrief kind="essay" audience="Design engineers, frontend architects, and native Rust/egui builders" prerequisites="CSS custom properties | Basic WCAG contrast">
Cross-platform engineering tools usually drift into two mismatched products: a polished web site in CSS and a cluttered desktop window painted with hardcoded RGB literals. OpenCircuit solves this with one JSON token file that compiles to CSS, JS, and native Rust `egui`—and fails CI if anything strays.
</PostBrief>

OpenCircuit is a tool for drawing real circuit boards, so its interface follows the rules copper follows: black board, bare metal, straight lines, and one marked corner.

## Rule 1: Colour is a signal, never decoration.

Every screen in OpenCircuit is built from neutral dark surfaces (`void`, `ground`, `panel`, `raised`) and three ink tones (`ink`, `ink-2`, `ink-3`). **If a screen has no circuit on it, it has no colour on it.**

<TokenSwatches />

When colour does appear, it means something exact:

- **Layer metals name layers and scope channels:** `copper` is top copper (and scope channel 1), `brass` is inner layer 1 (channel 2), `verdigris` is inner layer 2 (channel 3), and `cobalt` is bottom copper (channel 4). Metals are never spent on primary buttons, navigation links, or brand flourishes.
- **State colours mean limits:** `fault` means a rule is broken; `caution` means close to a limit. Neither appears without an icon and plain words explaining what broke and how to fix it.
- **White is what matters now:** the primary action, the selected row, or current flowing through a live net.
- **Paper theme for printing:** printed sheets and PDFs swap to black on white with deepened metal tones that still pass 4.5:1 contrast on paper.

## Rule 2: The pin 1 corner.

Every real integrated circuit marks pin 1 with a chamfered corner or dot so you never solder it backwards. OpenCircuit uses one **45-degree cut at the top left** (`--pin1: 8px`) as its signature geometry: on the primary action button, folder tabs over the board, menus, and panels. Nothing else is rounded or chamfered. Every icon and diagram is drawn strictly at **0, 45, and 90 degrees**, just like PCB traces.

## Rule 3: Depth from edges, not fog.

Instead of blurred frosted glass or soft drop shadows that turn dark CAD workspaces muddy, OpenCircuit uses three crisp physical levels:

- **`void`** is the bench behind the board.
- **A plate** (`plate-top` to `plate-low` with a 1px `plate-edge` hairline) rests on the bench.
- **A well** (`well`) is cut into a plate for anything you inspect—inputs, segmented controls, scope plots.
- **Buttons are keys** (`key-top` to `key-low`) that stand up from the plate with a 1px glint along the top edge.

Typography follows the same restraint: **Hubot Sans** at 13px for controls (wide, tight sentence-case headings ending with a full stop on pages, never in apps), and **Martian Mono** at 75% width for every comparable figure—voltages, clearances, temperatures, and benchmark timings—right-aligned with fixed decimals.

## One file for web and native Rust.

All of this lives in a single source file: `web/design/tokens.json` (plus vector outlines in `web/design/icons.js`). Running `node scripts/design-tokens.mjs` generates four files that nobody edits by hand:

<MethodSteps title="Single-source token generation pipeline">
  <Step title="Web CSS tokens (web/design/tokens.css)">
    CSS custom properties for every page, the blog, and the browser studio, including automatic `.paper` light-print overrides and `prefers-reduced-motion` handling.
  </Step>
  <Step title="Canvas & plot helpers (web/design/tokens.js)">
    Runtime `tone("copper", 0.3)` helper for 2D schematics, oscilloscopes, and canvas charts where CSS variables cannot reach.
  </Step>
  <Step title="Native Rust desktop tokens (crates/opencircuit-desktop/src/tokens.rs)">
    Exact `egui::Color32` constants, wash opacities, and row/control sizes compiled directly into `opencircuit-desktop`.
  </Step>
  <Step title="Native Rust vector icons (crates/opencircuit-desktop/src/icons.rs)">
    SVG path polylines from `web/design/icons.js` compiled into static Rust `&[[f32; 2]]` outlines drawn natively in `egui`.
  </Step>
</MethodSteps>

<EvidenceNote basis="measured" source="node scripts/design-tokens.mjs --check">
On every commit and release gate, the automated token checker verifies that all 4 generated files are up to date, every text and metal colour passes **≥ 4.5:1** contrast on both dark and paper surfaces, and **all 77 web files plus the native Rust desktop app** set zero stray colours, fonts, or inconsistent marks of their own.
</EvidenceNote>

<GithubLink url="https://github.com/castlemilk/opencircuit/blob/main/web/design/README.md" label="web/design/README.md — OpenCircuit design system handbook" />

<KeyTakeaways>
  <Takeaway>Neutral dark surfaces let copper layers, thermal maps, and broken rules carry unmistakable visual meaning.</Takeaway>
  <Takeaway>Generating CSS, JS, and Rust `egui` constants from one `tokens.json` eliminates cross-platform visual drift.</Takeaway>
  <Takeaway>Automated CI contrast and stray-colour enforcement keeps the system clean as the codebase grows.</Takeaway>
</KeyTakeaways>

<StudioCTA title="See the same design system on web and desktop." subtitle="Launch the browser studio or grab the native Rust desktop app for macOS, Linux, or Windows." href="/studio-features" button="Explore Studio" />

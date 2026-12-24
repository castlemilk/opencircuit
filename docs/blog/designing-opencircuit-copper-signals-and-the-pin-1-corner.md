---
title: "Designing OpenCircuit: copper signals and the pin 1 corner."
seo_title: "Designing OpenCircuit: Single-Source Tokens for Web & Native Rust egui | OpenCircuit"
slug: "designing-opencircuit-copper-signals-and-the-pin-1-corner"
date: "2026-12-24"
category: "Design"
reading_time: "6 min read"
summary: "How OpenCircuit derives every colour, size, icon, and chamfer across its website, browser studio, and native Rust egui desktop app from one JSON file—and fails CI if a single stray hex colour sneaks in."
keywords: "CAD UI design system, hardware tool typography, egui design tokens, dark mode engineering UI, single source design tokens Rust web, Hubot Sans Martian Mono"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,why-circuit-boards-should-be-written-down"
---

OpenCircuit is a tool for drawing real circuit boards, so its interface follows the rules copper follows: black board, bare metal, straight lines, and one marked corner.

Most cross-platform engineering apps slowly drift into two mismatched products: a slick marketing site in CSS and a cluttered desktop window painted with hardcoded RGB literals. We refused to let that happen.

## Rule 1: Colour is a signal, never decoration.

Every screen in OpenCircuit is built from neutral dark surfaces (`void`, `ground`, `panel`, `raised`) and three ink tones (`ink`, `ink-2`, `ink-3`). **If a screen has no circuit on it, it has no colour on it.**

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

All of this lives in a single file: `web/design/tokens.json` (plus vector outlines in `web/design/icons.js`). Running `node scripts/design-tokens.mjs` generates four files that nobody edits by hand:

1. `web/design/tokens.css` — CSS variables for the public site and browser studio.
2. `web/design/tokens.js` — Canvas helpers (`tone("copper", 0.3)`) for plots and 2D drawings.
3. `crates/opencircuit-desktop/src/tokens.rs` — Exact `Color32` constants for the native Rust `egui` desktop app.
4. `crates/opencircuit-desktop/src/icons.rs` — Polylines on the 16px grid rendered natively in `egui`.

Even better, `node scripts/design-tokens.mjs --check` runs on every commit and inside `scripts/e2e-web-check.mjs`. It **fails the build** if any generated file is stale, if any text colour drops below 4.5:1 WCAG contrast on dark or paper surfaces, if any of our 67 web files or desktop Rust source files hardcodes a raw hex/RGB colour or stray font, or if a page redraws the OpenCircuit mark inconsistently.

That is how both the [browser studio](/studio) and the [native desktop app](/studio-features) stay unmistakably one instrument.

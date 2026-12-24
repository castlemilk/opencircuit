---
title: "Hardware CI in 60 seconds: MNA, DRC, copper audits & ECO diffs."
seo_title: "Hardware CI for PCBs: Automated MNA, DRC & ECO Diffs | OpenCircuit"
slug: "hardware-ci-mna-drc-copper-audits-and-eco-diffs"
date: "2026-12-24"
category: "Guide"
reading_time: "5 min read"
summary: "How to run deterministic PCB continuous integration on every pull request: nonlinear MNA assertions, copper/drill readback audits, dual-hash ECO diff summaries, and 47-file release ZIPs."
keywords: "hardware CI PCB, automated DRC CI, PCB git diff pull request, Cuttlefish CI hardware, deterministic Gerber build, OpenCircuit CLI"
cover: "cover-mcp-agents.webp"
cover_alt: "Four spring-loaded test probes contacting gold ENIG testpoints on a matte-black 4-layer PCB"
cover_caption: "Every commit runs MNA simulation, clearance DRC, copper/drill readback, and structural ECO diff."
cover_credit: "OpenCircuit editorial plate"
related: "why-circuit-boards-should-be-written-down,giving-ai-agents-a-real-physics-and-drc-loop-with-mcp"
---

<PostBrief kind="guide" audience="Hardware teams setting up automated Git & CI pipelines" prerequisites="Git | OpenCircuit CLI (v0.10.0+)">
Turn PCB reviews into fast, repeatable pull-request checks. One standalone `opencircuit-engine` binary verifies physics assertions, checks copper and Excellon drills net-by-net, posts a Markdown ECO diff, and builds deterministic release archives.
</PostBrief>

Most hardware repositories treat CI as an afterthought because desktop EDA suites require a GUI session, gigabytes of dependencies, or paid floating licenses. `opencircuit-engine` is a single static binary that runs in isolated Linux containers in milliseconds.

## What every hardware pull request should gate.

<MethodSteps title="4-gate hardware CI pipeline">
  <Step title="Simulate & check Hardware TDD assertions">
    Run `opencircuit-engine review board.oc.yaml` to compile the board, solve the nonlinear MNA operating point, and fail if any `assertions:` (`net_voltage`, `max_temp_c`, `component_current_ma`, `drc_clean`) break.
  </Step>
  <Step title="Audit copper & read back Excellon drills">
    Verify resolved pours, inter-net clearances, plated (`*.drl`) vs unplated (`*.npth.drl`) drill tools, and routed `G85` slots before allowing a fab ZIP to pass.
  </Step>
  <Step title="Generate a PR-ready structural ECO diff">
    Run `opencircuit-engine diff base.oc.yaml head.oc.yaml --markdown` to classify the PR as `IDENTICAL`, `LAYOUT_OR_METADATA_ONLY`, or `ELECTRICAL_CHANGE` using dual RFC-8785 SHA-256 hashes.
  </Step>
  <Step title="Archive deterministic manufacturing outputs">
    Export the 3-page PDF print pack, offline iBOM HTML, STEP AP214 mechanical model, and SHA-256-audited `.release.zip` as build artifacts.
  </Step>
</MethodSteps>

## Drop-in Cuttlefish CI pipeline.

<CodeTabs>
<CodeTab label="cuttlefish.yaml" lang="yaml">
version: 1
project: my-hardware-board
stages:
  - name: hardware-verify
    steps:
      - name: Run sign-off review & strict multi-board checks
        run: |
          opencircuit-engine review boards/main.oc.yaml
          opencircuit-engine diff origin-main.oc.yaml boards/main.oc.yaml --markdown > eco.md
      - name: Export factory & review artifacts
        run: |
          opencircuit-engine export boards/main.oc.yaml --format cam_zip        --out out/cam.zip
          opencircuit-engine export boards/main.oc.yaml --format print_pack_pdf --out out/printpack.pdf
          opencircuit-engine export boards/main.oc.yaml --format ibom_html      --out out/ibom.html
</CodeTab>
<CodeTab label="Local shell check" lang="sh">
# Install standalone binary (SHA-256 verified)
curl -fsSL https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.sh | sh

# Verify version & run a strict multi-board system check
opencircuit-engine --version
opencircuit-engine system verify stacked --strict
</CodeTab>
</CodeTabs>

<StatGroup>
  <Stat label="47-file Release ZIP" value="12.56" unit="ms" context="Deterministic archive + SHA256SUMS.txt P50." />
  <Stat label="52-part full DRC" value="196" unit="µs" context="Keepouts, clearances, rings, and ampacity." />
  <Stat label="Runtime deps" value="0" context="Single static binary on Linux, macOS, Windows." />
</StatGroup>

<KeyTakeaways>
  <Takeaway>A single static Rust binary makes hardware CI as fast and boring as running `cargo test`.</Takeaway>
  <Takeaway>Dual-hash ECO diffs let reviewers distinguish cosmetic layout tweaks from electrical changes in seconds.</Takeaway>
  <Takeaway>Strict preflight guards stamp `*.DO_NOT_FABRICATE.txt` if any copper or drill fault remains.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Read the full CLI & CI documentation." subtitle="Explore all 13 export formats, REST endpoints, and SDKs." href="/docs" button="Open Docs" />

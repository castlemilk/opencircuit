---
title: "Why we stopped pretending placeholder pads were ready to order."
seo_title: "Real KiCad 7 Land Patterns, Maze Autorouting & Copper Audits in Rust | OpenCircuit"
slug: "why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
date: "2026-12-24"
category: "Fabrication"
reading_time: "6 min read"
summary: "A look inside the hardest engineering upgrade before v0.10.0: replacing synthetic pads, naive routing, and unclipped pours with real KiCad 7 footprints, a clearance-aware maze router, and net-by-net copper and drill verification."
keywords: "PCB DRC copper audit, KiCad 7 footprint geometry, maze autorouter Rust, Excellon PTH NPTH drills, Gerber fabrication verification, thermal spokes copper pour"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
---

It is remarkably easy to build a circuit tool that renders a handsome 3D board screenshot. It is much harder to build one whose exported Gerbers and drill files won't come back from a fab house as an expensive paperweight.

Before tagging `v0.10.0`, we ran an honest audit of everything between a YAML board file and real FR4 copper. Four failure modes stood out—and fixing them became the centerpiece of the release.

## 1. Real pads instead of round approximations.

Early component models placed round pads at convenient grid spacing—which meant a `0603` chip resistor's pads sat 4 mm apart instead of matching a real `0603` land pattern.

We rebuilt pad geometry in `opencircuit-core::footprints` and `opencircuit-core::parts` directly against the KiCad 7 footprint library and manufacturer datasheets:

- Exact pad centers, rectangular/roundrect dimensions, corner radii, drill holes, solder mask openings, and segmented solder paste apertures for large exposed thermal pads.
- 45 catalog chip pin tables (ESP32 modules, RP2040, STM32, AVR, PIC, nRF52840, regulators, sensors, drivers) bringing **96 of 100 catalog parts** to measured fabrication geometry.
- **Explicit honesty for the remaining 4 parts:** `TPS63020DSJR`, `BH1750FVI-TR`, `2N2222A` (conflicting manufacturer lead orders), and `USB4105-GF-A` (requires slotted holes) remain visibly flagged and block fabrication export until confirmed or overridden with explicit `lands:`.

## 2. A clearance-aware maze router that names what it can't reach.

A router that draws straight lines between pins without checking neighboring pads, vias, holes, and keepouts creates invisible shorts. We replaced it with a deterministic clearance-aware maze router (`opencircuit-core::autorouter`):

- Every track, stub, and via respects the largest of the board clearance and the net's own clearance rule against other nets, drilled holes, cutouts, keepouts, and board edges.
- Fine-pitch lead-outs step down briefly to reach pads as close as `0.4 mm` before widening to the net's nominal trace width.
- Locked manual nets (`routing.locked_nets`) keep both their traces and vias verbatim.
- Whenever a connection cannot be completed cleanly, the router never fakes it—`RoutingReport.open_connections` names the exact pins and the obstacle blocking them.

## 3. Copper pours that clip instead of shorting.

Writing a ground pour as one solid `G36/G37` polygon over the entire board shorts every signal pin and mounting hole passing through it. `opencircuit-core::copper` now resolves every pour geometrically before export:

- Subtracts clearances around other nets' pads, traces, and vias, plus holes, cutouts, keepouts, and the board edge margin.
- Generates thermal relief spokes to same-net pads and honours zone priority order.
- Drops floating copper islands that reach no pad or via.

## 4. Net-by-net copper & drill readback (`audit_copper`).

Finally, we added a verifier that doesn't trust the exporter's intentions—it checks the actual output geometry:

- Confirms every drill tool diameter exists in the right file (`*.drl` for plated holes, `*.npth.drl` for unplated mounting holes), with no missing holes, no extra holes, no overlapping drills, and sufficient annular rings on plated holes.
- Verifies net connectivity and inter-net clearances across all copper layers, traces, pads, and resolved pours.
- Checks that chip supply, ground, enable, and boot pins aren't left floating.

If any copper or hole fault remains, `preflight_cam_export_strict` blocks fabrication and stamps `*.DO_NOT_FABRICATE.txt` into the archive so an unsafe ZIP can never be uploaded by accident.

You can inspect the live measured footprints and pin tables across all 100 catalog parts in the [Parts Library](/components), or watch the maze router and copper checks run live in your browser on the [front page](/).

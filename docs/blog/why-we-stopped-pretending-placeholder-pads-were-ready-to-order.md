---
title: "Why we stopped pretending placeholder pads were ready to order."
seo_title: "Real KiCad 7 Land Patterns, Maze Autorouting & Copper Audits in Rust | OpenCircuit"
slug: "why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
date: "2026-12-24"
category: "Fabrication"
reading_time: "6 min read"
summary: "A look inside the hardest engineering upgrade before v0.10.0: replacing synthetic pads, naive routing, and unclipped pours with real KiCad 7 footprints, a clearance-aware maze router, and net-by-net copper and drill verification."
keywords: "PCB DRC copper audit, KiCad 7 footprint geometry, maze autorouter Rust, Excellon PTH NPTH drills, Gerber fabrication verification, thermal spokes copper pour"
cover: "cover-fabrication-pads.webp"
cover_alt: "Six-channel sense and drive PCB in X-Ray Copper view showing bare pads, drill vias, and clearance-checked traces"
cover_caption: "X-Ray Copper view of six-channel-sense-drive.oc.yaml: real KiCad 7 land patterns, per-tool drill rings, and obstacle-aware traces."
cover_credit: "Rendered by opencircuit-engine (XrayCopper)"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
---

<PostBrief kind="deep-dive" audience="PCB layout engineers and manufacturing-focused builders" prerequisites="PCB footprints | Gerber / Excellon CAM">
Rendering a persuasive 3D circuit board is easy; generating Gerbers and drill files that survive real factory DFM is much harder. Here are the four fabrication failure modes we audited and fixed before tagging `v0.10.0`.
</PostBrief>

It is remarkably easy to build a circuit tool that renders a handsome 3D board screenshot. It is much harder to build one whose exported Gerbers and drill files won't come back from a fab house as an expensive paperweight.

Before tagging `v0.10.0`, we ran an honest audit of everything between a YAML board file and real FR4 copper. Four failure modes stood out—and fixing them became the centerpiece of the release.

## 1. Real pads instead of round approximations.

<Compare beforeTitle="Synthetic placeholder pads" afterTitle="KiCad 7 land patterns (v0.10.0)">
<Before>
- Round generic pads placed on synthetic spacing (`0603` pads sat 4 mm apart).
- Pick-and-place CPL rotations counted the opposite way from assembly house convention.
- Unknown packages silently exported placeholder pads as if they were fab-ready.
</Before>
<After>
- Exact KiCad 7 pad centers, roundrect corner radii, mask expansion, and segmented paste apertures.
- 45 catalog chip pin tables (**96/100 parts measured**); datasheet pin names like `U1.IO18` work directly.
- Unknown packages and the 4 unmeasured parts explicitly block fabrication unless overridden with `lands:`.
</After>
</Compare>

<Callout type="fault" title="4 catalog parts that still intentionally block fabrication">
`TPS63020DSJR` and `BH1750FVI-TR` (pending confirmed pad dimensions), `2N2222A` (conflicting manufacturer lead orders), and `USB4105-GF-A` (requires slotted holes) remain visibly blocked in sign-off rather than silently guessing copper geometry.
</Callout>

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

<MethodSteps title="What audit_copper verifies before CAM export">
  <Step title="Plated vs unplated drill readback">
    Confirms every drill tool diameter exists in the right file (`*.drl` for plated holes, `*.npth.drl` for unplated mounting holes), with no missing holes, extra holes, or overlapping drills.
  </Step>
  <Step title="Annular ring & clearance verification">
    Checks sufficient copper annular rings on every plated hole and measures inter-net clearances across all copper layers, pads, traces, and resolved pours.
  </Step>
  <Step title="Chip power & must-have pin guard">
    Flags any IC whose supply, ground, enable, feedback, or boot pins are left floating.
  </Step>
  <Step title="Hard fabrication block">
    If any copper or hole fault remains, `preflight_cam_export_strict` refuses to bless the board and stamps `*.DO_NOT_FABRICATE.txt` into the archive so an unsafe ZIP can never be uploaded by accident.
  </Step>
</MethodSteps>

<KeyTakeaways>
  <Takeaway>Never let a CAD exporter silently guess pad dimensions or drill sizes—explicitly block unmeasured parts.</Takeaway>
  <Takeaway>Separating PTH (`*.drl`) and NPTH (`*.npth.drl`) drills and clipping pours with thermal spokes prevents real-world board shorts.</Takeaway>
  <Takeaway>Reading exported drill and copper geometry back through `audit_copper` catches bugs before copper hits FR4.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Inspect all 100 catalog parts & footprints." subtitle="Browse measured pin tables, tolerances, and packages in the Parts Library." href="/components" button="Browse Parts Library" />

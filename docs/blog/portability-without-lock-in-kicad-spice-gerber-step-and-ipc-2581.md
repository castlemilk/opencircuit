---
title: "Portability without lock-in: 13 open formats from one pad list."
seo_title: "PCB Portability Without Lock-In: KiCad 8/9, SPICE, Gerber, STEP & IPC-2581 | OpenCircuit"
slug: "portability-without-lock-in-kicad-spice-gerber-step-and-ipc-2581"
date: "2026-12-24"
category: "Fabrication"
reading_time: "6 min read"
summary: "How OpenCircuit eliminates EDA vendor lock-in by driving 13 manufacturing, simulation, mechanical, and CAD interchange formats from one canonical pad, hole, and copper model."
keywords: "KiCad interchange, Gerber Excellon generator Rust, IPC-2581 export, STEP AP214 PCB, open source PCB portability, interactive BOM HTML, SPICE SUBCKT"
cover: "cover-portability.webp"
cover_alt: "Six-channel sense and drive PCB rendered in OpenCircuit Technical Blueprint mode on an obsidian stage"
cover_caption: "Technical blueprint view of a multi-channel board whose pads, drills, and pours compile identically to all 13 export formats."
cover_credit: "Rendered by opencircuit-engine (TechnicalBlueprint)"
related: "from-first-mna-step-to-v0-10-the-opencircuit-journey,why-we-stopped-pretending-placeholder-pads-were-ready-to-order"
---

<PostBrief kind="guide" audience="PCB designers, manufacturing engineers, and CI pipeline builders" prerequisites="Gerber / Excellon basics | KiCad or SPICE familiarity">
OpenCircuit is designed so you can leave at any time with every file another tool expects. Every exporter reads from one unified pad, hole, and copper list so 3D previews, KiCad round-trips, SPICE decks, and factory CAM packs never disagree.
</PostBrief>

Engineers hesitate to try a new EDA tool for one completely rational reason: **what happens if I need to hand this board to a colleague on KiCad, send a mechanical model to SolidWorks, verify an analog stage in ngspice, or switch tools a year from now?**

<PullQuote>
If an EDA tool traps your work inside a proprietary format, it isn't a tool—it's a landlord.
</PullQuote>

## One list of pads, holes, and copper.

Early in OpenCircuit's development, different exporters calculated pad coordinates, rotations, and drill sizes slightly differently. A footprint looked aligned in 3D, rotated the wrong way in pick-and-place CPL, and had a generic `0.90 mm` drill in Excellon.

In `v0.10.0`, **every exporter reads from one unified physical model** (`opencircuit-core::pads`, `opencircuit-core::footprints`, `opencircuit-core::copper`):

- Pad shapes, corner radii, solder mask expansion, and segmented paste apertures come from one KiCad-7-aligned land pattern table.
- Plated (`*.drl`) and unplated (`*.npth.drl`) drills share exact per-tool diameters across Excellon, IPC-2581, KiCad, and `audit_copper`.
- Copper pours are geometrically resolved—clipped against clearances, cutouts, holes, and keepouts with thermal spokes—before any exporter touches them.

## All 13 formats out of the box.

Whether you click **Make** in the studio, call `POST /api/v1/export`, invoke `export_fabrication` over MCP, or run `opencircuit-engine export` in CI, you get the exact same 13 outputs:

| Category | Formats | Why it matters |
| --- | --- | --- |
| **Fabrication & Assembly** | RS-274X Gerber + split PTH/NPTH Excellon ZIP, IPC-2581 Rev B XML, Pick-and-Place CPL, BOM CSV | Upload straight to JLCPCB, OSH Park, PCBWay, or inspect in any Gerber viewer. |
| **Interactive & Printable Docs** | 3-page zero-dependency ISO-32000 PDF Print Pack, standalone offline Interactive HTML BOM (`ibom.html`), ISO-7200 Schematic & Assembly SVGs | Review schematics, solder boards on the bench with clickable part highlighting, and archive immutable PDFs with SHA-256 provenance. |
| **Bidirectional CAD** | KiCad 8/9 `.kicad_sch` + `.kicad_pcb` (import & export), Altium ASCII `.PcbDoc` import | Round-trip zones, inner-layer traces, real pad numbers, mounting holes, and testpoints with KiCad. |
| **Simulation & Mechanical** | SPICE `.cir` & hierarchical `.SUBCKT` (import & export), multi-board `.system.cir`, ISO-10303-21 STEP AP214 `.step` | Cross-check analog physics in ngspice and check enclosure clearances in FreeCAD, Fusion, or SolidWorks. |
| **Machine Provenance** | RFC-8785 Canonical v2 JSON (`canonical_v2`), 47-file multi-board `.release.zip` + `SHA256SUMS.txt` | Deterministic build artifacts and tamper-evident sign-off archives. |

## Export from CLI, REST, or SDK in one line.

<CodeTabs>
<CodeTab label="CLI" lang="sh">
opencircuit-engine export board.oc.yaml --format print_pack_pdf --out board.printpack.pdf
opencircuit-engine export board.oc.yaml --format ibom_html      --out board.ibom.html
opencircuit-engine export board.oc.yaml --format kicad_pcb      --out board.kicad_pcb
opencircuit-engine export board.oc.yaml --format cam_zip        --out board.cam.zip
</CodeTab>
<CodeTab label="REST API" lang="sh">
curl -sS -X POST http://127.0.0.1:8080/api/v1/export \
  -H 'Content-Type: application/json' \
  -d '{"preset":"mosfet_led_driver","format":"print_pack_pdf"}' \
  --output mosfet_led_driver.printpack.pdf
</CodeTab>
<CodeTab label="Python SDK" lang="python">
from opencircuit import OpenCircuitClient

client = OpenCircuitClient("http://127.0.0.1:8080")
pdf = client.export_artifact(preset="mosfet_led_driver", fmt="print_pack_pdf")
open("mosfet_led_driver.printpack.pdf", "wb").write(pdf.bytes)
print("SHA-256:", pdf.sha256)
</CodeTab>
</CodeTabs>

<Callout type="tip" title="Zero runtime dependencies across OSes">
Because `opencircuit-engine`, `opencircuit-desktop`, and `opencircuit-server` ship as standalone binaries (`CGO_ENABLED=0` for Go, `rustls` for Rust) across macOS ARM64/x64, Linux x64/ARM64, and Windows x64, the exact same export script runs identically on your laptop and inside isolated Linux CI containers.
</Callout>

<KeyTakeaways>
  <Takeaway>Driving all 13 formats from one pad/hole/copper list eliminates silent discrepancies between 3D view, CPL, KiCad, and Gerbers.</Takeaway>
  <Takeaway>Bidirectional KiCad 8/9 and SPICE `.SUBCKT` support lets teams adopt OpenCircuit incrementally alongside existing workflows.</Takeaway>
  <Takeaway>Every export carries deterministic SHA-256 provenance and runs identically in CLI, REST, MCP, Studio, and SDKs.</Takeaway>
</KeyTakeaways>

<StudioCTA title="Inspect Gerbers & drills right in the browser." subtitle="Open the built-in 2D Gerber/Excellon viewer with Shift+Click mm/mil calipers." href="/docs#layout-drc-cam" button="Read export docs" />

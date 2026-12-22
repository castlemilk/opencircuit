# EDA backlog: make edits survive the trip to the board

**Baseline:** [`f233079`](https://github.com/castlemilk/opencircuit/tree/f2330792616fc45b94851d9f0d2498de87f2e95e). All line references below are to that revision. Bare Rust filenames are in [`crates/opencircuit-core/src`](../../crates/opencircuit-core/src). These are proposed gates, not a claim of production parity.

**First end-to-end target:** open a small two-layer sensor design, change a resistor's reference and value, and generate a reviewable revision. The part still owns the same pads, unrelated copper is untouched, and only the intended BOM line changes. Reassign a pin to create a short: the editor must locate it and refuse release. A successful import or convincing render alone is not a pass.

## What to fix first

| ID | Priority / depends on | Work and evidence at baseline | Exit test |
|---|---|---|---|
| EDA-01 | P0 / none | **Quarantine unsafe fabrication output.** `cam.rs:93–99,131–136,188–199,419–467` selects all non-bottom traces for top artwork, draws a solid GND rectangle and always packages two copper files. `web/app.js:735–743,1517–1532` offers ZIP and individual downloads. | Exercise ZIP, individual layers and public library paths. A four-layer board with one inner-only track must never present it as top copper. A GND fill crossing an unrelated pad cannot be released. Unsupported cases must show a blocking reason, never an empty or plausible-looking valid file. Keep preview distinct from release. |
| EDA-02 | P0 / none | **Stop silently changing nets on import.** `kicad.rs:124–163,340–362` guesses device kind and assigns only connected pads in file order. | Start with the [numbered-pad fixture](#reproduce-the-pad-check). Then cover a repeated pad number, an unsupported device, an LED with reversed A/K numbering and a package with an exposed pad. Require explicit pin maps or an unresolved diagnostic. Preserve original net names: `/A/B` and `A_B` must not collapse. No inferred source voltage or model may enter simulation unmarked. |
| EDA-03 | P0 / none | **Give design objects durable identity.** `model.rs:351–456,481–544` connects endpoints via `component.pin` strings. `web/app.js:1678–1685` draws copper as schematic wiring. | Separate instance ID, sheet path, display reference, symbol terminal, physical pad and net ID. Rename R1 to R17, move only the symbol, save and reopen: compare terminal graph, footprint location, IDs and copper. Duplicate references or ambiguous endpoints must fail validation. |
| EDA-04 | P0 / 03 | **Make native save/reopen lossless.** YAML v1 has no authored traces/vias (`yaml_ir.rs:19–55,326`). Proto reconstruction sets the pour flag false (`proto_conv.rs:408–423`); the engine autoroutes an empty inline board (`opencircuit-engine/src/main.rs:87–97`). | Version a native project snapshot with units, schema, libraries and constraints. Treat YAML v1 as a generation recipe. Round-trip manual routes, deliberately unrouted nets, pours, rotation, custom widths and vias in native and API flows without implicit rerouting. Reject unsupported versions without overwriting the original. Require deterministic second save and migration fixtures. |
| EDA-05 | P0 / 03 | **Pin the device library.** `library.rs:127–172` produces default pins; `cam.rs:37–55,152–167` flashes generic circles by package. | Add versioned symbol units, electrical pin types, pin-to-pad maps, side/layer, exact local pad shape, mask/paste, holes, origin, 3D and simulation model references. Edit one footprint locally; show the affected instances and pad delta, then cancel or apply explicitly. Old projects must reopen offline without adopting new geometry. |
| EDA-06 | P0 / 03, 05 | **Model the actual board.** `kicad.rs:218–225,268–284,377–381,408–416` derives a bounding box, clamps size, forces four layers, flattens internal routing, replaces any zone with GND and may autoroute during import. | Represent closed outline contours, cutouts, arcs, layer order, blind/through spans, explicit plated/non-plated holes and net-specific zones. Preserve a 20 × 15 mm two-layer board, an L-shaped outline and an unconnected inner-layer test net, or report the unsupported features before committing an import. No geometry synthesis in edit mode. |
| EDA-07 | P0 / 05, 06 | **Check real copper, not just net labels.** `drc.rs:91–161` checks courtyards, edge/mount proximity and width, not conductive continuity or track spacing. | Resolve ordered rules by board, layer and net class. Extract connected copper islands including pads, vias and filled zones; compare to intended nets. Flag opens, shorts, wrong layer spans, keepouts, annular ring, drill, mask and edge violations with object IDs, location and measured vs required values. Confirm interactive and batch results agree. Test each limit at minus one, equal and plus one geometry unit. |
| EDA-08 | P0 / 01, 06, 07 | **Emit only designed geometry.** `cam.rs:350–392,437` drills every via at 0.300 mm and adds four holes; `drc.rs:114–144` also assumes mounts. | Generate copper by exact layer, clear and thermally connect zone polygons using the same geometry as DRC, and group drill tools by diameter and plating. Two specified vias of 0.35 and 0.60 mm must yield two tool sizes and two hits with no mounts. Add one NPTH slot; require a separate, independently parsed result or explicit refusal. Compare contour, aperture and drill coordinates against the design, not file count. |

## Become a usable editor

| ID | Priority / depends on | Work | Exit test |
|---|---|---|---|
| EDA-09 | P1 / 03–05 | **Independent schematic capture and ERC.** Build on existing pin wiring. `opencircuit-wasm/src/lib.rs:643–690` changes the two named terminals and rebuilds copper; `drc.rs:45–89` checks ground, floating pins and single-end nets. | Create and edit symbols, wires, labels, junctions, no-connect marks, buses, sheet ports and repeated sheets. Crossing without a junction stays distinct; explicitly joining two populated nets previews all affected pins. Detect incompatible drivers and undriven required inputs. Reject contradictory no-connect markers. Cross-probe each issue in schematic, board and simulation by ID. |
| EDA-10 | P1 / 04, 06, 09 | **Preview schematic-to-board changes before applying.** | Give additions, deletions, pin swaps and footprint changes an inspectable change set. Reannotation updates labels without moving copper. Changing a pin mapping marks affected copper stale until reviewed. Cancel, undo and replay a change; applying twice makes no further edits. Never accept an out-of-date change set. |
| EDA-11 | P1 / 07, 10 | **Interactive layout without destroying work.** `autorouter.rs:6–10,38–45,87–97` clears all tracks/vias, chooses layer by net name and offsets ground vias. | Drag, rotate, flip, lock and align footprints. Route on selected layers with snapping, via insertion, obstacle avoidance and a visible ratsnest. Preserve locked/manual routes when another net changes. A blocked corridor must stay unrouted with an explanation; no disconnected via or crossing may be counted as complete. Undo restores the exact prior board. |
| EDA-12 | P1 / 08, 10, 11 | **Release one auditable revision.** `export.rs:27–82` uses estimated prices; `cam.rs:399–415` records every part as top placement. | Generate Gerber layers, drills, BOM, pick-and-place, assembly drawing and rule reports from one immutable revision. Declare origin, units, rotation and bottom-side convention. Exclude virtual parts and declared do-not-populate parts from fitted quantities and placements, not from copper. Parse every artifact independently. Check board, variant, hashes, tool versions and exclusions in a manifest. Any post-check edit invalidates release. |
| EDA-13 | P1 / 04, 10 | **History and concurrent review.** WASM stores 40 undo snapshots; engine updates insert into an in-memory map without comparing the stored revision (`opencircuit-wasm/src/lib.rs:1033–1037`, `opencircuit-engine/src/main.rs:68–84,190–216`). | Persist checkpoints, crash recovery and semantic revision diffs. Two clients edit the same pin: reject the stale write and show both versions. Independent changes merge only after revalidation. Preserve comments anchored to IDs through renames; restore a released revision and reproduce its outputs. |
| EDA-14 | P2 / 07, 11 | **Advanced routing and mechanical handoff.** | Qualify push-and-shove, pair gap/skew and length tuning against stackup-dependent constraints, then add STEP exchange. A constrained pair must meet declared limits or provide a located failure, never move locked objects, and survive save/reopen. Independently check mechanical outline, cutouts, connectors and board-side orientation. Do not infer signal-integrity certification from geometric checks. |

## Migration is a separate release gate

| ID | Priority / depends on | Scope | Acceptance |
|---|---|---|---|
| EDA-15 | P1 / 02, 04–07, 09 | KiCad migration, one declared version and direction at a time. Start with the existing board reader; add schematic, linked footprints and rules. | For each supported version, compare against independently exported source netlists, layer/pad geometry and known DRC results. Include unrouted and partial boards. Publish a loss report before committing; preserve source bytes. Never imply editable round-trip support from a read-only preview. |
| EDA-16 | P1 / 04–07, 09, 10 | Legacy EAGLE XML migration: linked `.sch`, `.brd` and `.lbr` with gate → pin → pad maps, devices, variants, named signals and classes. | Open a self-authored linked project; compare source and imported terminal graphs and board placement. Missing libraries, conflicting links, unsupported rules, scripts and pre-XML binaries must be identified, never silently skipped or executed. Reannotate and run the change-set test. This does not claim Fusion cloud compatibility. |
| EDA-17 | P2 / 10, 12, 13, 15 | Altium workflow qualification. Begin with owner-authorized neutral exports for verification; assess native project, schematic, PCB and library formats separately by version. | Compare connectivity, parts, rules, variant population, placements and release geometry. Record what cannot be recovered, particularly hierarchy and constraints. Promote each source format only after editable project tests; Gerber, BOM and netlists alone cannot recreate an editable design. No native binary support is implied. |

**How to demonstrate readiness.** P0 protects existing designs; it does not authorize fabrication. For P1 use a self-authored 3.3 V sensor breakout with J1, U1, C1, two pull-ups and four nets (3V3, GND, SDA, SCL). Verify the same project in browser, desktop and headless runs. Preserve one known-good reference and inject one defect per case: a swapped pad, open via, foreign-net bridge, changed library revision and stale update. Archive machine-readable differences, not just screenshots. Require a separate independent CAM review before any physical pilot. Add a four-layer controller fixture and repeated-sheet case before claiming broader professional coverage.

## Reproduce the pad check

The numbered-pad regression belongs to a **separate candidate**, not this roadmap. To recreate the test, use two 0805 resistors on the front of a two-layer 50 × 35 mm test board. Set R1 to 0° and list pad 2 (SENSE) **before** pad 1 (VCC) in the file. Rotate R2 by 180°, leave pad 1 disconnected and connect pad 2 to SENSE. Route SENSE between the two pads numbered 2. This is a connectivity test, not a circuit to manufacture.

Independently export IPC-D-356 from that source and compare the four electrical terminals with the imported graph. KiCad CLI 10.0.8 on the separate reference fixture reported **R1.1 = VCC, R1.2 = SENSE, R2.1 = N/C, R2.2 = SENSE**. The baseline importer test (`lib.rs:176–186`) checks counts, not these assignments. Repeat with conflicting assignments to one pad number and require a diagnostic. This limited check does not verify physical pad geometry, named devices or fabrication readiness.

## Reproduce the baseline sample audit

For contrast, the embedded `sample_kicad_pcb()` at the audited revision is a useful **negative** control. KiCad 10.0.8 on the input itself, before import, reported 14 errors (six invalid padstacks, six drill violations, one short and one mask bridge), 22 warnings and six additional unconnected items. These are not measurements of OpenCircuit's own DRC. From the repository root with KiCad CLI, Python 3 and the baseline Git object available:

```sh
work=$(mktemp -d)
git show f2330792616fc45b94851d9f0d2498de87f2e95e:crates/opencircuit-core/src/kicad.rs > "$work/base.rs"
python3 - "$work" <<'PY'
from pathlib import Path
from hashlib import sha256
import sys
folder = Path(sys.argv[1])
data = (folder / 'base.rs').read_bytes().split(b'r#"(kicad_pcb', 1)[1].split(b'"#', 1)[0]
board = b'(kicad_pcb' + data
assert sha256(board).hexdigest() == 'f3e22951ca293624427ccda946b0a1cc9f1b61fcd4ce20332025314f1661c4b1'
(folder / 'sample.kicad_pcb').write_bytes(board)
PY
kicad-cli pcb drc --format json -o "$work/sample.json" "$work/sample.kicad_pcb"
python3 - "$work/sample.json" <<'PY'
import collections, json, sys
with open(sys.argv[1]) as source:
    report = json.load(source)
for key in ('violations', 'unconnected_items'):
    print(key, collections.Counter((v['severity'], v['type']) for v in report[key]))
PY
```

## Why these gates

- Autodesk treats [schematic, board and libraries as a migration set](https://www.autodesk.com/support/download-install/troubleshoot/issues/howto-guide-eagle-schematics-to-autodesk-fusion-electronics). Its [EAGLE format note](https://www.autodesk.com/support/technical/article/caas/tsarticles/ts/mUNCp0xBxwO1rJ9L5DOhL.html) distinguishes XML from earlier binaries; [Fusion design documents](https://help.autodesk.com/cloudhelp/ENU/Fusion-ECAD/files/ECD-DESIGNS-DOCS-CPT.htm) coordinate schematic and board representations.
- Altium documents [identifier-based synchronization](https://www.altium.com/documentation/altium-designer/sch-pcb/keeping-synchronized), [schematic validation](https://www.altium.com/documentation/altium-designer/schematic/design-validation), [online and batch DRC](https://www.altium.com/documentation/altium-designer/pcb/drc/setting-up-running), [rule-driven routing](https://www.altium.com/documentation/altium-designer/pcb/routing), [revision comparison](https://www.altium.com/documentation/altium-designer/using-external-version-control) and [validated release outputs](https://www.altium.com/documentation/altium-designer/preparing-for-manufacture/design-release). Those are workflow comparisons, not a file-format specification.
- KiCad's [board](https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/), [pad](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) and [schematic](https://dev-docs.kicad.org/en/file-formats/sexpr-schematic/) documentation guide the independent [CLI](https://docs.kicad.org/10.0/en/cli/cli.html) checks. Pin a published [Ucamco Gerber specification and test set](https://www.ucamco.com/en/guest/downloads/gerber-format) for CAM validation.

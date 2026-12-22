# OpenCircuit adoption backlog

The first goal is **one trustworthy design revision**, not a claim of feature parity. Starting from a small two-layer sensor board, prove that an edit survives save/reopen, updates the right pads, changes the expected measurements and yields independently checkable outputs. Make an intentional mistake in the same design and prove that release stops.

The audit starts at [f233079](https://github.com/castlemilk/opencircuit/commit/f2330792616fc45b94851d9f0d2498de87f2e95e). The two work lists record what was present **before** the candidate changes below, with source locations, dependencies, acceptance tests and external references.

- [Design, board layout, manufacture and migration](eda.md): EDA-01 to EDA-17.
- [Simulation, models and measurements](simulation.md): SIM-01 to SIM-07.

### Changes since the audit

The guard was rebased on [7bcb15c](https://github.com/castlemilk/opencircuit/commit/7bcb15c868407d6e2b8aea2632fa9e006b4cc594). These are now **qualification tasks**, not requests to rebuild features already present:

- **EDA-07, EDA-11 and EDA-14:** [configurable rules](../../crates/opencircuit-core/src/drc.rs) now cover top-side trace-to-pad separation and selected manufacturing checks. [Routing](../../crates/opencircuit-core/src/routing.rs) includes pair, meander and pad-detour operations. Check the resulting connectivity and clearances on every layer, including track crossings and locked routes.
- **EDA-09 and EDA-10:** [reusable blocks](../../crates/opencircuit-core/src/hierarchy.rs) instantiate prefixed parts and nets. Verify persistent sheet identity, parent-to-instance changes and reviewable board updates; stamping copies alone does not establish those properties.
- **SIM-04:** the [SPICE importer](../../crates/opencircuit-core/src/spice_import.rs) parses selected model parameters. Its subcircuit fallback infers a device from the name, not the contained network. Require verified pin and model equivalence or an explicit unsupported result. The deck exporter is a separate path.

## Delivery order

| Stage | Work | Evidence to move forward |
|---|---|---|
| Stop silent errors first (P0) | EDA-01, EDA-02 and SIM-01–03 | Block incomplete artwork, exercise pad identity, compare analytic circuit responses and report the requested vs actual analysis range. A blocked or shortened run is never scored as a pass. |
| Preserve the design (P0) | EDA-03–08 | Stable identities, lossless projects, explicit device geometry, stackups and real electrical connectivity. Compare finished artwork and drills against that same design. |
| Complete one workflow (P1) | EDA-09–13, SIM-04–06 | Edit a schematic, inspect and apply the board changes, route without losing manual work, rerun a saved measurement and review an immutable revision with assembly outputs. |
| Migrate a real project (P1) | EDA-15–16 | Import linked KiCad or legacy EAGLE files, surface unsupported content and repeat the workflow test. A rendering is not an editable migration. |
| Qualify more demanding work (P2) | EDA-14, EDA-17 and SIM-07 | Separate advanced-routing, enclosure, mixed-signal and Altium-format tests. Track each source version and supported direction independently. |

Use the IDs in linked issues and changes. For each result, record the revision, fixture provenance, command, expected result, actual result, remaining exclusions and next decision. Run independent checks on self-authored or appropriately licensed samples. Keep restricted customer designs and model files outside the repository.

## First change: protect CAM downloads

At baseline a four-layer test board with **one Inner1 trace, no parts and no vias** produced a nine-file ZIP. The top Gerber contained the inner trace. The drill file added four 2.5 mm corner holes. All 14 original Rust core and simulator tests nevertheless passed.

This candidate addresses EDA-01 and part of EDA-08:

- A package or ZIP requires a two-layer board with no inner traces and no unresolved GND pour. Unsupported designs return a reason instead of a partial file set. A single-layer plot selects only the requested layer; inspecting one plot does not validate a stackup.
- The Excellon file groups vias by the specified drill diameter. It rejects unrepresentable or invalid drill sizes, including holes that consume the plotted pad. It adds no decorative mounting holes. Through-hole leads still assume 0.900 mm and pad shapes remain approximate.
- **All eight built-in four-layer presets and the current KiCad preview importer are intentionally blocked from CAM download.** They remain available for inspection. The independent BOM, OBJ and simulation paths remain accessible; this does not qualify their accuracy.
- Rust API change: `generate_cam_package`, `build_fab_zip_bytes`, `export_gerber_copper` and `export_excellon_drill` now return `Result<_, CamError>`. Propagate the error or present the reason. Do not substitute an empty archive. Browser WASM exposes failures as exceptions, handled inside the CAM panel.

This is **not fabrication approval**. The renderer and proximity checks still assume decorative mounts. The board importer can still simplify geometry and infer components. Full DRC, explicit via spans, footprint-specific plating and pad geometry, cutouts, zone clearance and independent CAM readback remain open. Do not change a real board's layer count just to enable a download.

### Recheck the guard

```sh
cargo test --locked --manifest-path crates/Cargo.toml -p opencircuit-core -p opencircuit-sim
cargo check --locked --manifest-path crates/Cargo.toml --target wasm32-unknown-unknown -p opencircuit-wasm
node --check web/app.js
```

Rebuild the bindings with `task web:build` before running `task web`. In **Fab & BOM**, a preset must explain the four-layer block, hide individual CAM downloads and disable ZIP. Download BOM and OBJ separately. For a disposable **two-layer** control, use a separate YAML recipe with `board.layers: 2`, no pour and no inner traces. Inspect a layer, open the ZIP independently, then enable the GND preview. Confirm that the old files and plot disappear and ZIP is disabled. Turning the preview off restores the two-layer file list; returning to a preset blocks it again.

**Next manufacturing gate:** implement explicit layer order and spans (EDA-06), validate physical connectivity (EDA-07), then independently read back the EDA-08 fixture. Include one net exclusive to each internal layer, different via diameters, a non-plated opening, a cutout and a pour beside an unrelated pad. Re-enable each stackup only when the reconstructed geometry, drill hits and net connectivity match.

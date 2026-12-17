# Simulation: prove the result before extending the solver

Baseline: [f233079](https://github.com/castlemilk/opencircuit/tree/f2330792616fc45b94851d9f0d2498de87f2e95e). These are proposed acceptance gates, not a declaration of SPICE compatibility. The first useful handoff is a low-voltage circuit another person can open, probe, export and independently reproduce.

## What already works, and where it breaks

- [Native simulator](../../crates/opencircuit-sim/src/lib.rs): all seven existing tests passed on Linux x86-64 with the locked dependencies. The Rust solver already runs DC, transient and AC. The [analysis module](../../crates/opencircuit-sim/src/analysis.rs) also runs single-parameter DC sweeps and seeded DC Monte Carlo. The [web UI](../../web/app.js) calls these through WASM; the [batch protocol](../../proto/opencircuit/v1/simulation.proto) exposes three modes, not the full set of web analyses.
- **Range mismatch:** on `dual_rc_cascade`, a 100–200 Hz sweep returned 100–1,000 Hz; a 3 ms transient at 1 µs ended at 2 ms. Both returned empty warning lists. [AC](../../crates/opencircuit-sim/src/ac.rs) enforces at least a decade; the batch path caps steps at 2,000 and checks warnings only on the last transient frame. [Solver](../../crates/opencircuit-sim/src/solver.rs) iteration limits are clamped to 80–160 even though the default request is 40.
- **Export mismatch:** ngspice 44.2 rejected **all eight** untouched [preset](../../crates/opencircuit-core/src/presets.rs) decks from the [exporter](../../crates/opencircuit-core/src/export.rs). Three first failed on `CLK1` (a C prefix denotes a capacitor), two on undefined `LM358_OC`, three on undefined diode/LED models. These are first errors, not independent root-cause counts. The exporter also substitutes comments for switches and logic. Parsing a deck is not evidence of equivalent behavior.

<details>
<summary>Reproduce the baseline (Rust, protoc, ngspice 44.2)</summary>

From a checkout containing the audited commit, run this disposable example. This exercises the public API directly and runs only the stock presets. Use only the audited revision below, not an unreviewed input.

```sh
(
set -eu
tmp=$(mktemp -d)
git archive f2330792616fc45b94851d9f0d2498de87f2e95e crates proto | tar -x -C "$tmp"
cd "$tmp/crates"
mkdir -p opencircuit-sim/examples
cat > opencircuit-sim/examples/probe.rs <<'EOF'
use opencircuit_core::*;
use opencircuit_sim::run_simulation;
fn main() {
    for p in list_presets() {
        let c = load_preset(p.id).unwrap();
        std::fs::write(format!("{}.cir", p.id), export_spice_netlist(&c)).unwrap();
    }
    let c = load_preset("dual_rc_cascade").unwrap();
    for mode in [AnalysisMode::AcSweep, AnalysisMode::Transient] {
        let r = run_simulation(&c, &SimulationConfig {
            mode, ac_start_hz: 100., ac_stop_hz: 200.,
            time_step_s: 1e-6, duration_s: 0.003, ..Default::default()
        });
        println!("last Hz: {:?}, last s: {:?}, warnings: {:?}",
            r.ac_sweep.last().map(|p| p.frequency_hz),
            r.frames.last().map(|f| f.time_s), r.warnings);
    }
}
EOF
echo "Probe files: $PWD"
cargo test --locked -p opencircuit-sim
cargo run --quiet --locked -p opencircuit-sim --example probe
for deck in *.cir; do
  if ngspice -n -b -r "$deck.raw" "$deck" >"$deck.log" 2>&1; then
    echo "$deck: ran; verify numeric results separately"
  else
    echo "$deck: failed; see $PWD/$deck.log"
  fi
done
)
```

</details>

## Implementation order

**P0 · SIM-01 — Put physical reference cases in CI.** No dependency. Assert these against analytic expressions via YAML → batch API, with thermal and optional parasitic effects off. Keep an independently authored ngspice deck for comparison, not a golden file made by the exporter. Record solver/version, configuration, model hashes, units and tolerances. Reject a missing, non-finite or non-converged point before comparing values.

| Fixture | Expected value | Proposed absolute tolerance |
| --- | --- | --- |
| 3.3 V divider, 1 kΩ above 2 kΩ | 2.200000 V | 5 µV |
| 3.3 V sensor, 10 kΩ above 10 kΩ loaded by 100 kΩ | 1.571429 V; input current equals both branch currents combined | 5 µV; 1 nA imbalance |
| 1 kΩ, 1 µF low-pass, 1 V AC | At 159.154943 Hz: −3.010300 dB, −45°. Check all 21 points from 0.1× to 10× the pole | 0.001 dB, 0.001° |
| Same RC, zero initial state, 1 V peak sine at pole | For x = t/(1 ms), output = (sin x − cos x + exp(−x))/2 V. Sample every 2.5 µs through 4 ms | 1 mV at all 1,601 samples including t=0 |

**P0 · SIM-02 — Make incomplete results visible.** Start alongside SIM-01. Preserve valid sweep endpoints. For the cases above, return the requested span or identify the actual span, limit and remedy. Test reversed, zero, non-finite and sub-Hz inputs plus both sides of each cap. Distinguish floating topology, singular systems, failed iterations and thermal alarms; include the first affected time/frequency and affected net or device where known. Reject missing pins rather than treating them as ground. Exclude invalid points from summaries and show gaps, not interpolated success, in plots. Verify via batch API, streaming API and web UI.

**P0 · SIM-03 — Make exported circuits usable or explicitly unsupported.** Depends on SIM-01. Generate deterministic, device-correct identifiers, map grounds and retain source offsets, waveform timing and requested analysis. Resolve every referenced model, or return an actionable per-component diagnostic before download. Never silently omit active elements or substitute arbitrary vendor behavior. Run all eight exports through preflight: each must either simulate against reviewed reference measurements or block with named reasons. Track runnable and blocked counts separately; **eight blocked is not parity**. Require eight validated decks for the full preset claim.

**P1 · SIM-04 — Bind models to symbols.** Depends on SIM-03. Publish and test the supported subset of `.MODEL` and `.SUBCKT`. Preview explicit pin order, units, dependencies and unsupported directives. Distinguish YAML SI `M` (mega) from SPICE `M` (milli; `Meg` means mega). Test reversed diode pins, subcircuit parameter overrides, duplicate names and missing files. Do not execute deck control commands at import. Keep source URL, version, digest and redistribution terms per model. Test with original or explicitly licensed fixtures; restricted models remain local references. Simulator licensing does not grant vendor library rights.

**P1 · SIM-05 — Qualify biased small-signal analysis.** Depends on SIM-01, SIM-02 and SIM-04. Today AC excites the first source and all non-DC sources, uses a fixed 25 Ω diode approximation and skips several active device classes. Separate bias from selectable AC magnitude/phase; linearize at a converged operating point. Use a two-source amplifier and two diode bias points; reordering sources must not change gain. Require a diagnostic for unsupported devices, not a plausible partial curve.

**P1 · SIM-06 — Save and replay a measurement.** Depends on SIM-02. Replace the web-only random seed choice with a recorded, editable seed. Store probes, circuit revision, stimulus, solver settings, trial population, corner definitions and failures. Expose the same run in the UI and API. Export unit-labelled data and compare cursor values, rise time and bandwidth after reopening. Reproduce a seeded run twice; vary the seed to verify sensitivity. Show failed trials in the denominator. Add temperature and parameter sweeps across transient/AC before yield claims.

**P2 · SIM-07 — Qualify larger and mixed-signal designs.** Depends on SIM-05 and SIM-06. Build a matrix for analog/digital threshold crossings, event timing, feedback settling, energy balance and thermal response. Repeat with halved steps and declared error budgets. Measure wall time, peak memory, cancellation and UI responsiveness on increasing RC ladders before selecting a sparse solver. Track noise, pole-zero and frequency-domain extensions separately; none is implied by an AC plot.

## Comparison basis

- [Autodesk's EAGLE transition](https://www.autodesk.com/support/technical/article/caas/sfdcarticles/sfdcarticles/Autodesk-EAGLE-Announcement-Next-steps-and-FAQ.html) makes EAGLE a migration target. [Fusion Electronics](https://help.autodesk.com/cloudhelp/ENU/Fusion-ECAD/files/ECAD-SIM-SPICE-TSK.htm) is the current reference for model mapping, operating point, DC/AC sweeps, transient analysis and plots.
- [Altium MixedSim setup](https://www.altium.com/documentation/altium-designer/circuit-simulation/configuring-running) and [results](https://www.altium.com/documentation/altium-designer/circuit-simulation/results) establish the higher bar: explicit stimulus, sweeps, statistical runs and measurements across passes.
- [KiCad's simulation model editor](https://docs.kicad.org/10.0/en/eeschema/eeschema.html) demonstrates symbol-to-model pin mapping. Use the [ngspice manual](https://ngspice.sourceforge.io/docs.html) for the comparison dialect and its [licensing FAQ](https://ngspice.sourceforge.io/faq.html) for the engine, not third-party models.

---
title: "Mixed-signal co-simulation and SPICE accuracy in Rust."
seo_title: "Mixed-Signal Co-Simulation & SPICE Accuracy | OpenCircuit"
slug: "mixed-signal-co-simulation-and-spice-accuracy-in-rust"
date: "2026-12-24"
category: "Guide"
reading_time: "7 min read"
summary: "How opencircuit-sim runs nonlinear MNA alongside discrete bridges[] with Schmitt hysteresis and integer sample periods—and verifies RC, Bode, and Shockley diode physics in CI."
keywords: "Rust MNA circuit simulator, mixed signal co-simulation, Schmitt trigger hysteresis bridge, SPICE accuracy verification, Shockley diode Newton-Raphson, OpenCircuit simulator"
cover: "cover-mixed-signal-scope.webp"
cover_alt: "Minimal dark studio macro of micro-probes on copper and brass PCB traces with crisp oscilloscope reflections"
cover_caption: "Analog MNA matrices and discrete digital domains meet across explicit, deterministic bridges[]."
cover_credit: "OpenCircuit Studio Visual"
related: "hardware-ci-mna-drc-copper-audits-and-eco-diffs,opencircuit-v0-11-100-measured-parts-g85-slots-and-studio-parity"
---

<PostBrief kind="deep-dive" audience="Analog, mixed-signal, and embedded systems engineers" prerequisites="Basic circuit theory (KCL/KVL, RC time constants) | OpenCircuit v0.11.0">
Real boards mix analog filters, nonlinear semiconductors, and sampled digital logic on the same copper. Here is how `opencircuit-sim` solves both domains deterministically in Rust—and proves its accuracy against analytical physics on every commit.
</PostBrief>

Most browser circuit toys pick one extreme: either purely idealized digital logic gates or a single-step linear solver that breaks as soon as you add a diode, a switching MOSFET, or a microcontroller threshold.

`opencircuit-sim` is built around a **Modified Nodal Analysis (MNA)** matrix solver with **Newton-Raphson nonlinear iteration** for diodes, LEDs, BJTs, and MOSFETs—paired with first-class **`domains:`** and **`bridges:`** for deterministic mixed-signal co-simulation.

<StatGroup>
  <Stat label="DC Thevenin err" value="< 0.5" unit="mV" context="Loaded resistor divider" />
  <Stat label="RC step @ 1τ" value="63.2%" unit="±0.8%" context="Matches 1 - e^(-1)" />
  <Stat label="Bode corner" value="-3.01" unit="dB" context="-20 dB/dec rolloff" />
  <Stat label="Bridge clock" value="ns" unit="integer" context="Zero float time drift" />
</StatGroup>

## Declaring analog and digital domains in one file.

Instead of bolting a separate Verilog simulator onto an analog netlist with brittle glue scripts, `opencircuit: v1` lets you declare timing domains and explicit analog↔digital boundary bridges right inside `.oc.yaml`:

<CodeTabs>
<CodeTab label="YAML (domains & bridges)" lang="yaml">
```yaml
domains:
  analog_core:
    kind: analog
    max_step_ns: 1000
  mcu_logic:
    kind: digital
    sample_period_ns: 100000

bridges:
  - id: BR_ADC
    kind: schmitt_comparator
    analog_net: V_SENSE
    digital_net: DIG_TRIG
    v_high: 2.2
    v_low: 1.1
    sample_period_ns: 100000

  - id: BR_DAC
    kind: dac_driver
    digital_net: DIG_TRIG
    analog_net: V_OUT
    v_high: 3.3
    v_low: 0.0
    r_out_ohms: 50.0
```
</CodeTab>
<CodeTab label="CLI Verification" lang="bash">
```bash
# Run the analytical SPICE & mixed-signal accuracy suite
cargo test --manifest-path crates/Cargo.toml -p opencircuit-sim --test spice_accuracy

# Run transient + assertion verification on any board file
opencircuit-engine verify board.oc.yaml --strict
```
</CodeTab>
</CodeTabs>

## Why integer `sample_period_ns` matters.

Floating-point timestamps drift when accumulated over thousands of substeps (`0.1e-6 * 10000 != 1e-3`). Every discrete bridge in `opencircuit-sim` tracks sample boundaries using **integer nanoseconds** (`sample_period_ns`), so:

1. A `SchmittComparator` evaluates `analog_net` strictly on deterministic integer ticks—never double-triggering on floating-point rounding jitter.
2. When `V_SENSE` rises above `v_high` (`2.2 V`), `DIG_TRIG` latches high and holds high across the hysteresis deadband until `V_SENSE` drops below `v_low` (`1.1 V`).
3. Downstream `DacDriver` bridges stamp a finite-impedance Thevenin source (`v_high`/`v_low` behind `r_out_ohms`) back into the MNA matrix so real load current and voltage droop are captured automatically.

<Callout type="spec" title="Zero silent float approximations">
Static ERC (`ERC-404`) validates every bridge's threshold ordering (`v_low < v_high`), net membership, and positive sample period before simulation even begins.
</Callout>

## Five analytical benchmarks checked on every commit.

In `crates/opencircuit-sim/tests/spice_accuracy.rs`, we check the live solver against closed-form analytical solutions—not golden snapshots that could hide a subtle bug:

<MethodSteps title="Analytical SPICE accuracy gates">
  <Step title="DC Thevenin divider">
    Verifies node voltage and branch current across a multi-resistor divider against exact Ohm's law within `0.5 mV`.
  </Step>
  <Step title="RC transient step response">
    Integrates a `10 kΩ × 1 µF` (`τ = 10 ms`) low-pass filter and verifies `V(τ) ≈ V_in · (1 - e^-1) = 63.21%` and `V(5τ) > 99%`.
  </Step>
  <Step title="AC small-signal Bode sweep">
    Sweeps `10 Hz .. 100 kHz` on an RC filter and verifies `-3.01 dB` magnitude at `f_c = 1 / (2πRC)` and `-20 dB/decade` stopband rolloff.
  </Step>
  <Step title="Nonlinear Shockley diode KCL">
    Solves a forward-biased diode + series limiting resistor with Newton-Raphson iteration and checks KCL conservation and realistic `V_f` drop.
  </Step>
  <Step title="Active Schmitt hysteresis + chained DAC">
    Sweeps an analog input up through `v_high` and back down through `v_low`, verifying deadband memory, discrete sample cadence, and loaded `DacDriver` output voltage.
  </Step>
</MethodSteps>

## Inspecting mixed-signal timing on the bench.

In both Browser Studio and Native Desktop (`v0.11.0`), turn on **Dual Cursors (`T1` / `T2`)** in the Scope drawer to measure exact RC rise time (`10% → 90%`), Schmitt switching delay, or PWM frequency directly from the live MNA waveform buffer.

<LiveBoardCheck from="lamp" title="Test a live circuit and inspect its rules" />

<KeyTakeaways>
  <Takeaway>OpenCircuit solves nonlinear analog MNA and discrete `bridges[]` in the same deterministic Rust loop—identical across WebGPU WASM, Native Desktop, CLI, and MCP.</Takeaway>
  <Takeaway>Integer `sample_period_ns` prevents floating-point clock drift across long transient runs.</Takeaway>
  <Takeaway>Analytical tests in `spice_accuracy.rs` verify DC, RC step, AC Bode, Shockley diodes, and Schmitt/DAC hysteresis on every CI run.</Takeaway>
</KeyTakeaways>

<GithubLink url="https://github.com/castlemilk/opencircuit/blob/main/crates/opencircuit-sim/tests/spice_accuracy.rs" label="crates/opencircuit-sim/tests/spice_accuracy.rs — read the analytical test suite" />

<StudioCTA title="Probe waveforms with dual cursors." subtitle="Open the live oscilloscope in Browser Studio and sweep component values in real time." href="/studio" button="Launch Studio" />

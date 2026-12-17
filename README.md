# OpenCircuit

**A Rust-native hardware design, mixed-signal/thermal circuit simulation, and stylized 3D `wgpu` rendering engine.**

OpenCircuit combines a SPICE-grade Modified Nodal Analysis (MNA) physics engine, multi-layer PCB layout & autorouting, IPC-2221 signal integrity analysis, RS-274X Gerber/Excellon CAM export, and a real-time multi-pass HDR `wgpu` 3D hardware studio — running seamlessly as a **native Rust desktop CAD app**, a **WebGPU/WebGL2 + WebAssembly browser studio**, a **Connect-Go + Protobuf API**, and **SDKs for YAML, TypeScript, Go, and Python**.

---

<p align="center">
  <img src="docs/images/studio-landing.png" alt="OpenCircuit Swiss Studio PBR 3D PCB View" width="100%" />
</p>

<table>
  <tr>
    <td width="50%">
      <img src="docs/images/stipple-dso.png" alt="Monograph Stipple Halftone + Component DSO Focus" />
      <p align="center"><sub><b>Monograph Stipple + Live Component DSO</b> — 4×4 Bayer halftone shader with vermilion focus reticle, probe leader, triggered DSO, and MOSFET I–V load-line trajectory.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/dso-ch3.png" alt="Dual-Trace DSO with CH3 Reference Net Comparison" />
      <p align="center"><sub><b>Multi-Channel DSO &amp; Signal Sampler</b> — CH1 Voltage, CH2 Current, and CH3 Reference Net overlay with hover/drag Δt/f/ΔV sample cursor.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/stackup-explode.png" alt="3D Multi-Layer PCB Stackup Peel-Apart and Net Integrity Inspector" />
      <p align="center"><sub><b>3D Layer Stackup Peel-Apart &amp; Net Inspector</b> — Exploded 4-layer FR4 stackup revealing inner GND/PWR planes, plated via barrels, Hammerstad Z₀, and IPC-2221 ampacity.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/flow-control.png" alt="Live Signal Frequency, Duty Cycle, and Electron Flow Controls" />
      <p align="center"><sub><b>Live Signal &amp; Electron Flow Control</b> — Real-time simulation speed, GPU electron velocity &amp; pulse density, and live source frequency / duty-cycle tuning.</sub></p>
    </td>
  </tr>
</table>

---

## Core Capabilities

| Domain | Capabilities |
|---|---|
| **Mixed-Signal & Thermal MNA Physics (`opencircuit-sim`)** | Newton-Raphson nonlinear DC/Transient MNA solver with smooth $C^1$ MOSFETs, Shockley diodes/LEDs (with photometric flux), NPN BJTs, Op-Amps, CMOS logic gates (`AND`, `OR`, `XOR`, `NAND`, `NOT`), switches, RLC reactive elements, coupled RC junction thermal dynamics, small-signal AC Bode sweeps, DC parametric sweeps, and Monte Carlo tolerance analysis. |
| **Component DSO & Signal Sampler (`web/dso.js`)** | Click any 3D/2D component to smoothly glide the camera, illuminate a vermilion focus reticle + connected copper current paths, and open a triggered Digital Storage Oscilloscope (`CH1 V`, `CH2 mA`, optional `CH3 Reference Net`), interactive hover/drag sample scrubber (`t`, `V`, `mA`, `mW`, `Δt`, `f`, `ΔV`), **live Hann-windowed FFT harmonic spectrum & THD % analyzer**, and adaptive device characteristic graphs (MOSFET/BJT I–V load line, LED Shockley curve, CMOS Logic Analyzer, Op-Amp Bode, RLC Lissajous, Resistor thermal derating). |
| **Stylized Multi-Pass `wgpu` Renderer (`opencircuit-render`)** | Shared native (Metal/Vulkan/DX12) and browser (WebGPU/WebGL2) HDR pipeline with 5 real-time shader modes: **Studio PBR**, **Monograph Stipple** (ordered 4×4 Bayer halftone + normal crease ink), **Thermal Vision** (FLIR Inferno + isotherms + Gaussian board heat diffusion), **X-Ray Copper**, and **Technical Blueprint**, plus animated directional current streamlines with real-time flow velocity & density controls and 3D Layer Stackup Explode. |
| **PCB Layout, Routing, Optimization & SI (`opencircuit-core`)** | Full **Undo/Redo history (`Cmd+Z` / `Cmd+Shift+Z`)**, interactive 3D component drag-and-move (`0.5mm` snap grid + auto-reroute), **interactive 45° manual trace routing with mid-route via drop (`V`)**, **interactive 2D schematic pin-to-pin wiring**, **Polygon GND Copper Pour with 4-spoke thermal reliefs**, 4 placement optimization strategies (`SignalFlow`, `MinWirelength`, `ThermalSpread`, `CompactGrid`), octilinear multi-layer autorouter, DRC/ERC/Thermal checker, 4-layer stackup model, Hammerstad-Jensen microstrip $Z_0$, DC IR drop, propagation delay, and IPC-2221 trace ampacity checks. |
| **Manufacturing CAM & Interop (`cam.rs`, `kicad.rs`, `export.rs`)** | Complete 9-file fabrication suite + **1-click PKZIP Fab Bundle**: RS-274X Gerbers (`.gtl`, `.gbl`, `.gts`, `.gbs`, `.gto`, `.gtp`, `.gko`), **Excellon NC Drill** (`.drl`), **SMT Pick-and-Place Centroid** (`.cpl.csv`), **Wavefront `.obj` 3D mechanical export**, **KiCad 6/7/8 `.kicad_pcb` S-expression importer**, BOM CSV, SPICE `.cir`, and YAML Circuit-as-Code (`.oc.yaml`). |
| **APIs & Multi-Language SDKs** | Canonical Protobuf schema (`proto/opencircuit/v1/`) linted with **Buf**, served via **Connect-Go** (`HTTP/1.1`, `HTTP/2`, `gRPC`, `gRPC-Web`, `Connect JSON`) proxying to the Rust `tonic` gRPC core engine, with idiomatic SDKs in **YAML**, **TypeScript**, **Go**, and **Python**. |

---

## Architecture

```mermaid
flowchart LR
  subgraph Core["Rust Engine Workspace (crates/)"]
    M[opencircuit-core\nModel · YAML · Autorouter\nPlacement · DRC · Stackup · CAM]
    S[opencircuit-sim\nNonlinear MNA · Thermal\nAC Bode · Sweep · Monte Carlo]
    R[opencircuit-render\nMulti-Pass HDR wgpu\n5 Shaders · 3D PCB Meshes]
  end

  M --> S
  M --> R
  S --> R

  subgraph Frontends["Runtime Targets"]
    W[opencircuit-wasm + web/\nBrowser Studio\nWebGPU / WebGL2 + DSO]
    D[opencircuit-desktop\nNative Rust CAD App\neframe + egui + wgpu]
    E[opencircuit-engine\nHeadless Renderer &\ntonic gRPC Daemon :50051]
  end

  M & S & R --> W
  M & S & R --> D
  M & S & R --> E

  subgraph API["API & Polyglot SDKs"]
    G[server/\nConnect-Go Gateway :8080\nConnect · gRPC · gRPC-Web]
    SDK[sdks/\nYAML · TypeScript · Go · Python]
  end

  E <--> G
  W -. "Optional Sync" .-> G
  SDK <--> G
```

---

## Quickstart

### Prerequisites

- **Rust** (`rustup target add wasm32-unknown-unknown` + `wasm-bindgen-cli`)
- **Go 1.24+**, **Node.js 20+**, **Python 3.11+**, **Buf**, and **[go-task](https://taskfile.dev/)**

### Launch the Browser Studio + Full Local Stack

```bash
# Build WASM + Rust Engine + Connect-Go Gateway and launch Browser Studio on http://127.0.0.1:5178
task up:web
```

Active local endpoints:
- **Browser Studio (Rust/WASM + WebGPU)**: `http://127.0.0.1:5178`
- **Connect-Go API Gateway**: `http://127.0.0.1:8080` (`/healthz`)
- **Rust Core Engine (gRPC)**: `127.0.0.1:50051`

### Launch the Native Rust Desktop CAD App

```bash
# Starts Rust gRPC daemon + Connect-Go Gateway + Native Rust Desktop App
task up
```

### Run the Complete Verification Suite

```bash
# Runs Buf lint, Rust tests (core/sim/cam/stackup), Go server & SDK tests, TypeScript tests, Python pytest
task test
```

### Render High-Resolution Headless Studio Stills

```bash
task render:gallery
```

---

## Built-In Hardware Library (`01` — `08`)

<p align="center">
  <img src="docs/images/circuit-index.png" alt="OpenCircuit 8-Topology Hardware Library Index" width="90%" />
</p>

1. **`01` MOSFET PWM LED Driver & Power Stage** — 12V bus, IRLZ44N power N-MOSFET, multi-spectral LED bank, decoupling, PWM gate drive.
2. **`02` RLC Active Filter & Op-Amp Stage** — AC sine source into shielded LC resonator and LM358 non-inverting gain stage.
3. **`03` Mixed-Signal CMOS Logic Clock & Indicator** — Dual-phase clocks driving 74HC `XOR`, `AND`, and `NAND` gates into analog LED stages.
4. **`04` Thermal Stress & Power Shunt Bench** — 24V high-current bus driving power shunts to demonstrate coupled RC thermal plumes and warnings.
5. **`05` 12V → 5V Buck Power Stage & LC Filter** — High-side PWM MOSFET switching stage, Schottky catch diode, shielded power inductor, output cap.
6. **`06` Common-Emitter 2N2222 BJT Gain Stage** — Voltage-divider biased NPN amplifier with emitter degeneration and AC coupling.
7. **`07` Precision Wheatstone Sensor Bridge & Amp** — Balanced resistive bridge into differential LM358 conditioning stage.
8. **`08` 2nd-Order Cascaded RC Filter & Switch Lab** — Square-wave generator into cascaded RC low-pass network with interactive load switch.

---

## Circuit-as-Code & Multi-Language SDKs

### YAML Circuit IR (`examples/yaml/mosfet_led_driver.oc.yaml`)

```yaml
opencircuit: v1
name: MOSFET PWM LED Driver
board:
  width_mm: 96
  height_mm: 64
  layer_count: 4
  solder_mask: matte_obsidian
components:
  V1:   { type: voltage_source, value: 12V, position: [-36, -14] }
  CLK1: { type: clock, value: 5V, frequency: 3Hz, duty: 0.58, position: [-36, 14] }
  Q1:   { type: mosfet_n, value: 2V, part: IRLZ44N, position: [-4, 8] }
  R1:   { type: resistor, value: 220R, position: [14, -8] }
  LED1: { type: led, value: 2.1V, color: cyan, position: [30, -8] }
nets:
  VCC_12V: [V1.+, R1.1]
  GATE:    [CLK1.OUT, Q1.G]
  DRAIN:   [Q1.D, LED1.K]
  ANODE_1: [R1.2, LED1.A]
  GND:     [V1.-, CLK1.GND, Q1.S]
```

### TypeScript / Go / Python SDKs

```ts
// sdks/typescript
import { CircuitBuilder, OpenCircuitClient } from "@opencircuit/sdk";

const circuit = new CircuitBuilder("led-driver", "LED Power Stage")
  .board(84, 54, "matte_obsidian")
  .voltageSource("V1", "12V", -30, 0)
  .resistor("R1", "330R", 0, 0)
  .led("LED1", "2.1V", 24, 0, "cyan")
  .net("VCC", ["V1.+", "R1.1"])
  .net("ANODE", ["R1.2", "LED1.A"])
  .net("GND", ["V1.-", "LED1.K"])
  .build();
```

See full runnable end-to-end examples in [`examples/`](examples/):
- [`examples/yaml/`](examples/yaml/)
- [`examples/typescript/`](examples/typescript/)
- [`examples/go/`](examples/go/)
- [`examples/python/`](examples/python/)

---

## Repository Layout

```text
opencircuit/
├── proto/opencircuit/v1/     # Canonical Protobuf API definitions + Buf configs
├── crates/
│   ├── opencircuit-proto/    # Generated prost/tonic bindings (WASM-clean)
│   ├── opencircuit-core/     # Domain model, YAML IR, autorouter, optimizer, DRC, Stackup, CAM
│   ├── opencircuit-sim/      # Nonlinear MNA, thermal RC, AC Bode, sweep, Monte Carlo
│   ├── opencircuit-render/   # Stylized HDR wgpu renderer & procedural 3D hardware meshes
│   ├── opencircuit-engine/   # Headless PNG renderer & tonic gRPC server
│   ├── opencircuit-desktop/  # Native Rust CAD desktop application (eframe + egui + wgpu)
│   └── opencircuit-wasm/     # Browser WebAssembly engine (WebGPU / WebGL2)
├── server/                   # Connect-Go API gateway (Connect / gRPC / gRPC-Web)
├── web/                      # Swiss RPDC Browser Studio + DSO & Signal Sampler
├── sdks/                     # YAML schema, Go, TypeScript, and Python SDKs
├── examples/                 # End-to-end circuit & SDK examples
├── taskfiles/                # Modular go-task workflows
└── Taskfile.yml              # Root orchestrator
```

---

## Altium-Parity Engineering Roadmap

- [x] Real-time nonlinear MNA + coupled RC thermal physics + AC Bode + Parametric Sweep + Monte Carlo
- [x] Interactive Component DSO (`CH1 V`, `CH2 mA`, `CH3 Reference Net`), hover/drag `Δt`/`f`/`ΔV` scrubber & device characteristic graphs
- [x] Live Sim Speed, Electron Flow Velocity/Density, and Source Frequency/Duty controls
- [x] Force-directed + overlap-legalization PCB Placement Optimizer + interactive 3D drag-and-move
- [x] Multi-layer 3D Stackup Peel-Apart + Hammerstad $Z_0$ + IPC-2221 ampacity Net Inspector
- [x] RS-274X Gerber (`.gtl`/`.gbl`/`.gts`/`.gbs`/`.gto`/`.gtp`/`.gko`), Excellon NC Drill (`.drl`), Pick-and-Place (`.cpl.csv`) & 1-click Fabrication `.zip` Bundle
- [x] Undo / Redo command history (`Cmd+Z` / `Cmd+Shift+Z`)
- [x] Interactive manual 45° trace routing + mid-route via drop (`V`)
- [x] Polygon GND Copper Pour + 4-spoke thermal reliefs (3D + RS-274X `G36/G37`)
- [x] Live Hann-windowed FFT Harmonic Spectrum & THD % inside Component DSO
- [x] Wavefront `.obj` 3D mechanical assembly export & KiCad 6/7/8 `.kicad_pcb` importer
- [x] Interactive 2D Schematic pin-to-pin wiring
- [ ] Differential pair routing, length-tuning meander trombones & push-and-shove router
- [ ] Subcircuit SPICE `.MODEL`/`.SUBCKT` import & STEP mechanical CAD export
- [ ] Multi-sheet hierarchical schematics, ECO sync & live distributor BOM pricing

---

## License

[MIT](LICENSE)

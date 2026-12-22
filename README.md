# OpenCircuit

**A Rust-native hardware design, mixed-signal/thermal circuit simulation, and stylized 3D `wgpu` rendering engine.**

OpenCircuit combines a SPICE-grade Modified Nodal Analysis (MNA) physics engine, multi-layer PCB layout & autorouting, IPC-2221 signal integrity analysis, RS-274X Gerber/Excellon CAM export, and a real-time multi-pass HDR `wgpu` 3D hardware studio — running seamlessly as a **native Rust desktop CAD app**, a **WebGPU/WebGL2 + WebAssembly browser studio**, a **Connect-Go + Protobuf API**, and **SDKs for YAML, TypeScript, Go, and Python**.

---

<p align="center">
  <img src="docs/images/studio-landing.png" alt="OpenCircuit Figma × Swiss RPDC 3-Zone Spatial Studio" width="100%" />
</p>

<table>
  <tr>
    <td width="50%">
      <img src="docs/images/component-dso.png" alt="Isometric Component Specimen Library + Live Component DSO" />
      <p align="center"><sub><b>Custom Component Asset Library &amp; Component DSO</b> — Tactile isometric hardware renders + Swiss schematic iconography paired with a triggered CH1/CH2/CH3 oscilloscope and I–V / FFT analyzer.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/circuit-index.png" alt="OpenCircuit Swiss Grid Circuit Index with Hardware Topology Specimens" />
      <p align="center"><sub><b>Swiss Grid Circuit Index</b> — Eight real-world hardware topologies featuring custom studio hardware emblems and live Rust/WASM simulation.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/breadboard-switches.png" alt="Interactive Breadboard 3-Switch CMOS Logic Lab with Live Toggle Switches" />
      <p align="center"><sub><b>Live Hardware Switch Bench &amp; Breadboard Mode</b> — Click tactile 3D Braun switches live (`SW1/SW2/SW3`) to flip CMOS XOR/AND/OR truth tables and dual-MOSFET stages in real time over an 830-tie breadboard with 3D arched jumper wires.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/perfboard-3d.png" alt="Phenolic Perfboard Mode with 2.54mm Copper Solder Donut Pads and Wire Bridges" />
      <p align="center"><sub><b>Perfboard &amp; Kapton Flex FPC Modes</b> — Prototype on warm phenolic FR-2 protoboards with 2.54mm copper donut pads &amp; hookup bridges, or switch to ultra-thin 0.35mm polyimide Flex FPCs with ENIG ZIF edge fingers.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/shader-stipple.png" alt="Zen Canvas Monograph Stipple Halftone Mode" />
      <p align="center"><sub><b>Zen Canvas &amp; Monograph Stipple</b> — Collapse both sidebars (`Cmd+\` / `Cmd+.`) into a gallery-pure viewport with real-time 4×4 Bayer halftone dithering and floating Figma tool dock.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/stackup-explode.png" alt="3D Multi-Layer PCB Stackup Peel-Apart and Net Integrity Inspector" />
      <p align="center"><sub><b>3D Layer Stackup Peel-Apart &amp; Net Inspector</b> — Exploded 4-layer FR4 stackup revealing inner GND/PWR planes, plated via barrels, Hammerstad Z₀, and IPC-2221 ampacity.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/images/meander-routing.png" alt="High-Speed Length-Matching Meander Trombones and Differential Pairs" />
      <p align="center"><sub><b>High-Speed PCB Routing</b> — 45° serpentine length-matching meander trombones (+193 ps), 90Ω/100Ω coupled differential pairs, and obstacle push-and-shove clearance.</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/enclosure-fit.png" alt="3D Mechanical Enclosure Fit Check and Ceiling Collision Detection" />
      <p align="center"><sub><b>3D Mechanical Enclosure Fit &amp; Collision Check</b> — Live enclosure cavity cage with ceiling headroom slider and vermilion interference markers on colliding components.</sub></p>
    </td>
  </tr>
</table>

---

## Releases & Versioned Specifications (`v0.10.0-alpha.1` Pre-Release)

- **Current Pre-Release**: **[`v0.10.0-alpha.1`](docs/releases/v0.10.0-alpha.1.md)** · **[Full Changelog](CHANGELOG.md)** · **[Release Progression & `v1.0.0` GA Gates](docs/releases/PROGRESSION.md)**
- **Versioned Spec Registry**: [`specs/manifest.json`](specs/manifest.json) & [`specs/VERSIONING.md`](specs/VERSIONING.md)
  - `opencircuit: v1` (`v1-rc1`) — [Circuit Authoring DSL](specs/opencircuit/v1-rc1/SPEC.md) · [Schema](specs/opencircuit/v1-rc1/schema.json)
  - `opencircuit.design/v2` (`v2-alpha1`) — [RFC-8785 Canonical Design IR](specs/design-ir/v2-alpha1/SPEC.md) · [Schema](specs/design-ir/v2-alpha1/schema.json)
  - `ocspec: v2` (`v2-alpha1`) — [Multi-Unit Component & Padstack Spec](specs/ocspec/v2-alpha1/SPEC.md) · [Schema](specs/ocspec/v2-alpha1/schema.json)
- **Engineering Roadmap**: The [platform backlog](docs/backlog/platform.md) and [design IR decision](docs/architecture/adr-001-design-ir.md) describe multi-domain expansion across PCB, simulation, digital logic and FPGA.

## Core Capabilities

| Domain | Capabilities |
|---|---|
| **Multi-Platform Hardware Substrates (`opencircuit-core`, `opencircuit-render`)** | Live 1-click switching (and full YAML round-trip via `board.style`) across **4-Layer FR4 PCB**, **830-Tie Solderless Breadboard** (sculpted ivory ABS housing, DIP channel valley, `+`/`-` power rails, 2.54mm tie-hole matrix, `2.54mm` grid snap, and 3D parabolic color-coded jumper wires with live current flow), **Phenolic FR-2 Perfboard** (2.54mm copper solder donut matrix, molten tin fillets & hookup bridges), and **0.35mm Kapton Flex FPC** (translucent polyimide film, ZIF tail stiffener & ENIG gold fingers) — synchronized across both 3D WebGPU and 2D views. |
| **Figma × Swiss RPDC & Shadcn Spatial Studio (`web/`)** | 3-zone spatial CAD workspace styled with **Shadcn/UI (New York)** accessible portal Select dropdowns, pill Toggle Switches, and precision range sliders: collapsible **Left Sidebar** (`Layers` with 7 PCB layer eye toggles, stackup explode slider, live Component & Net trees + inline `ON`/`OFF` switch toggles, and `Components` isometric asset catalog), **Infinite WebGPU/2D Canvas** with **high-speed cursor-anchored pinch-to-zoom** (macOS trackpad pinch, Safari gesture, 2-finger touch pinch/pan, inertial wheel, 2D schematic pan/zoom & `- | 100% | + | Fit` Zoom HUD), a floating **Live Switch Bench HUD**, **Figma Tool Dock** (`V` Probe, `M` Move, `R` 45° Route, `L` 3D Caliper & ΔV Probe, `W` Wire), precision **Arrow-Key Grid Nudging** & `Delete`, and `01—10` hollow-numeral circuit rail, **Unified Context-Aware Right Inspector** (Board Resize `W×H×Layers`, `Cmd+D` Duplication, WebGPU `.PNG` snapshot & Clipboard YAML ↔ automatic **Component DSO & Signal Sampler**), Zen mode (`Cmd+\` / `Cmd+.`), and **`⌘K` Command Palette**. |
| **Mixed-Signal, Thermal FEM, PDN & RF/SI (`opencircuit-sim`)** | Newton-Raphson nonlinear DC/Transient MNA solver with smooth $C^1$ MOSFETs, Shockley diodes/LEDs, NPN BJTs, Op-Amps, CMOS logic gates, switches, RLC elements, coupled RC junction thermal dynamics, **2D Finite-Element board thermal & PDN IR-drop PDE solver** (`36×24` mesh, `°C`, `mV`, `A/mm²`), **1 MHz–5 GHz S-Parameter ($S_{11}/S_{21}$/VSWR) VNA**, **50ps TDR impedance profiler**, **PRBS-7 High-Speed Eye Diagram + compliance mask**, AC Bode sweeps, DC parametric sweeps, and Monte Carlo tolerance analysis. |
| **Component DSO & Signal Sampler (`web/dso.js`)** | Click any 3D/2D component to smoothly glide the camera, illuminate a vermilion focus reticle + connected copper current paths, and open a triggered Digital Storage Oscilloscope (`CH1 V`, `CH2 mA`, optional `CH3 Reference Net`), interactive hover/drag sample scrubber (`t`, `V`, `mA`, `mW`, `Δt`, `f`, `ΔV`), **live Hann-windowed FFT harmonic spectrum & THD % analyzer**, and adaptive device characteristic graphs (MOSFET/BJT I–V load line, LED Shockley curve, CMOS Logic Analyzer, Op-Amp Bode, RLC Lissajous, Resistor thermal derating). |
| **Stylized Multi-Pass `wgpu` Renderer (`opencircuit-render`)** | Shared native (Metal/Vulkan/DX12) and browser (WebGPU/WebGL2) HDR pipeline with 5 real-time shader modes: **Studio PBR**, **Monograph Stipple** (ordered 4×4 Bayer halftone + normal crease ink), **Thermal Vision** (FLIR Inferno + isotherms + Gaussian board heat diffusion), **X-Ray Copper**, and **Technical Blueprint**, plus animated directional current streamlines with real-time flow velocity & density controls and 3D Layer Stackup Explode. |
| **PCB Layout, Keepout-Aware Routing & DFM (`opencircuit-core`)** | Full **Undo/Redo history (`Cmd+Z` / `Cmd+Shift+Z`)**, interactive 3D component drag-and-move (`0.5mm` snap grid), **first-class `KeepoutZone` (RF Antenna / Copper / Courtyard / Thermal) & plated/NPTH `MountingHole` primitives**, **Keepout-Aware Octilinear Detour Autorouter** (automatically detours traces and GND vias around `RfAntenna`/`CopperKeepout` exclusion zones to achieve 0 `DRC-301` violations), **interactive 45° manual routing + mid-route via drop (`V`)**, **coupled 90Ω/100Ω differential pairs**, **45° serpentine length-matching meander trombones**, **push-and-shove clearance detour**, **Polygon GND Copper Pour + 4-spoke thermal reliefs**, interactive 2D schematic pin-to-pin wiring, 4 placement optimizers, **configurable Design Rule Constraint Matrix** (`DRC-301` keepout intrusion, `DFM-302` mounting clearance, trace clearances, acid-trap `<85°`, mask slivers, annular rings, power net-class widths), Hammerstad $Z_0$, and IPC-2221 ampacity checks. |
| **Manufacturing CAM, MCAD, ECO & Interop (`opencircuit-core`, `server/`)** | **ISO-10303-21 STEP AP214 (`.step`)** solid BREP mechanical CAD export, **3D Mechanical Enclosure Fit & ceiling collision checker**, **IPC-2581 Rev B unified XML**, 9-file Gerber/Drill/CPL + **1-click PKZIP Fab Bundle**, Wavefront `.obj` export, **KiCad 6/7/8 `.kicad_pcb` & Altium ASCII `.PcbDoc` importers**, **SPICE `.MODEL`/`.SUBCKT` silicon importer**, **hierarchical sub-circuit blocks**, **Hardware ECO Diff & baseline revert**, **distributor BOM volume economics**, and **real-time SSE collaborative rooms** on Connect-Go. |
| **APIs & Multi-Language SDKs** | Canonical Protobuf schema (`proto/opencircuit/v1/`) linted with **Buf**, served via **Connect-Go** (`HTTP/1.1`, `HTTP/2`, `gRPC`, `gRPC-Web`, `Connect JSON`) proxying to the Rust `tonic` gRPC core engine, with idiomatic SDKs in **YAML**, **TypeScript**, **Go**, and **Python**. |
| **Benchmarks, Instrumentation & Profiling (`opencircuit-core::perf`, `opencircuit-engine bench/profile`)** | Statistical release benchmark suite (`task bench`, `task bench:save`, `task bench:compare`) across MNA simulation (including a 52-component stress board), FEM/RF, 3D mesh generation, layout, DRC & CAM with automated regression diffing and bottleneck detection; **Perfetto / Chrome Trace JSON** export (`task profile`, compatible with `ui.perfetto.dev`); zero-alloc in-place MNA LU solver, persistent reusable GPU vertex/index buffers, fast in-place telemetry vertex patching (`6.4×` faster live updates, `120 FPS` at `<5%` 60Hz budget in WebGPU), and a live in-browser **Engine Profiler HUD (`P`)** with 120-frame stacked flamegraph & 1-click trace download. |
| **Performance Lab, Scope Bench & Altium Precision UX (`opencircuit-sim::performance`, `web/`)** | Holistic **Circuit Performance & Experiment Lab** (`Perf` tab): Health/Efficiency/Thermal/EMC KPI scorecards, **Baseline A ↔ Live B** what-if snapshot diff & 1-click restore, clickable sorted **Power & Thermal Dissipation Waterfall**, logarithmic **AC Bode Gain & Phase** analyzer, actionable **Engineering Insights**, collapsible 4-channel synchronized **Multi-Channel Logic & Analog Scope Bench (`S`)**, **Shift+Click Multi-Select Altium Align & Distribute Bar**, **Right-Click Shadcn Context Menu**, movable first-class **Noise & EMC Emitter Components**, and **IPC-2141 Microstrip/Stripline Controlled Impedance Calculator**. |
| **Native MCP Server, REST API & OpenAPI 3.1 (`opencircuit-engine mcp`, `server/`)** | First-class **Model Context Protocol (MCP 2025-03-26)** stdio server (`opencircuit-engine mcp` / `task mcp`) exposing **20 native Rust EDA tools** (including `add_keepout_zone`, `add_mounting_hole`, `auto_fix_drc`, `convert_datasheet`, `export_design_review`), workspace resources & audit prompts — plus Connect-Go Gateway endpoints: Streamable HTTP MCP (`POST /mcp`), REST JSON API (`/api/v1/*`), OpenAPI 3.1 schema (`/openapi.json`), bidirectional SSE live sync into the 3D WebGPU Studio, and an in-Studio **MCP & API Connect Modal** with live JSON-RPC tool testing. |
| **Product Landing Page & Engineering Docs (`web/landing.html`, `web/docs.html`)** | Editorial product overview at `/landing` (interactive 5-shader & 4-substrate preview, scroll-driven Studio PBR ↔ X-Ray Copper seam, live WebGPU WebM/MP4 clips, release benchmark table, and 5-language SDK/MCP workbench) and a searchable 3-column Engineering Documentation Portal at `/docs` covering quickstart, engine internals, YAML DSL, `ocspec/v1`, MNA/DSO/EMC, keepout DRC/CAM, SDKs, MCP, and browser memory profiling. |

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
- **Connect-Go API & HTTP MCP Gateway**: `http://127.0.0.1:8080` (`/docs`, `/openapi.json`, `POST /mcp`, `/api/v1/*`, `/healthz`)
- **Rust Core Engine (gRPC)**: `127.0.0.1:50051`

### Connect AI Agents via Model Context Protocol (MCP)

```bash
# Run the native Rust MCP JSON-RPC 2.0 server over stdio (15 tools + resources + prompts):
task mcp
```

Add to Claude Desktop, Cursor, or Antigravity `mcpServers`:

```json
{
  "mcpServers": {
    "opencircuit": {
      "command": "opencircuit-engine",
      "args": ["mcp"]
    }
  }
}
```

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

### Run the Release Benchmark Checkpoint & Profiler

```bash
# Run all 22 release benchmarks vs benchmarks/baseline.json, emit benchmarks/REPORT.md,
# and fail automatically on >15% regressions or critical engine anomalies:
task bench:gate

# Profile a 102-component mixed-signal board & export a Perfetto/Chrome Trace JSON:
task bench:profile:stress
```

Latest verified release checkpoint ([benchmarks/REPORT.md](benchmarks/REPORT.md)):
- **Live Browser WebGPU Studio**: **`120 FPS · 0.14ms`** P50 (`0.8%` of 60Hz budget), **`0.02ms`** GPU 4 KB telemetry uniform upload (`100%` fast-patch hit, `0` per-frame vertex writes).
- **102-Component Nonlinear MNA Scaling**: **`39.8µs`** P50 (`15,042 steps/sec`), **`0`** non-converged steps across PWM switching edges via sparse-aware LU + SPICE per-node voltage limiting.
- **2D Thermal + PDN IR-Drop FEM**: **`156.8µs`** (`8.8×` speedup via 2-level Full Multigrid + Red-Black Checkerboard SOR).
- **3D Shared-Vertex Indexed Mesh Builder**: **`48.6µs`** PCB / **`168µs`** 52-part stress board (~50% lower VRAM).

### Render High-Resolution Headless Studio Stills

```bash
task render:gallery
```

---

## Built-In Hardware Library (`01` — `10`)

<p align="center">
  <img src="docs/images/circuit-index.png" alt="OpenCircuit 10-Topology Hardware Library Index" width="90%" />
</p>

1. **`01` MOSFET PWM LED Driver & Power Stage** — 12V bus, IRLZ44N power N-MOSFET, multi-spectral LED bank, decoupling, PWM gate drive.
2. **`02` RLC Active Filter & Op-Amp Stage** — AC sine source into shielded LC resonator and LM358 non-inverting gain stage.
3. **`03` Mixed-Signal CMOS Logic Clock & Indicator** — Dual-phase clocks driving 74HC `XOR`, `AND`, and `NAND` gates into analog LED stages.
4. **`04` Thermal Stress & Power Shunt Bench** — 24V high-current bus driving power shunts to demonstrate coupled RC thermal plumes and warnings.
5. **`05` 12V → 5V Buck Power Stage & LC Filter** — High-side PWM MOSFET switching stage, Schottky catch diode, shielded power inductor, output cap.
6. **`06` Common-Emitter 2N2222 BJT Gain Stage** — Voltage-divider biased NPN amplifier with emitter degeneration and AC coupling.
7. **`07` Precision Wheatstone Sensor Bridge & Amp** — Balanced resistive bridge into differential LM358 conditioning stage.
8. **`08` 2nd-Order Cascaded RC Filter & Switch Lab** — Square-wave generator into cascaded RC low-pass network with interactive load switch.
9. **`09` Dual-Switch MOSFET Latch & Load Selector** — Dual interactive power switches gating high/low loads on a matte PCB.
10. **`10` Breadboard 3-Switch Logic Lab** — 830-tie ivory solderless breadboard with 3 tactile switches (`IN A`, `IN B`, `OVERRIDE`) driving `74HC86 XOR`, `74HC08 AND`, and `74HC32 OR` into 3 live indicator LEDs.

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
- [x] Coupled 90Ω/100Ω differential pair routing, 45° length-tuning meander trombones & obstacle push-and-shove clearance
- [x] Configurable Design Rule Constraint Matrix & Manufacturing DFM checks (acid-trap `<85°`, solder-mask slivers, via annular ring, power net-class widths)
- [x] SPICE `.MODEL` / `.SUBCKT` vendor silicon importer & hierarchical reusable sub-circuit blocks
- [x] ISO-10303-21 STEP AP214 (`.step`) solid BREP mechanical CAD export
- [x] IPC-2581 Rev B unified single-file fabrication XML & distributor BOM volume economics (LCSC/DigiKey SKUs & `1×/10×/100×` breaks)
- [x] 2D Finite-Element thermal & PDN IR-drop/current-density PDE solver + 1 MHz–5 GHz S-Parameter ($S_{11}/S_{21}$) RF VNA analyzer
- [x] 50ps Time-Domain Reflectometry (TDR) impedance profiler & PRBS-7 high-speed digital Eye Diagram + compliance mask
- [x] 3D Mechanical Enclosure co-design cage & live ceiling/wall interference collision checker
- [x] Altium Designer ASCII `.PcbDoc`/`.SchDoc` importer, Hardware ECO structural diff & real-time SSE Collaborative Rooms
- [ ] Live OAuth cloud distributor API pricing (DigiKey / Mouser / Octopart) & binary OLE2 Altium `.PcbDoc` reader
- [ ] STEP/GLTF custom vendor 3D mechanical model import & full multi-user CRDT conflict resolution

---

## License

[MIT](LICENSE)

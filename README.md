# OpenCircuit

**A Rust-native hardware design, mixed-signal/thermal circuit simulation, and stylized 3D `wgpu` rendering engine.**

OpenCircuit combines a SPICE-grade Modified Nodal Analysis (MNA) physics engine, multi-layer PCB layout & autorouting, IPC-2221 signal integrity analysis, RS-274X Gerber/Excellon CAM export, and a real-time multi-pass HDR `wgpu` 3D hardware studio — running seamlessly as a **native Rust desktop CAD app**, a **WebGPU/WebGL2 + WebAssembly browser studio**, a **Connect-Go + Protobuf API**, and **SDKs for YAML, TypeScript, Go, and Python**.

---

<p align="center">
  <img src="web/site/shots/desktop.webp" alt="The OpenCircuit desktop app: a board in 3D, its parts and nets, the chosen part and a live scope" width="100%" />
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
| **Manufacturing CAM, Print Packs, MCAD & Bidirectional CAD Interop (`opencircuit-core`, `server/`)** | **Zero-Dependency 3-Page ISO-32000 PDF 1.4 Print Pack** (Sheet 1 Electrical Schematic + Sheet 2 PCB Assembly + Sheet 3 BOM & full 64-hex RFC-8785 Provenance), **ISO-7200 Schematic & Assembly `.SVG` print sheets**, **Bidirectional KiCad 8/9 `.kicad_sch` + `.kicad_pcb`** S-expression import/export, **Hierarchical SPICE `.SUBCKT` import/export & multi-board `.system.cir`**, **ISO-10303-21 STEP AP214 (`.step`)** single & multi-board mechanical assemblies, **IPC-2581 Rev B XML**, **Interactive RS-274X Gerber & Excellon Drill 2D Layer Viewer**, Altium ASCII `.PcbDoc` importer, Hardware ECO Diff, and real-time SSE collaborative rooms on Connect-Go. |
| **Multi-Board System Assemblies & Hardware Verification (`opencircuit_system: v1`)** | Declarative multi-board assemblies with **3D Stacked Mezzanine View** (knurled M3 brass standoffs, AWG-scaled IEC-60757 3D Bezier cables, translucent CNC enclosure cage, interactive 3D picking & 1-click board drill-down), **5-Gate System Verification (`Board DRC`, `SYS-501` polarity/mating, `SYS-502` temperature-compensated ASTM B258 IR drop & ampacity, `SYS-503` 3D enclosure fit, `SYS-504` coupled MNA cavity thermal & airflow physics)**, unified System BOM + Wirelist CSV, 5-gate Markdown Sign-Off Dossier, and a **45-file deterministic Release `.ZIP`** audited by `SHA256SUMS.txt`. |
| **APIs, CLI & Multi-Language SDKs** | Canonical Protobuf schema (`proto/opencircuit/v1/`) linted with **Buf**, served via **Connect-Go** (`HTTP/1.1`, `HTTP/2`, `gRPC`, `gRPC-Web`, `Connect JSON`) with embedded SQLite WAL persistence proxying to the Rust `tonic` gRPC core engine, unified CLI (`opencircuit-engine export` across 12 formats + `opencircuit-engine system verify|step|spice|dossier|release-zip`), and idiomatic SDKs (`CircuitBuilder` + `SystemBuilder`) in **YAML**, **TypeScript**, **Go**, and **Python**. |
| **Benchmarks, Instrumentation & Native Cuttlefish CI (`opencircuit-core::perf`, `cuttlefish.yaml`)** | **30-benchmark statistical release suite** (`Loop-5`, `benchmarks/baseline.json` + `benchmarks/BENCHMARK_REPORT.md`) across MNA simulation (up to 102-part stress boards), PVT/Cpk, FEM/RF, 3D single/multi-board mesh gen, layout, DRC, PDF/SVG/KiCad/SPICE/CAM exports, and 45-file System Release `.ZIP` (`12.3 ms` P50) with **0 critical anomalies**; Perfetto Chrome Trace export; live in-browser Engine Profiler HUD (`P`); and a native **Cuttlefish CI** pipeline (`cuttlefish.yaml`) + self-hosted Cuttlefish GitHub Actions gates. |
| **Performance Lab, Scope Bench & Altium Precision UX (`opencircuit-sim::performance`, `web/`)** | Holistic **Circuit Performance & Experiment Lab** (`Perf` tab) + **PVT Corner Table & 12-Bin Monte Carlo Cpk Histogram**, **Baseline A ↔ Live B** snapshot diff, **4-channel synchronized Scope Bench (`S`)**, interactive **2D Schematic symbol dragging, live rubber-band pin wiring & `R`/`Esc` ergonomics**, **Shift+Click Multi-Select Altium Align & Distribute Bar**, **Right-Click Shadcn Context Menu**, movable **Noise & EMC Emitter Components**, and **IPC-2141 Controlled Impedance Calculator**. |
| **Native MCP Server, REST API & OpenAPI 3.1 (`opencircuit-engine mcp`, `server/`)** | First-class **Model Context Protocol (MCP 2025-03-26)** stdio server (`opencircuit-engine mcp` / `task mcp`) exposing **26 native Rust EDA tools** verified end-to-end by a **20-brief MCP Hardware Synthesis Benchmark** (`100% pass`, `2.5 ms/brief` avg) — plus Connect-Go Streamable HTTP MCP (`POST /mcp`), REST API (`/api/v1/*` including 13-format `POST /api/v1/export` & `POST /api/v1/diff`), OpenAPI 3.1 (`/openapi.json`), and bidirectional SSE live sync into the 3D WebGPU Studio. |
| **Landing page and docs (`web/landing.html`, `web/docs.html`)** | The overview at `/landing`: a board from `examples/boards` that lights up and comes apart as you scroll, live scope traces from the solver, all five looks and four board types, the export list and the benchmark figures. Real parts drawn from their data sheet pads, a board that routes in front of you, and faults the ordering check stops. The public site is https://opencircuit.beneb.systems, put together by `node scripts/build-site.mjs` ([how to deploy it and go back](docs/deploy.md)). The docs at `/docs` are searchable and cover quick start, engine internals, the file format, measuring, rules and exports, SDKs, MCP and memory profiling. |
| **Design system (`web/design/`)** | One file, `web/design/tokens.json`, sets the colours, sizes, type and motion for the site, the studio and the desktop app, and a check fails when anything strays. [How it works](web/design/README.md). Whole screens and every control in every state are on `web/design/screens.html`, with what isn't built yet marked. |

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
# Run the native Rust MCP JSON-RPC 2.0 server over stdio (26 tools + resources + prompts):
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

### Unified CLI Exports & Multi-Board System Verification

```bash
# Export any YAML circuit, KiCad file, SPICE .SUBCKT, or preset across 12 formats:
opencircuit-engine export mixed_signal_pvt_dft --format pdf -o board.printpack.pdf
opencircuit-engine export mixed_signal_pvt_dft --format kicad-sch -o board.kicad_sch
opencircuit-engine export mixed_signal_pvt_dft --format kicad-pcb -o board.kicad_pcb

# Verify a multi-board system (SYS-501..504, strict DRC) & emit a 45-file SHA256SUMS release bundle:
opencircuit-engine system verify stacked --strict
opencircuit-engine system spice stacked -o stacked.system.cir
opencircuit-engine system release-zip stacked --require-pass -o stacked.release.zip
```

### Run the Release Benchmark Checkpoint & Profiler

```bash
# Run all 30 release benchmarks vs benchmarks/baseline.json, emit benchmarks/BENCHMARK_REPORT.md,
# and fail automatically on >15% regressions or critical engine anomalies:
task bench:gate

# Run all 6 release verification gates (frozen checksums, 89 Rust tests, TS/Py/Go -race, Web E2E, 20 MCP briefs):
./scripts/release-check.sh
```

Latest verified release checkpoint ([benchmarks/BENCHMARK_REPORT.md](benchmarks/BENCHMARK_REPORT.md) — **30 benchmarks, 0 critical anomalies**):
- **Live Browser WebGPU Studio**: **`120 FPS`** with **`0.5 µs`** GPU 4 KB telemetry uniform upload (`0` per-frame vertex writes).
- **3-Page ISO-32000 Print Pack PDF**: **`583.6 µs`** P50 (`1,244 ops/sec`, 27.5 KB zero-dep vector PDF).
- **ISO-7200 Schematic + Assembly SVGs**: **`525.5 µs`** P50 (35.3 KB combined sheets).
- **Bidirectional KiCad 8/9 `.kicad_sch` + `.kicad_pcb` Round-Trip**: **`631.0 µs`** P50.
- **Hierarchical SPICE `.SUBCKT` + Multi-Board `.system.cir`**: **`28.7 µs`** P50 (`24,653 ops/sec`).
- **45-File Multi-Board System Release `.ZIP` (CAM + PDF + SVGs + KiCad + SPICE + STEP + Dossier + `SHA256SUMS.txt`)**: **`12.28 ms`** P50.

### Render High-Resolution Headless Studio Stills

```bash
task render:gallery
```

---

## Built-In Hardware Library (`01` — `11`)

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
11. **`11` Mixed-Signal Schmitt Sensor + PVT/DFT Suite** — Analog sensing front-end + Schmitt trigger mixed-signal bridge, declared PVT corners, 12-bin Monte Carlo Cpk analysis, AC Bode sweep, ENIG DFT testpoints (`TP1`/`TP2`), and JST-XH remote harness connector (`J1_SENS`).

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
│   ├── opencircuit-spec-wasm/ # Small engine for the landing and spec pages: build and check a file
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
- [x] RS-274X Gerber (`.gtl`/`.gbl`/`.gts`/`.gbs`/`.gto`/`.gtp`/`.gko`), Excellon NC Drill (`.drl` plated, `.npth.drl` unplated), Pick-and-Place (`.cpl.csv`) & 1-click Fabrication `.zip` Bundle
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

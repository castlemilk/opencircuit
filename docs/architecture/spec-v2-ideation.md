# OpenCircuit Specification Ideation & Evolution RFC (`opencircuit: v1.x -> v2`)

**Status:** All 7 Pillars **Shipped** — `opencircuit: v1` + RFC-8785 `opencircuit.design/v2` canonical snapshots + `ocspec: v2` multi-unit padstacks aligned with [ADR-001](./adr-001-design-ir.md).

---

## Why Evolve the OpenCircuit Spec?

Today's `opencircuit: v1` already unifies board geometry, 4-layer copper stackups (`layers:`), first-class stimuli (`sources:`), 100-part catalog resolution (`part_id:`), hierarchical subcircuits (`modules:` / `uses:`), declarative copper routing (`routing:`), keepouts, mounting holes, and spatial EMC noise probes in a single git-diffable YAML file.

To become a **category-defining, LLM-native AND production-engineer-grade hardware specification** — bridging declarative hardware authoring with ADR-001's multi-domain Design IR — the spec needs seven concrete pillars:

| # | Pillar | Problem Solved | Status |
|---|---|---|---|
| **1** | **Executable Hardware Contracts (`assertions:`)** | Specs describe *structure* but not *required electrical/thermal/DRC outcomes*. Enables Test-Driven Hardware Design (TDD) and autonomous LLM self-verification loops. | Shipped (`v1`) |
| **2** | **Assembly Variants & DNP (`variants:`)** | Real PCBs ship multiple SKUs (proto debug vs production 12V/24V) with Do-Not-Populate parts whose copper pads remain intact while BOM/CPL excludes them. | Shipped (`v1`) |
| **3** | **Declarative Board Constraints & Waivers (`constraints:`)** | Fab house rules (JLCPCB 4L vs OSH Park 2L trace/clearance/drill limits) and audited DRC waivers belong in the spec, not hardcoded defaults. | Shipped (`v1`) |
| **4** | **Typed Multi-Domain Bridges (`domains:` & `bridges:`)** | Never silently cast analog voltages to digital bits. Declare explicit `adc_threshold`, `dac_driver`, `schmitt_comparator`, `level_shifter`, and `opto_isolator` boundary models with thresholds, hysteresis, and sampling ticks (`ERC-405/406`). | Shipped (`v1`) |
| **5** | **Durable Entity Identity & Canonical Snapshots** | RFC-8785 JCS canonical `opencircuit.design/v2` snapshots (`canonical.rs`), nanometer integer quantization, non-recycled opaque `entity_id`s, separate `source_sha256` vs `sim_semantic_sha256` SHA-256 receipts, and `routing.locked_nets` manual copper preservation (`ICX-01`, `ICX-02`, `EDA-03`). | Shipped (`design/v2`) |
| **6** | **Non-Rectangular Outlines, Cutouts & Copper Zones** | Closed polygon `board.outline`, internal NPTH/PTH milling `board.cutouts[]`, and net-specific copper pour `zones[]` with priority, clearance & thermal spokes (`DRC-303/304`, `.gko`/`.g1l` RS-274X, 3D geometry). | Shipped (`v1`) |
| **7** | **Multi-Unit Symbols & Explicit Pin-to-Pad Maps (`ocspec: v2`)** | Decouple logical symbol gates (`symbol_units[]` e.g., Unit A/B/PWR) from physical package padstacks (`padstacks[]`, exposed thermal pads `EP`) via validated `pin_to_pad` maps (`EDA-02`, `EDA-05`). | Shipped (`ocspec: v2`) |

---

## Pillar 1: Executable Hardware Contracts (`assertions:`)

Hardware engineers and AI agents should declare *acceptance criteria* directly inside the circuit file so every compile, simulation, and CI run verifies electrical, thermal, and DRC contracts automatically:

```yaml
assertions:
  - id: divider_mid_6v
    kind: net_voltage
    net: VOUT
    target_v: 6.0
    tolerance_pct: 2.0
  - id: rail_v12_window
    kind: net_voltage
    net: V12
    min_v: 11.4
    max_v: 12.6
  - id: mosfet_cool
    kind: max_temp_c
    component: Q1
    max_c: 85.0
  - id: status_led_lit
    kind: led_active
    component: LED1
    min_luminance: 0.1
  - id: board_power_budget
    kind: total_power_w
    max_w: 1.5
  - id: fab_drc_clean
    kind: drc_clean
    max_errors: 0
```

**Why this matters for LLM + MCP workflows:**
`build_and_verify_circuit` compiles, routes, runs MNA simulation, runs DRC against `constraints:`, and evaluates every assertion in a single structured JSON response (`assertions_passed`, `assertions_failed`, exact measured vs expected values). An LLM no longer has to guess whether its resistor divider or thermal margin worked — it gets deterministic pass/fail hardware unit tests.

---

## Pillar 2: Assembly Variants & DNP (`variants:`)

```yaml
variants:
  proto_debug:
    description: "Bench bring-up with lower-current LEDs and debug jumper fitted"
    dnp: []
    overrides:
      R_LIM: { value: 330ohm }
  production_12v:
    description: "Sealed production SKU — omits debug indicator, high-brightness drive"
    dnp: [LED_DBG, R_DBG]
    overrides:
      R_LIM: { value: 180ohm }
```

**Semantics:**
- Selecting a variant (`variant: "production_12v"`) applies component `overrides` and marks `dnp` components with `metadata.dnp = "true"`.
- **Copper integrity preserved:** DNP footprints remain on the PCB copper and silkscreen so one bare PCB supports all SKUs (`EDA-12`).
- **BOM & Pick-and-Place CPL:** DNP components are explicitly flagged (`DNP`) and excluded from fitted unit cost / SMT placement coordinates.
- **Simulation:** DNP components default to open-circuit (unfitted) in MNA simulation so the variant's real electrical behavior is verified.

---

## Pillar 3: Declarative Board Constraints & Fab Profiles (`constraints:`)

```yaml
constraints:
  fab_profile: jlcpcb_4l_standard
  min_trace_width_mm: 0.15
  min_clearance_mm: 0.15
  min_edge_clearance_mm: 0.5
  power_net_min_width_mm: 0.75
  min_via_drill_mm: 0.30
  min_annular_ring_mm: 0.125
  check_acid_traps: true
  waivers:
    - code: DRC-103
      target: J1
      reason: "Edge-launch USB-C connector intentionally overhangs corner mounting keepout"
      reviewer: "hw-lead"
```

---

## Pillars 4–7: Roadmap to `opencircuit.design/v2`

### Pillar 4 — Typed Multi-Domain Connectivity & Bridges (`ICX-04`)
- Declare domain explicitly per net (`analog`, `power`, `digital(width=8, signed=false, clock=CLK_100M)`, `rf(z0=50ohm)`).
- Reject implicit analog-to-digital wiring; require an explicit bridge block:
  ```yaml
  bridges:
    B_ADC1:
      kind: adc_threshold
      analog_in: SENSOR_V
      digital_out: ALERT_N
      v_ref: 3.3V
      v_ih: 2.0V
      v_il: 0.8V
      sample_period_ns: 1000
  ```

### Pillar 5 — Dual-Layer Authoring vs Canonical Snapshot (`ICX-01`, `ICX-02`)
- Authoring `.oc.yaml` remains terse, human/LLM-writable, and git-diffable.
- Compilation emits a deterministic `opencircuit.design/v2` canonical manifest (sorted keys, exact decimal/nanometer integers, opaque stable IDs `part_<ulid>`, `net_<ulid>`) with separate `source_sha256` and `sim_semantic_sha256` hashes so cosmetic renames never invalidate verified simulation receipts.

### Pillar 6 — Parametric Outlines, Cutouts & Net Zones (`EDA-06`)
- `board.outline`: polygon vertex list + optional corner fillet radius (`corner_radius_mm`) or arc segments.
- `board.cutouts[]`: internal non-plated routing slots & thermal isolation cutouts.
- `zones[]`: net-bound polygon copper pours (`net: GND`, `layer: inner1`, `clearance_mm: 0.25`, `thermal_spokes: 4`, `priority: 1`) shared identically by the 3D renderer, DRC island extractor, and RS-274X Gerber plotter.

### Pillar 7 — Multi-Unit `ocspec: v2` Device Definitions (`EDA-05`)
- Separate `symbol_units[]` (e.g., `LM358` Unit A, Unit B, Supply), `package.pads[]` (exact pad shape, dimensions, paste/mask expansion, drill), and explicit `pin_to_pad` maps so re-annotating or swapping footprints never silently corrupts nets.

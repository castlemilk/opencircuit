# OpenCircuit Component Datasheet Specification (`ocspec: v2` — v2-alpha1)

**Status:** Alpha (`v2-alpha1`, backwards-compatible with `ocspec: v1`) · **Schema:** [`schema.json`](./schema.json) · **Validator:** `opencircuit-core::component_spec` (13 checks)

---

## Overview

`ocspec: v2` normalizes any real-world electronic component from a vendor PDF datasheet or parametric JSON/YAML dataspec into a single validated definition covering electrical ratings, Monte Carlo process tolerances, thermal impedance, parametric 3D body geometry, and — new in `v2` — **multi-unit logical symbol partitions**, **explicit `pin_to_pad` maps**, and **physical PCB padstacks** (including QFN/WSON exposed thermal pads `EP`).

## New in `ocspec: v2` (Pillar 7)

1. **`symbol_units[]`**: Partition multi-gate ICs (such as dual/quad Op-Amps, logic arrays, or MCU banks) into distinct schematic units (`unit_id`, `name`, `pins[]`) while keeping a single physical package.
2. **`padstacks[]`**: Declare exact physical pad geometry (`pad_id`, `shape`: `rect | round | oval | round_rect | thermal_exposed`, `size_mm: [w, h]`, optional `drill_mm`, `pos_mm: [x, y]`, `solder_mask_expansion_mm`, `paste_ratio`).
3. **`pin_to_pad`**: Explicitly map every logical pin name (and optional `EP`) to a physical `pad_id`, guaranteeing footprint swaps or re-annotation never silently corrupt electrical connectivity.

## 13 Validation Checks Enforced by `validate_component_spec`

1. Schema version (`v1` or `v2`)
2. Core identity (`part_id` slug, `mpn`, `manufacturer`)
3. Electrical rating envelope (`v_supply_min_v <= v_supply_nom_v <= v_supply_max_v <= v_abs_max_v`, positive `i_max_a`, `p_max_w`)
4. Thermal envelope (`temp_min_c < temp_max_c`, realistic `r_theta_ja_c_w`)
5. Process tolerances (`tolerance_pct` in `(0, 50]`, finite `tempco_ppm`)
6. ESD HBM rating (`0.1..50 kV`)
7. MNA simulation model (`primary_value`, `duty_cycle`, `gain`, hex `emission_color`)
8. Manufacturable 3D body dimensions (`dimensions_mm`)
9. Hex package body albedo (`body_color_hex`)
10. Non-empty unique pin numbers & names
11. Minimum terminal count for MNA `simulation.kind`
12. Package name & BOM/datasheet traceability
13. **Pillar 7 (`ocspec: v2`)**: `symbol_units[]` pin ownership & disjointness, `padstacks[]` unique IDs & positive annular rings, and `pin_to_pad` referential integrity.

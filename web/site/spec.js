(() => {
  "use strict";

  const editor = document.getElementById("spec-editor");
  const reportEl = document.getElementById("spec-report");
  const presetBar = document.getElementById("spec-preset-bar");
  const fileLabel = document.getElementById("spec-file-label");
  const statusLabel = document.getElementById("spec-status-label");
  const btnValidate = document.getElementById("btn-spec-validate");
  const btnCompile = document.getElementById("btn-spec-compile");
  const btnCopy = document.getElementById("btn-spec-copy");

  if (!editor || !reportEl) return;

  const VALID_COMPONENT_TYPES = new Set([
    "resistor", "capacitor", "inductor", "voltage_source", "current_source",
    "diode", "led", "mosfet_n", "mosfet_p", "bjt_npn", "op_amp", "switch",
    "logic_and", "logic_or", "logic_not", "logic_nand", "logic_xor",
    "clock", "ground", "probe",
  ]);

  const VALID_STYLES = new Set(["pcb", "breadboard", "perfboard", "flex_fpc"]);
  const VALID_MASKS = new Set([
    "matte_obsidian", "emerald", "cobalt", "crimson", "arctic_white", "amber_polyimide",
  ]);
  const VALID_BODY_STYLES = new Set([
    "ic_module_rf", "ic_package", "smd_chip", "radial_can", "power_tab_to220",
    "led_dome", "axial_body", "shielded_inductor", "terminal_block", "custom_box",
  ]);

  const PRESETS = {
    rf_keepout: {
      label: "llm-4layer-driver.oc.yaml · opencircuit: v1",
      yaml: `opencircuit: v1
id: llm_esp32_4l_driver
name: "ESP32-C3 4-Layer PWM Driver (Sources + Layers + Routing)"
description: "4-layer FR4 board declaring stackup planes, first-class sources, catalog part_ids, pin aliases, and explicit routing rules."
board:
  width_mm: 100
  height_mm: 68
  thickness_mm: 1.6
  layers: 4
  style: pcb
  solder_mask: matte_obsidian
  gnd_copper_pour: true
  keepouts:
    - id: KO1
      label: "2.4GHz BLE Antenna Keepout"
      kind: rf_antenna
      center_mm: { x: 38, y: -22 }
      width_mm: 14
      height_mm: 10
  mounting_holes:
    - id: MH1
      position_mm: { x: -45, y: -29 }
      drill_mm: 3.2
      pad_mm: 6.2
      plated: true
layers:
  - { name: top, role: signal, copper_oz: 1.0, dielectric_mm: 0.2 }
  - { name: inner1, role: ground_plane, net: GND, copper_oz: 1.0 }
  - { name: inner2, role: power_plane, net: V12, copper_oz: 1.0 }
  - { name: bottom, role: signal, copper_oz: 1.0 }
sources:
  V1:
    kind: dc
    voltage: 12V
    position: [-34, 14]
  PWM1:
    kind: pwm
    amplitude: 3.3V
    frequency: 15kHz
    duty_cycle: 0.5
    position: [-34, -14]
components:
  U1:
    part_id: esp32_c3_mini_1
    position: [-14, -14]
  R1:
    type: resistor
    value: 220ohm
    footprint: smd0603
    position: [-2, -10]
  Q1:
    part_id: ao3400a
    position: [12, 0]
  R2:
    type: resistor
    value: 180ohm
    footprint: smd0805
    position: [12, 16]
  LED1:
    type: led
    value: 2.1V
    color: cyan
    footprint: led_smd
    position: [26, 16]
nets:
  V12: [V1.pos, R2.1]
  GATE_SIG: [PWM1.+, R1.1]
  MOS_GATE: [R1.2, Q1.gate]
  LED_A: [R2.2, LED1.anode]
  MOS_DRAIN: [LED1.cathode, Q1.drain]
  GND: [V1.neg, PWM1.-, Q1.source, U1.-]
routing:
  strategy: octilinear
  auto_route: true
  avoid_keepouts: true
  net_rules:
    V12: { layer: inner2, width_mm: 1.15, class: power, via_stitch: true }
    MOS_GATE: { layer: top, width_mm: 0.35, impedance_ohms: 50, clearance_mm: 0.4 }
  diff_pairs:
    - { name: RF_CTRL, pos: GATE_SIG, neg: MOS_GATE, target_zdiff_ohms: 90, spacing_mm: 0.2, width_mm: 0.30, layer: top }
  explicit_traces:
    - { net: MOS_DRAIN, layer: top, width_mm: 1.05, points: [[26, 16], [18, 16], [12, 0]] }
  explicit_vias:
    - { net_name: GND, position_mm: { x: 0, y: 0 }, outer_diameter_mm: 1.1, drill_diameter_mm: 0.5 }`,
    },
    breadboard: {
      label: "breadboard-switch.oc.yaml · opencircuit: v1",
      yaml: `opencircuit: v1
id: breadboard_switch_lab
name: "830-Tie Breadboard LED Toggle Bench"
description: "Solderless protoboard with a live-toggleable Omron tactile switch."
board:
  width_mm: 112
  height_mm: 64
  layers: 2
  style: breadboard
  solder_mask: arctic_white
components:
  V1:
    type: voltage_source
    value: 5V
    position: [-38, 0]
  SW1:
    type: switch
    closed: true
    part_number: B3F-1000
    position: [-12, 0]
  R1:
    type: resistor
    value: 330ohm
    footprint: axial_tht
    position: [12, 0]
  LED1:
    type: led
    value: 2.0
    color: emerald
    footprint: led5mm
    position: [34, 0]
nets:
  VCC: [V1.+, SW1.1]
  SW_OUT: [SW1.2, R1.1]
  LED_A: [R1.2, LED1.A]
  GND: [V1.-, LED1.K]`,
    },
    emc_noise: {
      label: "emc-stress.oc.yaml · opencircuit: v1",
      yaml: `opencircuit: v1
id: emc_noise_probe_bench
name: "RC Low-Pass Filter with Localized 2.4GHz EMI Radiator"
board:
  width_mm: 86
  height_mm: 56
  layers: 4
  style: pcb
  solder_mask: emerald
  gnd_copper_pour: true
components:
  V1:
    type: voltage_source
    value: 3.3V
    frequency: 1kHz
    waveform: sine
    position: [-26, 0]
  R1:
    type: resistor
    value: 1.5kohm
    footprint: smd0603
    position: [-2, 0]
  C1:
    type: capacitor
    value: 100nF
    footprint: smd0603
    position: [20, 0]
nets:
  VIN: [V1.+, R1.1]
  VOUT: [R1.2, C1.+]
  GND: [V1.-, C1.-]
spatial_noise_probes:
  - id: EMI1
    label: "2.4GHz Switching Near-Field"
    kind: emi_radiator
    position_mm: { x: 14, y: 3 }
    radius_mm: 18
    amplitude_v: 1.2
    frequency_hz: 120000
    enabled: true`,
    },
    ocspec_esp32: {
      label: "esp32-c3-mini.ocspec.yaml · ocspec: v1",
      yaml: `ocspec: v1
part_id: esp32_c3_mini
mpn: ESP32-C3-MINI-1-N4
manufacturer: Espressif Systems
name: "ESP32-C3 RISC-V Wi-Fi & BLE 5.0 Module"
category: "MCUs & Wireless"
lifecycle: Active
rohs_compliant: true
lcsc_part: C2838502
unit_price_usd: 1.85
datasheet_url: "https://www.espressif.com/sites/default/files/documentation/esp32-c3-mini-1_datasheet_en.pdf"
simulation:
  kind: clock
  primary_value: 3.3
  secondary_value: 20
  gain: 1
  duty_cycle: 0.5
  waveform: pwm
  esr_ohms: 0.05
  esl_nh: 1.4
ratings:
  v_supply_min_v: 3.0
  v_supply_nom_v: 3.3
  v_supply_max_v: 3.6
  v_abs_max_v: 3.8
  i_max_a: 0.5
  p_max_w: 1.65
  temp_min_c: -40
  temp_max_c: 85
  r_theta_ja_c_w: 42
  esd_hbm_kv: 2.0
tolerances:
  tolerance_pct: 1.0
  tempco_ppm: 25
  distribution: gaussian_3sigma
  technology: "40nm RF CMOS"
package:
  name: "Module 13.2×16.6mm"
  footprint: qfp32
  body_style: ic_module_rf
  dimensions_mm: [13.2, 16.6, 2.4]
  body_color_hex: "#1c2028"
  has_rf_shield: true
  pin_pitch_mm: 0.8
pins:
  - number: 1
    name: 3V3
    pin_type: "Power In"
    description: "3.3V regulated supply rail"
  - number: 2
    name: GND
    pin_type: Power
    description: "Ground reference plane"
    sim_pin: "-"
  - number: 3
    name: GPIO_PWM
    pin_type: "I/O Out"
    description: "Primary timer PWM output"
    sim_pin: "+"`,
    },
  };

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function validateSpecText(text) {
    const lines = text.split(/\r?\n/);
    const checks = [];
    const errors = [];
    const warnings = [];
    const isOcspec = /^\s*ocspec\s*:/m.test(text);
    const isCircuit = /^\s*opencircuit\s*:/m.test(text);

    if (!isOcspec && !isCircuit) {
      errors.push("Missing schema header: expected top-level `opencircuit: v1` or `ocspec: v1`.");
      return { schema: "unknown", valid: false, summary: {}, checks, warnings, errors };
    }

    if (isOcspec) {
      const verMatch = text.match(/^\s*ocspec\s*:\s*["']?([^"'\s#]+)/m);
      if (verMatch && verMatch[1] === "v1") {
        checks.push("Header declares `ocspec: v1`.");
      } else {
        errors.push(`Unsupported ocspec version \`${verMatch ? verMatch[1] : ""}\` (expected \`v1\`).`);
      }

      const requiredTop = ["part_id", "mpn", "manufacturer", "name", "category", "simulation", "ratings", "tolerances", "package", "pins"];
      for (const k of requiredTop) {
        if (new RegExp(`^${k}\\s*:`, "m").test(text)) {
          checks.push(`Required section \`${k}\` present.`);
        } else {
          errors.push(`Missing required ocspec/v1 key \`${k}\`.`);
        }
      }

      const simKind = text.match(/^\s+kind\s*:\s*([a-z0-9_]+)/m)?.[1];
      if (simKind) {
        if (VALID_COMPONENT_TYPES.has(simKind)) {
          checks.push(`Simulation kind \`${simKind}\` maps to native MNA primitive.`);
        } else {
          errors.push(`Unknown \`simulation.kind\`: \`${simKind}\`.`);
        }
      }

      const bodyStyle = text.match(/^\s+body_style\s*:\s*([a-z0-9_]+)/m)?.[1];
      if (bodyStyle) {
        if (VALID_BODY_STYLES.has(bodyStyle)) {
          checks.push(`Parametric 3D \`body_style: ${bodyStyle}\` recognized.`);
        } else {
          errors.push(`Unknown \`package.body_style\`: \`${bodyStyle}\`.`);
        }
      }

      const vMin = Number(text.match(/^\s+v_supply_min_v\s*:\s*([0-9.\-]+)/m)?.[1]);
      const vNom = Number(text.match(/^\s+v_supply_nom_v\s*:\s*([0-9.\-]+)/m)?.[1]);
      const vMax = Number(text.match(/^\s+v_supply_max_v\s*:\s*([0-9.\-]+)/m)?.[1]);
      const vAbs = Number(text.match(/^\s+v_abs_max_v\s*:\s*([0-9.\-]+)/m)?.[1]);
      if ([vMin, vNom, vMax, vAbs].every((n) => !Number.isNaN(n))) {
        if (vMin <= vNom && vNom <= vMax && vMax <= vAbs) {
          checks.push(`Voltage rail ordering monotonic (${vMin}V ≤ ${vNom}V ≤ ${vMax}V ≤ ${vAbs}V abs).`);
        } else {
          errors.push(`Non-monotonic voltage rails: min=${vMin}, nom=${vNom}, max=${vMax}, abs=${vAbs}.`);
        }
      }

      const pinMatches = text.match(/^\s+-\s+number\s*:\s*\d+/gm) || [];
      if (pinMatches.length >= 2) {
        checks.push(`Pinout declares ${pinMatches.length} electrical pins.`);
      } else {
        errors.push("Component must define at least 2 entries under `pins:`.");
      }

      const mpn = text.match(/^mpn\s*:\s*["']?([^"'\n]+)/m)?.[1]?.trim() || "—";
      const pkg = text.match(/^\s+name\s*:\s*["']?([^"'\n]+)/m)?.[1]?.trim() || "—";
      return {
        schema: "ocspec: v1",
        valid: errors.length === 0,
        summary: {
          Schema: "ocspec: v1",
          MPN: mpn,
          "3D Body": bodyStyle || "ic_package",
          Pins: String(pinMatches.length),
        },
        checks,
        warnings,
        errors,
      };
    }

    // opencircuit: v1 validator
    const verMatch = text.match(/^\s*opencircuit\s*:\s*["']?([^"'\s#]+)/m);
    if (verMatch && verMatch[1] === "v1") {
      checks.push("Header declares `opencircuit: v1`.");
    } else {
      errors.push(`Unsupported opencircuit version \`${verMatch ? verMatch[1] : ""}\` (expected \`v1\`).`);
    }

    if (/^name\s*:\s*.+/m.test(text)) {
      checks.push("Circuit `name` is defined.");
    } else {
      errors.push("Missing required top-level `name:` field.");
    }

    const style = text.match(/^\s+style\s*:\s*([a-z0-9_]+)/m)?.[1];
    if (style) {
      if (VALID_STYLES.has(style)) {
        checks.push(`Board substrate \`style: ${style}\` is valid.`);
      } else {
        errors.push(`Invalid \`board.style: ${style}\` (expected pcb, breadboard, perfboard, or flex_fpc).`);
      }
    }

    const mask = text.match(/^\s+solder_mask\s*:\s*([a-z0-9_]+)/m)?.[1];
    if (mask) {
      if (VALID_MASKS.has(mask)) {
        checks.push(`Solder mask \`${mask}\` is valid.`);
      } else {
        errors.push(`Unknown \`board.solder_mask: ${mask}\`.`);
      }
    }

    const width = Number(text.match(/^\s+width_mm\s*:\s*([0-9.\-]+)/m)?.[1]);
    const height = Number(text.match(/^\s+height_mm\s*:\s*([0-9.\-]+)/m)?.[1]);
    if (!Number.isNaN(width) && width <= 0) errors.push("`board.width_mm` must be > 0.");
    if (!Number.isNaN(height) && height <= 0) errors.push("`board.height_mm` must be > 0.");

    // Extract component & source IDs and check types / catalog part_ids / layers / routing
    const compIds = new Set();
    let section = "";
    let currentComp = "";
    let netCount = 0;
    let sourceCount = 0;
    let layerCount = 0;
    let catalogPartCount = 0;
    let hasRouting = false;
    let hasGndNet = false;
    let keepoutCount = 0;
    let noiseCount = 0;

    for (let i = 0; i < lines.length; i++) {
      const line = lines[i];
      if (/^[a-zA-Z0-9_]+\s*:/.test(line)) {
        section = line.split(":")[0].trim();
        currentComp = "";
        if (section === "routing") hasRouting = true;
        continue;
      }
      if (section === "board") {
        if (/^\s+-\s+id\s*:\s*KO/i.test(line)) keepoutCount++;
      } else if (section === "layers") {
        if (/^\s+-\s*\{?\s*name\s*:/i.test(line)) layerCount++;
      } else if (section === "spatial_noise_probes") {
        if (/^\s+-\s+id\s*:/i.test(line)) noiseCount++;
      } else if (section === "sources") {
        const sm = line.match(/^  ([A-Za-z0-9_]+)\s*:/);
        if (sm) {
          compIds.add(sm[1]);
          sourceCount++;
        }
      } else if (section === "components") {
        const cm = line.match(/^  ([A-Za-z0-9_]+)\s*:/);
        if (cm) {
          currentComp = cm[1];
          compIds.add(currentComp);
          if (/part_id\s*:/.test(line)) catalogPartCount++;
        } else if (currentComp) {
          if (/^    part_id\s*:/.test(line)) catalogPartCount++;
          const tm = line.match(/^    type\s*:\s*([a-z0-9_]+)/);
          if (tm) {
            if (!VALID_COMPONENT_TYPES.has(tm[1])) {
              errors.push(`Line ${i + 1}: Component \`${currentComp}\` has unknown type \`${tm[1]}\`.`);
            }
          }
        }
      } else if (section === "nets") {
        const nm = line.match(/^  ([A-Za-z0-9_\-+]+)\s*:\s*\[([^\]]*)\]/);
        if (nm) {
          netCount++;
          const netName = nm[1];
          if (netName.toUpperCase() === "GND" || netName === "0") hasGndNet = true;
          const refs = nm[2].split(",").map((s) => s.trim()).filter(Boolean);
          if (refs.length < 2) {
            warnings.push(`Net \`${netName}\` has fewer than 2 connected pins (single-pin stub).`);
          }
          for (const ref of refs) {
            const dotIdx = ref.indexOf(".");
            if (dotIdx <= 0 || dotIdx === ref.length - 1) {
              errors.push(`Line ${i + 1}: Invalid PinRef \`${ref}\` in net \`${netName}\` (expected DESIGNATOR.PIN).`);
            } else {
              const des = ref.slice(0, dotIdx);
              if (compIds.size > 0 && !compIds.has(des)) {
                errors.push(`Line ${i + 1}: Net \`${netName}\` references undeclared component \`${des}\`.`);
              }
            }
          }
        }
      }
    }

    if (layerCount > 0) {
      checks.push(`Declared ${layerCount}-layer structured copper stackup (\`layers:\`).`);
    }
    if (sourceCount > 0) {
      checks.push(`Declared ${sourceCount} first-class excitation source(s) (\`sources:\`).`);
    }
    if (compIds.size > 0) {
      checks.push(`Parsed ${compIds.size} total component/source designators${catalogPartCount > 0 ? ` (${catalogPartCount} via 100-part catalog \`part_id\`)` : ""}.`);
    } else {
      warnings.push("No components or sources declared.");
    }
    if (hasRouting) {
      checks.push("Declarative `routing:` block present (net_rules / diff_pairs / explicit_traces).");
    }

    if (netCount > 0) {
      checks.push(`Validated ${netCount} electrical nets and pin cross-references.`);
    }
    if (!hasGndNet) {
      warnings.push("No `GND` (or `0`) reference net found — MNA solver requires a ground node.");
    } else {
      checks.push("Ground reference net (`GND`) present for MNA matrix conditioning.");
    }
    if (keepoutCount > 0) {
      checks.push(`Declared ${keepoutCount} keepout zone(s) for DRC-301 detour routing.`);
    }
    if (noiseCount > 0) {
      checks.push(`Declared ${noiseCount} spatial EMC/thermal noise emitter(s).`);
    }

    return {
      schema: "opencircuit: v1",
      valid: errors.length === 0,
      summary: {
        Schema: "opencircuit: v1",
        Substrate: style || "pcb",
        Components: String(compIds.size),
        Nets: String(netCount),
      },
      checks,
      warnings,
      errors,
    };
  }

  function renderReport(res, extraJson) {
    if (statusLabel) {
      statusLabel.textContent = res.valid ? `Valid ${res.schema}` : `${res.errors.length} schema issue(s)`;
    }
    const kvHtml = Object.entries(res.summary || {}).map(([k, v]) => `
      <div><dt>${escapeHtml(k)}</dt><dd>${escapeHtml(v)}</dd></div>
    `).join("");

    const items = [
      ...res.errors.map((m) => `<li class="is-err"><strong>Error:</strong> ${escapeHtml(m)}</li>`),
      ...res.warnings.map((m) => `<li class="is-warn"><strong>Warning:</strong> ${escapeHtml(m)}</li>`),
      ...res.checks.map((m) => `<li>${escapeHtml(m)}</li>`),
    ].join("");

    reportEl.innerHTML = `
      <div class="rep-banner ${res.valid ? "ok" : "err"}">
        ${res.valid
          ? `Schema valid (${escapeHtml(res.schema)}) · ${res.checks.length} checks passed${res.warnings.length ? ` · ${res.warnings.length} warning(s)` : ""}`
          : `Validation failed · ${res.errors.length} error(s) found`}
      </div>
      ${kvHtml ? `<dl class="rep-summary-kv">${kvHtml}</dl>` : ""}
      <ul class="rep-list">${items}</ul>
      ${extraJson ? `<pre class="rep-pre">${escapeHtml(extraJson)}</pre>` : ""}
    `;
  }

  function loadPreset(key) {
    const p = PRESETS[key];
    if (!p) return;
    editor.value = p.yaml;
    if (fileLabel) fileLabel.textContent = p.label;
    if (btnCopy) btnCopy.textContent = "Copy YAML";
    for (const btn of presetBar.querySelectorAll(".spec-pill")) {
      const act = btn.dataset.preset === key;
      btn.classList.toggle("active", act);
      btn.setAttribute("aria-pressed", act ? "true" : "false");
    }
    renderReport(validateSpecText(editor.value));
  }

  presetBar?.addEventListener("click", (e) => {
    const btn = e.target.closest(".spec-pill");
    if (!btn) return;
    loadPreset(btn.dataset.preset);
  });

  btnValidate?.addEventListener("click", () => {
    renderReport(validateSpecText(editor.value));
  });

  btnCopy?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(editor.value);
      btnCopy.textContent = "Copied";
    } catch {
      btnCopy.textContent = "Copy ready";
    }
  });
  btnCopy?.addEventListener("blur", () => {
    btnCopy.textContent = "Copy YAML";
  });

  btnCompile?.addEventListener("click", async () => {
    const localRes = validateSpecText(editor.value);
    if (localRes.schema === "ocspec: v1") {
      renderReport(localRes, JSON.stringify({
        note: "ocspec/v1 component specs are validated via `opencircuit-engine spec validate <file.ocspec.yaml>` or MCP tool `ingest_datasheet_to_spec`.",
        status: localRes.valid ? "valid_ocspec_v1" : "invalid_ocspec_v1",
      }, null, 2));
      return;
    }

    if (statusLabel) statusLabel.textContent = "Compiling on :8080/mcp…";
    try {
      const resp = await fetch("http://127.0.0.1:8080/mcp", {
        method: "POST",
        headers: { "Content-Type": "application/json", "Accept": "application/json" },
        body: JSON.stringify({
          jsonrpc: "2.0",
          id: Date.now(),
          method: "tools/call",
          params: {
            name: "build_and_verify_circuit",
            arguments: { yaml_source: editor.value, auto_fix_drc: true, run_simulation: true },
          },
        }),
      });
      const json = await resp.json();
      const sc = json?.result?.structuredContent || json?.result || json;
      renderReport(localRes, JSON.stringify(sc, null, 2));
      if (statusLabel) statusLabel.textContent = `Compiled on :8080 (${resp.status} OK)`;
    } catch (err) {
      renderReport(localRes, JSON.stringify({
        gateway: "http://127.0.0.1:8080/mcp unreachable",
        hint: "Start the local Connect-Go gateway with `task up:web` to test live Rust compilation from your browser.",
        detail: err.message,
      }, null, 2));
    }
  });

  // Highlight active TOC item on scroll
  const tocLinks = Array.from(document.querySelectorAll(".spec-toc nav a"));
  const sections = tocLinks
    .map((a) => document.querySelector(a.getAttribute("href")))
    .filter(Boolean);

  if ("IntersectionObserver" in window && sections.length) {
    const io = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          const id = "#" + entry.target.id;
          for (const a of tocLinks) {
            a.classList.toggle("is-active", a.getAttribute("href") === id);
          }
        }
      }
    }, { rootMargin: "-20% 0px -65% 0px" });
    for (const s of sections) io.observe(s);
  }

  loadPreset("rf_keepout");
})();

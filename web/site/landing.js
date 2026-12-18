(() => {
  "use strict";

  // 1. Interactive Render Optics & Hardware Platform Preview (Section 3)
  const previewImg = document.getElementById("stage-preview-img");
  const previewCap = document.getElementById("stage-preview-caption");
  const allChoiceBtns = Array.from(document.querySelectorAll(".choice-btn"));
  const resetBtn = document.getElementById("btn-stage-reset");

  const DEFAULT_IMG = "./site/media/seam-studio-pbr.jpg";
  const DEFAULT_CAP =
    "Studio PBR — Physically shaded FR4 solder mask, brushed ENIG gold pads, and optical LED bloom.";

  function selectChoice(btn) {
    if (!btn || !previewImg || !previewCap) return;
    for (const b of allChoiceBtns) b.classList.toggle("active", b === btn);
    const nextSrc = btn.dataset.img;
    const nextCap = btn.dataset.cap;
    if (nextSrc) previewImg.src = nextSrc;
    if (nextCap) previewCap.textContent = nextCap;
  }

  for (const btn of allChoiceBtns) {
    btn.addEventListener("click", () => selectChoice(btn));
  }

  resetBtn?.addEventListener("click", () => {
    const first = document.querySelector("#shader-choices .choice-btn");
    if (first) {
      selectChoice(first);
    } else if (previewImg && previewCap) {
      previewImg.src = DEFAULT_IMG;
      previewCap.textContent = DEFAULT_CAP;
    }
  });

  // 2. Real Verified Polyglot SDK & 20-Tool MCP Workbench (Section 7)
  const SNIPPETS = {
    yaml: {
      file: "mosfet_driver.oc.yaml",
      code: `opencircuit: v1
name: MOSFET PWM LED Driver
board:
  width_mm: 96
  height_mm: 64
  layers: 4
  solder_mask: matte_obsidian
  keepouts:
    - id: KO1
      label: 2.4GHz RF Antenna
      kind: rf_antenna
      center_mm: { x: 36, y: -23.5 }
      width_mm: 17
      height_mm: 11
components:
  V1:  { type: voltage_source, value: 12V, position: [-34, -18] }
  CLK1: { type: clock, value: 5V, frequency: 3Hz, waveform: pwm, duty_cycle: 0.5 }
  Q1:  { type: mosfet_n, part_number: IRLZ44N, position: [-2, 6] }
  R4:  { type: resistor, value: 220R, position: [14, -18] }
  LED1: { type: led, value: 2.1V, color: "#ff9a1f", position: [24, -18] }
nets:
  VCC_12V: [V1.+, R4.1]
  GATE:    [CLK1.OUT, Q1.G]
  DRAIN:   [LED1.K, Q1.D]
  GND:     [V1.-, CLK1.GND, Q1.S]`,
    },
    ts: {
      file: "build_and_audit.ts",
      code: `import { CircuitBuilder, OpenCircuitClient } from "@opencircuit/sdk";

const yaml = new CircuitBuilder("5V Buck Power Stage")
  .board(96, 62, 4, "amber_polyimide")
  .addVoltageSource("V1", 12, { x: -34, y: -14 })
  .addResistor("R1", "47R", { x: 24, y: -12 })
  .connect("VCC_12V", "V1.+", "R1.1")
  .connect("GND", "V1.-", "R1.2")
  .toYaml();

const client = new OpenCircuitClient("http://127.0.0.1:8080");
await client.callMcpTool("compile_yaml_circuit", { yaml_source: yaml });
const review = await client.callMcpTool("generate_design_review", {});
console.log(review.sign_off_status, review.readiness_score);`,
    },
    py: {
      file: "emc_characterization.py",
      code: `from opencircuit import CircuitBuilder, OpenCircuitClient

client = OpenCircuitClient("http://127.0.0.1:8080")
client.call_mcp_tool("load_preset", {"preset_id": "mosfet_led_driver"})

# Add corner M3 mounting holes & drop a localized EMI radiator on the board
client.call_mcp_tool("add_mounting_holes", {"preset": "corners_m3"})
client.call_mcp_tool("add_noise_emitter", {
    "kind": "emi_radiator",
    "x_mm": 12.0,
    "y_mm": -6.0,
    "amplitude_v": 2.4,
    "radius_mm": 16.0,
})

perf = client.call_mcp_tool("analyze_circuit_performance", {})
print(f"Health: {perf['overall_score']}/100  Worst SNR: {perf['worst_snr_db']:.1f} dB")`,
    },
    go: {
      file: "main.go",
      code: `package main

import (
    "context"
    "fmt"
    "github.com/opencircuit/opencircuit/sdks/go/opencircuit"
)

func main() {
    ctx := context.Background()
    client := opencircuit.NewClient("http://127.0.0.1:8080")

    z, _ := client.CalculateImpedance(ctx, opencircuit.ImpedanceRequest{
        Topology: "microstrip", WidthMM: 0.35, DielectricHMM: 0.20, EpsilonR: 4.2,
    })
    fmt.Printf("50-ohm check: Z0=%.1f Ohm  Zdiff=%.1f Ohm\\n", z.Z0Ohms, z.ZDiffOhms)

    res, _ := client.CallMCPTool(ctx, "auto_fix_drc", map[string]any{})
    fmt.Println("DRC auto-fix:", res)
}`,
    },
    mcp: {
      file: "mcp_config.json",
      code: `{
  "mcpServers": {
    "opencircuit": {
      "command": "opencircuit-engine",
      "args": ["mcp"]
    }
  }
}

// Streamable HTTP MCP (auto-syncs edits to 3D WebGPU Studio via SSE):
// POST http://127.0.0.1:8080/mcp
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "add_keepout_zone",
    "arguments": {
      "kind": "rf_antenna",
      "label": "2.4GHz BLE Antenna",
      "x_mm": 34, "y_mm": -20, "width_mm": 16, "height_mm": 11
    }
  }
}`,
    },
  };

  const codeTabs = Array.from(document.querySelectorAll("#sdk-tabs .code-tab"));
  const codeFile = document.getElementById("code-filename");
  const codeDisplay = document.querySelector("#code-display code");
  const copyBtn = document.getElementById("btn-copy-code");
  let activeLang = "yaml";

  function renderCode(lang) {
    const entry = SNIPPETS[lang] || SNIPPETS.yaml;
    activeLang = lang;
    for (const tab of codeTabs) {
      const on = tab.dataset.lang === lang;
      tab.classList.toggle("active", on);
      tab.setAttribute("aria-selected", String(on));
    }
    if (codeFile) codeFile.textContent = entry.file;
    if (codeDisplay) codeDisplay.textContent = entry.code;
  }

  for (const tab of codeTabs) {
    tab.addEventListener("click", () => renderCode(tab.dataset.lang));
  }

  copyBtn?.addEventListener("click", async () => {
    const text = SNIPPETS[activeLang]?.code || "";
    try {
      await navigator.clipboard.writeText(text);
      copyBtn.textContent = "Copied";
      setTimeout(() => {
        copyBtn.textContent = "Copy snippet";
      }, 1500);
    } catch {
      copyBtn.textContent = "Select to copy";
    }
  });

  renderCode("yaml");

  // Respect prefers-reduced-motion on looping WebGPU demo videos
  if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    for (const v of document.querySelectorAll("video.live-clip")) {
      v.pause();
      v.removeAttribute("autoplay");
    }
  }
})();

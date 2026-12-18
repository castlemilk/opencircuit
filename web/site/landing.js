(() => {
  "use strict";

  const reducedMotion = () =>
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const finePointer = () =>
    window.matchMedia("(hover: hover) and (pointer: fine)").matches;

  // 1. Subtle 3D Pointer Parallax on Exploded Hero PCB (page's single pointer effect)
  const heroStage = document.getElementById("hero-tilt-stage");
  if (heroStage && finePointer() && !reducedMotion()) {
    const heroSection = document.getElementById("hero");
    heroSection?.addEventListener("pointermove", (e) => {
      const rect = heroStage.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const nx = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / rect.width - 0.5) * 2));
      const ny = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / rect.height - 0.5) * 2));
      heroStage.style.setProperty("--tilt-x", `${(-ny * 4.2).toFixed(2)}deg`);
      heroStage.style.setProperty("--tilt-y", `${(nx * 4.8).toFixed(2)}deg`);
    });
    heroSection?.addEventListener("pointerleave", () => {
      heroStage.style.setProperty("--tilt-x", "0deg");
      heroStage.style.setProperty("--tilt-y", "0deg");
    });
  }

  // 2. Sync Chapter Progress Meter for data-scroll="steps"
  const chapterItems = Array.from(document.querySelectorAll("#workflow [data-step]"));
  const chapterCounter = document.getElementById("chapter-counter");
  const chapterBar = document.getElementById("chapter-bar");
  if (chapterItems.length && chapterCounter && chapterBar) {
    const syncChapterMeter = () => {
      const idx = Math.max(
        0,
        chapterItems.findIndex((item) => item.classList.contains("is-active"))
      );
      chapterCounter.textContent = `${idx + 1} / ${chapterItems.length}`;
      chapterBar.style.setProperty("--bar-scale", String((idx + 1) / chapterItems.length));
    };
    const obs = new MutationObserver(syncChapterMeter);
    for (const item of chapterItems) {
      obs.observe(item, { attributes: true, attributeFilter: ["class"] });
    }
    syncChapterMeter();
  }

  // 3. THE BIG MOMENT: Self-Hosted Window-Names-Its-Parts (3D CSS Depth Lift-Apart)
  const anatomy = document.getElementById("studio-anatomy");
  const wnTrack = document.getElementById("wn-track");
  const wnWindow = document.getElementById("wn-window");
  const wnSlots = Array.from(document.querySelectorAll("#wn-list .wn-slot"));
  const wnParts = Array.from(document.querySelectorAll("#wn-window .wn-part[data-part]"));

  if (anatomy && wnTrack && wnWindow && wnParts.length) {
    const LIFTS = [0, 26, 64, 108, 152];
    const partMap = new Map(wnParts.map((el) => [el.dataset.part, el]));
    const slotMap = new Map(wnSlots.map((el) => [el.dataset.part, el]));
    const order = wnSlots.map((el) => el.dataset.part).filter((k) => partMap.has(k));

    const easeOutCubic = (t) => 1 - Math.pow(1 - Math.max(0, Math.min(1, t)), 3);
    const seg = (p, a, b) => Math.max(0, Math.min(1, (p - a) / (b - a)));

    // Hover & click inspection works even at rest or on mobile
    const focusPart = (key) => {
      for (const [k, el] of partMap) el.classList.toggle("is-lit", k === key);
      for (const [k, el] of slotMap) el.classList.toggle("is-active", k === key);
    };
    for (const [key, el] of partMap) {
      el.addEventListener("pointerenter", () => focusPart(key));
      el.addEventListener("click", () => focusPart(key));
    }
    for (const [key, el] of slotMap) {
      el.addEventListener("pointerenter", () => focusPart(key));
      el.addEventListener("click", () => focusPart(key));
    }

    const desktopQ = window.matchMedia("(min-width: 1100px)");
    const isStill = /HeadlessChrome/.test(navigator.userAgent) && document.documentElement.dataset.motion !== "live";

    const applyAnatomyProgress = (p) => {
      const tipIn = easeOutCubic(seg(p, 0.0, 0.2));
      const tipOut = easeOutCubic(seg(p, 0.82, 1.0));
      const tiltAmt = Math.max(0, tipIn - tipOut);

      const scale = 1 - 0.075 * tiltAmt;
      const rx = 11.5 * tiltAmt;
      const ry = -5.5 * tiltAmt;
      wnWindow.style.setProperty("--wn-scale", scale.toFixed(4));
      wnWindow.style.setProperty("--wn-rx", `${rx.toFixed(2)}deg`);
      wnWindow.style.setProperty("--wn-ry", `${ry.toFixed(2)}deg`);

      for (const el of wnParts) {
        const tier = Number(el.dataset.tier || 1);
        const liftStart = 0.02 + (tier - 1) * 0.03;
        const liftIn = easeOutCubic(seg(p, liftStart, liftStart + 0.16));
        const settleStart = 0.82 + (4 - tier) * 0.015;
        const liftOut = easeOutCubic(seg(p, settleStart, settleStart + 0.13));
        const up = Math.max(0, liftIn - liftOut);
        const z = (LIFTS[tier] || 26) * up;
        el.style.setProperty("--wn-up", up.toFixed(3));
        el.style.setProperty("--wn-z", `${z.toFixed(1)}px`);
      }

      // Sweep through parts sequentially from p = 0.04 to 0.78 so the list never starts bare
      const sweep = seg(p, 0.04, 0.78);
      const count = order.length;
      const activeIdx = sweep > 0 && sweep < 1 ? Math.min(count - 1, Math.floor(sweep * count)) : (p <= 0.04 ? 0 : -1);

      order.forEach((key, idx) => {
        const threshold = idx === 0 ? 0 : (idx + 0.15) / count;
        const arrived = sweep >= threshold || p >= 0.78 || idx < 2;
        const slot = slotMap.get(key);
        const part = partMap.get(key);
        slot?.classList.toggle("is-in", arrived);
        slot?.classList.toggle("is-active", idx === activeIdx);
        part?.classList.toggle("is-lit", idx === activeIdx);
      });
    };

    const syncLiveMode = () => {
      const live = desktopQ.matches && !reducedMotion() && !isStill;
      anatomy.classList.toggle("is-live", live);
      if (!live) {
        wnWindow.style.setProperty("--wn-scale", "1");
        wnWindow.style.setProperty("--wn-rx", "0deg");
        wnWindow.style.setProperty("--wn-ry", "0deg");
        for (const el of wnParts) {
          el.style.setProperty("--wn-up", "0");
          el.style.setProperty("--wn-z", "0px");
          el.classList.remove("is-lit");
        }
        for (const s of wnSlots) {
          s.classList.add("is-in");
          s.classList.remove("is-active");
        }
      }
    };

    const updateAnatomyNow = () => {
      if (!anatomy.classList.contains("is-live")) return;
      const rect = wnTrack.getBoundingClientRect();
      const travel = Math.max(1, rect.height - window.innerHeight);
      const p = Math.max(0, Math.min(1, -rect.top / travel));
      applyAnatomyProgress(p);
    };

    syncLiveMode();
    updateAnatomyNow();
    window.addEventListener("scroll", updateAnatomyNow, { passive: true });
    window.addEventListener("resize", () => {
      syncLiveMode();
      updateAnatomyNow();
    });
  }

  // 4. Interactive Render Optics & Hardware Platform Preview (Crossfade + Sliding Tabs)
  const previewImg = document.getElementById("stage-preview-img");
  const previewCap = document.getElementById("stage-preview-caption");
  const viewport = document.getElementById("stage-viewport");
  const shaderBtns = Array.from(document.querySelectorAll("#shader-choices .choice-btn"));
  const substrateBtns = Array.from(document.querySelectorAll("#substrate-choices .choice-btn"));
  const allChoiceBtns = [...shaderBtns, ...substrateBtns];
  const resetBtn = document.getElementById("btn-stage-reset");

  function selectChoice(btn) {
    if (!btn || !previewImg || !previewCap) return;
    for (const b of allChoiceBtns) {
      const on = b === btn;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    }
    const nextSrc = btn.dataset.img;
    const nextCap = btn.dataset.cap;
    if (nextSrc && previewImg.getAttribute("src") !== nextSrc) {
      if (viewport && !reducedMotion()) {
        viewport.classList.add("is-swapping");
        previewImg.addEventListener(
          "load",
          () => viewport.classList.remove("is-swapping"),
          { once: true }
        );
      }
      previewImg.src = nextSrc;
      if (previewImg.complete) viewport?.classList.remove("is-swapping");
    }
    if (nextCap) previewCap.textContent = nextCap;
  }

  for (const btn of allChoiceBtns) {
    btn.addEventListener("click", () => selectChoice(btn));
  }

  resetBtn?.addEventListener("click", () => {
    if (shaderBtns[0]) selectChoice(shaderBtns[0]);
  });

  // 5. Explicit Play/Pause Control + Intersection Playback on WebGPU Demo Video
  const clipButtons = Array.from(document.querySelectorAll("[data-video-toggle]"));
  for (const btn of clipButtons) {
    const vid = document.getElementById(btn.dataset.videoToggle || "");
    if (!vid) continue;
    let userPaused = false;

    const syncBtn = () => {
      const playing = !vid.paused && !vid.ended;
      btn.setAttribute("aria-pressed", String(playing));
      btn.textContent = playing ? "Pause clip" : "Play clip";
      btn.setAttribute("aria-label", playing ? "Pause oscilloscope demo video" : "Play oscilloscope demo video");
    };

    btn.addEventListener("click", () => {
      if (vid.paused) {
        userPaused = false;
        vid.play().then(syncBtn).catch(syncBtn);
      } else {
        userPaused = true;
        vid.pause();
        syncBtn();
      }
    });

    vid.addEventListener("play", syncBtn);
    vid.addEventListener("pause", syncBtn);

    if (!reducedMotion() && "IntersectionObserver" in window && !/HeadlessChrome/.test(navigator.userAgent)) {
      const io = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (entry.isIntersecting && !userPaused) {
              vid.play().catch(() => {});
            } else if (!entry.isIntersecting && !vid.paused) {
              vid.pause();
            }
          }
        },
        { threshold: 0.35 }
      );
      io.observe(vid);
    }
  }

  // 6. Real Verified Polyglot SDK & 20-Tool MCP Workbench (Zero timed text mutations)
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
  const codePre = document.getElementById("code-display");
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
    if (copyBtn) copyBtn.textContent = "Copy snippet";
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
      copyBtn.textContent = "Copied to clipboard";
    } catch {
      copyBtn.textContent = "Select code to copy";
    }
  });
  copyBtn?.addEventListener("blur", () => {
    if (copyBtn.textContent !== "Copy snippet") copyBtn.textContent = "Copy snippet";
  });

  renderCode("yaml");
})();

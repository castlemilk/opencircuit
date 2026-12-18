(() => {
  "use strict";

  const osBanner = document.getElementById("st-os-banner");
  const osTabs = document.getElementById("st-os-tabs");
  const cmdMeta = document.getElementById("st-cmd-meta");
  const cmdCode = document.getElementById("st-cmd-code");
  const gpuTag = document.getElementById("dl-gpu-tag");
  const copyBtn = document.getElementById("btn-st-copy");
  const stageImg = document.getElementById("st-stage-img");
  const stageTitle = document.getElementById("st-stage-title");
  const stageNote = document.getElementById("st-stage-note");

  const OS_CONFIGS = {
    macos: {
      meta: "macOS (Apple Silicon & Intel) · wgpu Metal backend",
      tag: "Metal · arm64 & x86_64",
      cmd: `# Clone and bootstrap Rust + WASM + Connect-Go toolchains
git clone https://github.com/castlemilk/opencircuit.git
cd opencircuit

# Launch Native Rust Desktop Studio (release build, Metal GPU)
task rust:desktop:release

# Or run the full stack (Rust Engine + Gateway + Desktop UI)
task up:release`,
    },
    linux: {
      meta: "Linux (x86_64 & arm64 · Wayland / X11) · wgpu Vulkan backend",
      tag: "Vulkan · Wayland & X11",
      cmd: `# Clone and build native Rust Desktop Studio (Vulkan / OpenGL)
git clone https://github.com/castlemilk/opencircuit.git
cd opencircuit

cargo run --release --manifest-path crates/Cargo.toml -p opencircuit-desktop

# Or launch Browser WebGPU Studio + MCP gateway locally
task up:web`,
    },
    windows: {
      meta: "Windows 10 / 11 (x86_64) · wgpu DirectX 12 & Vulkan backend",
      tag: "DX12 / Vulkan · x86_64",
      cmd: `# Clone and build native Rust Desktop Studio (DX12 / Vulkan)
git clone https://github.com/castlemilk/opencircuit.git
cd opencircuit

cargo run --release --manifest-path crates/Cargo.toml -p opencircuit-desktop

# Or run the Browser Studio & Connect-Go MCP gateway
task up:web`,
    },
  };

  function detectOS() {
    const ua = navigator.userAgent || "";
    const plat = navigator.platform || "";
    if (/Win/i.test(plat) || /Windows/i.test(ua)) return "windows";
    if (/Linux/i.test(plat) && !/Android/i.test(ua)) return "linux";
    return "macos";
  }

  function setOS(osKey) {
    const cfg = OS_CONFIGS[osKey] || OS_CONFIGS.macos;
    if (cmdMeta) cmdMeta.textContent = cfg.meta;
    if (cmdCode) cmdCode.textContent = cfg.cmd;
    if (gpuTag) gpuTag.textContent = cfg.tag;
    if (copyBtn) copyBtn.textContent = "Copy commands";
    if (osTabs) {
      for (const btn of osTabs.querySelectorAll(".st-os-btn")) {
        const act = btn.dataset.os === osKey;
        btn.classList.toggle("active", act);
        btn.setAttribute("aria-pressed", act ? "true" : "false");
      }
    }
  }

  const detected = detectOS();
  setOS(detected);

  if (osBanner) {
    const webgpuAvail = typeof navigator !== "undefined" && "gpu" in navigator;
    const osLabel = detected === "macos" ? "macOS" : detected === "linux" ? "Linux" : "Windows";
    osBanner.textContent = webgpuAvail
      ? `Detected ${osLabel} with WebGPU enabled — Browser Studio runs at native GPU speed, or install the ${OS_CONFIGS[detected].tag} desktop build below.`
      : `Detected ${osLabel} — Browser Studio runs automatically via WebGL2, or install the native ${OS_CONFIGS[detected].tag} desktop build below.`;
  }

  osTabs?.addEventListener("click", (e) => {
    const btn = e.target.closest(".st-os-btn");
    if (!btn) return;
    setOS(btn.dataset.os);
  });

  copyBtn?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(cmdCode?.textContent || "");
      copyBtn.textContent = "Copied";
    } catch {
      copyBtn.textContent = "Copy ready";
    }
  });
  copyBtn?.addEventListener("blur", () => {
    copyBtn.textContent = "Copy commands";
  });

  // Interactive Optics + Substrate preview switcher
  const allPicks = Array.from(document.querySelectorAll(".st-pick"));
  for (const btn of allPicks) {
    btn.addEventListener("click", () => {
      for (const other of allPicks) {
        const active = other === btn;
        other.classList.toggle("active", active);
        other.setAttribute("aria-pressed", active ? "true" : "false");
      }
      if (stageImg && btn.dataset.img) {
        stageImg.src = btn.dataset.img;
        stageImg.alt = `OpenCircuit Studio — ${btn.dataset.title || ""}`;
      }
      if (stageTitle && btn.dataset.title) {
        stageTitle.textContent = btn.dataset.title;
      }
      if (stageNote && btn.dataset.note) {
        stageNote.textContent = btn.dataset.note;
      }
    });
  }

  // Video play/pause controls + prefers-reduced-motion respect
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  for (const toggleBtn of document.querySelectorAll(".st-vid-toggle")) {
    const vid = document.getElementById(toggleBtn.dataset.video);
    if (!vid) continue;
    if (reducedMotion) {
      vid.pause();
      toggleBtn.textContent = "Play clip";
    }
    toggleBtn.addEventListener("click", () => {
      if (vid.paused) {
        vid.play().catch(() => {});
        toggleBtn.textContent = "Pause clip";
      } else {
        vid.pause();
        toggleBtn.textContent = "Play clip";
      }
    });
  }
})();

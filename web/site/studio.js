(() => {
  "use strict";

  const osBanner = document.getElementById("st-os-banner");
  const osTabs = document.getElementById("st-os-tabs");
  const cmdMeta = document.getElementById("st-cmd-meta");
  const cmdCode = document.getElementById("st-cmd-code");
  const gpuTag = document.getElementById("dl-gpu-tag");
  const copyBtn = document.getElementById("btn-st-copy");
  const dlPrimary = document.getElementById("st-dl-primary");
  const dlSecondary = document.getElementById("st-dl-secondary");
  const dlExtras = document.getElementById("st-dl-extras");
  const stageImg = document.getElementById("st-stage-img");
  const stageTitle = document.getElementById("st-stage-title");
  const stageNote = document.getElementById("st-stage-note");

  const VERSION = "0.10.0-beta.1";
  const REL_BASE = `https://github.com/castlemilk/opencircuit/releases/download/v${VERSION}`;

  const OS_CONFIGS = {
    macos: {
      meta: `macOS (Apple Silicon & Intel) · v${VERSION} · Metal`,
      tag: "Metal · arm64 & x64",
      primary: {
        label: "Download macOS Apple Silicon (.dmg)",
        href: `${REL_BASE}/opencircuit-v${VERSION}-macos-arm64.dmg`,
      },
      secondary: {
        label: "macOS Intel (.dmg)",
        href: `${REL_BASE}/opencircuit-v${VERSION}-macos-x64.dmg`,
      },
      extrasHtml: `CLI + Server archives: <a href="${REL_BASE}/opencircuit-v${VERSION}-macos-arm64.tar.gz">arm64.tar.gz</a> · <a href="${REL_BASE}/opencircuit-v${VERSION}-macos-x64.tar.gz">x64.tar.gz</a> · <a href="${REL_BASE}/SHA256SUMS.txt">SHA256SUMS.txt</a>`,
      cmd: `# Download, verify SHA-256, and install Studio + CLI + MCP server
curl -fsSL https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.sh | sh

# Launch native Desktop Studio or register with Claude Code
opencircuit-desktop
claude mcp add opencircuit -- opencircuit-engine mcp`,
    },
    linux: {
      meta: `Linux (x86_64 & ARM64 · Wayland / X11) · v${VERSION} · Vulkan`,
      tag: "Vulkan · Wayland & X11",
      primary: {
        label: "Download Linux x86_64 (.tar.gz)",
        href: `${REL_BASE}/opencircuit-v${VERSION}-linux-x64.tar.gz`,
      },
      secondary: {
        label: "Linux ARM64 (.tar.gz)",
        href: `${REL_BASE}/opencircuit-v${VERSION}-linux-arm64.tar.gz`,
      },
      extrasHtml: `Includes desktop binary, CLI/MCP, gateway &amp; <code>install-local.sh</code> · <a href="${REL_BASE}/SHA256SUMS.txt">SHA256SUMS.txt</a>`,
      cmd: `# Download, verify SHA-256, install into ~/.local/bin & register desktop launcher
curl -fsSL https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.sh | sh

# Launch native Desktop Studio or register with Claude Code
opencircuit-desktop
claude mcp add opencircuit -- opencircuit-engine mcp`,
    },
    windows: {
      meta: `Windows 10 / 11 (x86_64) · v${VERSION} · DX12 / Vulkan`,
      tag: "DX12 / Vulkan · x64",
      primary: {
        label: "Download Windows x86_64 (.zip)",
        href: `${REL_BASE}/opencircuit-v${VERSION}-windows-x64.zip`,
      },
      secondary: null,
      extrasHtml: `Portable zip with <code>opencircuit-desktop.exe</code>, CLI/MCP &amp; gateway · <a href="${REL_BASE}/SHA256SUMS.txt">SHA256SUMS.txt</a>`,
      cmd: `# PowerShell: download, verify SHA-256, add to PATH & create Start Menu shortcut
irm https://raw.githubusercontent.com/castlemilk/opencircuit/main/scripts/install.ps1 | iex

# Launch native Desktop Studio or register with Claude Code
opencircuit-desktop.exe
claude mcp add opencircuit -- opencircuit-engine.exe mcp`,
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
    if (dlPrimary && cfg.primary) {
      dlPrimary.textContent = cfg.primary.label;
      dlPrimary.href = cfg.primary.href;
    }
    if (dlSecondary) {
      if (cfg.secondary) {
        dlSecondary.hidden = false;
        dlSecondary.textContent = cfg.secondary.label;
        dlSecondary.href = cfg.secondary.href;
      } else {
        dlSecondary.hidden = true;
      }
    }
    if (dlExtras) dlExtras.innerHTML = cfg.extrasHtml;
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

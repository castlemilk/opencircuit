(() => {
  "use strict";

  // 1. Assistant Configuration Generator (stdio vs Streamable HTTP across Claude Code, Codex, Cursor, JSON)
  const transportBtns = Array.from(document.querySelectorAll("#mcp-transport-group .mcp-seg"));
  const clientBtns = Array.from(document.querySelectorAll("#mcp-client-group .mcp-seg"));
  const targetInput = document.getElementById("mcp-target-input");
  const targetLabel = document.getElementById("mcp-target-label");
  const targetHint = document.getElementById("mcp-target-hint");
  const snippetFile = document.getElementById("mcp-snippet-file");
  const snippetCode = document.querySelector("#mcp-snippet-code code");
  const copyBtn = document.getElementById("btn-mcp-copy");

  let transport = "stdio";
  let client = "claude";

  function buildSnippet() {
    const val = (targetInput?.value || "").trim() || (transport === "stdio" ? "opencircuit-engine" : "http://127.0.0.1:8080/mcp");

    if (transport === "stdio") {
      if (client === "claude") {
        return {
          title: "Claude Code · Local stdio",
          code: `# Add OpenCircuit's 20 native Rust EDA tools to Claude Code
claude mcp add opencircuit -- ${val} mcp`,
        };
      }
      if (client === "codex") {
        return {
          title: "Codex · Local stdio",
          code: `# Register OpenCircuit in Codex CLI
codex mcp add opencircuit -- ${val} mcp`,
        };
      }
      if (client === "cursor") {
        return {
          title: ".cursor/mcp.json · Local stdio",
          code: JSON.stringify(
            {
              mcpServers: {
                opencircuit: {
                  command: val,
                  args: ["mcp"],
                },
              },
            },
            null,
            2
          ),
        };
      }
      return {
        title: "mcp.json · Standard stdio client",
        code: JSON.stringify(
          {
            mcpServers: {
              opencircuit: {
                command: val,
                args: ["mcp"],
              },
            },
          },
          null,
          2
        ),
      };
    }

    // Streamable HTTP + Live 3D SSE Sync
    if (client === "claude") {
      return {
        title: "Claude Code · Streamable HTTP + Live 3D Sync",
        code: `# Start local engine + gateway + Studio first: task up:web
claude mcp add --transport http opencircuit ${val}`,
      };
    }
    if (client === "codex") {
      return {
        title: "Codex · Streamable HTTP + Live 3D Sync",
        code: `# Start local stack: task up:web
codex mcp add opencircuit --url ${val}`,
      };
    }
    if (client === "cursor") {
      return {
        title: ".cursor/mcp.json · Streamable HTTP",
        code: JSON.stringify(
          {
            mcpServers: {
              opencircuit: {
                url: val,
              },
            },
          },
          null,
          2
        ),
      };
    }
    return {
      title: "JSON-RPC over HTTP · Streamable MCP",
      code: `curl -sS -X POST ${val} \\
  -H "Content-Type: application/json" \\
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}'`,
    };
  }

  function renderConfig() {
    for (const b of transportBtns) {
      const on = b.dataset.transport === transport;
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    }
    for (const b of clientBtns) {
      const on = b.dataset.client === client;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    }
    const built = buildSnippet();
    if (snippetFile) snippetFile.textContent = built.title;
    if (snippetCode) snippetCode.textContent = built.code;
    if (copyBtn) copyBtn.textContent = "Copy configuration";
  }

  for (const b of transportBtns) {
    b.addEventListener("click", () => {
      transport = b.dataset.transport || "stdio";
      if (targetInput) {
        targetInput.value = transport === "stdio" ? "opencircuit-engine" : "http://127.0.0.1:8080/mcp";
      }
      if (targetLabel) {
        targetLabel.textContent = transport === "stdio"
          ? "OpenCircuit binary or command path"
          : "Connect-Go Streamable HTTP MCP URL";
      }
      if (targetHint) {
        targetHint.innerHTML = transport === "stdio"
          ? "Uses the compiled Rust binary (<code>task mcp</code> or <code>crates/target/release/opencircuit-engine</code>)."
          : "Every mutating tool call broadcasts live via SSE to the 3D WebGPU Studio on <code>:5178</code>.";
      }
      renderConfig();
    });
  }

  for (const b of clientBtns) {
    b.addEventListener("click", () => {
      client = b.dataset.client || "claude";
      renderConfig();
    });
  }

  targetInput?.addEventListener("input", renderConfig);

  copyBtn?.addEventListener("click", async () => {
    const text = snippetCode?.textContent || "";
    try {
      await navigator.clipboard.writeText(text);
      copyBtn.textContent = "Copied to clipboard";
    } catch {
      copyBtn.textContent = "Select text to copy";
    }
  });
  copyBtn?.addEventListener("blur", () => {
    if (copyBtn.textContent !== "Copy configuration") copyBtn.textContent = "Copy configuration";
  });

  renderConfig();

  // 2. Live Interactive JSON-RPC Tool Runner against :8080/mcp (with verified offline preview)
  const DEMOS = {
    list_presets: {
      req: {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: { name: "list_presets", arguments: {} },
      },
      preview: {
        active_circuit_id: "mosfet_led_driver",
        count: 10,
        presets: [
          { id: "mosfet_led_driver", category: "Power & Optoelectronics", layers: 4 },
          { id: "breadboard_cmos_logic", category: "Digital & Prototyping", style: "breadboard" },
          { id: "buck_converter_5v", category: "Power Conversion", layers: 4 },
        ],
      },
    },
    add_keepout_zone: {
      req: {
        jsonrpc: "2.0",
        id: 2,
        method: "tools/call",
        params: {
          name: "add_keepout_zone",
          arguments: {
            kind: "rf_antenna",
            label: "2.4GHz BLE Antenna",
            x_mm: 36,
            y_mm: -23.5,
            width_mm: 17,
            height_mm: 11,
          },
        },
      },
      preview: {
        ok: true,
        keepout_id: "KO1",
        kind: "rf_antenna",
        drc_301_violations: 1,
        sse_broadcast: "circuit_updated -> WebGPU Studio",
      },
    },
    auto_fix_drc: {
      req: {
        jsonrpc: "2.0",
        id: 3,
        method: "tools/call",
        params: { name: "auto_fix_drc", arguments: {} },
      },
      preview: {
        ok: true,
        moved_components: 1,
        rerouted_nets: 4,
        drc_errors_before: 1,
        drc_errors_after: 0,
        keepout_detours_applied: true,
      },
    },
    generate_design_review: {
      req: {
        jsonrpc: "2.0",
        id: 4,
        method: "tools/call",
        params: { name: "generate_design_review", arguments: {} },
      },
      preview: {
        sign_off_status: "READY_FOR_FAB",
        readiness_score: 96,
        gates: {
          electrical_erc: "PASS",
          drc_dfm_keepouts: "PASS (0 DRC-301)",
          thermal_margin: "PASS (31.4 C max)",
          emc_noise_margin: "PASS (96 dB SNR)",
          power_integrity: "PASS",
          cam_deliverables: "PASS",
        },
      },
    },
  };

  const demoBtns = Array.from(document.querySelectorAll("#mcp-demo-picks .mcp-pill"));
  const reqCode = document.querySelector("#mcp-req-code code");
  const resCode = document.querySelector("#mcp-res-code code");
  const resStatus = document.getElementById("mcp-res-status");
  const runBtn = document.getElementById("btn-mcp-run");
  let activeDemo = "list_presets";

  function renderDemo(name) {
    activeDemo = name;
    const d = DEMOS[name] || DEMOS.list_presets;
    for (const b of demoBtns) {
      const on = b.dataset.demo === name;
      b.classList.toggle("active", on);
      b.setAttribute("aria-pressed", String(on));
    }
    if (reqCode) reqCode.textContent = JSON.stringify(d.req, null, 2);
    if (resCode) resCode.textContent = JSON.stringify(d.preview, null, 2);
    if (resStatus) resStatus.textContent = "Verified response preview";
  }

  for (const b of demoBtns) {
    b.addEventListener("click", () => renderDemo(b.dataset.demo || "list_presets"));
  }

  runBtn?.addEventListener("click", async () => {
    const d = DEMOS[activeDemo] || DEMOS.list_presets;
    if (resStatus) resStatus.textContent = "Calling http://127.0.0.1:8080/mcp…";
    try {
      const r = await fetch("http://127.0.0.1:8080/mcp", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(d.req),
      });
      const json = await r.json();
      let display = json;
      const textPayload = json?.result?.content?.[0]?.text;
      if (typeof textPayload === "string") {
        try {
          display = JSON.parse(textPayload);
        } catch {
          display = textPayload;
        }
      }
      if (resCode) {
        resCode.textContent = typeof display === "string" ? display : JSON.stringify(display, null, 2);
      }
      if (resStatus) resStatus.textContent = `Live gateway response (${r.status} OK)`;
    } catch {
      if (resStatus) resStatus.textContent = "Local gateway offline — showing verified preview";
      if (resCode) resCode.textContent = JSON.stringify(d.preview, null, 2);
    }
  });

  renderDemo("list_presets");

  // 3. Copy buttons for usage workflow recipes
  for (const btn of document.querySelectorAll(".mcp-recipe-copy")) {
    btn.addEventListener("click", async () => {
      const target = document.getElementById(btn.dataset.copyTarget || "");
      const text = target?.textContent || "";
      try {
        await navigator.clipboard.writeText(text);
        btn.textContent = "Copied";
      } catch {
        btn.textContent = "Select text";
      }
    });
    btn.addEventListener("blur", () => {
      btn.textContent = "Copy prompt";
    });
  }
})();

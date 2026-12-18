/**
 * OpenCircuit Studio — Configurable Rich Hover Tooltip System
 *
 * Provides instant, Figma/Linear-grade explanatory tooltip cards across all render modes,
 * viewport controls, board platforms, DSO triggers, and EMC noise/fault injection controls.
 * Can be enabled or disabled at any time in Studio Settings (persisted to localStorage).
 */

const TOOLTIP_PREF_KEY = "opencircuit_rich_tooltips_v1";

/** Built-in descriptive catalog keyed by CSS selector (checked in order) */
const TOOLTIP_CATALOG = [
  // Render Modes (5 Shaders)
  {
    sel: '#render-mode-group [data-mode="studio_pbr"]',
    tag: "RENDER SHADER",
    title: "Studio PBR",
    body: "Cook-Torrance physically based lighting with satin solder mask, metallic copper & leads, optical LED bloom, and live electron streamlines.",
    kbd: "1",
  },
  {
    sel: '#render-mode-group [data-mode="monograph_stipple"]',
    tag: "RENDER SHADER",
    title: "Monograph Stipple",
    body: "Editorial high-contrast ink & halftone stipple shading modeled after classic technical electronics monographs.",
    kbd: "2",
  },
  {
    sel: '#render-mode-group [data-mode="thermal_vision"]',
    tag: "RENDER SHADER",
    title: "Thermal Infrared",
    body: "Real-time blackbody IR camera highlighting self-heating MOSFETs, power shunts, LEDs, and coupled thermal plumes.",
    kbd: "3",
  },
  {
    sel: '#render-mode-group [data-mode="xray_copper"]',
    tag: "RENDER SHADER",
    title: "X-Ray Copper",
    body: "Translucent FR4 substrate revealing internal copper routing, bottom-layer tracks, plated vias, and live current density.",
    kbd: "4",
  },
  {
    sel: '#render-mode-group [data-mode="technical_blueprint"]',
    tag: "RENDER SHADER",
    title: "Technical Blueprint",
    body: "Cyanotype architectural CAD projection with crisp silhouette contours and coordinate axis reference lines.",
    kbd: "5",
  },

  // Viewport Modes
  {
    sel: '#view-tab-group [data-view="3d"]',
    tag: "VIEWPORT",
    title: "3D Hardware Stage",
    body: "Full-bleed WebGPU / WebGL2 3D hardware workbench with orbit, pan, cursor-anchored pinch zoom, and live telemetry hover.",
  },
  {
    sel: '#view-tab-group [data-view="2d"]',
    tag: "VIEWPORT",
    title: "2D IEEE Schematic",
    body: "Interactive 2D circuit schematic canvas with pin-to-pin wiring, live color-coded node voltages, and component placement.",
  },
  {
    sel: '#view-tab-group [data-view="split"]',
    tag: "VIEWPORT",
    title: "Synchronized 3D + 2D Split",
    body: "Side-by-side 3D board stage and 2D schematic view with synchronized selection, probing, and live physics updates.",
  },

  // Board Platforms
  {
    sel: '#board-style-group [data-style="pcb"]',
    tag: "SUBSTRATE",
    title: "Production FR4 PCB",
    body: "Multi-layer rigid fiberglass PCB with customizable solder mask, ENIG gold pads, plated through-hole vias, and copper pours.",
  },
  {
    sel: '#board-style-group [data-style="breadboard"]',
    tag: "SUBSTRATE",
    title: "Solderless Breadboard",
    body: "830-tie ivory ABS prototyping board with 2.54mm (0.1\") tie-strip matrix, red/blue power rails, and sculpted 3D jumper wires.",
  },
  {
    sel: '#board-style-group [data-style="perfboard"]',
    tag: "SUBSTRATE",
    title: "Phenolic Perfboard",
    body: "FR-2 perfboard matrix with 2.54mm copper donut pads, hand-soldered tin underside tracks, and top-side hookup bridges.",
  },
  {
    sel: '#board-style-group [data-style="flex_fpc"]',
    tag: "SUBSTRATE",
    title: "Kapton Flex FPC",
    body: "Ultra-thin 0.35mm amber polyimide flexible circuit ribbon with gold ZIF edge connector fingers.",
  },

  // Header Controls
  {
    sel: "#btn-toggle-left",
    tag: "WORKSPACE",
    title: "Layers & Part Library",
    body: "Show or hide the left outliner, stackup visibility toggles, component library, and CAD importers.",
    kbd: "⌘\\",
  },
  {
    sel: "#btn-toggle-right",
    tag: "WORKSPACE",
    title: "Inspector & DSO Bench",
    body: "Show or hide the right engineering inspector, SI/FEM analyzers, EMC bench, and live component DSO.",
    kbd: "⌘.",
  },
  {
    sel: "#btn-project-switcher",
    tag: "PROJECTS",
    title: "Project & Circuit Workspace",
    body: "Switch active hardware projects, browse circuits inside the current project, or initialize a new blank or library-seeded project.",
  },
  {
    sel: "#btn-mcp-modal",
    tag: "MCP · API",
    title: "OpenCircuit MCP Server & Live Sync",
    body: "Connect AI agents via stdio MCP (20 Rust EDA tools), Connect-Go HTTP MCP (POST /mcp), live bidirectional SSE Studio Sync, or REST /api/v1/*.",
  },
  {
    sel: "#btn-scope-bench",
    tag: "SCOPE BENCH",
    title: "Multi-Channel Logic & Analog Bench",
    body: "Watch up to 4 synchronized live circuit nets simultaneously in stacked oscilloscope lanes with Vpp readouts and 3D cross-probing.",
    kbd: "S",
  },
  {
    sel: '#tools-tabs [data-tool="perf"]',
    tag: "PERF LAB",
    title: "Circuit Performance & Experiment Lab",
    body: "Holistic health scorecards, Baseline A ↔ B experiment diffing, sorted Power/Thermal waterfall, AC Bode response, and engineering insights.",
  },
  {
    sel: "#btn-perf-toggle",
    tag: "PROFILER",
    title: "Live Engine Profiler",
    body: "Inspect real-time FPS, P50/P95 frame budget, MNA/Patch/GPU flamegraph, vertex count, and export Perfetto Chrome traces.",
    kbd: "P",
  },
  {
    sel: "#btn-play",
    tag: "SIMULATOR",
    title: "Play / Pause Physics",
    body: "Toggle continuous real-time nonlinear MNA + coupled thermal simulation.",
    kbd: "Space",
  },
  {
    sel: "#btn-flow-pop",
    tag: "SIMULATOR",
    title: "Speed, Flow & Source Frequency",
    body: "Adjust simulation time dilation, animated electron streamline velocity/density, and active PWM/clock frequency.",
  },
  {
    sel: "#btn-emc-pill",
    tag: "EMC / NOISE LAB",
    title: "Noise, EMI & Fault Injection",
    body: "Inject real thermal Johnson–Nyquist noise, radiated EMI/RFI carriers, rail ripple, brownout sag, and ESD spikes into MNA physics.",
  },
  {
    sel: "#btn-settings",
    tag: "PREFERENCES",
    title: "Studio Settings",
    body: "Configure rich hover tooltips, 3D live telemetry cards, OLED dark scope theme, and DSO phosphor persistence.",
  },
  {
    sel: "#btn-cmdk",
    tag: "NAVIGATION",
    title: "Quick Command Palette",
    body: "Fuzzy-search circuits, live switches, DSO probes, board platforms, and engineering actions from the keyboard.",
    kbd: "⌘K",
  },
  {
    sel: "#btn-undo",
    tag: "HISTORY",
    title: "Undo Last Board Edit",
    body: "Revert the previous component move, route, deletion, or parameter modification.",
    kbd: "⌘Z",
  },
  {
    sel: "#btn-redo",
    tag: "HISTORY",
    title: "Redo Board Edit",
    body: "Re-apply the most recently undone hardware layout or parameter edit.",
    kbd: "⌘⇧Z",
  },

  // Floating Figma Tool Dock
  {
    sel: "#btn-tool-select",
    tag: "TOOL",
    title: "Probe, Pan & Drag Parts",
    body: "Drag empty board to pan 1:1 smoothly across the studio; drag any component directly to move it on grid; click a part to open its live DSO.",
    kbd: "V",
  },
  {
    sel: "#btn-orbit-mode",
    tag: "CAMERA",
    title: "3D Orbit & Tilt",
    body: "Drag smoothly to tilt and rotate the 3D workbench around the active board area. Tip: Right-drag or Option+Drag also orbits at any time!",
    kbd: "O",
  },
  {
    sel: "#btn-move-mode",
    tag: "TOOL",
    title: "Move Component",
    body: "Drag components across the board on a precision snap grid (0.5mm on PCB, 2.54mm on breadboard) with live rerouting on release.",
    kbd: "M",
  },
  {
    sel: "#btn-route-mode",
    tag: "TOOL",
    title: "Manual 45° Copper Router",
    body: "Route custom top/bottom copper tracks directly in 3D. Press V to drop a plated via and Enter to commit.",
    kbd: "R",
  },
  {
    sel: "#btn-noise-mode",
    tag: "EMC PROBE",
    title: "Localized Spatial Noise Spot",
    body: "Click anywhere on the PCB or breadboard to drop a near-field EMI, Thermal, Ground-Bounce, or ESD source that couples into nearby traces by distance.",
    kbd: "N",
  },
  {
    sel: "#btn-measure-mode",
    tag: "TOOL",
    title: "3D Caliper & ΔV Probe",
    body: "Measure exact point-to-point distance in mm/mil and live pin-to-pin differential voltage (ΔV) across the board.",
    kbd: "L",
  },
  {
    sel: "#btn-wire-2d",
    tag: "TOOL",
    title: "2D Schematic Wire Tool",
    body: "Connect component pins on the 2D schematic view to form or merge electrical nets.",
    kbd: "W",
  },
  {
    sel: "#btn-open-vault",
    tag: "COMPONENT VAULT",
    title: "100-Part Normalized Hardware Vault",
    body: "Browse 100 real-world components (ESP32, RP2040, STM32, MOSFETs, Op-Amps, Sensors, Passives) with full datasheets, ±% tolerances, pinouts & ocspec/v1 YAML/JSON.",
    kbd: "B",
  },
  {
    sel: "#btn-open-forge",
    tag: "SPEC FORGE",
    title: "Datasheet → Spec Forge (YAML / JSON)",
    body: "Auto-process raw manufacturer datasheets or vendor JSON/YAML dataspecs into validated ocspec/v1 component specs, then render parametrically in 3D.",
  },
  {
    sel: "#btn-comp-datasheet",
    tag: "DATASHEET",
    title: "Datasheet & Process Tolerances",
    body: "Inspect absolute maximum ratings, ±3σ process tolerance spread, temperature coefficient, ESD HBM rating, pinout & normalized OpenCircuit YAML.",
  },
  {
    sel: "#btn-spatial-scatter",
    tag: "EMC PROBE",
    title: "Scatter Random Board Noise Spots",
    body: "Drop 3 randomized localized EMI, thermal, and ground-bounce beacons across arbitrary coordinates on the board and observe live trace disturbance.",
  },
  {
    sel: "#btn-dso-scatter-noise",
    tag: "EMC PROBE",
    title: "Drop Random Spatial Noise Spot",
    body: "Scatter localized near-field noise beacons onto random coordinates of the circuit and watch this component's DSO & FFT trace respond live.",
  },
  {
    sel: "#btn-cam-iso",
    tag: "CAMERA",
    title: "Isometric 3/4 View",
    body: "Snap the 3D camera to a balanced studio isometric angle framed to the active board.",
  },
  {
    sel: "#btn-cam-top",
    tag: "CAMERA",
    title: "Top-Down Plan View",
    body: "Align directly overhead for precision trace routing, silkscreen inspection, and footprint clearance checks.",
  },
  {
    sel: "#btn-quick-opt",
    tag: "LAYOUT",
    title: "Auto-Optimize & Route",
    body: "Run force-directed placement legalization to minimize HPWL wirelength and clear courtyard overlaps.",
  },
  {
    sel: "#btn-quick-drc",
    tag: "VERIFICATION",
    title: "Live DRC / ERC Status",
    body: "Jump straight to the Design Rule & Electrical Rule matrix to inspect clearance, annular ring, and thermal checks.",
  },

  // Zoom HUD
  {
    sel: "#btn-zoom-out",
    tag: "ZOOM",
    title: "Zoom Out",
    body: "Step camera outward cleanly (or pinch / scroll wheel directly over any board point).",
    kbd: "-",
  },
  {
    sel: "#btn-zoom-in",
    tag: "ZOOM",
    title: "Zoom In",
    body: "Zoom closer onto pins, solder fillets, and silkscreen markings.",
    kbd: "+",
  },
  {
    sel: "#btn-zoom-pct",
    tag: "ZOOM",
    title: "Reset Zoom to Fit",
    body: "Reframe the entire board neatly inside the viewport.",
    kbd: "0",
  },
  {
    sel: "#btn-zoom-fit",
    tag: "ZOOM",
    title: "Fit Board to Viewport",
    body: "Auto-fit 3D camera distance and 2D schematic framing to board dimensions.",
    kbd: "0",
  },

  // DSO Trigger & Capture Controls
  {
    sel: '#dso-acq-group [data-acq="auto"]',
    tag: "DSO TRIGGER",
    title: "Auto Sweep",
    body: "Triggers cleanly on edge crossings when present, and free-runs automatically on flat DC signals so the trace never stalls.",
  },
  {
    sel: '#dso-acq-group [data-acq="normal"]',
    tag: "DSO TRIGGER",
    title: "Normal Trigger",
    body: "Updates the screen ONLY when CH1 crosses the amber trigger threshold on the selected slope — ideal for catching intermittent glitches.",
  },
  {
    sel: '#dso-acq-group [data-acq="single"]',
    tag: "DSO CAPTURE",
    title: "Single-Shot Capture",
    body: "Arms the oscilloscope to wait for the next trigger crossing (such as an ESD spike or switch flip), then freezes the captured event automatically.",
  },
  {
    sel: '#dso-slope-group [data-slope="rising"]',
    tag: "TRIGGER EDGE",
    title: "Rising Edge (↗)",
    body: "Trigger when the signal rises upward across the amber trigger level.",
  },
  {
    sel: '#dso-slope-group [data-slope="falling"]',
    tag: "TRIGGER EDGE",
    title: "Falling Edge (↘)",
    body: "Trigger when the signal drops downward across the amber trigger level.",
  },
  {
    sel: '#dso-slope-group [data-slope="either"]',
    tag: "TRIGGER EDGE",
    title: "Dual-Edge (↕)",
    body: "Trigger on either rising or falling transitions — catches both positive and negative ESD impulses.",
  },
  {
    sel: "#btn-dso-arm",
    tag: "SINGLE CAPTURE",
    title: "Arm / Re-Arm Trigger",
    body: "Clear the frozen capture buffer and wait for the next edge crossing above/below the trigger threshold.",
  },
  {
    sel: "#btn-dso-force",
    tag: "DSO CAPTURE",
    title: "Force Immediate Capture",
    body: "Snapshot the current oscilloscope window immediately even without a trigger edge crossing.",
  },
  {
    sel: "#btn-dso-trig-50",
    tag: "TRIGGER LEVEL",
    title: "Auto-Center Trigger (50%)",
    body: "Snap the trigger voltage level to the exact midpoint between current waveform Vmin and Vmax.",
  },
  {
    sel: "#btn-dso-persist",
    tag: "PHOSPHOR DPO",
    title: "Phosphor Persistence",
    body: "Overlay decaying afterglow trails of prior triggered sweeps to visualize jitter, thermal noise bands, and EMI envelope spread.",
  },
  {
    sel: "#btn-dso-hold",
    tag: "DSO CAPTURE",
    title: "Freeze / Hold Display",
    body: "Pause waveform updates so you can scrub cursors and measure exact Δt, frequency, and ΔV.",
  },
  {
    sel: "#btn-dso-csv",
    tag: "EXPORT",
    title: "Export Capture CSV",
    body: "Download the currently displayed DSO capture buffer (time, voltage, current, power, temperature) as CSV.",
  },
  {
    sel: '#char-mode-group [data-char="device"]',
    tag: "ANALYZER",
    title: "Device Characteristic Curve",
    body: "Adaptive physics plot: Shockley LED I–V, MOSFET output load-line, logic timing rails, reactive Lissajous, or thermal trajectory.",
  },
  {
    sel: '#char-mode-group [data-char="fft"]',
    tag: "SPECTRUM",
    title: "Live Hann-Windowed FFT",
    body: "Real-time frequency-domain harmonic spectrum in dBV with fundamental peak, THD %, SNR, and injected EMI/noise floor readout.",
  },

  // EMC / Noise / Fault Injection Controls
  {
    sel: "#btn-esd-pos",
    tag: "IEC 61000-4-2",
    title: "Inject Positive ESD / EFT Spike (+4.5V)",
    body: "Fires a damped oscillatory high-energy positive transient onto the selected net inside the Rust MNA solver. Pair with Single-Shot trigger to capture!",
  },
  {
    sel: "#btn-esd-neg",
    tag: "IEC 61000-4-2",
    title: "Inject Negative ESD / EFT Spike (-4.5V)",
    body: "Fires a negative ringing transient spike onto the target net to test reverse clamping, body-diode conduction, and noise margins.",
  },
  {
    sel: "#rng-emc-thermal",
    tag: "JOHNSON–NYQUIST",
    title: "Thermal Noise Floor",
    body: "Injects Gaussian white thermal noise across resistive branches scaled by √(T·R). Tests Op-Amp SNR and comparator chatter.",
  },
  {
    sel: "#rng-emc-emi",
    tag: "RADIATED EMC",
    title: "EMI / RFI Carrier Coupling",
    body: "Couples a fundamental + 3rd-harmonic electromagnetic carrier onto high-impedance nets via 470Ω mutual coupling — stiff power rails reject it while high-Z inputs pick it up.",
  },
  {
    sel: "#rng-emc-ripple",
    tag: "POWER INTEGRITY",
    title: "Power-Rail Switching Ripple",
    body: "Superimposes switching PSU ripple onto DC supply rails to test PSRR and LED brightness modulation.",
  },
  {
    sel: "#rng-emc-sag",
    tag: "POWER INTEGRITY",
    title: "Supply Brownout / Voltage Sag",
    body: "Drops DC supply rails by up to 45% to evaluate gate-drive starvation, CMOS logic threshold margin, and dim-out behavior.",
  },

  // Inspector Tabs & SI/FEM Modes
  {
    sel: '#tools-tab-group [data-tool="layout"]',
    tag: "INSPECTOR",
    title: "Design, Routing & EMC Lab",
    body: "Board platform & finish, placement optimizer, high-speed routing, 3D enclosure fit, optics, and noise/EMI injection.",
  },
  {
    sel: '#tools-tab-group [data-tool="nets"]',
    tag: "INSPECTOR",
    title: "SI, RF & 2D FEM Analyzers",
    body: "Coupled 2D Thermal/PDN PDE solver, 1MHz–5GHz VNA S-parameters, 50ps TDR, PRBS-7 Eye Diagram, Parametric Sweep, and Monte Carlo.",
  },
  {
    sel: '#tools-tab-group [data-tool="drc"]',
    tag: "INSPECTOR",
    title: "DRC / DFM Constraint Rules",
    body: "Configure minimum trace clearance, width, annular ring, courtyard spacing, and thermal limits with live violation jump.",
  },
  {
    sel: '#tools-tab-group [data-tool="export"]',
    tag: "INSPECTOR",
    title: "CAM Fab, BOM, SPICE & YAML",
    body: "Export 9-file Gerber/Drill/CPL ZIP, 3D STEP AP214, IPC-2581, distributor BOM, SPICE models, ECO diff, and YAML circuit-as-code.",
  },
  {
    sel: '#fem-mode-group [data-fem="thermal"]',
    tag: "2D FEM PDE",
    title: "Thermal Conduction Field",
    body: "Steady-state 2D finite-volume heat conduction across FR4 + copper planes solved via 2-level Multigrid Red-Black SOR.",
  },
  {
    sel: '#fem-mode-group [data-fem="pdn"]',
    tag: "2D FEM PDE",
    title: "PDN Copper IR-Drop Field",
    body: "2D Poisson voltage drop (mV) and current density (A/mm²) across the power/ground distribution plane.",
  },
  {
    sel: '#rf-mode-group [data-rf="sparam"]',
    tag: "RF / VNA",
    title: "2-Port S₁₁ / S₂₁ Sweep",
    body: "Lossy microstrip ABCD return loss (S₁₁) and insertion loss (S₂₁) from 1 MHz to 5 GHz including skin effect & FR4 tan δ.",
  },
  {
    sel: '#rf-mode-group [data-rf="tdr"]',
    tag: "SIGNAL INTEGRITY",
    title: "Time-Domain Reflectometry (TDR)",
    body: "50 ps rise-time impedance profile along trace length highlighting via capacitive dips and pad discontinuities.",
  },
  {
    sel: '#rf-mode-group [data-rf="eye"]',
    tag: "SIGNAL INTEGRITY",
    title: "PRBS-7 Eye Diagram",
    body: "1.25 Gbps 2-UI overlaid eye opening with hexagonal compliance mask check and ISI closure margin.",
  },
  {
    sel: "#btn-opt-run",
    tag: "LAYOUT",
    title: "Run Placement Optimizer",
    body: "Executes force-directed spring relaxation + overlap legalization using the selected strategy and auto-reroutes copper.",
  },
  {
    sel: "#btn-opt-scramble",
    tag: "LAYOUT",
    title: "Scramble Placement",
    body: "Randomize component coordinates to benchmark how cleanly the optimizer recovers low-wirelength layouts.",
  },
  {
    sel: "#btn-autoroute",
    tag: "LAYOUT",
    title: "Autoroute All Nets",
    body: "Rebuilds MST Manhattan/45° copper traces and plated vias across all non-ground electrical nets.",
  },
  {
    sel: "#btn-snap-pitch",
    tag: "PROTOTYPING",
    title: "Snap All Parts to 2.54mm Grid",
    body: "Aligns every component footprint onto standard 0.1-inch breadboard / perfboard hole spacing.",
  },
];

let richTooltipsEnabled = true;
let showTimer = null;
let lastHideAt = 0;
let activeAnchor = null;
let tooltipEl = null;

export function isRichTooltipsEnabled() {
  return richTooltipsEnabled;
}

export function setRichTooltipsEnabled(enabled) {
  richTooltipsEnabled = Boolean(enabled);
  try {
    localStorage.setItem(TOOLTIP_PREF_KEY, richTooltipsEnabled ? "1" : "0");
  } catch {}
  if (!richTooltipsEnabled) {
    hideStudioTooltip();
  }
}

export function loadRichTooltipsPref() {
  try {
    const v = localStorage.getItem(TOOLTIP_PREF_KEY);
    if (v === "0") richTooltipsEnabled = false;
    else richTooltipsEnabled = true;
  } catch {
    richTooltipsEnabled = true;
  }
  return richTooltipsEnabled;
}

function resolveTipData(target) {
  if (!target || !(target instanceof Element)) return null;

  // 1. Explicit data-tip-title attribute on element or closest ancestor
  const explicit = target.closest("[data-tip-title]");
  if (explicit) {
    return {
      anchor: explicit,
      tag: explicit.getAttribute("data-tip-tag") || "",
      title: explicit.getAttribute("data-tip-title") || "",
      body: explicit.getAttribute("data-tip-body") || "",
      kbd: explicit.getAttribute("data-tip-kbd") || "",
    };
  }

  // 2. Match declarative studio catalog
  for (const entry of TOOLTIP_CATALOG) {
    const match = target.closest(entry.sel);
    if (match) {
      return { anchor: match, ...entry };
    }
  }

  // 3. Fallback: upgrade any remaining [title] or [data-native-title] element cleanly!
  const titled = target.closest("[title], [data-native-title]");
  if (titled && !titled.closest("#viewport-canvas")) {
    const raw = titled.getAttribute("data-native-title") || titled.getAttribute("title") || "";
    if (raw.trim().length > 0) {
      return {
        anchor: titled,
        tag: "",
        title: raw.trim(),
        body: "",
        kbd: "",
      };
    }
  }
  return null;
}

export function hideStudioTooltip() {
  if (showTimer) {
    clearTimeout(showTimer);
    showTimer = null;
  }
  if (activeAnchor) {
    activeAnchor = null;
    lastHideAt = performance.now();
  }
  if (tooltipEl) {
    tooltipEl.classList.add("hidden");
  }
}

function showTipForAnchor(data) {
  if (!richTooltipsEnabled || !tooltipEl || !data || !document.body.contains(data.anchor)) return;

  // Suppress native OS tooltip while our styled card is active
  if (data.anchor.hasAttribute("title")) {
    data.anchor.setAttribute("data-native-title", data.anchor.getAttribute("title"));
    data.anchor.removeAttribute("title");
  }

  const tagEl = tooltipEl.querySelector(".st-tag");
  const kbdEl = tooltipEl.querySelector(".st-kbd");
  const titleEl = tooltipEl.querySelector(".st-title");
  const bodyEl = tooltipEl.querySelector(".st-body");
  const headEl = tooltipEl.querySelector(".st-top");

  if (tagEl) {
    tagEl.textContent = data.tag || "";
    tagEl.classList.toggle("hidden", !data.tag);
  }
  if (kbdEl) {
    kbdEl.textContent = data.kbd || "";
    kbdEl.classList.toggle("hidden", !data.kbd);
  }
  if (headEl) {
    headEl.classList.toggle("hidden", !data.tag && !data.kbd);
  }
  if (titleEl) titleEl.textContent = data.title || "";
  if (bodyEl) {
    bodyEl.textContent = data.body || "";
    bodyEl.classList.toggle("hidden", !data.body);
  }

  tooltipEl.classList.remove("hidden");

  // Smart viewport-clamped anchor positioning (prefers below for top header, above for bottom dock)
  const ar = data.anchor.getBoundingClientRect();
  const tw = tooltipEl.offsetWidth || 228;
  const th = tooltipEl.offsetHeight || 64;
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const gap = 8;

  const inCmdK = data.anchor.closest(".cmdk-dialog");
  let top, left;
  if (inCmdK) {
    const dr = inCmdK.getBoundingClientRect();
    left = dr.right + 10;
    if (left + tw > vw - 10) left = Math.max(10, dr.left - tw - 10);
    top = Math.max(10, Math.min(vh - th - 10, ar.top + ar.height * 0.5 - th * 0.5));
  } else {
    const preferAbove = ar.top > vh * 0.62;
    top = preferAbove ? ar.top - th - gap : ar.bottom + gap;
    if (top < 10) top = ar.bottom + gap;
    if (top + th > vh - 10) top = Math.max(10, ar.top - th - gap);

    left = ar.left + ar.width * 0.5 - tw * 0.5;
    left = Math.max(10, Math.min(vw - tw - 10, left));
  }

  tooltipEl.style.transform = `translate3d(${Math.round(left)}px, ${Math.round(top)}px, 0)`;
}

export function initRichTooltips() {
  loadRichTooltipsPref();
  tooltipEl = document.getElementById("studio-tooltip");
  if (!tooltipEl) {
    tooltipEl = document.createElement("div");
    tooltipEl.id = "studio-tooltip";
    tooltipEl.className = "studio-tooltip hidden";
    tooltipEl.setAttribute("role", "tooltip");
    tooltipEl.innerHTML = `
      <div class="st-top mono">
        <span class="st-tag"></span>
        <span class="st-kbd"></span>
      </div>
      <div class="st-title"></div>
      <div class="st-body"></div>
    `;
    document.body.appendChild(tooltipEl);
  }

  // Strip native title attributes proactively when rich tooltips are enabled so browser tooltips never collide
  document.addEventListener(
    "pointerover",
    (e) => {
      if (!richTooltipsEnabled) return;
      const data = resolveTipData(e.target);
      if (!data) {
        if (activeAnchor && !activeAnchor.contains(e.target)) {
          hideStudioTooltip();
        }
        return;
      }
      if (data.anchor === activeAnchor) return;

      // Immediately suppress OS tooltip before browser delay fires
      if (data.anchor.hasAttribute("title")) {
        data.anchor.setAttribute("data-native-title", data.anchor.getAttribute("title"));
        data.anchor.removeAttribute("title");
      }

      if (showTimer) clearTimeout(showTimer);
      activeAnchor = data.anchor;

      // Instant glide when moving across adjacent toolbar controls; gentle 210ms intent delay from rest
      const warm = performance.now() - lastHideAt < 380 || !tooltipEl.classList.contains("hidden");
      showTimer = setTimeout(() => {
        showTipForAnchor(data);
      }, warm ? 45 : 210);
    },
    true,
  );

  document.addEventListener(
    "pointerout",
    (e) => {
      if (!activeAnchor) return;
      const rel = e.relatedTarget;
      if (rel && activeAnchor.contains(rel)) return;
      hideStudioTooltip();
    },
    true,
  );

  document.addEventListener("pointerdown", () => hideStudioTooltip(), true);
  document.addEventListener("keydown", () => hideStudioTooltip(), true);
  window.addEventListener("scroll", () => hideStudioTooltip(), true);
  window.addEventListener("blur", () => hideStudioTooltip());
}

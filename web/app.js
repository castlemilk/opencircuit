import {
  BENCH_CHANNEL_COLORS,
  computeDsoStats,
  disconnectScopeObservers,
  drawBodePlot,
  drawCharacteristicGraph,
  drawComponentDso,
  drawFftSpectrum,
  drawMultiNetScopeBench,
} from "./dso.js";
import {
  componentThumbSrc,
  deviceIconSvg,
  EYE_OFF_SVG,
  EYE_OPEN_SVG,
  layerTypeIcon,
  NOISE_META,
  noiseIconSvg,
  PRESET_SIGNATURE_PARTS,
} from "./icons.js";
import { initShadcnUi } from "./shadcn.js";
import {
  initRichTooltips,
  isRichTooltipsEnabled,
  setRichTooltipsEnabled,
} from "./tooltips.js";
import initWasm, { OpenCircuitBrowserEngine } from "./src/wasm/opencircuit_wasm.js";

const PALETTE = [
  { kind: "resistor", name: "Resistor", sub: "0603 · Ω", cat: "Passives" },
  { kind: "capacitor", name: "Capacitor", sub: "MLCC · µF", cat: "Passives" },
  { kind: "inductor", name: "Inductor", sub: "Choke · µH", cat: "Passives" },
  { kind: "led", name: "LED", sub: "SMD Opto", cat: "Opto" },
  { kind: "diode", name: "Diode", sub: "Schottky", cat: "Semis" },
  { kind: "mosfet_n", name: "N-MOSFET", sub: "TO-220", cat: "Semis" },
  { kind: "bjt_npn", name: "NPN BJT", sub: "SOT-23", cat: "Semis" },
  { kind: "op_amp", name: "Op-Amp", sub: "SOIC-8", cat: "ICs" },
  { kind: "voltage_source", name: "DC Source", sub: "Rail · V", cat: "Sources" },
  { kind: "clock", name: "PWM Clock", sub: "Pulse · Hz", cat: "Sources" },
  { kind: "switch", name: "Switch", sub: "SPST Tact", cat: "Control" },
  { kind: "logic_xor", name: "XOR Gate", sub: "CMOS", cat: "Logic" },
];

const MASKS = [
  { id: "matte_obsidian", name: "Matte Obsidian", css: "#1b2029" },
  { id: "emerald", name: "Classic Emerald", css: "#0f5c37" },
  { id: "cobalt", name: "Royal Cobalt", css: "#15367e" },
  { id: "crimson", name: "Studio Crimson", css: "#851822" },
  { id: "arctic_white", name: "Arctic White", css: "#e5e8ec" },
  { id: "amber_polyimide", name: "Kapton Amber", css: "#9f5b12" },
];

const MASK_CSS = Object.fromEntries(MASKS.map((m) => [m.id, m.css]));
const DARK_MODES = new Set(["thermal_vision", "xray_copper", "technical_blueprint"]);
const MAX_COMP_SAMPLES = 280;

// Fixed-capacity O(1) circular ring buffer: eliminates Array.shift() and per-frame
// object/pinVoltages GC churn during 60Hz live simulation.
class RingHistory {
  constructor(capacity, slotFactory) {
    this.cap = capacity;
    this.slots = new Array(capacity);
    for (let i = 0; i < capacity; i++) this.slots[i] = slotFactory();
    this.head = 0;
    this.len = 0;
    this.ver = 0;
    this._view = [];
    this._viewVer = -1;
  }
  get length() {
    return this.len;
  }
  pushWrite(writer) {
    writer(this.slots[this.head]);
    this.head = (this.head + 1) % this.cap;
    if (this.len < this.cap) this.len++;
    this.ver++;
  }
  clear() {
    this.head = 0;
    this.len = 0;
    this.ver++;
    this._view.length = 0;
    this._viewVer = -1;
  }
  view() {
    if (this._viewVer === this.ver) return this._view;
    const n = this.len;
    this._view.length = n;
    const start = n < this.cap ? 0 : this.head;
    for (let i = 0; i < n; i++) {
      this._view[i] = this.slots[(start + i) % this.cap];
    }
    this._viewVer = this.ver;
    return this._view;
  }
  cloneRecent(limit = this.cap) {
    const arr = this.view();
    const start = Math.max(0, arr.length - limit);
    const out = new Array(arr.length - start);
    for (let i = start; i < arr.length; i++) {
      const s = arr[i];
      out[i - start] = s.pinVoltages ? { ...s, pinVoltages: { ...s.pinVoltages } } : { ...s };
    }
    return out;
  }
}

const EMPTY_SAMPLES = Object.freeze([]);
function setTextFast(node, txt) {
  if (!node) return;
  const fc = node.firstChild;
  if (fc && fc.nodeType === 3 && !fc.nextSibling) {
    if (fc.nodeValue !== txt) fc.nodeValue = txt;
  } else if (node.textContent !== txt) {
    node.textContent = txt;
  }
}
function getNetHistoryView() {
  return state.netHistory ? state.netHistory.view() : EMPTY_SAMPLES;
}
function getCompSamplesView(compId) {
  const ring = state.compHistory.get(compId);
  return ring ? ring.view() : EMPTY_SAMPLES;
}
function cloneCompSamples(compId, limit = MAX_COMP_SAMPLES) {
  const ring = state.compHistory.get(compId);
  return ring ? ring.cloneRecent(limit) : [];
}

const state = {
  engine: null,
  presets: [],
  activePresetId: "mosfet_led_driver",
  circuit: null,
  lastFrame: null,
  acSweep: [],
  drcReport: null,
  bom: null,
  camPackage: null,
  stackupAnalysis: null,
  femResult: null,
  femMode: "thermal",
  rfMode: "sparam",
  sparamResult: null,
  tdrResult: null,
  eyeResult: null,
  collabSource: null,
  collabClientId: `eng-${Math.floor(Math.random() * 9000 + 1000)}`,
  sweepResult: null,
  mcResult: null,

  // Per-component O(1) circular ring buffers for DSO & Signal Sampler + global net history
  compHistory: new Map(),
  netHistory: new RingHistory(MAX_COMP_SAMPLES, () => ({ t: 0, volts: null })),
  backendInfo: "WebGPU",
  rafId: 0,
  pageHidden: false,
  viewportRO: null,
  lastMetaText: "",
  probeLeaderNodes: null,
  probeLeaderKey: "",
  labelPool: new Map(),
  labelCacheKey: "",
  sidebarCompSpans: [],
  sidebarNetSpans: [],
  schTraceEls: [],
  schLedEls: [],
  schCurEls: [],
  schDelegated: false,
  jsFrameRing: new Float64Array(120),
  jsFrameIdx: 0,
  jsFrameCount: 0,
  rafDeltaRing: new Float64Array(120),
  rafDeltaIdx: 0,
  rafDeltaCount: 0,
  lastRafTs: 0,
  perfGridBuilt: false,
  perfLeakSummary: "",
  perfCanvasDims: null,
  dsoRefNet: "",
  dsoAcqMode: "auto",      // auto | normal | single
  dsoTrigSlope: "rising",  // rising | falling | either
  dsoTrigLevel: null,      // null = auto 50% midpoint, or explicit Volts
  dsoSingleArmed: false,
  dsoArmedAtS: 0,
  dsoCapturedWindow: null,
  dsoPersistTrails: [],
  dsoLastWindowSamples: [],
  dsoWindowLen: 80,
  dsoHeld: false,
  dsoHeldSamples: null,
  dsoCursorU: null,
  dsoDragStartU: null,
  dsoFormCompId: null,
  charMode: "device",

  // Live Physical Noise / EMI / Rail-Ripple / Brownout + Localized Spatial Probes State
  emc: {
    thermal_noise_mv_rms: 0,
    emi_amplitude_v: 0,
    emi_freq_hz: 60,
    rail_ripple_vpp: 0,
    supply_sag_pct: 0,
  },
  spatialNoise: {
    kind: "emi_radiator",
    amplitude_v: 2.0,
    radius_mm: 14,
    seed: 1,
  },

  // 100-Component Normalized OpenCircuit Hardware Vault & Spec Forge (`ocspec/v1`) State
  catalog: [],
  customSpecIds: new Set(),
  sampleDatasheets: [],
  catalogCategory: "All",
  catalogSelectedId: "esp32_wroom_32e",
  catalogOpen: false,
  vaultTab: "vault",      // vault | forge
  forgeMode: "ingest",    // ingest | yaml | json
  forgeResult: null,      // latest parsed/validated { ok, spec, validation, yaml, json, extracted_fields, source_format }
  dsSpecFormat: "yaml",   // yaml | json

  // Configurable Studio Preferences (persisted to localStorage)
  prefs: {
    richTooltips: true,
    hover3dCard: true,
    darkCharts: true,
    dsoPersist: false,
  },

  // Circuit Performance Lab, Experiment A/B Comparator, Multi-Channel Scope Bench, Altium Multi-Select & MCP
  perfReport: null,
  perfBodeNet: "",
  expBaseline: null,
  benchOpen: false,
  benchChannels: [],
  multiSelected: new Set(),
  impTopo: "microstrip",
  mcpOpen: false,
  mcpLiveSync: false,
  mcpEventSource: null,
  mcpClientId: `studio-${Math.random().toString(36).slice(2, 8)}`,
  mcpSyncLog: [],
  mcpPushTimer: null,
  mcpApplyingRemote: false,
  rightClickOrigin: null,

  running: true,
  speed: 1.0,
  flowSpeed: 1.0,
  flowDensity: 1.0,
  flowGlow: 1.0,
  layerExplode: 0.0,
  highlightedNet: null,
  schColorMode: "voltage",
  activeTool: "select",
  orbitMode: false,
  noiseMode: false,
  moveMode: false,
  routeMode: false,
  measureMode: false,
  measureSpan: null, // { a: {x,y,pin}, b: {x,y,pin}, locked: bool }
  activeRoute: null, // { net, layer, segs: [{layer, width_mm, points}], vias: [{x,y}], cursorPt }
  wiringPin: null,   // { compId, pinName } for 2D schematic pin-to-pin wiring
  draggingCompId: null,
  pendingCompDrag: null, // { id, startX, startY, offsetX, offsetY }
  panVel: { x: 0, y: 0 },
  orbitVel: { x: 0, y: 0 },
  lastUv: { u: 0.5, v: 0.5 },
  animTime: 0,
  showAllLabels: false,
  // Multi-Project Workspace State (Dual-Layer: localStorage + Connect-Go Disk Persistence)
  projects: [],
  activeProjectId: null,
  activeCircuitEntryId: null,
  storageMode: "local",              // "disk" | "local"
  storageDir: "",
  dirty: false,
  autosaveTimer: null,
  loadingCircuitEntry: false,
  storyHudExpanded: false,
  hubOpen: false,
  newProjInitMode: "blank",          // blank | default_library
  newCircuitSource: "blank",         // blank | template | import
  newCircuitTemplateId: "mosfet_led_driver",

  leftTab: "layers",
  sidebarQuery: "",
  layers: { top: true, inner1: true, inner2: true, pour: false, bot: true, comp: true, flow: true, enc: false, labels: false, ratsnest: false, courtyards: false, hm_thermal: false, hm_pdn: false },
  cmdkOpen: false,
  cmdkItems: [],
  cmdkIdx: 0,
  activeView: "3d",
  activeRenderMode: "studio_pbr",
  activeToolTab: "layout",
  libraryCategory: "All",
  scrambleSeed: 1,

  // High-speed inertial zoom, pinch gesture & 2D schematic camera state
  zoomVel: 0,
  zoomFocus: { u: 0.5, v: 0.5 },
  lastZoomPct: 100,
  activePointers: new Map(),
  pinchPrev: null,
  gestureScale: 1,
  schCam: { cx: 0, cy: 0, zoom: 1.0 },
  schDrag: null,
  pendingPngExport: false,
  perfOpen: false,
  lastHoverCheckMs: 0,
  hoverTarget: null, // { type: "comp", id } | { type: "pin", comp_id, pin_name, net_name }
  hoverRenderedKey: "",
  perfSnap: null,

  dragging: null,
  dragMoved: false,
  lastPointer: { x: 0, y: 0 },
};

const el = (id) => document.getElementById(id);

async function boot() {
  const bootMsg = el("boot-message");
  try {
    bootMsg.textContent = "Loading OpenCircuit WebAssembly core…";
    await initWasm();

    bootMsg.textContent = "Starting wgpu WebGPU / WebGL2 renderer…";
    const canvas = el("viewport-canvas");
    syncCanvasSize(canvas);

    const engine = await OpenCircuitBrowserEngine.create(canvas);
    state.engine = engine;
    state.backendInfo = engine.backend_info();
    state.presets = JSON.parse(engine.list_presets_json());
    state.sampleDatasheets = JSON.parse(engine.list_sample_datasheets_json());
    refreshCatalogFromEngine();

    // Set crisp gallery exposure defaults & balanced framing for 3-zone spatial canvas
    engine.set_render_settings_json(JSON.stringify({ exposure: 1.05, bloom_intensity: 0.75 }));
    engine.fit_to_board();
    el("boot-overlay").classList.add("hidden");

    populatePalette();
    populateMaskSwatches();
    populateHierarchicalBlocks();
    populateSpicePresets();
    document.querySelectorAll("[data-layer-icon]").forEach((node) => {
      node.innerHTML = layerTypeIcon(node.dataset.layerIcon);
    });
    syncAllLayerEyes();
    initRichTooltips();
    loadStudioPrefs();
    bindEvents(canvas);
    initShadcnUi();
    initWorkspaceProjects();
    installBrowserLifecycleGuards();
    state.rafId = requestAnimationFrame(loop);
  } catch (err) {
    console.error(err);
    bootMsg.textContent = `GPU Error: ${err}`;
  }
}

function syncCanvasSize(canvas) {
  const rect = canvas.parentElement.getBoundingClientRect();
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(64, Math.round(rect.width * dpr));
  const h = Math.max(64, Math.round(rect.height * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
    if (state.engine) state.engine.resize(w, h);
  }
}

// ============================================================================
// MULTI-PROJECT WORKSPACE, DUAL-LAYER PERSISTENCE, REVISION SNAPSHOTS,
// STUDIO PROJECT HUB & STATE-DRIVEN GUIDED BUILDER STORIES
// ============================================================================

const WORKSPACE_PROJECTS_KEY = "opencircuit_projects_v2";
const LEGACY_SAVED_PROJECTS_KEY = "opencircuit_saved_projects_v1";
const WORKSPACE_API_BASE = "http://127.0.0.1:8080";

const BUILDER_STORIES = [
  {
    id: "blank_to_fab",
    title: "Blank-to-Fab PCB Build",
    badge: "6 steps · 4L PCB",
    summary: "Go end-to-end from a blank 4-layer FR4 board through parts, wiring, live DSO probing, spatial EMI noise testing, and 6-gate fabrication sign-off.",
    initMode: "blank",
    style: "pcb",
    firstCircuitName: "Custom Controller Rev A",
    steps: [
      {
        id: "board",
        title: "Bootstrap 4-layer FR4 board",
        hint: "Start clean on a PCB substrate inside a persisted project.",
        check: (c) => (c?.board?.style || "pcb") === "pcb",
        actionLabel: "Design",
        run: () => openBoardInspectorTab("layout"),
      },
      {
        id: "parts",
        title: "Add parts from Vault or Primitives (5+ total)",
        hint: "Press B for the 100-part Hardware Vault (ESP32, MOSFETs, LDOs) or click Quick Primitives.",
        check: (c, entry) => (c?.components?.length || 0) >= 5 || Boolean(entry?.storyDone?.includes("vault_part")),
        actionLabel: "Vault (B)",
        run: () => openCatalogModal(),
      },
      {
        id: "wire",
        title: "Wire 4+ electrical nets in 2D/3D",
        hint: "Switch to 2D Schematic (W) and click pin-to-pin to connect your new parts.",
        check: (c) => (c?.nets?.length || 0) >= 4,
        actionLabel: "Wire (W)",
        run: () => {
          setViewMode("2d");
          el("btn-wire-2d")?.click();
        },
      },
      {
        id: "dso",
        title: "Probe a component in live DSO",
        hint: "Click any component on the board to open the dual-channel oscilloscope & FFT.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("dso")),
        actionLabel: "Probe",
        run: () => {
          const first = state.circuit?.components?.[0];
          if (first) openComponentDso(first.id);
          else openCatalogModal();
        },
      },
      {
        id: "noise",
        title: "Inject a movable spatial EMC noise spot",
        hint: "Press N or open EMC to drop an EMI, thermal, or ESD emitter onto the board.",
        check: (c) => (c?.spatial_noise_probes?.length || 0) > 0,
        actionLabel: "Noise (N)",
        run: () => el("btn-noise-mode")?.click(),
      },
      {
        id: "signoff",
        title: "Save Revision Snapshot & run Sign-Off",
        hint: "Checkpoint your board revision and inspect the 6-gate release checklist.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("signoff")) && (entry?.snapshots?.length || 0) > 0,
        actionLabel: "Sign-Off",
        run: () => {
          if ((getActiveCircuitEntry()?.snapshots?.length || 0) === 0) {
            saveCircuitSnapshot("Rev 1.0 Checkpoint");
          }
          openDesignReviewModal();
        },
      },
    ],
  },
  {
    id: "breadboard_proto",
    title: "Breadboard Toggle Prototype",
    badge: "4 steps · Breadboard",
    summary: "Prototype an interactive toggle-switch circuit on an 830-tie solderless breadboard, verify live current flow, and promote it cleanly to a 4-layer PCB.",
    initMode: "template",
    templateId: "breadboard_logic_lab",
    style: "breadboard",
    firstCircuitName: "Bench Switch Prototype",
    steps: [
      {
        id: "bb",
        title: "Work on 830-tie solderless breadboard",
        hint: "Use the ivory 2.54mm protoboard substrate with 3D arched jumpers.",
        check: (c, entry) => (c?.board?.style === "breadboard") || Boolean(entry?.storyDone?.includes("bb")),
        actionLabel: "Breadboard",
        run: () => document.querySelector('#board-style-group [data-style="breadboard"]')?.click(),
      },
      {
        id: "sw",
        title: "Toggle a live hardware switch",
        hint: "Click a switch pill in the floating bottom Switch Bench to flip current flow live.",
        check: (c, entry) => Boolean(entry?.storyDone?.includes("sw_toggle")) && (c?.components?.some((x) => x.kind === "switch")),
        actionLabel: "Components",
        run: () => {
          const sw = document.querySelector("[data-live-sw]");
          if (sw) sw.click();
          else {
            setLeftOpen(true);
            switchLeftTab("insert");
          }
        },
      },
      {
        id: "dso",
        title: "Inspect transient switching in DSO",
        hint: "Click any LED, switch, or resistor to watch the waveform settle live.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("dso")),
        actionLabel: "Probe",
        run: () => {
          const target = state.circuit?.components?.find((x) => x.kind === "led" || x.kind === "switch") || state.circuit?.components?.[0];
          if (target) openComponentDso(target.id);
        },
      },
      {
        id: "promote",
        title: "Promote prototype to 4-layer FR4 PCB",
        hint: "Switch platform from Breadboard to PCB and autoroute copper traces.",
        check: (c, entry) => Boolean(entry?.storyDone?.includes("bb")) && (c?.board?.style === "pcb"),
        actionLabel: "Promote PCB",
        run: () => {
          document.querySelector('#board-style-group [data-style="pcb"]')?.click();
          el("btn-autoroute")?.click();
        },
      },
    ],
  },
  {
    id: "rf_keepout",
    title: "RF Keepout & DRC Hardening",
    badge: "5 steps · DRC-301",
    summary: "Harden a wireless PCB with an RF antenna keepout zone, 4× M3 corner mounting holes, keepout-aware octilinear detour autorouting, and 6-gate release review.",
    initMode: "template",
    templateId: "mosfet_led_driver",
    style: "pcb",
    firstCircuitName: "RF Driver Hardening Rev A",
    steps: [
      {
        id: "rf_part",
        title: "Place an ESP32 / RF module or inspect board",
        hint: "Insert an ESP32-C3 or wireless MCU from the 100-part Hardware Vault.",
        check: (c, entry) => Boolean(entry?.storyDone?.includes("vault_part")) || (c?.components?.some((x) => /esp32|stm32|nrf|rp2040/i.test(`${x.part_number || ""} ${x.label || ""}`))),
        actionLabel: "ESP32 Vault",
        run: () => openCatalogModal("", "ESP32"),
      },
      {
        id: "keepout",
        title: "Add an RF Antenna keepout zone",
        hint: "Define a copper exclusion box enforced by DRC-301.",
        check: (c) => (c?.board?.keepouts?.length || 0) > 0,
        actionLabel: "+ RF Keepout",
        run: () => {
          openBoardInspectorTab("layout");
          el("btn-add-rf-keepout")?.click();
        },
      },
      {
        id: "holes",
        title: "Add 4× M3 corner mounting holes",
        hint: "Insert plated M3 mechanical mounting holes checked by DFM-302.",
        check: (c) => (c?.board?.mounting_holes?.length || 0) >= 4,
        actionLabel: "+ 4× M3",
        run: () => {
          openBoardInspectorTab("layout");
          el("btn-add-m3-holes")?.click();
        },
      },
      {
        id: "drc_zero",
        title: "Detour route to 0 DRC errors",
        hint: "Run Smart Auto-Fix DRC so traces detour cleanly around the RF keepout.",
        check: () => (state.lastDrc?.error_count ?? 1) === 0,
        actionLabel: "DRC Tab",
        run: () => openBoardInspectorTab("drc"),
      },
      {
        id: "signoff",
        title: "Complete 6-Gate Fabrication Sign-Off",
        hint: "Review the release readiness score, BOM rollup, and Markdown dossier.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("signoff")),
        actionLabel: "Sign-Off",
        run: () => openDesignReviewModal(),
      },
    ],
  },
  {
    id: "datasheet_forge",
    title: "Datasheet-to-3D Spec Forge",
    badge: "4 steps · ocspec/v1",
    summary: "Convert a raw vendor datasheet into a 100%-validated ocspec/v1 YAML specification, render its parametric 3D package onto your PCB, and checkpoint the revision.",
    initMode: "blank",
    style: "pcb",
    firstCircuitName: "Custom Spec Carrier Board",
    steps: [
      {
        id: "open_forge",
        title: "Open Spec Forge & Datasheet Ingest",
        hint: "Launch the declarative ocspec/v1 auto-processor.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("open_forge")),
        actionLabel: "Spec Forge",
        run: () => {
          openCatalogModal();
          switchVaultTab("forge");
          markBuilderEvent("open_forge");
        },
      },
      {
        id: "forge_ingest",
        title: "Auto-process a datasheet into ocspec/v1",
        hint: "Pick any vendor sample (ESP32-C6, INA219, TPS62130) and click Auto-Process.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("forge_ingest")),
        actionLabel: "Ingest",
        run: () => {
          openCatalogModal();
          switchVaultTab("forge");
          markBuilderEvent("open_forge");
        },
      },
      {
        id: "forge_render",
        title: "Register & render custom part in 3D",
        hint: "Click 'Register & Render on 3D Board' to spawn its parametric 3D body.",
        check: (_c, entry) => Boolean(entry?.storyDone?.includes("forge_render")),
        actionLabel: "Render 3D",
        run: () => {
          openCatalogModal();
          switchVaultTab("forge");
        },
      },
      {
        id: "snapshot",
        title: "Save a persisted Revision Snapshot",
        hint: "Lock this custom-part board state into disk-backed revision history.",
        check: (_c, entry) => (entry?.snapshots?.length || 0) > 0,
        actionLabel: "+ Snapshot",
        run: () => saveCircuitSnapshot("Custom ocspec/v1 Rev 1"),
      },
    ],
  },
];

function getBuilderStory(storyId) {
  return BUILDER_STORIES.find((s) => s.id === storyId) || null;
}

function uid(prefix = "id") {
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
}

function formatRelativeTime(ts) {
  if (!ts) return "Just now";
  const diffSec = Math.max(0, Math.round((Date.now() - ts) / 1000));
  if (diffSec < 15) return "Just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  const m = Math.round(diffSec / 60);
  if (m < 60) return `${m}m ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h}h ago`;
  return `${Math.round(h / 24)}d ago`;
}

// ============================================================================
// PLUGGABLE STORAGE PROVIDER HOOKS (DISK vs CLOUD vs BROWSER LOCAL)
// Exposed publicly as `window.OpenCircuitStorage` for custom adapters & hooks.
// ============================================================================

const STORAGE_CONFIG_KEY = "opencircuit_storage_config_v1";

function loadStorageConfig() {
  try {
    const raw = localStorage.getItem(STORAGE_CONFIG_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && typeof parsed === "object") {
        return {
          mode: parsed.mode || "disk", // "disk" | "cloud" | "local" | custom adapter id
          cloudUrl: String(parsed.cloudUrl || ""),
          cloudNamespace: String(parsed.cloudNamespace || "default"),
          cloudToken: String(parsed.cloudToken || ""),
          cloudViaGateway: parsed.cloudViaGateway !== false,
        };
      }
    }
  } catch {}
  return {
    mode: "disk",
    cloudUrl: "",
    cloudNamespace: "default",
    cloudToken: "",
    cloudViaGateway: true,
  };
}

function saveStorageConfigToLocal(cfg) {
  try {
    localStorage.setItem(STORAGE_CONFIG_KEY, JSON.stringify(cfg));
  } catch {}
}

function buildCloudHeaders(cfg) {
  const h = { "Content-Type": "application/json", Accept: "application/json" };
  if (cfg.cloudToken) h.Authorization = `Bearer ${cfg.cloudToken}`;
  if (cfg.cloudNamespace) h["X-OpenCircuit-Namespace"] = cfg.cloudNamespace;
  return h;
}

const StorageManager = (() => {
  const adapters = new Map();
  const listeners = new Map(); // event -> Set<fn>
  let config = loadStorageConfig();

  function emit(event, payload) {
    const set = listeners.get(event);
    if (!set) return;
    for (const fn of set) {
      try {
        fn(payload);
      } catch (err) {
        console.warn(`[OpenCircuitStorage] hook ${event} error:`, err);
      }
    }
  }

  async function emitAsync(event, payload) {
    const set = listeners.get(event);
    if (!set) return payload;
    let cur = payload;
    for (const fn of set) {
      const res = await fn(cur);
      if (res !== undefined) cur = res;
    }
    return cur;
  }

  function registerAdapter(id, adapter) {
    if (!id || !adapter) return;
    adapters.set(String(id), { id: String(id), ...adapter });
  }

  function getActiveAdapter() {
    return adapters.get(config.mode) || adapters.get("sqlite") || adapters.get("disk") || adapters.get("local");
  }

  // 0. Built-in Embedded SQLite WAL Adapter (Connect-Go Gateway :8080 -> opencircuit.db)
  registerAdapter("sqlite", {
    mode: "sqlite",
    label: "SQLite WAL (:8080)",
    async saveProject(proj, makeActive) {
      const res = await fetch(
        `${WORKSPACE_API_BASE}/api/v1/projects/${encodeURIComponent(proj.id)}?active=${makeActive ? "1" : "0"}`,
        { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(proj) },
      );
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data = await res.json();
      return { ok: true, mode: data.storage || "sqlite", location: data.storageDir || state.storageDir || ".opencircuit/workspace/opencircuit.db" };
    },
    async deleteProject(projectId) {
      await fetch(`${WORKSPACE_API_BASE}/api/v1/projects/${encodeURIComponent(projectId)}`, { method: "DELETE" });
    },
    async syncWorkspace(ws) {
      const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/workspace/sync`, {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(ws),
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return res.json();
    },
    async checkStatus() {
      const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/storage/status`);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return res.json();
    },
  });

  // 1. Built-in Local Disk Adapter (Connect-Go Gateway :8080 -> .opencircuit/workspace)
  registerAdapter("disk", {
    mode: "disk",
    label: "Local Disk (:8080)",
    async saveProject(proj, makeActive) {
      const res = await fetch(
        `${WORKSPACE_API_BASE}/api/v1/projects/${encodeURIComponent(proj.id)}?active=${makeActive ? "1" : "0"}`,
        { method: "PUT", headers: { "Content-Type": "application/json" }, body: JSON.stringify(proj) },
      );
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data = await res.json();
      return { ok: true, mode: data.storage || "disk", location: data.storageDir || state.storageDir || ".opencircuit/workspace" };
    },
    async deleteProject(projectId) {
      await fetch(`${WORKSPACE_API_BASE}/api/v1/projects/${encodeURIComponent(projectId)}`, { method: "DELETE" });
    },
    async syncWorkspace(ws) {
      const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/workspace/sync`, {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(ws),
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return res.json();
    },
    async checkStatus() {
      const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/storage/status`);
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return res.json();
    },
  });

  // 2. Built-in Cloud Sync Adapter (Direct Cloud HTTPS API or Gateway Hybrid Disk+Cloud)
  registerAdapter("cloud", {
    mode: "cloud",
    label: "Cloud Sync API",
    endpoint() {
      if (config.cloudViaGateway) return WORKSPACE_API_BASE;
      return String(config.cloudUrl || "").replace(/\/+$/, "");
    },
    async configureRemoteIfNeeded() {
      if (!config.cloudUrl) throw new Error("Cloud API Base URL is required");
      if (config.cloudViaGateway) {
        const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/storage/config`, {
          method: "PUT",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            driver: "cloud",
            cloudUrl: config.cloudUrl,
            cloudToken: config.cloudToken,
            cloudNamespace: config.cloudNamespace,
          }),
        });
        if (!res.ok) {
          const err = await res.json().catch(() => ({}));
          throw new Error(err.error || `Gateway config HTTP ${res.status}`);
        }
      }
    },
    async saveProject(proj, makeActive) {
      const base = this.endpoint();
      if (!base) throw new Error("Cloud API Base URL not configured");
      const res = await fetch(
        `${base}/api/v1/projects/${encodeURIComponent(proj.id)}?active=${makeActive ? "1" : "0"}`,
        { method: "PUT", headers: buildCloudHeaders(config), body: JSON.stringify(proj) },
      );
      if (!res.ok) throw new Error(`Cloud save HTTP ${res.status}`);
      return { ok: true, mode: "cloud", location: config.cloudUrl || base };
    },
    async deleteProject(projectId) {
      const base = this.endpoint();
      if (!base) return;
      await fetch(`${base}/api/v1/projects/${encodeURIComponent(projectId)}`, {
        method: "DELETE",
        headers: buildCloudHeaders(config),
      });
    },
    async syncWorkspace(ws) {
      const base = this.endpoint();
      if (!base) throw new Error("Cloud API Base URL not configured");
      const res = await fetch(`${base}/api/v1/workspace/sync`, {
        method: "PUT",
        headers: buildCloudHeaders(config),
        body: JSON.stringify(ws),
      });
      if (!res.ok) throw new Error(`Cloud sync HTTP ${res.status}`);
      const data = await res.json();
      return { ...data, storage: "cloud", storageDir: config.cloudUrl || data.storageDir || "cloud" };
    },
  });

  // 3. Built-in Air-Gapped Browser Local Storage Adapter
  registerAdapter("local", {
    mode: "local",
    label: "Browser Local Only",
    async saveProject() {
      return { ok: true, mode: "local", location: "localStorage" };
    },
    async deleteProject() {},
    async syncWorkspace(ws) {
      return { ok: true, storage: "local", storageDir: "localStorage", projects: ws.projects, activeProjectId: ws.activeProjectId };
    },
  });

  return {
    registerAdapter,
    listAdapters() {
      return Array.from(adapters.values()).map((a) => ({ id: a.id, mode: a.mode, label: a.label || a.id }));
    },
    getConfig() {
      return { ...config };
    },
    getHookCount() {
      let n = 0;
      for (const s of listeners.values()) n += s.size;
      return n;
    },
    on(event, fn) {
      if (!event || typeof fn !== "function") return () => {};
      if (!listeners.has(event)) listeners.set(event, new Set());
      listeners.get(event).add(fn);
      updateSaveStatusUi();
      return () => {
        listeners.get(event)?.delete(fn);
        updateSaveStatusUi();
      };
    },
    off(event, fn) {
      listeners.get(event)?.delete(fn);
      updateSaveStatusUi();
    },
    async setConfig(next) {
      const prev = { ...config };
      config = { ...config, ...next };
      saveStorageConfigToLocal(config);
      if (config.mode === "sqlite" || config.mode === "disk") {
        try {
          await fetch(`${WORKSPACE_API_BASE}/api/v1/storage/config`, {
            method: "PUT",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ driver: config.mode }),
          });
        } catch {}
      } else if (config.mode === "cloud") {
        const cloudAdapter = adapters.get("cloud");
        if (cloudAdapter?.configureRemoteIfNeeded) {
          await cloudAdapter.configureRemoteIfNeeded();
        }
      }
      emit("onProviderChange", { previous: prev, current: { ...config } });
      await syncWorkspaceWithGatewayOnBoot();
      return { ...config };
    },
    async saveProject(proj, makeActive = true) {
      const adapter = getActiveAdapter();
      const prepared = await emitAsync("beforeSave", proj);
      const res = await adapter.saveProject(prepared, makeActive);
      emit("afterSave", { project: prepared, result: res, mode: adapter.mode });
      return res;
    },
    async deleteProject(projectId) {
      const adapter = getActiveAdapter();
      await emitAsync("beforeDelete", projectId);
      await adapter.deleteProject(projectId);
      emit("afterDelete", { id: projectId, mode: adapter.mode });
    },
    async syncWorkspace(ws) {
      const adapter = getActiveAdapter();
      const merged = await adapter.syncWorkspace(ws);
      emit("afterSync", { result: merged, mode: adapter.mode });
      return merged;
    },
    async syncNow() {
      return syncWorkspaceWithGatewayOnBoot();
    },
  };
})();

if (typeof window !== "undefined") {
  window.OpenCircuitStorage = StorageManager;
}

function updateSaveStatusUi() {
  const cfg = StorageManager.getConfig();
  const pill = el("btn-save-status");
  const txt = el("save-status-text");
  if (pill && txt) {
    pill.classList.toggle("is-dirty", Boolean(state.dirty));
    pill.classList.toggle("is-disk", !state.dirty && (state.storageMode === "disk" || state.storageMode === "sqlite"));
    pill.classList.toggle("is-cloud", !state.dirty && state.storageMode === "cloud");
    if (state.dirty) {
      setTextFast(txt, "Saving…");
    } else if (state.storageMode === "cloud") {
      setTextFast(txt, "Saved · Cloud");
    } else if (state.storageMode === "sqlite") {
      setTextFast(txt, "Saved · SQLite");
    } else if (state.storageMode === "disk") {
      setTextFast(txt, "Saved · Disk");
    } else {
      setTextFast(txt, "Saved · Local");
    }
  }
  const hubPill = el("hub-storage-pill");
  if (hubPill) {
    hubPill.classList.toggle("is-disk", state.storageMode === "disk" || state.storageMode === "sqlite");
    hubPill.classList.toggle("is-cloud", state.storageMode === "cloud");
    if (state.storageMode === "cloud") {
      setTextFast(hubPill, `Storage: Cloud (${cfg.cloudNamespace || "default"}) ⌄`);
    } else if (state.storageMode === "sqlite") {
      setTextFast(hubPill, `Storage: SQLite WAL ⌄`);
    } else if (state.storageMode === "disk") {
      setTextFast(hubPill, `Storage: Disk ⌄`);
    } else {
      setTextFast(hubPill, `Storage: Local ⌄`);
    }
  }
  const msgEl = el("hub-storage-status-msg");
  if (msgEl) {
    if (state.storageMode === "cloud") {
      setTextFast(msgEl, `Active: Cloud (${cfg.cloudUrl || "custom"} · ns=${cfg.cloudNamespace || "default"}${cfg.cloudViaGateway ? " · hybrid disk cache" : ""})`);
    } else if (state.storageMode === "sqlite") {
      setTextFast(msgEl, `Active: Embedded SQLite WAL (${state.storageDir || ".opencircuit/workspace/opencircuit.db"}) via :8080`);
    } else if (state.storageMode === "disk") {
      setTextFast(msgEl, `Active: Flat Disk JSON (${state.storageDir || ".opencircuit/workspace"}) via :8080`);
    } else {
      setTextFast(msgEl, `Active: Browser localStorage (${cfg.mode === "local" ? "offline mode" : "gateway offline fallback"})`);
    }
  }
  const hookLbl = el("hub-storage-hooks-lbl");
  if (hookLbl) {
    const hc = StorageManager.getHookCount();
    const ac = StorageManager.listAdapters().length;
    setTextFast(hookLbl, `${ac} adapters · ${hc} hook${hc === 1 ? "" : "s"} · window.OpenCircuitStorage`);
  }
}

function syncStorageDrawerInputs(selectedMode = null) {
  const cfg = StorageManager.getConfig();
  const mode = selectedMode || cfg.mode || "disk";
  for (const btn of document.querySelectorAll("#hub-storage-mode-group [data-storage-mode]")) {
    btn.classList.toggle("active", btn.dataset.storageMode === mode);
  }
  el("hub-cloud-fields")?.classList.toggle("hidden", mode !== "cloud");
  if (selectedMode === null) {
    if (el("cloud-url-input")) el("cloud-url-input").value = cfg.cloudUrl || "";
    if (el("cloud-ns-input")) el("cloud-ns-input").value = cfg.cloudNamespace || "default";
    if (el("cloud-token-input")) el("cloud-token-input").value = cfg.cloudToken || "";
    if (el("cloud-via-gw-chk")) el("cloud-via-gw-chk").checked = cfg.cloudViaGateway !== false;
  }
}

async function syncProjectToDisk(proj, makeActive = true) {
  if (!proj || !proj.id) return false;
  try {
    const res = await StorageManager.saveProject(proj, makeActive);
    state.storageMode = res?.mode || StorageManager.getConfig().mode || "disk";
    if (res?.location) state.storageDir = res.location;
    state.dirty = false;
    updateSaveStatusUi();
    return true;
  } catch {
    state.storageMode = "local";
    state.dirty = false;
    updateSaveStatusUi();
    return false;
  }
}

async function deleteProjectOnDisk(projectId) {
  if (!projectId) return;
  try {
    await StorageManager.deleteProject(projectId);
  } catch {}
}

async function syncWorkspaceWithGatewayOnBoot() {
  const cfg = StorageManager.getConfig();
  if (cfg.mode === "local") {
    state.storageMode = "local";
    state.storageDir = "localStorage";
    updateSaveStatusUi();
    renderProjectWorkspaceUi();
    return;
  }
  try {
    const data = await StorageManager.syncWorkspace({
      version: 3,
      activeProjectId: state.activeProjectId,
      projects: state.projects.slice(0, 24),
      updatedAt: Date.now(),
    });
    state.storageMode = data.storage || cfg.mode || "disk";
    state.storageDir = data.storageDir || (state.storageMode === "cloud" ? cfg.cloudUrl : ".opencircuit/workspace");

    if (Array.isArray(data.projects) && data.projects.length > 0) {
      const prevActive = getActiveCircuitEntry();
      const prevUpdated = prevActive?.updatedAt || 0;
      state.projects = data.projects;
      if (data.activeProjectId && state.projects.some((p) => p.id === data.activeProjectId)) {
        state.activeProjectId = data.activeProjectId;
      }
      persistWorkspaceProjects(false);
      const nextProj = getActiveProject();
      const nextEntry = nextProj?.circuits?.find((c) => c.id === nextProj.activeCircuitId) || nextProj?.circuits?.[0];
      if (nextEntry && (nextEntry.id !== state.activeCircuitEntryId || (nextEntry.updatedAt || 0) > prevUpdated)) {
        loadCircuitEntryIntoEngine(nextEntry, false);
      } else {
        renderProjectWorkspaceUi();
      }
    }
    updateSaveStatusUi();
  } catch {
    state.storageMode = "local";
    updateSaveStatusUi();
    renderProjectWorkspaceUi();
  }
}

function scheduleProjectAutosave() {
  if (state.loadingCircuitEntry || !state.engine || !state.circuit) return;
  state.dirty = true;
  updateSaveStatusUi();
  if (state.autosaveTimer) clearTimeout(state.autosaveTimer);
  state.autosaveTimer = setTimeout(() => {
    state.autosaveTimer = null;
    syncActiveCircuitIntoProject(true);
  }, 650);
}

function makeDefaultLibraryCircuitEntries() {
  const now = Date.now();
  return state.presets.map((p) => ({
    id: uid(`cir_${p.id.slice(0, 6)}`),
    name: p.name,
    presetId: p.id,
    style: p.id === "breadboard_logic_lab" ? "breadboard" : "pcb",
    mask: p.solder_mask || "matte_obsidian",
    partsCount: p.component_count || 0,
    netsCount: p.net_count || 0,
    widthMm: p.width_mm || 96,
    heightMm: p.height_mm || 64,
    layers: p.layer_count || 4,
    yaml: null,
    storyId: "",
    storyDone: [],
    snapshots: [],
    updatedAt: now,
  }));
}

function getActiveProject() {
  return state.projects.find((p) => p.id === state.activeProjectId) || state.projects[0] || null;
}

function getActiveCircuitEntry() {
  const proj = getActiveProject();
  if (!proj) return null;
  return proj.circuits.find((c) => c.id === state.activeCircuitEntryId) || proj.circuits[0] || null;
}

function persistWorkspaceProjects(pushToDisk = true) {
  try {
    const payload = {
      version: 3,
      activeProjectId: state.activeProjectId,
      projects: state.projects.slice(0, 24),
    };
    localStorage.setItem(WORKSPACE_PROJECTS_KEY, JSON.stringify(payload));
  } catch (err) {
    setWhisper(`Workspace storage notice: ${err}`);
  }
  if (pushToDisk) {
    const active = getActiveProject();
    if (active) {
      syncProjectToDisk(active, true);
    }
  } else {
    state.dirty = false;
    updateSaveStatusUi();
  }
}

function syncActiveCircuitIntoProject(silent = true) {
  if (!state.engine || !state.circuit) return;
  const proj = getActiveProject();
  const entry = getActiveCircuitEntry();
  if (!proj || !entry) return;
  if (state.autosaveTimer) {
    clearTimeout(state.autosaveTimer);
    state.autosaveTimer = null;
  }
  try {
    entry.yaml = state.engine.export_yaml();
    entry.name = state.circuit.name || entry.name;
    entry.style = state.circuit.board?.style || entry.style || "pcb";
    entry.mask = state.circuit.board?.solder_mask || entry.mask || "matte_obsidian";
    entry.partsCount = state.circuit.components?.length || 0;
    entry.netsCount = state.circuit.nets?.length || 0;
    entry.widthMm = Math.round(state.circuit.board?.width_mm || 96);
    entry.heightMm = Math.round(state.circuit.board?.height_mm || 64);
    entry.layers = state.circuit.board?.layer_count || 4;
    if (!Array.isArray(entry.snapshots)) entry.snapshots = [];
    if (!Array.isArray(entry.storyDone)) entry.storyDone = [];
    entry.updatedAt = Date.now();
    proj.activeCircuitId = entry.id;
    proj.updatedAt = Date.now();
    state.dirty = false;
    persistWorkspaceProjects(true);
    renderProjectWorkspaceUi();
    if (!silent) {
      setWhisper(`Saved "${entry.name}" into project "${proj.name}"`);
    }
  } catch (err) {
    if (!silent) setWhisper(`Save notice: ${err}`);
  }
}

function initWorkspaceProjects() {
  let loaded = null;
  try {
    const raw = localStorage.getItem(WORKSPACE_PROJECTS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (parsed && Array.isArray(parsed.projects) && parsed.projects.length > 0) {
        loaded = parsed;
      }
    }
  } catch {}

  if (loaded) {
    state.projects = loaded.projects.map((p) => ({
      ...p,
      circuits: (p.circuits || []).map((c) => ({
        storyId: "",
        storyDone: [],
        snapshots: [],
        ...c,
      })),
    }));
    state.activeProjectId = loaded.activeProjectId || state.projects[0].id;
    try {
      localStorage.removeItem(LEGACY_SAVED_PROJECTS_KEY);
    } catch {}
  } else {
    const now = Date.now();
    const defaultCircuits = makeDefaultLibraryCircuitEntries();
    try {
      const legacyRaw = localStorage.getItem(LEGACY_SAVED_PROJECTS_KEY);
      const legacyList = legacyRaw ? JSON.parse(legacyRaw) : [];
      if (Array.isArray(legacyList)) {
        for (const old of legacyList) {
          if (old?.yaml) {
            defaultCircuits.unshift({
              id: uid("cir_sav"),
              name: old.name || "Saved Board",
              presetId: null,
              style: old.style || "pcb",
              mask: "matte_obsidian",
              partsCount: old.parts || 0,
              netsCount: old.nets || 0,
              widthMm: 96,
              heightMm: 64,
              layers: 4,
              yaml: old.yaml,
              storyId: "",
              storyDone: [],
              snapshots: [],
              updatedAt: old.savedAt || now,
            });
          }
        }
      }
      localStorage.removeItem(LEGACY_SAVED_PROJECTS_KEY);
    } catch {}

    const starterProj = {
      id: "proj_starter",
      name: "Starter Workspace",
      description: "Initialized with the default library of 10 reference circuits",
      storyId: "rf_keepout",
      createdAt: now,
      updatedAt: now,
      activeCircuitId: defaultCircuits[0]?.id || null,
      circuits: defaultCircuits,
    };
    if (defaultCircuits[0]) defaultCircuits[0].storyId = "rf_keepout";
    state.projects = [starterProj];
    state.activeProjectId = starterProj.id;
    persistWorkspaceProjects(false);
  }

  const proj = getActiveProject();
  if (proj) {
    state.activeProjectId = proj.id;
    const target = proj.circuits.find((c) => c.id === proj.activeCircuitId) || proj.circuits[0];
    if (target) {
      loadCircuitEntryIntoEngine(target, false);
    } else {
      refreshCircuitState(true);
    }
  } else {
    refreshCircuitState(true);
  }
  renderProjectWorkspaceUi();
  renderBuilderStoryUi();
  syncWorkspaceWithGatewayOnBoot();
}

function loadCircuitEntryIntoEngine(entry, announce = true) {
  if (!state.engine || !entry) return;
  state.loadingCircuitEntry = true;
  try {
    state.activeCircuitEntryId = entry.id;
    const proj = getActiveProject();
    if (proj) {
      proj.activeCircuitId = entry.id;
      persistWorkspaceProjects(false);
    }

    if (entry.yaml) {
      try {
        state.engine.compile_yaml(entry.yaml);
        state.activePresetId = entry.presetId || null;
      } catch {
        if (entry.presetId) {
          state.engine.load_preset(entry.presetId);
          state.activePresetId = entry.presetId;
        } else {
          state.engine.new_blank_board_json(entry.name || "Untitled Board", entry.style || "pcb", entry.widthMm || 96, entry.heightMm || 64);
          state.activePresetId = null;
        }
      }
    } else if (entry.presetId) {
      state.engine.load_preset(entry.presetId);
      state.activePresetId = entry.presetId;
    } else {
      state.engine.new_blank_board_json(entry.name || "Untitled Board", entry.style || "pcb", entry.widthMm || 96, entry.heightMm || 64);
      state.activePresetId = null;
    }

    closeComponentDso(false);
    refreshCircuitState(true);
    entry.partsCount = state.circuit?.components?.length || entry.partsCount;
    entry.netsCount = state.circuit?.nets?.length || entry.netsCount;
    entry.style = state.circuit?.board?.style || entry.style;
    entry.mask = state.circuit?.board?.solder_mask || entry.mask;
    if (!Array.isArray(entry.snapshots)) entry.snapshots = [];
    if (!Array.isArray(entry.storyDone)) entry.storyDone = [];
    renderProjectWorkspaceUi();
    evaluateBuilderStoryProgress(false);
    if (announce) setWhisper(`Opened "${entry.name}" in ${proj?.name || "Project"}`);
  } finally {
    state.loadingCircuitEntry = false;
  }
}

function openProjectCircuit(circuitEntryId) {
  const proj = getActiveProject();
  if (!proj) return;
  const entry = proj.circuits.find((c) => c.id === circuitEntryId);
  if (!entry || entry.id === state.activeCircuitEntryId) return;
  syncActiveCircuitIntoProject(true);
  loadCircuitEntryIntoEngine(entry, true);
}

function switchToProject(projectId) {
  const target = state.projects.find((p) => p.id === projectId);
  if (!target || target.id === state.activeProjectId) return;
  syncActiveCircuitIntoProject(true);
  state.activeProjectId = target.id;
  const entry = target.circuits.find((c) => c.id === target.activeCircuitId) || target.circuits[0];
  persistWorkspaceProjects(true);
  if (entry) {
    loadCircuitEntryIntoEngine(entry, false);
  } else {
    bootstrapCircuitInActiveProject({
      name: "Main Board",
      source: "blank",
      style: "pcb",
      widthMm: 96,
      heightMm: 64,
    });
  }
  setWhisper(`Switched to project "${target.name}" (${target.circuits.length} circuits)`);
}

function createProject({ name, description = "", initMode = "blank", firstCircuitName = "Main Controller Board", style = "pcb", storyId = "", templateId = "mosfet_led_driver" }) {
  if (!state.engine) return null;
  syncActiveCircuitIntoProject(true);
  const cleanName = (name || "").trim() || `Hardware Project ${state.projects.length + 1}`;
  const now = Date.now();
  let circuits = [];

  if (initMode === "default_library") {
    circuits = makeDefaultLibraryCircuitEntries();
  } else if (initMode === "template") {
    const tpl = state.presets.find((p) => p.id === templateId) || state.presets[0];
    state.engine.load_preset(tpl.id);
    let yaml = state.engine.export_yaml();
    const cName = (firstCircuitName || "").trim() || tpl.name;
    yaml = yaml.replace(/^name:.*$/m, `name: ${JSON.stringify(cName)}`);
    try {
      state.engine.compile_yaml(yaml);
    } catch {}
    const cur = JSON.parse(state.engine.get_circuit_json());
    circuits = [
      {
        id: uid("cir"),
        name: cName,
        presetId: tpl.id,
        style: cur.board?.style || style,
        mask: cur.board?.solder_mask || tpl.solder_mask || "matte_obsidian",
        partsCount: cur.components?.length || 0,
        netsCount: cur.nets?.length || 0,
        widthMm: Math.round(cur.board?.width_mm || 96),
        heightMm: Math.round(cur.board?.height_mm || 64),
        layers: cur.board?.layer_count || 4,
        yaml,
        storyId: storyId || "",
        storyDone: [],
        snapshots: [],
        updatedAt: now,
      },
    ];
  } else {
    const isBb = style === "breadboard";
    const w = isBb ? 116 : 96;
    const h = isBb ? 72 : 64;
    const cName = (firstCircuitName || "").trim() || (isBb ? "Main Breadboard" : "Main PCB");
    state.engine.new_blank_board_json(cName, style, w, h);
    const yaml = state.engine.export_yaml();
    const cur = JSON.parse(state.engine.get_circuit_json());
    circuits = [
      {
        id: uid("cir"),
        name: cur.name || cName,
        presetId: null,
        style: cur.board?.style || style,
        mask: cur.board?.solder_mask || "matte_obsidian",
        partsCount: cur.components?.length || 0,
        netsCount: cur.nets?.length || 0,
        widthMm: Math.round(cur.board?.width_mm || w),
        heightMm: Math.round(cur.board?.height_mm || h),
        layers: cur.board?.layer_count || (style === "pcb" ? 4 : 2),
        yaml,
        storyId: storyId || "",
        storyDone: [],
        snapshots: [],
        updatedAt: now,
      },
    ];
  }

  const proj = {
    id: uid("proj"),
    name: cleanName,
    description:
      (description || "").trim() ||
      (initMode === "default_library"
        ? "Initialized with the default library of 10 reference circuits"
        : storyId
          ? `Guided Builder Story: ${getBuilderStory(storyId)?.title || storyId}`
          : "Custom hardware engineering project"),
    storyId: storyId || "",
    createdAt: now,
    updatedAt: now,
    activeCircuitId: circuits[0]?.id || null,
    circuits,
  };

  state.projects.unshift(proj);
  state.activeProjectId = proj.id;
  persistWorkspaceProjects(true);
  loadCircuitEntryIntoEngine(circuits[0], false);
  setLeftOpen(true);
  switchLeftTab("project");
  setWhisper(
    initMode === "default_library"
      ? `Created project "${proj.name}" initialized with ${circuits.length} default library circuits`
      : `Created project "${proj.name}" → bootstrapped "${circuits[0].name}"`,
  );
  return proj;
}

function launchBuilderStory(storyId) {
  const story = getBuilderStory(storyId);
  if (!story) return;
  closeProjectHubModal();
  const proj = createProject({
    name: `${story.title}`,
    description: story.summary,
    initMode: story.initMode,
    templateId: story.templateId || "mosfet_led_driver",
    firstCircuitName: story.firstCircuitName,
    style: story.style,
    storyId: story.id,
  });
  if (proj) {
    state.storyHudExpanded = true;
    evaluateBuilderStoryProgress(true);
    setWhisper(`Started Builder Story: "${story.title}"`);
  }
}

function saveCircuitSnapshot(customLabel = null) {
  if (!state.engine || !state.circuit) return null;
  syncActiveCircuitIntoProject(true);
  const proj = getActiveProject();
  const entry = getActiveCircuitEntry();
  if (!proj || !entry) return null;
  if (!Array.isArray(entry.snapshots)) entry.snapshots = [];
  const nextNum = entry.snapshots.length + 1;
  const label = (customLabel || "").trim() || `Rev ${nextNum}.0`;
  const snap = {
    id: uid("snap"),
    label,
    partsCount: state.circuit.components?.length || 0,
    netsCount: state.circuit.nets?.length || 0,
    drcErrors: state.lastDrc?.error_count || 0,
    yaml: state.engine.export_yaml(),
    createdAt: Date.now(),
  };
  entry.snapshots.unshift(snap);
  if (entry.snapshots.length > 25) entry.snapshots = entry.snapshots.slice(0, 25);
  entry.updatedAt = Date.now();
  proj.updatedAt = Date.now();
  markBuilderEvent("snapshot", false);
  persistWorkspaceProjects(true);
  renderProjectWorkspaceUi();
  evaluateBuilderStoryProgress(false);
  setWhisper(`Saved revision snapshot "${snap.label}" (${snap.partsCount} parts · ${snap.drcErrors} DRC err)`);
  return snap;
}

function restoreCircuitSnapshot(snapId) {
  const entry = getActiveCircuitEntry();
  if (!entry || !Array.isArray(entry.snapshots) || !state.engine) return;
  const snap = entry.snapshots.find((s) => s.id === snapId);
  if (!snap || !snap.yaml) return;
  try {
    state.engine.compile_yaml(snap.yaml);
    closeComponentDso(false);
    refreshCircuitState(true);
    syncActiveCircuitIntoProject(true);
    setWhisper(`Restored revision "${snap.label}"`);
  } catch (err) {
    setWhisper(`Could not restore snapshot: ${err}`);
  }
}

function deleteCircuitSnapshot(snapId) {
  const proj = getActiveProject();
  const entry = getActiveCircuitEntry();
  if (!proj || !entry || !Array.isArray(entry.snapshots)) return;
  entry.snapshots = entry.snapshots.filter((s) => s.id !== snapId);
  entry.updatedAt = Date.now();
  proj.updatedAt = Date.now();
  persistWorkspaceProjects(true);
  renderProjectWorkspaceUi();
}

function renameActiveProject() {
  const proj = getActiveProject();
  if (!proj) return;
  const next = window.prompt("Rename project:", proj.name);
  if (!next || !next.trim() || next.trim() === proj.name) return;
  proj.name = next.trim();
  proj.updatedAt = Date.now();
  persistWorkspaceProjects(true);
  renderProjectWorkspaceUi();
  if (state.hubOpen) renderProjectHubModal();
  setWhisper(`Renamed project to "${proj.name}"`);
}

function renameActiveCircuitInline() {
  const entry = getActiveCircuitEntry();
  if (!entry || !state.engine) return;
  const next = window.prompt("Rename circuit:", entry.name);
  if (!next || !next.trim() || next.trim() === entry.name) return;
  const clean = next.trim();
  entry.name = clean;
  try {
    const yaml = state.engine.export_yaml().replace(/^name:.*$/m, `name: ${JSON.stringify(clean)}`);
    state.engine.compile_yaml(yaml);
    refreshCircuitState(false);
  } catch {}
  if (el("circuit-title")) setTextFast(el("circuit-title"), clean);
  syncActiveCircuitIntoProject(true);
  setWhisper(`Renamed circuit to "${clean}"`);
}

function importProjectJsonFile(file) {
  if (!file) return;
  const reader = new FileReader();
  reader.onload = () => {
    try {
      const parsed = JSON.parse(String(reader.result || ""));
      if (!parsed || !Array.isArray(parsed.circuits) || parsed.circuits.length === 0) {
        setWhisper("Invalid .ocproj.json bundle: missing circuits array");
        return;
      }
      const now = Date.now();
      const imported = {
        id: uid("proj_imp"),
        name: String(parsed.name || file.name.replace(/\.ocproj\.json$|\.json$/i, "") || "Imported Project"),
        description: String(parsed.description || "Imported OpenCircuit project bundle"),
        storyId: String(parsed.storyId || ""),
        createdAt: parsed.createdAt || now,
        updatedAt: now,
        activeCircuitId: null,
        circuits: parsed.circuits.map((c) => ({
          id: uid("cir"),
          name: String(c.name || "Circuit"),
          presetId: c.presetId || null,
          style: c.style || "pcb",
          mask: c.mask || "matte_obsidian",
          partsCount: Number(c.partsCount || 0),
          netsCount: Number(c.netsCount || 0),
          widthMm: Number(c.widthMm || 96),
          heightMm: Number(c.heightMm || 64),
          layers: Number(c.layers || 4),
          yaml: c.yaml || null,
          storyId: String(c.storyId || ""),
          storyDone: Array.isArray(c.storyDone) ? c.storyDone : [],
          snapshots: Array.isArray(c.snapshots) ? c.snapshots : [],
          updatedAt: c.updatedAt || now,
        })),
      };
      imported.activeCircuitId = imported.circuits[0].id;
      syncActiveCircuitIntoProject(true);
      state.projects.unshift(imported);
      state.activeProjectId = imported.id;
      persistWorkspaceProjects(true);
      loadCircuitEntryIntoEngine(imported.circuits[0], false);
      closeProjectHubModal();
      setLeftOpen(true);
      switchLeftTab("project");
      setWhisper(`Imported project "${imported.name}" (${imported.circuits.length} circuits)`);
    } catch (err) {
      setWhisper(`Project import failed: ${err.message || err}`);
    }
  };
  reader.readAsText(file);
}

function markBuilderEvent(eventKey, persist = true) {
  const entry = getActiveCircuitEntry();
  if (!entry) return;
  if (!Array.isArray(entry.storyDone)) entry.storyDone = [];
  if (!entry.storyDone.includes(eventKey)) {
    entry.storyDone.push(eventKey);
    if (persist) scheduleProjectAutosave();
  }
  evaluateBuilderStoryProgress(false);
}

function evaluateBuilderStoryProgress(persistIfChanged = false) {
  const entry = getActiveCircuitEntry();
  const proj = getActiveProject();
  if (!entry) {
    renderBuilderStoryUi();
    return;
  }
  if (!Array.isArray(entry.storyDone)) entry.storyDone = [];
  const storyId = entry.storyId || proj?.storyId || "blank_to_fab";
  const story = getBuilderStory(storyId);
  if (!story) {
    renderBuilderStoryUi();
    return;
  }

  let changed = false;
  if (state.circuit?.board?.style === "breadboard" && !entry.storyDone.includes("bb")) {
    entry.storyDone.push("bb");
    changed = true;
  }
  for (const step of story.steps) {
    if (step.check(state.circuit, entry) && !entry.storyDone.includes(step.id)) {
      entry.storyDone.push(step.id);
      changed = true;
    }
  }
  if (changed && persistIfChanged) {
    scheduleProjectAutosave();
  }
  renderBuilderStoryUi();
}

function renderBuilderStoryUi() {
  const entry = getActiveCircuitEntry();
  const proj = getActiveProject();
  const storyId = entry?.storyId || proj?.storyId || "blank_to_fab";
  const story = getBuilderStory(storyId) || BUILDER_STORIES[0];
  if (!story) return;

  const doneSet = new Set(entry?.storyDone || []);
  let doneCount = 0;
  const states = story.steps.map((s) => {
    const done = doneSet.has(s.id) || Boolean(s.check(state.circuit, entry));
    if (done) doneCount++;
    return { step: s, done };
  });
  const total = story.steps.length;
  const complete = doneCount >= total;
  const firstPendingIdx = states.findIndex((x) => !x.done);

  const pillTitle = el("story-pill-title");
  const pillProg = el("story-pill-prog");
  const pillDot = el("story-pill-dot");
  const body = el("story-hud-body");
  const desc = el("story-hud-desc");
  const fill = el("story-progress-fill");
  const list = el("story-steps-list");

  if (pillTitle) setTextFast(pillTitle, story.title);
  if (pillProg) setTextFast(pillProg, `${doneCount}/${total}`);
  if (pillDot) pillDot.classList.toggle("is-complete", complete);
  if (body) body.classList.toggle("hidden", !state.storyHudExpanded);
  if (desc) setTextFast(desc, story.summary);
  if (fill) {
    fill.style.width = `${Math.round((doneCount / Math.max(1, total)) * 100)}%`;
    fill.classList.toggle("is-complete", complete);
  }

  if (list) {
    list.innerHTML = "";
    states.forEach(({ step, done }, idx) => {
      const li = document.createElement("li");
      li.className = `story-step-row ${done ? "is-done" : idx === firstPendingIdx ? "is-next" : ""}`;
      li.innerHTML = `
        <span class="story-step-check" aria-hidden="true">${done ? "✓" : ""}</span>
        <div class="story-step-copy">
          <div class="story-step-title">${escAttr(step.title)}</div>
          <div class="story-step-hint">${escAttr(step.hint)}</div>
        </div>
        ${done ? "" : `<button type="button" class="story-step-go mono">${escAttr(step.actionLabel)}</button>`}
      `;
      const goBtn = li.querySelector(".story-step-go");
      if (goBtn) {
        goBtn.onclick = (e) => {
          e.stopPropagation();
          step.run();
        };
      }
      list.appendChild(li);
    });
  }

  const mini = el("project-story-mini");
  if (mini) {
    const nextStep = firstPendingIdx >= 0 ? states[firstPendingIdx].step : null;
    mini.innerHTML = `
      <div class="story-mini-card">
        <div class="story-mini-head">
          <span>${escAttr(story.title)}</span>
          <span class="mono" style="color:${complete ? "#047857" : "#a85224"}">${doneCount}/${total}</span>
        </div>
        <div class="story-mini-sub">${nextStep ? `Next: ${escAttr(nextStep.title)}` : "All milestones verified and ready for fab."}</div>
        <div style="display:flex;gap:5px;margin-top:2px">
          <button type="button" class="mini-btn mono" id="btn-mini-story-open">${state.storyHudExpanded ? "Hide Guide" : "Open Guide"}</button>
          ${nextStep ? `<button type="button" class="mini-btn mono" id="btn-mini-story-next">${escAttr(nextStep.actionLabel)} →</button>` : ""}
        </div>
      </div>
    `;
    el("btn-mini-story-open")?.addEventListener("click", () => {
      state.storyHudExpanded = !state.storyHudExpanded;
      renderBuilderStoryUi();
    });
    if (nextStep) {
      el("btn-mini-story-next")?.addEventListener("click", () => {
        state.storyHudExpanded = true;
        renderBuilderStoryUi();
        nextStep.run();
      });
    }
  }
}

function openProjectHubModal() {
  state.hubOpen = true;
  el("project-hub-modal")?.classList.remove("hidden");
  updateSaveStatusUi();
  renderProjectHubModal();
  setTimeout(() => el("hub-proj-search")?.focus(), 20);
}

function closeProjectHubModal() {
  state.hubOpen = false;
  el("project-hub-modal")?.classList.add("hidden");
}

function renderProjectHubModal() {
  const grid = el("hub-projects-grid");
  const storiesGrid = el("hub-stories-grid");
  const countEl = el("hub-proj-count");
  if (countEl) setTextFast(countEl, String(state.projects.length));

  if (grid) {
    const q = (el("hub-proj-search")?.value || "").trim().toLowerCase();
    const matches = state.projects.filter((p) => {
      if (!q) return true;
      const hay = `${p.name} ${p.description || ""} ${(p.circuits || []).map((c) => c.name).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });
    grid.innerHTML = "";
    for (const p of matches) {
      const isAct = p.id === state.activeProjectId;
      const snapTotal = (p.circuits || []).reduce((acc, c) => acc + (c.snapshots?.length || 0), 0);
      const card = document.createElement("div");
      card.className = `hub-proj-card ${isAct ? "is-active" : ""}`;
      card.innerHTML = `
        <div>
          <div class="hub-proj-top">
            <span class="hub-proj-name">${escAttr(p.name)}</span>
            ${isAct ? `<span class="hub-proj-active-tag mono">ACTIVE</span>` : ""}
          </div>
          <p class="hub-proj-desc">${escAttr(p.description || "Hardware workspace project")}</p>
        </div>
        <div class="hub-proj-meta mono">
          <span>${(p.circuits || []).length} circuit${(p.circuits || []).length === 1 ? "" : "s"}</span>
          <span>${snapTotal} rev${snapTotal === 1 ? "" : "s"}</span>
          <span>Updated ${formatRelativeTime(p.updatedAt)}</span>
        </div>
        <div class="hub-proj-acts">
          <button type="button" class="mini-btn mono hub-open-btn">${isAct ? "Resume" : "Open"}</button>
          <button type="button" class="mini-btn mono hub-rename-btn">Rename</button>
          <button type="button" class="mini-btn mono hub-export-btn">Export</button>
          ${state.projects.length > 1 ? `<button type="button" class="mini-btn mono danger-mini hub-del-btn">Delete</button>` : ""}
        </div>
      `;
      card.querySelector(".hub-open-btn").onclick = () => {
        if (!isAct) switchToProject(p.id);
        closeProjectHubModal();
      };
      card.querySelector(".hub-rename-btn").onclick = () => {
        const next = window.prompt("Rename project:", p.name);
        if (!next || !next.trim()) return;
        p.name = next.trim();
        p.updatedAt = Date.now();
        persistWorkspaceProjects(true);
        renderProjectWorkspaceUi();
        renderProjectHubModal();
      };
      card.querySelector(".hub-export-btn").onclick = () => {
        const slug = p.name.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_|_$/g, "") || "opencircuit_project";
        downloadText(`${slug}.ocproj.json`, JSON.stringify(p, null, 2), "application/json");
      };
      card.querySelector(".hub-del-btn")?.addEventListener("click", () => {
        if (state.projects.length <= 1) return;
        const wasActive = p.id === state.activeProjectId;
        state.projects = state.projects.filter((x) => x.id !== p.id);
        deleteProjectOnDisk(p.id);
        if (wasActive) {
          state.activeProjectId = state.projects[0].id;
          const nextC = state.projects[0].circuits[0];
          if (nextC) loadCircuitEntryIntoEngine(nextC, false);
        }
        persistWorkspaceProjects(true);
        renderProjectWorkspaceUi();
        renderProjectHubModal();
      });
      grid.appendChild(card);
    }
  }

  if (storiesGrid) {
    storiesGrid.innerHTML = "";
    for (const story of BUILDER_STORIES) {
      const card = document.createElement("div");
      card.className = "hub-story-card";
      card.innerHTML = `
        <div>
          <div class="hub-story-top">
            <span class="hub-story-title">${escAttr(story.title)}</span>
            <span class="hub-story-tag mono">${escAttr(story.badge)}</span>
          </div>
          <p class="hub-story-desc">${escAttr(story.summary)}</p>
        </div>
        <div class="hub-story-steps mono">${story.steps.map((s, i) => `${i + 1}. ${escAttr(s.title)}`).join(" · ")}</div>
        <div class="hub-story-foot">
          <span class="muted-xs mono">Creates tracked project &amp; live checklist</span>
          <button type="button" class="btn-solid mono" style="padding:4px 10px;font-size:10.5px">Start Story →</button>
        </div>
      `;
      card.querySelector("button").onclick = () => launchBuilderStory(story.id);
      storiesGrid.appendChild(card);
    }
  }
}

function bootstrapCircuitInActiveProject({ name, source = "blank", style = "pcb", widthMm = 96, heightMm = 64, templateId = "mosfet_led_driver" }) {
  if (!state.engine) return null;
  const proj = getActiveProject();
  if (!proj) return null;
  syncActiveCircuitIntoProject(true);

  const now = Date.now();
  let entry;
  if (source === "template") {
    const tpl = state.presets.find((p) => p.id === templateId) || state.presets[0];
    state.engine.load_preset(tpl.id);
    let yaml = state.engine.export_yaml();
    const customName = (name || "").trim();
    if (customName && customName !== tpl.name) {
      yaml = yaml.replace(/^name:.*$/m, `name: ${JSON.stringify(customName)}`);
      try {
        state.engine.compile_yaml(yaml);
      } catch {}
    }
    const cur = JSON.parse(state.engine.get_circuit_json());
    entry = {
      id: uid("cir"),
      name: customName || tpl.name,
      presetId: tpl.id,
      style: cur.board?.style || "pcb",
      mask: cur.board?.solder_mask || tpl.solder_mask || "matte_obsidian",
      partsCount: cur.components?.length || tpl.component_count || 0,
      netsCount: cur.nets?.length || tpl.net_count || 0,
      widthMm: Math.round(cur.board?.width_mm || tpl.width_mm || 96),
      heightMm: Math.round(cur.board?.height_mm || tpl.height_mm || 64),
      layers: cur.board?.layer_count || tpl.layer_count || 4,
      yaml,
      updatedAt: now,
    };
  } else {
    const isBb = style === "breadboard";
    const w = Math.max(40, Math.min(240, Number(widthMm) || (isBb ? 116 : 96)));
    const h = Math.max(30, Math.min(180, Number(heightMm) || (isBb ? 72 : 64)));
    const cName = (name || "").trim() || (isBb ? `Breadboard ${proj.circuits.length + 1}` : `Board Rev ${proj.circuits.length + 1}`);
    state.engine.new_blank_board_json(cName, style, w, h);
    const yaml = state.engine.export_yaml();
    const cur = JSON.parse(state.engine.get_circuit_json());
    entry = {
      id: uid("cir"),
      name: cur.name || cName,
      presetId: null,
      style: cur.board?.style || style,
      mask: cur.board?.solder_mask || "matte_obsidian",
      partsCount: cur.components?.length || 0,
      netsCount: cur.nets?.length || 0,
      widthMm: Math.round(cur.board?.width_mm || w),
      heightMm: Math.round(cur.board?.height_mm || h),
      layers: cur.board?.layer_count || (style === "pcb" ? 4 : 2),
      yaml,
      updatedAt: now,
    };
  }

  proj.circuits.unshift(entry);
  proj.activeCircuitId = entry.id;
  proj.updatedAt = now;
  persistWorkspaceProjects();
  loadCircuitEntryIntoEngine(entry, false);
  setWhisper(`Bootstrapped "${entry.name}" inside "${proj.name}"`);
  return entry;
}

function registerCurrentEngineCircuitInActiveProject(customName = null) {
  const proj = getActiveProject();
  if (!proj || !state.engine || !state.circuit) return;
  const yaml = state.engine.export_yaml();
  const entry = {
    id: uid("cir_imp"),
    name: customName || state.circuit.name || "Imported Circuit",
    presetId: null,
    style: state.circuit.board?.style || "pcb",
    mask: state.circuit.board?.solder_mask || "matte_obsidian",
    partsCount: state.circuit.components?.length || 0,
    netsCount: state.circuit.nets?.length || 0,
    widthMm: Math.round(state.circuit.board?.width_mm || 96),
    heightMm: Math.round(state.circuit.board?.height_mm || 64),
    layers: state.circuit.board?.layer_count || 4,
    yaml,
    updatedAt: Date.now(),
  };
  proj.circuits.unshift(entry);
  proj.activeCircuitId = entry.id;
  proj.updatedAt = Date.now();
  state.activeCircuitEntryId = entry.id;
  persistWorkspaceProjects();
  renderProjectWorkspaceUi();
}

function seedDefaultLibraryIntoActiveProject() {
  const proj = getActiveProject();
  if (!proj) return;
  syncActiveCircuitIntoProject(true);
  const existingPresets = new Set(proj.circuits.map((c) => c.presetId).filter(Boolean));
  const defaults = makeDefaultLibraryCircuitEntries().filter((c) => !existingPresets.has(c.presetId));
  if (defaults.length === 0) {
    setWhisper(`"${proj.name}" already contains all ${state.presets.length} default library circuits`);
    return;
  }
  proj.circuits.push(...defaults);
  proj.updatedAt = Date.now();
  persistWorkspaceProjects();
  renderProjectWorkspaceUi();
  setWhisper(`Added ${defaults.length} default library circuits to "${proj.name}"`);
}

function duplicateCircuitInProject(entryId) {
  const proj = getActiveProject();
  if (!proj) return;
  if (entryId === state.activeCircuitEntryId) syncActiveCircuitIntoProject(true);
  const src = proj.circuits.find((c) => c.id === entryId);
  if (!src) return;
  const copy = {
    ...src,
    id: uid("cir_dup"),
    name: `${src.name} (Copy)`,
    updatedAt: Date.now(),
  };
  const idx = proj.circuits.indexOf(src);
  proj.circuits.splice(idx + 1, 0, copy);
  proj.updatedAt = Date.now();
  persistWorkspaceProjects();
  loadCircuitEntryIntoEngine(copy, false);
  setWhisper(`Duplicated "${src.name}" in "${proj.name}"`);
}

function deleteCircuitFromProject(entryId) {
  const proj = getActiveProject();
  if (!proj) return;
  if (proj.circuits.length <= 1) {
    setWhisper("A project must contain at least 1 circuit — create another circuit first");
    return;
  }
  const victim = proj.circuits.find((c) => c.id === entryId);
  if (!victim) return;
  proj.circuits = proj.circuits.filter((c) => c.id !== entryId);
  proj.updatedAt = Date.now();
  persistWorkspaceProjects();
  if (state.activeCircuitEntryId === entryId) {
    loadCircuitEntryIntoEngine(proj.circuits[0], false);
  } else {
    renderProjectWorkspaceUi();
  }
  setWhisper(`Removed "${victim.name}" from "${proj.name}"`);
}

function deleteActiveProject() {
  const proj = getActiveProject();
  if (!proj) return;
  if (state.projects.length <= 1) {
    setWhisper("Cannot delete the only workspace project — create a new project first");
    return;
  }
  const removedName = proj.name;
  const removedId = proj.id;
  state.projects = state.projects.filter((p) => p.id !== removedId);
  deleteProjectOnDisk(removedId);
  state.activeProjectId = state.projects[0].id;
  persistWorkspaceProjects(true);
  const nextProj = state.projects[0];
  const nextCir = nextProj.circuits.find((c) => c.id === nextProj.activeCircuitId) || nextProj.circuits[0];
  if (nextCir) loadCircuitEntryIntoEngine(nextCir, false);
  setWhisper(`Deleted project "${removedName}" — switched to "${nextProj.name}"`);
}

function exportActiveProjectJson() {
  syncActiveCircuitIntoProject(true);
  const proj = getActiveProject();
  if (!proj) return;
  const slug = proj.name.toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_|_$/g, "") || "opencircuit_project";
  downloadText(`${slug}.ocproj.json`, JSON.stringify(proj, null, 2), "application/json");
  setWhisper(`Exported project "${proj.name}" (${proj.circuits.length} circuits)`);
}

function renderProjectWorkspaceUi() {
  const proj = getActiveProject();
  if (!proj) return;

  const projNameEl = el("active-project-name");
  if (projNameEl) setTextFast(projNameEl, proj.name);

  const sel = el("project-select");
  if (sel) {
    sel.innerHTML = state.projects
      .map((p) => `<option value="${escAttr(p.id)}" ${p.id === proj.id ? "selected" : ""}>${escAttr(p.name)} (${p.circuits.length})</option>`)
      .join("");
    sel.value = proj.id;
  }

  const meta = el("project-meta-line");
  if (meta) {
    const n = proj.circuits.length;
    const syncLbl = state.storageMode === "cloud" ? "Cloud synced" : state.storageMode === "disk" ? "Disk synced" : "Local storage";
    setTextFast(meta, `${n} ${n === 1 ? "circuit" : "circuits"} · ${state.projects.length} proj · ${syncLbl}`);
  }
  const cnt = el("proj-circuits-count");
  if (cnt) setTextFast(cnt, String(proj.circuits.length));

  // Render persisted Revision Snapshots for active circuit
  const activeEntry = getActiveCircuitEntry();
  const snaps = Array.isArray(activeEntry?.snapshots) ? activeEntry.snapshots : [];
  const snapCnt = el("proj-snapshots-count");
  if (snapCnt) setTextFast(snapCnt, String(snaps.length));
  const snapList = el("project-snapshots-list");
  if (snapList) {
    snapList.innerHTML = "";
    if (snaps.length === 0) {
      snapList.innerHTML = `<div class="tree-empty">No snapshots yet — click + Snapshot to checkpoint Rev 1.0</div>`;
    } else {
      for (const s of snaps) {
        const row = document.createElement("div");
        row.className = "proj-snap-row";
        row.innerHTML = `
          <div class="proj-snap-copy">
            <span class="proj-snap-title">${escAttr(s.label)}</span>
            <span class="proj-snap-meta mono">${s.partsCount} parts · ${s.drcErrors || 0} DRC · ${formatRelativeTime(s.createdAt)}</span>
          </div>
          <div class="proj-snap-acts">
            <button type="button" class="mini-btn mono snap-restore-btn" title="Restore this revision">Restore</button>
            <button type="button" class="proj-act-btn del snap-del-btn" title="Delete snapshot">×</button>
          </div>
        `;
        row.querySelector(".snap-restore-btn").onclick = () => restoreCircuitSnapshot(s.id);
        row.querySelector(".snap-del-btn").onclick = () => deleteCircuitSnapshot(s.id);
        snapList.appendChild(row);
      }
    }
  }
  updateSaveStatusUi();

  const delProjBtn = el("btn-proj-delete");
  if (delProjBtn) delProjBtn.disabled = state.projects.length <= 1;

  const list = el("project-circuits-list");
  if (!list) return;
  const q = (state.sidebarQuery || "").trim().toLowerCase();
  const filtered = proj.circuits.filter((c) => !q || `${c.name} ${c.style} ${c.presetId || ""}`.toLowerCase().includes(q));
  list.innerHTML = "";
  if (filtered.length === 0) {
    list.innerHTML = `<div class="tree-empty">No matching circuits in project</div>`;
    return;
  }

  const styleTag = (s) => (s === "breadboard" ? "BB" : s === "perfboard" ? "PERF" : s === "flex_fpc" ? "FPC" : "PCB");
  for (const cir of filtered) {
    const isAct = cir.id === state.activeCircuitEntryId;
    const row = document.createElement("div");
    row.className = `proj-circuit-item ${isAct ? "active" : ""}`;
    row.dataset.cirId = cir.id;
    const dotCol = MASK_CSS[cir.mask] || "#1b2029";
    row.innerHTML = `
      <div class="proj-circuit-main">
        <span class="proj-circuit-dot" style="background:${dotCol}"></span>
        <div class="proj-circuit-copy">
          <span class="proj-circuit-name">${escAttr(cir.name)}</span>
          <span class="proj-circuit-sub mono">${styleTag(cir.style)} · ${cir.partsCount || 0} parts · ${cir.widthMm || 96}×${cir.heightMm || 64}mm</span>
        </div>
      </div>
      <div class="proj-circuit-acts">
        <button type="button" class="proj-act-btn dup" title="Duplicate circuit">⧉</button>
        <button type="button" class="proj-act-btn del" title="Remove circuit">×</button>
      </div>
    `;
    row.onclick = (e) => {
      if (e.target.closest(".proj-act-btn")) return;
      openProjectCircuit(cir.id);
    };
    row.querySelector(".proj-act-btn.dup").onclick = (e) => {
      e.stopPropagation();
      duplicateCircuitInProject(cir.id);
    };
    row.querySelector(".proj-act-btn.del").onclick = (e) => {
      e.stopPropagation();
      deleteCircuitFromProject(cir.id);
    };
    list.appendChild(row);
  }
}

function openNewProjectModal(defaultInitMode = "blank") {
  state.newProjInitMode = defaultInitMode;
  el("new-project-modal")?.classList.remove("hidden");
  if (el("new-proj-name")) {
    el("new-proj-name").value = "";
    setTimeout(() => el("new-proj-name")?.focus(), 20);
  }
  if (el("new-proj-desc")) el("new-proj-desc").value = "";
  syncNewProjectModalUi();
}

function closeNewProjectModal() {
  el("new-project-modal")?.classList.add("hidden");
}

function syncNewProjectModalUi() {
  for (const btn of document.querySelectorAll("#new-proj-init-group [data-proj-init]")) {
    btn.classList.toggle("active", btn.dataset.projInit === state.newProjInitMode);
  }
  el("new-proj-blank-opts")?.classList.toggle("hidden", state.newProjInitMode !== "blank");
}

function openNewCircuitModal(defaultSource = "blank") {
  const proj = getActiveProject();
  state.newCircuitSource = defaultSource;
  if (el("new-circuit-proj-sub")) {
    el("new-circuit-proj-sub").textContent = `Add a new circuit inside "${proj?.name || "Active Project"}".`;
  }
  if (el("new-circuit-name")) {
    el("new-circuit-name").value = "";
    setTimeout(() => el("new-circuit-name")?.focus(), 20);
  }
  if (el("new-circuit-tpl-search")) el("new-circuit-tpl-search").value = "";
  renderBootstrapTemplateList();
  syncNewCircuitModalUi();
  el("new-circuit-modal")?.classList.remove("hidden");
}

function closeNewCircuitModal() {
  el("new-circuit-modal")?.classList.add("hidden");
}

function syncNewCircuitModalUi() {
  for (const btn of document.querySelectorAll("#new-circuit-source-group [data-csrc]")) {
    btn.classList.toggle("active", btn.dataset.csrc === state.newCircuitSource);
  }
  el("new-circuit-blank-opts")?.classList.toggle("hidden", state.newCircuitSource !== "blank");
  el("new-circuit-template-opts")?.classList.toggle("hidden", state.newCircuitSource !== "template");
  el("new-circuit-import-opts")?.classList.toggle("hidden", state.newCircuitSource !== "import");
  const subBtn = el("btn-new-circuit-submit");
  if (subBtn) subBtn.classList.toggle("hidden", state.newCircuitSource === "import");
}

function renderBootstrapTemplateList() {
  const list = el("new-circuit-tpl-list");
  if (!list) return;
  const q = (el("new-circuit-tpl-search")?.value || "").trim().toLowerCase();
  const matches = state.presets.filter(
    (p) => !q || `${p.name} ${p.category} ${p.description}`.toLowerCase().includes(q),
  );
  list.innerHTML = "";
  for (const p of matches) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `proj-tpl-row ${p.id === state.newCircuitTemplateId ? "active" : ""}`;
    btn.innerHTML = `
      <div>
        <div class="proj-tpl-title">${escAttr(p.name)}</div>
        <div class="proj-tpl-meta mono">${escAttr(p.category)} · ${p.component_count} parts · ${p.width_mm}×${p.height_mm}mm</div>
      </div>
      <span class="proj-circuit-dot" style="background:${MASK_CSS[p.solder_mask] || "#1b2029"}"></span>
    `;
    btn.onclick = () => {
      state.newCircuitTemplateId = p.id;
      const nameIn = el("new-circuit-name");
      if (nameIn && !nameIn.value.trim()) nameIn.value = p.name;
      renderBootstrapTemplateList();
    };
    list.appendChild(btn);
  }
}

function loadPresetById(id) {
  state.activePresetId = id;
  state.engine.load_preset(id);
  closeComponentDso(false);
  refreshCircuitState(true);
  setWhisper(`Loaded ${state.circuit.name}`);
}

function saveCurrentProject() {
  syncActiveCircuitIntoProject(false);
}

function createNewBoard(style = "pcb") {
  bootstrapCircuitInActiveProject({
    name: style === "breadboard" ? "Untitled Breadboard" : "Untitled PCB",
    source: "blank",
    style,
    widthMm: style === "breadboard" ? 116 : 100,
    heightMm: style === "breadboard" ? 72 : 68,
  });
}

function hideHoverHud() {
  state.hoverTarget = null;
  state.hoverRenderedKey = "";
  const hud = el("hover-hud");
  if (hud && !hud.classList.contains("hidden")) {
    hud.classList.add("hidden");
  }
}

function formatHoverCurrent(amps) {
  const abs = Math.abs(amps || 0);
  if (abs >= 1.0) return `${abs.toFixed(2)} A`;
  if (abs >= 0.001) return `${(abs * 1000).toFixed(1)} mA`;
  return `${(abs * 1e6).toFixed(0)} µA`;
}

function formatHoverPower(watts) {
  const abs = Math.abs(watts || 0);
  if (abs >= 1.0) return `${abs.toFixed(2)} W`;
  return `${(abs * 1000).toFixed(0)} mW`;
}

function positionHoverHud(e, canvas, hud) {
  const rect = canvas.getBoundingClientRect();
  const cardW = hud.offsetWidth || 268;
  const cardH = hud.offsetHeight || 204;
  const cx = e.clientX - rect.left;
  const cy = e.clientY - rect.top;

  // Flip left if card would overflow right edge; clamp vertically inside viewport stage
  let px = cx + 18;
  if (px + cardW > rect.width - 12) {
    px = Math.max(12, cx - cardW - 18);
  }
  let py = cy - Math.round(cardH * 0.42);
  py = Math.max(12, Math.min(rect.height - cardH - 14, py));
  hud.style.transform = `translate3d(${px.toFixed(0)}px, ${py.toFixed(0)}px, 0)`;
}

function drawHoverMiniDso(vSeries, iSeries, isDark, isRunning, singleChannel) {
  const canvas = el("hh-spark-canvas");
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);

  // Subtle precision Swiss graticule (4 cols × 2 rows)
  ctx.strokeStyle = isDark ? "rgba(255,255,255,0.07)" : "rgba(24,24,27,0.07)";
  ctx.lineWidth = 1;
  ctx.beginPath();
  for (let gx = 1; gx < 4; gx++) {
    const x = Math.round((w * gx) / 4) + 0.5;
    ctx.moveTo(x, 0);
    ctx.lineTo(x, h);
  }
  const midY = Math.round(h * 0.5) + 0.5;
  ctx.moveTo(0, midY);
  ctx.lineTo(w, midY);
  ctx.stroke();

  const n = vSeries.length;
  if (n < 2) return;

  const padT = 10;
  const padB = 10;
  const usableH = h - padT - padB;
  const padL = 4;
  const padR = 10;
  const usableW = w - padL - padR;

  const plotTrace = (arr, strokeCol, fillTopCol, fillBotCol, lineW, withFill) => {
    let minV = Infinity;
    let maxV = -Infinity;
    for (let k = 0; k < arr.length; k++) {
      const val = arr[k];
      if (val < minV) minV = val;
      if (val > maxV) maxV = val;
    }
    const span = maxV - minV;
    const minSpan = Math.max(0.4, Math.abs(maxV) * 0.12);
    if (span < minSpan) {
      const mid = (minV + maxV) * 0.5;
      minV = mid - minSpan * 0.5;
      maxV = mid + minSpan * 0.5;
    } else {
      const margin = span * 0.12;
      minV -= margin;
      maxV += margin;
    }
    const range = Math.max(1e-6, maxV - minV);
    const yAt = (val) => padT + usableH - ((val - minV) / range) * usableH;

    // Optional soft gradient fill beneath CH1 trace
    if (withFill) {
      const grad = ctx.createLinearGradient(0, padT, 0, h - padB);
      grad.addColorStop(0, fillTopCol);
      grad.addColorStop(1, fillBotCol);
      ctx.beginPath();
      for (let k = 0; k < arr.length; k++) {
        const x = padL + (k / (arr.length - 1)) * usableW;
        const y = yAt(arr[k]);
        if (k === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.lineTo(padL + usableW, h - padB + 4);
      ctx.lineTo(padL, h - padB + 4);
      ctx.closePath();
      ctx.fillStyle = grad;
      ctx.fill();
    }

    // Crisp anti-aliased oscilloscope trace
    ctx.beginPath();
    for (let k = 0; k < arr.length; k++) {
      const x = padL + (k / (arr.length - 1)) * usableW;
      const y = yAt(arr[k]);
      if (k === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = strokeCol;
    ctx.lineWidth = lineW;
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    ctx.stroke();

    // Live glowing leading-edge phosphor cursor dot when running
    const lastX = padL + usableW;
    const lastY = yAt(arr[arr.length - 1]);
    if (isRunning) {
      ctx.beginPath();
      ctx.arc(lastX, lastY, 5.5, 0, Math.PI * 2);
      ctx.fillStyle = fillTopCol;
      ctx.fill();
    }
    ctx.beginPath();
    ctx.arc(lastX, lastY, 2.7, 0, Math.PI * 2);
    ctx.fillStyle = strokeCol;
    ctx.fill();
  };

  // CH2 Current (drawn underneath CH1 so Voltage pops crisply in front)
  if (!singleChannel && iSeries && iSeries.length >= 2) {
    plotTrace(
      iSeries,
      isDark ? "#38bdf8" : "#1d4ed8",
      isDark ? "rgba(56,189,248,0.22)" : "rgba(29,78,216,0.16)",
      "rgba(29,78,216,0.0)",
      2.1,
      false,
    );
  }
  // CH1 Voltage (primary Swiss vermilion / coral)
  plotTrace(
    vSeries,
    isDark ? "#f87171" : "#dc3826",
    isDark ? "rgba(248,113,113,0.22)" : "rgba(220,56,38,0.14)",
    "rgba(220,56,38,0.0)",
    2.6,
    true,
  );
}

function renderHoverHudContents(targetChanged = false) {
  const hud = el("hover-hud");
  const target = state.hoverTarget;
  if (!hud || !target || !state.circuit || hud.classList.contains("hidden")) return;

  const isDark = document.body.dataset.canvasTone === "dark";
  const volts = state.lastFrame?.node_voltages_v || {};

  if (target.type === "comp") {
    const noiseProbe = findNoiseProbe(target.id);
    if (noiseProbe) {
      const m = NOISE_META[noiseProbe.kind] || NOISE_META.emi_radiator;
      const victims = computeCoupledVictimNets(noiseProbe);
      hud.classList.remove("pin-mode");
      el("hh-thumb-wrap").classList.add("hidden");
      if (targetChanged) {
        el("hh-id").textContent = noiseProbe.id;
        el("hh-kind").textContent = m.label.toUpperCase();
        el("hh-sub").textContent = `${m.full} · (${noiseProbe.position_mm.x.toFixed(0)}, ${noiseProbe.position_mm.y.toFixed(0)})mm`;
      }
      el("hh-badge").className = `hh-badge mono ${noiseProbe.enabled ? "warn" : "muted"}`;
      el("hh-badge-txt").textContent = noiseProbe.enabled ? "RADIATING" : "MUTED";

      el("hh-m0-lbl").textContent = "AMPLITUDE";
      el("hh-m0-val").textContent = `${noiseProbe.amplitude_v.toFixed(1)} V`;
      el("hh-m0-val").className = noiseProbe.enabled ? "hh-mval hot" : "hh-mval";
      el("hh-m1-lbl").textContent = "RADIUS";
      el("hh-m1-val").textContent = `${noiseProbe.radius_mm.toFixed(0)} mm`;
      el("hh-m1-val").className = "hh-mval";
      el("hh-m2-lbl").textContent = "VICTIMS";
      el("hh-m2-val").textContent = `${victims.length} net${victims.length === 1 ? "" : "s"}`;
      el("hh-m2-val").className = victims.length > 0 && noiseProbe.enabled ? "hh-mval on" : "hh-mval";

      const primaryNet = victims[0]?.net || null;
      const nh = getNetHistoryView();
      const winN = Math.min(nh.length, 76);
      const vSeries = primaryNet && winN >= 2 ? nh.slice(nh.length - winN).map((s) => s.volts?.[primaryNet] ?? 0) : [];
      el("hh-ch1-tag").textContent = primaryNet ? `VICTIM ${primaryNet}` : `${noiseProbe.frequency_hz.toFixed(0)}Hz`;
      el("hh-ch2-tag").classList.add("hidden");
      el("hh-scope-stat").textContent = primaryNet
        ? `k=${victims[0].kPct}% · d=${victims[0].distMm.toFixed(1)}mm`
        : `${noiseProbe.frequency_hz.toFixed(0)}Hz · r${noiseProbe.radius_mm.toFixed(0)}mm`;
      drawHoverMiniDso(vSeries, null, isDark, state.running, true);
      el("hh-aux").classList.add("hidden");
      el("hh-pins").innerHTML = victims
        .slice(0, 3)
        .map((vc) => `<span class="hh-pin-chip"><b>${vc.net}</b> ${vc.kPct}%</span>`)
        .join("") || `<span class="hh-pin-chip"><b>CLEAR</b> Move nearer traces</span>`;
      el("hh-hint").textContent = "Drag to move · Click to edit";
      return;
    }
    const comp = state.circuit.components.find((c) => c.id === target.id);
    if (!comp) {
      hideHoverHud();
      return;
    }
    const st = state.lastFrame?.component_states?.[comp.id];
    const hist = getCompSamplesView(comp.id);
    const windowN = Math.min(hist.length, 76);
    const slice = windowN > 0 ? hist.slice(hist.length - windowN) : [];

    hud.classList.remove("pin-mode");
    el("hh-thumb-wrap").classList.remove("hidden");

    if (targetChanged) {
      el("hh-id").textContent = comp.id;
      el("hh-kind").textContent = comp.kind.replace("_", " ");
      el("hh-sub").textContent = comp.part_number && comp.part_number !== comp.label
        ? `${comp.label} · ${comp.part_number}`
        : comp.label;
      const src = componentThumbSrc(comp.kind);
      const img = el("hh-thumb");
      if (img && !img.getAttribute("src")?.endsWith(src.slice(1))) img.src = src;
    }

    // Operating state pill
    const badge = el("hh-badge");
    const badgeTxt = el("hh-badge-txt");
    let bCls = "hh-badge mono";
    let bLabel = state.running ? "LIVE" : "HOLD";
    if (st?.thermal_warning) {
      bCls += " warn";
      bLabel = `HOT ${st.temperature_c.toFixed(0)}°C`;
    } else if (comp.kind === "switch") {
      const on = Boolean(comp.params?.state_active);
      bCls += on ? " live" : " muted";
      bLabel = on ? "CLOSED" : "OPEN";
    } else if (comp.kind === "led") {
      const lit = (st?.luminance ?? 0) > 0.08;
      bCls += lit ? " live" : " muted";
      bLabel = lit ? "EMITTING" : "DARK";
    } else if (comp.kind === "mosfet_n" || comp.kind === "mosfet_p") {
      const on = Math.abs(st?.current_a ?? 0) > 0.004;
      bCls += on ? " live" : " muted";
      bLabel = on ? "ON" : "CUTOFF";
    } else if (st?.logic_output && st.logic_output !== "undefined") {
      const hi = st.logic_output === "high";
      bCls += hi ? " live" : " muted";
      bLabel = hi ? "HIGH" : "LOW";
    } else if (state.running && Math.abs(st?.current_a ?? 0) > 1e-4) {
      bCls += " live";
      bLabel = "ACTIVE";
    } else {
      bCls += " muted";
    }
    badge.className = bCls;
    badgeTxt.textContent = bLabel;

    // 3-Column Live Metrics
    const vDrop = st?.voltage_drop_v ?? 0;
    const curA = st?.current_a ?? 0;
    const pwrW = st?.power_w ?? 0;
    const tempC = st?.temperature_c ?? 25.0;

    el("hh-m0-lbl").textContent = comp.kind === "mosfet_n" || comp.kind === "mosfet_p" ? "Vds" : "VOLTAGE";
    el("hh-m0-val").textContent = `${vDrop >= 0 ? "" : "-"}${Math.abs(vDrop).toFixed(2)} V`;
    el("hh-m0-val").className = "hh-mval";

    el("hh-m1-lbl").textContent = "CURRENT";
    el("hh-m1-val").textContent = formatHoverCurrent(curA);
    el("hh-m1-val").className = Math.abs(curA) > 0.005 ? "hh-mval on" : "hh-mval";

    if (tempC >= 45 || st?.thermal_warning) {
      el("hh-m2-lbl").textContent = "JUNCTION";
      el("hh-m2-val").textContent = `${tempC.toFixed(1)}°C`;
      el("hh-m2-val").className = st?.thermal_warning || tempC >= 70 ? "hh-mval hot" : "hh-mval";
    } else {
      el("hh-m2-lbl").textContent = "POWER";
      el("hh-m2-val").textContent = formatHoverPower(pwrW);
      el("hh-m2-val").className = "hh-mval";
    }

    // Mini-DSO Live Oscilloscope Waveform!
    const vSeries = slice.map((s) => s.v);
    const iSeries = slice.map((s) => s.iMa);
    el("hh-ch1-tag").textContent = "CH1 V";
    el("hh-ch2-tag").classList.remove("hidden");
    el("hh-ch2-tag").textContent = "CH2 mA";

    let vMin = Infinity;
    let vMax = -Infinity;
    for (const v of vSeries) {
      if (v < vMin) vMin = v;
      if (v > vMax) vMax = v;
    }
    const vpp = vSeries.length >= 2 ? vMax - vMin : 0;
    const modePrefix = state.running ? "LIVE" : "HOLD";
    el("hh-scope-stat").textContent =
      vpp > 0.15 ? `${modePrefix} · ${vpp.toFixed(1)}Vpp` : `${modePrefix} · DC ${vDrop.toFixed(2)}V`;

    drawHoverMiniDso(vSeries, iSeries, isDark, state.running, false);

    // Optional LED Optical Flux or Switch Contact Bar
    const aux = el("hh-aux");
    if (comp.kind === "led") {
      const lumPct = Math.round(Math.min(100, Math.max(0, (st?.luminance ?? 0) * 100)));
      const ec = comp.params?.emission_color || { r: 0.2, g: 0.9, b: 0.5 };
      const colRgb = `rgb(${Math.round(ec.r * 255)}, ${Math.round(ec.g * 255)}, ${Math.round(ec.b * 255)})`;
      aux.classList.remove("hidden");
      aux.innerHTML = `
        <div class="hh-flux-row mono"><span>OPTICAL FLUX</span><span>${lumPct}%</span></div>
        <div class="hh-flux-track"><div class="hh-flux-fill" style="width:${lumPct}%;background:${colRgb}"></div></div>
      `;
    } else if (comp.kind === "switch") {
      const on = Boolean(comp.params?.state_active);
      aux.classList.remove("hidden");
      aux.innerHTML = `
        <div class="hh-flux-row mono"><span>CONTACT STATE</span><span>${on ? "0.05 Ω CLOSED" : "1 GΩ OPEN"}</span></div>
        <div class="hh-flux-track"><div class="hh-flux-fill" style="width:${on ? 100 : 0}%;background:var(--emerald)"></div></div>
      `;
    } else {
      aux.classList.add("hidden");
    }

    // Live Pin Voltage Chips Footer
    const pinsHtml = comp.pins
      .slice(0, 3)
      .map((p) => {
        const pv = volts[p.net_name] ?? 0;
        return `<span class="hh-pin-chip"><b>${p.name}</b> ${pv >= 0 ? "+" : ""}${pv.toFixed(1)}V</span>`;
      })
      .join("");
    el("hh-pins").innerHTML = pinsHtml;
    el("hh-hint").textContent = comp.kind === "switch" ? "Click to toggle" : "Click for DSO";
  } else if (target.type === "pin") {
    const netName = target.net_name;
    const vNow = volts[netName] ?? 0;
    const tf = state.lastFrame?.trace_flows?.find((f) => f.net_name === netName);
    const iNet = tf?.current_a ?? 0;

    hud.classList.add("pin-mode");
    el("hh-thumb-wrap").classList.add("hidden");
    el("hh-aux").classList.add("hidden");

    if (targetChanged) {
      el("hh-id").textContent = `${target.comp_id}.${target.pin_name}`;
      el("hh-kind").textContent = "PIN PAD";
      el("hh-sub").textContent = `Net · ${netName}`;
    }

    const badge = el("hh-badge");
    badge.className = state.running ? "hh-badge mono live" : "hh-badge mono muted";
    el("hh-badge-txt").textContent = state.running ? "PROBE" : "HOLD";

    el("hh-m0-lbl").textContent = "NODE V";
    el("hh-m0-val").textContent = `${vNow >= 0 ? "+" : ""}${vNow.toFixed(2)} V`;
    el("hh-m0-val").className = "hh-mval";

    el("hh-m1-lbl").textContent = "NET I";
    el("hh-m1-val").textContent = formatHoverCurrent(iNet);
    el("hh-m1-val").className = Math.abs(iNet) > 0.005 ? "hh-mval on" : "hh-mval";

    el("hh-m2-lbl").textContent = "STATE";
    el("hh-m2-val").textContent = Math.abs(vNow) > 2.2 ? "HIGH" : Math.abs(vNow) < 0.4 ? "LOW" : "MID";
    el("hh-m2-val").className = Math.abs(vNow) > 2.2 ? "hh-mval on" : "hh-mval";

    const nh = getNetHistoryView();
    const winN = Math.min(nh.length, 76);
    const vSeries = winN > 0 ? nh.slice(nh.length - winN).map((s) => s.volts?.[netName] ?? 0) : [];
    el("hh-ch1-tag").textContent = netName;
    el("hh-ch2-tag").classList.add("hidden");
    el("hh-scope-stat").textContent = `${state.running ? "LIVE" : "HOLD"} · ${vNow >= 0 ? "+" : ""}${vNow.toFixed(2)}V`;
    drawHoverMiniDso(vSeries, null, isDark, state.running, true);

    el("hh-pins").innerHTML = `<span class="hh-pin-chip"><b>NET</b> ${netName}</span>`;
    el("hh-hint").textContent = state.routeMode ? "Click to wire" : "Pin probe";
  }
}

function update3DHoverHud(e, canvas) {
  const hud = el("hover-hud");
  if (!hud || !state.engine || !state.circuit || state.dragging || state.cmdkOpen || !state.prefs.hover3dCard) {
    hideHoverHud();
    return;
  }

  // Always keep card smoothly anchored to pointer even between throttled raycasts
  if (state.hoverTarget && !hud.classList.contains("hidden")) {
    positionHoverHud(e, canvas, hud);
  }

  const now = performance.now();
  if (now - state.lastHoverCheckMs < 36) return;
  state.lastHoverCheckMs = now;

  const rect = canvas.getBoundingClientRect();
  const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
  const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
  if (uvX < 0 || uvX > 1 || uvY < 0 || uvY > 1) {
    hideHoverHud();
    return;
  }

  let nextTarget = null;
  const hitId = !state.routeMode && !state.measureMode && !state.noiseMode && !state.orbitMode
    ? state.engine.hit_test_component(uvX, uvY)
    : null;
  if (hitId) {
    canvas.style.cursor = "pointer";
    nextTarget = { type: "comp", id: hitId };
  } else {
    if (!state.routeMode && !state.measureMode && !state.moveMode && !state.orbitMode && !state.noiseMode) {
      canvas.style.cursor = "";
    }
    const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
    if (pt) {
      const pin = JSON.parse(state.engine.nearest_pin_at_board_mm_json(pt.x, pt.y, 1.9));
      if (pin) {
        nextTarget = { type: "pin", comp_id: pin.comp_id, pin_name: pin.pin_name, net_name: pin.net_name };
      }
    }
  }

  if (!nextTarget) {
    hideHoverHud();
    return;
  }

  const key = nextTarget.type === "comp" ? `c:${nextTarget.id}` : `p:${nextTarget.comp_id}.${nextTarget.pin_name}`;
  const changed = key !== state.hoverRenderedKey;
  state.hoverTarget = nextTarget;
  state.hoverRenderedKey = key;
  hud.classList.remove("hidden");
  renderHoverHudContents(changed);
  positionHoverHud(e, canvas, hud);
}

function populatePalette() {
  populateNoisePalette();
  const grid = el("palette-grid");
  if (!grid) return;
  const q = (state.sidebarQuery || "").trim().toLowerCase();
  renderSidebarVaultMatches(q);
  const items = PALETTE.filter((item) => !q || `${item.name} ${item.kind} ${item.sub} ${item.cat}`.toLowerCase().includes(q));
  grid.innerHTML = "";
  if (items.length === 0) {
    grid.innerHTML = `<div class="tree-empty" style="grid-column:1/-1">No matching primitives</div>`;
    return;
  }
  for (const item of items) {
    const btn = document.createElement("button");
    btn.className = "asset-card";
    btn.title = `Place ${item.name} on PCB`;
    btn.innerHTML = `
      <div class="asset-thumb-wrap">
        <img class="asset-thumb" src="${componentThumbSrc(item.kind)}" alt="${item.name}" />
      </div>
      <div class="asset-footer">
        <span class="asset-schem-mini">${deviceIconSvg(item.kind)}</span>
        <span class="asset-meta">
          <span class="asset-name">${item.name}</span>
          <span class="asset-sub">${item.sub}</span>
        </span>
      </div>
    `;
    btn.onclick = () => {
      const id = state.engine.add_component(item.kind);
      refreshCircuitState(false);
      openComponentDso(id);
      setWhisper(`Placed ${id} (${item.name}) & autorouted`);
    };
    grid.appendChild(btn);
  }
}

function populateMaskSwatches() {
  const row = el("mask-swatches");
  row.innerHTML = "";
  for (const m of MASKS) {
    const btn = document.createElement("button");
    btn.className = "swatch";
    btn.dataset.mask = m.id;
    btn.title = m.name;
    btn.style.background = m.css;
    btn.onclick = () => {
      state.engine.set_solder_mask(m.id);
      state.circuit = JSON.parse(state.engine.get_circuit_json());
      updateActiveMaskSwatch();
    };
    row.appendChild(btn);
  }
}

function syncBoardPlatformUi() {
  const b = state.circuit?.board || {};
  const style = b.style || "pcb";
  const labels = {
    pcb: `${b.layer_count || 4}L PCB`,
    breadboard: "Breadboard",
    perfboard: "Perfboard",
    flex_fpc: "Flex FPC",
  };
  if (el("board-dim-badge")) {
    el("board-dim-badge").textContent = `${b.width_mm || 96}×${b.height_mm || 64}mm · ${labels[style] || "PCB"}`;
  }
  if (el("board-w-in")) el("board-w-in").value = String(Math.round(b.width_mm || 96));
  if (el("board-h-in")) el("board-h-in").value = String(Math.round(b.height_mm || 64));
  if (el("board-layers-sel")) el("board-layers-sel").value = String(b.layer_count || 4);
  document.querySelectorAll("#board-style-group button").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.style === style);
  });
  const isPcb = style === "pcb";
  el("pcb-mask-wrap")?.classList.toggle("hidden", !isPcb);
  el("proto-grid-wrap")?.classList.toggle("hidden", isPcb);
  if (!isPcb) {
    const spec =
      style === "breadboard"
        ? `830-tie · 2.54mm (0.1")`
        : style === "perfboard"
          ? `FR-2 Phenolic · 2.54mm Pads`
          : `0.35mm Kapton · ENIG ZIF`;
    if (el("proto-spec-text")) el("proto-spec-text").textContent = spec;
    el("btn-snap-pitch")?.classList.toggle("hidden", style === "flex_fpc");
  }
  const topLbl = el("lbl-layer-top");
  if (topLbl) {
    topLbl.textContent =
      style === "breadboard"
        ? "3D Jumper Wires"
        : style === "perfboard"
          ? "Hookup Wire Bridges"
          : style === "flex_fpc"
            ? "ENIG Gold Microstrips"
            : "L1 · Top Copper";
  }
}

function applyBoardStyle(style) {
  if (!state.engine) return;
  state.circuit = JSON.parse(state.engine.set_board_style_json(style));
  el("yaml-editor").value = state.engine.export_yaml();
  syncBoardPlatformUi();
  syncHistoryButtons();
  renderSchematicSvg();
  const names = {
    pcb: "4-Layer FR4 PCB",
    breadboard: "Solderless Breadboard (2.54mm pitch · 3D Jumper Wires)",
    perfboard: "Phenolic Perfboard (2.54mm copper pads)",
    flex_fpc: "Kapton Polyimide Flex FPC (ENIG ZIF)",
  };
  setWhisper(`Platform → ${names[style] || style}`);
}

function updateActiveMaskSwatch() {
  const active = state.circuit?.board?.solder_mask || "matte_obsidian";
  for (const btn of document.querySelectorAll("#mask-swatches .swatch")) {
    btn.classList.toggle("active", btn.dataset.mask === active);
  }
}

function refreshCircuitState(warmup = false) {
  state.circuit = JSON.parse(state.engine.get_circuit_json());
  state.compHistory.clear();
  state.netHistory.clear();
  state.labelCacheKey = "";
  state.probeLeaderKey = "";
  state.dsoRefNet = "";
  state.highlightedNet = null;
  state.dsoHeld = false;
  state.dsoHeldSamples = null;
  state.dsoCapturedWindow = null;
  state.dsoSingleArmed = false;
  state.dsoPersistTrails = [];
  state.dsoTrigLevel = null;
  state.measureSpan = null;
  state.schCam = { cx: 0, cy: 0, zoom: 1.0 };
  renderRouteOverlay();
  el("btn-dso-hold").classList.remove("held");
  el("btn-dso-hold").textContent = "Hold";

  if (warmup) {
    const frames = JSON.parse(state.engine.warmup_history_json(140, 0.004));
    for (const f of frames) ingestFrame(f);
  }

  el("circuit-title").textContent = state.circuit.name;
  syncBoardPlatformUi();
  state.acSweep = JSON.parse(state.engine.run_ac_sweep_json());
  el("yaml-editor").value = state.engine.export_yaml();
  el("yaml-status").textContent = "Synced";
  updateActiveMaskSwatch();
  state.layers.pour = Boolean(state.circuit?.board?.gnd_copper_pour);
  syncAllLayerEyes();
  syncHistoryButtons();
  populateSweepDropdown();
  populateHighSpeedDropdowns();
  populateSpiceTargetDropdown();
  populateDsoRefNetDropdown();
  renderFlowSourcesPopover();
  updateFlowBadgeLabel();
  refreshEngineeringReports();
  renderOutliner();
  renderNetTree();
  renderSwitchBench();
  renderSpatialProbesList();
  renderBoardMechanicsList();
  renderSchematicSvg();
  state.multiSelected.clear();
  syncAlignBarUi();
  setCrossProbedNet(null);
  el("drc-autofix-banner")?.classList.add("hidden");
  state.expBaseline = null;
  renderExperimentCompareCard();
  initBenchChannelsForCircuit();
  if (state.activeToolTab === "perf") refreshPerformanceLab();
  if (state.activeToolTab === "nets") refreshImpedanceCalc();
  evaluateBuilderStoryProgress(false);
  if (!state.loadingCircuitEntry) {
    scheduleProjectAutosave();
  }
}

function renderSwitchBench() {
  const bench = el("switch-bench");
  if (!bench || !state.circuit) return;
  const switches = state.circuit.components.filter((c) => c.kind === "switch");
  if (switches.length === 0) {
    bench.classList.add("hidden");
    bench.innerHTML = "";
    return;
  }
  bench.classList.remove("hidden");
  bench.innerHTML = switches
    .map((sw) => {
      const on = Boolean(sw.params.state_active);
      return `<button type="button" class="sw-pill ${on ? "is-on" : ""}" data-live-sw="${sw.id}" title="Click to toggle ${sw.id} (${sw.label}) live">
        <span class="sw-pill-id">${sw.id}</span>
        <span class="sw-pill-lbl">${sw.label}</span>
        <span class="sw-track" aria-hidden="true"></span>
        <span class="sw-state-tag">${on ? "ON" : "OFF"}</span>
      </button>`;
    })
    .join("");
  for (const btn of bench.querySelectorAll("[data-live-sw]")) {
    btn.onclick = (e) => {
      e.stopPropagation();
      toggleLiveSwitch(btn.dataset.liveSw);
    };
  }
}

function toggleLiveSwitch(compId) {
  if (!state.engine) return;
  const res = JSON.parse(state.engine.toggle_switch_json(compId));
  state.circuit = res.circuit;
  if (res.frame) ingestFrame(res.frame);
  const comp = state.circuit.components.find((c) => c.id === compId);
  el("yaml-editor").value = state.engine.export_yaml();
  renderSwitchBench();
  renderOutliner();
  renderNetTree();
  updateSidebarTelemetryInPlace();
  renderSchematicSvg();
  if (el("stage").dataset.inspecting === "true" && state.engine.selected_component() === compId) {
    renderDsoPanel(true);
  }
  markBuilderEvent("sw_toggle", false);
  scheduleProjectAutosave();
  setWhisper(`${compId}${comp ? ` · ${comp.label}` : ""} → ${res.state_active ? "CLOSED (ON)" : "OPEN (OFF)"}`);
}

function setLeftOpen(open) {
  const stage = el("stage");
  stage.dataset.leftOpen = open ? "true" : "false";
  el("btn-toggle-left").classList.toggle("active", open);
  requestAnimationFrame(() => syncCanvasSize(el("viewport-canvas")));
  setTimeout(() => syncCanvasSize(el("viewport-canvas")), 280);
}

function setRightOpen(open) {
  const stage = el("stage");
  stage.dataset.rightOpen = open ? "true" : "false";
  el("btn-toggle-right").classList.toggle("active", open);
  requestAnimationFrame(() => syncCanvasSize(el("viewport-canvas")));
  setTimeout(() => syncCanvasSize(el("viewport-canvas")), 280);
}

function switchLeftTab(tab) {
  state.leftTab = tab;
  document.querySelectorAll("#left-tabs .panel-tab").forEach((t) => t.classList.toggle("active", t.dataset.leftTab === tab));
  el("left-pane-project")?.classList.toggle("active", tab === "project");
  el("left-pane-layers")?.classList.toggle("active", tab === "layers");
  el("left-pane-insert")?.classList.toggle("active", tab === "insert");
  if (tab === "project") renderProjectWorkspaceUi();
}

function syncLayerEye(key) {
  const map = {
    top: "eye-layer-top",
    inner1: "eye-layer-inner1",
    inner2: "eye-layer-inner2",
    pour: "eye-gnd-pour",
    bot: "eye-layer-bot",
    comp: "eye-layer-comp",
    flow: "eye-flow",
    enc: "eye-enclosure",
    labels: "eye-labels",
    ratsnest: "eye-ratsnest",
    courtyards: "eye-courtyards",
    hm_thermal: "eye-hm-thermal",
    hm_pdn: "eye-hm-pdn",
  };
  const btn = el(map[key]);
  if (!btn) return;
  const on = Boolean(state.layers[key]);
  btn.classList.toggle("active", on);
  btn.innerHTML = on ? EYE_OPEN_SVG : EYE_OFF_SVG;
  const row = btn.closest(".layer-row");
  if (row) row.classList.toggle("is-off", !on);
}

function syncAllLayerEyes() {
  for (const k of Object.keys(state.layers)) syncLayerEye(k);
}

function setActiveTool(tool) {
  state.activeTool = tool;
  state.orbitMode = tool === "orbit";
  state.noiseMode = tool === "noise";
  state.moveMode = tool === "move";
  state.routeMode = tool === "route";
  state.measureMode = tool === "measure";
  if (!state.routeMode && state.activeRoute) {
    state.activeRoute = null;
  }
  if (!state.measureMode && state.measureSpan) {
    state.measureSpan = null;
  }
  renderRouteOverlay();
  const canvas = el("viewport-canvas");
  canvas.classList.toggle("orbit-mode", state.orbitMode);
  canvas.classList.toggle("noise-mode", state.noiseMode);
  canvas.classList.toggle("move-mode", state.moveMode);
  canvas.classList.toggle("route-mode", state.routeMode);
  canvas.classList.toggle("measure-mode", state.measureMode);

  el("btn-tool-select")?.classList.toggle("active", tool === "select");
  el("btn-orbit-mode")?.classList.toggle("active", tool === "orbit");
  el("btn-move-mode")?.classList.toggle("active", tool === "move");
  el("btn-route-mode")?.classList.toggle("active", tool === "route");
  el("btn-noise-mode")?.classList.toggle("active", tool === "noise");
  el("btn-measure-mode")?.classList.toggle("active", tool === "measure");
  el("btn-wire-2d")?.classList.toggle("active", tool === "wire");

  if (tool === "wire" && state.activeView === "3d") {
    state.activeView = "split";
    el("viewport-area").dataset.layout = "split";
    document.querySelectorAll("#view-tab-group .view-btn").forEach((b) => b.classList.toggle("active", b.dataset.view === "split"));
    requestAnimationFrame(() => {
      syncCanvasSize(canvas);
      renderSchematicSvg();
    });
  }
}

function openComponentDso(compId) {
  if (!compId) return;
  hideHoverHud();
  state.engine.select_component(compId);
  state.dsoHeld = false;
  state.dsoHeldSamples = null;
  state.dsoCapturedWindow = null;
  state.dsoPersistTrails = [];
  state.dsoTrigLevel = null;
  state.dsoSingleArmed = state.dsoAcqMode === "single";
  state.dsoArmedAtS = state.lastFrame?.time_s ?? 0;
  el("btn-dso-hold").classList.remove("held");
  el("btn-dso-hold").textContent = "Hold";
  if (el("dso-trig-lvl-val")) el("dso-trig-lvl-val").textContent = "AUTO";

  const stage = el("stage");
  stage.dataset.inspecting = "true";
  stage.dataset.rightOpen = "true";
  el("btn-toggle-right").classList.add("active");

  renderDsoPanel(true);
  renderOutliner();
  renderSchematicSvg();
  markBuilderEvent("dso", true);
  requestAnimationFrame(() => syncCanvasSize(el("viewport-canvas")));
  setTimeout(() => syncCanvasSize(el("viewport-canvas")), 320);
}

function closeComponentDso(resetCam = true) {
  if (resetCam && state.engine) state.engine.select_component(null);
  el("stage").dataset.inspecting = "false";
  hideProbeLeader();
  state.dsoFormCompId = null;
  renderOutliner();
  renderSchematicSvg();
  requestAnimationFrame(() => syncCanvasSize(el("viewport-canvas")));
  setTimeout(() => syncCanvasSize(el("viewport-canvas")), 320);
}

function openBoardInspectorTab(tabName) {
  const stage = el("stage");
  if (stage.dataset.inspecting === "true") {
    if (state.engine) state.engine.select_component(null);
    stage.dataset.inspecting = "false";
    hideProbeLeader();
    state.dsoFormCompId = null;
    renderOutliner();
    renderSchematicSvg();
  }
  stage.dataset.rightOpen = "true";
  el("btn-toggle-right").classList.add("active");
  if (tabName) switchToolTab(tabName);
  requestAnimationFrame(() => syncCanvasSize(el("viewport-canvas")));
  setTimeout(() => syncCanvasSize(el("viewport-canvas")), 320);
}

function switchToolTab(name) {
  state.activeToolTab = name;
  document.querySelectorAll("#tools-tabs .panel-tab").forEach((t) => t.classList.toggle("active", t.dataset.tool === name));
  document.querySelectorAll(".tool-pane").forEach((p) => p.classList.toggle("active", p.id === `tool-${name}`));
  if (name === "perf") {
    requestAnimationFrame(() => refreshPerformanceLab());
    return;
  }
  if (name === "drc" || name === "bom" || name === "nets") refreshEngineeringReports();
  if (name === "nets") {
    requestAnimationFrame(() => {
      refreshFemAndSparam();
      refreshImpedanceCalc();
      if (!state.sweepResult) el("btn-run-sweep")?.click();
      if (!state.mcResult) el("btn-run-mc")?.click();
    });
  }
}

function populateSweepDropdown() {
  const sel = el("sweep-comp");
  sel.innerHTML = "";
  const list = state.circuit.components.filter((c) =>
    ["resistor", "voltage_source", "capacitor", "inductor"].includes(c.kind),
  );
  for (const c of list) {
    const opt = document.createElement("option");
    opt.value = c.id;
    opt.textContent = `${c.id} · ${c.label}`;
    sel.appendChild(opt);
  }
  const first = list.find((c) => c.kind === "resistor") || list[0];
  if (first) {
    sel.value = first.id;
    const v = Math.max(1, first.params.primary_value);
    el("sweep-start").value = (v * 0.25).toPrecision(3);
    el("sweep-stop").value = (v * 3.0).toPrecision(3);
  }
}

function populateHighSpeedDropdowns() {
  if (!state.circuit) return;
  const nets = state.circuit.nets.filter((n) => n.name.toUpperCase() !== "GND");
  const fill = (id, defIdx = 0) => {
    const s = el(id);
    if (!s) return;
    s.innerHTML = nets.map((n) => `<option value="${n.name}">${n.name}</option>`).join("");
    if (nets[defIdx]) s.value = nets[defIdx].name;
  };
  fill("hs-tune-net", Math.min(1, nets.length - 1));
  fill("hs-dp-p", 0);
  fill("hs-dp-n", Math.min(1, nets.length - 1));
  fill("sparam-net-select", Math.min(1, nets.length - 1));
  // Pre-fill target length slightly longer than current routed net length
  const netName = el("hs-tune-net")?.value;
  if (netName && state.stackupAnalysis) {
    const info = state.stackupAnalysis.nets.find((n) => n.net_name === netName);
    if (info) el("hs-tune-target").value = String(Math.round(info.total_length_mm + 16));
  }
}

function populateHierarchicalBlocks() {
  const box = el("hier-blocks-cards");
  if (!box || !state.engine) return;
  if (!state.hierBlocks) {
    state.hierBlocks = JSON.parse(state.engine.list_subcircuit_blocks_json());
  }
  const q = (state.sidebarQuery || "").trim().toLowerCase();
  const list = state.hierBlocks.filter((b) => !q || `${b.name} ${b.description} ${b.ports.join(" ")}`.toLowerCase().includes(q));
  box.innerHTML = "";
  if (list.length === 0) {
    box.innerHTML = `<div class="tree-empty">No matching sub-circuits</div>`;
    return;
  }
  for (const b of list) {
    const card = document.createElement("div");
    card.className = "block-card";
    card.innerHTML = `
      <div class="block-thumb-wrap">
        <img class="block-thumb" src="${componentThumbSrc("subcircuit")}" alt="${b.name}" />
      </div>
      <div class="block-card-body">
        <div class="block-card-top">
          <span class="block-card-title">${b.name}</span>
          <button class="block-stamp-btn" data-stamp-id="${b.id}">Stamp</button>
        </div>
        <div class="block-card-desc">${b.description}</div>
        <div class="muted-xs mono">Ports: ${b.ports.join(" · ")}</div>
      </div>
    `;
    card.querySelector("[data-stamp-id]").onclick = () => stampHierarchicalBlock(b.id);
    box.appendChild(card);
  }
}

function stampHierarchicalBlock(blockId) {
  try {
    const rep = JSON.parse(state.engine.instantiate_block_json(blockId, "{}"));
    state.circuit = JSON.parse(state.engine.get_circuit_json());
    el("yaml-editor").value = state.engine.export_yaml();
    populateHighSpeedDropdowns();
    populateSpiceTargetDropdown();
    populateDsoRefNetDropdown();
    refreshEngineeringReports();
    renderSpatialProbesList();
    renderOutliner();
    renderNetTree();
    renderSchematicSvg();
    setWhisper(`Stamped hierarchical block ${rep.instance_prefix} (+${rep.added_components.length} parts)`);
  } catch (err) {
    setWhisper(`Block error: ${err}`);
  }
}

function populateSpicePresets() {
  const box = el("spice-preset-pills");
  if (!box || !state.engine) return;
  const presets = JSON.parse(state.engine.list_spice_presets_json());
  box.innerHTML = presets
    .map(
      (p, idx) =>
        `<button class="cat-pill mono" style="font-size:10.5px;padding:2px 8px" data-sp-idx="${idx}" title="${p.description}">${p.name}</button>`,
    )
    .join("");
  for (const btn of box.querySelectorAll("[data-sp-idx]")) {
    btn.onclick = () => {
      const p = presets[Number(btn.dataset.spIdx)];
      el("spice-model-input").value = p.card;
      el("spice-status").textContent = p.description;
    };
  }
  if (presets[0]) el("spice-model-input").value = presets[0].card;
}

function populateSpiceTargetDropdown() {
  const sel = el("spice-target-comp");
  if (!sel || !state.circuit) return;
  const active = state.circuit.components.filter((c) =>
    ["mosfet_n", "mosfet_p", "bjt_npn", "diode", "led", "op_amp"].includes(c.kind),
  );
  sel.innerHTML =
    `<option value="">Auto-Match Device</option>` +
    active.map((c) => `<option value="${c.id}">${c.id} · ${c.part_number}</option>`).join("");
}

function refreshEngineeringReports() {
  state.drcReport = JSON.parse(state.engine.run_drc_erc_json());
  state.bom = JSON.parse(state.engine.get_bom_json());
  state.camPackage = JSON.parse(state.engine.get_cam_package_json());
  state.stackupAnalysis = JSON.parse(state.engine.get_stackup_analysis_json());
  renderDrcPanel();
  renderCamPanel();
  renderBomPanel();
  renderStackupAndNetsPanel();
  renderEcoDiffPanel();
  renderEnclosureFitPanel();
  syncHistoryButtons();
  if (state.activeToolTab === "perf" || state.expBaseline) {
    refreshPerformanceLab();
  }
}

function syncHistoryButtons() {
  if (!state.engine) return;
  const h = JSON.parse(state.engine.history_state_json());
  if (el("btn-undo")) el("btn-undo").disabled = !h.can_undo;
  if (el("btn-redo")) el("btn-redo").disabled = !h.can_redo;
}

function snap45Dogleg(p0, p1) {
  const dx = p1.x - p0.x;
  const dy = p1.y - p0.y;
  const ax = Math.abs(dx), ay = Math.abs(dy);
  const diag = Math.min(ax, ay);
  if (diag < 0.4) return [[p0.x, p0.y], [p1.x, p1.y]];
  const mid = ax >= ay
    ? [p0.x + Math.sign(dx) * (ax - diag), p0.y]
    : [p0.x, p0.y + Math.sign(dy) * (ay - diag)];
  return [[p0.x, p0.y], mid, [p1.x, p1.y]];
}

function resolveBoardSnap(uvX, uvY) {
  if (!state.engine || !state.circuit) return null;
  const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
  if (!pt) return null;
  const snapPin = JSON.parse(state.engine.nearest_pin_at_board_mm_json(pt.x, pt.y, 3.0));
  if (snapPin) {
    return { x: snapPin.x, y: snapPin.y, pin: snapPin };
  }
  const bStyle = state.circuit.board?.style || "pcb";
  const pitch = bStyle === "breadboard" || bStyle === "perfboard" ? 2.54 : 0.5;
  return {
    x: Math.round(pt.x / pitch) * pitch,
    y: Math.round(pt.y / pitch) * pitch,
    pin: null,
  };
}

function updateZoomHud(force = false) {
  if (!state.engine) return;
  const pct =
    state.activeView === "2d"
      ? Math.round(state.schCam.zoom * 100)
      : state.engine.camera_zoom_pct();
  if (force || pct !== state.lastZoomPct) {
    state.lastZoomPct = pct;
    const node = el("btn-zoom-pct");
    if (node) node.textContent = `${pct}%`;
  }
}

function applySchematicViewBox() {
  const svg = el("schematic-svg");
  if (!svg || !state.circuit) return;
  const bw = state.circuit.board.width_mm || 92;
  const bh = state.circuit.board.height_mm || 64;
  const baseW = bw + 24;
  const baseH = bh + 24;
  const vw = baseW / state.schCam.zoom;
  const vh = baseH / state.schCam.zoom;
  const vx = state.schCam.cx - vw * 0.5;
  const vy = state.schCam.cy - vh * 0.5;
  svg.setAttribute("viewBox", `${vx.toFixed(2)} ${vy.toFixed(2)} ${vw.toFixed(2)} ${vh.toFixed(2)}`);
}

function resetSchematicCamera() {
  state.schCam = { cx: 0, cy: 0, zoom: 1.0 };
  applySchematicViewBox();
}

function triggerSmoothZoom(delta, uvX = 0.5, uvY = 0.5) {
  if (!state.engine) return;
  if (state.activeView === "2d") {
    const nextZoom = Math.max(0.45, Math.min(14.0, state.schCam.zoom * Math.exp(delta * 0.28)));
    state.schCam.zoom = nextZoom;
    applySchematicViewBox();
    updateZoomHud(true);
    return;
  }
  state.zoomFocus = { u: uvX, v: uvY };
  state.engine.zoom_at(delta * 0.45, uvX, uvY);
  state.zoomVel += delta * 0.55;
  updateZoomHud(true);
}

function fitViewportToBoard() {
  if (!state.engine) return;
  state.zoomVel = 0;
  state.engine.fit_to_board();
  resetSchematicCamera();
  updateZoomHud(true);
  setWhisper("Fitted board to viewport");
}

function renderRouteOverlay() {
  const svg = el("route-overlay-svg");
  if (!svg || !state.engine) return;
  const r = state.activeRoute;
  const m = state.measureSpan;
  if ((!r || !state.routeMode) && !m) {
    svg.innerHTML = "";
    return;
  }
  const rect = svg.getBoundingClientRect();
  const proj = (pt) => {
    const uv = JSON.parse(state.engine.board_mm_to_uv_json(pt[0], pt[1]));
    return uv ? [uv.u * rect.width, uv.v * rect.height] : null;
  };
  let html = "";
  if (r && state.routeMode) {
    for (const seg of r.segs) {
      const col = seg.layer === "bottom" ? "#1d4ed8" : "#dc3826";
      const pts = seg.points.map(proj).filter(Boolean).map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
      if (pts) html += `<polyline points="${pts}" fill="none" stroke="${col}" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>`;
    }
    const curSeg = r.segs[r.segs.length - 1];
    if (curSeg && curSeg.points.length > 0 && r.cursorPt) {
      const last = curSeg.points[curSeg.points.length - 1];
      const dog = snap45Dogleg({ x: last[0], y: last[1] }, r.cursorPt);
      const col = r.layer === "bottom" ? "#1d4ed8" : "#dc3826";
      const pts = dog.map(proj).filter(Boolean).map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(" ");
      if (pts) html += `<polyline points="${pts}" fill="none" stroke="${col}" stroke-width="2.2" stroke-dasharray="5,3" stroke-linecap="round"/>`;
    }
    for (const v of r.vias) {
      const p = proj([v.x, v.y]);
      if (p) html += `<circle cx="${p[0].toFixed(1)}" cy="${p[1].toFixed(1)}" r="5" fill="#ffffff" stroke="#b45309" stroke-width="2"/>`;
    }
  }

  // Swiss Architectural 3D Distance Caliper & Live Differential Voltage Probe (ΔV)
  if (m && m.a && m.b && state.activeView !== "2d") {
    const pA = proj([m.a.x, m.a.y]);
    const pB = proj([m.b.x, m.b.y]);
    const pCorner = proj([m.b.x, m.a.y]);
    if (pA && pB) {
      const dxMm = m.b.x - m.a.x;
      const dyMm = m.b.y - m.a.y;
      const distMm = Math.hypot(dxMm, dyMm);
      const mil = Math.round(distMm * 39.3701);
      const volts = state.lastFrame?.node_voltages_v || {};
      const netA = m.a.pin?.net_name || null;
      const netB = m.b.pin?.net_name || null;
      let dvTag = "";
      if (netA && netB) {
        const vA = volts[netA] ?? 0;
        const vB = volts[netB] ?? 0;
        const dv = vB - vA;
        dvTag = ` · ΔV ${dv >= 0 ? "+" : ""}${dv.toFixed(2)}V`;
      } else if (netA) {
        dvTag = ` · ${netA} ${(volts[netA] ?? 0).toFixed(2)}V`;
      } else if (netB) {
        dvTag = ` · ${netB} ${(volts[netB] ?? 0).toFixed(2)}V`;
      }

      // Dashed ΔX / ΔY right-angle guides
      if (pCorner && distMm > 1.2) {
        html += `<polyline points="${pA[0].toFixed(1)},${pA[1].toFixed(1)} ${pCorner[0].toFixed(1)},${pCorner[1].toFixed(1)} ${pB[0].toFixed(1)},${pB[1].toFixed(1)}" fill="none" stroke="rgba(220,56,38,0.35)" stroke-width="1.1" stroke-dasharray="3,3"/>`;
      }

      // Primary caliper vector + orthogonal end ticks
      const vx = pB[0] - pA[0];
      const vy = pB[1] - pA[1];
      const vLen = Math.max(1, Math.hypot(vx, vy));
      const nx = (-vy / vLen) * 6.5;
      const ny = (vx / vLen) * 6.5;
      html += `<line x1="${pA[0].toFixed(1)}" y1="${pA[1].toFixed(1)}" x2="${pB[0].toFixed(1)}" y2="${pB[1].toFixed(1)}" stroke="#dc3826" stroke-width="1.8"/>`;
      html += `<line x1="${(pA[0] - nx).toFixed(1)}" y1="${(pA[1] - ny).toFixed(1)}" x2="${(pA[0] + nx).toFixed(1)}" y2="${(pA[1] + ny).toFixed(1)}" stroke="#dc3826" stroke-width="1.5"/>`;
      html += `<line x1="${(pB[0] - nx).toFixed(1)}" y1="${(pB[1] - ny).toFixed(1)}" x2="${(pB[0] + nx).toFixed(1)}" y2="${(pB[1] + ny).toFixed(1)}" stroke="#dc3826" stroke-width="1.5"/>`;

      // Endpoint snap anchors (emerald ring when locked to a real electrical pin)
      html += `<circle cx="${pA[0].toFixed(1)}" cy="${pA[1].toFixed(1)}" r="${m.a.pin ? 5.5 : 3.5}" fill="#ffffff" stroke="${m.a.pin ? "#15803d" : "#dc3826"}" stroke-width="1.8"/>`;
      html += `<circle cx="${pB[0].toFixed(1)}" cy="${pB[1].toFixed(1)}" r="${m.b.pin ? 5.5 : 3.5}" fill="#ffffff" stroke="${m.b.pin ? "#15803d" : "#dc3826"}" stroke-width="1.8"/>`;

      // Floating centered mono readout pill
      const midX = (pA[0] + pB[0]) * 0.5;
      const midY = Math.max(26, (pA[1] + pB[1]) * 0.5 - 16);
      const label =
        distMm < 0.05 && m.a.pin
          ? `${m.a.pin.comp_id}.${m.a.pin.pin_name} (${netA}) ${(volts[netA] ?? 0).toFixed(2)}V`
          : `${distMm.toFixed(2)}mm (${mil}mil) · ΔX ${Math.abs(dxMm).toFixed(1)} ΔY ${Math.abs(dyMm).toFixed(1)}${dvTag}`;
      const pillW = Math.min(rect.width - 24, Math.max(120, label.length * 6.5 + 18));
      const px = Math.max(12, Math.min(rect.width - pillW - 12, midX - pillW * 0.5));
      html += `<g>
        <rect x="${px.toFixed(1)}" y="${(midY - 12).toFixed(1)}" width="${pillW.toFixed(1)}" height="22" rx="6" fill="rgba(17,17,17,0.92)" stroke="rgba(255,255,255,0.16)" stroke-width="1"/>
        <text x="${(px + pillW * 0.5).toFixed(1)}" y="${(midY + 2.5).toFixed(1)}" text-anchor="middle" fill="#ffffff" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="10.5" font-weight="600">${label}</text>
      </g>`;
    }
  }
  svg.innerHTML = html;
}

function commitActiveRoute() {
  const r = state.activeRoute;
  if (!r) return;
  const nonEmpty = r.segs.filter((s) => s.points.length >= 2);
  if (nonEmpty.length > 0) {
    state.circuit = JSON.parse(
      state.engine.add_manual_trace_json(r.net || "MANUAL", JSON.stringify(nonEmpty), JSON.stringify(r.vias)),
    );
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    setWhisper(`Routed ${r.net} (${r.vias.length} via${r.vias.length === 1 ? "" : "s"})`);
  }
  state.activeRoute = null;
  renderRouteOverlay();
}

function populateDsoRefNetDropdown() {
  const sel = el("dso-ref-net");
  const esdSel = el("sel-esd-net");
  const dl = el("circuit-nets-datalist");
  if (!state.circuit) return;
  if (dl) {
    const names = new Set(["GND", "VCC", "3V3", "5V", "12V"]);
    for (const n of state.circuit.nets || []) names.add(n.name);
    dl.innerHTML = [...names].map((n) => `<option value="${n}"></option>`).join("");
  }
  if (sel) {
    const prev = state.dsoRefNet;
    sel.innerHTML = `<option value="">+ CH3 Net</option>`;
    for (const n of state.circuit.nets) {
      if (n.name.toUpperCase() === "GND") continue;
      const opt = document.createElement("option");
      opt.value = n.name;
      opt.textContent = `CH3 · ${n.name}`;
      sel.appendChild(opt);
    }
    sel.value = prev;
    el("ch3-tag").classList.toggle("hidden", !sel.value);
    if (sel.value) el("ch3-tag").textContent = `CH3 ${sel.value}`;
  }
  if (esdSel) {
    const prevEsd = esdSel.value;
    esdSel.innerHTML = `<option value="">Auto Signal Net</option>`;
    for (const n of state.circuit.nets) {
      if (n.name.toUpperCase() === "GND") continue;
      const opt = document.createElement("option");
      opt.value = n.name;
      opt.textContent = n.name;
      esdSel.appendChild(opt);
    }
    if ([...esdSel.options].some((o) => o.value === prevEsd)) esdSel.value = prevEsd;
  }
}

const STUDIO_PREFS_KEY = "opencircuit_studio_prefs_v1";

function loadStudioPrefs() {
  try {
    const raw = localStorage.getItem(STUDIO_PREFS_KEY);
    if (raw) {
      const p = JSON.parse(raw);
      if (typeof p.hover3dCard === "boolean") state.prefs.hover3dCard = p.hover3dCard;
      if (typeof p.darkCharts === "boolean") state.prefs.darkCharts = p.darkCharts;
      if (typeof p.dsoPersist === "boolean") state.prefs.dsoPersist = p.dsoPersist;
    }
  } catch {}
  state.prefs.richTooltips = isRichTooltipsEnabled();
  syncStudioPrefsUi();
}

function saveStudioPrefs() {
  try {
    localStorage.setItem(STUDIO_PREFS_KEY, JSON.stringify(state.prefs));
  } catch {}
}

function syncStudioPrefsUi() {
  document.body.dataset.scopeTheme = state.prefs.darkCharts ? "dark" : "light";
  const setChk = (id, val) => {
    const node = el(id);
    if (node) node.checked = Boolean(val);
  };
  setChk("pref-rich-tooltips", state.prefs.richTooltips);
  setChk("chk-rich-tooltips-panel", state.prefs.richTooltips);
  setChk("pref-3d-hover", state.prefs.hover3dCard);
  setChk("pref-dark-charts", state.prefs.darkCharts);
  setChk("pref-dso-persist", state.prefs.dsoPersist);
  el("btn-dso-persist")?.classList.toggle("active", state.prefs.dsoPersist);
  if (!state.prefs.hover3dCard) hideHoverHud();
}

function applyEmcPatch(patch, activePreset = null) {
  Object.assign(state.emc, patch);
  if (state.engine) {
    state.engine.set_noise_config_json(JSON.stringify(state.emc));
  }
  const t = state.emc.thermal_noise_mv_rms || 0;
  const e = state.emc.emi_amplitude_v || 0;
  const f = state.emc.emi_freq_hz || 60;
  const r = state.emc.rail_ripple_vpp || 0;
  const s = state.emc.supply_sag_pct || 0;

  if (el("rng-emc-thermal")) el("rng-emc-thermal").value = String(t);
  if (el("emc-thermal-val")) el("emc-thermal-val").textContent = `${t.toFixed(0)} mV`;
  if (el("rng-emc-emi")) el("rng-emc-emi").value = String(e);
  if (el("emc-emi-val")) el("emc-emi-val").textContent = `${e.toFixed(2)} V · ${f.toFixed(0)}Hz`;
  if (el("sel-emc-freq")) el("sel-emc-freq").value = String(Math.round(f));
  if (el("rng-emc-ripple")) el("rng-emc-ripple").value = String(r);
  if (el("emc-ripple-val")) el("emc-ripple-val").textContent = `${r.toFixed(2)} Vpp`;
  if (el("rng-emc-sag")) el("rng-emc-sag").value = String(s);
  if (el("emc-sag-val")) el("emc-sag-val").textContent = `${s.toFixed(0)}%`;

  const probesCount = (state.circuit?.spatial_noise_probes || []).filter((p) => p.enabled !== false).length;
  const active = t > 0.5 || e > 0.01 || r > 0.01 || s > 0.5 || probesCount > 0;
  const pill = el("btn-emc-pill");
  const lbl = el("emc-pill-label");
  if (pill) pill.classList.toggle("emc-active", active);
  if (lbl) {
    if (!active) lbl.textContent = "EMC";
    else if (probesCount > 0 && !(s > 0 || e > 0 || t > 0 || r > 0)) lbl.textContent = `EMC · ${probesCount} Spot${probesCount > 1 ? "s" : ""}`;
    else if (s > 0) lbl.textContent = `EMC · -${s.toFixed(0)}%`;
    else if (e > 0) lbl.textContent = `EMI ${e.toFixed(1)}V`;
    else if (t > 0) lbl.textContent = `N ${t.toFixed(0)}mV`;
    else lbl.textContent = `RIP ${r.toFixed(1)}V`;
  }
  if (activePreset !== null) {
    document.querySelectorAll("#emc-presets button").forEach((b) => {
      b.classList.toggle("active", b.dataset.emc === activePreset);
    });
  }
}

function renderSpatialProbesList() {
  const list = el("spatial-probes-list");
  if (!list) return;
  const probes = state.circuit?.spatial_noise_probes || [];
  if (probes.length === 0) {
    list.innerHTML = `<div class="muted-xs" style="padding:3px 0">No board noise spots placed — click Random (3×) or press N to click anywhere on the board.</div>`;
  } else {
    list.innerHTML = probes
      .map(
        (p) => `<div class="spatial-probe-row${p.enabled === false ? " is-muted" : ""}" data-select-probe="${p.id}" style="cursor:pointer;${p.enabled === false ? "opacity:0.55;" : ""}">
          <span class="spatial-probe-meta">
            <span class="spatial-dot ${p.kind}"></span>
            <b>${p.id}</b>
            <span>(${p.position_mm.x.toFixed(0)}, ${p.position_mm.y.toFixed(0)})mm · ${p.amplitude_v.toFixed(1)}V · r${p.radius_mm.toFixed(0)}${p.enabled === false ? " · muted" : ""}</span>
          </span>
          <button class="spatial-probe-del" data-del-probe="${p.id}" title="Remove ${p.id}">×</button>
        </div>`,
      )
      .join("");
    for (const row of list.querySelectorAll("[data-select-probe]")) {
      row.onclick = (e) => {
        if (e.target.closest("[data-del-probe]")) return;
        openComponentDso(row.dataset.selectProbe);
        closeAllPopovers();
      };
    }
    for (const btn of list.querySelectorAll("[data-del-probe]")) {
      btn.onclick = (e) => {
        e.stopPropagation();
        removeSpatialNoiseProbe(btn.dataset.delProbe);
      };
    }
  }
  applyEmcPatch({}, null);
}

function findNoiseProbe(id) {
  if (!id || !state.circuit?.spatial_noise_probes) return null;
  return state.circuit.spatial_noise_probes.find((p) => p.id === id) || null;
}

function computeCoupledVictimNets(probe) {
  if (!probe || !state.circuit) return [];
  const volts = state.lastFrame?.node_voltages_v || {};
  const px = probe.position_mm.x;
  const py = probe.position_mm.y;
  const r = Math.max(2, probe.radius_mm || 14);
  const rCut = r * 1.75;
  const rHalf2 = (r * 0.45) * (r * 0.45);
  const minD2ByNet = new Map();

  for (const comp of state.circuit.components || []) {
    const rad = ((comp.rotation_deg || 0) * Math.PI) / 180;
    const cs = Math.cos(rad);
    const sn = Math.sin(rad);
    for (const pin of comp.pins || []) {
      const n = pin.net_name;
      if (!n || n.toUpperCase() === "GND" || n === "0") continue;
      const wx = comp.position_mm.x + pin.local_position_mm.x * cs - pin.local_position_mm.y * sn;
      const wy = comp.position_mm.y + pin.local_position_mm.x * sn + pin.local_position_mm.y * cs;
      const d2 = (wx - px) ** 2 + (wy - py) ** 2;
      if (!minD2ByNet.has(n) || d2 < minD2ByNet.get(n)) minD2ByNet.set(n, d2);
    }
  }
  for (const tr of state.circuit.traces || []) {
    const n = tr.net_name;
    if (!n || n.toUpperCase() === "GND" || n === "0") continue;
    for (const pt of tr.points_mm || []) {
      const d2 = (pt.x - px) ** 2 + (pt.y - py) ** 2;
      if (!minD2ByNet.has(n) || d2 < minD2ByNet.get(n)) minD2ByNet.set(n, d2);
    }
  }

  const out = [];
  for (const [net, d2] of minD2ByNet.entries()) {
    const distMm = Math.sqrt(d2);
    if (distMm <= rCut) {
      const k = 1 / (1 + d2 / rHalf2);
      out.push({
        net,
        distMm,
        kPct: Math.round(k * 100),
        vNow: volts[net] ?? 0,
      });
    }
  }
  out.sort((a, b) => a.distMm - b.distMm);
  return out;
}

function populateNoisePalette() {
  const grid = el("noise-palette-grid");
  if (!grid) return;
  const q = (state.sidebarQuery || "").trim().toLowerCase();
  const entries = Object.entries(NOISE_META).filter(
    ([kind, m]) => !q || `${kind} ${m.label} ${m.full} ${m.sub} noise emi thermal esd bounce`.toLowerCase().includes(q),
  );
  grid.innerHTML = "";
  if (entries.length === 0) {
    grid.innerHTML = `<div class="tree-empty" style="grid-column:1/-1">No matching noise emitters</div>`;
    return;
  }
  for (const [kind, m] of entries) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "noise-asset-card";
    btn.dataset.addNoise = kind;
    btn.title = `Add movable ${m.full} component to board`;
    btn.innerHTML = `
      <span class="noise-asset-ico" style="background:${m.bg}">${noiseIconSvg(kind, 15)}</span>
      <span class="noise-asset-copy">
        <span class="noise-asset-name">${m.label}</span>
        <span class="noise-asset-sub mono">${m.sub}</span>
      </span>
    `;
    btn.onclick = () => addNoiseComponent(kind);
    grid.appendChild(btn);
  }
}

function addNoiseComponent(kind = "emi_radiator", xMm = Number.NaN, yMm = Number.NaN) {
  if (!state.engine) return;
  const m = NOISE_META[kind] || NOISE_META.emi_radiator;
  const res = JSON.parse(
    state.engine.add_spatial_noise_probe_json(kind, xMm, yMm, m.defaultRad, m.defaultAmp, m.defaultFreq),
  );
  state.circuit = res.circuit;
  syncHistoryButtons();
  renderSpatialProbesList();
  renderOutliner();
  renderSchematicSvg();
  if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
  openComponentDso(res.probe.id);
  setWhisper(`Added ${res.probe.id} (${m.full}) — drag anywhere on board or tune parameters`);
}

function updateNoiseProbePatch(id, patch, rebuildForm = false) {
  if (!state.engine) return;
  const res = JSON.parse(state.engine.update_spatial_noise_probe_json(id, JSON.stringify(patch)));
  state.circuit = res.circuit;
  renderOutliner();
  renderSpatialProbesList();
  renderSchematicSvg();
  if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
  if (el("stage").dataset.inspecting === "true" && state.engine.selected_component() === id) {
    renderDsoPanel(rebuildForm);
  }
}

function placeSpatialNoiseAt(xMm, yMm) {
  if (!state.engine) return;
  const kind = state.spatialNoise.kind || "emi_radiator";
  const amp = state.spatialNoise.amplitude_v || 2.0;
  const rad = state.spatialNoise.radius_mm || 14;
  const freq = kind === "esd_zap" ? 4.0 : kind === "ground_bounce" ? 120.0 : state.emc.emi_freq_hz || 60.0;
  const res = JSON.parse(state.engine.add_spatial_noise_probe_json(kind, xMm, yMm, rad, amp, freq));
  state.circuit = res.circuit;
  syncHistoryButtons();
  renderSpatialProbesList();
  renderOutliner();
  renderSchematicSvg();
  if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
  openComponentDso(res.probe.id);
  setWhisper(`Dropped ${res.probe.id} (${kind.replace("_", " ")}) at (${res.probe.position_mm.x.toFixed(1)}, ${res.probe.position_mm.y.toFixed(1)})mm`);
}

function scatterRandomSpatialNoise(count = 3) {
  if (!state.engine) return;
  state.spatialNoise.seed += 1;
  const amp = state.spatialNoise.amplitude_v || 2.0;
  const rad = state.spatialNoise.radius_mm || 14;
  const res = JSON.parse(state.engine.scatter_random_noise_probes_json(count, state.spatialNoise.seed, amp, rad));
  state.circuit = res.circuit;
  syncHistoryButtons();
  renderSpatialProbesList();
  renderOutliner();
  renderSchematicSvg();
  if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
  setWhisper(`Scattered ${count} localized noise spots across board (${res.probes.length} active) — inspect traces in DSO`);
}

function removeSpatialNoiseProbe(id) {
  if (!state.engine) return;
  const wasSel = state.engine.selected_component() === id;
  const res = JSON.parse(state.engine.remove_spatial_noise_probe_json(id));
  state.circuit = res.circuit;
  if (wasSel) closeComponentDso(false);
  syncHistoryButtons();
  renderSpatialProbesList();
  renderOutliner();
  renderSchematicSvg();
  if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
  setWhisper(`Removed noise component ${id}`);
}

function clearSpatialNoiseProbes() {
  if (!state.engine) return;
  const selId = state.engine.selected_component();
  const selWasProbe = Boolean(findNoiseProbe(selId));
  const res = JSON.parse(state.engine.clear_spatial_noise_probes_json());
  state.circuit = res.circuit;
  if (selWasProbe) closeComponentDso(false);
  syncHistoryButtons();
  renderSpatialProbesList();
  renderOutliner();
  renderSchematicSvg();
  if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
  setWhisper("Cleared all localized board noise components");
}

function fireEsdPulse(amplitudeV) {
  if (!state.engine) return;
  let targetNet = el("sel-esd-net")?.value || "";
  if (!targetNet) {
    const selId = state.engine.selected_component();
    const comp = state.circuit?.components?.find((c) => c.id === selId);
    const sigPin = comp?.pins?.find(
      (p) => p.net_name && p.net_name.toUpperCase() !== "GND" && !p.net_name.toUpperCase().startsWith("VCC") && !p.net_name.toUpperCase().startsWith("VDD"),
    ) || comp?.pins?.find((p) => p.net_name && p.net_name.toUpperCase() !== "GND");
    if (sigPin) targetNet = sigPin.net_name;
  }
  const res = JSON.parse(state.engine.inject_esd_pulse_json(targetNet, amplitudeV, 28.0));
  const sign = amplitudeV >= 0 ? "+" : "";
  setWhisper(`IEC ESD Impulse ${sign}${amplitudeV.toFixed(1)}V injected on net ${res.net || "signal"}`);
}

function updateFlowBadgeLabel() {
  const dyn = state.circuit?.components?.find(
    (c) => (c.kind === "clock" || c.kind === "voltage_source") && c.params.secondary_value > 0.05,
  );
  const fTxt = dyn ? ` · ${dyn.params.secondary_value >= 100 ? dyn.params.secondary_value.toFixed(0) : dyn.params.secondary_value.toFixed(1)}Hz` : " · Flow";
  el("flow-pop-label").textContent = `${state.speed.toFixed(state.speed < 1 ? 2 : 1)}×${fTxt}`;
}

function renderFlowSourcesPopover() {
  const box = el("flow-sources-list");
  if (!box || !state.circuit) return;
  const sources = state.circuit.components.filter(
    (c) => c.kind === "clock" || c.kind === "voltage_source",
  );
  if (sources.length === 0) {
    box.innerHTML = `<div class="muted-sm">No controllable excitation sources in circuit.</div>`;
    return;
  }
  box.innerHTML = sources
    .map((c) => {
      const isDynamic = c.kind === "clock" || c.params.secondary_value > 0.05 || c.params.waveform !== "dc";
      const freq = Math.max(0.5, c.params.secondary_value || 5);
      const maxFreq = Math.max(40, freq * 3);
      const dutyPct = Math.round((c.params.duty_cycle || 0.5) * 100);
      const ampV = c.params.primary_value || 5;
      return `<div class="source-ctrl-card" data-src="${c.id}">
        <div class="source-ctrl-head">
          <span>${c.id} · ${c.label}</span>
          <span class="mono" data-shead="${c.id}">${isDynamic ? `${freq.toFixed(1)}Hz · ${dutyPct}%` : `${ampV.toFixed(1)}V DC`}</span>
        </div>
        ${
          isDynamic
            ? `<div class="pop-row"><span>Frequency</span><span class="mono" data-fval="${c.id}">${freq.toFixed(1)} Hz</span></div>
               <input type="range" data-src-freq="${c.id}" min="0.5" max="${maxFreq.toFixed(0)}" step="0.5" value="${freq}" />
               <div class="pop-row" style="margin-top:4px"><span>Duty Cycle</span><span class="mono" data-dval="${c.id}">${dutyPct}%</span></div>
               <input type="range" data-src-duty="${c.id}" min="10" max="90" step="2" value="${dutyPct}" />`
            : `<div class="pop-row"><span>DC Rail Voltage</span><span class="mono" data-vval="${c.id}">${ampV.toFixed(1)} V</span></div>
               <input type="range" data-src-amp="${c.id}" min="1" max="${Math.max(24, ampV * 2).toFixed(0)}" step="0.5" value="${ampV}" />`
        }
      </div>`;
    })
    .join("");

  const syncHead = (cid) => {
    const comp = state.circuit.components.find((x) => x.id === cid);
    const head = box.querySelector(`[data-shead="${cid}"]`);
    if (!comp || !head) return;
    const isDyn = comp.kind === "clock" || comp.params.secondary_value > 0.05 || comp.params.waveform !== "dc";
    head.textContent = isDyn
      ? `${comp.params.secondary_value.toFixed(1)}Hz · ${Math.round(comp.params.duty_cycle * 100)}%`
      : `${comp.params.primary_value.toFixed(1)}V DC`;
  };

  for (const inp of box.querySelectorAll("input[data-src-freq]")) {
    inp.oninput = (e) => {
      const cid = e.target.dataset.srcFreq;
      const hz = parseFloat(e.target.value);
      const span = box.querySelector(`[data-fval="${cid}"]`);
      if (span) span.textContent = `${hz.toFixed(1)} Hz`;
      state.circuit = JSON.parse(state.engine.set_source_excitation_json(cid, hz, null, null));
      syncHead(cid);
      updateFlowBadgeLabel();
    };
  }
  for (const inp of box.querySelectorAll("input[data-src-duty]")) {
    inp.oninput = (e) => {
      const cid = e.target.dataset.srcDuty;
      const pct = parseFloat(e.target.value);
      const span = box.querySelector(`[data-dval="${cid}"]`);
      if (span) span.textContent = `${pct.toFixed(0)}%`;
      state.circuit = JSON.parse(state.engine.set_source_excitation_json(cid, null, pct / 100, null));
      syncHead(cid);
    };
  }
  for (const inp of box.querySelectorAll("input[data-src-amp]")) {
    inp.oninput = (e) => {
      const cid = e.target.dataset.srcAmp;
      const v = parseFloat(e.target.value);
      const span = box.querySelector(`[data-vval="${cid}"]`);
      if (span) span.textContent = `${v.toFixed(1)} V`;
      state.circuit = JSON.parse(state.engine.set_source_excitation_json(cid, null, null, v));
      syncHead(cid);
    };
  }
}

function bindEvents(canvas) {
  window.addEventListener("resize", () => syncCanvasSize(canvas));
  const ro = new ResizeObserver(() => syncCanvasSize(canvas));
  ro.observe(canvas.parentElement);
  state.viewportRO = ro;

  window.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    const isInput = ["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement?.tagName);
    const key = e.key.toLowerCase();

    // Global Figma-grade studio shortcuts
    if (mod && key === "k") {
      e.preventDefault();
      if (state.cmdkOpen) closeCmdK();
      else openCmdK();
      return;
    }
    if (mod && e.key === "\\") {
      e.preventDefault();
      setLeftOpen(el("stage").dataset.leftOpen !== "true");
      return;
    }
    if (mod && e.key === ".") {
      e.preventDefault();
      setRightOpen(el("stage").dataset.rightOpen !== "true");
      return;
    }
    if (state.cmdkOpen) {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        if (state.cmdkItems.length) {
          state.cmdkIdx = (state.cmdkIdx + 1) % state.cmdkItems.length;
          highlightCmdKItem();
        }
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        if (state.cmdkItems.length) {
          state.cmdkIdx = (state.cmdkIdx - 1 + state.cmdkItems.length) % state.cmdkItems.length;
          highlightCmdKItem();
        }
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        const item = state.cmdkItems[state.cmdkIdx];
        if (item) {
          closeCmdK();
          item.run();
        }
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        closeCmdK();
        return;
      }
      return;
    }

    if (mod && key === "s") {
      e.preventDefault();
      saveCurrentProject();
      return;
    }
    if (mod && !isInput && key === "z") {
      e.preventDefault();
      if (e.shiftKey) el("btn-redo").click();
      else el("btn-undo").click();
      return;
    }
    if (mod && !isInput && key === "d") {
      const sel = state.engine?.selected_component();
      if (sel) {
        e.preventDefault();
        el("btn-comp-dup")?.click();
      }
      return;
    }
    if (!isInput && !mod && e.key === "/") {
      e.preventDefault();
      setLeftOpen(true);
      el("sidebar-search").focus();
      el("sidebar-search").select();
      return;
    }
    if (!isInput && !mod && e.key === " ") {
      e.preventDefault();
      el("btn-play").click();
      return;
    }

    if (state.routeMode && state.activeRoute) {
      if (key === "v") {
        e.preventDefault();
        const r = state.activeRoute;
        const curSeg = r.segs[r.segs.length - 1];
        const viaPt = r.cursorPt || (curSeg?.points?.length ? { x: curSeg.points[curSeg.points.length - 1][0], y: curSeg.points[curSeg.points.length - 1][1] } : null);
        if (viaPt) {
          if (curSeg && curSeg.points.length > 0) {
            const last = curSeg.points[curSeg.points.length - 1];
            const dog = snap45Dogleg({ x: last[0], y: last[1] }, viaPt);
            curSeg.points.push(...dog.slice(1));
          }
          r.vias.push({ x: viaPt.x, y: viaPt.y });
          r.layer = r.layer === "top" ? "bottom" : "top";
          r.segs.push({ layer: r.layer, width_mm: 0.55, points: [[viaPt.x, viaPt.y]] });
          renderRouteOverlay();
          setWhisper(`Dropped via -> switched to ${r.layer === "top" ? "L1 Top Cu" : "L4 Bottom Cu"}`);
        }
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        commitActiveRoute();
        return;
      }
    }

    // Single-key Figma tool switcher, viewport zoom & arrow-key nudging when not typing
    if (!isInput && !mod) {
      if (key === "v") {
        setActiveTool("select");
        setWhisper("Probe & Pan mode — drag empty board to pan, drag any part to move, click for DSO");
        return;
      }
      if (key === "o") {
        setActiveTool(state.activeTool === "orbit" ? "select" : "orbit");
        setWhisper(state.orbitMode ? "3D Orbit mode — drag to tilt & swivel camera" : "Probe & Pan mode");
        return;
      }
      if (key === "n") {
        setActiveTool(state.activeTool === "noise" ? "select" : "noise");
        setWhisper(state.noiseMode ? "Spatial Noise mode — click anywhere on the board to place an EMI/thermal spot" : "Probe & Pan mode");
        return;
      }
      if (key === "s") {
        toggleScopeBench();
        return;
      }
      if (key === "b") {
        openCatalogModal();
        return;
      }
      if (key === "m") {
        setActiveTool(state.activeTool === "move" ? "select" : "move");
        setWhisper(state.moveMode ? "Move mode — drag any component on grid" : "Probe / Select mode");
        return;
      }
      if (key === "r") {
        setActiveTool(state.activeTool === "route" ? "select" : "route");
        setWhisper(state.routeMode ? "Route mode — click pad · V=Via · Enter=Commit" : "Probe / Select mode");
        return;
      }
      if (key === "l") {
        setActiveTool(state.activeTool === "measure" ? "select" : "measure");
        setWhisper(state.measureMode ? "Caliper & ΔV Probe — click two points or pins to measure" : "Probe / Select mode");
        return;
      }
      if (key === "p") {
        togglePerfHud();
        return;
      }
      if (key === "w") {
        setActiveTool("wire");
        setWhisper("2D Schematic Wiring — click source pin then destination pin");
        return;
      }
      if (e.key === "=" || e.key === "+") {
        e.preventDefault();
        triggerSmoothZoom(1.45);
        return;
      }
      if (e.key === "-" || e.key === "_") {
        e.preventDefault();
        triggerSmoothZoom(-1.45);
        return;
      }
      if (e.key === "0") {
        e.preventDefault();
        fitViewportToBoard();
        return;
      }
      if (e.key === "1") {
        state.engine?.set_camera_preset("iso");
        return;
      }
      if (e.key === "2") {
        state.engine?.set_camera_preset("top");
        return;
      }
      // Precision Arrow-Key Component Nudge (1× grid pitch, Shift = 5×) & Delete/Backspace
      const sel = state.engine?.selected_component();
      if (sel && ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) {
        e.preventDefault();
        const bStyle = state.circuit?.board?.style || "pcb";
        const basePitch = bStyle === "breadboard" || bStyle === "perfboard" ? 2.54 : 0.5;
        const step = e.shiftKey ? basePitch * 5 : basePitch;
        const dx = e.key === "ArrowRight" ? step : e.key === "ArrowLeft" ? -step : 0;
        const dy = e.key === "ArrowDown" ? step : e.key === "ArrowUp" ? -step : 0;
        state.circuit = JSON.parse(state.engine.nudge_component_json(sel, dx, dy));
        const moved = state.circuit.components.find((c) => c.id === sel) || findNoiseProbe(sel);
        el("yaml-editor").value = state.engine.export_yaml();
        if (el("ed-x") && moved) el("ed-x").value = moved.position_mm.x.toFixed(1);
        if (el("ed-y") && moved) el("ed-y").value = moved.position_mm.y.toFixed(1);
        if (el("noise-x") && moved) el("noise-x").value = moved.position_mm.x.toFixed(1);
        if (el("noise-y") && moved) el("noise-y").value = moved.position_mm.y.toFixed(1);
        renderOutliner();
        renderSpatialProbesList();
        refreshEngineeringReports();
        renderSchematicSvg();
        if (moved) setWhisper(`Nudged ${sel} → (${moved.position_mm.x.toFixed(1)}, ${moved.position_mm.y.toFixed(1)})mm`);
        return;
      }
      if (sel && (e.key === "Backspace" || e.key === "Delete")) {
        e.preventDefault();
        state.engine.remove_component(sel);
        closeComponentDso(false);
        refreshCircuitState(false);
        setWhisper(`Removed ${sel} (⌘Z to undo)`);
        return;
      }
      if (sel && (e.key === "r" || e.key === "R") && !e.metaKey && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        if (state.engine?.align_components_json) {
          state.circuit = JSON.parse(state.engine.align_components_json(JSON.stringify([sel]), "rotate_90"));
          if (el("yaml-editor")) el("yaml-editor").value = state.engine.export_yaml();
          refreshEngineeringReports();
          renderSchematicSvg();
          const rotComp = state.circuit.components.find((c) => c.id === sel);
          setWhisper(`Rotated ${sel} → ${(rotComp?.rotation_deg ?? 0).toFixed(0)}° (3D + 2D synced)`);
        }
        return;
      }
    }

    if (e.key === "Escape") {
      if (state.hubOpen) {
        closeProjectHubModal();
      } else if (state.activeRoute) {
        state.activeRoute = null;
        renderRouteOverlay();
        setWhisper("Route cancelled");
      } else if (state.measureSpan) {
        state.measureSpan = null;
        renderRouteOverlay();
        setWhisper("Cleared caliper measurement");
      } else if (state.wiringPin) {
        state.wiringPin = null;
        el("schematic-svg")?.querySelector("#sch-wire-rubberband")?.remove();
        renderSchematicSvg();
        setWhisper("Cancelled 2D wire tool");
      } else if (el("eco-diff-modal") && !el("eco-diff-modal").classList.contains("hidden")) {
        closeEcoDiffModal();
      } else if (el("gerber-modal") && !el("gerber-modal").classList.contains("hidden")) {
        closeGerberViewerModal();
      } else if (!el("flow-popover").classList.contains("hidden")) {
        el("flow-popover").classList.add("hidden");
        el("btn-flow-pop")?.classList.remove("active");
      } else if (!el("emc-popover").classList.contains("hidden")) {
        el("emc-popover").classList.add("hidden");
        el("btn-emc-pill")?.classList.remove("active");
      } else if (!el("settings-popover").classList.contains("hidden")) {
        el("settings-popover").classList.add("hidden");
        el("btn-settings")?.classList.remove("active");
        el("btn-flow-pop").classList.remove("active");
      } else if (!el("catalog-modal").classList.contains("hidden")) {
        closeCatalogModal();
      } else if (el("new-project-modal") && !el("new-project-modal").classList.contains("hidden")) {
        closeNewProjectModal();
      } else if (el("new-circuit-modal") && !el("new-circuit-modal").classList.contains("hidden")) {
        closeNewCircuitModal();
      } else if (el("stage").dataset.inspecting === "true") {
        closeComponentDso(true);
      } else if (state.activeTool !== "select") {
        setActiveTool("select");
      }
    }
  });

  // Board Platform Switcher (PCB | Breadboard | Perfboard | Flex FPC) & 2.54mm Pitch Snap
  for (const btn of document.querySelectorAll("#board-style-group button")) {
    btn.onclick = () => applyBoardStyle(btn.dataset.style);
  }
  el("btn-snap-pitch").onclick = () => {
    state.circuit = JSON.parse(state.engine.snap_to_grid_json(2.54));
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    setWhisper(`Snapped to 2.54mm (0.1") grid & re-wired`);
  };
  el("btn-board-resize").onclick = () => {
    const w = parseFloat(el("board-w-in").value) || 96;
    const h = parseFloat(el("board-h-in").value) || 64;
    const layers = parseInt(el("board-layers-sel").value, 10) || 4;
    state.circuit = JSON.parse(state.engine.set_board_dimensions_json(w, h, layers));
    state.engine.fit_to_board();
    resetSchematicCamera();
    el("yaml-editor").value = state.engine.export_yaml();
    syncBoardPlatformUi();
    refreshEngineeringReports();
    renderSchematicSvg();
    setWhisper(`Resized board to ${state.circuit.board.width_mm}×${state.circuit.board.height_mm}mm · ${state.circuit.board.layer_count}L`);
  };

  // Left & Right Sidebar Dock Toggles
  el("btn-toggle-left").onclick = () => setLeftOpen(el("stage").dataset.leftOpen !== "true");
  el("btn-toggle-right").onclick = () => setRightOpen(el("stage").dataset.rightOpen !== "true");

  // Command Palette triggers
  el("btn-cmdk").onclick = () => openCmdK();
  el("cmdk-modal").onclick = (e) => {
    if (e.target === el("cmdk-modal")) closeCmdK();
  };
  el("cmdk-input").addEventListener("input", () => {
    state.cmdkIdx = 0;
    renderCmdKList();
  });

  // Left Sidebar Tabs & Live Search
  for (const tab of document.querySelectorAll("#left-tabs .panel-tab")) {
    tab.onclick = () => switchLeftTab(tab.dataset.leftTab);
  }
  el("btn-jump-insert").onclick = () => {
    switchLeftTab("insert");
    el("sidebar-search").focus();
  };
  el("sidebar-search").addEventListener("input", (e) => {
    state.sidebarQuery = e.target.value;
    renderProjectWorkspaceUi();
    renderOutliner();
    renderNetTree();
    populatePalette();
    populateHierarchicalBlocks();
  });

  // Undo / Redo buttons
  const applyHistoryChange = (jsonStr, label) => {
    state.circuit = JSON.parse(jsonStr);
    el("yaml-editor").value = state.engine.export_yaml();
    state.layers.pour = Boolean(state.circuit?.board?.gnd_copper_pour);
    syncAllLayerEyes();
    syncBoardPlatformUi();
    updateActiveMaskSwatch();
    refreshEngineeringReports();
    renderSpatialProbesList();
    renderOutliner();
    renderNetTree();
    renderSwitchBench();
    renderSchematicSvg();
    if (el("stage").dataset.inspecting === "true") renderDsoPanel(true);
    setWhisper(label);
  };
  el("btn-undo").onclick = () => applyHistoryChange(state.engine.undo_json(), "Undid last edit");
  el("btn-redo").onclick = () => applyHistoryChange(state.engine.redo_json(), "Redid edit");

  // Floating Signal, EMC Noise Lab & Settings Popovers (mutually exclusive)
  const toggleHeaderPop = (popId, btnId, onOpen = null) => {
    const pop = el(popId);
    const btn = el(btnId);
    if (!pop || !btn) return;
    const willOpen = pop.classList.contains("hidden");
    for (const [p, b] of [
      ["flow-popover", "btn-flow-pop"],
      ["emc-popover", "btn-emc-pill"],
      ["settings-popover", "btn-settings"],
    ]) {
      el(p)?.classList.add("hidden");
      el(b)?.classList.remove("active");
    }
    if (willOpen) {
      if (onOpen) onOpen();
      pop.classList.remove("hidden");
      btn.classList.add("active");
    }
  };

  el("btn-flow-pop").onclick = (e) => {
    e.stopPropagation();
    toggleHeaderPop("flow-popover", "btn-flow-pop", renderFlowSourcesPopover);
  };
  el("btn-emc-pill").onclick = (e) => {
    e.stopPropagation();
    toggleHeaderPop("emc-popover", "btn-emc-pill", renderSpatialProbesList);
  };
  el("btn-settings").onclick = (e) => {
    e.stopPropagation();
    toggleHeaderPop("settings-popover", "btn-settings", syncStudioPrefsUi);
  };
  document.addEventListener("click", (e) => {
    for (const [p, b] of [
      ["flow-popover", "btn-flow-pop"],
      ["emc-popover", "btn-emc-pill"],
      ["settings-popover", "btn-settings"],
    ]) {
      const pop = el(p);
      const btn = el(b);
      if (pop && !pop.classList.contains("hidden") && !pop.contains(e.target) && !btn?.contains(e.target)) {
        pop.classList.add("hidden");
        btn?.classList.remove("active");
      }
    }
  });

  // Studio Preferences toggles (Rich Tooltips, 3D Mini-DSO Card, OLED Dark Charts, DSO Persistence)
  const setTooltipPref = (enabled) => {
    state.prefs.richTooltips = enabled;
    setRichTooltipsEnabled(enabled);
    saveStudioPrefs();
    syncStudioPrefsUi();
    setWhisper(enabled ? "Rich option tooltips enabled" : "Rich option tooltips disabled");
  };
  el("pref-rich-tooltips").onchange = (e) => setTooltipPref(e.target.checked);
  el("chk-rich-tooltips-panel").onchange = (e) => setTooltipPref(e.target.checked);
  el("pref-3d-hover").onchange = (e) => {
    state.prefs.hover3dCard = e.target.checked;
    saveStudioPrefs();
    syncStudioPrefsUi();
    setWhisper(e.target.checked ? "3D mini-DSO hover card enabled" : "3D mini-DSO hover card disabled");
  };
  el("pref-dark-charts").onchange = (e) => {
    state.prefs.darkCharts = e.target.checked;
    saveStudioPrefs();
    syncStudioPrefsUi();
    drawRfSiCanvas();
    drawParametricSweep();
    if (el("stage").dataset.inspecting === "true") updateLiveDsoCanvases();
  };
  el("pref-dso-persist").onchange = (e) => {
    state.prefs.dsoPersist = e.target.checked;
    if (!state.prefs.dsoPersist) state.dsoPersistTrails = [];
    saveStudioPrefs();
    syncStudioPrefsUi();
  };

  // EMC / Noise, EMI, Rail Ripple, Brownout & ESD Fault Injection Bench
  const EMC_PRESETS = {
    clean: { thermal_noise_mv_rms: 0, emi_amplitude_v: 0, emi_freq_hz: 60, rail_ripple_vpp: 0, supply_sag_pct: 0 },
    hum: { thermal_noise_mv_rms: 18, emi_amplitude_v: 0.75, emi_freq_hz: 60, rail_ripple_vpp: 0.25, supply_sag_pct: 0 },
    smps: { thermal_noise_mv_rms: 42, emi_amplitude_v: 0.45, emi_freq_hz: 250, rail_ripple_vpp: 0.95, supply_sag_pct: 4 },
    storm: { thermal_noise_mv_rms: 145, emi_amplitude_v: 2.1, emi_freq_hz: 800, rail_ripple_vpp: 1.2, supply_sag_pct: 8 },
    brownout: { thermal_noise_mv_rms: 24, emi_amplitude_v: 0.2, emi_freq_hz: 60, rail_ripple_vpp: 0.4, supply_sag_pct: 25 },
  };
  el("btn-emc-clean").onclick = () => {
    applyEmcPatch(EMC_PRESETS.clean, "clean");
    clearSpatialNoiseProbes();
    setWhisper("EMC bench & spatial noise spots reset to Clean Lab");
  };
  for (const b of document.querySelectorAll("#emc-presets button")) {
    b.onclick = () => {
      const k = b.dataset.emc;
      if (EMC_PRESETS[k]) {
        applyEmcPatch(EMC_PRESETS[k], k);
        setWhisper(`EMC Profile: ${b.textContent.trim()}`);
      }
    };
  }
  el("rng-emc-thermal").oninput = (e) => applyEmcPatch({ thermal_noise_mv_rms: parseFloat(e.target.value) }, "");
  el("rng-emc-emi").oninput = (e) => applyEmcPatch({ emi_amplitude_v: parseFloat(e.target.value) }, "");
  el("sel-emc-freq").onchange = (e) => applyEmcPatch({ emi_freq_hz: parseFloat(e.target.value) }, "");
  el("rng-emc-ripple").oninput = (e) => applyEmcPatch({ rail_ripple_vpp: parseFloat(e.target.value) }, "");
  el("rng-emc-sag").oninput = (e) => applyEmcPatch({ supply_sag_pct: parseFloat(e.target.value) }, "");
  el("btn-esd-pos").onclick = () => fireEsdPulse(4.5);
  el("btn-esd-neg").onclick = () => fireEsdPulse(-4.5);
  el("btn-dso-esd-pos").onclick = () => fireEsdPulse(4.5);
  el("btn-dso-esd-neg").onclick = () => fireEsdPulse(-4.5);
  el("btn-dso-scatter-noise").onclick = () => scatterRandomSpatialNoise(3);
  el("btn-dso-open-emc").onclick = (e) => {
    e.stopPropagation();
    toggleHeaderPop("emc-popover", "btn-emc-pill", renderSpatialProbesList);
  };

  // Spatial Board Noise Spots Controls
  const updateSpatialParamsLabel = () => {
    if (el("spatial-params-val")) {
      el("spatial-params-val").textContent = `${state.spatialNoise.amplitude_v.toFixed(1)}V · ${state.spatialNoise.radius_mm.toFixed(0)}mm`;
    }
  };
  el("sel-spatial-kind").onchange = (e) => {
    state.spatialNoise.kind = e.target.value;
  };
  el("rng-spatial-amp").oninput = (e) => {
    state.spatialNoise.amplitude_v = parseFloat(e.target.value);
    updateSpatialParamsLabel();
  };
  el("rng-spatial-rad").oninput = (e) => {
    state.spatialNoise.radius_mm = parseFloat(e.target.value);
    updateSpatialParamsLabel();
  };
  el("btn-spatial-place").onclick = () => {
    el("emc-popover")?.classList.add("hidden");
    el("btn-emc-pill")?.classList.remove("active");
    setActiveTool("noise");
    setWhisper("Click anywhere on the board to place a localized spatial noise spot (Esc to exit)");
  };
  el("btn-spatial-scatter").onclick = () => scatterRandomSpatialNoise(3);
  el("btn-spatial-clear").onclick = () => clearSpatialNoiseProbes();

  // 100-Component Normalized Hardware Vault & Spec Forge (`ocspec/v1`)
  el("btn-open-vault").onclick = () => openCatalogModal(null, null, "vault");
  el("btn-open-forge").onclick = () => {
    openCatalogModal(null, null, "forge");
    markBuilderEvent("open_forge", true);
  };
  el("btn-catalog-close").onclick = () => closeCatalogModal();
  el("catalog-modal").onclick = (e) => {
    if (e.target === el("catalog-modal")) closeCatalogModal();
  };
  el("catalog-search").addEventListener("input", () => renderCatalogModal());
  el("btn-comp-datasheet").onclick = () => {
    const selId = state.engine?.selected_component();
    const comp = state.circuit?.components?.find((c) => c.id === selId);
    openDatasheetForComponent(comp);
  };
  for (const btn of document.querySelectorAll("#vault-mode-tabs button")) {
    btn.onclick = () => switchVaultTab(btn.dataset.vaultTab);
  }
  for (const btn of document.querySelectorAll("#forge-input-tabs button")) {
    btn.onclick = () => switchForgeMode(btn.dataset.forgeMode);
  }
  el("btn-forge-autoprocess").onclick = () => {
    runDatasheetAutoIngest();
    markBuilderEvent("forge_ingest", true);
  };
  el("forge-spec-editor").addEventListener("input", () => validateForgeEditorLive());
  el("btn-forge-to-yaml").onclick = () => {
    if (state.forgeResult?.yaml) {
      el("forge-spec-editor").value = state.forgeResult.yaml;
      switchForgeMode("yaml", false);
      validateForgeEditorLive();
    }
  };
  el("btn-forge-to-json").onclick = () => {
    if (state.forgeResult?.json) {
      el("forge-spec-editor").value = state.forgeResult.json;
      switchForgeMode("json", false);
      validateForgeEditorLive();
    }
  };
  el("input-forge-file").onchange = async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    e.target.value = "";
    const low = file.name.toLowerCase();
    if (low.endsWith(".ocspec.yaml") || low.endsWith(".ocspec.json") || (text.includes("ocspec") && text.includes("ratings"))) {
      el("forge-spec-editor").value = text;
      switchForgeMode(text.trim().startsWith("{") ? "json" : "yaml", false);
      validateForgeEditorLive();
      setWhisper(`Loaded ${file.name} into Spec Forge`);
    } else {
      el("forge-raw-input").value = text;
      switchForgeMode("ingest", false);
      runDatasheetAutoIngest();
      setWhisper(`Auto-processed ${file.name} into OpenCircuit spec`);
    }
  };
  el("btn-forge-render").onclick = () => commitForgeSpec(true);
  el("btn-forge-save").onclick = () => commitForgeSpec(false);
  el("btn-forge-dl-yaml").onclick = () => {
    if (!state.forgeResult?.yaml || !state.forgeResult?.spec) return;
    downloadText(`${state.forgeResult.spec.part_id}.ocspec.yaml`, state.forgeResult.yaml, "text/yaml");
    setWhisper(`Exported ${state.forgeResult.spec.part_id}.ocspec.yaml`);
  };
  el("btn-forge-dl-json").onclick = () => {
    if (!state.forgeResult?.json || !state.forgeResult?.spec) return;
    downloadText(`${state.forgeResult.spec.part_id}.ocspec.json`, state.forgeResult.json, "application/json");
    setWhisper(`Exported ${state.forgeResult.spec.part_id}.ocspec.json`);
  };

  const applySimSpeed = (val) => {
    state.speed = Math.max(0.05, Math.min(4.0, val));
    el("pop-speed-slider").value = String(state.speed);
    el("pop-speed-val").textContent = `${state.speed.toFixed(2)}×`;
    document.querySelectorAll("#speed-presets button").forEach((b) => {
      b.classList.toggle("active", Math.abs(parseFloat(b.dataset.speed) - state.speed) < 0.03);
    });
    updateFlowBadgeLabel();
  };

  el("pop-speed-slider").oninput = (e) => applySimSpeed(parseFloat(e.target.value));
  for (const b of document.querySelectorAll("#speed-presets button")) {
    b.onclick = () => applySimSpeed(parseFloat(b.dataset.speed));
  }
  el("pop-flow-speed").oninput = (e) => {
    state.flowSpeed = parseFloat(e.target.value);
    el("pop-flow-speed-val").textContent = `${state.flowSpeed.toFixed(1)}×`;
    state.engine.set_render_settings_json(JSON.stringify({ flow_speed: state.flowSpeed }));
  };
  el("pop-flow-density").oninput = (e) => {
    state.flowDensity = parseFloat(e.target.value);
    el("pop-flow-density-val").textContent = `${state.flowDensity.toFixed(1)}×`;
    state.engine.set_render_settings_json(JSON.stringify({ flow_density: state.flowDensity }));
  };
  el("pop-flow-glow").oninput = (e) => {
    state.flowGlow = parseFloat(e.target.value);
    el("pop-flow-glow-val").textContent = state.flowGlow.toFixed(2);
    state.engine.set_render_settings_json(JSON.stringify({ current_flow_intensity: state.flowGlow }));
  };
  el("btn-flow-reset").onclick = () => {
    applySimSpeed(1.0);
    state.flowSpeed = 1.0;
    state.flowDensity = 1.0;
    state.flowGlow = 1.0;
    el("pop-flow-speed").value = "1.0";
    el("pop-flow-speed-val").textContent = "1.0×";
    el("pop-flow-density").value = "1.0";
    el("pop-flow-density-val").textContent = "1.0×";
    el("pop-flow-glow").value = "1.0";
    el("pop-flow-glow-val").textContent = "1.0";
    state.engine.set_render_settings_json(JSON.stringify({ flow_speed: 1.0, flow_density: 1.0, current_flow_intensity: 1.0 }));
  };

  // Floating Figma Bottom Tool Dock
  el("btn-tool-select").onclick = () => {
    setActiveTool("select");
    setWhisper("Probe & Pan mode — drag empty board to pan, drag any part to move, click for DSO");
  };
  el("btn-orbit-mode").onclick = () => {
    const next = state.activeTool === "orbit" ? "select" : "orbit";
    setActiveTool(next);
    setWhisper(next === "orbit" ? "3D Orbit mode — drag smoothly to tilt & swivel camera" : "Probe & Pan mode");
  };
  el("btn-move-mode").onclick = () => {
    const next = state.activeTool === "move" ? "select" : "move";
    setActiveTool(next);
    setWhisper(next === "move" ? "Move mode — drag any component on snap grid" : "Probe & Pan mode");
  };
  el("btn-route-mode").onclick = () => {
    const next = state.activeTool === "route" ? "select" : "route";
    setActiveTool(next);
    setWhisper(
      next === "route"
        ? "Route mode — click pad to start 45° trace · V = drop via · Enter = commit"
        : "Probe & Pan mode",
    );
  };
  el("btn-noise-mode").onclick = () => {
    const next = state.activeTool === "noise" ? "select" : "noise";
    setActiveTool(next);
    setWhisper(
      next === "noise"
        ? "Spatial Noise mode — click anywhere on the board to drop a localized EMI/thermal beacon"
        : "Probe & Pan mode",
    );
  };
  el("btn-measure-mode").onclick = () => {
    const next = state.activeTool === "measure" ? "select" : "measure";
    setActiveTool(next);
    setWhisper(
      next === "measure"
        ? "3D Caliper & ΔV Probe — click any two pads or board coordinates"
        : "Probe / Select mode",
    );
  };
  el("btn-wire-2d").onclick = () => {
    const next = state.activeTool === "wire" ? "select" : "wire";
    setActiveTool(next);
    state.wiringPin = null;
    setWhisper(next === "wire" ? "Pin-to-Pin Wire Mode (3D & 2D) — click source pin then destination pin" : "Probe / Select mode");
  };

  // Floating Zoom HUD Pill (- | 100% | + | Fit)
  el("btn-zoom-in").onclick = () => triggerSmoothZoom(1.45);
  el("btn-zoom-out").onclick = () => triggerSmoothZoom(-1.45);
  el("btn-zoom-pct").onclick = () => fitViewportToBoard();
  el("btn-zoom-fit").onclick = () => fitViewportToBoard();

  // Live Engine Performance Profiler HUD Controls
  el("btn-perf-toggle").onclick = () => togglePerfHud();
  el("btn-perf-close").onclick = () => togglePerfHud(false);
  el("btn-perf-reset").onclick = () => {
    state.engine?.reset_perf_profiler();
    state.jsFrameCount = 0;
    state.jsFrameIdx = 0;
    state.rafDeltaCount = 0;
    state.rafDeltaIdx = 0;
    state.perfLeakSummary = "";
    renderPerfHud();
    setWhisper("Reset profiler counters");
  };
  el("btn-perf-leak")?.addEventListener("click", () => runBrowserLeakAndPerfAudit());
  el("btn-perf-trace").onclick = () => {
    if (!state.engine) return;
    const json = state.engine.export_chrome_trace_json();
    downloadText(`${state.circuit?.id || "opencircuit"}_perfetto_trace.json`, json, "application/json");
    setWhisper("Exported Perfetto / Chrome Trace (.json — open in ui.perfetto.dev)");
  };

  // Characteristic / FFT Spectrum toggle inside Component DSO
  for (const btn of document.querySelectorAll("#char-mode-group button")) {
    btn.onclick = () => {
      document.querySelectorAll("#char-mode-group button").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.charMode = btn.dataset.char;
    };
  }

  // FEM Thermal / PDN Field & 3-Mode RF/SI Bench (S11/S21, TDR, Eye Diagram)
  for (const btn of document.querySelectorAll("#fem-mode-group button")) {
    btn.onclick = () => {
      document.querySelectorAll("#fem-mode-group button").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.femMode = btn.dataset.fem;
      drawFemFieldCanvas();
    };
  }
  for (const btn of document.querySelectorAll("#rf-mode-group button")) {
    btn.onclick = () => {
      document.querySelectorAll("#rf-mode-group button").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.rfMode = btn.dataset.rf;
      drawRfSiCanvas();
    };
  }
  el("sparam-net-select").onchange = () => refreshFemAndSparam();

  // 3D Mechanical Enclosure Fit Controls (synced with Left Sidebar eye toggle)
  const updateEnclosure = (overrideEnabled = null) => {
    const enabled = overrideEnabled !== null ? overrideEnabled : el("chk-enclosure").checked;
    el("chk-enclosure").checked = enabled;
    state.layers.enc = enabled;
    syncLayerEye("enc");
    const ceiling = parseFloat(el("rng-enc-ceiling").value) || 18.0;
    el("enc-ceiling-val").textContent = `${ceiling.toFixed(1)}mm`;
    const bw = (state.circuit?.board?.width_mm || 96) + 6;
    const bh = (state.circuit?.board?.height_mm || 64) + 6;
    const spec = {
      enabled,
      inner_width_mm: bw,
      inner_height_mm: bh,
      inner_ceiling_mm: ceiling,
      wall_thickness_mm: 2.2,
      standoff_mm: 3.0,
    };
    const rep = JSON.parse(state.engine.set_enclosure_spec_json(JSON.stringify(spec)));
    renderEnclosureFitPanel(rep);
  };
  el("chk-enclosure").onchange = () => updateEnclosure();
  el("rng-enc-ceiling").oninput = () => updateEnclosure();

  // Figma Left Sidebar PCB Layer Eye Toggles
  const toggleLayerVisibility = (key) => {
    const next = !state.layers[key];
    state.layers[key] = next;
    syncLayerEye(key);
    if (key === "top") state.engine.set_render_settings_json(JSON.stringify({ show_top_copper: next }));
    else if (key === "inner1") state.engine.set_render_settings_json(JSON.stringify({ show_inner1_copper: next }));
    else if (key === "inner2") state.engine.set_render_settings_json(JSON.stringify({ show_inner2_copper: next }));
    else if (key === "bot") state.engine.set_render_settings_json(JSON.stringify({ show_bottom_copper: next }));
    if (key === "top" || key === "inner1" || key === "inner2" || key === "bot") renderSchematicSvg();
    else if (key === "comp") state.engine.set_render_settings_json(JSON.stringify({ show_components: next }));
    else if (key === "flow") state.engine.set_render_settings_json(JSON.stringify({ show_current_flow: next }));
    else if (key === "pour") {
      state.circuit = JSON.parse(state.engine.set_gnd_copper_pour(next));
      refreshEngineeringReports();
      refreshFemAndSparam();
      setWhisper(next ? "Enabled GND Polygon Copper Pour + Thermal Reliefs" : "Removed GND Copper Pour");
    } else if (key === "enc") {
      updateEnclosure(next);
      setWhisper(next ? "3D Mechanical Enclosure Cage enabled" : "3D Enclosure Cage hidden");
    } else if (key === "labels") {
      state.showAllLabels = next;
      if (!next) el("labels-overlay").innerHTML = "";
    } else if (key === "ratsnest") {
      state.engine.set_render_settings_json(JSON.stringify({ show_ratsnest: next }));
      setWhisper(next ? "Altium 3D Ratsnest Airwires enabled" : "Ratsnest Airwires hidden");
    } else if (key === "courtyards") {
      state.engine.set_render_settings_json(JSON.stringify({ show_courtyards: next }));
      setWhisper(next ? "3D Courtyard Collision Outlines enabled (Green=Clear · Red=Collision)" : "Courtyard Outlines hidden");
    } else if (key === "hm_thermal") {
      if (next && state.layers.hm_pdn) {
        state.layers.hm_pdn = false;
        syncLayerEye("hm_pdn");
      }
      state.engine.set_render_settings_json(JSON.stringify({ surface_heatmap_mode: next ? "thermal" : "" }));
      setWhisper(next ? "3D Surface Thermal Plume Field projected onto PCB" : "3D Surface Thermal Field hidden");
    } else if (key === "hm_pdn") {
      if (next && state.layers.hm_thermal) {
        state.layers.hm_thermal = false;
        syncLayerEye("hm_thermal");
      }
      state.engine.set_render_settings_json(JSON.stringify({ surface_heatmap_mode: next ? "pdn" : "" }));
      setWhisper(next ? "3D Surface PDN Current / IR-Drop Field projected onto PCB" : "3D Surface PDN Field hidden");
    }
  };
  state.toggleLayerVisibility = toggleLayerVisibility;

  for (const row of document.querySelectorAll(".layer-row[data-layer-toggle]")) {
    row.onclick = () => toggleLayerVisibility(row.dataset.layerToggle);
  }

  // Hardware ECO Baseline / Revert
  el("btn-eco-baseline").onclick = () => {
    state.engine.set_eco_baseline();
    renderEcoDiffPanel();
    setWhisper("Updated Hardware ECO baseline snapshot");
  };
  el("btn-eco-revert").onclick = () => {
    state.circuit = JSON.parse(state.engine.revert_to_eco_baseline_json());
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSpatialProbesList();
    renderOutliner();
    renderSchematicSvg();
    setWhisper("Reverted board to ECO baseline");
  };

  // Live Collaborative Hardware Room (SSE via Connect-Go Gateway)
  el("btn-collab-join").onclick = () => {
    if (state.collabSource) {
      state.collabSource.close();
      state.collabSource = null;
      el("btn-collab-join").textContent = "Join";
      el("server-status").textContent = "Disconnected from collab room";
      return;
    }
    const baseUrl = el("server-url").value.trim().replace(/\/$/, "");
    const room = el("collab-room-input").value.trim() || "lab-bench-01";
    try {
      const es = new EventSource(`${baseUrl}/collab/stream?room=${encodeURIComponent(room)}&client_id=${state.collabClientId}`);
      state.collabSource = es;
      el("btn-collab-join").textContent = "Leave";
      el("server-status").textContent = `Connecting to room '${room}'…`;
      es.onmessage = (evt) => {
        const msg = JSON.parse(evt.data);
        if (msg.event_type === "connected") {
          el("server-status").textContent = `Collab room '${msg.room}' live (${msg.peers} peer${msg.peers === 1 ? "" : "s"})`;
        } else if (msg.client_id !== state.collabClientId && msg.yaml_src) {
          state.engine.compile_yaml(msg.yaml_src);
          refreshCircuitState(true);
          setWhisper(`Synced update from ${msg.client_id} in '${msg.room}'`);
        }
      };
      es.onerror = () => {
        el("server-status").textContent = `Collab offline (restart Connect-Go server for SSE)`;
      };
    } catch (err) {
      el("server-status").textContent = `Collab error: ${err}`;
    }
  };
  el("btn-collab-push").onclick = async () => {
    const baseUrl = el("server-url").value.trim().replace(/\/$/, "");
    const room = el("collab-room-input").value.trim() || "lab-bench-01";
    try {
      const resp = await fetch(`${baseUrl}/collab/broadcast`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          room,
          client_id: state.collabClientId,
          user_name: "Engineer",
          event_type: "sync",
          yaml_src: state.engine.export_yaml(),
        }),
      });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      const data = await resp.json();
      el("server-status").textContent = `Broadcast to '${room}' (${data.delivered} peer${data.delivered === 1 ? "" : "s"})`;
      setWhisper(`Broadcast live circuit to room '${room}'`);
    } catch {
      el("server-status").textContent = `Gateway offline — local WASM active`;
    }
  };

  // 1-Click Manufacturing Fab .ZIP, IPC-2581 .XML, STEP AP214 .STP & 3D .OBJ Exports
  el("btn-export-fab-zip").onclick = () => {
    const bytes = state.engine.export_fab_zip_bytes();
    const blob = new Blob([bytes], { type: "application/zip" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = `${state.circuit.id}_fab_gerbers.zip`;
    a.click();
    URL.revokeObjectURL(a.href);
    setWhisper(`Exported ${state.circuit.id}_fab_gerbers.zip (9 CAM files)`);
  };
  el("btn-export-ipc2581").onclick = () => {
    downloadText(`${state.circuit.id}_ipc2581.xml`, state.engine.export_ipc2581_xml(), "application/xml");
  };
  el("btn-export-step").onclick = () => {
    downloadText(`${state.circuit.id}_ap214.step`, state.engine.export_board_step_ap214(), "application/step");
  };
  el("btn-export-obj").onclick = () => {
    downloadText(`${state.circuit.id}_3d.obj`, state.engine.export_board_obj(), "text/plain");
  };
  el("btn-export-png").onclick = () => {
    state.pendingPngExport = true;
  };
  if (el("btn-copy-yaml")) {
    el("btn-copy-yaml").onclick = async () => {
    const yaml = state.engine.export_yaml();
    try {
      await navigator.clipboard.writeText(yaml);
      setWhisper(`Copied ${state.circuit.id}.oc.yaml to clipboard`);
    } catch {
      downloadText(`${state.circuit.id}.oc.yaml`, yaml, "text/yaml");
    }
    };
  }

  // KiCad 6/7/8/9 (.kicad_pcb & .kicad_sch), Altium ASCII & SPICE .SUBCKT Importers
  const loadImportedCad = (src, forceAltium = false) => {
    try {
      const trimmed = src.trimStart();
      const isAltium = forceAltium || src.includes("|RECORD=");
      const isKicadSch = !isAltium && trimmed.startsWith("(kicad_sch");
      const isSpiceSubckt = !isAltium && !isKicadSch && /\.SUBCKT\b/i.test(src);
      let kindLabel = "KiCad PCB";
      if (isAltium) {
        state.engine.import_altium_ascii_str(src);
        kindLabel = "Altium ASCII";
      } else if (isKicadSch) {
        state.engine.import_kicad_sch_str(src);
        kindLabel = "KiCad Schematic";
      } else if (isSpiceSubckt) {
        state.engine.import_spice_subckt_json(src);
        kindLabel = "SPICE .SUBCKT";
      } else {
        state.engine.import_kicad_pcb_str(src);
      }
      closeComponentDso(false);
      refreshCircuitState(true);
      registerCurrentEngineCircuitInActiveProject();
      setWhisper(`Imported ${kindLabel} into project: ${state.circuit.name} (${state.circuit.components.length} parts)`);
    } catch (err) {
      setWhisper(`CAD import error: ${err}`);
    }
  };
  el("btn-kicad-sample").onclick = () => loadImportedCad(state.engine.sample_kicad_pcb_str(), false);
  el("btn-altium-sample").onclick = () => loadImportedCad(state.engine.sample_altium_ascii_str(), true);
  el("input-kicad-file").onchange = async (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    const low = file.name.toLowerCase();
    closeNewCircuitModal();
    if (low.endsWith(".yaml") || low.endsWith(".yml")) {
      try {
        const res = JSON.parse(state.engine.compile_yaml(text));
        state.activePresetId = null;
        closeComponentDso(false);
        refreshCircuitState(true);
        registerCurrentEngineCircuitInActiveProject(state.circuit?.name || file.name.replace(/\.(oc\.)?ya?ml$/i, ""));
        setWhisper(`Imported ${file.name} into project (${res.diagnostics.length} notice)`);
      } catch (err) {
        setWhisper(`YAML load error: ${err}`);
      }
    } else {
      loadImportedCad(text, low.endsWith(".pcbdoc"));
    }
    e.target.value = "";
  };

  // CH3 Reference Net Comparison Selector inside DSO
  el("dso-ref-net").onchange = (e) => {
    state.dsoRefNet = e.target.value;
    el("ch3-tag").classList.toggle("hidden", !state.dsoRefNet);
    if (state.dsoRefNet) el("ch3-tag").textContent = `CH3 ${state.dsoRefNet}`;
  };

  // 3D Layer Stackup Explode & Net Highlight Clear
  const setExplode = (v) => {
    state.layerExplode = Math.max(0, Math.min(1, v));
    el("rng-explode").value = String(state.layerExplode);
    el("explode-val").textContent = `${Math.round(state.layerExplode * 100)}%`;
    el("btn-toggle-explode").textContent = state.layerExplode > 0.1 ? "Flatten" : "Explode";
    el("btn-toggle-explode").classList.toggle("active", state.layerExplode > 0.1);
    state.engine.set_render_settings_json(JSON.stringify({ layer_explode: state.layerExplode }));
  };
  state.setExplode = setExplode;
  el("rng-explode").oninput = (e) => setExplode(parseFloat(e.target.value));
  el("btn-toggle-explode").onclick = () => setExplode(state.layerExplode > 0.1 ? 0.0 : 0.85);
  el("btn-clear-net-hl").onclick = () => {
    state.highlightedNet = null;
    state.engine.set_render_settings_json(JSON.stringify({ highlighted_net: "" }));
    renderNetTree();
    renderStackupAndNetsPanel();
  };

  // Project-Centric Core Workspace Controls, Studio Hub, Snapshots & Builder Story Rail
  el("btn-project-switcher")?.addEventListener("click", () => openProjectHubModal());
  el("btn-open-hub")?.addEventListener("click", () => openProjectHubModal());
  el("btn-open-story-hub")?.addEventListener("click", () => openProjectHubModal());
  el("btn-save-status")?.addEventListener("click", () => saveCurrentProject());
  el("circuit-title")?.addEventListener("dblclick", () => renameActiveCircuitInline());
  el("project-select")?.addEventListener("change", (e) => switchToProject(e.target.value));
  el("btn-open-new-project")?.addEventListener("click", () => openNewProjectModal("blank"));
  el("btn-open-new-circuit")?.addEventListener("click", () => openNewCircuitModal("blank"));
  el("btn-proj-save")?.addEventListener("click", () => saveCurrentProject());
  el("btn-proj-rename")?.addEventListener("click", () => renameActiveProject());
  el("btn-proj-seed-lib")?.addEventListener("click", () => seedDefaultLibraryIntoActiveProject());
  el("btn-proj-export-json")?.addEventListener("click", () => exportActiveProjectJson());
  el("btn-proj-import-json")?.addEventListener("click", () => el("input-import-project")?.click());
  el("input-import-project")?.addEventListener("change", (e) => {
    const f = e.target.files?.[0];
    if (f) importProjectJsonFile(f);
    e.target.value = "";
  });
  el("btn-save-snapshot")?.addEventListener("click", () => {
    const entry = getActiveCircuitEntry();
    const defLbl = `Rev ${(entry?.snapshots?.length || 0) + 1}.0`;
    const lbl = window.prompt("Revision snapshot label:", defLbl);
    if (lbl !== null) saveCircuitSnapshot(lbl || defLbl);
  });
  el("btn-proj-delete")?.addEventListener("click", () => deleteActiveProject());
  el("btn-quick-new-pcb")?.addEventListener("click", () => createNewBoard("pcb"));
  el("btn-quick-new-bb")?.addEventListener("click", () => createNewBoard("breadboard"));
  el("btn-quick-open-file")?.addEventListener("click", () => el("input-kicad-file")?.click());

  // Studio Project Hub Modal & Disk vs Cloud Storage Drawer bindings
  el("btn-hub-close")?.addEventListener("click", closeProjectHubModal);
  el("btn-hub-new-project")?.addEventListener("click", () => {
    closeProjectHubModal();
    openNewProjectModal("blank");
  });
  el("btn-hub-import")?.addEventListener("click", () => el("input-import-project")?.click());
  el("hub-proj-search")?.addEventListener("input", renderProjectHubModal);
  el("project-hub-modal")?.addEventListener("click", (e) => {
    if (e.target === el("project-hub-modal")) closeProjectHubModal();
  });
  el("hub-storage-pill")?.addEventListener("click", () => {
    const drawer = el("hub-storage-drawer");
    if (!drawer) return;
    const opening = drawer.classList.contains("hidden");
    drawer.classList.toggle("hidden", !opening);
    if (opening) {
      syncStorageDrawerInputs(null);
      updateSaveStatusUi();
    }
  });
  for (const btn of document.querySelectorAll("#hub-storage-mode-group [data-storage-mode]")) {
    btn.addEventListener("click", () => syncStorageDrawerInputs(btn.dataset.storageMode));
  }
  el("btn-storage-apply")?.addEventListener("click", async () => {
    const activeBtn = document.querySelector("#hub-storage-mode-group [data-storage-mode].active");
    const mode = activeBtn?.dataset.storageMode || "disk";
    const nextCfg = {
      mode,
      cloudUrl: (el("cloud-url-input")?.value || "").trim(),
      cloudNamespace: (el("cloud-ns-input")?.value || "default").trim() || "default",
      cloudToken: (el("cloud-token-input")?.value || "").trim(),
      cloudViaGateway: Boolean(el("cloud-via-gw-chk")?.checked),
    };
    const msgEl = el("hub-storage-status-msg");
    if (mode === "cloud" && !nextCfg.cloudUrl) {
      if (msgEl) setTextFast(msgEl, "Enter a Cloud API Base URL before connecting.");
      el("cloud-url-input")?.focus();
      return;
    }
    if (msgEl) setTextFast(msgEl, `Switching storage provider to ${mode}…`);
    try {
      await StorageManager.setConfig(nextCfg);
      renderProjectHubModal();
      setWhisper(`Storage backend switched to ${mode.toUpperCase()}`);
    } catch (err) {
      if (msgEl) setTextFast(msgEl, `Provider switch failed: ${err.message || err}`);
    }
  });
  el("btn-storage-sync")?.addEventListener("click", async () => {
    const msgEl = el("hub-storage-status-msg");
    if (msgEl) setTextFast(msgEl, "Syncing workspace…");
    syncActiveCircuitIntoProject(true);
    await StorageManager.syncNow();
    renderProjectHubModal();
    setWhisper(`Workspace synced (${state.storageMode})`);
  });

  // Floating Collapsible Builder Story Rail bindings
  el("btn-story-expand")?.addEventListener("click", () => {
    state.storyHudExpanded = !state.storyHudExpanded;
    renderBuilderStoryUi();
  });
  el("btn-story-dismiss")?.addEventListener("click", () => {
    state.storyHudExpanded = false;
    renderBuilderStoryUi();
  });
  el("btn-story-switch")?.addEventListener("click", () => openProjectHubModal());
  el("btn-story-snapshot")?.addEventListener("click", () => saveCircuitSnapshot());

  // New Project Dialog bindings
  for (const btn of document.querySelectorAll("#new-proj-init-group [data-proj-init]")) {
    btn.onclick = () => {
      state.newProjInitMode = btn.dataset.projInit;
      syncNewProjectModalUi();
    };
  }
  el("btn-new-proj-close")?.addEventListener("click", closeNewProjectModal);
  el("btn-new-proj-cancel")?.addEventListener("click", closeNewProjectModal);
  el("new-project-modal")?.addEventListener("click", (e) => {
    if (e.target === el("new-project-modal")) closeNewProjectModal();
  });
  el("btn-new-proj-submit")?.addEventListener("click", () => {
    createProject({
      name: el("new-proj-name")?.value,
      description: el("new-proj-desc")?.value,
      initMode: state.newProjInitMode,
      firstCircuitName: el("new-proj-first-circuit")?.value,
      style: el("new-proj-style")?.value || "pcb",
    });
    closeNewProjectModal();
  });

  // Bootstrap New Circuit Dialog bindings
  for (const btn of document.querySelectorAll("#new-circuit-source-group [data-csrc]")) {
    btn.onclick = () => {
      state.newCircuitSource = btn.dataset.csrc;
      syncNewCircuitModalUi();
    };
  }
  el("new-circuit-tpl-search")?.addEventListener("input", renderBootstrapTemplateList);
  el("btn-new-circuit-browse-file")?.addEventListener("click", () => el("input-kicad-file")?.click());
  el("btn-new-circuit-close")?.addEventListener("click", closeNewCircuitModal);
  el("btn-new-circuit-cancel")?.addEventListener("click", closeNewCircuitModal);
  el("new-circuit-modal")?.addEventListener("click", (e) => {
    if (e.target === el("new-circuit-modal")) closeNewCircuitModal();
  });
  el("btn-new-circuit-submit")?.addEventListener("click", () => {
    bootstrapCircuitInActiveProject({
      name: el("new-circuit-name")?.value,
      source: state.newCircuitSource,
      style: el("new-circuit-style")?.value || "pcb",
      widthMm: el("new-circuit-w")?.value,
      heightMm: el("new-circuit-h")?.value,
      templateId: state.newCircuitTemplateId,
    });
    closeNewCircuitModal();
  });

  // Unified Right Board Inspector Tabs & Quick DRC jump
  el("btn-quick-drc").onclick = () => openBoardInspectorTab("drc");
  for (const tab of document.querySelectorAll("#tools-tabs .panel-tab")) {
    tab.onclick = () => switchToolTab(tab.dataset.tool);
  }

  // Play / Pause SVG toggle
  el("btn-play").onclick = () => {
    state.running = !state.running;
    el("icon-play-svg").innerHTML = state.running
      ? `<line x1="5.5" y1="3.5" x2="5.5" y2="12.5"/><line x1="10.5" y1="3.5" x2="10.5" y2="12.5"/>`
      : `<polygon points="4.5,3 12.5,8 4.5,13" fill="currentColor" stroke="none"/>`;
  };

  el("btn-step").onclick = () => {
    const frame = JSON.parse(state.engine.step_once(0.004));
    ingestFrame(frame);
    renderSchematicSvg();
  };

  el("btn-reset").onclick = () => {
    state.engine.reset_simulation();
    state.compHistory.clear();
    state.netHistory.clear();
    const warm = JSON.parse(state.engine.warmup_history_json(60, 0.004));
    for (const f of warm) ingestFrame(f);
    refreshEngineeringReports();
    setWhisper("Simulation reset");
  };

  // Render Modes (with light/dark surface tone switching)
  for (const btn of document.querySelectorAll("#render-mode-group .mode-btn")) {
    btn.onclick = () => {
      document.querySelectorAll("#render-mode-group .mode-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.activeRenderMode = btn.dataset.mode;
      document.body.dataset.canvasTone = DARK_MODES.has(state.activeRenderMode) ? "dark" : "light";
      state.engine.set_render_settings_json(JSON.stringify({ mode: state.activeRenderMode }));
    };
  }

  // View Switch (3D / 2D / Split)
  for (const btn of document.querySelectorAll("#view-tab-group .view-btn")) {
    btn.onclick = () => {
      document.querySelectorAll("#view-tab-group .view-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.activeView = btn.dataset.view;
      el("viewport-area").dataset.layout = state.activeView;
      requestAnimationFrame(() => {
        syncCanvasSize(canvas);
        renderSchematicSvg();
        updateZoomHud(true);
      });
    };
  }

  for (const btn of document.querySelectorAll("[data-cam]")) {
    btn.onclick = () => state.engine.set_camera_preset(btn.dataset.cam);
  }

  // Lab-Grade DSO Trigger, Single-Shot Capture, Persistence & Export Controls
  el("btn-dso-close").onclick = () => closeComponentDso(true);

  const armSingleCapture = () => {
    state.dsoHeld = false;
    state.dsoHeldSamples = null;
    state.dsoCapturedWindow = null;
    state.dsoSingleArmed = true;
    state.dsoArmedAtS = state.lastFrame?.time_s ?? 0;
    el("btn-dso-hold").classList.remove("held");
    el("btn-dso-hold").textContent = "Hold";
    el("btn-dso-arm")?.classList.add("armed");
    setWhisper(`DSO Trigger ARMED (${state.dsoTrigSlope}) — waiting for edge crossing…`);
  };

  for (const btn of document.querySelectorAll("#dso-acq-group button")) {
    btn.onclick = () => {
      document.querySelectorAll("#dso-acq-group button").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.dsoAcqMode = btn.dataset.acq;
      state.dsoCapturedWindow = null;
      if (state.dsoAcqMode === "single") {
        armSingleCapture();
      } else {
        state.dsoSingleArmed = false;
        el("btn-dso-arm")?.classList.remove("armed");
      }
    };
  }

  for (const btn of document.querySelectorAll("#dso-slope-group button")) {
    btn.onclick = () => {
      document.querySelectorAll("#dso-slope-group button").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      state.dsoTrigSlope = btn.dataset.slope;
      if (state.dsoAcqMode === "single" && !state.dsoCapturedWindow) armSingleCapture();
    };
  }

  el("dso-trig-level").oninput = (e) => {
    state.dsoTrigLevel = parseFloat(e.target.value);
    el("dso-trig-lvl-val").textContent = `${state.dsoTrigLevel.toFixed(2)}V`;
  };

  el("btn-dso-trig-50").onclick = () => {
    const sel = state.engine.selected_component();
    const samples = sel ? getCompSamplesView(sel).slice(-state.dsoWindowLen) : [];
    const st = computeDsoStats(samples);
    state.dsoTrigLevel = Number(st.trigLevel.toFixed(2));
    const sl = el("dso-trig-level");
    if (sl) {
      sl.min = String(Math.floor(Math.min(-2, st.vMin - 1)));
      sl.max = String(Math.ceil(Math.max(14, st.vMax + 2)));
      sl.value = String(state.dsoTrigLevel);
    }
    el("dso-trig-lvl-val").textContent = `${state.dsoTrigLevel.toFixed(2)}V`;
    setWhisper(`Trigger level centered at 50% (${state.dsoTrigLevel.toFixed(2)}V)`);
  };

  el("btn-dso-arm").onclick = () => {
    document.querySelectorAll("#dso-acq-group button").forEach((b) => {
      b.classList.toggle("active", b.dataset.acq === "single");
    });
    state.dsoAcqMode = "single";
    armSingleCapture();
  };

  el("btn-dso-force").onclick = () => {
    const sel = state.engine.selected_component();
    const samples = sel ? cloneCompSamples(sel, state.dsoWindowLen) : [];
    if (samples.length >= 2) {
      state.dsoCapturedWindow = samples;
      state.dsoSingleArmed = false;
      el("btn-dso-arm")?.classList.remove("armed");
      setWhisper(`Forced DSO capture (${samples.length} samples locked)`);
    }
  };

  el("btn-dso-persist").onclick = () => {
    state.prefs.dsoPersist = !state.prefs.dsoPersist;
    if (!state.prefs.dsoPersist) state.dsoPersistTrails = [];
    saveStudioPrefs();
    syncStudioPrefsUi();
  };

  el("dso-timebase").onchange = (e) => {
    state.dsoWindowLen = Number(e.target.value);
    state.dsoPersistTrails = [];
  };

  el("btn-dso-hold").onclick = () => {
    state.dsoHeld = !state.dsoHeld;
    const sel = state.engine.selected_component();
    state.dsoHeldSamples = state.dsoHeld && sel ? cloneCompSamples(sel, MAX_COMP_SAMPLES) : null;
    if (!state.dsoHeld) state.dsoCapturedWindow = null;
    el("btn-dso-hold").classList.toggle("held", state.dsoHeld);
    el("btn-dso-hold").textContent = state.dsoHeld ? "Held" : "Hold";
  };

  el("btn-dso-csv").onclick = () => {
    const sel = state.engine.selected_component() || "probe";
    const rows = state.dsoLastWindowSamples || [];
    if (rows.length === 0) {
      setWhisper("No DSO samples captured yet");
      return;
    }
    const csv = ["time_s,voltage_v,current_ma,power_mw,temp_c"]
      .concat(rows.map((s) => `${s.t.toFixed(6)},${s.v.toFixed(5)},${s.iMa.toFixed(4)},${s.pMw.toFixed(4)},${s.tempC.toFixed(2)}`))
      .join("\n");
    downloadText(`${state.circuit?.id || "opencircuit"}_${sel}_dso.csv`, csv, "text/csv");
    setWhisper(`Exported ${rows.length} DSO samples (${sel}_dso.csv)`);
  };

  el("btn-comp-dup").onclick = () => {
    const sel = state.engine.selected_component();
    if (!sel) return;
    const res = JSON.parse(state.engine.duplicate_component_json(sel));
    state.circuit = res.circuit;
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSpatialProbesList();
    renderOutliner();
    renderNetTree();
    renderSwitchBench();
    renderSchematicSvg();
    openComponentDso(res.new_id);
    setWhisper(`Duplicated ${sel} → ${res.new_id}`);
  };

  el("btn-comp-rotate").onclick = () => {
    const sel = state.engine.selected_component();
    if (!sel) return;
    const comp = state.circuit.components.find((c) => c.id === sel);
    if (!comp) return;
    applyComponentPatch(sel, { rotation_deg: (comp.rotation_deg + 90) % 360 });
  };

  // Interactive DSO Sample Scrubber & Delta Measurement Cursor
  const dsoCanvas = el("dso-canvas");
  dsoCanvas.addEventListener("pointermove", (e) => {
    const rect = dsoCanvas.getBoundingClientRect();
    state.dsoCursorU = (e.clientX - rect.left) / Math.max(1, rect.width);
  });
  dsoCanvas.addEventListener("pointerdown", (e) => {
    const rect = dsoCanvas.getBoundingClientRect();
    state.dsoDragStartU = (e.clientX - rect.left) / Math.max(1, rect.width);
  });
  dsoCanvas.addEventListener("pointerup", () => {
    state.dsoDragStartU = null;
  });
  dsoCanvas.addEventListener("pointerleave", () => {
    state.dsoCursorU = null;
    state.dsoDragStartU = null;
    el("dso-cursor-readout").classList.add("hidden");
  });

  // Placement Optimizer & Scramble
  const runOptimize = () => {
    const strat = el("opt-strategy").value;
    const m = JSON.parse(state.engine.optimize_placement_json(strat));
    state.circuit = JSON.parse(state.engine.get_circuit_json());
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    const sign = m.wirelength_reduction_pct >= 0 ? "-" : "+";
    const pct = Math.abs(m.wirelength_reduction_pct).toFixed(1);
    el("layout-metrics-card").innerHTML = `
      <strong>${strat.replace("_", " ")}</strong><br/>
      HPWL: ${m.wirelength_before_mm.toFixed(0)} → ${m.wirelength_after_mm.toFixed(0)}mm (${sign}${pct}%)<br/>
      Overlaps: ${m.overlaps_before} → ${m.overlaps_after} · Copper: ${m.total_trace_length_mm.toFixed(0)}mm · ${m.via_count} vias
    `;
    setWhisper(`Optimized (${sign}${pct}% HPWL · ${m.overlaps_after} overlaps)`);
  };

  const runScramble = () => {
    state.scrambleSeed += 7;
    const info = JSON.parse(state.engine.scramble_placement_json(state.scrambleSeed));
    state.circuit = JSON.parse(state.engine.get_circuit_json());
    refreshEngineeringReports();
    renderSchematicSvg();
    el("layout-metrics-card").innerHTML = `
      <strong>Scrambled Layout</strong><br/>
      HPWL: ${info.hpwl_mm.toFixed(0)}mm · Overlaps: ${info.overlaps} · Copper: ${info.trace_length_mm.toFixed(0)}mm
    `;
    setWhisper(`Scrambled (${info.overlaps} overlaps)`);
  };

  el("btn-opt-run").onclick = runOptimize;
  el("btn-quick-optimize").onclick = runOptimize;
  el("btn-opt-scramble").onclick = runScramble;
  el("btn-autoroute").onclick = () => {
    state.engine.autoroute();
    state.circuit = JSON.parse(state.engine.get_circuit_json());
    refreshEngineeringReports();
    renderSchematicSvg();
    setWhisper(`Routed ${state.circuit.traces.length} traces`);
  };

  // High-Speed Routing Controls (Length Tuning Meanders, Differential Pairs, Push-and-Shove)
  el("hs-tune-net").onchange = (e) => {
    const info = state.stackupAnalysis?.nets?.find((n) => n.net_name === e.target.value);
    if (info) el("hs-tune-target").value = String(Math.round(info.total_length_mm + 16));
  };
  el("btn-hs-tune").onclick = () => {
    try {
      const net = el("hs-tune-net").value;
      const target = parseFloat(el("hs-tune-target").value) || 60;
      const rep = JSON.parse(state.engine.tune_net_length_json(net, target));
      state.circuit = JSON.parse(state.engine.get_circuit_json());
      refreshEngineeringReports();
      renderSchematicSvg();
      const box = el("hs-route-metrics");
      box.classList.remove("hidden");
      box.innerHTML = `<strong>Length Tuned · ${rep.net_name}</strong><br/>${rep.length_before_mm.toFixed(1)} → ${rep.length_after_mm.toFixed(1)}mm (+${rep.delay_added_ps.toFixed(0)}ps · ${rep.meanders_added} meanders)`;
      el("hs-route-status").textContent = `+${rep.delay_added_ps.toFixed(0)}ps tuned`;
      setWhisper(`Inserted ${rep.meanders_added} meanders on ${rep.net_name} (${rep.length_after_mm.toFixed(1)}mm)`);
    } catch (err) {
      el("hs-route-status").textContent = String(err);
    }
  };
  el("btn-hs-dp").onclick = () => {
    try {
      const np = el("hs-dp-p").value;
      const nn = el("hs-dp-n").value;
      const z = parseFloat(el("hs-dp-z").value) || 90;
      const rep = JSON.parse(state.engine.route_diff_pair_json(np, nn, z));
      state.circuit = JSON.parse(state.engine.get_circuit_json());
      refreshEngineeringReports();
      renderSchematicSvg();
      const box = el("hs-route-metrics");
      box.classList.remove("hidden");
      box.innerHTML = `<strong>Diff Pair · ${rep.net_p} / ${rep.net_n}</strong><br/>Z_diff: ${rep.coupled_zdiff_ohms.toFixed(1)}Ω (w=${rep.trace_width_mm}mm, gap=${rep.pair_gap_mm}mm)<br/>Skew: ${rep.skew_mm.toFixed(2)}mm (${rep.skew_ps.toFixed(1)}ps)`;
      el("hs-route-status").textContent = `${rep.coupled_zdiff_ohms.toFixed(0)}Ω · ${rep.skew_ps.toFixed(1)}ps skew`;
      setWhisper(`Routed ${rep.coupled_zdiff_ohms.toFixed(0)}Ω diff pair ${rep.net_p}/${rep.net_n}`);
    } catch (err) {
      el("hs-route-status").textContent = String(err);
    }
  };
  el("btn-hs-shove").onclick = () => {
    const rep = JSON.parse(state.engine.shove_clear_traces_json());
    state.circuit = JSON.parse(state.engine.get_circuit_json());
    refreshEngineeringReports();
    renderSchematicSvg();
    el("hs-route-status").textContent = `Shoved ${rep.vertices_nudged} pts`;
    setWhisper(`Push-and-Shove cleared ${rep.conflicts_resolved} obstacle conflicts (${rep.clearance_mm.toFixed(2)}mm rule)`);
  };

  // Design Rules Constraint Matrix Apply
  el("btn-drc-apply").onclick = () => {
    const rules = {
      min_trace_width_mm: parseFloat(el("rule-min-w").value) || 0.15,
      power_net_min_width_mm: parseFloat(el("rule-pwr-w").value) || 0.60,
      min_clearance_mm: parseFloat(el("rule-clr").value) || 0.20,
      min_edge_clearance_mm: parseFloat(el("rule-edge").value) || 1.50,
      min_via_drill_mm: parseFloat(el("rule-drill").value) || 0.30,
      min_annular_ring_mm: parseFloat(el("rule-ring").value) || 0.15,
      check_acid_traps: el("rule-acid").checked,
      check_mask_slivers: el("rule-sliver").checked,
    };
    state.drcReport = JSON.parse(state.engine.set_design_rules_json(JSON.stringify(rules)));
    renderDrcPanel();
    setWhisper(`DRC/DFM updated: ${state.drcReport.error_count}E · ${state.drcReport.warning_count}W`);
  };

  // SPICE .MODEL Vendor Device Importer
  el("btn-spice-apply").onclick = () => {
    try {
      const card = el("spice-model-input").value.trim();
      const target = el("spice-target-comp").value || null;
      const res = JSON.parse(state.engine.apply_spice_model_json(card, target));
      state.circuit = JSON.parse(state.engine.get_circuit_json());
      el("yaml-editor").value = state.engine.export_yaml();
      el("spice-status").textContent = `Applied to ${res.component_id}: ${res.model.summary}`;
      refreshEngineeringReports();
      renderOutliner();
      openComponentDso(res.component_id);
      setWhisper(`SPICE .MODEL applied to ${res.component_id} (${res.model.name})`);
    } catch (err) {
      el("spice-status").textContent = `Error: ${err}`;
    }
  };
  el("btn-spice-sample-subckt")?.addEventListener("click", () => {
    if (!state.engine?.sample_spice_subckt) return;
    el("spice-model-input").value = state.engine.sample_spice_subckt();
    el("spice-status").textContent = "Loaded RC_LPF_STAGE .SUBCKT sample — click Import .SUBCKT";
  });
  el("btn-spice-import-subckt")?.addEventListener("click", () => {
    if (!state.engine?.import_spice_subckt_json) return;
    try {
      const src = el("spice-model-input").value.trim();
      const rep = JSON.parse(state.engine.import_spice_subckt_json(src));
      refreshCircuitState(true);
      el("spice-status").textContent = `Imported .SUBCKT ${rep.name}: ${rep.component_count} parts, ${rep.ports.length} ports`;
      setWhisper(`Imported SPICE .SUBCKT ${rep.name} (${rep.component_count} elements · J_PORT ${rep.ports.join("/")})`);
    } catch (err) {
      el("spice-status").textContent = `SUBCKT Error: ${err}`;
    }
  });

  // Engineering tools controls
  el("btn-drc-refresh").onclick = () => {
    refreshEngineeringReports();
    setWhisper(`DRC: ${state.drcReport.error_count}E · ${state.drcReport.warning_count}W`);
  };

  el("sweep-comp").onchange = (e) => {
    const c = state.circuit.components.find((x) => x.id === e.target.value);
    if (c) {
      const v = Math.max(1, c.params.primary_value);
      el("sweep-start").value = (v * 0.25).toPrecision(3);
      el("sweep-stop").value = (v * 3.0).toPrecision(3);
    }
  };

  el("btn-run-sweep").onclick = () => {
    const cid = el("sweep-comp").value;
    const start = parseFloat(el("sweep-start").value) || 10;
    const stop = parseFloat(el("sweep-stop").value) || 1000;
    state.sweepResult = JSON.parse(state.engine.run_parametric_sweep_json(cid, start, stop, 24));
    drawParametricSweep();
  };

  el("btn-run-mc").onclick = () => {
    state.mcResult = JSON.parse(state.engine.run_monte_carlo_json(25, Math.floor(Math.random() * 10000)));
    renderMonteCarloTable();
  };

  el("btn-export-bom").onclick = () => downloadText(`${state.circuit.id}_bom.csv`, state.engine.export_bom_csv(), "text/csv");
  el("btn-export-ibom")?.addEventListener("click", () => {
    if (!state.engine?.export_interactive_bom_html) return;
    const html = state.engine.export_interactive_bom_html();
    downloadText(`${state.circuit.id}.ibom.html`, html, "text/html");
    setWhisper(`Exported standalone Interactive HTML BOM (${(html.length / 1024).toFixed(1)} KB · offline bench assembly checklist)`);
  });
  el("btn-export-spice").onclick = () => downloadText(`${state.circuit.id}.cir`, state.engine.export_spice_netlist(), "text/plain");
  el("btn-export-spice-subckt")?.addEventListener("click", () => {
    if (!state.engine?.export_spice_subckt) return;
    const subckt = state.engine.export_spice_subckt();
    downloadText(`${state.circuit.id}.subckt.cir`, subckt, "text/plain");
    setWhisper(`Exported hierarchical SPICE .SUBCKT (${(subckt.length / 1024).toFixed(1)} KB)`);
  });
  el("btn-export-kicad-sch")?.addEventListener("click", () => {
    if (!state.engine?.export_kicad_sch) return;
    const sch = state.engine.export_kicad_sch();
    downloadText(`${state.circuit.id}.kicad_sch`, sch, "text/plain");
    setWhisper(`Exported KiCad 8/9 Schematic .kicad_sch (${(sch.length / 1024).toFixed(1)} KB)`);
  });
  el("btn-export-kicad-pcb")?.addEventListener("click", () => {
    if (!state.engine?.export_kicad_pcb) return;
    const pcb = state.engine.export_kicad_pcb();
    downloadText(`${state.circuit.id}.kicad_pcb`, pcb, "text/plain");
    setWhisper(`Exported KiCad 8/9 PCB Layout .kicad_pcb (${(pcb.length / 1024).toFixed(1)} KB)`);
  });
  el("btn-export-schematic-svg")?.addEventListener("click", () => {
    if (!state.engine?.export_schematic_drawing_svg) return;
    const svg = state.engine.export_schematic_drawing_svg();
    downloadText(`${state.circuit.id}.schematic.svg`, svg, "image/svg+xml");
    setWhisper(`Exported ISO-7200 Electrical Schematic Sheet (${(svg.length / 1024).toFixed(1)} KB · IEEE/IEC symbols + net directory)`);
  });
  el("btn-export-assembly-svg")?.addEventListener("click", () => {
    if (!state.engine?.export_assembly_drawing_svg) return;
    const svg = state.engine.export_assembly_drawing_svg();
    downloadText(`${state.circuit.id}.assembly.svg`, svg, "image/svg+xml");
    setWhisper(`Exported ISO-7200 Production Assembly Drawing (${(svg.length / 1024).toFixed(1)} KB · BOM + RFC-8785 title block)`);
  });
  el("btn-export-printpack-pdf")?.addEventListener("click", () => {
    if (!state.engine?.export_print_pack_pdf_bytes) return;
    const bytes = state.engine.export_print_pack_pdf_bytes();
    const blob = new Blob([bytes], { type: "application/pdf" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${state.circuit.id}.printpack.pdf`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    setWhisper(`Exported 3-page ISO-32000 Print Pack .PDF (${(bytes.length / 1024).toFixed(1)} KB · Schematic + Assembly + BOM/Provenance)`);
  });
  el("btn-export-yaml").onclick = () => downloadText(`${state.circuit.id}.oc.yaml`, state.engine.export_yaml(), "text/yaml");
  el("btn-save-project").onclick = () => saveCurrentProject();
  el("btn-open-file-export").onclick = () => el("input-kicad-file")?.click();

  el("btn-yaml-apply").onclick = () => {
    try {
      const rawYaml = el("yaml-editor").value;
      state.lastSourceYaml = rawYaml;
      const res = JSON.parse(state.engine.compile_yaml(rawYaml));
      refreshCircuitState(true);
      syncVariantSelectOptions("");
      el("yaml-status").textContent = res.diagnostics.length === 0 ? "Compiled cleanly" : `${res.diagnostics.length} notice(s)`;
      setWhisper(`Compiled YAML: ${state.circuit.name}`);
    } catch (err) {
      el("yaml-status").textContent = `Error: ${err}`;
    }
  };

  // Shader controls
  const pushRender = (p) => state.engine.set_render_settings_json(JSON.stringify(p));
  el("chk-thermal").onchange = (e) => pushRender({ show_thermal_overlay: e.target.checked });
  el("rng-thermal").oninput = (e) => pushRender({ thermal_blend: parseFloat(e.target.value) });
  el("rng-bloom").oninput = (e) => pushRender({ bloom_intensity: parseFloat(e.target.value) });
  el("rng-exposure").oninput = (e) => pushRender({ exposure: parseFloat(e.target.value) });
  el("chk-grid").onchange = (e) => pushRender({ show_grid: e.target.checked });

  el("btn-sync").onclick = syncWithConnectGateway;

  // 3D Viewport Gestures: 1:1 Board-Plane Drag Pan, Direct Component Drag, Smooth Right/Alt/Orbit Tilt, Noise Spots & Pinch Zoom
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("pointerdown", (e) => {
    hideHoverHud();
    canvas.setPointerCapture(e.pointerId);
    state.panVel = { x: 0, y: 0 };
    state.orbitVel = { x: 0, y: 0 };
    state.activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (state.activePointers.size === 2) {
      const [p1, p2] = [...state.activePointers.values()];
      state.pinchPrev = {
        dist: Math.max(8, Math.hypot(p2.x - p1.x, p2.y - p1.y)),
        midX: (p1.x + p2.x) * 0.5,
        midY: (p1.y + p2.y) * 0.5,
      };
      state.dragging = "pinch";
      state.dragMoved = true;
      return;
    }
    const rect = canvas.getBoundingClientRect();
    const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
    const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
    state.dragMoved = false;
    state.pendingCompDrag = null;
    state.lastPointer = { x: e.clientX, y: e.clientY };
    state.lastUv = { u: uvX, v: uvY };

    // Right-drag, Option/Alt+Left-drag, or dedicated Orbit tool -> smooth 3D orbital tilt/swivel
    if (e.button === 2 || e.altKey || (state.orbitMode && e.button === 0)) {
      if (e.button === 2) {
        state.rightClickOrigin = { x: e.clientX, y: e.clientY, uvX, uvY };
      }
      state.dragging = "orbit";
      return;
    }

    // Altium Shift+Left-Click on 3D canvas component/noise emitter -> toggle multi-selection for Align & Distribute!
    if (e.button === 0 && e.shiftKey) {
      const hit = state.engine.hit_test_component(uvX, uvY);
      if (hit) {
        toggleMultiSelectId(hit);
        return;
      }
    }

    // Spatial Noise Placement tool -> click board to drop localized EMI / thermal probe
    if (state.noiseMode && e.button === 0) {
      state.dragging = "noise_click";
      return;
    }

    // Direct grab-offset component & noise-emitter drag in BOTH Move mode and default Probe/Select mode!
    if ((state.moveMode || state.activeTool === "select") && e.button === 0 && !e.shiftKey) {
      const hit = state.engine.hit_test_component(uvX, uvY);
      if (hit) {
        const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
        const item = state.circuit?.components?.find((c) => c.id === hit) || findNoiseProbe(hit);
        const offsetX = item && pt ? item.position_mm.x - pt.x : 0;
        const offsetY = item && pt ? item.position_mm.y - pt.y : 0;
        state.pendingCompDrag = { id: hit, startX: e.clientX, startY: e.clientY, offsetX, offsetY };
        if (state.moveMode) {
          state.engine.push_undo_checkpoint();
          state.dragging = "move_comp";
          state.draggingCompId = hit;
          const bStyle = state.circuit?.board?.style || "pcb";
          const pitchTxt = bStyle === "breadboard" || bStyle === "perfboard" ? "2.54mm" : "0.5mm";
          setWhisper(`Dragging ${hit} (${pitchTxt} snap grid)…`);
        } else {
          // Promote to component drag only if pointer travels > 4px (otherwise clean click opens DSO!)
          state.dragging = "maybe_comp";
        }
        return;
      }
    }

    // Default empty-canvas Left-drag (or Middle / Shift+drag): silky 1:1 board-plane drag pan!
    state.dragging = "pan";
    canvas.classList.add("is-panning");
  });
  canvas.addEventListener("pointermove", (e) => {
    if (state.activePointers.has(e.pointerId)) {
      state.activePointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
    }
    // Native 2-finger touch / trackpad multi-pointer pinch-zoom & pan
    if (state.activePointers.size === 2 && state.pinchPrev) {
      const [p1, p2] = [...state.activePointers.values()];
      const dist = Math.max(8, Math.hypot(p2.x - p1.x, p2.y - p1.y));
      const midX = (p1.x + p2.x) * 0.5;
      const midY = (p1.y + p2.y) * 0.5;
      const rect = canvas.getBoundingClientRect();
      const uvX = Math.max(0.02, Math.min(0.98, (midX - rect.left) / Math.max(rect.width, 1)));
      const uvY = Math.max(0.02, Math.min(0.98, (midY - rect.top) / Math.max(rect.height, 1)));
      const ratio = dist / state.pinchPrev.dist;
      if (Math.abs(ratio - 1.0) > 0.002) {
        const delta = (Math.log(ratio) / 0.28) * 1.35;
        state.engine.zoom_at(delta, uvX, uvY);
      }
      state.engine.pan(midX - state.pinchPrev.midX, midY - state.pinchPrev.midY);
      state.pinchPrev = { dist, midX, midY };
      updateZoomHud();
      return;
    }
    if (state.measureMode && state.measureSpan && !state.measureSpan.locked && !state.dragging) {
      const rect = canvas.getBoundingClientRect();
      const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
      const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
      const snapped = resolveBoardSnap(uvX, uvY);
      if (snapped) {
        state.measureSpan.b = snapped;
        renderRouteOverlay();
      }
      return;
    }
    if (state.routeMode && state.activeRoute && !state.dragging) {
      const rect = canvas.getBoundingClientRect();
      const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
      const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
      const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
      if (pt) {
        const snapPin = JSON.parse(state.engine.nearest_pin_at_board_mm_json(pt.x, pt.y, 2.8));
        state.activeRoute.cursorPt = snapPin
          ? { x: snapPin.x, y: snapPin.y }
          : { x: Math.round(pt.x * 2) / 2, y: Math.round(pt.y * 2) / 2 };
        renderRouteOverlay();
      }
      return;
    }
    if (!state.dragging || state.dragging === "pinch") {
      update3DHoverHud(e, canvas);
      return;
    }
    const rect = canvas.getBoundingClientRect();
    const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
    const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
    const dx = e.clientX - state.lastPointer.x;
    const dy = e.clientY - state.lastPointer.y;
    if (Math.abs(dx) + Math.abs(dy) > 2) state.dragMoved = true;

    // Promote component click-hold into smooth direct component drag once pointer exceeds 4px
    if (state.dragging === "maybe_comp" && state.pendingCompDrag) {
      const dist = Math.hypot(e.clientX - state.pendingCompDrag.startX, e.clientY - state.pendingCompDrag.startY);
      if (dist > 4) {
        state.engine.push_undo_checkpoint();
        state.dragging = "move_comp";
        state.draggingCompId = state.pendingCompDrag.id;
        state.dragMoved = true;
        const bStyle = state.circuit?.board?.style || "pcb";
        const pitchTxt = bStyle === "breadboard" || bStyle === "perfboard" ? "2.54mm" : "0.5mm";
        setWhisper(`Dragging ${state.draggingCompId} (${pitchTxt} snap grid)…`);
      } else {
        return;
      }
    }

    if (state.dragging === "noise_click") {
      // Allow dragging > 5px in Noise mode to smoothly pan the board without accidentally dropping a spot
      if (Math.abs(dx) + Math.abs(dy) > 5) {
        state.dragging = "pan";
        canvas.classList.add("is-panning");
      } else {
        return;
      }
    }

    if (state.dragging === "move_comp" && state.draggingCompId) {
      const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
      if (pt) {
        const offX = state.pendingCompDrag?.offsetX || 0;
        const offY = state.pendingCompDrag?.offsetY || 0;
        state.circuit = JSON.parse(state.engine.move_component_live(state.draggingCompId, pt.x + offX, pt.y + offY, false));
        const draggedNoise = findNoiseProbe(state.draggingCompId);
        if (draggedNoise) {
          if (el("noise-x")) el("noise-x").value = draggedNoise.position_mm.x.toFixed(1);
          if (el("noise-y")) el("noise-y").value = draggedNoise.position_mm.y.toFixed(1);
          if (el("stage").dataset.inspecting === "true" && state.engine.selected_component() === draggedNoise.id) {
            renderDsoPanel(false);
          }
        }
        renderSchematicSvg();
      }
      state.lastPointer = { x: e.clientX, y: e.clientY };
      state.lastUv = { u: uvX, v: uvY };
      return;
    }
    if (state.dragging === "orbit") {
      state.engine.orbit(dx, dy);
      state.orbitVel = {
        x: state.orbitVel.x * 0.45 + dx * 0.55,
        y: state.orbitVel.y * 0.45 + dy * 0.55,
      };
    } else if (state.dragging === "pan") {
      state.engine.pan_drag(state.lastUv.u, state.lastUv.v, uvX, uvY);
      state.panVel = {
        x: state.panVel.x * 0.45 + dx * 0.55,
        y: state.panVel.y * 0.45 + dy * 0.55,
      };
    }
    state.lastPointer = { x: e.clientX, y: e.clientY };
    state.lastUv = { u: uvX, v: uvY };
  });
  const releaseCanvasPointer = (e) => {
    state.activePointers.delete(e.pointerId);
    if (state.activePointers.size < 2) state.pinchPrev = null;
    canvas.classList.remove("is-panning");
  };
  canvas.addEventListener("pointerleave", () => {
    hideHoverHud();
  });
  canvas.addEventListener("pointercancel", (e) => {
    releaseCanvasPointer(e);
    state.dragging = null;
    state.pendingCompDrag = null;
  });
  canvas.addEventListener("pointerup", (e) => {
    const wasPinch = state.dragging === "pinch";
    const wasMode = state.dragging;
    releaseCanvasPointer(e);
    if (wasPinch) {
      if (state.activePointers.size === 0) state.dragging = null;
      return;
    }
    if (wasMode === "orbit" && e.button === 2 && state.rightClickOrigin) {
      const dist = Math.hypot(e.clientX - state.rightClickOrigin.x, e.clientY - state.rightClickOrigin.y);
      const { uvX, uvY } = state.rightClickOrigin;
      state.rightClickOrigin = null;
      if (dist < 5) {
        const hit = state.engine.hit_test_component(uvX, uvY);
        const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
        openStudioContextMenu(e.clientX, e.clientY, hit || null, pt);
        state.dragging = null;
        return;
      }
    }
    state.rightClickOrigin = null;
    if (wasMode === "noise_click" && !state.dragMoved && e.button === 0) {
      const rect = canvas.getBoundingClientRect();
      const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
      const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
      const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
      if (pt) placeSpatialNoiseAt(pt.x, pt.y);
      state.dragging = null;
      return;
    }
    if (wasMode === "move_comp" && state.draggingCompId) {
      const cid = state.draggingCompId;
      const noiseItem = findNoiseProbe(cid);
      const comp = state.circuit.components.find((c) => c.id === cid);
      if (noiseItem && state.dragMoved) {
        state.circuit = JSON.parse(state.engine.move_component_live(cid, noiseItem.position_mm.x, noiseItem.position_mm.y, true));
        renderOutliner();
        renderSpatialProbesList();
        renderSchematicSvg();
        if (el("stage").dataset.inspecting === "true" && state.engine.selected_component() === cid) {
          renderDsoPanel(false);
        }
        if (state.activeToolTab === "perf" || state.expBaseline) refreshPerformanceLab();
        setWhisper(`Moved noise component ${cid} to (${noiseItem.position_mm.x.toFixed(1)}, ${noiseItem.position_mm.y.toFixed(1)})mm`);
      } else if (comp && state.dragMoved) {
        state.circuit = JSON.parse(state.engine.move_component_live(cid, comp.position_mm.x, comp.position_mm.y, true));
        el("yaml-editor").value = state.engine.export_yaml();
        refreshEngineeringReports();
        renderSchematicSvg();
        setWhisper(`Moved ${cid} to (${comp.position_mm.x.toFixed(1)}, ${comp.position_mm.y.toFixed(1)})mm & rerouted`);
      } else {
        openComponentDso(cid);
      }
      state.draggingCompId = null;
      state.pendingCompDrag = null;
      state.dragging = null;
      return;
    }
    if (wasMode === "maybe_comp" && state.pendingCompDrag) {
      const cid = state.pendingCompDrag.id;
      const hitComp = state.circuit?.components?.find((c) => c.id === cid);
      if (hitComp?.kind === "switch" && e.shiftKey) {
        toggleLiveSwitch(cid);
      } else {
        openComponentDso(cid);
      }
      state.pendingCompDrag = null;
      state.dragging = null;
      return;
    }
    state.pendingCompDrag = null;
    if (!state.dragMoved && e.button === 0) {
      const rect = canvas.getBoundingClientRect();
      const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
      const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
      if (state.activeTool === "wire") {
        const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
        const pin = pt ? JSON.parse(state.engine.nearest_pin_at_board_mm_json(pt.x, pt.y, 4.8)) : null;
        if (pin) {
          if (!state.wiringPin) {
            state.wiringPin = { compId: pin.comp_id, pinName: pin.pin_name };
            setWhisper(`Wire start: ${pin.comp_id}.${pin.pin_name} — click destination pin to connect`);
          } else {
            const src = state.wiringPin;
            state.wiringPin = null;
            if (src.compId !== pin.comp_id || src.pinName !== pin.pin_name) {
              const res = JSON.parse(state.engine.connect_pins_json(src.compId, src.pinName, pin.comp_id, pin.pin_name));
              state.circuit = res.circuit || JSON.parse(state.engine.get_circuit_json());
              el("yaml-editor").value = state.engine.export_yaml();
              populateDsoRefNetDropdown();
              refreshEngineeringReports();
              renderNetTree();
              renderSchematicSvg();
              setWhisper(`Wired ${src.compId}.${src.pinName} ↔ ${pin.comp_id}.${pin.pin_name} on net ${res.net_name || "NET"}`);
            }
          }
        }
        state.dragging = null;
        return;
      }
      if (state.measureMode) {
        const snapped = resolveBoardSnap(uvX, uvY);
        if (snapped) {
          if (!state.measureSpan || state.measureSpan.locked) {
            state.measureSpan = { a: snapped, b: snapped, locked: false };
            const tagA = snapped.pin ? `${snapped.pin.comp_id}.${snapped.pin.pin_name} (${snapped.pin.net_name})` : `(${snapped.x.toFixed(1)}, ${snapped.y.toFixed(1)})mm`;
            setWhisper(`Caliper A = ${tagA} — click Point B to measure`);
          } else {
            state.measureSpan.b = snapped;
            state.measureSpan.locked = true;
            const dMm = Math.hypot(snapped.x - state.measureSpan.a.x, snapped.y - state.measureSpan.a.y);
            const mil = Math.round(dMm * 39.3701);
            const volts = state.lastFrame?.node_voltages_v || {};
            const nA = state.measureSpan.a.pin?.net_name;
            const nB = snapped.pin?.net_name;
            const dvTxt = nA && nB ? ` · ΔV = ${((volts[nB] ?? 0) - (volts[nA] ?? 0)).toFixed(2)}V` : "";
            setWhisper(`Measured ${dMm.toFixed(2)}mm (${mil}mil)${dvTxt}`);
          }
          renderRouteOverlay();
        }
        state.dragging = null;
        return;
      }
      if (state.routeMode) {
        const pt = JSON.parse(state.engine.screen_uv_to_board_mm_json(uvX, uvY));
        if (pt) {
          const snapPin = JSON.parse(state.engine.nearest_pin_at_board_mm_json(pt.x, pt.y, 3.2));
          const target = snapPin
            ? { x: snapPin.x, y: snapPin.y }
            : { x: Math.round(pt.x * 2) / 2, y: Math.round(pt.y * 2) / 2 };
          if (!state.activeRoute) {
            const net = snapPin?.net_name || `MANUAL_${state.circuit.traces.length + 1}`;
            state.activeRoute = {
              net,
              layer: "top",
              segs: [{ layer: "top", width_mm: 0.55, points: [[target.x, target.y]] }],
              vias: [],
              cursorPt: target,
            };
            setWhisper(`Routing ${net} (L1 Top) — click to route, V = via, Enter = commit`);
          } else {
            const r = state.activeRoute;
            const curSeg = r.segs[r.segs.length - 1];
            const last = curSeg.points[curSeg.points.length - 1];
            const dog = snap45Dogleg({ x: last[0], y: last[1] }, target);
            curSeg.points.push(...dog.slice(1));
            if (snapPin) {
              commitActiveRoute();
            }
          }
          renderRouteOverlay();
        }
        state.dragging = null;
        return;
      }
      if (state.engine.is_system_3d_mode?.()) {
        const picked = JSON.parse(state.engine.pick_system_entity_json(uvX, uvY) || "null");
        if (picked && typeof window.__inspectSystemPick === "function") {
          window.__inspectSystemPick(picked);
        }
        state.dragging = null;
        return;
      }
      const hit = state.engine.pick_component(uvX, uvY);
      if (hit) {
        const hitComp = state.circuit?.components?.find((c) => c.id === hit);
        if (hitComp?.kind === "switch" && e.shiftKey) {
          toggleLiveSwitch(hit);
        } else {
          openComponentDso(hit);
        }
      } else if (el("stage").dataset.inspecting === "true") {
        closeComponentDso(true);
      }
    }
    state.dragging = null;
  });

  // High-Speed Cursor-Anchored Trackpad Pinch + Mouse Wheel Zoom on 3D Canvas
  canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      hideHoverHud();
      const rect = canvas.getBoundingClientRect();
      const uvX = Math.max(0.02, Math.min(0.98, (e.clientX - rect.left) / Math.max(rect.width, 1)));
      const uvY = Math.max(0.02, Math.min(0.98, (e.clientY - rect.top) / Math.max(rect.height, 1)));
      const scale = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 120 : 1;
      const dy = e.deltaY * scale;
      const dx = e.deltaX * scale;

      // Shift + Scroll = smooth 2D pan across board
      if (e.shiftKey && !e.ctrlKey) {
        state.engine.pan(-dx - dy * 0.5, 0);
        return;
      }

      state.zoomFocus = { u: uvX, v: uvY };
      if (e.ctrlKey) {
        // macOS Chrome / Firefox / Edge trackpad pinch-to-zoom: zero-lag, high-leverage 1:1 tracking
        const delta = Math.max(-3.8, Math.min(3.8, -dy * 0.068));
        state.zoomVel = 0;
        state.engine.zoom_at(delta, uvX, uvY);
      } else {
        // Mouse scroll wheel or trackpad two-finger scroll: instant response + silky inertial follow-through
        const impulse = Math.max(-3.0, Math.min(3.0, -dy * 0.015));
        state.engine.zoom_at(impulse * 0.55, uvX, uvY);
        state.zoomVel = Math.max(-4.5, Math.min(4.5, state.zoomVel + impulse * 0.45));
      }
      updateZoomHud();
    },
    { passive: false },
  );

  // Safari macOS native trackpad pinch gestures on 3D canvas
  canvas.addEventListener("gesturestart", (e) => {
    e.preventDefault();
    state.gestureScale = e.scale || 1;
  });
  canvas.addEventListener("gesturechange", (e) => {
    e.preventDefault();
    const cur = e.scale || 1;
    const ratio = cur / Math.max(0.05, state.gestureScale);
    state.gestureScale = cur;
    const rect = canvas.getBoundingClientRect();
    const uvX = Math.max(0.02, Math.min(0.98, ((e.clientX || rect.left + rect.width * 0.5) - rect.left) / Math.max(rect.width, 1)));
    const uvY = Math.max(0.02, Math.min(0.98, ((e.clientY || rect.top + rect.height * 0.5) - rect.top) / Math.max(rect.height, 1)));
    const delta = (Math.log(ratio) / 0.28) * 1.25;
    state.engine.zoom_at(delta, uvX, uvY);
    updateZoomHud();
  });

  // 2D Schematic SVG Cursor-Anchored Pinch/Wheel Zoom & Drag Pan!
  const schSvg = el("schematic-svg");
  schSvg.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      if (!state.circuit) return;
      const rect = schSvg.getBoundingClientRect();
      const uvX = (e.clientX - rect.left) / Math.max(rect.width, 1);
      const uvY = (e.clientY - rect.top) / Math.max(rect.height, 1);
      const scale = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? 120 : 1;
      const dy = e.deltaY * scale;
      const gain = e.ctrlKey ? 0.068 : 0.015;
      const delta = Math.max(-3.2, Math.min(3.2, -dy * gain));

      const bw = state.circuit.board.width_mm || 92;
      const bh = state.circuit.board.height_mm || 64;
      const baseW = bw + 24;
      const baseH = bh + 24;
      const oldW = baseW / state.schCam.zoom;
      const oldH = baseH / state.schCam.zoom;
      const worldX = state.schCam.cx + (uvX - 0.5) * oldW;
      const worldY = state.schCam.cy + (uvY - 0.5) * oldH;

      const nextZoom = Math.max(0.45, Math.min(14.0, state.schCam.zoom * Math.exp(delta * 0.28)));
      const newW = baseW / nextZoom;
      const newH = baseH / nextZoom;
      state.schCam.zoom = nextZoom;
      state.schCam.cx = worldX - (uvX - 0.5) * newW;
      state.schCam.cy = worldY - (uvY - 0.5) * newH;
      applySchematicViewBox();
      updateZoomHud(true);
    },
    { passive: false },
  );
  const clientToSchMm = (clientX, clientY) => {
    const rect = schSvg.getBoundingClientRect();
    const bw = (state.circuit?.board?.width_mm || 92) + 24;
    const bh = (state.circuit?.board?.height_mm || 64) + 24;
    const vw = bw / state.schCam.zoom;
    const vh = bh / state.schCam.zoom;
    const u = (clientX - rect.left) / Math.max(1, rect.width);
    const v = (clientY - rect.top) / Math.max(1, rect.height);
    return {
      x: state.schCam.cx + (u - 0.5) * vw,
      y: state.schCam.cy + (v - 0.5) * vh,
    };
  };

  schSvg.addEventListener("pointerdown", (e) => {
    if (e.target.closest("circle[data-pin-comp]")) return;
    // Left-click drag directly on a 2D symbol moves the component live (synced with 3D PCB!)
    const compG = e.button === 0 && !e.shiftKey ? e.target.closest("g[data-comp]") : null;
    if (compG && state.circuit && state.engine?.move_component_live) {
      const cid = compG.dataset.comp;
      const comp = state.circuit.components.find((c) => c.id === cid);
      if (comp) {
        const pt = clientToSchMm(e.clientX, e.clientY);
        state.schCompDrag = {
          compId: cid,
          startX: e.clientX,
          startY: e.clientY,
          offX: comp.position_mm.x - pt.x,
          offY: comp.position_mm.y - pt.y,
          lastX: comp.position_mm.x,
          lastY: comp.position_mm.y,
          moved: false,
        };
        e.preventDefault();
        return;
      }
    }
    if (e.button === 0 || e.button === 1 || e.button === 2) {
      state.schDrag = { x: e.clientX, y: e.clientY, moved: false };
    }
  });
  window.addEventListener("pointermove", (e) => {
    // 1. Live rubber-band orthogonal wire preview when wiring from a pin in 2D schematic
    if (state.wiringPin && state.circuit && schSvg) {
      const srcDot = schSvg.querySelector(
        `circle[data-pin-comp="${CSS.escape(state.wiringPin.compId)}"][data-pin-name="${CSS.escape(state.wiringPin.pinName)}"]`,
      );
      if (srcDot) {
        const x1 = parseFloat(srcDot.getAttribute("cx")) || 0;
        const y1 = parseFloat(srcDot.getAttribute("cy")) || 0;
        const pt = clientToSchMm(e.clientX, e.clientY);
        const mx = (x1 + pt.x) * 0.5;
        let preview = schSvg.querySelector("#sch-wire-rubberband");
        if (!preview) {
          preview = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
          preview.setAttribute("id", "sch-wire-rubberband");
          preview.setAttribute("fill", "none");
          preview.setAttribute("stroke", "#22d3ee");
          preview.setAttribute("stroke-width", "0.7");
          preview.setAttribute("stroke-dasharray", "1.6,1.2");
          preview.setAttribute("pointer-events", "none");
          schSvg.appendChild(preview);
        }
        preview.setAttribute("points", `${x1.toFixed(2)},${y1.toFixed(2)} ${mx.toFixed(2)},${y1.toFixed(2)} ${mx.toFixed(2)},${pt.y.toFixed(2)} ${pt.x.toFixed(2)},${pt.y.toFixed(2)}`);
      }
    }
    // 2. Direct 2D schematic symbol drag (synced live with 3D PCB)
    if (state.schCompDrag && state.circuit) {
      const d = state.schCompDrag;
      if (Math.abs(e.clientX - d.startX) + Math.abs(e.clientY - d.startY) > 4) d.moved = true;
      if (!d.moved) return;
      const pt = clientToSchMm(e.clientX, e.clientY);
      const step = state.circuit.board?.style === "breadboard" ? 2.54 : 0.5;
      const nx = Math.round((pt.x + d.offX) / step) * step;
      const ny = Math.round((pt.y + d.offY) / step) * step;
      if (nx !== d.lastX || ny !== d.lastY) {
        d.lastX = nx;
        d.lastY = ny;
        state.circuit = JSON.parse(state.engine.move_component_live(d.compId, nx, ny, false));
        renderSchematicSvg();
      }
      return;
    }
    if (!state.schDrag || !state.circuit) return;
    const dx = e.clientX - state.schDrag.x;
    const dy = e.clientY - state.schDrag.y;
    if (Math.abs(dx) + Math.abs(dy) > 3) state.schDrag.moved = true;
    if (!state.schDrag.moved) return;
    const rect = schSvg.getBoundingClientRect();
    const bw = (state.circuit.board.width_mm || 92) + 24;
    const bh = (state.circuit.board.height_mm || 64) + 24;
    const vw = bw / state.schCam.zoom;
    const vh = bh / state.schCam.zoom;
    state.schCam.cx -= (dx / Math.max(1, rect.width)) * vw;
    state.schCam.cy -= (dy / Math.max(1, rect.height)) * vh;
    state.schDrag.x = e.clientX;
    state.schDrag.y = e.clientY;
    applySchematicViewBox();
  });
  window.addEventListener("pointerup", () => {
    if (state.schCompDrag) {
      const d = state.schCompDrag;
      state.schCompDrag = null;
      if (d.moved && state.engine?.move_component_live) {
        state.schDidDrag = true;
        setTimeout(() => { state.schDidDrag = false; }, 0);
        state.circuit = JSON.parse(state.engine.move_component_live(d.compId, d.lastX, d.lastY, true));
        if (el("yaml-editor")) el("yaml-editor").value = state.engine.export_yaml();
        refreshEngineeringReports();
        renderSchematicSvg();
        setWhisper(`Moved ${d.compId} to (${d.lastX.toFixed(1)}, ${d.lastY.toFixed(1)} mm) & autorouted`);
      }
      return;
    }
    if (state.schDrag?.moved) {
      state.schDidDrag = true;
      setTimeout(() => { state.schDidDrag = false; }, 0);
    }
    state.schDrag = null;
  });
  schSvg.addEventListener("gesturestart", (e) => {
    e.preventDefault();
    state.gestureScale = e.scale || 1;
  });
  schSvg.addEventListener("gesturechange", (e) => {
    e.preventDefault();
    const cur = e.scale || 1;
    const ratio = cur / Math.max(0.05, state.gestureScale);
    state.gestureScale = cur;
    state.schCam.zoom = Math.max(0.45, Math.min(14.0, state.schCam.zoom * ratio));
    applySchematicViewBox();
    updateZoomHud(true);
  });

  wireProStudioFeatures();
}

function applyComponentPatch(compId, patch) {
  state.circuit = JSON.parse(state.engine.update_component_json(compId, JSON.stringify(patch)));
  state.acSweep = JSON.parse(state.engine.run_ac_sweep_json());
  el("yaml-editor").value = state.engine.export_yaml();
  syncHistoryButtons();
  populateDsoRefNetDropdown();
  populateHighSpeedDropdowns();
  renderOutliner();
  renderNetTree();
  refreshEngineeringReports();
  renderSchematicSvg();
}

function ingestFrame(frame) {
  state.lastFrame = frame;
  const t = frame.time_s ?? 0;
  const volts = frame.node_voltages_v || {};
  const compStates = frame.component_states || {};

  state.netHistory.pushWrite((slot) => {
    slot.t = t;
    slot.volts = volts;
  });

  const comps = state.circuit.components;
  for (let i = 0; i < comps.length; i++) {
    const comp = comps[i];
    const st = compStates[comp.id];
    if (!st) continue;
    let ring = state.compHistory.get(comp.id);
    if (!ring) {
      ring = new RingHistory(MAX_COMP_SAMPLES, () => ({
        t: 0,
        v: 0,
        iMa: 0,
        pMw: 0,
        tempC: 25,
        lum: 0,
        pinVoltages: {},
      }));
      state.compHistory.set(comp.id, ring);
    }
    const pins = comp.pins;
    ring.pushWrite((slot) => {
      slot.t = t;
      slot.v = st.voltage_drop_v;
      slot.iMa = st.current_a * 1000;
      slot.pMw = st.power_w * 1000;
      slot.tempC = st.temperature_c;
      slot.lum = st.luminance;
      const pv = slot.pinVoltages;
      for (let p = 0; p < pins.length; p++) {
        const pin = pins[p];
        pv[pin.name] = volts[pin.net_name] ?? 0;
      }
    });
  }
}

let frameCounter = 0;

function recordFloatRing(ring, idxKey, countKey, val) {
  ring[state[idxKey]] = val;
  state[idxKey] = (state[idxKey] + 1) % ring.length;
  if (state[countKey] < ring.length) state[countKey]++;
}

function ringPercentile(ring, count, pct) {
  if (count <= 0) return 0;
  const copy = new Float64Array(count);
  for (let i = 0; i < count; i++) copy[i] = ring[i];
  copy.sort();
  const idx = Math.min(count - 1, Math.max(0, Math.floor(count * pct)));
  return copy[idx];
}

function loop(nowTs) {
  if (state.pageHidden) {
    state.rafId = 0;
    state.lastRafTs = 0;
    return;
  }
  state.rafId = requestAnimationFrame(loop);
  if (!state.engine) return;

  const tLoopStart = performance.now();
  if (state.lastRafTs > 0) {
    const dtMs = nowTs - state.lastRafTs;
    if (dtMs > 0.5 && dtMs < 250) {
      recordFloatRing(state.rafDeltaRing, "rafDeltaIdx", "rafDeltaCount", dtMs);
    }
  }
  state.lastRafTs = nowTs;

  // Silky inertial zoom momentum decay (anchored at cursor / pinch focus)
  if (Math.abs(state.zoomVel) > 0.008) {
    const step = state.zoomVel * 0.36;
    state.zoomVel *= 0.64;
    state.engine.zoom_at(step, state.zoomFocus.u, state.zoomFocus.v);
  } else {
    state.zoomVel = 0;
  }

  // Smooth damped board-pan & 3D-orbit glide inertia after releasing drag
  if (!state.dragging) {
    if (Math.hypot(state.panVel.x, state.panVel.y) > 0.35) {
      state.engine.pan(state.panVel.x * 0.32, state.panVel.y * 0.32);
      state.panVel.x *= 0.78;
      state.panVel.y *= 0.78;
    } else {
      state.panVel.x = 0;
      state.panVel.y = 0;
    }
    if (Math.hypot(state.orbitVel.x, state.orbitVel.y) > 0.35) {
      state.engine.orbit(state.orbitVel.x * 0.30, state.orbitVel.y * 0.30);
      state.orbitVel.x *= 0.76;
      state.orbitVel.y *= 0.76;
    } else {
      state.orbitVel.x = 0;
      state.orbitVel.y = 0;
    }
  }

  if (state.running) state.animTime += (1 / 60) * state.speed;
  const raw = state.engine.step_and_render(0.004 * state.speed, state.animTime, state.running);

  // Capture crisp WebGPU/WebGL2 render frame synchronously immediately after present
  if (state.pendingPngExport) {
    state.pendingPngExport = false;
    try {
      const url = el("viewport-canvas").toDataURL("image/png");
      const a = document.createElement("a");
      a.href = url;
      a.download = `${state.circuit?.id || "opencircuit"}_render.png`;
      a.click();
      setWhisper(`Exported ${state.circuit?.id || "opencircuit"}_render.png`);
    } catch (err) {
      setWhisper(`PNG capture unavailable: ${err}`);
    }
  }

  // Skip JSON.parse entirely when paused and engine returned empty frame string (zero GC churn)
  let frame = state.lastFrame;
  if (raw && raw.length > 2) {
    frame = JSON.parse(raw);
    if (state.running || !state.lastFrame) ingestFrame(frame);
  }

  updateZoomHud();

  // Update 3D probe leader line & live DSO sampler when inspecting a component!
  const stageEl = el("stage");
  const inspecting = stageEl.dataset.inspecting === "true" && stageEl.dataset.rightOpen === "true";
  if (inspecting) {
    drawProbeLeader();
    if (state.running || frameCounter % 6 === 0) updateLiveDsoCanvases();
  }
  if ((state.routeMode && state.activeRoute) || state.measureSpan) {
    renderRouteOverlay();
  }

  if (state.showAllLabels && state.activeView !== "2d") {
    render3DLabels();
  }

  frameCounter++;
  if (state.benchOpen && frameCounter % 2 === 0 && (state.running || frameCounter % 12 === 0)) {
    drawMultiNetScopeBench(el("bench-scope-canvas"), state.benchChannels, getNetHistoryView());
  }
  if (frameCounter % 3 === 0 && state.hoverTarget) {
    renderHoverHudContents(false);
  }
  if (frameCounter % 6 === 0) {
    if (frame) {
      const peakT = frame.peak_temperature_c ?? 25;
      const nextMeta = `${(frame.total_power_w ?? 0).toFixed(2)}W · ${peakT.toFixed(1)}°C · ${state.backendInfo}`;
      if (nextMeta !== state.lastMetaText) {
        state.lastMetaText = nextMeta;
        setTextFast(el("circuit-meta"), nextMeta);
      }
    }
    if (inspecting) renderDsoPanel(false);
    if (state.activeView !== "3d" && state.running) patchSchematicTelemetryInPlace();
    if (stageEl.dataset.leftOpen === "true" && state.leftTab === "layers" && state.running) {
      updateSidebarTelemetryInPlace();
    }
    if (state.perfOpen) {
      renderPerfHud();
    }
  }

  recordFloatRing(state.jsFrameRing, "jsFrameIdx", "jsFrameCount", performance.now() - tLoopStart);
}

function togglePerfHud(force = null) {
  state.perfOpen = force !== null ? force : !state.perfOpen;
  el("perf-hud")?.classList.toggle("hidden", !state.perfOpen);
  el("btn-perf-toggle")?.classList.toggle("active", state.perfOpen);
  if (state.perfOpen) {
    state.perfCanvasDims = null;
    renderPerfHud();
  }
}

function renderPerfHud() {
  if (!state.engine || !state.perfOpen) return;
  const snap = JSON.parse(state.engine.get_perf_telemetry_json());
  const mem = state.engine.get_browser_memory_stats_json
    ? JSON.parse(state.engine.get_browser_memory_stats_json())
    : null;
  state.perfSnap = snap;

  const fps = Math.round(snap.fps || 60);
  setTextFast(el("perf-fps-pill"), `${fps} FPS · ${snap.p50_ms.toFixed(2)}ms`);

  const hasCrit = snap.anomalies?.some((a) => a.severity === "critical");
  const hasWarn = snap.anomalies?.some((a) => a.severity === "warn");
  const dot = el("perf-health-dot");
  const nextDotCls = `perf-hud-dot ${hasCrit ? "crit" : hasWarn ? "warn" : ""}`;
  if (dot.className !== nextDotCls) dot.className = nextDotCls;

  const kVerts = (snap.vertex_count / 1000).toFixed(1);
  const kTris = (snap.triangle_count / 1000).toFixed(1);
  const jsP50 = ringPercentile(state.jsFrameRing, state.jsFrameCount, 0.5);
  const jsP95 = ringPercentile(state.jsFrameRing, state.jsFrameCount, 0.95);
  const rafP50 = ringPercentile(state.rafDeltaRing, state.rafDeltaCount, 0.5);
  const rafP95 = ringPercentile(state.rafDeltaRing, state.rafDeltaCount, 0.95);
  const wasmMb = mem ? (mem.wasm_linear_memory_bytes / (1024 * 1024)).toFixed(1) : "—";
  const gpuKb = mem ? Math.round((mem.vertex_buffer_cap_bytes + mem.index_buffer_cap_bytes) / 1024) : 0;
  const pm = performance.memory;
  const jsHeapTxt = pm
    ? `${(pm.usedJSHeapSize / (1024 * 1024)).toFixed(1)} / ${(pm.totalJSHeapSize / (1024 * 1024)).toFixed(0)} MB`
    : "N/A";
  const domCount = document.getElementsByTagName("*").length;

  const grid = el("perf-metrics-grid");
  if (!state.perfGridBuilt && grid) {
    state.perfGridBuilt = true;
    grid.innerHTML = `
      <div class="perf-cell"><span class="perf-cell-lbl">WASM+GPU P50/95</span><span id="pf-m0" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">JS Loop P50/95</span><span id="pf-m1" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">Frame Pacing</span><span id="pf-m8" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">Sim/Patch/GPU</span><span id="pf-m2" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">Geometry</span><span id="pf-m3" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">Fast Patch Hit</span><span id="pf-m4" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">WASM / GPU Buf</span><span id="pf-m5" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">JS Heap</span><span id="pf-m6" class="perf-cell-val"></span></div>
      <div class="perf-cell"><span class="perf-cell-lbl">DOM / Budget</span><span id="pf-m7" class="perf-cell-val"></span></div>
    `;
  }
  setTextFast(el("pf-m0"), `${snap.p50_ms.toFixed(2)} / ${snap.p95_ms.toFixed(2)}ms`);
  setTextFast(el("pf-m1"), `${jsP50.toFixed(2)} / ${jsP95.toFixed(2)}ms`);
  setTextFast(el("pf-m8"), `${rafP50.toFixed(1)} / ${rafP95.toFixed(1)}ms`);
  setTextFast(el("pf-m2"), `${snap.avg_sim_ms.toFixed(2)}/${snap.avg_mesh_ms.toFixed(2)}/${snap.avg_gpu_ms.toFixed(2)}`);
  setTextFast(el("pf-m3"), `${kVerts}k v / ${kTris}k△`);
  setTextFast(el("pf-m4"), `${snap.patch_hit_rate_pct.toFixed(0)}% · ${snap.gpu_buffer_allocs} buf`);
  setTextFast(el("pf-m5"), `${wasmMb} MB · ${gpuKb} KB`);
  setTextFast(el("pf-m6"), jsHeapTxt);
  setTextFast(el("pf-m7"), `${domCount} · ${snap.budget_pct.toFixed(1)}%`);

  const anomBox = el("perf-anomalies");
  if (state.perfLeakSummary) {
    const nextCls = `perf-anomalies ${state.perfLeakSummary.startsWith("PASS") ? "ok" : "warn"} mono`;
    if (anomBox.className !== nextCls) anomBox.className = nextCls;
    setTextFast(anomBox, state.perfLeakSummary);
  } else if (!snap.anomalies || snap.anomalies.length === 0) {
    if (anomBox.className !== "perf-anomalies ok mono") anomBox.className = "perf-anomalies ok mono";
    setTextFast(anomBox, `✓ Healthy · 0 anomalies (${snap.fast_telemetry_patches} fast patches / ${snap.full_mesh_rebuilds} full builds)`);
  } else {
    const nextCls = `perf-anomalies ${hasCrit ? "crit" : "warn"} mono`;
    if (anomBox.className !== nextCls) anomBox.className = nextCls;
    anomBox.innerHTML = snap.anomalies
      .slice(0, 2)
      .map((a) => `<div><strong>${a.code}</strong>: ${a.message}</div>`)
      .join("");
  }

  // Draw 120-frame stacked Flame Graph — cache parent dimensions to avoid 20Hz getBoundingClientRect() layout thrash!
  const c = el("perf-flame-canvas");
  if (!c) return;
  if (!state.perfCanvasDims) {
    const rect = c.parentElement.getBoundingClientRect();
    if (rect.width < 20) return;
    state.perfCanvasDims = { width: rect.width, height: rect.height };
  }
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const nw = Math.round(state.perfCanvasDims.width * dpr);
  const nh = Math.round(state.perfCanvasDims.height * dpr);
  if (c.width !== nw || c.height !== nh) {
    c.width = nw;
    c.height = nh;
  }
  const ctx = c.getContext("2d");
  const w = c.width, h = c.height;
  const isDark = document.body.dataset.canvasTone === "dark";
  ctx.fillStyle = isDark ? "#0b101b" : "#fbfbf9";
  ctx.fillRect(0, 0, w, h);

  const hist = snap.history || [];
  const peakMs = Math.max(4.0, ...hist.map((f) => f.total_us / 1000)) * 1.15;
  const scaleMax = Math.min(25.0, Math.max(4.0, peakMs));
  const padT = 16 * dpr, padB = 4 * dpr;
  const ph = h - padT - padB;
  const mapH = (ms) => Math.min(ph, (ms / scaleMax) * ph);

  // Subtle horizontal reference grid
  ctx.strokeStyle = isDark ? "rgba(255,255,255,0.08)" : "#ecece7";
  ctx.lineWidth = 1;
  for (const refMs of [1.0, 4.0, 16.67]) {
    if (refMs <= scaleMax) {
      const y = h - padB - mapH(refMs);
      ctx.beginPath();
      ctx.setLineDash(refMs > 10 ? [4 * dpr, 3 * dpr] : []);
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }
  }
  ctx.setLineDash([]);

  const maxBars = 120;
  const barW = w / maxBars;
  const startX = w - hist.length * barW;
  for (let i = 0; i < hist.length; i++) {
    const f = hist[i];
    const x = startX + i * barW;
    const bw = Math.max(1.2 * dpr, barW - 0.6 * dpr);
    const hSim = mapH(f.sim_us / 1000);
    const hMesh = mapH(f.mesh_us / 1000);
    const hGpu = mapH(f.gpu_us / 1000);
    let y = h - padB;
    if (hSim > 0.3) {
      ctx.fillStyle = "#2563eb";
      ctx.fillRect(x, y - hSim, bw, hSim);
      y -= hSim;
    }
    if (hMesh > 0.3) {
      ctx.fillStyle = f.full_rebuilt ? "#f59e0b" : "#16a34a";
      ctx.fillRect(x, y - hMesh, bw, hMesh);
      y -= hMesh;
    }
    if (hGpu > 0.3) {
      ctx.fillStyle = "#dc3826";
      ctx.fillRect(x, y - hGpu, bw, hGpu);
    }
  }

  ctx.font = `${8.5 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = isDark ? "#94a3b8" : "#787873";
  ctx.textAlign = "right";
  ctx.fillText(`scale ${scaleMax.toFixed(1)}ms`, w - 5 * dpr, 11 * dpr);
}

function hideProbeLeader() {
  const svg = el("probe-leader-svg");
  if (svg) svg.style.visibility = "hidden";
  state.probeLeaderKey = "";
}

function drawProbeLeader() {
  const svg = el("probe-leader-svg");
  if (!svg) return;
  const anchor = JSON.parse(state.engine.selected_anchor_uv_json());
  if (!anchor || state.activeView === "2d") {
    hideProbeLeader();
    return;
  }
  const w = svg.clientWidth || svg.parentElement?.clientWidth || 0;
  const h = svg.clientHeight || svg.parentElement?.clientHeight || 0;
  if (w < 10 || h < 10) return;

  const x0 = anchor.u * w;
  const y0 = anchor.v * h;
  const xEnd = w;
  const yEnd = Math.min(Math.max(y0 - 24, 52), h - 90);
  const xMid = Math.min(xEnd - 28, x0 + (xEnd - x0) * 0.55);

  const key = `${Math.round(x0 * 2)},${Math.round(y0 * 2)},${Math.round(xEnd)},${Math.round(yEnd * 2)}`;
  if (key === state.probeLeaderKey && svg.style.visibility !== "hidden") return;
  state.probeLeaderKey = key;

  if (!state.probeLeaderNodes) {
    const NS = "http://www.w3.org/2000/svg";
    const ring = document.createElementNS(NS, "circle");
    ring.setAttribute("r", "10");
    ring.setAttribute("fill", "none");
    ring.setAttribute("stroke", "#dc3826");
    ring.setAttribute("stroke-width", "1.2");
    ring.setAttribute("opacity", "0.45");

    const dot0 = document.createElementNS(NS, "circle");
    dot0.setAttribute("r", "3.5");
    dot0.setAttribute("fill", "#dc3826");

    const line = document.createElementNS(NS, "polyline");
    line.setAttribute("fill", "none");
    line.setAttribute("stroke", "#dc3826");
    line.setAttribute("stroke-width", "1.25");
    line.setAttribute("stroke-dasharray", "3,2");

    const dot1 = document.createElementNS(NS, "circle");
    dot1.setAttribute("r", "3");
    dot1.setAttribute("fill", "#dc3826");

    svg.innerHTML = "";
    svg.append(ring, dot0, line, dot1);
    state.probeLeaderNodes = { ring, dot0, line, dot1 };
  }

  svg.style.visibility = "visible";
  const { ring, dot0, line, dot1 } = state.probeLeaderNodes;
  const sx0 = x0.toFixed(1), sy0 = y0.toFixed(1), sxE = xEnd.toFixed(1), syE = yEnd.toFixed(1);
  ring.setAttribute("cx", sx0);
  ring.setAttribute("cy", sy0);
  dot0.setAttribute("cx", sx0);
  dot0.setAttribute("cy", sy0);
  line.setAttribute("points", `${sx0},${sy0} ${xMid.toFixed(1)},${syE} ${sxE},${syE}`);
  dot1.setAttribute("cx", (xEnd - 1).toFixed(1));
  dot1.setAttribute("cy", syE);
}

function updateLiveDsoCanvases() {
  const selId = state.engine.selected_component();
  if (!selId) return;

  const noiseProbe = findNoiseProbe(selId);
  if (noiseProbe) {
    const victims = computeCoupledVictimNets(noiseProbe);
    const primaryNet = victims[0]?.net || null;
    const nh = getNetHistoryView();
    let samples = [];
    if (primaryNet && nh.length >= 2) {
      samples = nh.slice(-MAX_COMP_SAMPLES).map((s) => ({
        t: s.t,
        v: s.volts?.[primaryNet] ?? 0,
        iMa: noiseProbe.enabled ? noiseProbe.amplitude_v * (victims[0].kPct / 100) : 0,
        pMw: 0,
        tempC: 25,
        lum: 0,
      }));
    } else {
      // Synthetic live emitter signature preview when emitter is far from nets
      const nowT = state.lastFrame?.time_s ?? state.animTime;
      const f = Math.max(1, noiseProbe.frequency_hz || 60);
      const amp = noiseProbe.enabled ? noiseProbe.amplitude_v : 0;
      for (let i = 0; i < state.dsoWindowLen; i++) {
        const t = nowT - (state.dsoWindowLen - 1 - i) * 0.002;
        const w = 2 * Math.PI * f * t;
        let v = 0;
        if (noiseProbe.kind === "thermal_hotspot") {
          v = amp * 0.55 * Math.sin(w * 7.3 + i * 1.9) * Math.cos(i * 0.7);
        } else if (noiseProbe.kind === "esd_zap") {
          const per = 1 / Math.min(20, Math.max(0.5, f));
          const ph = ((t % per) + per) % per;
          const tau = Math.max(0.005, per * 0.14);
          v = amp * Math.exp(-ph / tau) * (0.35 + 0.65 * Math.cos((2 * Math.PI * 0.45 * ph) / tau));
        } else if (noiseProbe.kind === "ground_bounce") {
          v = amp * (Math.sin(w) + 0.45 * Math.sin(2 * w));
        } else {
          v = amp * (Math.sin(w) + 0.32 * Math.sin(3 * w));
        }
        samples.push({ t, v, iMa: 0, pMw: 0, tempC: 25, lum: 0 });
      }
    }

    const res = drawComponentDso(el("dso-canvas"), samples, {
      windowLen: state.dsoWindowLen,
      acqMode: state.dsoAcqMode,
      trigSlope: state.dsoTrigSlope,
      trigLevelV: state.dsoTrigLevel,
      cursorU: state.dsoCursorU,
      dragStartU: state.dsoDragStartU,
      refNetName: state.dsoRefNet,
      netHistory: getNetHistoryView(),
      darkScope: state.prefs.darkCharts,
      persistTrails: [],
      frozenWindow: state.dsoHeld ? state.dsoHeldSamples : null,
    });
    const st = res.windowSamples?.length ? computeDsoStats(res.windowSamples) : null;
    if (el("dso-noise-readout") && st) {
      el("dso-noise-readout").textContent = primaryNet
        ? `Victim ${primaryNet} · Noise: ${st.noiseRmsMv.toFixed(1)}mV · SNR: ${st.snrDb.toFixed(0)}dB`
        : `Emitter ${noiseProbe.id} · ${noiseProbe.amplitude_v.toFixed(1)}V · ${noiseProbe.frequency_hz.toFixed(0)}Hz`;
    }
    if (el("dso-trig-pill")) {
      el("dso-trig-pill").className = `dso-status-pill mono ${noiseProbe.enabled ? "trigd" : "held"}`;
      el("dso-trig-pill").textContent = noiseProbe.enabled ? (primaryNet ? `COUPLED` : "EMITTING") : "MUTED";
    }
    if (el("dso-trig-info")) {
      el("dso-trig-info").textContent = primaryNet
        ? `COUPLED NET: ${primaryNet} (k=${victims[0].kPct}%)`
        : "DRAG NEAR TRACES TO COUPLE";
    }
    const fftMeta = drawFftSpectrum(el("char-canvas"), samples, state.prefs.darkCharts);
    el("char-title").textContent = primaryNet ? `Victim Net FFT (${primaryNet})` : "Emitter Harmonic Spectrum";
    el("char-subtitle").textContent = fftMeta.subtitle;
    return;
  }

  const comp = state.circuit.components.find((c) => c.id === selId);
  if (!comp) return;

  const liveSamples = getCompSamplesView(selId);
  const samples = state.dsoHeld && state.dsoHeldSamples ? state.dsoHeldSamples : liveSamples;

  const frozenWindow = state.dsoCapturedWindow;
  const res = drawComponentDso(el("dso-canvas"), samples, {
    windowLen: state.dsoWindowLen,
    acqMode: state.dsoAcqMode,
    trigSlope: state.dsoTrigSlope,
    trigLevelV: state.dsoTrigLevel,
    cursorU: state.dsoCursorU,
    dragStartU: state.dsoDragStartU,
    refNetName: state.dsoRefNet,
    netHistory: getNetHistoryView(),
    darkScope: state.prefs.darkCharts,
    persistTrails: state.prefs.dsoPersist ? state.dsoPersistTrails : [],
    frozenWindow,
  });

  const { sampled, trigRes, windowSamples } = res;
  if (windowSamples?.length) {
    state.dsoLastWindowSamples = windowSamples;
    if (state.prefs.dsoPersist && state.running && !state.dsoHeld && !state.dsoCapturedWindow && frameCounter % 4 === 0) {
      state.dsoPersistTrails.push(windowSamples.map((s) => ({ v: s.v })));
      if (state.dsoPersistTrails.length > 8) state.dsoPersistTrails.shift();
    }
  }

  if (
    state.dsoAcqMode === "single" &&
    state.dsoSingleArmed &&
    !state.dsoCapturedWindow &&
    trigRes?.triggered &&
    trigRes.trigTimeS > state.dsoArmedAtS + 0.0005 &&
    windowSamples?.length >= 8
  ) {
    state.dsoCapturedWindow = windowSamples.map((s) => (s.pinVoltages ? { ...s, pinVoltages: { ...s.pinVoltages } } : { ...s }));
    state.dsoSingleArmed = false;
    el("btn-dso-arm")?.classList.remove("armed");
    setWhisper(`Single-Shot CAPTURED on ${comp.id} (T=${trigRes.trigLevelV.toFixed(2)}V ${state.dsoTrigSlope})`);
  }

  const pill = el("dso-trig-pill");
  const info = el("dso-trig-info");
  if (pill) {
    let cls = "dso-status-pill mono";
    let txt = "AUTO";
    if (state.dsoHeld) {
      cls += " held";
      txt = "HELD";
    } else if (state.dsoCapturedWindow) {
      cls += " captured";
      txt = "CAPTURED";
    } else if (state.dsoAcqMode === "single" && state.dsoSingleArmed) {
      cls += " armed";
      txt = "ARMED";
    } else if (trigRes?.triggered) {
      cls += " trigd";
      txt = "TRIG'D";
    } else if (state.dsoAcqMode === "normal") {
      cls += " armed";
      txt = "WAIT";
    }
    pill.className = cls;
    pill.textContent = txt;
  }
  if (info && trigRes) {
    const slopeArrow = state.dsoTrigSlope === "rising" ? "↗" : state.dsoTrigSlope === "falling" ? "↘" : "↕";
    info.textContent = `TRIG ${state.dsoAcqMode.toUpperCase()} ${slopeArrow} ${trigRes.trigLevelV.toFixed(2)}V`;
  }
  if (state.dsoTrigLevel === null && trigRes && el("dso-trig-lvl-val")) {
    el("dso-trig-lvl-val").textContent = `AUTO ${trigRes.trigLevelV.toFixed(1)}V`;
  }
  const nEl = el("dso-noise-readout");
  if (nEl && windowSamples?.length) {
    const st = computeDsoStats(windowSamples);
    nEl.textContent = `Noise: ${st.noiseRmsMv.toFixed(1)}mV · SNR: ${st.snrDb.toFixed(0)}dB · Duty: ${st.dutyPct.toFixed(0)}%`;
  }

  const readout = el("dso-cursor-readout");
  if (sampled) {
    let txt = `t=${(sampled.t * 1000).toFixed(1)}ms · ${sampled.v.toFixed(2)}V · ${sampled.iMa.toFixed(1)}mA`;
    if (sampled.refV !== null && sampled.refV !== undefined) {
      txt += ` · ${sampled.refNetName}=${sampled.refV.toFixed(2)}V`;
    } else {
      txt += ` · ${sampled.pMw.toFixed(1)}mW`;
    }
    if (sampled.delta && Math.abs(sampled.delta.dtMs) > 0.2) {
      const f = Math.abs(1000 / sampled.delta.dtMs);
      txt += `  |  Δt=${sampled.delta.dtMs.toFixed(1)}ms (${f.toFixed(1)}Hz) ΔV=${sampled.delta.dv.toFixed(2)}V`;
    }
    readout.textContent = txt;
    readout.classList.remove("hidden");
  } else {
    readout.classList.add("hidden");
  }

  const activeData = state.dsoCapturedWindow || samples;
  const charMeta = state.charMode === "fft"
    ? drawFftSpectrum(el("char-canvas"), activeData, state.prefs.darkCharts)
    : drawCharacteristicGraph(el("char-canvas"), comp, activeData, state.acSweep, state.lastFrame, state.prefs.darkCharts);
  if (charMeta) {
    el("char-title").textContent = charMeta.title;
    el("char-subtitle").textContent = charMeta.subtitle;
  }
}

function renderDsoPanel(forceRebuild) {
  const selId = state.engine.selected_component();
  if (!selId) return;

  const noiseProbe = findNoiseProbe(selId);
  if (noiseProbe) {
    const m = NOISE_META[noiseProbe.kind] || NOISE_META.emi_radiator;
    const victims = computeCoupledVictimNets(noiseProbe);

    el("dso-comp-id").textContent = noiseProbe.id;
    el("dso-comp-name").textContent = `${m.full.toUpperCase()} · MOVABLE COMPONENT`;
    el("dso-comp-state").textContent = noiseProbe.enabled
      ? `RADIATING · ${victims.length} COUPLED NET${victims.length === 1 ? "" : "S"}`
      : "MUTED / BYPASSED";

    const thumb = el("dso-comp-thumb");
    const specBadge = el("dso-noise-specimen");
    if (thumb) thumb.classList.add("hidden");
    if (specBadge) {
      specBadge.classList.remove("hidden");
      specBadge.style.background = m.bg;
      specBadge.innerHTML = noiseIconSvg(noiseProbe.kind, 28);
    }

    el("btn-comp-datasheet")?.classList.add("hidden");
    el("btn-comp-rotate")?.classList.add("hidden");
    if (el("dso-params-title")) el("dso-params-title").textContent = "Noise Controls & Coupled Nets";

    el("dso-metrics").innerHTML = `
      <div class="dso-metric-cell"><span class="dso-metric-label">Amplitude</span><span class="dso-metric-val ${noiseProbe.enabled ? "hot" : ""}">${noiseProbe.amplitude_v.toFixed(2)} V</span></div>
      <div class="dso-metric-cell"><span class="dso-metric-label">Radius</span><span class="dso-metric-val">${noiseProbe.radius_mm.toFixed(1)} mm</span></div>
      <div class="dso-metric-cell"><span class="dso-metric-label">Freq</span><span class="dso-metric-val">${noiseProbe.frequency_hz.toFixed(0)} Hz</span></div>
      <div class="dso-metric-cell"><span class="dso-metric-label">Coupled</span><span class="dso-metric-val">${victims.length} net${victims.length === 1 ? "" : "s"}</span></div>
    `;

    // Live clickable Coupled Victim Nets chips in #dso-pins-row
    const pinsRow = el("dso-pins-row");
    if (pinsRow) {
      pinsRow.innerHTML = victims.length
        ? victims
            .slice(0, 6)
            .map(
              (vc) => `<button type="button" class="victim-chip mono" data-hl-victim="${vc.net}" title="Click to highlight ${vc.net} (${vc.distMm.toFixed(1)}mm away)">
                <b>${vc.net}</b>
                <span>${vc.distMm.toFixed(1)}mm</span>
                <span class="victim-k">${vc.kPct}%</span>
              </button>`,
            )
            .join("")
        : `<div class="muted-xs mono" style="padding:3px 2px">No nets within ${(noiseProbe.radius_mm * 1.75).toFixed(0)}mm — drag ${noiseProbe.id} over traces or increase Radius.</div>`;
      for (const vb of pinsRow.querySelectorAll("[data-hl-victim]")) {
        vb.onclick = () => {
          const net = vb.dataset.hlVictim;
          state.highlightedNet = state.highlightedNet === net ? null : net;
          state.engine.set_render_settings_json(JSON.stringify({ highlighted_net: state.highlightedNet || "" }));
          renderNetTree();
          setWhisper(state.highlightedNet ? `Highlighted coupled victim net ${net}` : "Cleared net highlight");
        };
      }
    }

    if (!forceRebuild && state.dsoFormCompId === `noise:${selId}`) {
      if (el("noise-amp-val")) el("noise-amp-val").textContent = `${noiseProbe.amplitude_v.toFixed(2)} V`;
      if (el("noise-rad-val")) el("noise-rad-val").textContent = `${noiseProbe.radius_mm.toFixed(1)} mm`;
      if (el("noise-freq-val")) el("noise-freq-val").textContent = `${noiseProbe.frequency_hz.toFixed(0)} Hz`;
      return;
    }

    state.dsoFormCompId = `noise:${selId}`;
    el("dso-params-form").innerHTML = `
      <button id="btn-noise-enabled" type="button" class="noise-enable-btn mono ${noiseProbe.enabled ? "is-on" : ""}">
        ${noiseProbe.enabled ? "● RADIATING ON BOARD — Click to Mute" : "○ MUTED / BYPASSED — Click to Enable"}
      </button>
      <div class="dso-live-sliders">
        <div class="pop-row"><span>Amplitude</span><span id="noise-amp-val" class="mono">${noiseProbe.amplitude_v.toFixed(2)} V</span></div>
        <input id="noise-amp-rng" type="range" min="0.1" max="8.0" step="0.1" value="${noiseProbe.amplitude_v}" />
        <div class="pop-row"><span>Coupling Radius</span><span id="noise-rad-val" class="mono">${noiseProbe.radius_mm.toFixed(1)} mm</span></div>
        <input id="noise-rad-rng" type="range" min="4" max="42" step="0.5" value="${noiseProbe.radius_mm}" />
        <div class="pop-row"><span>Frequency / Burst Rate</span><span id="noise-freq-val" class="mono">${noiseProbe.frequency_hz.toFixed(0)} Hz</span></div>
        <input id="noise-freq-rng" type="range" min="1" max="1500" step="1" value="${Math.min(1500, noiseProbe.frequency_hz)}" />
      </div>
      <div class="param-field" style="grid-column:1/-1">
        <label>Noise Mechanism</label>
        <select id="noise-kind-sel" class="swiss-select">
          <option value="emi_radiator" ${noiseProbe.kind === "emi_radiator" ? "selected" : ""}>EMI Near-Field Radiator (Mains / RFI)</option>
          <option value="thermal_hotspot" ${noiseProbe.kind === "thermal_hotspot" ? "selected" : ""}>Thermal Noise Hotspot (Johnson + Heat)</option>
          <option value="ground_bounce" ${noiseProbe.kind === "ground_bounce" ? "selected" : ""}>Ground Bounce (Return Impedance Ripple)</option>
          <option value="esd_zap" ${noiseProbe.kind === "esd_zap" ? "selected" : ""}>ESD Arc Spot (Damped Ringing Pulse)</option>
        </select>
      </div>
      <div class="param-field" style="grid-column:1/-1"><label>Component Label</label><input id="noise-label-in" class="swiss-input" value="${escAttr(noiseProbe.label)}" /></div>
      <div class="param-field"><label>X Pos (mm)</label><input id="noise-x" class="swiss-input mono" type="number" step="0.5" value="${noiseProbe.position_mm.x.toFixed(1)}" /></div>
      <div class="param-field"><label>Y Pos (mm)</label><input id="noise-y" class="swiss-input mono" type="number" step="0.5" value="${noiseProbe.position_mm.y.toFixed(1)}" /></div>
      <button id="btn-noise-delete" type="button" class="btn-danger" style="grid-column:1/-1;margin-top:4px">Remove Noise Component</button>
    `;

    el("btn-noise-enabled").onclick = () => {
      const cur = findNoiseProbe(selId);
      if (cur) updateNoiseProbePatch(selId, { enabled: !cur.enabled }, true);
    };
    el("noise-amp-rng").oninput = (e) => {
      const v = parseFloat(e.target.value);
      if (el("noise-amp-val")) el("noise-amp-val").textContent = `${v.toFixed(2)} V`;
      updateNoiseProbePatch(selId, { amplitude_v: v }, false);
    };
    el("noise-rad-rng").oninput = (e) => {
      const v = parseFloat(e.target.value);
      if (el("noise-rad-val")) el("noise-rad-val").textContent = `${v.toFixed(1)} mm`;
      updateNoiseProbePatch(selId, { radius_mm: v }, false);
    };
    el("noise-freq-rng").oninput = (e) => {
      const v = parseFloat(e.target.value);
      if (el("noise-freq-val")) el("noise-freq-val").textContent = `${v.toFixed(0)} Hz`;
      updateNoiseProbePatch(selId, { frequency_hz: v }, false);
    };
    el("noise-kind-sel").onchange = (e) => {
      updateNoiseProbePatch(selId, { kind: e.target.value }, true);
    };
    el("noise-label-in").onchange = (e) => {
      updateNoiseProbePatch(selId, { label: e.target.value.trim() || selId }, false);
    };
    el("noise-x").onchange = (e) => {
      updateNoiseProbePatch(selId, { x: parseFloat(e.target.value) || 0 }, false);
    };
    el("noise-y").onchange = (e) => {
      updateNoiseProbePatch(selId, { y: parseFloat(e.target.value) || 0 }, false);
    };
    el("btn-noise-delete").onclick = () => removeSpatialNoiseProbe(selId);
    return;
  }

  // Restore standard hardware component specimen & action buttons
  el("dso-comp-thumb")?.classList.remove("hidden");
  el("dso-noise-specimen")?.classList.add("hidden");
  el("btn-comp-datasheet")?.classList.remove("hidden");
  el("btn-comp-rotate")?.classList.remove("hidden");
  if (el("dso-params-title")) el("dso-params-title").textContent = "Live Pins & Parameters";

  const comp = state.circuit.components.find((c) => c.id === selId);
  if (!comp) return;
  const st = state.lastFrame?.component_states?.[selId];
  const volts = state.lastFrame?.node_voltages_v || {};
  const samples = state.dsoCapturedWindow
    ? state.dsoCapturedWindow
    : state.dsoHeld && state.dsoHeldSamples
      ? state.dsoHeldSamples.slice(-state.dsoWindowLen)
      : getCompSamplesView(selId).slice(-state.dsoWindowLen);
  const stats = computeDsoStats(samples);

  // Dynamic physical state label
  const activeFault = comp.metadata?.fault || "normal";
  let physState = "ACTIVE";
  if (activeFault === "open") physState = "FMEA FAULT · OPEN CIRCUIT (1GΩ)";
  else if (activeFault === "short") physState = "FMEA FAULT · SHORT CIRCUIT (0.05Ω)";
  else if (st?.thermal_warning) physState = `THERMAL WARN · ${st.temperature_c.toFixed(0)}°C`;
  else if (comp.kind === "led") physState = st?.luminance > 0.08 ? `EMITTING · ${(st.luminance * 100).toFixed(0)}% FLUX` : "DARK / REVERSE";
  else if (comp.kind === "mosfet_n" || comp.kind === "mosfet_p") physState = Math.abs(st?.current_a ?? 0) > 0.005 ? "CONDUCTING" : "CUTOFF";
  else if (comp.kind === "switch") physState = comp.params.state_active ? "CLOSED (ON)" : "OPEN (OFF)";
  else if (st?.logic_output && st.logic_output !== "undefined") physState = `LOGIC ${st.logic_output.toUpperCase()}`;

  el("dso-comp-id").textContent = comp.id;
  el("dso-comp-name").textContent = `${comp.kind.replace("_", " ").toUpperCase()} · ${comp.part_number}`;
  el("dso-comp-state").textContent = physState;
  const thumb = el("dso-comp-thumb");
  if (thumb) {
    const src = componentThumbSrc(comp.kind);
    if (!thumb.getAttribute("src")?.endsWith(src.slice(1))) thumb.src = src;
    thumb.alt = `${comp.id} ${comp.part_number}`;
  }

  const maxT = comp.params.thermal?.max_temp_c || 125;
  const curT = st ? st.temperature_c : 25;
  const m0Txt = `${stats.vpp.toFixed(2)} / ${stats.vrms.toFixed(2)}V`;
  const m1Txt = `${stats.iPeakMa.toFixed(1)} mA`;
  const m2Txt = stats.freqHz > 0.2 ? `${stats.freqHz.toFixed(1)}Hz` : `${(st?.power_w * 1000 || 0).toFixed(0)}mW`;
  const m3Txt = `${curT.toFixed(1)} / ${maxT.toFixed(0)}°C`;

  // Update live DSO metrics & pin voltages in-place without rebuilding DOM nodes 10x/sec
  if (!forceRebuild && state.dsoFormCompId === selId && el("dso-m0-v")) {
    if (el("dso-m0-v").textContent !== m0Txt) el("dso-m0-v").textContent = m0Txt;
    if (el("dso-m1-v").textContent !== m1Txt) el("dso-m1-v").textContent = m1Txt;
    if (el("dso-m2-v").textContent !== m2Txt) el("dso-m2-v").textContent = m2Txt;
    const m3El = el("dso-m3-v");
    if (m3El.textContent !== m3Txt) m3El.textContent = m3Txt;
    m3El.classList.toggle("hot", Boolean(st?.thermal_warning));
    for (const pin of comp.pins) {
      const pv = el(`dso-pv-${pin.name}`);
      if (pv) {
        const nv = volts[pin.net_name] ?? 0;
        const pTxt = `${nv >= 0 ? "+" : ""}${nv.toFixed(2)}V`;
        if (pv.textContent !== pTxt) pv.textContent = pTxt;
      }
    }
    return;
  }

  el("dso-metrics").innerHTML = `
    <div class="dso-metric-cell"><span class="dso-metric-label">Vpp / Vrms</span><span id="dso-m0-v" class="dso-metric-val">${m0Txt}</span></div>
    <div class="dso-metric-cell"><span class="dso-metric-label">I Peak</span><span id="dso-m1-v" class="dso-metric-val">${m1Txt}</span></div>
    <div class="dso-metric-cell"><span class="dso-metric-label">Freq / Pwr</span><span id="dso-m2-v" class="dso-metric-val">${m2Txt}</span></div>
    <div class="dso-metric-cell"><span class="dso-metric-label">Junction</span><span id="dso-m3-v" class="dso-metric-val ${st?.thermal_warning ? "hot" : ""}">${m3Txt}</span></div>
  `;

  state.dsoFormCompId = selId;
  el("dso-pins-row").innerHTML = comp.pins
    .map((pin) => {
      const nv = volts[pin.net_name] ?? 0;
      return `<div class="pin-chip">
        <span class="pin-chip-name">${pin.name}</span>
        <span id="dso-pv-${pin.name}" class="pin-chip-v">${nv >= 0 ? "+" : ""}${nv.toFixed(2)}V</span>
        <input data-pin-net="${pin.name}" list="circuit-nets-datalist" value="${pin.net_name}" placeholder="net…" />
      </div>`;
    })
    .join("");

  const rgb = comp.params.emission_color || { r: 1, g: 0.55, b: 0.1 };
  const hexColor =
    "#" + [rgb.r, rgb.g, rgb.b].map((c) => Math.round(Math.min(1, Math.max(0, c)) * 255).toString(16).padStart(2, "0")).join("");

  const isDynamicSrc =
    (comp.kind === "clock" || comp.kind === "voltage_source") &&
    (comp.params.secondary_value > 0.05 || comp.params.waveform !== "dc");
  const maxSrcHz = Math.max(40, (comp.params.secondary_value || 5) * 3);

  el("dso-params-form").innerHTML = `
    ${
      isDynamicSrc
        ? `<div class="dso-live-sliders">
             <div class="pop-row"><span>Live Frequency</span><span id="dso-live-f-val" class="mono">${comp.params.secondary_value.toFixed(1)} Hz</span></div>
             <input id="dso-live-freq" type="range" min="0.5" max="${maxSrcHz.toFixed(0)}" step="0.5" value="${comp.params.secondary_value}" />
             <div class="pop-row"><span>Live Duty Cycle</span><span id="dso-live-d-val" class="mono">${Math.round(comp.params.duty_cycle * 100)}%</span></div>
             <input id="dso-live-duty" type="range" min="10" max="90" step="2" value="${Math.round(comp.params.duty_cycle * 100)}" />
           </div>`
        : ""
    }
    <div class="param-field"><label>Primary Value</label><input id="ed-val" class="swiss-input mono" type="number" step="any" value="${comp.params.primary_value}" /></div>
    <div class="param-field"><label>Label</label><input id="ed-label" class="swiss-input" value="${comp.label}" /></div>
    ${
      comp.kind === "voltage_source" || comp.kind === "clock"
        ? `<div class="param-field"><label>Frequency (Hz)</label><input id="ed-freq" class="swiss-input mono" type="number" step="0.5" value="${comp.params.secondary_value}" /></div>
           <div class="param-field"><label>Duty Cycle</label><input id="ed-duty" class="swiss-input mono" type="number" min="0.05" max="0.95" step="0.05" value="${comp.params.duty_cycle}" /></div>`
        : ""
    }
    ${
      comp.kind === "switch"
        ? `<div class="param-field"><label>Switch Contact</label><button id="ed-sw" class="${comp.params.state_active ? "btn-solid" : "btn-hairline"}">${comp.params.state_active ? "CLOSED (ON)" : "OPEN (OFF)"}</button></div>`
        : ""
    }
    ${
      comp.kind === "led"
        ? `<div class="param-field"><label>Emission Spectrum</label><input id="ed-color" class="swiss-input" style="height:32px;padding:2px" type="color" value="${hexColor}" /></div>`
        : ""
    }
    <div class="param-field"><label>Tolerance (%)</label><input id="ed-tol" class="swiss-input mono" type="number" step="0.5" value="${((comp.params.parasitics?.tolerance_ratio ?? 0.01) * 100).toFixed(1)}" /></div>
    <div class="param-field"><label>Thermal RθJA (°C/W)</label><input id="ed-rth" class="swiss-input mono" type="number" step="5" value="${(comp.params.thermal?.r_theta_ja ?? 120).toFixed(0)}" /></div>
    <div class="param-field"><label>PCB X (mm)</label><input id="ed-x" class="swiss-input mono" type="number" step="1" value="${comp.position_mm.x.toFixed(1)}" /></div>
    <div class="param-field"><label>PCB Y (mm)</label><input id="ed-y" class="swiss-input mono" type="number" step="1" value="${comp.position_mm.y.toFixed(1)}" /></div>
    <div class="fmea-field">
      <div class="fmea-head">
        <span>FMEA Hardware Fault Mode</span>
        <span class="mono muted-xs">${activeFault === "normal" ? "Nominal" : activeFault.toUpperCase()}</span>
      </div>
      <div class="fmea-seg" id="ed-fmea-seg">
        <button type="button" data-fault="normal" class="fmea-btn mono is-normal ${activeFault === "normal" ? "active" : ""}">Normal</button>
        <button type="button" data-fault="open" class="fmea-btn mono is-open ${activeFault === "open" ? "active" : ""}">Open</button>
        <button type="button" data-fault="short" class="fmea-btn mono is-short ${activeFault === "short" ? "active" : ""}">Short</button>
      </div>
    </div>
    <button id="ed-remove" class="btn-danger-subtle">Remove Component from Board</button>
  `;

  el("ed-val").onchange = (e) => applyComponentPatch(selId, { primary_value: parseFloat(e.target.value) });
  if (el("dso-live-freq")) {
    el("dso-live-freq").oninput = (e) => {
      const hz = parseFloat(e.target.value);
      el("dso-live-f-val").textContent = `${hz.toFixed(1)} Hz`;
      if (el("ed-freq")) el("ed-freq").value = String(hz);
      state.circuit = JSON.parse(state.engine.set_source_excitation_json(selId, hz, null, null));
      updateFlowBadgeLabel();
    };
  }
  if (el("dso-live-duty")) {
    el("dso-live-duty").oninput = (e) => {
      const pct = parseFloat(e.target.value);
      el("dso-live-d-val").textContent = `${pct.toFixed(0)}%`;
      if (el("ed-duty")) el("ed-duty").value = (pct / 100).toFixed(2);
      state.circuit = JSON.parse(state.engine.set_source_excitation_json(selId, null, pct / 100, null));
    };
  }
  el("ed-label").onchange = (e) => applyComponentPatch(selId, { label: e.target.value });
  if (el("ed-freq")) el("ed-freq").onchange = (e) => applyComponentPatch(selId, { secondary_value: parseFloat(e.target.value) });
  if (el("ed-duty")) el("ed-duty").onchange = (e) => applyComponentPatch(selId, { duty_cycle: parseFloat(e.target.value) });
  if (el("ed-sw")) {
    el("ed-sw").onclick = () => toggleLiveSwitch(selId);
  }
  if (el("ed-color")) {
    el("ed-color").oninput = (e) => {
      const h = e.target.value;
      applyComponentPatch(selId, {
        emission_rgb: [parseInt(h.slice(1, 3), 16) / 255, parseInt(h.slice(3, 5), 16) / 255, parseInt(h.slice(5, 7), 16) / 255],
      });
    };
  }
  el("ed-tol").onchange = (e) => applyComponentPatch(selId, { tolerance_ratio: parseFloat(e.target.value) / 100 });
  el("ed-rth").onchange = (e) => applyComponentPatch(selId, { r_theta_ja: parseFloat(e.target.value) });
  el("ed-x").onchange = (e) => applyComponentPatch(selId, { x: parseFloat(e.target.value) });
  el("ed-y").onchange = (e) => applyComponentPatch(selId, { y: parseFloat(e.target.value) });
  for (const inp of el("dso-pins-row").querySelectorAll("input[data-pin-net]")) {
    inp.onchange = (e) => applyComponentPatch(selId, { pin_nets: { [e.target.dataset.pinNet]: e.target.value.trim() } });
  }
  for (const fb of el("dso-params-form").querySelectorAll("[data-fault]")) {
    fb.onclick = () => injectComponentFaultUi(selId, fb.dataset.fault);
  }
  el("ed-remove").onclick = () => {
    state.engine.remove_component(selId);
    closeComponentDso(true);
    refreshCircuitState(false);
    setWhisper(`Removed ${selId}`);
  };
}

function render3DLabels() {
  const overlay = el("labels-overlay");
  if (!overlay) return;
  const raw = state.engine.project_labels_json();
  if (raw === state.labelCacheKey) return;
  state.labelCacheKey = raw;
  const labels = JSON.parse(raw);
  const ow = overlay.clientWidth || 1;
  const oh = overlay.clientHeight || 1;
  const seen = new Set();

  for (let i = 0; i < labels.length; i++) {
    const l = labels[i];
    seen.add(l.id);
    let node = state.labelPool.get(l.id);
    if (!node) {
      node = document.createElement("div");
      node.className = "tag-3d";
      node.style.left = "0";
      node.style.top = "0";
      node.textContent = l.id;
      overlay.appendChild(node);
      state.labelPool.set(l.id, node);
    }
    node.classList.toggle("selected", Boolean(l.selected));
    node.style.transform = `translate3d(${(l.u * ow).toFixed(1)}px, ${(l.v * oh).toFixed(1)}px, 0) translate(-50%, -100%)`;
  }
  for (const [id, node] of state.labelPool) {
    if (!seen.has(id)) {
      node.remove();
      state.labelPool.delete(id);
    }
  }
}

function renderOutliner() {
  const list = el("outliner-list");
  if (!list || !state.circuit) return;
  const sel = state.engine.selected_component();
  const states = state.lastFrame?.component_states || {};
  const q = (state.sidebarQuery || "").trim().toLowerCase();
  const comps = state.circuit.components.filter(
    (c) => !q || `${c.id} ${c.label} ${c.kind} ${c.part_number}`.toLowerCase().includes(q),
  );
  const probes = (state.circuit.spatial_noise_probes || []).filter((p) => {
    const m = NOISE_META[p.kind] || NOISE_META.emi_radiator;
    return !q || `${p.id} ${p.label} ${p.kind} ${m.label} ${m.full} noise emi`.toLowerCase().includes(q);
  });
  if (el("comp-tree-count")) el("comp-tree-count").textContent = String(comps.length + probes.length);
  list.innerHTML = "";
  if (comps.length === 0 && probes.length === 0) {
    list.innerHTML = `<div class="tree-empty">No matching components</div>`;
    return;
  }
  // Render placed Noise & EMC Emitter components first at the top of the Left Components List
  // so newly added or active noise sources are immediately visible and one click away!
  for (const probe of probes) {
    const m = NOISE_META[probe.kind] || NOISE_META.emi_radiator;
    const row = document.createElement("div");
    row.className = `tree-item is-noise ${probe.enabled ? "" : "muted"} ${sel === probe.id ? "selected" : ""} ${state.multiSelected.has(probe.id) ? "multi-selected" : ""}`;
    row.dataset.compTreeId = probe.id;
    row.dataset.noiseTreeId = probe.id;
    row.innerHTML = `
      <span class="tree-item-icon">${noiseIconSvg(probe.kind, 14)}</span>
      <span class="tree-item-id">${probe.id}</span>
      <span class="tree-item-label">${m.label} · ${probe.amplitude_v.toFixed(1)}V</span>
      <button type="button" class="tree-noise-toggle mono ${probe.enabled ? "is-on" : ""}" data-tree-noise="${probe.id}" title="Mute / Enable ${probe.id}">${probe.enabled ? "ON" : "OFF"}</button>
    `;
    const mutBtn = row.querySelector("[data-tree-noise]");
    if (mutBtn) {
      mutBtn.onclick = (e) => {
        e.stopPropagation();
        updateNoiseProbePatch(probe.id, { enabled: !probe.enabled }, state.engine.selected_component() === probe.id);
      };
    }
    row.onclick = (e) => {
      if (e.shiftKey) {
        toggleMultiSelectId(probe.id);
      } else {
        openComponentDso(probe.id);
      }
    };
    row.oncontextmenu = (e) => {
      e.preventDefault();
      openStudioContextMenu(e.clientX, e.clientY, probe.id, probe.position_mm);
    };
    list.appendChild(row);
  }
  for (const comp of comps) {
    const st = states[comp.id];
    const row = document.createElement("div");
    row.className = `tree-item ${sel === comp.id ? "selected" : ""} ${state.multiSelected.has(comp.id) ? "multi-selected" : ""}`;
    row.dataset.compTreeId = comp.id;
    const isSw = comp.kind === "switch";
    const swOn = Boolean(comp.params?.state_active);
    const fault = comp.metadata?.fault;
    row.innerHTML = `
      <span class="tree-item-icon">${deviceIconSvg(comp.kind)}</span>
      <span class="tree-item-id">${comp.id}</span>
      <span class="tree-item-label">${comp.label}</span>
      ${
        fault === "open" || fault === "short"
          ? `<span class="tree-fault-badge mono ${fault}">${fault}</span>`
          : isSw
            ? `<button type="button" class="tree-sw-toggle ${swOn ? "is-on" : ""}" data-tree-sw="${comp.id}" title="Toggle ${comp.id} live">${swOn ? "ON" : "OFF"}</button>`
            : `<span class="tree-item-val" data-comp-val="${comp.id}">${st ? `${(Math.abs(st.current_a) * 1000).toFixed(0)}mA` : ""}</span>`
      }
    `;
    const swBtn = row.querySelector("[data-tree-sw]");
    if (swBtn) {
      swBtn.onclick = (e) => {
        e.stopPropagation();
        toggleLiveSwitch(comp.id);
      };
    }
    row.onclick = (e) => {
      if (e.shiftKey) {
        toggleMultiSelectId(comp.id);
      } else {
        openComponentDso(comp.id);
      }
    };
    row.oncontextmenu = (e) => {
      e.preventDefault();
      openStudioContextMenu(e.clientX, e.clientY, comp.id, comp.position_mm);
    };
    list.appendChild(row);
  }
  state.sidebarCompSpans = Array.from(list.querySelectorAll("[data-comp-val]"));
}

function updateLayerStackupCounts() {
  if (!state.circuit) return;
  const counts = { top: 0, inner1: 0, inner2: 0, bottom: 0 };
  for (const tr of state.circuit.traces || []) {
    const k = String(tr.layer || "top").toLowerCase();
    if (k in counts) counts[k]++;
  }
  const setCnt = (id, n) => {
    const node = el(id);
    if (node) node.textContent = n > 0 ? `${n}` : "·";
  };
  setCnt("cnt-layer-top", counts.top);
  setCnt("cnt-layer-inner1", counts.inner1);
  setCnt("cnt-layer-inner2", counts.inner2);
  setCnt("cnt-layer-bot", counts.bottom);

  const stackup = state.circuit.board?.layer_stackup || [];
  const in1 = stackup.find((l) => String(l.name || "").toLowerCase() === "inner1");
  const in2 = stackup.find((l) => String(l.name || "").toLowerCase() === "inner2");
  if (el("lbl-layer-inner1")) {
    el("lbl-layer-inner1").textContent = in1?.net ? `L2 · Inner 1 (${in1.net})` : "L2 · Inner 1 (GND)";
  }
  if (el("lbl-layer-inner2")) {
    el("lbl-layer-inner2").textContent = in2?.net ? `L3 · Inner 2 (${in2.net})` : "L3 · Inner 2 (PWR)";
  }
}

function renderNetTree() {
  updateLayerStackupCounts();
  const list = el("net-tree-list");
  if (!list || !state.circuit) return;
  const volts = state.lastFrame?.node_voltages_v || {};
  const q = (state.sidebarQuery || "").trim().toLowerCase();
  const nets = state.circuit.nets.filter((n) => !q || n.name.toLowerCase().includes(q));
  if (el("net-tree-count")) el("net-tree-count").textContent = String(nets.length);
  list.innerHTML = "";
  if (nets.length === 0) {
    state.sidebarNetSpans = [];
    list.innerHTML = `<div class="tree-empty">No matching nets</div>`;
    return;
  }
  const lockedSet = new Set((state.circuit.routing?.locked_nets || []).map((n) => String(n).toUpperCase()));
  for (const net of nets) {
    const up = net.name.toUpperCase();
    const dotCls = up === "GND" ? "gnd" : up.includes("VCC") || up.includes("VIN") || up.includes("VDD") || up.includes("5V") || up.includes("12V") ? "power" : "signal";
    const v = volts[net.name] ?? 0;
    const hl = state.highlightedNet === net.name;
    const isLocked = lockedSet.has(up);
    const row = document.createElement("div");
    row.className = `tree-item ${hl ? "selected" : ""}`;
    row.dataset.netTreeName = net.name;
    row.innerHTML = `
      <span class="net-dot ${dotCls}"></span>
      <span class="tree-item-id">${net.name}</span>
      <span class="tree-item-label"></span>
      <button type="button" class="mini-btn mono" data-lock-net="${escAttr(net.name)}" style="padding:0 4px;font-size:10px;opacity:${isLocked ? "1" : "0.45"};margin-right:4px" title="${isLocked ? "Unlock copper routing on this net" : "Lock manual copper traces on this net across autoroutes"}">${isLocked ? "🔒" : "🔓"}</button>
      <span class="tree-item-val" data-net-val="${net.name}">${v.toFixed(2)}V</span>
    `;
    const lockBtn = row.querySelector("[data-lock-net]");
    if (lockBtn) {
      lockBtn.onclick = (e) => {
        e.stopPropagation();
        if (!state.engine?.toggle_locked_net_json) return;
        state.circuit = JSON.parse(state.engine.toggle_locked_net_json(net.name));
        el("yaml-editor").value = state.engine.export_yaml();
        renderNetTree();
        renderSpecV2Panel();
        const nowLocked = (state.circuit.routing?.locked_nets || []).some((n) => n.toUpperCase() === up);
        setWhisper(nowLocked ? `Locked copper routing on net ${net.name} (preserved verbatim on autoroute)` : `Unlocked copper routing on net ${net.name}`);
      };
    }
    row.onclick = () => {
      setCrossProbedNet(state.highlightedNet === net.name ? null : net.name);
    };
    list.appendChild(row);
  }
  state.sidebarNetSpans = Array.from(list.querySelectorAll("[data-net-val]"));
}

function updateSidebarTelemetryInPlace() {
  const states = state.lastFrame?.component_states || {};
  const volts = state.lastFrame?.node_voltages_v || {};
  for (let i = 0; i < state.sidebarCompSpans.length; i++) {
    const span = state.sidebarCompSpans[i];
    const st = states[span.dataset.compVal];
    if (st) setTextFast(span, `${(Math.abs(st.current_a) * 1000).toFixed(0)}mA`);
  }
  for (let i = 0; i < state.sidebarNetSpans.length; i++) {
    const span = state.sidebarNetSpans[i];
    const v = volts[span.dataset.netVal];
    if (v !== undefined) setTextFast(span, `${v.toFixed(2)}V`);
  }
  if (state.highlightedNet) updateNetProbeHudStats();
}

function renderDrcPanel() {
  const rep = state.drcReport;
  if (!rep) return;
  const issues = rep.error_count + rep.warning_count;
  const sup = el("tools-drc-count");
  if (sup) {
    sup.textContent = String(issues);
    sup.classList.toggle("zero", issues === 0);
  }
  const qDrc = el("btn-quick-drc");
  if (qDrc) {
    qDrc.textContent = rep.passed ? `DRC ✓` : `DRC ${rep.error_count}E`;
    qDrc.classList.toggle("has-err", !rep.passed);
  }
  el("drc-summary").textContent = rep.passed
    ? `PASSED · 0 errors, ${rep.warning_count} warnings`
    : `FAILED · ${rep.error_count} errors, ${rep.warning_count} warnings`;

  const box = el("drc-content");
  if (rep.violations.length === 0) {
    box.innerHTML = `<div class="mono-box">All PCB Design Rules, Electrical Rules, and Thermal limits passed cleanly.</div>`;
    renderSpecV2Panel();
    return;
  }
  box.innerHTML = rep.violations
    .map(
      (v, i) => `<div class="drc-row ${v.severity}" data-idx="${i}"><span class="drc-code">${v.code}</span><span>${v.message}</span></div>`,
    )
    .join("");
  for (const row of box.querySelectorAll(".drc-row")) {
    row.onclick = () => {
      const v = rep.violations[Number(row.dataset.idx)];
      if (v?.component_id) openComponentDso(v.component_id);
    };
  }
  renderSpecV2Panel();
}

function renderSpecV2Panel() {
  const receiptEl = el("v2-receipt-box");
  const listEl = el("v2-assertions-list");
  if (!receiptEl || !listEl || !state.engine?.evaluate_assertions_json) return;
  try {
    const data = JSON.parse(state.engine.evaluate_assertions_json());
    const srcHash = (data.canonical?.source_sha256 || "").slice(0, 14);
    const simHash = (data.canonical?.sim_semantic_sha256 || "").slice(0, 14);
    const variantTag = data.active_variant ? ` · SKU: ${data.active_variant}` : "";
    const lockedCount = (data.locked_nets || []).length;
    const tpCount = (state.circuit?.board?.testpoints || []).length;
    const connCount = (state.circuit?.connectors || []).length;
    const harnCount = (state.circuit?.harnesses || []).length;
    const hasAn = !!state.circuit?.analyses;
    receiptEl.innerHTML =
      `<div><strong>design/v2</strong>${escapeHtml(variantTag)} · ${data.domains_count} domains · ${data.bridges_count} bridges · ${data.cutouts_count} cutouts · ${data.zones_count} zones · ${tpCount} TPs · ${connCount} conn · ${harnCount} harness · ${lockedCount} locked${hasAn ? " · PVT ✓" : ""}</div>` +
      `<div style="opacity:.82;margin-top:3px">src_sha256: <code>${escapeHtml(srcHash)}…</code> · sim_sha256: <code>${escapeHtml(simHash)}…</code></div>`;
    syncVariantSelectOptions(data.active_variant || "");

    const a = data.assertions;
    if (!a || !a.outcomes || a.outcomes.length === 0) {
      listEl.innerHTML = `<div class="mono-box" style="opacity:.78">No declarative <code>assertions:</code> in this circuit. Add Hardware TDD contracts in YAML to auto-verify rails, temps &amp; DRC.</div>`;
      return;
    }
    listEl.innerHTML = a.outcomes
      .map(
        (o) =>
          `<div class="drc-row ${o.passed ? "info" : "error"}"><span class="drc-code">${o.passed ? "PASS" : "FAIL"}</span><span><strong>${escapeHtml(o.id)}</strong> · ${escapeHtml(o.measured)} (exp ${escapeHtml(o.expected)})</span></div>`,
      )
      .join("");
  } catch {
    receiptEl.textContent = "Canonical v2 receipt ready after WASM build";
  }
}

function parseYamlVariantNames(yamlStr) {
  const lines = String(yamlStr || "").split(/\r?\n/);
  const names = [];
  let inVariants = false;
  for (const line of lines) {
    if (/^variants\s*:\s*$/.test(line)) {
      inVariants = true;
      continue;
    }
    if (inVariants) {
      if (/^[A-Za-z0-9_-]+\s*:/.test(line)) break;
      const m = line.match(/^  ([A-Za-z0-9_-]+)\s*:/);
      if (m) names.push(m[1]);
    }
  }
  return names;
}

function syncVariantSelectOptions(activeVariant = "") {
  const sel = el("v2-variant-select");
  if (!sel) return;
  const yamlText = state.lastSourceYaml || el("yaml-editor")?.value || "";
  const variants = parseYamlVariantNames(yamlText);
  const currentOpts = Array.from(sel.options).map((o) => o.value);
  const desired = ["", ...variants];
  if (JSON.stringify(currentOpts) !== JSON.stringify(desired)) {
    sel.innerHTML = `<option value="">Default (All Populated)</option>` +
      variants.map((v) => `<option value="${escAttr(v)}">${escapeHtml(v)}</option>`).join("");
  }
  if (activeVariant && !variants.includes(activeVariant)) {
    const opt = document.createElement("option");
    opt.value = activeVariant;
    opt.textContent = activeVariant;
    sel.appendChild(opt);
  }
  sel.value = activeVariant || "";
}

async function refreshLabNotebookUi() {
  const metaEl = el("sqlite-db-meta");
  const runsEl = el("sqlite-runs-list");
  const notesEl = el("sqlite-notes-list");
  const eventsEl = el("sqlite-events-list");
  if (!metaEl || !runsEl || !notesEl || !eventsEl) return;

  const projId = state.activeProjectId || "";
  const circId = state.circuit?.id || "";
  const q = new URLSearchParams();
  if (circId) q.set("circuitId", circId);

  try {
    const [statsRes, runsRes, notesRes, evRes] = await Promise.all([
      fetch(`${WORKSPACE_API_BASE}/api/v1/state/stats`),
      fetch(`${WORKSPACE_API_BASE}/api/v1/state/runs?${q.toString()}`),
      fetch(`${WORKSPACE_API_BASE}/api/v1/state/annotations?${q.toString()}`),
      fetch(`${WORKSPACE_API_BASE}/api/v1/state/events?projectId=${encodeURIComponent(projId)}`),
    ]);
    const statsData = await statsRes.json();
    const runsData = await runsRes.json();
    const notesData = await notesRes.json();
    const evData = await evRes.json();

    if (statsData.ok && statsData.stats) {
      const s = statsData.stats;
      const kb = (s.sizeBytes / 1024).toFixed(1);
      metaEl.innerHTML =
        `<strong>SQLite ${escapeHtml((s.journalMode || "wal").toUpperCase())}</strong> · ${kb} KB · ` +
        `${s.projectsCount} proj · ${s.simRunsCount} runs · ${s.revisionsCount} revs · ${s.annotationsCount} notes`;
    } else {
      metaEl.textContent = "SQLite WAL ledger inactive (switch Storage Provider to SQLite WAL)";
    }

    const runs = runsData.runs || [];
    if (runs.length === 0) {
      runsEl.innerHTML = `<div class="mono-box" style="opacity:.75">No recorded runs yet — click <strong>Record Run</strong> to snapshot live MNA, thermal, DRC &amp; SHA-256 provenance.</div>`;
    } else {
      runsEl.innerHTML = runs
        .slice(0, 12)
        .map((r, i) => {
          const ts = new Date(r.createdAt || Date.now()).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
          const drcErrors = Number(r.drcErrors ?? 0);
          const peakTemp = Number(r.peakTempC ?? 25);
          const totalPower = Number(r.totalPowerW ?? 0);
          const ap = Number(r.assertionsPassed ?? 0);
          const at = Number(r.assertionsTotal ?? 0);
          const badge = drcErrors === 0 ? "info" : "error";
          const shaShort = (r.simSemanticSha256 || "").slice(0, 8);
          return `<div class="drc-row ${badge}" data-run-idx="${i}" style="cursor:pointer" title="Click to diff against live simulation">
            <span class="drc-code">${escapeHtml(ts)}</span>
            <span>${peakTemp.toFixed(1)}°C · ${(totalPower * 1000).toFixed(1)}mW · ${drcErrors}E · ${ap}/${at} TDD ${shaShort ? `· <code>${escapeHtml(shaShort)}</code>` : ""}</span>
          </div>`;
        })
        .join("");
      for (const row of runsEl.querySelectorAll("[data-run-idx]")) {
        row.onclick = () => {
          const r = runs[Number(row.dataset.runIdx)];
          const diffEl = el("sqlite-run-diff");
          if (!r || !diffEl) return;
          const liveTemp = Number(state.lastFrame?.peak_temperature_c || 25);
          const livePwr = Number(state.lastFrame?.total_power_w || 0);
          let liveSha = "";
          let liveDrc = state.drcReport?.error_count || 0;
          try {
            const v2 = JSON.parse(state.engine.evaluate_assertions_json());
            liveSha = v2.canonical?.sim_semantic_sha256 || "";
            liveDrc = v2.drc_errors ?? liveDrc;
          } catch {}
          const dT = liveTemp - r.peakTempC;
          const dP = (livePwr - r.totalPowerW) * 1000;
          const dDrc = liveDrc - r.drcErrors;
          const sameSim = liveSha && r.simSemanticSha256 && liveSha === r.simSemanticSha256;
          diffEl.innerHTML =
            `<strong>Live vs Run (${escapeHtml(r.label || r.id)})</strong>: ` +
            `ΔTemp ${dT >= 0 ? "+" : ""}${dT.toFixed(1)}°C · ΔPower ${dP >= 0 ? "+" : ""}${dP.toFixed(1)}mW · ΔDRC ${dDrc >= 0 ? "+" : ""}${dDrc} · ` +
            `${sameSim ? "✓ sim_sha256 IDENTICAL" : "≠ sim_sha256 CHANGED"}`;
          diffEl.classList.remove("hidden");
        };
      }
    }

    const notes = notesData.annotations || [];
    if (notes.length === 0) {
      notesEl.innerHTML = "";
    } else {
      notesEl.innerHTML = notes
        .map(
          (n) => `<div class="drc-row ${n.status === "resolved" ? "info" : "warning"}" style="justify-content:space-between;align-items:center">
            <span><span class="drc-code">${escapeHtml(n.targetId || n.targetType)}</span> ${escapeHtml(n.body)}</span>
            <button class="mini-btn" data-del-note="${escapeHtml(n.id)}" style="padding:1px 5px;font-size:9.5px">×</button>
          </div>`,
        )
        .join("");
      for (const btn of notesEl.querySelectorAll("[data-del-note]")) {
        btn.onclick = async () => {
          await fetch(`${WORKSPACE_API_BASE}/api/v1/state/annotations?id=${encodeURIComponent(btn.dataset.delNote)}`, {
            method: "DELETE",
          });
          refreshLabNotebookUi();
        };
      }
    }

    const events = evData.events || [];
    eventsEl.innerHTML =
      events.length === 0
        ? "No workspace audit events recorded yet."
        : events
            .slice(0, 6)
            .map((e) => {
              const t = new Date(e.createdAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
              return `<div>[${escapeHtml(t)}] <strong>${escapeHtml(e.actor)}</strong> · ${escapeHtml(e.summary || e.action)}</div>`;
            })
            .join("");
  } catch {
    metaEl.textContent = "Gateway :8080 offline — start Connect-Go server for SQLite WAL tracking";
  }
}

async function recordCurrentSimRunToSqlite() {
  if (!state.engine || !state.circuit) return;
  let v2 = {};
  try {
    v2 = JSON.parse(state.engine.evaluate_assertions_json());
  } catch {}
  const payload = {
    projectId: state.activeProjectId || "default",
    circuitId: state.circuit.id || "active",
    circuitName: state.circuit.name || "Untitled Board",
    kind: "mna_verify",
    sourceSha256: v2.canonical?.source_sha256 || "",
    simSemanticSha256: v2.canonical?.sim_semantic_sha256 || "",
    activeVariant: v2.active_variant || "",
    peakTempC: Number(state.lastFrame?.peak_temperature_c || 25),
    totalPowerW: Number(state.lastFrame?.total_power_w || 0),
    drcErrors: Number(v2.drc_errors ?? state.drcReport?.error_count ?? 0),
    drcWarnings: Number(v2.drc_warnings ?? state.drcReport?.warning_count ?? 0),
    assertionsPassed: Number(v2.assertions?.passed ?? 0),
    assertionsTotal: Number(v2.assertions?.total ?? 0),
    noiseEmitters: (state.circuit.spatial_noise_probes || []).filter((p) => p.enabled !== false).length,
    label: `${state.circuit.name || "Board"} · ${(state.lastFrame?.peak_temperature_c || 25).toFixed(0)}°C`,
  };
  try {
    const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/state/runs`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    setWhisper("Recorded simulation & SHA-256 verification receipt to embedded SQLite WAL");
    await refreshLabNotebookUi();
  } catch (err) {
    setWhisper(`SQLite run record failed: ${err.message}`);
  }
}

async function addEngineeringNoteToSqlite() {
  const input = el("sqlite-note-input");
  const body = (input?.value || "").trim();
  if (!body || !state.circuit) return;
  const sel = state.engine?.selected_component?.() || "";
  const payload = {
    projectId: state.activeProjectId || "default",
    circuitId: state.circuit.id || "active",
    targetType: sel ? "component" : state.highlightedNet ? "net" : "board",
    targetId: sel || state.highlightedNet || state.circuit.id || "board",
    body,
    status: "open",
    author: "engineer",
  };
  try {
    const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/state/annotations`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    input.value = "";
    setWhisper("Pinned engineering review note to SQLite WAL");
    await refreshLabNotebookUi();
  } catch (err) {
    setWhisper(`Note save failed: ${err.message}`);
  }
}

function renderCamPanel() {
  const pkg = state.camPackage;
  if (!pkg) return;
  el("cam-summary-box").textContent =
    `${pkg.board_width_mm}×${pkg.board_height_mm}mm · ${pkg.layer_count}L FR4 · ${pkg.total_pads} pads · ${pkg.total_vias} vias · ${pkg.total_drill_hits} drill hits`;
  const list = el("cam-files-list");
  const prev = el("cam-preview-pre");
  list.innerHTML = pkg.files
    .map(
      (f, idx) => `<div class="cam-file-row">
        <div class="cam-file-meta">
          <span class="cam-file-name mono">${f.filename}</span>
          <span class="muted-sm">${f.format} · ${f.layer_role} (${f.line_count} lines)</span>
        </div>
        <div class="cam-file-actions">
          <button class="mini-btn" data-cam-view="${idx}">Inspect</button>
          <button class="mini-btn" data-cam-dl="${idx}">Download</button>
        </div>
      </div>`,
    )
    .join("");
  for (const b of list.querySelectorAll("[data-cam-view]")) {
    b.onclick = () => {
      const f = pkg.files[Number(b.dataset.camView)];
      prev.textContent = f.content.split("\n").slice(0, 60).join("\n");
      prev.classList.remove("hidden");
    };
  }
  for (const b of list.querySelectorAll("[data-cam-dl]")) {
    b.onclick = () => {
      const f = pkg.files[Number(b.dataset.camDl)];
      downloadText(f.filename, f.content, "text/plain");
    };
  }
}

function renderStackupAndNetsPanel() {
  const si = state.stackupAnalysis;
  if (!si) return;
  const layerRows = si.layers
    .map(
      (l) => `<tr><td><strong>${l.name}</strong></td><td>${l.material}</td><td>${l.thickness_mm.toFixed(3)}mm</td><td>${l.copper_oz > 0 ? `${l.copper_oz}oz` : `εr ${l.epsilon_r.toFixed(1)}`}</td></tr>`,
    )
    .join("");
  el("stackup-layers-table").innerHTML =
    `<table class="eng-table"><thead><tr><th>Layer</th><th>Material</th><th>Thick</th><th>Spec</th></tr></thead><tbody>${layerRows}</tbody></table>`;

  const netRows = si.nets
    .map((n) => {
      const hl = state.highlightedNet === n.net_name;
      return `<tr class="net-row ${hl ? "hl" : ""}" data-net-hl="${n.net_name}">
        <td><strong>${n.net_name}</strong></td>
        <td>${n.live_voltage_v.toFixed(2)}V</td>
        <td>${(n.peak_current_a * 1000).toFixed(0)}mA</td>
        <td>${n.total_length_mm.toFixed(0)}mm</td>
        <td>${n.microstrip_z0_ohms.toFixed(0)}Ω</td>
        <td><span class="${n.ampacity_ok ? "badge-pass" : "badge-fail"}">${n.ampacity_ok ? `${n.ipc2221_ampacity_a.toFixed(1)}A ✓` : "OVER!"}</span></td>
      </tr>`;
    })
    .join("");
  const box = el("net-integrity-table");
  box.innerHTML =
    `<table class="eng-table"><thead><tr><th>Net</th><th>V</th><th>I</th><th>Len</th><th>Z₀</th><th>IPC-2221</th></tr></thead><tbody>${netRows}</tbody></table>`;

  for (const row of box.querySelectorAll("tr[data-net-hl]")) {
    row.onclick = () => {
      const name = row.dataset.netHl;
      state.highlightedNet = state.highlightedNet === name ? null : name;
      state.engine.set_render_settings_json(JSON.stringify({ highlighted_net: state.highlightedNet || "" }));
      renderNetTree();
      renderStackupAndNetsPanel();
      if (state.highlightedNet) setWhisper(`Highlighted net ${state.highlightedNet}`);
    };
  }
}

function refreshFemAndSparam() {
  if (!state.engine || !state.circuit) return;
  state.femResult = JSON.parse(state.engine.solve_thermal_pdn_fem_json());
  const net = el("sparam-net-select")?.value || state.circuit.nets[0]?.name || "VCC";
  state.sparamResult = JSON.parse(state.engine.run_sparameter_sweep_json(net, 50.0));
  state.tdrResult = JSON.parse(state.engine.run_tdr_analysis_json(net));
  state.eyeResult = JSON.parse(state.engine.simulate_eye_diagram_json(net, 1.25));
  drawFemFieldCanvas();
  drawRfSiCanvas();
}

function renderEnclosureFitPanel(repOverride = null) {
  const box = el("enc-fit-box");
  if (!box || !state.engine) return;
  const rep = repOverride || JSON.parse(state.engine.get_enclosure_fit_json());
  if (rep.passed) {
    box.innerHTML = `<span class="badge-pass">FIT PASSED ✓</span> · Tallest: ${rep.tallest_component_id} (${rep.max_component_height_mm.toFixed(1)}mm)<br/>Ceiling headroom: +${rep.min_ceiling_clearance_mm.toFixed(1)}mm clearance`;
  } else {
    const first = rep.violations[0];
    box.innerHTML = `<span class="badge-fail">COLLISION (${rep.violations.length})</span> · ${first.code}<br/>${first.message}`;
  }
}

function renderEcoDiffPanel() {
  const sum = el("eco-diff-summary");
  const list = el("eco-diff-list");
  if (!sum || !list || !state.engine) return;
  let full = null;
  let d = null;
  if (typeof state.engine.get_full_eco_diff_json === "function") {
    full = JSON.parse(state.engine.get_full_eco_diff_json());
    d = full.eco;
  } else {
    d = JSON.parse(state.engine.get_eco_diff_json());
  }
  if (!d || (d.total_changes === 0 && Math.abs(d.copper_delta_mm) < 0.2 && d.via_delta === 0)) {
    const hashTag = full ? ` · <span class="badge-pass">IDENTICAL</span>` : "";
    sum.innerHTML = `Clean — 0 changes vs ECO baseline snapshot.${hashTag}`;
    list.innerHTML = "";
    return;
  }
  const cSign = d.copper_delta_mm >= 0 ? "+" : "";
  const bSign = d.bom_cost_delta_usd >= 0 ? "+" : "";
  const impactHtml = full
    ? ` · <span class="${full.impact_class === "ELECTRICAL_CHANGE" ? "badge-warn" : "badge-pass"}">${full.impact_class === "LAYOUT_OR_METADATA_ONLY" ? "LAYOUT ONLY" : full.impact_class}</span>`
    : "";
  sum.innerHTML = `<strong>${d.total_changes} ECO change${d.total_changes === 1 ? "" : "s"}</strong>${impactHtml} (+${d.components_added} ~${d.components_modified} -${d.components_removed} parts)<br/>Copper: ${cSign}${d.copper_delta_mm.toFixed(1)}mm · Vias: ${d.via_delta >= 0 ? "+" : ""}${d.via_delta} · BOM: ${bSign}$${d.bom_cost_delta_usd.toFixed(2)}`;
  list.innerHTML = d.changes
    .slice(0, 12)
    .map(
      (c) => `<div class="drc-row ${c.kind}"><span class="drc-code">${c.kind === "added" ? "+" : c.kind === "removed" ? "-" : "~"} ${c.target}</span><span>${c.detail}</span></div>`,
    )
    .join("");
}

function drawRfSiCanvas() {
  if (state.rfMode === "tdr") {
    drawTdrCanvas();
  } else if (state.rfMode === "eye") {
    drawEyeCanvas();
  } else {
    drawSParamCanvas();
  }
}

function drawTdrCanvas() {
  const tdr = state.tdrResult;
  const canvas = el("sparam-canvas");
  if (!tdr || !canvas || !tdr.points?.length) return;
  const rect = canvas.parentElement.getBoundingClientRect();
  if (rect.width < 20) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(rect.width * dpr);
  canvas.height = Math.round(rect.height * dpr);
  const ctx = canvas.getContext("2d");
  const w = canvas.width, h = canvas.height;
  const dark = state.prefs.darkCharts;
  ctx.fillStyle = dark ? "#0a0f18" : "#fbfbf9";
  ctx.fillRect(0, 0, w, h);

  const padL = 36 * dpr, padR = 12 * dpr, padT = 14 * dpr, padB = 20 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;
  const zMin = Math.max(10, Math.floor((tdr.min_z_ohms - 8) / 5) * 5);
  const zMax = Math.ceil((tdr.max_z_ohms + 10) / 5) * 5;
  const mapX = (i) => padL + (i / (tdr.points.length - 1)) * pw;
  const mapZ = (z) => padT + ((zMax - z) / Math.max(1, zMax - zMin)) * ph;

  ctx.strokeStyle = dark ? "rgba(148,163,184,0.13)" : "#e8e8e3";
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = Math.round(padT + (ph * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
  }

  if (50 >= zMin && 50 <= zMax) {
    ctx.save();
    ctx.setLineDash([4 * dpr, 3 * dpr]);
    ctx.strokeStyle = dark ? "rgba(251,191,36,0.45)" : "rgba(26,26,26,0.35)";
    const y50 = mapZ(50);
    ctx.beginPath(); ctx.moveTo(padL, y50); ctx.lineTo(padL + pw, y50); ctx.stroke();
    ctx.restore();
  }

  const grad = ctx.createLinearGradient(0, padT, 0, padT + ph);
  grad.addColorStop(0, dark ? "rgba(251,113,133,0.22)" : "rgba(220,56,38,0.14)");
  grad.addColorStop(1, "rgba(220,56,38,0)");
  ctx.beginPath();
  tdr.points.forEach((p, i) => {
    const x = mapX(i), y = mapZ(p.impedance_ohms);
    if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.lineTo(padL + pw, padT + ph);
  ctx.lineTo(padL, padT + ph);
  ctx.closePath();
  ctx.fillStyle = grad;
  ctx.fill();

  ctx.strokeStyle = dark ? "#fb7185" : "#dc3826";
  ctx.lineWidth = 2.0 * dpr;
  ctx.beginPath();
  tdr.points.forEach((p, i) => {
    const x = mapX(i), y = mapZ(p.impedance_ohms);
    if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.stroke();

  ctx.font = `600 ${9 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = dark ? "#94a3b8" : "#787873";
  ctx.fillText(`${zMax}Ω`, 4 * dpr, padT + 7 * dpr);
  ctx.fillText(`${zMin}Ω`, 4 * dpr, padT + ph);
  ctx.fillText("0mm", padL, h - 5 * dpr);
  ctx.fillText(`${tdr.length_mm.toFixed(0)}mm`, padL + pw - 28 * dpr, h - 5 * dpr);

  el("sparam-stats-line").textContent =
    `TDR ${tdr.net_name}: Z₀=${tdr.nominal_z0_ohms.toFixed(1)}Ω · Range ${tdr.min_z_ohms.toFixed(1)}–${tdr.max_z_ohms.toFixed(1)}Ω · ${tdr.via_count} vias`;
}

function drawEyeCanvas() {
  const eye = state.eyeResult;
  const canvas = el("sparam-canvas");
  if (!eye || !canvas || !eye.traces_v?.length) return;
  const rect = canvas.parentElement.getBoundingClientRect();
  if (rect.width < 20) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(rect.width * dpr);
  canvas.height = Math.round(rect.height * dpr);
  const ctx = canvas.getContext("2d");
  const w = canvas.width, h = canvas.height;
  const dark = state.prefs.darkCharts;
  ctx.fillStyle = dark ? "#0a0f18" : "#fbfbf9";
  ctx.fillRect(0, 0, w, h);

  const padL = 36 * dpr, padR = 12 * dpr, padT = 14 * dpr, padB = 20 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;
  const mapY = (v) => padT + ((1.15 - v) / 1.3) * ph;

  ctx.strokeStyle = dark ? "rgba(148,163,184,0.13)" : "#e8e8e3";
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = Math.round(padT + (ph * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
  }

  ctx.strokeStyle = dark ? "rgba(56, 189, 248, 0.36)" : "rgba(29, 78, 216, 0.34)";
  ctx.lineWidth = 1.25 * dpr;
  for (const tr of eye.traces_v) {
    ctx.beginPath();
    for (let i = 0; i < tr.length; i++) {
      const x = padL + (i / (tr.length - 1)) * pw;
      const y = mapY(tr[i]);
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.stroke();
  }

  const mx = padL + pw * 0.26;
  const my = mapY(0.5);
  const rx = pw * 0.14;
  const ry = ph * 0.16;
  ctx.fillStyle = eye.mask_passed
    ? (dark ? "rgba(52, 211, 153, 0.16)" : "rgba(21, 128, 61, 0.12)")
    : (dark ? "rgba(251, 113, 133, 0.20)" : "rgba(220, 56, 38, 0.16)");
  ctx.strokeStyle = eye.mask_passed ? (dark ? "#34d399" : "#15803d") : (dark ? "#fb7185" : "#dc3826");
  ctx.lineWidth = 1.5 * dpr;
  ctx.beginPath();
  ctx.moveTo(mx - rx, my);
  ctx.lineTo(mx - rx * 0.5, my - ry);
  ctx.lineTo(mx + rx * 0.5, my - ry);
  ctx.lineTo(mx + rx, my);
  ctx.lineTo(mx + rx * 0.5, my + ry);
  ctx.lineTo(mx - rx * 0.5, my + ry);
  ctx.closePath();
  ctx.fill();
  ctx.stroke();

  ctx.font = `600 ${9 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = "#787873";
  ctx.fillText("1.0V", 4 * dpr, mapY(1.0) + 3 * dpr);
  ctx.fillText("0.0V", 4 * dpr, mapY(0.0) + 3 * dpr);
  ctx.fillText("0 UI", padL, h - 5 * dpr);
  ctx.fillText("1.0 UI", padL + pw * 0.46, h - 5 * dpr);
  ctx.fillText("2.0 UI", padL + pw - 28 * dpr, h - 5 * dpr);

  el("sparam-stats-line").innerHTML =
    `PRBS-7 @ ${eye.bit_rate_gbps.toFixed(2)}Gbps: Height ${eye.eye_height_mv.toFixed(0)}mV · Width ${eye.eye_width_ui.toFixed(2)}UI · Tr ${eye.rise_time_ps.toFixed(0)}ps · <strong class="${eye.mask_passed ? "badge-pass" : "badge-fail"}">${eye.mask_passed ? "MASK PASS ✓" : "MASK FAIL"}</strong>`;
}

function infernoColorCss(t) {
  const x = Math.min(1, Math.max(0, t));
  const stops = [
    [247, 247, 245], // Swiss archival light base
    [253, 212, 158],
    [239, 101, 72],
    [215, 48, 31],
    [127, 0, 0],
  ];
  const f = x * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(f));
  const u = f - i;
  const r = Math.round(stops[i][0] + (stops[i + 1][0] - stops[i][0]) * u);
  const g = Math.round(stops[i][1] + (stops[i + 1][1] - stops[i][1]) * u);
  const b = Math.round(stops[i][2] + (stops[i + 1][2] - stops[i][2]) * u);
  return `rgb(${r},${g},${b})`;
}

function pdnColorCss(t) {
  const x = Math.min(1, Math.max(0, t));
  const stops = [
    [245, 249, 255],
    [147, 197, 253],
    [37, 99, 235],
    [124, 58, 237],
    [220, 56, 38],
  ];
  const f = x * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(f));
  const u = f - i;
  const r = Math.round(stops[i][0] + (stops[i + 1][0] - stops[i][0]) * u);
  const g = Math.round(stops[i][1] + (stops[i + 1][1] - stops[i][1]) * u);
  const b = Math.round(stops[i][2] + (stops[i + 1][2] - stops[i][2]) * u);
  return `rgb(${r},${g},${b})`;
}

function drawFemFieldCanvas() {
  const fem = state.femResult;
  const canvas = el("fem-canvas");
  if (!fem || !canvas) return;
  const rect = canvas.parentElement.getBoundingClientRect();
  if (rect.width < 20) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(rect.width * dpr);
  canvas.height = Math.round(rect.height * dpr);
  const ctx = canvas.getContext("2d");
  const w = canvas.width, h = canvas.height;

  ctx.fillStyle = "#fbfbf9";
  ctx.fillRect(0, 0, w, h);

  const isPdn = state.femMode === "pdn";
  const grid = isPdn ? fem.ir_drop_grid_mv : fem.temp_grid_c;
  const vMin = isPdn ? 0 : fem.min_temp_c;
  const vMax = Math.max(vMin + 1e-4, isPdn ? fem.max_ir_drop_mv : fem.max_temp_c);

  const pad = 10 * dpr;
  const gw = w - pad * 2;
  const gh = h - pad * 2;
  const cw = gw / fem.nx;
  const ch = gh / fem.ny;

  for (let y = 0; y < fem.ny; y++) {
    for (let x = 0; x < fem.nx; x++) {
      const val = grid[y * fem.nx + x];
      const norm = (val - vMin) / (vMax - vMin);
      ctx.fillStyle = isPdn ? pdnColorCss(norm) : infernoColorCss(norm);
      ctx.fillRect(pad + x * cw, pad + y * ch, cw + 0.6, ch + 0.6);
    }
  }

  // Board outline & component footprint overlays
  ctx.strokeStyle = "#1a1a1a";
  ctx.lineWidth = 1 * dpr;
  ctx.strokeRect(pad, pad, gw, gh);

  for (const comp of state.circuit.components) {
    const ux = (comp.position_mm.x + fem.board_width_mm * 0.5) / fem.board_width_mm;
    const uy = (comp.position_mm.y + fem.board_height_mm * 0.5) / fem.board_height_mm;
    const cx = pad + ux * gw;
    const cy = pad + uy * gh;
    ctx.fillStyle = "rgba(26,26,26,0.75)";
    ctx.fillRect(cx - 2.2 * dpr, cy - 2.2 * dpr, 4.4 * dpr, 4.4 * dpr);
  }

  // Mark peak hotspot crosshair in thermal mode
  if (!isPdn) {
    const hx = pad + ((fem.hotspot_mm[0] + fem.board_width_mm * 0.5) / fem.board_width_mm) * gw;
    const hy = pad + ((fem.hotspot_mm[1] + fem.board_height_mm * 0.5) / fem.board_height_mm) * gh;
    ctx.strokeStyle = "#ffffff";
    ctx.lineWidth = 1.5 * dpr;
    ctx.beginPath();
    ctx.arc(hx, hy, 5.5 * dpr, 0, Math.PI * 2);
    ctx.stroke();
  }

  el("fem-stats-line").innerHTML = isPdn
    ? `<strong>PDN 2D Plane PDE</strong> (${fem.nx}×${fem.ny} mesh)<br/>Max IR Drop: ${fem.max_ir_drop_mv.toFixed(2)} mV · Peak J: ${fem.max_current_density_a_mm2.toFixed(2)} A/mm²`
    : `<strong>FEM Thermal PDE</strong> (k_eff=${fem.copper_conductivity_w_mk.toFixed(0)} W/m·K)<br/>Board: ${fem.min_temp_c.toFixed(1)}–${fem.max_temp_c.toFixed(1)}°C · Hotspot (${fem.hotspot_mm[0].toFixed(0)}, ${fem.hotspot_mm[1].toFixed(0)})mm`;
}

function drawSParamCanvas() {
  const sp = state.sparamResult;
  const canvas = el("sparam-canvas");
  if (!sp || !canvas || !sp.points?.length) return;
  const rect = canvas.parentElement.getBoundingClientRect();
  if (rect.width < 20) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(rect.width * dpr);
  canvas.height = Math.round(rect.height * dpr);
  const ctx = canvas.getContext("2d");
  const w = canvas.width, h = canvas.height;
  const dark = state.prefs.darkCharts;
  ctx.fillStyle = dark ? "#0a0f18" : "#fbfbf9";
  ctx.fillRect(0, 0, w, h);

  const padL = 36 * dpr, padR = 12 * dpr, padT = 14 * dpr, padB = 20 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;

  ctx.strokeStyle = dark ? "rgba(148,163,184,0.13)" : "#e8e8e3";
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = Math.round(padT + (ph * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
  }
  const mapX = (idx) => padL + (idx / (sp.points.length - 1)) * pw;
  const mapY = (db) => padT + ((0 - Math.max(-40, Math.min(0, db))) / 40) * ph;

  ctx.strokeStyle = dark ? "#fb7185" : "#dc3826";
  ctx.lineWidth = 1.75 * dpr;
  ctx.beginPath();
  sp.points.forEach((p, i) => {
    const x = mapX(i), y = mapY(p.s11_db);
    if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.stroke();

  ctx.strokeStyle = dark ? "#38bdf8" : "#1d4ed8";
  ctx.lineWidth = 1.95 * dpr;
  ctx.beginPath();
  sp.points.forEach((p, i) => {
    const x = mapX(i), y = mapY(p.s21_db);
    if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.stroke();

  ctx.font = `600 ${9 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = dark ? "#94a3b8" : "#787873";
  ctx.fillText("0dB", 4 * dpr, padT + 7 * dpr);
  ctx.fillText("-40dB", 2 * dpr, padT + ph);
  ctx.fillText("1MHz", padL, h - 5 * dpr);
  ctx.fillText("1GHz", padL + pw * 0.68, h - 5 * dpr);
  ctx.fillText("5GHz", padL + pw - 26 * dpr, h - 5 * dpr);

  ctx.fillStyle = dark ? "#38bdf8" : "#1d4ed8";
  ctx.fillText("S21", padL + 6 * dpr, padT + 10 * dpr);
  ctx.fillStyle = dark ? "#fb7185" : "#dc3826";
  ctx.fillText("S11", padL + 30 * dpr, padT + 10 * dpr);

  el("sparam-stats-line").textContent =
    `${sp.net_name}: Z₀=${sp.z0_ohms.toFixed(1)}Ω · L=${sp.length_mm.toFixed(0)}mm · S21@1GHz=${sp.insertion_loss_1ghz_db.toFixed(2)}dB · Worst S11=${sp.worst_s11_db.toFixed(1)}dB`;
}

function renderBomPanel() {
  const bom = state.bom;
  if (!bom) return;
  el("bom-summary-line").innerHTML =
    `${bom.total_components} parts (${bom.unique_lines} unique) · 5-PCB Fab: $${bom.pcb_fab_5pc_usd.toFixed(2)}<br/>` +
    `Unit BOM: <strong>1× $${bom.estimated_bom_cost_usd.toFixed(2)}</strong> · 10× $${bom.estimated_10pc_unit_usd.toFixed(2)} · 100× $${bom.estimated_100pc_unit_usd.toFixed(2)}`;
  const rows = bom.lines
    .map(
      (l) => `<tr><td>${l.quantity}</td><td><strong>${l.designators.join(", ")}</strong></td><td>${l.part_number}<br/><span class="muted-sm">${l.lcsc_part} · ${(l.stock_qty / 1000).toFixed(0)}k</span></td><td>${l.value}</td><td>$${l.extended_cost_usd.toFixed(2)}</td></tr>`,
    )
    .join("");
  el("bom-content").innerHTML = `<table class="eng-table"><thead><tr><th>Qty</th><th>Ref</th><th>MPN / LCSC</th><th>Val</th><th>Ext</th></tr></thead><tbody>${rows}</tbody></table>`;
}

function renderMonteCarloTable() {
  const mc = state.mcResult;
  if (!mc) return;
  const rows = [mc.total_power, mc.peak_temperature, ...mc.net_stats.slice(0, 5)]
    .map(
      (s) => `<tr><td><strong>${s.name}</strong></td><td>${s.nominal.toFixed(2)}</td><td>${s.min.toFixed(2)}–${s.max.toFixed(2)}</td><td>±${s.std_dev.toFixed(3)}</td></tr>`,
    )
    .join("");
  el("mc-table").innerHTML = `<table class="eng-table"><thead><tr><th>Metric</th><th>Nom</th><th>Min–Max</th><th>σ</th></tr></thead><tbody>${rows}</tbody></table>`;
}

function drawParametricSweep() {
  const res = state.sweepResult;
  const canvas = el("sweep-canvas");
  if (!res || !res.points?.length) return;
  const rect = canvas.parentElement.getBoundingClientRect();
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(120, Math.round(rect.width * dpr));
  const h = Math.max(80, Math.round(rect.height * dpr));
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  const dark = state.prefs.darkCharts;
  ctx.fillStyle = dark ? "#0a0f18" : "#fbfbf9";
  ctx.fillRect(0, 0, w, h);

  const padL = 42 * dpr, padR = 14 * dpr, padT = 18 * dpr, padB = 20 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;
  const xMin = res.points[0].param_value;
  const xMax = res.points[res.points.length - 1].param_value;
  const iMax = Math.max(1, ...res.points.map((p) => p.component_current_ma)) * 1.12;
  const tMax = Math.max(40, ...res.points.map((p) => p.peak_temperature_c)) * 1.12;

  ctx.strokeStyle = dark ? "rgba(148,163,184,0.13)" : "#e8e8e3";
  for (let i = 0; i <= 4; i++) {
    const y = Math.round(padT + (ph * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(w - padR, y); ctx.stroke();
  }

  ctx.strokeStyle = dark ? "#38bdf8" : "#1d4ed8";
  ctx.lineWidth = 2.1 * dpr;
  ctx.beginPath();
  res.points.forEach((p, idx) => {
    const x = padL + ((p.param_value - xMin) / Math.max(1e-6, xMax - xMin)) * pw;
    const y = padT + (1 - p.component_current_ma / iMax) * ph;
    if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.stroke();

  ctx.strokeStyle = dark ? "#fb7185" : "#dc3826";
  ctx.lineWidth = 1.75 * dpr;
  ctx.beginPath();
  res.points.forEach((p, idx) => {
    const x = padL + ((p.param_value - xMin) / Math.max(1e-6, xMax - xMin)) * pw;
    const y = padT + (1 - p.peak_temperature_c / tMax) * ph;
    if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.stroke();

  ctx.font = `600 ${9.5 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = dark ? "#38bdf8" : "#1d4ed8"; ctx.fillText(`I(${res.component_id}) max ${iMax.toFixed(0)}mA`, padL, 12 * dpr);
  ctx.fillStyle = dark ? "#fb7185" : "#dc3826"; ctx.fillText(`Temp max ${tMax.toFixed(0)}°C`, padL + 135 * dpr, 12 * dpr);
  ctx.fillStyle = dark ? "#94a3b8" : "#787873";
  ctx.fillText(`${xMin.toFixed(0)}${res.unit}`, padL, h - 5 * dpr);
  ctx.fillText(`${xMax.toFixed(0)}${res.unit}`, w - padR - 40 * dpr, h - 5 * dpr);
}

function renderSchematicSvg() {
  const svg = el("schematic-svg");
  if (!state.circuit) return;
  const bw = state.circuit.board.width_mm || 92;
  const bh = state.circuit.board.height_mm || 64;
  const pad = 12;
  applySchematicViewBox();

  const volts = state.lastFrame?.node_voltages_v || {};
  const states = state.lastFrame?.component_states || {};
  const sel = state.engine.selected_component();
  const hlNet = state.highlightedNet || null;

  const layerColor = (layer) => {
    const l = String(layer || "top").toLowerCase();
    if (l === "inner1") return "#18a07a";
    if (l === "inner2") return "#d4831a";
    if (l === "bottom") return "#3672b5";
    return "#c96f32";
  };
  const layerDash = (layer) => {
    const l = String(layer || "top").toLowerCase();
    if (l === "inner1") return "2.2,1.0";
    if (l === "inner2") return "2.4,0.8,0.6,0.8";
    if (l === "bottom") return "1.2,0.8";
    return "none";
  };
  const wireColor = (net, layer) => {
    if (hlNet && net === hlNet) return "#dc3826";
    if (state.schColorMode === "layer") return layerColor(layer);
    if (!net || net.toUpperCase() === "GND") return "#a3a39e";
    const v = volts[net] ?? 0;
    if (v > 4.0) return "#dc3826";
    if (v > 0.2) return "#1d4ed8";
    return "#52524e";
  };

  const bStyle = state.circuit.board.style || "pcb";
  const gridStep = bStyle === "breadboard" || bStyle === "perfboard" ? 2.54 : 5;
  let out = `<defs>
    <pattern id="schgrid" width="${gridStep}" height="${gridStep}" patternUnits="userSpaceOnUse"><path d="M ${gridStep} 0 L 0 0 0 ${gridStep}" fill="none" stroke="#efefec" stroke-width="0.22"/></pattern>
    <pattern id="ko-hatch-rf" width="3.2" height="3.2" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="3.2" stroke="#d97706" stroke-width="0.55" opacity="0.65"/></pattern>
    <pattern id="ko-hatch-cu" width="3.2" height="3.2" patternUnits="userSpaceOnUse" patternTransform="rotate(45)"><line x1="0" y1="0" x2="0" y2="3.2" stroke="#dc2626" stroke-width="0.55" opacity="0.65"/></pattern>
  </defs>`;
  out += `<rect x="${-bw * 3}" y="${-bh * 3}" width="${bw * 6}" height="${bh * 6}" fill="url(#schgrid)"/>`;

  if (bStyle === "breadboard") {
    // 2D Solderless Breadboard with power rails, central DIP channel & 2.54mm tie-holes
    out += `<rect x="${-bw / 2 - 2}" y="${-bh / 2 - 2}" width="${bw + 4}" height="${bh + 4}" rx="2" fill="#faf9f4" stroke="#c8c6be" stroke-width="0.6" />`;
    out += `<rect x="${-bw / 2 - 1.4}" y="-1.7" width="${bw + 2.8}" height="3.4" fill="#eceae2" stroke="#d5d3ca" stroke-width="0.3" />`;
    const rOut = bh * 0.5 - 0.8;
    const rIn = bh * 0.5 - 6.6;
    out += `<line x1="${-bw / 2 + 2}" y1="${-rOut}" x2="${bw / 2 - 2}" y2="${-rOut}" stroke="#dc3826" stroke-width="0.55"/>`;
    out += `<line x1="${-bw / 2 + 2}" y1="${-rIn}" x2="${bw / 2 - 2}" y2="${-rIn}" stroke="#1d4ed8" stroke-width="0.55"/>`;
    out += `<line x1="${-bw / 2 + 2}" y1="${rIn}" x2="${bw / 2 - 2}" y2="${rIn}" stroke="#dc3826" stroke-width="0.55"/>`;
    out += `<line x1="${-bw / 2 + 2}" y1="${rOut}" x2="${bw / 2 - 2}" y2="${rOut}" stroke="#1d4ed8" stroke-width="0.55"/>`;
    const cols = Math.min(34, Math.floor((bw - 6) / 2.54));
    const x0 = -((cols - 1) * 2.54) / 2;
    for (let c = 0; c < cols; c++) {
      const x = x0 + c * 2.54;
      for (let r = 0; r < 5; r++) {
        const y = 3.81 + r * 2.54;
        if (y < rIn - 1.2) {
          out += `<rect x="${(x - 0.32).toFixed(2)}" y="${(-y - 0.32).toFixed(2)}" width="0.64" height="0.64" fill="#3b3b38" opacity="0.55"/>`;
          out += `<rect x="${(x - 0.32).toFixed(2)}" y="${(y - 0.32).toFixed(2)}" width="0.64" height="0.64" fill="#3b3b38" opacity="0.55"/>`;
        }
      }
    }
  } else if (bStyle === "perfboard") {
    out += `<rect x="${-bw / 2}" y="${-bh / 2}" width="${bw}" height="${bh}" rx="1.5" fill="#f3e6cf" stroke="#b98a4c" stroke-width="0.6" />`;
    const cols = Math.min(32, Math.floor((bw - 8) / 2.54));
    const rows = Math.min(20, Math.floor((bh - 8) / 2.54));
    const x0 = -((cols - 1) * 2.54) / 2;
    const y0 = -((rows - 1) * 2.54) / 2;
    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        out += `<circle cx="${(x0 + c * 2.54).toFixed(2)}" cy="${(y0 + r * 2.54).toFixed(2)}" r="0.62" fill="none" stroke="#c87b3c" stroke-width="0.28" opacity="0.65"/>`;
      }
    }
  } else if (bStyle === "flex_fpc") {
    out += `<rect x="${-bw / 2 - 9}" y="${-bh * 0.24}" width="10" height="${bh * 0.48}" rx="1" fill="#f7dca8" stroke="#c27a1e" stroke-width="0.5" />`;
    out += `<rect x="${-bw / 2}" y="${-bh / 2}" width="${bw}" height="${bh}" rx="1.5" fill="#fdf1d6" stroke="#c98020" stroke-width="0.55" />`;
    for (let i = 0; i < 10; i++) {
      const fy = -bh * 0.2 + (i / 9) * (bh * 0.4);
      out += `<line x1="${-bw / 2 - 8.2}" y1="${fy.toFixed(2)}" x2="${-bw / 2 - 1.2}" y2="${fy.toFixed(2)}" stroke="#ca8a04" stroke-width="0.75"/>`;
    }
  } else {
    const customOutline = state.circuit.board.outline || [];
    if (customOutline.length >= 3) {
      const pts = customOutline.map((p) => `${Number(p[0]).toFixed(2)},${Number(p[1]).toFixed(2)}`).join(" ");
      out += `<polygon points="${pts}" fill="rgba(255,255,255,0.86)" stroke="#b45309" stroke-width="0.65" />`;
    } else {
      out += `<rect x="${-bw / 2}" y="${-bh / 2}" width="${bw}" height="${bh}" rx="1.5" fill="rgba(255,255,255,0.8)" stroke="#d6d6d0" stroke-width="0.5" />`;
    }
  }

  // Pillar 6: Net-bound Polygon Copper Pour Zones (`board.zones[]`) on 2D Schematic
  for (const z of state.circuit.board.zones || []) {
    if (!z.outline || z.outline.length < 3) continue;
    const zl = String(z.layer || "top").toLowerCase();
    if (zl === "top" && !state.layers.top) continue;
    if (zl === "inner1" && !state.layers.inner1) continue;
    if (zl === "inner2" && !state.layers.inner2) continue;
    if (zl === "bottom" && !state.layers.bot) continue;
    const col = layerColor(zl);
    const pts = z.outline.map((p) => `${Number(p[0]).toFixed(2)},${Number(p[1]).toFixed(2)}`).join(" ");
    const cx = z.outline.reduce((a, p) => a + Number(p[0]), 0) / z.outline.length;
    const cy = z.outline.reduce((a, p) => a + Number(p[1]), 0) / z.outline.length;
    out += `<g class="sch-zone">
      <polygon points="${pts}" fill="${col}" fill-opacity="0.14" stroke="${col}" stroke-width="0.45" stroke-dasharray="2,1"/>
      <text x="${cx.toFixed(2)}" y="${cy.toFixed(2)}" text-anchor="middle" font-size="2.0" font-family="ui-monospace,monospace" font-weight="600" fill="${col}" opacity="0.85">${escapeHtml(z.id)} (${escapeHtml(z.net)} · ${escapeHtml(zl.toUpperCase())})</text>
    </g>`;
  }

  // Pillar 6: Internal PCB Milling Cutouts (`board.cutouts[]`) on 2D Schematic
  for (const cut of state.circuit.board.cutouts || []) {
    const x = cut.center_mm.x - cut.width_mm * 0.5;
    const y = cut.center_mm.y - cut.height_mm * 0.5;
    const stroke = cut.plated ? "#ca8a04" : "#334155";
    out += `<g class="sch-cutout">
      <rect x="${x.toFixed(2)}" y="${y.toFixed(2)}" width="${cut.width_mm.toFixed(2)}" height="${cut.height_mm.toFixed(2)}" rx="0.4" fill="#18181b" fill-opacity="0.18" stroke="${stroke}" stroke-width="0.65"/>
      <text x="${cut.center_mm.x.toFixed(2)}" y="${(cut.center_mm.y + 0.8).toFixed(2)}" text-anchor="middle" font-size="1.9" font-family="ui-monospace,monospace" font-weight="700" fill="${stroke}">${escapeHtml(cut.id)} · SLOT</text>
    </g>`;
  }

  // Altium RF Antenna / Copper / Courtyard Keepout Zones on 2D Schematic
  for (const kz of state.circuit.board.keepouts || []) {
    const x = kz.center_mm.x - kz.width_mm * 0.5;
    const y = kz.center_mm.y - kz.height_mm * 0.5;
    const isCu = kz.kind === "copper_keepout";
    const stroke = isCu ? "#dc2626" : kz.kind === "courtyard_keepout" ? "#7c3aed" : "#d97706";
    const pat = isCu ? "url(#ko-hatch-cu)" : "url(#ko-hatch-rf)";
    out += `<g class="sch-keepout">
      <rect x="${x.toFixed(2)}" y="${y.toFixed(2)}" width="${kz.width_mm.toFixed(2)}" height="${kz.height_mm.toFixed(2)}" rx="0.6" fill="${pat}" stroke="${stroke}" stroke-width="0.55" stroke-dasharray="1.6,0.9"/>
      <text x="${kz.center_mm.x.toFixed(2)}" y="${(kz.center_mm.y + 0.9).toFixed(2)}" text-anchor="middle" font-size="2.1" font-family="ui-monospace,monospace" font-weight="700" fill="${stroke}">${escapeHtml(kz.id)} · ${escapeHtml(kz.kind === "rf_antenna" ? "RF KO" : isCu ? "CU KO" : "CY KO")}</text>
    </g>`;
  }

  // Explicit Plated / NPTH Mounting Holes on 2D Schematic
  for (const mh of state.circuit.board.mounting_holes || []) {
    const mx = mh.position_mm.x;
    const my = mh.position_mm.y;
    const rPad = (mh.pad_mm || 6.2) * 0.5;
    const rDrill = (mh.drill_mm || 3.2) * 0.5;
    const rClear = rPad + 1.2;
    out += `<g class="sch-mhole">
      <circle cx="${mx.toFixed(2)}" cy="${my.toFixed(2)}" r="${rClear.toFixed(2)}" fill="none" stroke="#94a3b8" stroke-width="0.28" stroke-dasharray="1.0,0.8"/>
      <circle cx="${mx.toFixed(2)}" cy="${my.toFixed(2)}" r="${rPad.toFixed(2)}" fill="${mh.plated ? "#eab308" : "#cbd5e1"}" fill-opacity="0.35" stroke="${mh.plated ? "#b45309" : "#64748b"}" stroke-width="0.42"/>
      <circle cx="${mx.toFixed(2)}" cy="${my.toFixed(2)}" r="${rDrill.toFixed(2)}" fill="#18181b" stroke="#09090b" stroke-width="0.25"/>
      <text x="${mx.toFixed(2)}" y="${(my + rClear + 2.1).toFixed(2)}" text-anchor="middle" font-size="1.8" font-family="ui-monospace,monospace" font-weight="700" fill="#78716c">${escapeHtml(mh.id)}</text>
    </g>`;
  }

  // Pillar 8: First-Class ENIG Gold DFT / ICT / Lab DSO Testpoint Pads (`board.testpoints[]`)
  for (const tp of state.circuit.board.testpoints || []) {
    const tx = Number(tp.position_mm?.x ?? 0);
    const ty = Number(tp.position_mm?.y ?? 0);
    const r = Math.max(0.45, Number(tp.diameter_mm || 1.2) * 0.5);
    const isSel = state.highlightedNet && state.highlightedNet === tp.net;
    out += `<g class="sch-testpoint" data-net="${escapeHtml(tp.net)}">
      <circle cx="${tx.toFixed(2)}" cy="${ty.toFixed(2)}" r="${(r + 0.45).toFixed(2)}" fill="none" stroke="${isSel ? "#06b6d4" : "#94a3b8"}" stroke-width="0.32" stroke-dasharray="0.9,0.5"/>
      <circle cx="${tx.toFixed(2)}" cy="${ty.toFixed(2)}" r="${r.toFixed(2)}" fill="#facc15" fill-opacity="0.88" stroke="#a16207" stroke-width="0.38"/>
      <text x="${tx.toFixed(2)}" y="${(ty - r - 1.1).toFixed(2)}" text-anchor="middle" font-size="1.85" font-family="ui-monospace,monospace" font-weight="700" fill="#ca8a04">${escapeHtml(tp.id)} (${escapeHtml(tp.net)})</text>
    </g>`;
  }

  // Pillar 9: Off-Board Connectors (`connectors[]`) & Shielded Cable Harnesses (`harnesses[]`)
  const connById = new Map();
  for (const cn of state.circuit.connectors || []) {
    connById.set(cn.id, cn);
    const cx = Number(cn.position_mm?.x ?? 0);
    const cy = Number(cn.position_mm?.y ?? 0);
    const np = Math.max(2, (cn.pins || []).length);
    const hBox = Math.max(5.5, np * 2.5 + 1.8);
    const wBox = 5.2;
    out += `<g class="sch-connector" data-conn-id="${escapeHtml(cn.id)}">
      <rect x="${(cx - wBox * 0.5).toFixed(2)}" y="${(cy - hBox * 0.5).toFixed(2)}" width="${wBox.toFixed(2)}" height="${hBox.toFixed(2)}" rx="0.9" fill="#fef3c7" fill-opacity="0.85" stroke="#b45309" stroke-width="0.45"/>`;
    for (let pi = 0; pi < np; pi++) {
      const py = cy - hBox * 0.5 + 2.0 + pi * ((hBox - 4.0) / Math.max(1, np - 1));
      out += `<circle cx="${cx.toFixed(2)}" cy="${py.toFixed(2)}" r="0.65" fill="#f59e0b" stroke="#78350f" stroke-width="0.25"/>`;
    }
    out += `<text x="${cx.toFixed(2)}" y="${(cy - hBox * 0.5 - 1.2).toFixed(2)}" text-anchor="middle" font-size="1.95" font-family="ui-monospace,monospace" font-weight="700" fill="#b45309">${escapeHtml(cn.id)} (${np}P)</text></g>`;
  }
  const iecHex = { RD: "#dc2626", BK: "#1e293b", BU: "#2563eb", YE: "#eab308", GN: "#16a34a", WH: "#cbd5e1", OG: "#ea580c", VT: "#7c3aed" };
  for (const h of state.circuit.harnesses || []) {
    const wires = h.wires || [];
    let labelMid = null;
    wires.forEach((w, wi) => {
      const fc = connById.get(w.from_connector);
      const tc = connById.get(w.to_connector);
      if (!fc || !tc) return;
      const x1 = Number(fc.position_mm?.x ?? 0);
      const y1 = Number(fc.position_mm?.y ?? 0);
      const x2 = Number(tc.position_mm?.x ?? 0);
      const y2 = Number(tc.position_mm?.y ?? 0);
      const mx = (x1 + x2) * 0.5;
      const my = Math.min(y1, y2) - 8.0 - wi * 1.6;
      if (!labelMid) labelMid = { x: mx, y: my - 1.8 };
      const stroke = iecHex[String(w.color || "BK").toUpperCase()] || "#475569";
      out += `<path class="sch-harness" d="M ${x1.toFixed(2)} ${y1.toFixed(2)} Q ${mx.toFixed(2)} ${my.toFixed(2)} ${x2.toFixed(2)} ${y2.toFixed(2)}" fill="none" stroke="${stroke}" stroke-width="0.65" stroke-dasharray="${h.shielded ? "2.4,0.8" : "none"}" opacity="0.88"><title>${escapeHtml(h.id)}.${escapeHtml(w.id)}: ${escapeHtml(w.from_connector)}.${w.from_pin} -> ${escapeHtml(w.to_connector)}.${w.to_pin} (${escapeHtml(w.net)}, ${w.awg} AWG)</title></path>`;
    });
    if (labelMid) {
      out += `<text class="sch-harness-label" x="${labelMid.x.toFixed(2)}" y="${labelMid.y.toFixed(2)}" text-anchor="middle" font-size="1.9" font-family="ui-monospace,monospace" font-weight="700" fill="#0f766e">${escapeHtml(h.id)} · ${Number(h.length_mm || 0).toFixed(0)}mm · ${wires.length}W${h.shielded ? " (SHLD)" : ""}</text>`;
    }
  }

  // Hierarchical Module Sheet Frames (`modules:` / `uses:` instances)
  const modGroups = new Map();
  for (const c of state.circuit.components) {
    const inst = c.metadata?.module_instance;
    if (!inst) continue;
    let g = modGroups.get(inst);
    if (!g) {
      g = { inst, mod: c.metadata?.module || "module", minX: Infinity, maxX: -Infinity, minY: Infinity, maxY: -Infinity, count: 0 };
      modGroups.set(inst, g);
    }
    g.minX = Math.min(g.minX, c.position_mm.x);
    g.maxX = Math.max(g.maxX, c.position_mm.x);
    g.minY = Math.min(g.minY, c.position_mm.y);
    g.maxY = Math.max(g.maxY, c.position_mm.y);
    g.count++;
  }
  for (const g of modGroups.values()) {
    const x = g.minX - 6.5;
    const y = g.minY - 6.5;
    const w = Math.max(16, g.maxX - g.minX + 13);
    const h = Math.max(14, g.maxY - g.minY + 13);
    const labelTxt = `${g.inst} · ${g.mod}`;
    const pillW = Math.max(14, labelTxt.length * 1.45 + 3.2);
    out += `<g class="sch-mod-block">
      <rect x="${x.toFixed(2)}" y="${y.toFixed(2)}" width="${w.toFixed(2)}" height="${h.toFixed(2)}" rx="1.6" fill="rgba(79,70,229,0.035)" stroke="#6366f1" stroke-width="0.45" stroke-dasharray="2.0,1.2"/>
      <rect x="${(x + 1.2).toFixed(2)}" y="${(y - 2.3).toFixed(2)}" width="${pillW.toFixed(2)}" height="3.2" rx="0.9" fill="#eef2ff" stroke="#6366f1" stroke-width="0.32"/>
      <text x="${(x + 2.4).toFixed(2)}" y="${(y - 0.1).toFixed(2)}" font-size="1.9" font-family="ui-monospace,monospace" font-weight="700" fill="#4338ca">${escapeHtml(labelTxt)}</text>
    </g>`;
  }

  for (const tr of state.circuit.traces) {
    const lyr = String(tr.layer || "top").toLowerCase();
    const lyrVis =
      lyr === "inner1" ? state.layers.inner1 :
      lyr === "inner2" ? state.layers.inner2 :
      lyr === "bottom" ? state.layers.bot : state.layers.top;
    if (!lyrVis) continue;
    const isHl = Boolean(hlNet && tr.net_name === hlNet);
    const dimOp = hlNet && !isHl ? 0.22 : 0.92;
    const col = wireColor(tr.net_name, lyr);

    if (bStyle === "breadboard" && tr.points_mm.length >= 2) {
      const p0 = tr.points_mm[0];
      const p1 = tr.points_mm[tr.points_mm.length - 1];
      const mx = (p0.x + p1.x) * 0.5;
      const my = (p0.y + p1.y) * 0.5 - Math.min(8, Math.hypot(p1.x - p0.x, p1.y - p0.y) * 0.16);
      const d = `M ${p0.x.toFixed(2)} ${p0.y.toFixed(2)} Q ${mx.toFixed(2)} ${my.toFixed(2)} ${p1.x.toFixed(2)} ${p1.y.toFixed(2)}`;
      out += `<path class="sch-trace-hit" data-net="${escAttr(tr.net_name)}" d="${d}" fill="none" stroke="transparent" stroke-width="3.0"><title>Click to cross-probe net ${escapeHtml(tr.net_name)}</title></path>`;
      if (isHl) {
        out += `<path d="${d}" fill="none" stroke="#dc3826" stroke-width="2.4" stroke-linecap="round" opacity="0.24" style="pointer-events:none"/>`;
      }
      out += `<path class="sch-trace" data-net="${escAttr(tr.net_name)}" data-layer="${escAttr(lyr)}" d="${d}" fill="none" stroke="${col}" stroke-width="${isHl ? 1.25 : 0.85}" stroke-linecap="round" opacity="${dimOp}"/>`;
    } else {
      const pts = tr.points_mm.map((p) => `${p.x.toFixed(2)},${p.y.toFixed(2)}`).join(" ");
      const baseW = lyr === "bottom" ? 0.5 : lyr === "inner1" || lyr === "inner2" ? 0.85 : 0.75;
      out += `<polyline class="sch-trace-hit" data-net="${escAttr(tr.net_name)}" points="${pts}" fill="none" stroke="transparent" stroke-width="3.0"><title>Click to cross-probe net ${escapeHtml(tr.net_name)} (${escapeHtml(lyr.toUpperCase())})</title></polyline>`;
      if (isHl) {
        out += `<polyline points="${pts}" fill="none" stroke="#dc3826" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" opacity="0.25" style="pointer-events:none"/>`;
      }
      out += `<polyline class="sch-trace" data-net="${escAttr(tr.net_name)}" data-layer="${escAttr(lyr)}" points="${pts}" fill="none" stroke="${col}" stroke-width="${isHl ? 1.25 : baseW}" stroke-dasharray="${isHl ? "none" : layerDash(lyr)}" stroke-linecap="round" stroke-linejoin="round" opacity="${dimOp}" />`;
      if (isHl && tr.points_mm.length >= 2) {
        const mid = tr.points_mm[Math.floor(tr.points_mm.length / 2)];
        const vVal = volts[tr.net_name] ?? 0;
        const tag = `${tr.net_name} · ${vVal.toFixed(2)}V`;
        const tw = Math.max(12, tag.length * 1.35 + 2.6);
        out += `<g style="pointer-events:none"><rect x="${(mid.x - tw / 2).toFixed(2)}" y="${(mid.y - 3.6).toFixed(2)}" width="${tw.toFixed(2)}" height="3.0" rx="0.9" fill="#dc3826"/><text x="${mid.x.toFixed(2)}" y="${(mid.y - 1.5).toFixed(2)}" text-anchor="middle" font-size="1.8" font-family="ui-monospace,monospace" font-weight="700" fill="#ffffff">${escapeHtml(tag)}</text></g>`;
      }
    }
  }

  // Localized Spatial Noise / EMI Emitter Components on 2D Schematic (Clickable & Selectable!)
  for (const sp of state.circuit.spatial_noise_probes || []) {
    const sx = sp.position_mm.x, sy = sp.position_mm.y, sr = sp.radius_mm || 14;
    const isSel = sel === sp.id;
    const col = !sp.enabled
      ? "#94a3b8"
      : sp.kind === "thermal_hotspot"
        ? "#ef4444"
        : sp.kind === "ground_bounce"
          ? "#a855f7"
          : sp.kind === "esd_zap"
            ? "#06b6d4"
            : "#f97316";
    const selRing = isSel
      ? `<circle cx="${sx.toFixed(2)}" cy="${sy.toFixed(2)}" r="3.4" fill="none" stroke="#dc3826" stroke-width="0.55" stroke-dasharray="1.1,0.7"/>`
      : "";
    out += `<g class="sch-spatial-probe" data-comp="${sp.id}" style="cursor:pointer">
      ${sp.enabled ? `<circle cx="${sx.toFixed(2)}" cy="${sy.toFixed(2)}" r="${sr.toFixed(2)}" fill="${col}" fill-opacity="0.09" stroke="${col}" stroke-width="0.45" stroke-dasharray="1.6,1.1"/>` : ""}
      ${sp.enabled ? `<circle cx="${sx.toFixed(2)}" cy="${sy.toFixed(2)}" r="${(sr * 0.45).toFixed(2)}" fill="none" stroke="${col}" stroke-width="0.35" stroke-dasharray="1.0,0.8" opacity="0.8"/>` : ""}
      ${selRing}
      <circle cx="${sx.toFixed(2)}" cy="${sy.toFixed(2)}" r="1.45" fill="${col}" stroke="#ffffff" stroke-width="0.3"/>
      <text x="${(sx + 2.0).toFixed(2)}" y="${(sy - 1.5).toFixed(2)}" fill="${col}" font-size="2.5" font-family="monospace" font-weight="700">${sp.id} · ${sp.enabled ? `${sp.amplitude_v.toFixed(1)}V` : "OFF"}</text>
    </g>`;
  }

  for (const c of state.circuit.components) {
    const cx = c.position_mm.x, cy = c.position_mm.y;
    const isSel = sel === c.id;
    const st = states[c.id];
    const stroke = isSel ? "#dc3826" : "#1a1a1a";
    const sw = isSel ? 0.65 : 0.42;

    let sym = "";
    if (c.kind === "resistor") {
      sym = `<polyline points="${cx - 3.6},${cy} ${cx - 2.4},${cy - 1.3} ${cx - 1.2},${cy + 1.3} ${cx},${cy - 1.3} ${cx + 1.2},${cy + 1.3} ${cx + 2.4},${cy - 1.3} ${cx + 3.6},${cy}" fill="none" stroke="${stroke}" stroke-width="${sw}" stroke-linejoin="round"/>`;
    } else if (c.kind === "capacitor") {
      sym = `<line x1="${cx - 3.2}" y1="${cy}" x2="${cx - 0.7}" y2="${cy}" stroke="${stroke}" stroke-width="${sw}"/><line x1="${cx + 0.7}" y1="${cy}" x2="${cx + 3.2}" y2="${cy}" stroke="${stroke}" stroke-width="${sw}"/><line x1="${cx - 0.7}" y1="${cy - 2}" x2="${cx - 0.7}" y2="${cy + 2}" stroke="${stroke}" stroke-width="${sw * 1.4}"/><line x1="${cx + 0.7}" y1="${cy - 2}" x2="${cx + 0.7}" y2="${cy + 2}" stroke="${stroke}" stroke-width="${sw * 1.4}"/>`;
    } else if (c.kind === "inductor") {
      sym = `<path d="M ${cx - 3.6} ${cy} Q ${cx - 2.7} ${cy - 2.4} ${cx - 1.8} ${cy} Q ${cx - 0.9} ${cy - 2.4} ${cx} ${cy} Q ${cx + 0.9} ${cy - 2.4} ${cx + 1.8} ${cy} Q ${cx + 2.7} ${cy - 2.4} ${cx + 3.6} ${cy}" fill="none" stroke="${stroke}" stroke-width="${sw}"/>`;
    } else if (c.kind === "led" || c.kind === "diode") {
      const col = c.params.emission_color || { r: 1, g: 0.4, b: 0.1 };
      const lum = Math.min(1.5, st?.luminance ?? 0);
      const fill = c.kind === "led" && lum > 0.08
        ? `rgba(${Math.round(col.r * 255)},${Math.round(col.g * 255)},${Math.round(col.b * 255)},0.75)`
        : "#ffffff";
      sym = `<polygon class="sch-led-tri" data-led-id="${c.id}" points="${cx - 1.8},${cy - 1.7} ${cx - 1.8},${cy + 1.7} ${cx + 1.8},${cy}" fill="${fill}" stroke="${stroke}" stroke-width="${sw}"/><line x1="${cx + 1.8}" y1="${cy - 1.7}" x2="${cx + 1.8}" y2="${cy + 1.7}" stroke="${stroke}" stroke-width="${sw * 1.3}"/>`;
    } else if (c.kind === "op_amp") {
      sym = `<polygon points="${cx - 3.2},${cy - 3} ${cx - 3.2},${cy + 3} ${cx + 3.4},${cy}" fill="#ffffff" stroke="${stroke}" stroke-width="${sw}"/>`;
    } else if (c.kind === "switch") {
      const closed = Boolean(c.params.state_active);
      const swCol = closed ? "#15803d" : "#dc3826";
      sym = `<line x1="${cx - 3.2}" y1="${cy}" x2="${cx - 1.5}" y2="${cy}" stroke="${stroke}" stroke-width="${sw}"/><line x1="${cx + 1.5}" y1="${cy}" x2="${cx + 3.2}" y2="${cy}" stroke="${stroke}" stroke-width="${sw}"/><circle cx="${cx - 1.5}" cy="${cy}" r="0.55" fill="#ffffff" stroke="${swCol}" stroke-width="${sw}"/><circle cx="${cx + 1.5}" cy="${cy}" r="0.55" fill="#ffffff" stroke="${swCol}" stroke-width="${sw}"/><line x1="${cx - 1.2}" y1="${cy}" x2="${cx + 1.4}" y2="${closed ? cy : cy - 2.2}" stroke="${swCol}" stroke-width="${sw * 1.6}" stroke-linecap="round"/>`;
    } else if (c.kind === "voltage_source" || c.kind === "clock") {
      sym = `<circle cx="${cx}" cy="${cy}" r="3.0" fill="#ffffff" stroke="${stroke}" stroke-width="${sw}"/><text x="${cx}" y="${cy + 0.8}" text-anchor="middle" fill="${stroke}" font-size="1.9" font-family="monospace">${c.kind === "clock" ? "CLK" : "+/-"}</text>`;
    } else if (c.kind === "mosfet_n" || c.kind === "mosfet_p") {
      // Standard IEEE MOSFET symbol: circle enclosure, insulated gate bar, segmented channel, drain/source leads
      sym = `<circle cx="${cx}" cy="${cy}" r="3.2" fill="#ffffff" stroke="${stroke}" stroke-width="${sw * 0.8}"/>` +
        `<line x1="${cx - 2.6}" y1="${cy + 1.5}" x2="${cx - 1.1}" y2="${cy + 1.5}" stroke="${stroke}" stroke-width="${sw}"/>` +
        `<line x1="${cx - 1.1}" y1="${cy - 1.8}" x2="${cx - 1.1}" y2="${cy + 1.8}" stroke="${stroke}" stroke-width="${sw * 1.2}"/>` +
        `<line x1="${cx - 0.3}" y1="${cy - 1.9}" x2="${cx - 0.3}" y2="${cy - 0.8}" stroke="${stroke}" stroke-width="${sw * 1.2}"/>` +
        `<line x1="${cx - 0.3}" y1="${cy - 0.4}" x2="${cx - 0.3}" y2="${cy + 0.5}" stroke="${stroke}" stroke-width="${sw * 1.2}"/>` +
        `<line x1="${cx - 0.3}" y1="${cy + 0.9}" x2="${cx - 0.3}" y2="${cy + 1.9}" stroke="${stroke}" stroke-width="${sw * 1.2}"/>` +
        `<polyline points="${cx - 0.3},${cy - 1.4} ${cx + 1.4},${cy - 1.4} ${cx + 1.4},${cy - 2.6}" fill="none" stroke="${stroke}" stroke-width="${sw}"/>` +
        `<polyline points="${cx - 0.3},${cy + 1.4} ${cx + 1.4},${cy + 1.4} ${cx + 1.4},${cy + 2.6}" fill="none" stroke="${stroke}" stroke-width="${sw}"/>` +
        `<line x1="${cx - 0.3}" y1="${cy}" x2="${cx + 1.4}" y2="${cy}" stroke="${stroke}" stroke-width="${sw * 0.9}"/>`;
    } else if (c.kind === "bjt_npn") {
      sym = `<circle cx="${cx}" cy="${cy}" r="3.2" fill="#ffffff" stroke="${stroke}" stroke-width="${sw * 0.8}"/>` +
        `<line x1="${cx - 2.6}" y1="${cy}" x2="${cx - 0.9}" y2="${cy}" stroke="${stroke}" stroke-width="${sw}"/>` +
        `<line x1="${cx - 0.9}" y1="${cy - 1.8}" x2="${cx - 0.9}" y2="${cy + 1.8}" stroke="${stroke}" stroke-width="${sw * 1.35}"/>` +
        `<line x1="${cx - 0.9}" y1="${cy - 0.7}" x2="${cx + 1.5}" y2="${cy - 2.3}" stroke="${stroke}" stroke-width="${sw}"/>` +
        `<line x1="${cx - 0.9}" y1="${cy + 0.7}" x2="${cx + 1.5}" y2="${cy + 2.3}" stroke="${stroke}" stroke-width="${sw}"/>`;
    } else if (String(c.kind || "").startsWith("logic_")) {
      const isInv = c.kind === "logic_not" || c.kind === "logic_nand";
      const lbl = String(c.kind).replace("logic_", "").toUpperCase();
      sym = `<path d="M ${cx - 2.8} ${cy - 2.2} L ${cx + 0.4} ${cy - 2.2} A 2.2 2.2 0 0 1 ${cx + 0.4} ${cy + 2.2} L ${cx - 2.8} ${cy + 2.2} Z" fill="#ffffff" stroke="${stroke}" stroke-width="${sw}"/>` +
        (isInv ? `<circle cx="${cx + 3.1}" cy="${cy}" r="0.6" fill="#ffffff" stroke="${stroke}" stroke-width="${sw}"/>` : "") +
        `<text x="${cx - 0.5}" y="${cy + 0.6}" text-anchor="middle" fill="${stroke}" font-size="1.45" font-family="monospace">${lbl}</text>`;
    } else {
      sym = `<rect x="${cx - 3.4}" y="${cy - 2.4}" width="6.8" height="4.8" rx="0.6" fill="#ffffff" stroke="${stroke}" stroke-width="${sw}"/><text x="${cx}" y="${cy + 0.8}" text-anchor="middle" fill="${stroke}" font-size="1.8" font-family="monospace">${c.id}</text>`;
    }

    const isDnp = String(c.metadata?.dnp || "").toLowerCase() === "true";
    const selRing = isSel ? `<circle cx="${cx}" cy="${cy}" r="5.2" fill="none" stroke="#dc3826" stroke-width="0.45" stroke-dasharray="1.2,0.8"/>` : "";
    const dnpOverlay = isDnp
      ? `<line x1="${cx - 3.6}" y1="${cy - 2.6}" x2="${cx + 3.6}" y2="${cy + 2.6}" stroke="#dc3826" stroke-width="0.55" stroke-dasharray="1.0,0.6"/><line x1="${cx - 3.6}" y1="${cy + 2.6}" x2="${cx + 3.6}" y2="${cy - 2.6}" stroke="#dc3826" stroke-width="0.55" stroke-dasharray="1.0,0.6"/>`
      : "";
    const currTxt = isDnp ? "DNP" : st ? `${(Math.abs(st.current_a) * 1000).toFixed(0)}mA` : "";
    // Interactive pin pads for 2D Schematic Pin-to-Pin Wiring
    const rad = (c.rotation_deg * Math.PI) / 180;
    const cs = Math.cos(rad), sn = Math.sin(rad);
    const pinDots = c.pins
      .map((p) => {
        const px = cx + p.local_position_mm.x * cs - p.local_position_mm.y * sn;
        const py = cy + p.local_position_mm.x * sn + p.local_position_mm.y * cs;
        const isWiringSrc = state.wiringPin && state.wiringPin.compId === c.id && state.wiringPin.pinName === p.name;
        return `<circle class="sch-pin" data-pin-comp="${c.id}" data-pin-name="${p.name}" cx="${px.toFixed(2)}" cy="${py.toFixed(2)}" r="${isWiringSrc ? 1.25 : 0.85}" fill="${isWiringSrc ? "#dc3826" : "#ffffff"}" stroke="${isWiringSrc ? "#dc3826" : "#1a1a1a"}" stroke-width="0.38" style="cursor:crosshair"><title>Wire ${c.id}.${p.name} (${p.net_name || "unconnected"})</title></circle>`;
      })
      .join("");
    out += `<g data-comp="${c.id}" style="cursor:pointer" opacity="${isDnp ? "0.38" : "1"}">${selRing}${sym}${dnpOverlay}<text x="${cx}" y="${cy - 4.0}" text-anchor="middle" fill="${isSel ? "#dc3826" : "#1a1a1a"}" font-size="2.05" font-family="monospace">${c.id}${isDnp ? " [DNP]" : ""}</text><text class="sch-cur-lbl" data-cur-id="${c.id}" x="${cx}" y="${cy + 5.2}" text-anchor="middle" fill="${isDnp ? "#dc3826" : "#787873"}" font-size="1.7" font-family="monospace">${currTxt}</text></g>${pinDots}`;
  }

  svg.innerHTML = out;
  state.schTraceEls = Array.from(svg.querySelectorAll(".sch-trace"));
  state.schLedEls = Array.from(svg.querySelectorAll(".sch-led-tri"));
  state.schCurEls = Array.from(svg.querySelectorAll(".sch-cur-lbl"));

  // Single delegated click listener on #schematic-svg: zero closure allocations per render!
  if (!state.schDelegated) {
    state.schDelegated = true;
    svg.addEventListener("click", (e) => {
      const dot = e.target.closest("circle[data-pin-comp]");
      if (dot) {
        e.stopPropagation();
        const cid = dot.dataset.pinComp;
        const pname = dot.dataset.pinName;
        if (!state.wiringPin) {
          state.wiringPin = { compId: cid, pinName: pname };
          renderSchematicSvg();
          setWhisper(`Wiring from ${cid}.${pname} — click destination pin to connect`);
        } else {
          const src = state.wiringPin;
          state.wiringPin = null;
          if (src.compId !== cid || src.pinName !== pname) {
            state.circuit = JSON.parse(state.engine.connect_pins_json(src.compId, src.pinName, cid, pname));
            el("yaml-editor").value = state.engine.export_yaml();
            refreshEngineeringReports();
            renderSchematicSvg();
            setWhisper(`Wired ${src.compId}.${src.pinName} ↔ ${cid}.${pname} & autorouted`);
          } else {
            renderSchematicSvg();
          }
        }
        return;
      }
      const g = e.target.closest("g[data-comp]");
      if (g && !state.schDidDrag) {
        openComponentDso(g.dataset.comp);
        return;
      }
      const trHit = e.target.closest(".sch-trace-hit[data-net]");
      if (trHit && !state.schDidDrag) {
        const net = trHit.dataset.net;
        setCrossProbedNet(state.highlightedNet === net ? null : net);
        return;
      }
      if (!state.schDidDrag && state.highlightedNet) {
        setCrossProbedNet(null);
      }
    });
    // Wire 2D Schematic toolbar buttons once
    const setSchMode = (mode) => {
      state.schColorMode = mode;
      el("btn-sch-color-voltage")?.classList.toggle("active", mode === "voltage");
      el("btn-sch-color-layer")?.classList.toggle("active", mode === "layer");
      el("sch-layer-legend")?.classList.toggle("hidden", mode !== "layer");
      renderSchematicSvg();
    };
    if (el("btn-sch-color-voltage")) el("btn-sch-color-voltage").onclick = () => setSchMode("voltage");
    if (el("btn-sch-color-layer")) el("btn-sch-color-layer").onclick = () => setSchMode("layer");
    if (el("btn-sch-quick-svg")) el("btn-sch-quick-svg").onclick = () => el("btn-export-schematic-svg")?.click();
    if (el("btn-sch-quick-pdf")) el("btn-sch-quick-pdf").onclick = () => el("btn-export-printpack-pdf")?.click();
    if (el("btn-sch-fit")) {
      el("btn-sch-fit").onclick = () => {
        state.schCam = { cx: 0, cy: 0, zoom: 1.0 };
        applySchematicViewBox();
        setWhisper("Fit 2D Schematic Sheet");
      };
    }
  }
}

// Fast 10Hz in-place SVG telemetry patcher for Split/2D view: updates trace voltage colors,
// LED glow fills, and component current labels with ZERO DOM node tear-down or innerHTML churn.
function patchSchematicTelemetryInPlace() {
  if (!state.circuit || !state.lastFrame) return;
  if (state.schTraceEls.length === 0 && state.schCurEls.length === 0) {
    renderSchematicSvg();
    return;
  }
  const volts = state.lastFrame.node_voltages_v || {};
  const states = state.lastFrame.component_states || {};
  const hlNet = state.highlightedNet || null;
  for (let i = 0; i < state.schTraceEls.length; i++) {
    const trEl = state.schTraceEls[i];
    const net = trEl.dataset.net;
    if (hlNet && net === hlNet) continue;
    if (state.schColorMode === "layer") continue;
    let col = "#52524e";
    if (!net || net.toUpperCase() === "GND") col = "#a3a39e";
    else {
      const v = volts[net] ?? 0;
      if (v > 4.0) col = "#dc3826";
      else if (v > 0.2) col = "#1d4ed8";
    }
    if (trEl.getAttribute("stroke") !== col) trEl.setAttribute("stroke", col);
  }
  for (let i = 0; i < state.schLedEls.length; i++) {
    const ledEl = state.schLedEls[i];
    const id = ledEl.dataset.ledId;
    const comp = state.circuit.components.find((c) => c.id === id);
    if (!comp || comp.kind !== "led") continue;
    const st = states[id];
    const ec = comp.params?.emission_color || { r: 1, g: 0.4, b: 0.1 };
    const fill = (st?.luminance ?? 0) > 0.08
      ? `rgba(${Math.round(ec.r * 255)},${Math.round(ec.g * 255)},${Math.round(ec.b * 255)},0.75)`
      : "#ffffff";
    if (ledEl.getAttribute("fill") !== fill) ledEl.setAttribute("fill", fill);
  }
  for (let i = 0; i < state.schCurEls.length; i++) {
    const txtEl = state.schCurEls[i];
    const st = states[txtEl.dataset.curId];
    if (st) setTextFast(txtEl, `${(Math.abs(st.current_a) * 1000).toFixed(0)}mA`);
  }
}

async function syncWithConnectGateway() {
  const baseUrl = el("server-url").value.trim().replace(/\/$/, "");
  const statusEl = el("server-status");
  try {
    const yamlSource = state.engine.export_yaml();
    const resp = await fetch(`${baseUrl}/opencircuit.v1.CircuitService/CompileYaml`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "Connect-Protocol-Version": "1" },
      body: JSON.stringify({ yamlSource, persist: true }),
    });
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    statusEl.textContent = `Synced (${data.circuit?.id || "ok"})`;
    setWhisper(`Synced with Connect-Go Gateway`);
  } catch (err) {
    statusEl.textContent = `Offline — running locally in WASM`;
    setWhisper(`Connect-Go offline (local WASM active)`);
  }
}

function downloadText(filename, content, mime) {
  const blob = new Blob([content], { type: mime });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  URL.revokeObjectURL(a.href);
  setWhisper(`Exported ${filename}`);
}

let whisperTimer = null;
function setWhisper(msg) {
  const node = el("toast-whisper");
  if (!msg) {
    node.classList.add("hidden");
    return;
  }
  node.textContent = msg;
  node.classList.remove("hidden");
  clearTimeout(whisperTimer);
  whisperTimer = setTimeout(() => node.classList.add("hidden"), 3200);
}

// === FIGMA-STYLE CMD+K COMMAND PALETTE ===
function openCmdK() {
  state.cmdkOpen = true;
  state.cmdkIdx = 0;
  el("cmdk-modal").classList.remove("hidden");
  el("cmdk-input").value = "";
  renderCmdKList();
  requestAnimationFrame(() => el("cmdk-input").focus());
}

function closeCmdK() {
  state.cmdkOpen = false;
  el("cmdk-modal").classList.add("hidden");
}

const CMDK_ICONS = {
  studio: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><circle cx="8" cy="8" r="4.6"/><path d="M8 1.6v1.6M8 12.8v1.6M1.6 8h1.6M12.8 8h1.6"/></svg>`,
  stipple: `<svg width="13" height="13" viewBox="0 0 16 16" fill="currentColor"><circle cx="4" cy="4" r="1.2"/><circle cx="8" cy="4" r="1.2"/><circle cx="12" cy="4" r="1.2"/><circle cx="6" cy="8" r="1.35"/><circle cx="10" cy="8" r="1.35"/><circle cx="4" cy="12" r="1.1"/><circle cx="8" cy="12" r="1.1"/><circle cx="12" cy="12" r="1.1"/></svg>`,
  thermal: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M8.5 2C8.5 5 5.2 6.2 5.2 9.4a3.3 3.3 0 0 0 6.6 0c0-2-1.4-3.3-1.4-5.2"/><circle cx="8.5" cy="10.2" r="1.1" fill="currentColor" stroke="none"/></svg>`,
  xray: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><polygon points="8,2.2 14,5.4 8,8.6 2,5.4"/><polyline points="2,8.4 8,11.6 14,8.4"/><polyline points="2,11.2 8,14.2 14,11.2"/></svg>`,
  blueprint: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2.2" y="2.2" width="11.6" height="11.6" rx="1.2"/><path d="M2.2 6.2h11.6M6.2 2.2v11.6"/><circle cx="10.2" cy="10.2" r="1.6"/></svg>`,
  pcb: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><rect x="2" y="2.5" width="12" height="11" rx="1.4"/><circle cx="5.5" cy="8" r="1.4"/><path d="M6.9 8h3.6l1.5-2"/></svg>`,
  breadboard: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.35"><rect x="1.8" y="3" width="12.4" height="10" rx="1.2"/><line x1="1.8" y1="8" x2="14.2" y2="8"/><circle cx="5" cy="5.5" r="0.8" fill="currentColor"/><circle cx="8" cy="5.5" r="0.8" fill="currentColor"/><circle cx="11" cy="5.5" r="0.8" fill="currentColor"/><circle cx="5" cy="10.5" r="0.8" fill="currentColor"/><circle cx="8" cy="10.5" r="0.8" fill="currentColor"/><circle cx="11" cy="10.5" r="0.8" fill="currentColor"/></svg>`,
  perfboard: `<svg width="13" height="13" viewBox="0 0 16 16" fill="currentColor"><circle cx="4" cy="4" r="1.2"/><circle cx="8" cy="4" r="1.2"/><circle cx="12" cy="4" r="1.2"/><circle cx="4" cy="8" r="1.2"/><circle cx="8" cy="8" r="1.2"/><circle cx="12" cy="8" r="1.2"/><circle cx="4" cy="12" r="1.2"/><circle cx="8" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/></svg>`,
  flex: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M2 10.5c3-5.5 9-5.5 12 0"/><path d="M2 13c3-5.5 9-5.5 12 0" opacity="0.55"/></svg>`,
  view3d: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><polygon points="8,2 13.5,5.1 13.5,11 8,14 2.5,11 2.5,5.1"/><path d="M8 8v6M8 8l5.5-2.9M8 8L2.5 5.1"/></svg>`,
  view2d: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M1.8 8h2.6l1.3-3 2.1 6 2.1-6 1.3 3h3"/></svg>`,
  split: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><rect x="2" y="2.8" width="12" height="10.4" rx="1.2"/><line x1="8" y1="2.8" x2="8" y2="13.2"/></svg>`,
  bolt: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"><polyline points="9.2,1.8 4.2,8.8 8.2,8.8 6.8,14.2 11.8,7.2 7.8,7.2"/></svg>`,
  scope: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><rect x="1.8" y="2.8" width="12.4" height="10.4" rx="1.5"/><path d="M3.4 9.5l2.2-4.2 2.4 5.2 2.4-3.8 2.2 2.8"/></svg>`,
  gear: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v1.7M8 12.5v1.7M1.8 8h1.7M12.5 8h1.7M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M12.4 3.6l-1.2 1.2M4.8 11.2l-1.2 1.2"/></svg>`,
  gauge: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M2.5 11.5a5.8 5.8 0 1 1 11 0"/><path d="M8 10.5l3.2-3.8"/><circle cx="8" cy="10.5" r="1" fill="currentColor"/></svg>`,
  ruler: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M2.5 11.5L11.5 2.5l2 2-9 9-2-2z"/><path d="M6.2 7.8l1.2 1.2M8.8 5.2l1.2 1.2"/></svg>`,
  spark: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.45"><path d="M8 2v12M2 8h12M4.2 4.2l7.6 7.6M11.8 4.2l-7.6 7.6"/></svg>`,
  file: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M4 2h5.5L13 5.5V14H4V2z"/><path d="M9.5 2v3.5H13"/></svg>`,
  save: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M3 2.5h8.2L13.5 5v8.5H3V2.5z"/><rect x="5.2" y="2.5" width="4.8" height="3.2"/><rect x="5" y="9" width="6" height="4.5"/></svg>`,
  plus: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6"><line x1="8" y1="3" x2="8" y2="13"/><line x1="3" y1="8" x2="13" y2="8"/></svg>`,
  check: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="8" cy="8" r="5.6"/><polyline points="5.5,8.2 7.2,10 10.6,6.3"/></svg>`,
  cam: `<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><rect x="2" y="4" width="12" height="9" rx="1.5"/><circle cx="8" cy="8.5" r="2.3"/><path d="M5.5 4l1-1.5h3l1 1.5"/></svg>`,
};

function buildCmdKCatalog() {
  const items = [];
  // 0. Projects & Project Circuits (Core Project-First Workflow)
  const actProj = getActiveProject();
  items.push(
    {
      group: "Projects & Circuits",
      tag: "NEW PROJECT",
      icon: "plus",
      title: "Create New Project…",
      sub: "Start a blank project or initialize with the default 10-circuit hardware library",
      desc: "Opens the New Hardware Project dialog where you can bootstrap a clean blank project or initialize one pre-seeded with the 10 reference circuits.",
      keywords: "new project create workspace blank default library initialize",
      badge: "+ PROJ",
      run: () => openNewProjectModal("blank"),
    },
    {
      group: "Projects & Circuits",
      tag: "NEW PROJECT",
      icon: "plus",
      title: "Initialize New Project with Default Circuit Library (10 Circuits)",
      sub: "Create a fresh project pre-populated with all 10 OpenCircuit reference hardware topologies",
      desc: "Bootstraps a brand-new project pre-loaded with MOSFET Driver, RLC Op-Amp, Buck Converter, CMOS Logic, Breadboard, and 5 more circuits.",
      keywords: "new project default library 10 circuits initialize template seed",
      badge: "10×",
      run: () => openNewProjectModal("default_library"),
    },
    {
      group: "Projects & Circuits",
      tag: "NEW CIRCUIT",
      icon: "plus",
      title: `Bootstrap New Circuit in "${actProj?.name || "Project"}"…`,
      sub: "Add a blank PCB, breadboard, perfboard, flex FPC, reference starter, or imported file",
      desc: "Creates and registers a new circuit inside the active project without leaving the core view.",
      keywords: "bootstrap new circuit add board pcb breadboard template under project",
      badge: "+ CIR",
      run: () => openNewCircuitModal("blank"),
    },
    {
      group: "Projects & Circuits",
      tag: "PROJECT",
      icon: "file",
      title: `Seed Default Library (10 Circuits) into "${actProj?.name || "Project"}"`,
      sub: "Append any missing reference topologies into the current project",
      desc: "Adds the 10 built-in OpenCircuit reference circuits into your currently active project.",
      keywords: "seed default library import circuits append project",
      badge: "SEED",
      run: () => seedDefaultLibraryIntoActiveProject(),
    },
  );
  for (const cir of actProj?.circuits || []) {
    items.push({
      group: `Project · ${actProj.name}`,
      tag: (cir.style || "pcb").toUpperCase(),
      title: cir.name,
      sub: `${cir.partsCount || 0} parts · ${cir.widthMm || 96}×${cir.heightMm || 64}mm`,
      desc: `Switch to circuit "${cir.name}" inside project "${actProj.name}" (auto-saving any edits to the current circuit first).`,
      keywords: `circuit switch project ${cir.name} ${cir.style} ${actProj.name}`,
      badge: cir.id === state.activeCircuitEntryId ? "ACTIVE" : "OPEN",
      run: () => openProjectCircuit(cir.id),
    });
  }
  for (const p of state.projects) {
    if (p.id === actProj?.id) continue;
    items.push({
      group: "Switch Project",
      tag: "PROJECT",
      title: `Switch Project → ${p.name}`,
      sub: `${p.circuits.length} circuits · ${p.description || "Local Workspace"}`,
      desc: `Saves your current circuit and opens project "${p.name}".`,
      keywords: `switch project open workspace ${p.name}`,
      badge: `${p.circuits.length}`,
      run: () => switchToProject(p.id),
    });
  }

  // 1. Live Switch Toggles (if active circuit has switches)
  for (const sw of (state.circuit?.components || []).filter((c) => c.kind === "switch")) {
    const on = Boolean(sw.params.state_active);
    items.push({
      group: "Live Switches",
      tag: "SWITCH",
      iconImg: componentThumbSrc("switch"),
      title: `Toggle ${sw.id} · ${sw.label}`,
      sub: on ? "Currently CLOSED (ON) → click to OPEN" : "Currently OPEN (OFF) → click to CLOSE",
      desc: `Live SPST tactile switch (${sw.id}). Toggles contact resistance between 0.05Ω (CLOSED) and 1GΩ (OPEN) in the real-time MNA solver.`,
      keywords: `switch toggle button ${sw.id} ${sw.label} ${on ? "closed on" : "open off"}`,
      badge: on ? "ON" : "OFF",
      run: () => toggleLiveSwitch(sw.id),
    });
  }
  // 1b. Circuit Performance Lab, Scope Bench, Impedance Calculator & MCP API Connect
  items.push(
    {
      group: "Performance & Characterization",
      tag: "PERF LAB",
      title: "Open Circuit Performance & Experiment Lab",
      sub: "Health scorecard, A/B Baseline Diff, Power/Thermal Waterfall, AC Bode & Insights",
      desc: "Analyze holistic circuit efficiency, sorted component dissipation & thermal headroom, small-signal AC Bode bandwidth & phase margin, and live A/B Experiment comparisons.",
      keywords: "perf performance efficiency power budget thermal bode experiment baseline compare ab insights",
      badge: "PERF",
      run: () => openBoardInspectorTab("perf"),
    },
    {
      group: "Performance & Characterization",
      tag: "BENCH",
      title: "Toggle Multi-Channel Logic & Analog Scope Bench",
      sub: "Watch up to 4 synchronized live circuit nets stacked at the bottom of the canvas",
      desc: "Simultaneous 4-channel oscilloscope & logic trace bench displaying live voltage waveforms and peak-to-peak readouts across multiple nets.",
      keywords: "scope bench logic analyzer multi channel waveform oscilloscope trace nets",
      badge: "S",
      run: () => toggleScopeBench(),
    },
    {
      group: "Altium EDA Tools",
      tag: "IPC-2141",
      title: "IPC-2141 Controlled Impedance Calculator",
      sub: "Microstrip / Stripline Z₀, differential Z_diff, 50Ω width solver & IPC-2221 ampacity",
      desc: "Interactive Altium-grade controlled impedance calculator for FR4 microstrip and stripline stackups.",
      keywords: "impedance ipc2141 microstrip stripline z0 zdiff 50 ohm calculator stackup",
      badge: "50Ω",
      run: () => openBoardInspectorTab("nets"),
    },
    {
      group: "Performance & Characterization",
      tag: "SIGN-OFF",
      title: "Engineering Design Sign-Off & Fabrication Dossier",
      sub: "6-gate release checklist (Electrical, Thermal, EMC, DRC, BOM, CAM) + Markdown export",
      desc: "Run a full Altium 365-style fabrication sign-off review and export a clean Markdown engineering dossier (design_review.md).",
      keywords: "review signoff dossier release fab checklist markdown report gate",
      badge: "FAB",
      run: () => openDesignReviewModal(),
    },
    {
      group: "Altium EDA Tools",
      tag: "MECH",
      title: "Add 4× M3 Plated Corner Mounting Holes",
      sub: "Place Ø3.2mm ENIG-ringed corner mounting holes & verify DFM-302 clearances",
      desc: "Adds symmetric M3 plated corner mounting holes to the PCB, 3D WebGPU mesh, 2D schematic, and Excellon drill output.",
      keywords: "mounting holes m3 m2 drill mechanical dfm-302 corner standoffs",
      badge: "M3",
      run: () => addBoardCornerMountingHolesUi("M3"),
    },
    {
      group: "Altium EDA Tools",
      tag: "RF KO",
      title: "Add RF Antenna Keepout Zone (DRC-301)",
      sub: "Drop a 3D hatched RF antenna keepout region & enforce DRC-301 copper/courtyard exclusion",
      desc: "Creates an Altium-style RF antenna keepout zone on the board edge and runs live DRC-301 violation detection.",
      keywords: "keepout rf antenna copper exclusion drc-301 hatch zone ble wifi",
      badge: "RF",
      run: () => addBoardKeepoutZoneUi("rf_antenna"),
    },
    {
      group: "API & AI Integration",
      tag: "MCP / API",
      title: "OpenCircuit MCP Server, REST API & OpenAPI 3.1",
      sub: "25 Rust stdio MCP tools, Connect-Go POST /mcp, live SSE sync & tool runner",
      desc: "Connect AI agents (Claude Desktop, Cursor, Antigravity) via Model Context Protocol or stream live AI hardware edits into the 3D WebGPU Studio.",
      keywords: "mcp api rest openapi connect grpc agent claude cursor tools jsonrpc live sync",
      badge: "MCP",
      run: () => openMcpModal(),
    },
    {
      group: "API & AI Integration",
      tag: "LIVE SYNC",
      title: "Toggle Live Bidirectional MCP ↔ 3D Studio Sync",
      sub: "Stream AI agent MCP tool edits in real time into the 3D WebGPU PCB via :8080 SSE",
      desc: "Subscribes to /collab/stream?room=studio-live so any mutating MCP call immediately updates the live 3D board without resetting camera framing.",
      keywords: "live sync sse mcp agent realtime bidirectional stream collab",
      badge: "SSE",
      run: () => toggleMcpLiveSync(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "RS-274X",
      title: "Inspect RS-274X Gerbers & Excellon Drills (2D Viewer)",
      sub: "Interactive copper, mask, silkscreen, paste, outline & drill hit viewer with mm cursor",
      desc: "Parse and visually inspect every exported RS-274X Gerber layer and Excellon drill file with Top/Bottom/All presets before releasing to fabrication.",
      keywords: "gerber viewer rs274x excellon drill cam copper mask silkscreen inspect fab",
      badge: "CAM",
      run: () => openGerberViewerModal(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "PDF PACK",
      title: "Export 3-Page ISO-32000 Print Pack (.PDF)",
      sub: "Sheet 1 Electrical Schematic + Sheet 2 PCB Assembly + Sheet 3 BOM & RFC-8785 Provenance",
      desc: "Generate a deterministic, print-ready 3-page vector PDF engineering dossier with zero external dependencies.",
      keywords: "pdf print pack schematic assembly bom provenance export drawing iso32000",
      badge: "PDF",
      run: () => el("btn-export-printpack-pdf")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "iBOM",
      title: "Export Interactive HTML BOM (.ibom.html)",
      sub: "Standalone offline hand-soldering checklist with clickable PCB cross-highlighting & flip",
      desc: "Generate a single self-contained HTML Interactive BOM with localStorage placement tracking, LCSC/DigiKey SKUs, and RFC-8785 provenance.",
      keywords: "ibom interactive bom html soldering assembly checklist bench export",
      badge: "BOM",
      run: () => el("btn-export-ibom")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "SVG",
      title: "Export ISO-7200 Electrical Schematic Sheet (.SVG)",
      sub: "IEEE/IEC vector symbols, orthogonal Manhattan nets, GND forks & Netlist Directory",
      desc: "Download a deterministic ISO A3 landscape electrical schematic vector sheet with RFC-8785 title block.",
      keywords: "schematic svg drawing ieee iec print sheet vector netlist export",
      badge: "SCH",
      run: () => el("btn-export-schematic-svg")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "SVG",
      title: "Export ISO-7200 Production Assembly Drawing (.SVG)",
      sub: "Dimensioned PCB outline, multi-layer traces, courtyards, Pin-1 dots, DNP & BOM legend",
      desc: "Download a deterministic ISO A3 landscape PCB assembly & fabrication vector drawing.",
      keywords: "assembly svg drawing pcb fabrication courtyard dnp bom print export",
      badge: "ASM",
      run: () => el("btn-export-assembly-svg")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "KICAD",
      title: "Export KiCad 8/9 Schematic (.kicad_sch)",
      sub: "Deterministic S-expression schematic with lib_symbols, wires, labels & MPN/DNP",
      desc: "Export the active OpenCircuit design natively to KiCad 8/9 schematic format (bidirectional round-trip).",
      keywords: "kicad kicad_sch schematic export sexpr interop cad",
      badge: "SCH",
      run: () => el("btn-export-kicad-sch")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "KICAD",
      title: "Export KiCad 8/9 PCB Layout (.kicad_pcb)",
      sub: "Deterministic 4L board with Edge.Cuts, footprints, pads, traces, vias & keepouts",
      desc: "Export the active OpenCircuit board natively to KiCad 8/9 PCB layout format (round-trips through import_kicad_pcb).",
      keywords: "kicad kicad_pcb pcb layout board export sexpr interop cad",
      badge: "PCB",
      run: () => el("btn-export-kicad-pcb")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "SPICE",
      title: "Export Hierarchical SPICE Subcircuit (.SUBCKT)",
      sub: "LTspice/ngspice .SUBCKT module with connector ports & silicon .MODEL cards",
      desc: "Export the active circuit as a reusable hierarchical SPICE .SUBCKT block ready for external simulation.",
      keywords: "spice subckt netlist cir ltspice ngspice export hierarchical",
      badge: "SUB",
      run: () => el("btn-export-spice-subckt")?.click(),
    },
    {
      group: "Manufacturing, Print Packs & CAD Interchange",
      tag: "SPICE",
      title: "Import Sample SPICE .SUBCKT Into Live 3D PCB",
      sub: "Parse 2nd-order RC filter + LED .SUBCKT into a live autorouted & simulatable board",
      desc: "Demonstrates end-to-end SPICE .SUBCKT import with J_PORT connector generation, DFT testpoints, and autorouting.",
      keywords: "spice subckt import sample cir netlist ltspice ngspice",
      badge: "IMP",
      run: () => {
        if (!state.engine?.sample_spice_subckt || !state.engine?.import_spice_subckt_json) return;
        const rep = JSON.parse(state.engine.import_spice_subckt_json(state.engine.sample_spice_subckt()));
        refreshCircuitState(true);
        setWhisper(`Imported SPICE .SUBCKT ${rep.name} (${rep.component_count} elements · ${rep.ports.length} ports)`);
      },
    },
    {
      group: "Multi-Board Systems (Pillar 10)",
      tag: "SYSTEM 3D",
      title: "Enter 3D Multi-Board Stacked System View (SYS-501..504)",
      sub: "Stacked mezzanine PCBs on M3 standoffs, 3D Bezier cables, enclosure fit & thermal coupling",
      desc: "Compiles and verifies a multi-board opencircuit_system: v1 assembly against SYS-501..504 and launches the interactive 3D system viewport with click-picking.",
      keywords: "system multiboard stacked mezzanine 3d harness cable enclosure sys-501 sys-502 sys-503 sys-504",
      badge: "SYS",
      run: () => {
        openBoardInspectorTab("drc");
        el("btn-verify-system")?.click();
      },
    },
    {
      group: "Multi-Board Systems (Pillar 10)",
      tag: "RELEASE",
      title: "Export Multi-Board System Release Bundle (.ZIP)",
      sub: "45-file deterministic PKZIP (per-board CAM, PDF, SVGs, KiCad, SPICE, STEP, Dossier & SHA256SUMS)",
      desc: "Package the entire multi-board hardware system into a cryptographically audited release archive.",
      keywords: "system release zip bundle sha256sums cam step dossier multiboard export",
      badge: "ZIP",
      run: () => el("btn-sys-export-zip")?.click(),
    },
    {
      group: "Multi-Board Systems (Pillar 10)",
      tag: "SPICE SYS",
      title: "Export Multi-Board System SPICE Netlist (.CIR)",
      sub: "Per-board .SUBCKT blocks linked by temperature-adjusted ASTM B258 harness resistors",
      desc: "Download a complete multi-board hierarchical SPICE .cir netlist modeling cross-board cable IR drop.",
      keywords: "system spice cir netlist subckt harness resistor astm multiboard export",
      badge: "CIR",
      run: () => el("btn-sys-export-spice")?.click(),
    },
    {
      group: "Multi-Board Systems (Pillar 10)",
      tag: "MCAD",
      title: "Export Multi-Board Mechanical Assembly (.STEP AP214)",
      sub: "Combined ISO-10303-21 STEP solid assembly of all PCBs, parts, connectors & M3 standoffs",
      desc: "Download the multi-board mechanical assembly as a single STEP AP214 file for SolidWorks, Fusion 360, or FreeCAD.",
      keywords: "system step ap214 mcad 3d mechanical assembly standoffs export multiboard",
      badge: "STP",
      run: () => el("btn-sys-export-step")?.click(),
    },
  );
  // 2. Current Board Components (instant DSO probe)
  for (const c of state.circuit?.components || []) {
    const st = state.lastFrame?.component_states?.[c.id];
    const ma = st ? `${(Math.abs(st.current_a) * 1000).toFixed(1)}mA` : "";
    const tc = st ? `${st.temperature_c.toFixed(0)}°C` : "";
    items.push({
      group: "Inspect Component (DSO)",
      tag: "DSO PROBE",
      iconImg: componentThumbSrc(c.kind),
      title: `${c.id} · ${c.label}`,
      sub: `${c.kind.replace("_", " ")} · ${c.part_number}${ma ? ` · ${ma}` : ""}`,
      desc: `Probe ${c.id} (${c.part_number}) in the live dual-trace DSO oscilloscope, Hann FFT spectrum analyzer, and device characteristic curve${tc ? ` (currently ${tc})` : ""}.`,
      keywords: `${c.id} ${c.label} ${c.kind} ${c.part_number} dso scope probe waveform fft`,
      badge: "DSO",
      run: () => openComponentDso(c.id),
    });
  }
  // 3. Render Shader Modes (full icon + tooltip descriptions!)
  const modes = [
    [
      "studio_pbr",
      "studio",
      "Studio PBR",
      "Photorealistic Cook-Torrance PBR + optical bloom",
      "Cook-Torrance physically based lighting with satin solder mask, metallic copper & leads, optical LED bloom, and animated electron streamlines.",
      "pbr realistic bloom default lighting shader 3d",
      "1",
    ],
    [
      "monograph_stipple",
      "stipple",
      "Monograph Stipple",
      "High-contrast editorial ink & halftone screen",
      "Editorial high-contrast ink & halftone stipple shading modeled after classic technical electronics monographs and archival prints.",
      "stipple halftone dither ink monochrome paper editorial",
      "2",
    ],
    [
      "thermal_vision",
      "thermal",
      "Thermal Infrared",
      "Real-time blackbody IR heat plume camera",
      "Real-time blackbody IR camera highlighting self-heating MOSFETs, power shunts, LEDs, and coupled 3D thermal plumes.",
      "thermal heat temperature infrared ir blackbody hot hotspot",
      "3",
    ],
    [
      "xray_copper",
      "xray",
      "X-Ray Copper",
      "Translucent FR4 revealing internal copper & vias",
      "Translucent FR4 substrate revealing internal copper routing, bottom-layer tracks, plated vias, and live current density.",
      "xray see through copper tracks layers internal routing vias",
      "4",
    ],
    [
      "technical_blueprint",
      "blueprint",
      "Technical Blueprint",
      "Orthographic cyanotype CAD drafting projection",
      "Cyanotype architectural CAD projection with crisp silhouette contours and coordinate axis reference lines.",
      "blueprint cyanotype drafting cad schematic orthographic wireframe",
      "5",
    ],
  ];
  for (const [mId, icon, name, sub, desc, keywords, kbd] of modes) {
    items.push({
      group: "Render Shaders",
      tag: "RENDER SHADER",
      icon,
      title: name,
      sub,
      desc,
      keywords: `shader mode view render ${keywords}`,
      kbd,
      badge: "GPU",
      run: () => document.querySelector(`#render-mode-group [data-mode="${mId}"]`)?.click(),
    });
  }

  // 4. EMC / Noise, EMI & Fault Injection Actions
  items.push(
    {
      group: "EMC · Noise & Fault Injection",
      tag: "EMC LAB",
      icon: "bolt",
      title: "Open EMC / Noise & EMI Bench",
      sub: "Thermal noise, radiated EMI/RFI, rail ripple, brownout & ESD",
      desc: "Inject real Johnson–Nyquist thermal noise, radiated EMI carriers, power-rail switching ripple, brownout sag, and ESD impulses directly into the Rust MNA solver.",
      keywords: "emc emi rfi noise thermal johnson nyquist ripple brownout sag fault tolerance interference",
      badge: "EMC",
      run: () => el("btn-emc-pill")?.click(),
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "IEC 61000-4-2",
      icon: "bolt",
      title: "Fire IEC +4.5V ESD Transient Spike",
      sub: "Inject damped positive ringing surge (pair with Single DSO!)",
      desc: "Fires a damped oscillatory +4.5V ESD/EFT transient impulse onto the active signal net inside the MNA physics solver to test noise immunity and Single-Shot trigger capture.",
      keywords: "esd eft glitch spike surge impulse transient shock static capture trigger",
      badge: "+ESD",
      run: () => fireEsdPulse(4.5),
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "IEC 61000-4-2",
      icon: "bolt",
      title: "Fire IEC -4.5V ESD Transient Spike",
      sub: "Inject negative ringing surge to test clamping & margins",
      desc: "Fires a damped oscillatory -4.5V negative transient spike onto the signal net to test reverse diode clamping and noise margin.",
      keywords: "esd negative eft glitch spike reverse surge transient",
      badge: "-ESD",
      run: () => fireEsdPulse(-4.5),
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "EMC PROFILE",
      icon: "bolt",
      title: "EMC Preset: 60Hz Mains Hum + Thermal Noise",
      sub: "0.75V 60Hz radiated EMI · 18mV Johnson noise · 0.25Vpp ripple",
      desc: "Simulates unshielded benchtop 60Hz AC mains hum coupling onto high-impedance nodes along with subtle resistor thermal noise.",
      keywords: "hum mains 60hz 50hz ac interference emi noise preset",
      badge: "60Hz",
      run: () => {
        applyEmcPatch({ thermal_noise_mv_rms: 18, emi_amplitude_v: 0.75, emi_freq_hz: 60, rail_ripple_vpp: 0.25, supply_sag_pct: 0 }, "hum");
        setWhisper("EMC Profile: 60Hz Mains Hum active");
      },
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "EMC PROFILE",
      icon: "bolt",
      title: "EMC Preset: Harsh EMI Storm (Stress Test)",
      sub: "2.1V 800Hz RFI · 145mV thermal noise · 1.2Vpp ripple · 8% sag",
      desc: "Heavy industrial EMC stress profile injecting broadband thermal noise, high-frequency RFI carrier bursts, and rail ripple to verify circuit noise tolerance.",
      keywords: "emi storm stress rfi harsh noise tolerance interference",
      badge: "STORM",
      run: () => {
        applyEmcPatch({ thermal_noise_mv_rms: 145, emi_amplitude_v: 2.1, emi_freq_hz: 800, rail_ripple_vpp: 1.2, supply_sag_pct: 8 }, "storm");
        setWhisper("EMC Profile: EMI Storm active");
      },
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "POWER INTEGRITY",
      icon: "bolt",
      title: "EMC Preset: Supply Brownout Sag (-25%)",
      sub: "Drop DC power rails by 25% to stress MOSFET/CMOS thresholds",
      desc: "Simulates battery depletion or power-rail brownout sag to observe gate-drive starvation, LED dimming, and CMOS logic threshold collapse.",
      keywords: "brownout sag undervoltage drop power supply battery low",
      badge: "-25%",
      run: () => {
        applyEmcPatch({ thermal_noise_mv_rms: 24, emi_amplitude_v: 0.2, emi_freq_hz: 60, rail_ripple_vpp: 0.4, supply_sag_pct: 25 }, "brownout");
        setWhisper("EMC Profile: 25% Brownout Sag active");
      },
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "EMC PROFILE",
      icon: "check",
      title: "EMC Reset: Clean Ideal Lab Bench",
      sub: "Zero thermal noise, EMI, ripple & brownout sag",
      desc: "Disables all active noise, EMI, ripple, and brownout fault injection to return the MNA solver to clean ideal conditions.",
      keywords: "clean reset clear noise off emi off ideal",
      badge: "CLEAN",
      run: () => el("btn-emc-clean")?.click(),
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "SPATIAL EMC",
      icon: "bolt",
      title: "Drop Localized Noise Spot on Board",
      sub: "Click any PCB/breadboard coordinate to place an EMI or thermal near-field beacon",
      desc: "Activates spatial noise probe placement mode so you can click arbitrary spots on the board and observe distance-attenuated coupling into nearby traces.",
      keywords: "spatial noise spot emi radiator thermal hotspot click board place",
      badge: "N",
      kbd: "N",
      run: () => {
        setActiveTool("noise");
        setWhisper("Spatial Noise mode — click anywhere on the board to drop a localized EMI/thermal beacon");
      },
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "SPATIAL EMC",
      icon: "bolt",
      title: "Scatter 3 Random Board Noise Spots",
      sub: "Place 3 randomized EMI, thermal & ground-bounce beacons across the circuit",
      desc: "Instantly scatters three localized near-field disturbances across random coordinates of the board to stress-test trace noise immunity in real time.",
      keywords: "random noise scatter spots board emi stress test traces",
      badge: "3×",
      run: () => scatterRandomSpatialNoise(3),
    },
    ...Object.entries(NOISE_META).map(([kind, m]) => ({
      group: "EMC · Noise & Fault Injection",
      tag: "NOISE COMPONENT",
      icon: "bolt",
      title: `Add Noise Component: ${m.full}`,
      sub: `Movable & configurable board component (${m.sub}, r${m.defaultRad}mm)`,
      desc: `Places a movable ${m.full} component onto the board, lists it in the left Components outliner, and opens its live inspector to tune amplitude, radius & frequency.`,
      keywords: `add noise component ${kind} ${m.label} ${m.full} emitter movable`,
      badge: "+ PART",
      run: () => addNoiseComponent(kind),
    })),
    ...(state.circuit?.spatial_noise_probes || []).map((p) => {
      const m = NOISE_META[p.kind] || NOISE_META.emi_radiator;
      return {
        group: "Inspect Component (DSO)",
        tag: "NOISE COMPONENT",
        icon: "bolt",
        title: `Configure ${p.id} — ${m.full}`,
        sub: `${p.enabled ? "RADIATING" : "MUTED"} · ${p.amplitude_v.toFixed(1)}V · r${p.radius_mm.toFixed(0)}mm · (${p.position_mm.x.toFixed(0)}, ${p.position_mm.y.toFixed(0)})mm`,
        desc: `Focuses ${p.id} in 3D and opens its Noise Component Inspector to adjust amplitude, radius, frequency, mute state, or position.`,
        keywords: `${p.id} ${p.label} ${p.kind} noise emitter configure inspect`,
        badge: p.enabled ? "ON" : "OFF",
        run: () => openComponentDso(p.id),
      };
    }),
    {
      group: "EMC · Noise & Fault Injection",
      tag: "COMPONENT VAULT",
      icon: "parts",
      title: "Open 100-Component Hardware Vault & Datasheets",
      sub: "ESP32, RP2040, STM32, MOSFETs, Op-Amps, Sensors & Passives with ±% tolerances",
      desc: "Browse 100 real-world components normalized into OpenCircuit v1 YAML with absolute maximum ratings, ±3σ process tolerances, tempco, ESD ratings & pinouts.",
      keywords: "vault catalog 100 components library datasheet tolerance esp32 stm32 rp2040",
      badge: "VAULT",
      kbd: "B",
      run: () => openCatalogModal(null, null, "vault"),
    },
    {
      group: "EMC · Noise & Fault Injection",
      tag: "SPEC FORGE",
      icon: "parts",
      title: "Spec Forge: Auto-Process Datasheet → OpenCircuit Spec",
      sub: "Paste PDF datasheet text or vendor JSON/YAML dataspec → validate & render in 3D",
      desc: "Converts raw manufacturer datasheets or semi-structured vendor JSON/YAML dataspecs into 12-check validated ocspec/v1 component specs with parametric 3D rendering.",
      keywords: "datasheet ingest auto process dataspec spec forge yaml json custom component",
      badge: "INGEST",
      run: () => openCatalogModal(null, null, "forge"),
    },
    {
      group: "Viewport & Platforms",
      tag: "CAMERA",
      icon: "view3d",
      title: "3D Orbit / Tilt Camera Mode",
      sub: "Smoothly swivel & tilt around the active board area",
      desc: "Switch left-drag to 3D orbital rotation around the board target (or right-drag / Option+drag anytime while keeping left-drag as smooth 1:1 board pan).",
      keywords: "orbit rotate swivel tilt 3d camera drag pan",
      badge: "ORBIT",
      kbd: "O",
      run: () => {
        setActiveTool("orbit");
        setWhisper("3D Orbit mode — drag smoothly to tilt & swivel camera");
      },
    },
  );

  // 4b. 100-Component Normalized Hardware Vault Parts (searchable directly inside Cmd+K!)
  for (const part of state.catalog) {
    items.push({
      group: "100-Part Hardware Vault (Datasheets)",
      tag: part.category.toUpperCase(),
      kind: part.kind,
      title: `${part.mpn} — ${part.name}`,
      sub: `${part.manufacturer} · ${part.package} · ±${part.specs.tolerance_pct}% · $${part.unit_price_usd.toFixed(2)}`,
      desc: `${part.summary} (${part.specs.technology}, ${part.specs.v_supply_nom_v}V nom, ${part.specs.tempco_ppm} ppm/°C, ${part.specs.esd_hbm_kv}kV ESD).`,
      keywords: `${part.part_id} ${part.mpn} ${part.manufacturer} ${part.name} ${part.category} ${part.package} ${part.lcsc_part} ${part.summary}`,
      badge: "SPEC",
      run: () => openCatalogModal(part.part_id),
    });
  }

  // 5. Viewport & Board Platforms
  items.push(
    {
      group: "Viewport & Platforms",
      tag: "VIEWPORT",
      icon: "view3d",
      title: "3D Hardware Stage",
      sub: "Full-bleed WebGPU / WebGL2 3D workbench",
      desc: "Switch viewport to full 3D WebGPU hardware rendering with orbit, pan, cursor-anchored zoom, and live telemetry hover cards.",
      keywords: "3d viewport stage webgpu canvas",
      badge: "3D",
      run: () => document.querySelector('#view-tab-group [data-view="3d"]')?.click(),
    },
    {
      group: "Viewport & Platforms",
      tag: "VIEWPORT",
      icon: "view2d",
      title: "2D IEEE Schematic View",
      sub: "Interactive 2D circuit schematic & pin wiring",
      desc: "Switch viewport to 2D IEEE schematic canvas with color-coded live node voltages and pin-to-pin wiring.",
      keywords: "2d schematic ieee diagram wire",
      badge: "2D",
      run: () => document.querySelector('#view-tab-group [data-view="2d"]')?.click(),
    },
    {
      group: "Viewport & Platforms",
      tag: "VIEWPORT",
      icon: "split",
      title: "Split 3D + 2D Synchronized View",
      sub: "Side-by-side hardware board & schematic",
      desc: "Display the 3D hardware board and 2D schematic side-by-side with synchronized probing and live updates.",
      keywords: "split dual side by side 3d 2d",
      badge: "SPLIT",
      run: () => document.querySelector('#view-tab-group [data-view="split"]')?.click(),
    },
    {
      group: "Viewport & Platforms",
      tag: "SUBSTRATE",
      icon: "pcb",
      title: "Switch to 4-Layer FR4 PCB",
      sub: "Production solder mask, ENIG pads & plated vias",
      desc: "Multi-layer rigid fiberglass PCB with customizable solder mask, ENIG gold pads, plated through-hole vias, and copper pours.",
      keywords: "pcb fr4 rigid board solder mask production",
      badge: "PCB",
      run: () => applyBoardStyle("pcb"),
    },
    {
      group: "Viewport & Platforms",
      tag: "SUBSTRATE",
      icon: "breadboard",
      title: "Switch to Solderless Breadboard",
      sub: "830-tie ivory ABS board · 2.54mm pitch · 3D jumper wires",
      desc: "830-tie ivory ABS prototyping board with 2.54mm (0.1\") tie-strip matrix, red/blue power rails, and sculpted 3D arched jumper wires.",
      keywords: "breadboard protoboard solderless 830 jumper wire 2.54mm",
      badge: "PROTO",
      run: () => applyBoardStyle("breadboard"),
    },
    {
      group: "Viewport & Platforms",
      tag: "SUBSTRATE",
      icon: "perfboard",
      title: "Switch to Phenolic Perfboard",
      sub: "FR-2 copper donut pad matrix & hookup bridges",
      desc: "FR-2 perfboard matrix with 2.54mm copper donut pads, hand-soldered tin underside tracks, and top-side hookup bridges.",
      keywords: "perfboard veroboard stripboard fr2 donut solder",
      badge: "PERF",
      run: () => applyBoardStyle("perfboard"),
    },
    {
      group: "Viewport & Platforms",
      tag: "SUBSTRATE",
      icon: "flex",
      title: "Switch to Kapton Flex FPC",
      sub: "0.35mm polyimide ribbon with ENIG ZIF edge fingers",
      desc: "Ultra-thin 0.35mm amber polyimide flexible circuit ribbon with gold ZIF edge connector fingers.",
      keywords: "flex fpc kapton polyimide ribbon flexible zif",
      badge: "FLEX",
      run: () => applyBoardStyle("flex_fpc"),
    },
  );

  // 6. Studio Actions, Projects, Preferences & Instruments
  items.push(
    {
      group: "Studio Actions",
      tag: "NEW PROJECT",
      icon: "plus",
      title: "New Blank 4-Layer PCB",
      sub: "Start a fresh custom PCB canvas with 5V power pilot",
      desc: "Creates a clean blank 4-layer FR4 PCB seeded with a 5V bench rail and emerald power pilot LED ready for custom design.",
      keywords: "new blank create pcb scratch empty",
      badge: "NEW",
      run: () => createNewBoard("pcb"),
    },
    {
      group: "Studio Actions",
      tag: "NEW PROJECT",
      icon: "breadboard",
      title: "New Blank Solderless Breadboard",
      sub: "Start a fresh 830-tie 2.54mm prototype board",
      desc: "Creates a clean 830-tie ivory breadboard snapped to 2.54mm pitch with a 5V power pilot ready for interactive prototyping.",
      keywords: "new blank create breadboard scratch prototype",
      badge: "NEW",
      run: () => createNewBoard("breadboard"),
    },
    {
      group: "Studio Actions",
      tag: "PROJECT",
      icon: "save",
      title: "Save Active Circuit to Project",
      sub: "Persist live circuit YAML and board edits inside the active project",
      desc: "Snapshots your active circuit YAML and component layout into the current OpenCircuit project.",
      keywords: "save store persist local project circuit",
      kbd: "⌘S",
      badge: "SAVE",
      run: () => saveCurrentProject(),
    },
    {
      group: "Studio Actions",
      tag: "HUB",
      icon: "spark",
      title: "Open Studio Project Hub & Builder Stories",
      sub: "Switch projects, import/export .ocproj.json, or start a guided hardware build story",
      desc: "Opens the Studio Project Hub with disk-persisted project cards, revision counts, and 4 guided end-to-end hardware Builder Stories.",
      keywords: "hub projects workspace switch stories builder guide import export",
      badge: "HUB",
      run: () => openProjectHubModal(),
    },
    {
      group: "Studio Actions",
      tag: "SNAPSHOT",
      icon: "save",
      title: "Save Revision Snapshot (Checkpoint)",
      sub: "Persist a restorable named revision (Rev 1.0, Rev 2.0) to disk & project history",
      desc: "Captures the active circuit YAML, parts count, and DRC summary into restorable Revision History.",
      keywords: "snapshot revision checkpoint version restore history backup",
      badge: "REV",
      run: () => saveCircuitSnapshot(),
    },
    {
      group: "Studio Actions",
      tag: "IMPORT",
      icon: "file",
      title: "Open .oc.yaml / KiCad / Altium File…",
      sub: "Import local circuit YAML or external CAD PCB board",
      desc: "Open a local OpenCircuit .oc.yaml file, KiCad 8 .kicad_pcb, or Altium ASCII .PcbDoc directly into the engine.",
      keywords: "open load import file yaml kicad altium pcbdoc",
      badge: "OPEN",
      run: () => el("input-kicad-file")?.click(),
    },
    {
      group: "Studio Actions",
      tag: "PREFERENCES",
      icon: "gear",
      title: state.prefs.richTooltips ? "Disable Rich Hover Tooltips" : "Enable Rich Hover Tooltips",
      sub: "Toggle descriptive explanatory tooltip cards on all studio options",
      desc: "Enables or disables the styled floating explanation cards when hovering render modes, tools, DSO triggers, and EMC controls.",
      keywords: "tooltip tooltips help hints description settings preferences",
      badge: state.prefs.richTooltips ? "ON" : "OFF",
      run: () => {
        const next = !state.prefs.richTooltips;
        state.prefs.richTooltips = next;
        setRichTooltipsEnabled(next);
        saveStudioPrefs();
        syncStudioPrefsUi();
        setWhisper(next ? "Rich tooltips enabled" : "Rich tooltips disabled");
      },
    },
    {
      group: "Studio Actions",
      tag: "PREFERENCES",
      icon: "scope",
      title: state.prefs.darkCharts ? "Switch Charts to Light Paper Theme" : "Switch Charts to OLED Dark Lab Theme",
      sub: "Toggle Tektronix dark OLED glass vs editorial paper chart theme",
      desc: "Switches DSO, FFT, I–V characteristic curves, VNA S-parameters, TDR, Eye Diagram, and Sweep charts between dark OLED glass and light paper.",
      keywords: "chart graph theme dark oled light paper dso scope style",
      badge: state.prefs.darkCharts ? "OLED" : "LIGHT",
      run: () => {
        state.prefs.darkCharts = !state.prefs.darkCharts;
        saveStudioPrefs();
        syncStudioPrefsUi();
        drawRfSiCanvas();
        drawParametricSweep();
        if (el("stage").dataset.inspecting === "true") updateLiveDsoCanvases();
      },
    },
    {
      group: "Studio Actions",
      tag: "DSO PHOSPHOR",
      icon: "scope",
      title: state.prefs.dsoPersist ? "Disable DSO Phosphor Persistence" : "Enable DSO Phosphor Persistence",
      sub: "Overlay decaying afterglow sweep trails for noise & jitter",
      desc: "Toggles Tektronix DPO-style decaying afterglow trails on the oscilloscope to reveal thermal noise spread, EMI modulation, and timing jitter.",
      keywords: "persist persistence phosphor afterglow dpo jitter noise dso",
      badge: state.prefs.dsoPersist ? "ON" : "OFF",
      run: () => {
        state.prefs.dsoPersist = !state.prefs.dsoPersist;
        if (!state.prefs.dsoPersist) state.dsoPersistTrails = [];
        saveStudioPrefs();
        syncStudioPrefsUi();
      },
    },
    {
      group: "Studio Actions",
      tag: "PROFILER",
      icon: "gauge",
      title: "Toggle Live Engine Profiler",
      sub: "Real-time FPS, P50/P95 flamegraph, fast-patch rate & anomalies",
      desc: "Inspect live WebGPU frame timing, MNA solver latency, 4KB GPU telemetry patch hit rate, vertex counts, and export Perfetto Chrome traces.",
      keywords: "profiler perf performance fps benchmark flamegraph perfetto trace",
      kbd: "P",
      badge: "PERF",
      run: () => togglePerfHud(),
    },
    {
      group: "Studio Actions",
      tag: "PROFILER",
      icon: "file",
      title: "Export Perfetto / Chrome Trace (.JSON)",
      sub: "Download microsecond engine spans for ui.perfetto.dev",
      desc: "Exports captured frame-by-frame MNA physics, geometry patch, and WebGPU submit spans in Chrome Trace Event JSON format.",
      keywords: "trace perfetto chrome json export profile",
      badge: "TRACE",
      run: () => el("btn-perf-trace")?.click(),
    },
    {
      group: "Studio Actions",
      tag: "DOCS",
      icon: "file",
      title: "Open Engineering Documentation Portal",
      sub: "Architecture, YAML DSL, ocspec/v1, DRC-301, SDKs & 20-tool MCP reference",
      desc: "Opens the searchable OpenCircuit documentation portal (/docs) covering engine internals, autorouting, CAM exports, and polyglot SDKs.",
      keywords: "docs documentation reference guide yaml ocspec mcp sdk api help",
      badge: "DOCS",
      run: () => window.open("./docs.html", "_blank", "noopener"),
    },
    {
      group: "Studio Actions",
      tag: "MCP",
      icon: "spark",
      title: "Open Circuit MCP Setup, Docs & Usage",
      sub: "Configure Claude Code, Codex, or Cursor with 20 Rust EDA tools",
      desc: "Opens the interactive Circuit MCP setup, usage recipes, resources, and live JSON-RPC tool tester (/mcp) for local stdio and Streamable HTTP SSE sync.",
      keywords: "mcp claude codex cursor setup tools jsonrpc sse agent usage recipes",
      badge: "MCP",
      run: () => window.open("./mcp.html", "_blank", "noopener"),
    },
    {
      group: "Studio Actions",
      tag: "LIBRARY",
      icon: "file",
      title: "Open 100-Part Component Library Explorer",
      sub: "Browse datasheets, ratings, pinouts & downloadable ocspec/v1 specs",
      desc: "Opens the dedicated 100-part hardware component explorer (/components) with live category filtering, vendor datasheets, and YAML/JSON ocspec/v1 export.",
      keywords: "components library catalog vault esp32 stm32 mosfet datasheet ocspec lcsc",
      badge: "PARTS",
      run: () => window.open("./components.html", "_blank", "noopener"),
    },
    {
      group: "Studio Actions",
      tag: "SPEC",
      icon: "file",
      title: "Open The OpenCircuit Spec & Validator",
      sub: "opencircuit: v1 board IR, ocspec/v1 schema & live YAML validator",
      desc: "Opens the formal OpenCircuit specification (/spec) with interactive in-browser YAML validation and live :8080 compilation.",
      keywords: "spec specification schema yaml ocspec validator grammar keepouts",
      badge: "SPEC",
      run: () => window.open("./spec.html", "_blank", "noopener"),
    },
    {
      group: "Studio Actions",
      tag: "DOWNLOAD",
      icon: "spark",
      title: "Open Studio Features & Desktop Downloads",
      sub: "macOS Metal, Linux Vulkan, Windows DX12 & browser support matrix",
      desc: "Opens the Studio capabilities & platform downloads view (/studio-features) with OS detection, optics switcher, and support matrix.",
      keywords: "studio features download desktop macos linux windows metal vulkan webgpu",
      badge: "APPS",
      run: () => window.open("./studio.html", "_blank", "noopener"),
    },
    {
      group: "Studio Actions",
      tag: "OVERVIEW",
      icon: "spark",
      title: "Open OpenCircuit Landing Page",
      sub: "Interactive product overview, shader comparisons & release benchmarks",
      desc: "Opens the OpenCircuit overview page (/landing) with interactive shader previews, WebGPU demos, and release benchmark tables.",
      keywords: "landing home overview marketing product showcase benchmarks",
      badge: "WEB",
      run: () => window.open("./landing.html", "_blank", "noopener"),
    },
    {
      group: "Studio Actions",
      tag: "DIFF",
      icon: "file",
      title: "Open Hardware ECO Diff & Revision Compare",
      sub: "Compare live board vs baseline, snapshot, preset, or YAML/KiCad/SPICE with RFC-8785 hashes",
      desc: "Computes structural component, netlist, SI value, copper, BOM, and DRC deltas with Dual RFC-8785 hash impact classification and PR-ready Markdown export.",
      keywords: "eco diff compare revision snapshot hash rfc8785 markdown pr changelog bom delta",
      badge: "ECO",
      run: () => openEcoDiffModal(),
    },
    {
      group: "Studio Actions",
      tag: "TOOL",
      icon: "ruler",
      title: "3D Distance Caliper & ΔV Probe",
      sub: "Measure mm / mil clearance and live pin-to-pin voltage ΔV",
      desc: "Click any two board points or component pins in 3D to measure physical clearance (mm / mil) and instantaneous differential voltage ΔV.",
      keywords: "caliper measure distance clearance mm mil delta voltage probe",
      kbd: "L",
      badge: "TOOL",
      run: () => setActiveTool("measure"),
    },
    {
      group: "Studio Actions",
      tag: "CAMERA",
      icon: "view3d",
      title: "Fit Board to Viewport",
      sub: "Reset 3D camera & 2D schematic pan/zoom",
      desc: "Smoothly reframes the 3D camera distance and 2D schematic viewBox to fit the entire active board.",
      keywords: "fit zoom reset camera center frame",
      kbd: "0",
      badge: "FIT",
      run: () => fitViewportToBoard(),
    },
    {
      group: "Studio Actions",
      tag: "CAPTURE",
      icon: "cam",
      title: "Capture High-Res Render (.PNG)",
      sub: "Download current 3D WebGPU studio viewport snapshot",
      desc: "Captures the live WebGPU canvas immediately after frame presentation and downloads a high-resolution PNG render.",
      keywords: "png screenshot capture render image export photo",
      badge: "PNG",
      run: () => { state.pendingPngExport = true; },
    },
    {
      group: "Studio Actions",
      tag: "LAYOUT",
      icon: "spark",
      title: "Optimize PCB Placement",
      sub: "Minimize HPWL wirelength & clear courtyard overlaps",
      desc: "Runs force-directed spring placement + overlap legalizer and autoroutes copper traces.",
      keywords: "optimize placement auto layout hpwl wirelength route",
      badge: "OPT",
      run: () => el("btn-opt-run").click(),
    },
    {
      group: "Studio Actions",
      tag: "PROTOTYPING",
      icon: "perfboard",
      title: "Snap Components to 2.54mm Grid",
      sub: "Align all parts onto 0.1\" breadboard/perfboard pitch",
      desc: "Snaps every component position cleanly onto standard 2.54mm (100 mil) breadboard / perfboard grid holes.",
      keywords: "snap grid 2.54mm pitch align holes",
      badge: "GRID",
      run: () => el("btn-snap-pitch").click(),
    },
    {
      group: "Studio Actions",
      tag: "STACKUP",
      icon: "xray",
      title: "Toggle 4-Layer Stackup Explode",
      sub: "Peel copper layers and components apart in 3D",
      desc: "Separates top copper, FR4 substrate, bottom copper, and component bodies vertically in 3D to inspect internal planes.",
      keywords: "explode stackup layers peel 3d z-axis",
      badge: "3D",
      run: () => state.setExplode?.(state.layerExplode > 0.1 ? 0.0 : 0.85),
    },
    {
      group: "Studio Actions",
      tag: "COPPER",
      icon: "pcb",
      title: "Toggle GND Polygon Copper Pour",
      sub: "4-spoke thermal reliefs & ground plane",
      desc: "Toggles the flooded GND copper plane with 4-spoke thermal relief ties and increased in-plane thermal conductivity.",
      keywords: "gnd ground pour polygon plane copper thermal relief",
      badge: "POUR",
      run: () => state.toggleLayerVisibility?.("pour"),
    },
    {
      group: "Studio Actions",
      tag: "MECHANICAL",
      icon: "view3d",
      title: "Toggle 3D Mechanical Enclosure Cage",
      sub: "Check component ceiling headroom & collisions",
      desc: "Overlays a wireframe mechanical enclosure box and flags tall components (TO-220 heatsinks, caps) colliding with the lid.",
      keywords: "enclosure case cage mechanical fit collision headroom height",
      badge: "ENC",
      run: () => state.toggleLayerVisibility?.("enc"),
    },
    {
      group: "Studio Actions",
      tag: "ANALYZER",
      icon: "scope",
      title: "Open SI & FEM Thermal / Eye Bench",
      sub: "2D PDE thermal/PDN field, VNA S11/S21, TDR, PRBS-7 Eye",
      desc: "Opens the Signal Integrity & 2D Finite-Element analyzer tab for thermal maps, PDN IR-drop, S-parameters, TDR, and Eye Diagrams.",
      keywords: "si fem thermal pdn vna sparam tdr eye diagram sweep monte carlo",
      badge: "FEM",
      run: () => openBoardInspectorTab("nets"),
    },
    {
      group: "Studio Actions",
      tag: "VERIFICATION",
      icon: "check",
      title: "Open DRC / DFM Rules & Violations",
      sub: "Constraint matrix, clearance & acid-trap check",
      desc: "Inspects real-time Design Rule Check and Electrical Rule Check violations and editable manufacturing tolerances.",
      keywords: "drc erc dfm violations rules clearance annular ring",
      badge: "DRC",
      run: () => openBoardInspectorTab("drc"),
    },
    {
      group: "Studio Actions",
      tag: "MANUFACTURING",
      icon: "file",
      title: "Download Fab Gerbers (.ZIP)",
      sub: "9-layer RS-274X + Excellon drill + Pick-and-Place CPL",
      desc: "Packages complete fab-ready RS-274X Gerber layers, Excellon drill file, and Pick-and-Place CPL CSV into a single PKZIP archive.",
      keywords: "gerber zip fab cam manufacturing drill cpl jlcpcb pcbway",
      badge: "CAM",
      run: () => el("btn-export-fab-zip").click(),
    },
    {
      group: "Studio Actions",
      tag: "MECHANICAL CAD",
      icon: "view3d",
      title: "Export STEP AP214 Mechanical CAD (.step)",
      sub: "ISO-10303-21 solid BREP board & component assembly",
      desc: "Generates an ISO-10303-21 STEP AP214 3D CAD file for mechanical fit verification in SolidWorks, Fusion 360, or FreeCAD.",
      keywords: "step ap214 mechanical cad 3d export solidworks fusion",
      badge: "STEP",
      run: () => el("btn-export-step").click(),
    },
    {
      group: "Studio Actions",
      tag: "MANUFACTURING",
      icon: "file",
      title: "Export IPC-2581 Rev B Unified XML",
      sub: "Complete fabrication, netlist & BOM package",
      desc: "Exports an industry-standard IPC-2581 Rev B XML manufacturing package combining stackup, copper geometry, and BOM.",
      keywords: "ipc2581 ipc xml unified manufacturing export",
      badge: "IPC",
      run: () => el("btn-export-ipc2581").click(),
    },
    {
      group: "Studio Actions",
      tag: "CAD IMPORT",
      icon: "file",
      title: "Load Sample KiCad 8 Board (.kicad_pcb)",
      sub: "Import external S-expression PCB design",
      desc: "Loads an example KiCad 8 S-expression PCB file through the native Rust parser and renders it in 3D.",
      keywords: "kicad import sample pcb external",
      badge: "CAD",
      run: () => el("btn-kicad-sample").click(),
    },
    {
      group: "Studio Actions",
      tag: "CAD IMPORT",
      icon: "file",
      title: "Load Sample Altium Board (.PcbDoc)",
      sub: "Import external Altium ASCII board design",
      desc: "Loads an example Altium Designer ASCII PcbDoc board through the native Rust importer.",
      keywords: "altium pcbdoc import sample external",
      badge: "CAD",
      run: () => el("btn-altium-sample").click(),
    },
  );

  // 7. All Built-in Library Circuits (searchable by name, category, AND full hardware description!)
  state.presets.forEach((p, idx) => {
    const num = String(idx + 1).padStart(2, "0");
    items.push({
      group: "Circuit Library (01—10)",
      tag: p.category,
      iconDot: MASK_CSS[p.solder_mask] || "#1b2029",
      title: `${num} · ${p.name}`,
      sub: `${p.category} · ${p.component_count} parts · ${p.width_mm}×${p.height_mm}mm`,
      desc: p.description,
      keywords: `${p.id} ${p.name} ${p.category} ${p.description} ${p.solder_mask} circuit preset topology`,
      badge: num,
      run: () => loadPresetById(p.id),
    });
  });
  return items;
}

function updateCmdKPreview() {
  const active = state.cmdkItems[state.cmdkIdx];
  const tagEl = el("cmdk-preview-tag");
  const descEl = el("cmdk-preview-desc");
  if (!tagEl || !descEl) return;
  if (!active) {
    tagEl.textContent = "SEARCH";
    descEl.textContent = "No matching commands, components, or descriptions.";
    return;
  }
  tagEl.textContent = active.tag || active.group;
  descEl.textContent = active.desc || active.sub || active.title;
}

function renderCmdKIconHtml(it) {
  if (it.iconImg) {
    return `<span class="cmdk-ico"><img src="${it.iconImg}" alt="" /></span>`;
  }
  if (it.iconDot) {
    return `<span class="cmdk-ico"><span class="cmdk-ico-dot" style="background:${it.iconDot}"></span></span>`;
  }
  const svg = CMDK_ICONS[it.icon] || CMDK_ICONS.spark;
  return `<span class="cmdk-ico">${svg}</span>`;
}

function escAttr(s) {
  return String(s || "").replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}
const escapeHtml = escAttr;

let _sqliteCmdkTimer = null;
function scheduleSqliteCmdKSearch(rawQ) {
  if (state.cmdkSqliteQuery === rawQ || state.cmdkSqlitePending === rawQ) return;
  if (_sqliteCmdkTimer) clearTimeout(_sqliteCmdkTimer);
  _sqliteCmdkTimer = setTimeout(async () => {
    state.cmdkSqlitePending = rawQ;
    try {
      const res = await fetch(`${WORKSPACE_API_BASE}/api/v1/state/search?q=${encodeURIComponent(rawQ)}`);
      if (!res.ok) return;
      const data = await res.json();
      if ((el("cmdk-input")?.value || "").trim().toLowerCase() !== rawQ) return;
      state.cmdkSqliteQuery = rawQ;
      state.cmdkSqliteItems = (data.results || []).slice(0, 8).map((r) => ({
        group: "SQLite Workspace DB (Runs · Notes · Revisions)",
        title: escapeHtml(r.title || r.id),
        sub: escapeHtml(r.snippet || `${r.kind} · ${r.circuitId || r.projectId || ""}`),
        desc: `Stored in embedded SQLite WAL (${r.kind})`,
        badge: escapeHtml(String(r.kind || "db").toUpperCase()),
        tag: "SQLITE",
        icon: "layers",
        run: () => {
          if (r.kind === "project" && r.projectId && typeof switchToProject === "function") {
            switchToProject(r.projectId);
          } else {
            document.querySelector('#tools-tabs [data-tool="perf"]')?.click();
            refreshLabNotebookUi();
            setWhisper(`Opened SQLite ${r.kind}: ${r.title || r.id}`);
          }
        },
      }));
      if (state.cmdkOpen) renderCmdKList();
    } catch {
    } finally {
      if (state.cmdkSqlitePending === rawQ) state.cmdkSqlitePending = "";
    }
  }, 140);
}

function renderCmdKList() {
  const list = el("cmdk-list");
  const countEl = el("cmdk-count");
  if (!list) return;
  const rawQ = (el("cmdk-input")?.value || "").trim().toLowerCase();
  const all = buildCmdKCatalog();
  let filtered;
  if (rawQ) {
    const tokens = rawQ.split(/\s+/).filter(Boolean);
    const scored = [];
    for (const it of all) {
      const titleLow = it.title.toLowerCase();
      const hay = `${it.title} ${it.sub} ${it.desc || ""} ${it.group} ${it.tag || ""} ${it.badge} ${it.keywords || ""}`.toLowerCase();
      if (tokens.every((tk) => hay.includes(tk))) {
        let score = 0;
        if (titleLow.startsWith(rawQ)) score += 100;
        else if (titleLow.includes(rawQ)) score += 60;
        else if ((it.sub || "").toLowerCase().includes(rawQ)) score += 30;
        else score += 10;
        scored.push({ it, score });
      }
    }
    scored.sort((a, b) => b.score - a.score);
    // Keep highest-scoring group first while clustering rows within each group so headers never duplicate
    const groupOrder = [];
    const grouped = new Map();
    for (const s of scored) {
      if (!grouped.has(s.it.group)) {
        grouped.set(s.it.group, []);
        groupOrder.push(s.it.group);
      }
      grouped.get(s.it.group).push(s.it);
    }
    filtered = groupOrder.flatMap((g) => grouped.get(g)).slice(0, 64);
    if (rawQ.length >= 2) {
      scheduleSqliteCmdKSearch(rawQ);
      if (state.cmdkSqliteQuery === rawQ && Array.isArray(state.cmdkSqliteItems) && state.cmdkSqliteItems.length > 0) {
        filtered = [...filtered, ...state.cmdkSqliteItems].slice(0, 72);
      }
    }
  } else {
    // Curated overview across Shaders, EMC Noise, Switches/Components, Actions & Circuits
    const switches = all.filter((it) => it.group === "Live Switches").slice(0, 2);
    const shaders = all.filter((it) => it.group === "Render Shaders");
    const emc = all.filter((it) => it.group === "EMC · Noise & Fault Injection").slice(0, 4);
    const comps = all.filter((it) => it.group === "Inspect Component (DSO)").slice(0, 3);
    const actions = all.filter((it) => it.group === "Studio Actions").slice(0, 4);
    const circuits = all.filter((it) => it.group === "Circuit Library (01—10)").slice(0, 3);
    filtered = [...switches, ...shaders, ...emc, ...actions, ...comps, ...circuits];
  }
  state.cmdkItems = filtered;
  if (state.cmdkIdx >= filtered.length) state.cmdkIdx = 0;

  if (countEl) {
    countEl.textContent = rawQ ? `${filtered.length} result${filtered.length === 1 ? "" : "s"}` : `${all.length} commands`;
    countEl.classList.remove("hidden");
  }

  if (filtered.length === 0) {
    list.innerHTML = `<div class="tree-empty" style="padding:20px">No matching commands, components, or descriptions</div>`;
    updateCmdKPreview();
    return;
  }

  let html = "";
  let lastGroup = "";
  filtered.forEach((it, idx) => {
    if (it.group !== lastGroup) {
      html += `<div class="cmdk-group-label">${it.group}</div>`;
      lastGroup = it.group;
    }
    html += `<div class="cmdk-item ${idx === state.cmdkIdx ? "active" : ""}" data-cmdk-idx="${idx}" data-tip-tag="${escAttr(it.tag || it.group)}" data-tip-title="${escAttr(it.title)}" data-tip-body="${escAttr(it.desc || it.sub)}" ${it.kbd ? `data-tip-kbd="${escAttr(it.kbd)}"` : ""}>
      <div class="cmdk-item-left">
        ${renderCmdKIconHtml(it)}
        <div class="cmdk-item-text">
          <span class="cmdk-item-title">${it.title}</span>
          <span class="cmdk-item-sub">${it.sub}</span>
        </div>
      </div>
      <div class="cmdk-item-right">
        ${it.kbd ? `<span class="cmdk-item-kbd">${it.kbd}</span>` : ""}
        <span class="cmdk-item-badge">${it.badge}</span>
      </div>
    </div>`;
  });
  list.innerHTML = html;
  updateCmdKPreview();

  for (const row of list.querySelectorAll("[data-cmdk-idx]")) {
    const i = Number(row.dataset.cmdkIdx);
    row.onmouseenter = () => {
      state.cmdkIdx = i;
      highlightCmdKItem(false);
    };
    row.onclick = () => {
      closeCmdK();
      state.cmdkItems[i]?.run();
    };
  }
}

function highlightCmdKItem(scroll = true) {
  const rows = document.querySelectorAll("#cmdk-list [data-cmdk-idx]");
  rows.forEach((r) => {
    const active = Number(r.dataset.cmdkIdx) === state.cmdkIdx;
    r.classList.toggle("active", active);
    if (active && scroll) r.scrollIntoView({ block: "nearest" });
  });
  updateCmdKPreview();
}

// ============================================================================
// 100-Component Normalized OpenCircuit Hardware Vault & Datasheet Explorer
// ============================================================================

function formatVaultPrimaryValue(part) {
  const v = part.primary_value;
  if (part.kind === "resistor") {
    if (v >= 1e6) return `${(v / 1e6).toFixed(2)} MΩ`;
    if (v >= 1e3) return `${(v / 1e3).toFixed(v >= 10e3 ? 1 : 2)} kΩ`;
    return `${v < 1 ? v.toFixed(2) : v.toFixed(1)} Ω`;
  }
  if (part.kind === "capacitor") {
    if (v >= 1e-6) return `${(v * 1e6).toFixed(v >= 10e-6 ? 0 : 1)} µF`;
    if (v >= 1e-9) return `${(v * 1e9).toFixed(0)} nF`;
    return `${(v * 1e12).toFixed(0)} pF`;
  }
  if (part.kind === "inductor") {
    if (v >= 1e-3) return `${(v * 1e3).toFixed(1)} mH`;
    return `${(v * 1e6).toFixed(1)} µH`;
  }
  if (part.kind === "voltage_source" || part.kind === "clock") {
    return part.secondary_value > 0 ? `${v.toFixed(1)}V · ${part.secondary_value.toFixed(1)}Hz` : `${v.toFixed(2)} V`;
  }
  if (part.kind === "led" || part.kind === "diode") return `Vf ${v.toFixed(2)} V`;
  if (part.kind === "mosfet_n" || part.kind === "mosfet_p") return `Vth ${v.toFixed(2)} V`;
  if (part.kind === "bjt_npn") return `hFE ${part.gain.toFixed(0)}`;
  if (part.kind === "op_amp") return `Av ${(part.gain / 1000).toFixed(0)}k`;
  return `${v}`;
}

function renderSidebarVaultMatches(query) {
  const box = el("sidebar-vault-matches");
  if (!box) return;
  if (!query || !state.catalog?.length) {
    box.classList.add("hidden");
    box.innerHTML = "";
    return;
  }
  const matches = state.catalog
    .filter((p) => `${p.mpn} ${p.name} ${p.manufacturer} ${p.category} ${p.package} ${p.summary}`.toLowerCase().includes(query))
    .slice(0, 6);
  if (matches.length === 0) {
    box.classList.add("hidden");
    box.innerHTML = "";
    return;
  }
  box.classList.remove("hidden");
  box.innerHTML = matches
    .map(
      (p) => `<div class="sv-row">
        <div class="sv-info">
          <div class="sv-mpn mono">${p.mpn}</div>
          <div class="sv-name">${p.name}</div>
        </div>
        <div class="sv-actions">
          <button class="mini-btn" data-sv-spec="${p.part_id}" title="Inspect Datasheet &amp; Tolerances">Spec</button>
          <button class="mini-btn" data-sv-place="${p.part_id}" title="Place on Board">+ Add</button>
        </div>
      </div>`,
    )
    .join("");
  for (const btn of box.querySelectorAll("[data-sv-spec]")) {
    btn.onclick = () => openCatalogModal(btn.dataset.svSpec);
  }
  for (const btn of box.querySelectorAll("[data-sv-place]")) {
    btn.onclick = () => placeCatalogPart(btn.dataset.svPlace);
  }
}

function refreshCatalogFromEngine() {
  if (!state.engine) return;
  state.catalog = JSON.parse(state.engine.list_component_catalog_json());
  const customIds = JSON.parse(state.engine.list_custom_spec_ids_json());
  state.customSpecIds = new Set(customIds.map((s) => s.toLowerCase()));
  if (el("vault-total-num")) el("vault-total-num").textContent = String(state.catalog.length);
}

function openCatalogModal(selectPartId = null, initialQuery = null, initialTab = "vault") {
  const modal = el("catalog-modal");
  if (!modal || !state.catalog?.length) return;
  state.catalogOpen = true;
  refreshCatalogFromEngine();
  if (selectPartId) {
    state.catalogSelectedId = selectPartId;
    state.catalogCategory = "All";
  }
  if (initialQuery !== null && el("catalog-search")) {
    el("catalog-search").value = initialQuery;
  }
  modal.classList.remove("hidden");
  switchVaultTab(initialTab);
  if (initialTab === "vault") {
    renderCatalogModal();
    setTimeout(() => {
      if (!selectPartId) el("catalog-search")?.focus();
    }, 40);
  }
}

function switchVaultTab(tab) {
  state.vaultTab = tab === "forge" ? "forge" : "vault";
  document.querySelectorAll("#vault-mode-tabs button").forEach((b) => {
    b.classList.toggle("active", b.dataset.vaultTab === state.vaultTab);
  });
  el("catalog-pane-vault")?.classList.toggle("hidden", state.vaultTab !== "vault");
  el("catalog-pane-forge")?.classList.toggle("hidden", state.vaultTab !== "forge");
  el("catalog-count-pill")?.classList.toggle("hidden", state.vaultTab !== "vault");
  if (state.vaultTab === "vault") {
    renderCatalogModal();
  } else {
    initForgeSamples();
    if (!state.forgeResult && state.sampleDatasheets.length > 0) {
      el("forge-raw-input").value = state.sampleDatasheets[0].raw_content;
      runDatasheetAutoIngest();
    } else {
      renderForgeRightPane();
    }
  }
}

function switchForgeMode(mode, syncEditor = true) {
  state.forgeMode = mode;
  document.querySelectorAll("#forge-input-tabs button").forEach((b) => {
    b.classList.toggle("active", b.dataset.forgeMode === mode);
  });
  el("forge-ingest-panel")?.classList.toggle("hidden", mode !== "ingest");
  el("forge-spec-panel")?.classList.toggle("hidden", mode === "ingest");
  if (mode !== "ingest") {
    if (el("forge-spec-fmt-lbl")) {
      el("forge-spec-fmt-lbl").textContent = mode === "json" ? "ocspec/v1 JSON · Live Compliance Validation" : "ocspec/v1 YAML · Live Compliance Validation";
    }
    if (syncEditor && state.forgeResult) {
      const nextText = mode === "json" ? state.forgeResult.json : state.forgeResult.yaml;
      if (nextText) el("forge-spec-editor").value = nextText;
    }
    validateForgeEditorLive();
  }
}

function initForgeSamples() {
  const bar = el("forge-sample-pills");
  if (!bar || bar.childElementCount > 0 || !state.sampleDatasheets.length) return;
  bar.innerHTML = "";
  for (const s of state.sampleDatasheets) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "mono";
    btn.textContent = s.title.split(" (")[0];
    btn.title = `${s.title} — ${s.subtitle}`;
    btn.onclick = () => {
      bar.querySelectorAll("button").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      el("forge-raw-input").value = s.raw_content;
      runDatasheetAutoIngest();
    };
    bar.appendChild(btn);
  }
  bar.firstElementChild?.classList.add("active");
}

function runDatasheetAutoIngest() {
  if (!state.engine) return;
  const raw = (el("forge-raw-input")?.value || "").trim();
  if (!raw) {
    setWhisper("Paste datasheet text or a vendor JSON/YAML dataspec first");
    return;
  }
  const res = JSON.parse(state.engine.auto_process_datasheet_json(raw));
  state.forgeResult = { ok: true, ...res };
  if (el("forge-spec-editor")) {
    el("forge-spec-editor").value = state.forgeMode === "json" ? res.json : res.yaml;
  }
  const fmtLabels = {
    datasheet_text: "PDF / Raw Datasheet Text",
    vendor_dataspec_json: "Vendor JSON Dataspec",
    vendor_dataspec_yaml: "Vendor YAML Dataspec",
    ocspec_v1: "OpenCircuit ocspec/v1",
  };
  if (el("forge-source-fmt")) {
    el("forge-source-fmt").textContent = fmtLabels[res.source_format] || res.source_format;
  }
  if (el("forge-ingest-status")) {
    el("forge-ingest-status").textContent = `Extracted ${res.extracted_fields.length} fields -> ${res.spec.mpn} (${res.validation.compliance_score_pct}% spec compliant)`;
  }
  const traceWrap = el("forge-trace-wrap");
  const traceTable = el("forge-trace-table");
  if (traceWrap && traceTable) {
    traceWrap.classList.remove("hidden");
    traceTable.innerHTML = res.extracted_fields
      .map(
        (tr) => `<div class="forge-trace-row">
          <span class="forge-trace-field">${escAttr(tr.field)}</span>
          <span class="forge-trace-val" title="${escAttr(tr.raw_match)}">${escAttr(tr.normalized_value)}</span>
          <span class="forge-trace-conf">${tr.confidence_pct}%</span>
        </div>`,
      )
      .join("");
  }
  renderForgeRightPane();
}

function validateForgeEditorLive() {
  if (!state.engine) return;
  const src = el("forge-spec-editor")?.value || "";
  const parsed = JSON.parse(state.engine.validate_component_spec_str(src));
  state.forgeResult = {
    ...(state.forgeResult || {}),
    ...parsed,
  };
  renderForgeRightPane();
}

function drawParametricPackageSvg(spec) {
  if (!spec?.package) {
    return `<div class="muted-xs mono" style="padding:48px 12px;text-align:center;color:#94a3b8">Enter or auto-process a valid component spec to preview its 3D parametric geometry.</div>`;
  }
  const [dx, dz, dy] = spec.package.dimensions_mm || [8, 8, 1.6];
  const bodyHex = spec.package.body_color_hex || "#1e2430";
  const hasShield = Boolean(spec.package.has_rf_shield || spec.package.body_style === "ic_module_rf");
  const style = spec.package.body_style || "ic_package";
  const pinN = Math.max(2, Math.min(24, (spec.pins || []).length));

  // Scale top view cleanly into left box (220x136) and side elevation into right box (140x136)
  const scale = Math.min(118 / Math.max(dx, 2), 92 / Math.max(dz, 2));
  const w = Math.max(24, dx * scale);
  const h = Math.max(20, dz * scale);
  const cx = 112;
  const cy = 74;
  const x0 = cx - w / 2;
  const y0 = cy - h / 2;

  let topGeom = "";
  if (style === "radial_can" || style === "led_dome") {
    const r = Math.min(w, h) * 0.48;
    const fillCol = style === "led_dome" && spec.simulation?.emission_color ? spec.simulation.emission_color : bodyHex;
    topGeom = `<circle cx="${cx}" cy="${cy}" r="${r.toFixed(1)}" fill="${escAttr(fillCol)}" stroke="#94a3b8" stroke-width="1.4"/>
      <circle cx="${cx}" cy="${cy}" r="${(r * 0.42).toFixed(1)}" fill="rgba(255,255,255,0.22)"/>`;
  } else {
    topGeom = `<rect x="${x0.toFixed(1)}" y="${y0.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" rx="3" fill="${escAttr(bodyHex)}" stroke="#64748b" stroke-width="1.3"/>`;
    if (hasShield) {
      const shY = y0 + h * 0.30;
      const shH = h * 0.66;
      const shX = x0 + w * 0.08;
      const shW = w * 0.84;
      topGeom += `
        <rect x="${shX.toFixed(1)}" y="${shY.toFixed(1)}" width="${shW.toFixed(1)}" height="${shH.toFixed(1)}" rx="2" fill="#cbd5e1" stroke="#f8fafc" stroke-width="1"/>
        <text x="${cx}" y="${(shY + shH * 0.54).toFixed(1)}" text-anchor="middle" fill="#0f172a" font-size="8" font-family="monospace" font-weight="700">${escAttr((spec.mpn || "RF").slice(0, 14))}</text>
        <path d="M ${(x0 + w * 0.14).toFixed(1)} ${(y0 + h * 0.22).toFixed(1)} V ${(y0 + h * 0.09).toFixed(1)} H ${(x0 + w * 0.38).toFixed(1)} V ${(y0 + h * 0.22).toFixed(1)} H ${(x0 + w * 0.62).toFixed(1)} V ${(y0 + h * 0.09).toFixed(1)} H ${(x0 + w * 0.86).toFixed(1)} V ${(y0 + h * 0.22).toFixed(1)}" fill="none" stroke="#eab308" stroke-width="2.1" stroke-linecap="square"/>
      `;
    } else {
      topGeom += `<circle cx="${(x0 + 8).toFixed(1)}" cy="${(y0 + 8).toFixed(1)}" r="2.6" fill="#cbd5e1"/>
        <text x="${cx}" y="${cy + 3}" text-anchor="middle" fill="#e2e8f0" font-size="8" font-family="monospace" font-weight="600">${escAttr((spec.mpn || "").slice(0, 12))}</text>`;
    }
    const perSide = Math.max(1, Math.min(8, Math.ceil(pinN / 2)));
    for (let i = 0; i < perSide; i++) {
      const py = y0 + (perSide === 1 ? h * 0.5 : (h * 0.18 + (i / (perSide - 1)) * h * 0.64));
      topGeom += `<rect x="${(x0 - 6).toFixed(1)}" y="${(py - 2).toFixed(1)}" width="6" height="4" fill="#eab308" rx="0.8"/>`;
      topGeom += `<rect x="${(x0 + w).toFixed(1)}" y="${(py - 2).toFixed(1)}" width="6" height="4" fill="#eab308" rx="0.8"/>`;
    }
  }

  // Side elevation (right side)
  const sW = Math.min(92, Math.max(30, w * 0.72));
  const sH = Math.min(54, Math.max(10, dy * 6.5));
  const sx = 310 - sW / 2;
  const sy = 104 - sH;

  return `<svg class="forge-blueprint-svg" viewBox="0 0 390 162" aria-label="Parametric Package Blueprint">
    <defs>
      <pattern id="bpgrid" width="14" height="14" patternUnits="userSpaceOnUse">
        <path d="M 14 0 L 0 0 0 14" fill="none" stroke="rgba(148,163,184,0.12)" stroke-width="0.7"/>
      </pattern>
    </defs>
    <rect width="390" height="162" fill="url(#bpgrid)"/>
    <line x1="226" y1="12" x2="226" y2="150" stroke="rgba(148,163,184,0.22)" stroke-dasharray="3 3"/>
    <text x="12" y="18" fill="#94a3b8" font-size="8.5" font-family="monospace">TOP PLAN · ${escAttr(style.toUpperCase())}</text>
    <text x="238" y="18" fill="#94a3b8" font-size="8.5" font-family="monospace">SIDE ELEVATION</text>
    ${topGeom}
    <text x="${cx}" y="${(y0 + h + 16).toFixed(1)}" text-anchor="middle" fill="#38bdf8" font-size="8.5" font-family="monospace">X ${dx.toFixed(1)} mm</text>
    <text x="${(x0 - 12).toFixed(1)}" y="${cy}" text-anchor="middle" fill="#38bdf8" font-size="8.5" font-family="monospace" transform="rotate(-90 ${(x0 - 12).toFixed(1)} ${cy})">Z ${dz.toFixed(1)} mm</text>
    <line x1="242" y1="106" x2="378" y2="106" stroke="#334155" stroke-width="1.2"/>
    <rect x="${sx.toFixed(1)}" y="${sy.toFixed(1)}" width="${sW.toFixed(1)}" height="${sH.toFixed(1)}" rx="2" fill="${hasShield ? "#cbd5e1" : escAttr(bodyHex)}" stroke="#94a3b8" stroke-width="1.2"/>
    ${hasShield ? `<rect x="${(sx - 4).toFixed(1)}" y="100" width="${(sW + 8).toFixed(1)}" height="5.5" rx="1" fill="${escAttr(bodyHex)}" stroke="#64748b" stroke-width="0.8"/>` : ""}
    <text x="310" y="126" text-anchor="middle" fill="#fbbf24" font-size="8.5" font-family="monospace">H ${dy.toFixed(1)} mm · ${pinN} pins</text>
    <text x="310" y="142" text-anchor="middle" fill="#94a3b8" font-size="8" font-family="monospace">${hasShield ? "RF SHIELD + PCB ANT" : escAttr(spec.package.name || "")}</text>
  </svg>`;
}

function renderForgeRightPane() {
  const banner = el("forge-compliance-banner");
  const issuesEl = el("forge-issues-list");
  const bpCard = el("forge-blueprint-card");
  const digest = el("forge-props-digest");
  const dimsLbl = el("forge-pkg-dims-lbl");
  const btnRender = el("btn-forge-render");
  const btnSave = el("btn-forge-save");
  if (!banner || !bpCard || !digest) return;

  const res = state.forgeResult;
  const val = res?.validation;
  const spec = res?.spec;
  const valid = Boolean(res?.ok && val?.valid && spec);

  banner.className = `forge-compliance-banner mono ${valid ? "" : "fail"}`;
  banner.innerHTML = valid
    ? `<span>✓ SPEC COMPLIANT · ${val.checks_passed}/${val.checks_total} CHECKS</span><span>${val.compliance_score_pct}% PASS</span>`
    : `<span>✕ SPEC VIOLATIONS · ${val?.checks_passed ?? 0}/${val?.checks_total ?? 12} CHECKS</span><span>FIX TO RENDER</span>`;

  const issues = val?.issues || [];
  if (issues.length > 0) {
    issuesEl.classList.remove("hidden");
    issuesEl.innerHTML = issues
      .map(
        (iss) => `<div class="forge-issue-item ${iss.severity === "warning" ? "warning" : ""}">
          <b class="mono">[${iss.severity.toUpperCase()}] ${escAttr(iss.field)}</b>: ${escAttr(iss.message)}
          <div class="muted-xs" style="margin-top:2px">→ ${escAttr(iss.remediation)}</div>
        </div>`,
      )
      .join("");
  } else {
    issuesEl.classList.add("hidden");
    issuesEl.innerHTML = "";
  }

  if (dimsLbl) {
    dimsLbl.textContent = spec?.package?.dimensions_mm
      ? `${spec.package.dimensions_mm[0].toFixed(1)} × ${spec.package.dimensions_mm[1].toFixed(1)} × ${spec.package.dimensions_mm[2].toFixed(1)} mm`
      : "—";
  }
  bpCard.innerHTML = drawParametricPackageSvg(spec);

  if (spec) {
    digest.innerHTML = `
      <div class="forge-prop-cell"><span class="forge-prop-k">MPN / Vendor</span><span class="forge-prop-v">${escAttr(spec.mpn)} · ${escAttr(spec.manufacturer)}</span></div>
      <div class="forge-prop-cell"><span class="forge-prop-k">MNA Model</span><span class="forge-prop-v">${escAttr(spec.simulation.kind)} · val=${spec.simulation.primary_value}</span></div>
      <div class="forge-prop-cell"><span class="forge-prop-k">Voltage Envelope</span><span class="forge-prop-v">${spec.ratings.v_supply_nom_v.toFixed(1)}V (Abs ${spec.ratings.v_abs_max_v.toFixed(1)}V)</span></div>
      <div class="forge-prop-cell"><span class="forge-prop-k">Process Tolerance</span><span class="forge-prop-v">±${spec.tolerances.tolerance_pct}% · ${spec.tolerances.tempco_ppm.toFixed(0)} ppm/°C</span></div>
      <div class="forge-prop-cell"><span class="forge-prop-k">Thermal / ESD</span><span class="forge-prop-v">${spec.ratings.r_theta_ja_c_w.toFixed(0)}°C/W · ±${spec.ratings.esd_hbm_kv.toFixed(1)}kV</span></div>
      <div class="forge-prop-cell"><span class="forge-prop-k">3D Geometry</span><span class="forge-prop-v">${escAttr(spec.package.body_style)} · ${spec.pins.length} pins</span></div>
    `;
  } else {
    digest.innerHTML = "";
  }

  if (btnRender) btnRender.disabled = !valid;
  if (btnSave) btnSave.disabled = !valid;
}

function commitForgeSpec(placeOnBoard) {
  if (!state.engine || !state.forgeResult?.ok || !state.forgeResult?.validation?.valid) return;
  const specSrc = state.forgeMode === "ingest"
    ? state.forgeResult.yaml
    : el("forge-spec-editor")?.value || state.forgeResult.yaml;
  try {
    const out = JSON.parse(state.engine.register_component_spec_json(specSrc, placeOnBoard, Number.NaN, Number.NaN));
    refreshCatalogFromEngine();
    if (placeOnBoard && out.id) {
      closeCatalogModal();
      refreshCircuitState(false);
      openComponentDso(out.id);
      markBuilderEvent("forge_ingest", false);
      markBuilderEvent("forge_render", true);
      setWhisper(`Validated & rendered ${out.id} (${out.mpn}) from ocspec/v1 spec onto 3D board!`);
    } else {
      state.catalogSelectedId = out.part_id;
      switchVaultTab("vault");
      markBuilderEvent("forge_ingest", true);
      setWhisper(`Saved validated spec ${out.mpn} to Hardware Vault (${state.catalog.length} parts)`);
    }
  } catch (err) {
    setWhisper(`Spec compliance rejected: ${err}`);
  }
}

function closeCatalogModal() {
  state.catalogOpen = false;
  el("catalog-modal")?.classList.add("hidden");
}

function openDatasheetForComponent(comp) {
  if (!state.catalog?.length) return;
  if (!comp) {
    openCatalogModal();
    return;
  }
  const metaId = comp.metadata?.catalog_id;
  const pn = (comp.part_number || "").toLowerCase();
  const match =
    state.catalog.find((p) => metaId && p.part_id === metaId) ||
    state.catalog.find((p) => pn && (p.mpn.toLowerCase() === pn || p.mpn.toLowerCase().includes(pn) || pn.includes(p.part_id.replace(/_/g, "")))) ||
    state.catalog.find((p) => p.kind === comp.kind);
  openCatalogModal(match ? match.part_id : state.catalog[0].part_id, "");
}

function placeCatalogPart(partId) {
  if (!state.engine) return;
  try {
    const res = JSON.parse(state.engine.place_catalog_part_json(partId, Number.NaN, Number.NaN));
    closeCatalogModal();
    refreshCircuitState(false);
    openComponentDso(res.id);
    markBuilderEvent("vault_part", true);
    setWhisper(`Placed ${res.id} (${res.mpn}) — drag on board to reposition or press W to wire`);
  } catch (err) {
    setWhisper(`Could not place part: ${err}`);
  }
}

function renderCatalogModal() {
  const listEl = el("catalog-part-list");
  const catsEl = el("catalog-cats");
  const countEl = el("catalog-count-pill");
  if (!listEl || !catsEl || !state.catalog?.length) return;

  const cats = ["All", ...new Set(state.catalog.map((p) => p.category))];
  catsEl.innerHTML = "";
  for (const c of cats) {
    const btn = document.createElement("button");
    btn.className = `cat-pill ${state.catalogCategory === c ? "active" : ""}`;
    btn.textContent = c;
    btn.onclick = () => {
      state.catalogCategory = c;
      renderCatalogModal();
    };
    catsEl.appendChild(btn);
  }

  const q = (el("catalog-search")?.value || "").trim().toLowerCase();
  const filtered = state.catalog.filter((p) => {
    if (state.catalogCategory !== "All" && p.category !== state.catalogCategory) return false;
    if (!q) return true;
    const hay = `${p.part_id} ${p.mpn} ${p.name} ${p.manufacturer} ${p.category} ${p.package} ${p.lcsc_part} ${p.summary} ${p.specs.technology}`.toLowerCase();
    return q.split(/\s+/).every((tk) => hay.includes(tk));
  });

  if (countEl) countEl.textContent = `${filtered.length} / ${state.catalog.length}`;

  if (!filtered.some((p) => p.part_id === state.catalogSelectedId) && filtered.length > 0) {
    state.catalogSelectedId = filtered[0].part_id;
  }

  listEl.innerHTML = "";
  if (filtered.length === 0) {
    listEl.innerHTML = `<div class="tree-empty" style="padding:20px">No matching components in 100-part catalog</div>`;
    el("catalog-detail-pane").innerHTML = `<div class="tree-empty" style="padding:36px">Select a component to inspect its datasheet, tolerances, pinout &amp; OpenCircuit YAML.</div>`;
    return;
  }

  for (const p of filtered) {
    const isCustom = state.customSpecIds.has(p.part_id.toLowerCase());
    const row = document.createElement("button");
    row.type = "button";
    row.className = `cat-part-row ${p.part_id === state.catalogSelectedId ? "active" : ""}`;
    row.innerHTML = `
      <img class="cat-part-thumb" src="${componentThumbSrc(p.kind)}" alt="${escAttr(p.mpn)}" />
      <div class="cat-part-mid">
        <div class="cat-part-top">
          <span class="cat-part-mpn mono">${p.mpn}</span>
          <span class="cat-part-price mono">$${p.unit_price_usd.toFixed(p.unit_price_usd < 0.1 ? 3 : 2)}</span>
        </div>
        <div class="cat-part-name">${p.name}</div>
        <div class="cat-part-meta mono">
          ${isCustom ? `<span class="cat-custom-tag">SPEC</span>` : ""}
          <span>${p.manufacturer}</span>
          <span>·</span>
          <span>${p.package}</span>
          <span class="cat-tol-tag">±${p.specs.tolerance_pct}%</span>
        </div>
      </div>
    `;
    row.onclick = () => {
      state.catalogSelectedId = p.part_id;
      listEl.querySelectorAll(".cat-part-row").forEach((r) => r.classList.remove("active"));
      row.classList.add("active");
      renderCatalogDetail(p);
    };
    listEl.appendChild(row);
  }

  const activePart = filtered.find((p) => p.part_id === state.catalogSelectedId) || filtered[0];
  renderCatalogDetail(activePart);
}

function renderCatalogDetail(part) {
  const pane = el("catalog-detail-pane");
  if (!pane || !part) return;
  const s = part.specs;
  const tol = s.tolerance_pct;
  const nomTxt = formatVaultPrimaryValue(part);
  const loVal = part.primary_value * (1 - tol / 100);
  const hiVal = part.primary_value * (1 + tol / 100);
  const loTxt = formatVaultPrimaryValue({ ...part, primary_value: loVal });
  const hiTxt = formatVaultPrimaryValue({ ...part, primary_value: hiVal });
  const specBundle = state.engine ? JSON.parse(state.engine.get_catalog_part_spec_json(part.part_id)) : null;
  const specYaml = specBundle?.yaml || (state.engine ? state.engine.get_catalog_part_yaml(part.part_id) : "");
  const specJson = specBundle?.json || "";
  const specVal = specBundle?.validation;
  const shownSpecSrc = state.dsSpecFormat === "json" ? specJson : specYaml;

  pane.innerHTML = `
    <div class="ds-hero">
      <div class="ds-hero-left">
        <div class="ds-specimen">
          <img src="${componentThumbSrc(part.kind)}" alt="${escAttr(part.mpn)}" />
        </div>
        <div>
          <div class="ds-mpn mono">${part.mpn}</div>
          <div class="ds-title">${part.name} · ${part.manufacturer}</div>
          <div class="ds-badges mono">
            <span class="ds-badge active">${specVal?.valid ? `✓ ${specVal.checks_passed}/${specVal.checks_total} SPEC PASS` : `${part.lifecycle.toUpperCase()} · RoHS`}</span>
            <span class="ds-badge">${part.category}</span>
            <span class="ds-badge">${part.package}</span>
            <span class="ds-badge">LCSC ${part.lcsc_part}</span>
            <span class="ds-badge">$${part.unit_price_usd.toFixed(part.unit_price_usd < 0.1 ? 3 : 2)}</span>
          </div>
        </div>
      </div>
      <div class="ds-hero-actions">
        <button id="btn-ds-place" class="btn-solid">+ Place on Board</button>
        <button id="btn-ds-fork-forge" class="btn-hairline">Edit in Spec Forge</button>
        ${s.datasheet_url ? `<a class="mini-btn" style="text-align:center;text-decoration:none" href="${escAttr(s.datasheet_url)}" target="_blank" rel="noopener noreferrer">Official PDF Datasheet ↗</a>` : ""}
      </div>
    </div>

    <p class="ds-summary">${part.summary}</p>

    <div class="ds-section-title">
      <span>Operating Envelope &amp; Absolute Maximum Ratings</span>
      <span class="mono">${s.technology}</span>
    </div>
    <div class="ds-envelope-grid mono">
      <div class="ds-env-cell">
        <span class="ds-env-lbl">Supply Nominal / Range</span>
        <span class="ds-env-val">${s.v_supply_nom_v.toFixed(1)}V (${s.v_supply_min_v.toFixed(1)}–${s.v_supply_max_v.toFixed(1)}V)</span>
      </div>
      <div class="ds-env-cell">
        <span class="ds-env-lbl">Absolute Max Voltage</span>
        <span class="ds-env-val">${s.v_abs_max_v.toFixed(1)} V</span>
      </div>
      <div class="ds-env-cell">
        <span class="ds-env-lbl">Max Current / Power</span>
        <span class="ds-env-val">${s.i_max_a >= 1 ? `${s.i_max_a.toFixed(1)} A` : `${(s.i_max_a * 1000).toFixed(0)} mA`} · ${s.p_max_w >= 1 ? `${s.p_max_w.toFixed(1)} W` : `${(s.p_max_w * 1000).toFixed(0)} mW`}</span>
      </div>
      <div class="ds-env-cell">
        <span class="ds-env-lbl">Operating Temperature</span>
        <span class="ds-env-val">${s.temp_min_c.toFixed(0)}°C to +${s.temp_max_c.toFixed(0)}°C</span>
      </div>
      <div class="ds-env-cell">
        <span class="ds-env-lbl">Thermal Impedance RθJA</span>
        <span class="ds-env-val">${s.r_theta_ja_c_w.toFixed(0)} °C/W</span>
      </div>
      <div class="ds-env-cell">
        <span class="ds-env-lbl">ESD Tolerance (HBM)</span>
        <span class="ds-env-val">±${s.esd_hbm_kv.toFixed(1)} kV</span>
      </div>
    </div>

    <div class="ds-section-title">
      <span>Process Tolerances, Drift &amp; ±3σ Manufacturing Envelope</span>
      <span class="mono">Monte Carlo Ready</span>
    </div>
    <div class="ds-tol-card">
      <div class="ds-tol-stats mono">
        <div>
          <span class="ds-tol-k">Nominal Model</span>
          <span class="ds-tol-v">${nomTxt}</span>
        </div>
        <div>
          <span class="ds-tol-k">Process Tolerance</span>
          <span class="ds-tol-v" style="color:#fbbf24">±${tol}% (±3σ)</span>
        </div>
        <div>
          <span class="ds-tol-k">Lot Envelope (Min / Max)</span>
          <span class="ds-tol-v">${loTxt} — ${hiTxt}</span>
        </div>
        <div>
          <span class="ds-tol-k">Tempco Drift</span>
          <span class="ds-tol-v">${s.tempco_ppm >= 0 ? "+" : ""}${s.tempco_ppm.toFixed(0)} ppm/°C</span>
        </div>
      </div>
      <svg class="ds-tol-svg" viewBox="0 0 220 72" aria-label="Gaussian Process Tolerance Curve">
        <line x1="12" y1="56" x2="208" y2="56" stroke="#334155" stroke-width="1"/>
        <path d="M 16 56 C 46 56, 62 50, 78 32 C 92 16, 102 8, 110 8 C 118 8, 128 16, 142 32 C 158 50, 174 56, 204 56 Z" fill="rgba(56,189,248,0.16)"/>
        <path d="M 64 56 C 74 44, 88 22, 110 8 C 132 22, 146 44, 156 56 Z" fill="rgba(251,191,36,0.22)"/>
        <path d="M 16 56 C 46 56, 62 50, 78 32 C 92 16, 102 8, 110 8 C 118 8, 128 16, 142 32 C 158 50, 174 56, 204 56" fill="none" stroke="#38bdf8" stroke-width="1.8"/>
        <line x1="110" y1="6" x2="110" y2="56" stroke="#f8fafc" stroke-width="1" stroke-dasharray="2 2"/>
        <line x1="64" y1="24" x2="64" y2="56" stroke="#fbbf24" stroke-width="1" stroke-dasharray="2 2"/>
        <line x1="156" y1="24" x2="156" y2="56" stroke="#fbbf24" stroke-width="1" stroke-dasharray="2 2"/>
        <text x="16" y="68" fill="#94a3b8" font-size="8.5" font-family="monospace">-${tol}%</text>
        <text x="97" y="68" fill="#f8fafc" font-size="8.5" font-family="monospace">NOM</text>
        <text x="180" y="68" fill="#94a3b8" font-size="8.5" font-family="monospace">+${tol}%</text>
      </svg>
    </div>

    <div class="ds-section-title">
      <span>Key Electrical Specifications</span>
    </div>
    <div class="ds-specs-grid mono">
      ${s.key_specs
        .map(([k, v]) => `<div class="ds-spec-row"><span class="ds-spec-k">${k}</span><span class="ds-spec-v">${v}</span></div>`)
        .join("")}
      <div class="ds-spec-row"><span class="ds-spec-k">Normalized Kind</span><span class="ds-spec-v">${part.kind} (${part.footprint})</span></div>
    </div>

    <div class="ds-section-title">
      <span>Normalized Pinout Matrix (${part.pins.length} Pins)</span>
    </div>
    <table class="ds-pin-table mono">
      <thead>
        <tr><th>#</th><th>Pin</th><th>Type</th><th>Electrical Function</th></tr>
      </thead>
      <tbody>
        ${part.pins
          .map((pin) => `<tr><td>${pin.number}</td><td><b>${pin.name}</b></td><td>${pin.pin_type}</td><td>${pin.description}</td></tr>`)
          .join("")}
      </tbody>
    </table>

    <div class="ds-section-title">
      <span>Declarative OpenCircuit Spec (ocspec/v1)</span>
      <div style="display:flex;align-items:center;gap:5px">
        <div class="mini-seg" id="ds-spec-fmt-seg">
          <button data-fmt="yaml" class="${state.dsSpecFormat !== "json" ? "active" : ""}">YAML</button>
          <button data-fmt="json" class="${state.dsSpecFormat === "json" ? "active" : ""}">JSON</button>
        </div>
        <button id="btn-ds-copy-yaml" class="mini-btn mono">Copy</button>
      </div>
    </div>
    <pre class="ds-yaml-pre mono">${escAttr(shownSpecSrc)}</pre>
  `;

  el("btn-ds-place").onclick = () => placeCatalogPart(part.part_id);
  el("btn-ds-fork-forge").onclick = () => {
    if (!specBundle) return;
    state.forgeResult = { ok: true, ...specBundle };
    el("forge-spec-editor").value = state.dsSpecFormat === "json" ? specJson : specYaml;
    switchVaultTab("forge");
    switchForgeMode(state.dsSpecFormat === "json" ? "json" : "yaml", false);
    setWhisper(`Forked ${part.mpn} into Spec Forge — edit YAML/JSON properties & render in 3D`);
  };
  for (const b of pane.querySelectorAll("#ds-spec-fmt-seg button")) {
    b.onclick = () => {
      state.dsSpecFormat = b.dataset.fmt;
      renderCatalogDetail(part);
    };
  }
  el("btn-ds-copy-yaml").onclick = async () => {
    try {
      await navigator.clipboard.writeText(shownSpecSrc);
      setWhisper(`Copied ${part.mpn} ocspec/v1 ${state.dsSpecFormat.toUpperCase()} to clipboard`);
    } catch {
      setWhisper(`Normalized ${part.mpn} spec ready`);
    }
  };
}

// ============================================================================
// PRO STUDIO FLOWS: PERFORMANCE & EXPERIMENT LAB, MULTI-CHANNEL SCOPE BENCH,
// ALTIUM ALIGN & CONTEXT MENU, IPC-2141 CALCULATOR & MCP/API CONNECT MODAL
// ============================================================================

const MCP_TOOLS_CATALOG = [
  "list_presets",
  "load_preset",
  "list_workspace_circuits",
  "compile_yaml_circuit",
  "export_circuit_yaml",
  "search_component_catalog",
  "ingest_datasheet_to_spec",
  "add_or_move_component",
  "add_noise_emitter",
  "analyze_circuit_performance",
  "calculate_trace_impedance",
  "run_monte_carlo",
  "analyze_si_and_thermal_fem",
  "optimize_layout_and_drc",
  "export_fabrication",
  "auto_fix_drc",
  "inject_component_fault",
  "generate_design_review",
  "add_keepout_zone",
  "add_mounting_holes",
];

function scoreToneColor(score) {
  if (score >= 80) return "#10b981";
  if (score >= 52) return "#f59e0b";
  return "#dc3826";
}

function fmtFreqHz(hz) {
  if (!hz || !Number.isFinite(hz)) return "—";
  if (hz >= 1e6) return `${(hz / 1e6).toFixed(2)} MHz`;
  if (hz >= 1e3) return `${(hz / 1e3).toFixed(1)} kHz`;
  return `${hz.toFixed(0)} Hz`;
}

function refreshPerformanceLab() {
  if (!state.engine || !state.circuit) return;
  try {
    const rep = JSON.parse(state.engine.analyze_performance_json(state.perfBodeNet || ""));
    state.perfReport = rep;
    renderPerformanceLab(rep);
  } catch (err) {
    if (el("perf-summary-strip")) el("perf-summary-strip").textContent = `Performance analysis unavailable: ${err}`;
  }
}

function renderPerformanceLab(rep) {
  if (!rep) return;

  const setKpi = (valId, barId, txt, pct, scoreForColor) => {
    const v = el(valId);
    const b = el(barId);
    if (v) v.textContent = txt;
    if (b) {
      b.style.width = `${Math.max(4, Math.min(100, pct))}%`;
      b.style.background = scoreToneColor(scoreForColor);
    }
  };
  setKpi("kpi-health", "kpi-health-bar", `${rep.overall_score}/100`, rep.overall_score, rep.overall_score);
  setKpi("kpi-eff", "kpi-eff-bar", `${rep.efficiency_pct.toFixed(0)}%`, rep.efficiency_pct, rep.efficiency_pct >= 55 ? 85 : 58);
  setKpi(
    "kpi-therm",
    "kpi-therm-bar",
    `${rep.peak_temp_c.toFixed(0)}°C`,
    Math.min(100, Math.max(8, rep.thermal_score)),
    rep.thermal_score,
  );
  setKpi("kpi-emc", "kpi-emc-bar", `${rep.worst_snr_db.toFixed(0)}dB`, rep.emc_immunity_score, rep.emc_immunity_score);

  if (el("perf-summary-strip")) {
    el("perf-summary-strip").textContent =
      `Input ${rep.total_input_power_w.toFixed(2)}W · Load ${rep.useful_load_power_w.toFixed(2)}W · Peak ${rep.hottest_component_id} (${rep.peak_temp_c.toFixed(1)}°C, +${rep.min_thermal_headroom_c.toFixed(0)}°C margin) · ${rep.active_noise_emitters} noise spot${rep.active_noise_emitters === 1 ? "" : "s"}`;
  }

  // Power & Thermal Waterfall (clickable rows focus 3D component & open DSO!)
  if (el("perf-power-total")) {
    el("perf-power-total").textContent = `${(rep.total_input_power_w * 1000).toFixed(0)} mW total`;
  }
  const wf = el("perf-power-waterfall");
  if (wf) {
    const rows = (rep.power_budget || [])
      .filter((r) => r.kind !== "VoltageSource" && r.kind !== "Clock")
      .slice(0, 8);
    const maxMw = Math.max(1, ...rows.map((r) => r.power_mw));
    wf.innerHTML = rows.length
      ? rows
          .map(
            (r) => `<button type="button" class="wf-row mono" data-wf-comp="${r.id}" title="${r.id} (${r.part_number}): ${r.power_mw.toFixed(1)}mW, ${r.current_ma.toFixed(1)}mA, ${r.temp_c.toFixed(1)}°C / ${r.max_temp_c.toFixed(0)}°C">
              <span class="wf-id">${r.id}</span>
              <span class="wf-bar-wrap"><span class="wf-bar-fill ${r.status}" style="width:${Math.max(4, (r.power_mw / maxMw) * 100).toFixed(1)}%"></span></span>
              <span class="wf-mw">${r.power_mw >= 1000 ? `${(r.power_mw / 1000).toFixed(2)}W` : `${r.power_mw.toFixed(0)}mW`}</span>
              <span class="wf-temp ${r.status}">${r.temp_c.toFixed(0)}°C</span>
            </button>`,
          )
          .join("")
      : `<div class="muted-xs mono">No dissipating load components yet.</div>`;
    for (const btn of wf.querySelectorAll("[data-wf-comp]")) {
      btn.onclick = () => openComponentDso(btn.dataset.wfComp);
    }
  }

  // AC Bode Net Selector & Plot
  const bodeSel = el("bode-net-select");
  if (bodeSel && state.circuit) {
    const nets = (state.circuit.nets || []).filter((n) => !n.is_ground).map((n) => n.name);
    const activeNet = rep.bode?.target_net || nets[0] || "";
    bodeSel.innerHTML = nets.map((n) => `<option value="${n}" ${n === activeNet ? "selected" : ""}>${n}</option>`).join("");
  }
  drawBodePlot(el("bode-canvas"), rep.bode, state.prefs.darkCharts);
  if (el("bode-stats-line")) {
    if (rep.bode) {
      const b = rep.bode;
      el("bode-stats-line").textContent =
        `Net ${b.target_net} · DC ${b.dc_gain_db.toFixed(1)}dB · Peak ${b.peak_gain_db.toFixed(1)}dB @ ${fmtFreqHz(b.resonant_freq_hz)} · -3dB BW: ${fmtFreqHz(b.bandwidth_3db_hz)} · PM ${b.phase_margin_deg.toFixed(0)}°`;
    } else {
      el("bode-stats-line").textContent = "Add a source and load to view AC Bode transfer response.";
    }
  }

  // Actionable Engineering Insights (click to inspect target part or highlight net!)
  const insBox = el("perf-insights-list");
  if (insBox) {
    insBox.innerHTML = (rep.insights || [])
      .map(
        (ins, idx) => `<button type="button" class="insight-card ${ins.severity}" data-ins-idx="${idx}">
          <span class="insight-head"><span>${ins.title}</span><span class="insight-cat mono">${ins.category}</span></span>
          <span class="insight-detail">${ins.detail}</span>
        </button>`,
      )
      .join("");
    for (const card of insBox.querySelectorAll("[data-ins-idx]")) {
      card.onclick = () => {
        const ins = rep.insights[Number(card.dataset.insIdx)];
        if (ins?.target_id) {
          openComponentDso(ins.target_id);
        } else if (ins?.target_net) {
          state.highlightedNet = ins.target_net;
          state.engine.set_render_settings_json(JSON.stringify({ highlighted_net: ins.target_net }));
          renderNetTree();
          setWhisper(`Highlighted net ${ins.target_net}`);
        }
      };
    }
  }

  renderExperimentCompareCard();
}

function renderExperimentCompareCard() {
  const card = el("exp-compare-card");
  const btnRestore = el("btn-exp-restore");
  const btnClear = el("btn-exp-clear");
  if (!card) return;
  if (!state.expBaseline || !state.perfReport) {
    card.classList.remove("has-baseline");
    btnRestore?.classList.add("hidden");
    btnClear?.classList.add("hidden");
    card.innerHTML =
      "Pin <b>Baseline A</b>, then edit resistor values, toggle switches, or drag EMI spots to quantify exact A/B performance deltas.";
    return;
  }
  card.classList.add("has-baseline");
  btnRestore?.classList.remove("hidden");
  btnClear?.classList.remove("hidden");

  const a = state.expBaseline.report;
  const b = state.perfReport;
  const cell = (lbl, valA, valB, unit, lowerIsBetter, digits = 1) => {
    const diff = valB - valA;
    const flat = Math.abs(diff) < (digits >= 2 ? 0.01 : 0.1);
    const good = lowerIsBetter ? diff < 0 : diff > 0;
    const cls = flat ? "flat" : good ? "good" : "bad";
    const sign = diff > 0 ? "+" : "";
    return `<div class="exp-delta-cell">
      <span class="exp-delta-lbl">${lbl}</span>
      <span class="exp-delta-vals">
        <span>${valA.toFixed(digits)} → <b>${valB.toFixed(digits)}${unit}</b></span>
        <span class="exp-badge ${cls}">${flat ? "0" : `${sign}${diff.toFixed(digits)}${unit}`}</span>
      </span>
    </div>`;
  };
  card.innerHTML = `
    <div class="muted-xs">Baseline A pinned (${state.expBaseline.label}) vs Live B:</div>
    <div class="exp-delta-grid">
      ${cell("Power", a.total_input_power_w, b.total_input_power_w, "W", true, 2)}
      ${cell("Peak Temp", a.peak_temp_c, b.peak_temp_c, "°C", true, 1)}
      ${cell("Worst SNR", a.worst_snr_db, b.worst_snr_db, "dB", false, 0)}
      ${cell("Health", a.overall_score, b.overall_score, "", false, 0)}
    </div>
  `;
}

// --- IPC-2141 Controlled Impedance Calculator ---
function refreshImpedanceCalc() {
  if (!state.engine) return;
  const inp = {
    topology: state.impTopo || "microstrip",
    width_mm: parseFloat(el("imp-w")?.value) || 0.35,
    spacing_mm: parseFloat(el("imp-s")?.value) || 0.20,
    dielectric_h_mm: parseFloat(el("imp-h")?.value) || 0.20,
    copper_oz: parseFloat(el("imp-oz")?.value) || 1.0,
    epsilon_r: parseFloat(el("imp-er")?.value) || 4.2,
  };
  try {
    const res = JSON.parse(state.engine.calculate_impedance_json(JSON.stringify(inp)));
    if (el("imp-w50")) el("imp-w50").textContent = `${res.width_for_50ohm_mm.toFixed(2)} mm`;
    if (el("imp-readout-grid")) {
      el("imp-readout-grid").innerHTML = `
        <div class="imp-metric"><span>Z₀ Single</span><b>${res.z0_ohms.toFixed(1)} Ω</b></div>
        <div class="imp-metric"><span>Z_diff</span><b>${res.z_diff_ohms.toFixed(1)} Ω</b></div>
        <div class="imp-metric"><span>Delay</span><b>${res.prop_delay_ps_per_mm.toFixed(1)} ps/mm</b></div>
        <div class="imp-metric"><span>I max 10°C</span><b>${res.ampacity_10c_a.toFixed(2)} A</b></div>
      `;
    }
  } catch {}
}

// --- Collapsible Multi-Channel Scope Bench ---
function initBenchChannelsForCircuit() {
  const nets = (state.circuit?.nets || []).filter((n) => !n.is_ground).map((n) => n.name);
  const preferred = ["GATE", "DRAIN", "SHUNT", "VCC_12V", "VOUT", "OUT", "CLK", "MID", "Q_OUT"];
  const picked = [];
  for (const p of preferred) {
    const hit = nets.find((n) => n.toUpperCase() === p || n.toUpperCase().includes(p));
    if (hit && !picked.includes(hit) && picked.length < 4) picked.push(hit);
  }
  for (const n of nets) {
    if (!picked.includes(n) && picked.length < 4) picked.push(n);
  }
  state.benchChannels = picked;
  renderBenchChannelPills();
}

function renderBenchChannelPills() {
  const wrap = el("bench-channel-pills");
  const addSel = el("bench-add-net");
  if (wrap) {
    wrap.innerHTML = state.benchChannels
      .map((net, i) => {
        const col = BENCH_CHANNEL_COLORS[i % BENCH_CHANNEL_COLORS.length];
        return `<span class="bench-pill mono" data-bench-hl="${net}" title="Click to highlight ${net} on 3D PCB">
          <i style="background:${col}"></i>
          <span>CH${i + 1} ${net}</span>
          <span class="bench-rm" data-bench-rm="${net}" title="Remove channel">×</span>
        </span>`;
      })
      .join("");
    for (const pill of wrap.querySelectorAll("[data-bench-hl]")) {
      pill.onclick = (e) => {
        if (e.target.closest("[data-bench-rm]")) return;
        const net = pill.dataset.benchHl;
        state.highlightedNet = state.highlightedNet === net ? null : net;
        state.engine.set_render_settings_json(JSON.stringify({ highlighted_net: state.highlightedNet || "" }));
        renderNetTree();
        setWhisper(state.highlightedNet ? `Cross-probed net ${net}` : "Cleared net highlight");
      };
    }
    for (const rm of wrap.querySelectorAll("[data-bench-rm]")) {
      rm.onclick = (e) => {
        e.stopPropagation();
        state.benchChannels = state.benchChannels.filter((n) => n !== rm.dataset.benchRm);
        renderBenchChannelPills();
      };
    }
  }
  if (addSel && state.circuit) {
    const avail = (state.circuit.nets || []).filter((n) => !n.is_ground && !state.benchChannels.includes(n.name));
    addSel.innerHTML =
      `<option value="">+ Add Net</option>` + avail.map((n) => `<option value="${n.name}">${n.name}</option>`).join("");
  }
}

function toggleScopeBench(force = null) {
  state.benchOpen = force !== null ? force : !state.benchOpen;
  el("scope-bench")?.classList.toggle("hidden", !state.benchOpen);
  el("btn-scope-bench")?.classList.toggle("active", state.benchOpen);
  if (state.benchOpen) {
    if (state.benchChannels.length === 0) initBenchChannelsForCircuit();
    renderBenchChannelPills();
    requestAnimationFrame(() => drawMultiNetScopeBench(el("bench-scope-canvas"), state.benchChannels, getNetHistoryView()));
    setWhisper(`Scope Bench open (${state.benchChannels.length} live net channels)`);
  }
}

// --- Altium Shift+Click Multi-Select & Align / Distribute Bar ---
function toggleMultiSelectId(id) {
  if (!id) return;
  if (state.multiSelected.has(id)) state.multiSelected.delete(id);
  else state.multiSelected.add(id);
  syncAlignBarUi();
  renderOutliner();
}

function syncAlignBarUi() {
  const bar = el("align-bar");
  const cnt = el("align-count");
  if (!bar) return;
  const n = state.multiSelected.size;
  bar.classList.toggle("hidden", n < 2);
  if (cnt) cnt.textContent = `${n} selected`;
  if (state.engine?.set_multi_selected_json) {
    state.engine.set_multi_selected_json(JSON.stringify([...state.multiSelected]));
  }
}

function setCrossProbedNet(netName) {
  state.highlightedNet = netName || null;
  if (state.engine) {
    state.engine.set_render_settings_json(JSON.stringify({ highlighted_net: state.highlightedNet || "" }));
  }
  renderNetTree();
  renderStackupAndNetsPanel();
  renderSchematicSvg();
  const hud = el("net-probe-hud");
  if (!hud) return;
  if (!state.highlightedNet) {
    hud.classList.add("hidden");
    return;
  }
  hud.classList.remove("hidden");
  if (el("net-probe-name")) el("net-probe-name").textContent = state.highlightedNet;
  updateNetProbeHudStats();
  setWhisper(`Cross-probed net ${state.highlightedNet}`);
}

function updateNetProbeHudStats() {
  const net = state.highlightedNet;
  const box = el("net-probe-stats");
  if (!net || !box) return;
  const v = state.lastFrame?.node_voltages_v?.[net] ?? 0;
  const tf = (state.lastFrame?.trace_flows || []).find((f) => f.net_name === net);
  const ma = tf ? Math.abs(tf.current_a) * 1000 : 0;
  const netInfo = (state.stackupAnalysis?.nets || []).find((n) => n.net_name === net);
  const lenTxt = netInfo ? ` · ${netInfo.total_length_mm.toFixed(0)}mm · ${netInfo.microstrip_z0_ohms.toFixed(0)}Ω` : "";
  box.textContent = `${v >= 0 ? "+" : ""}${v.toFixed(2)}V · ${ma.toFixed(0)}mA${lenTxt}`;
}

function injectComponentFaultUi(compId, faultMode) {
  if (!state.engine || !compId) return;
  state.circuit = JSON.parse(state.engine.set_component_fault_json(compId, faultMode));
  el("yaml-editor").value = state.engine.export_yaml();
  renderOutliner();
  refreshEngineeringReports();
  renderSchematicSvg();
  if (el("stage").dataset.inspecting === "true" && state.engine.selected_component() === compId) {
    renderDsoPanel(true);
  }
  const label = faultMode === "normal" ? "cleared FMEA fault (Normal)" : `injected FMEA ${faultMode.toUpperCase()} fault`;
  setWhisper(`${compId}: ${label}`);
}

function runDrcAutoFixUi() {
  if (!state.engine) return;
  const res = JSON.parse(state.engine.auto_fix_drc_json());
  state.circuit = res.circuit;
  const fix = res.fix;
  el("yaml-editor").value = state.engine.export_yaml();
  refreshEngineeringReports();
  renderOutliner();
  renderSchematicSvg();
  const banner = el("drc-autofix-banner");
  if (banner) {
    banner.classList.remove("hidden");
    banner.innerHTML = `<strong>Auto-Fix Complete:</strong> Errors ${fix.errors_before} → ${fix.errors_after} · Warnings ${fix.warnings_before} → ${fix.warnings_after}<br/>${(fix.actions || []).join(" · ")}`;
  }
  setWhisper(`DRC Auto-Fix: ${fix.errors_before} → ${fix.errors_after} errors`);
}

function runAltiumAlign(mode) {
  if (!state.engine || state.multiSelected.size < 2) return;
  const ids = [...state.multiSelected];
  state.circuit = JSON.parse(state.engine.align_components_json(JSON.stringify(ids), mode));
  el("yaml-editor").value = state.engine.export_yaml();
  refreshEngineeringReports();
  renderOutliner();
  renderSpatialProbesList();
  renderSchematicSvg();
  setWhisper(`Altium ${mode.replace("_", " ")} applied to ${ids.length} components`);
}

// --- Shadcn Right-Click Component Context Menu ---
function closeStudioContextMenu() {
  el("ctx-menu")?.classList.add("hidden");
}

function openStudioContextMenu(clientX, clientY, targetId, boardPt) {
  const menu = el("ctx-menu");
  if (!menu) return;
  const noiseProbe = targetId ? findNoiseProbe(targetId) : null;
  const comp = targetId ? state.circuit?.components?.find((c) => c.id === targetId) : null;

  let html = "";
  if (noiseProbe) {
    html = `
      <div class="ctx-head mono"><span>${noiseProbe.id}</span><span>NOISE EMITTER</span></div>
      <button class="ctx-item" data-ctx="inspect"><span>Configure Noise &amp; Victim DSO</span><span class="ctx-kbd mono">Enter</span></button>
      <button class="ctx-item" data-ctx="toggle-mute"><span>${noiseProbe.enabled ? "Mute Emitter" : "Enable Emitter"}</span><span class="ctx-kbd mono">${noiseProbe.enabled ? "OFF" : "ON"}</span></button>
      <button class="ctx-item" data-ctx="dup"><span>Duplicate Emitter</span><span class="ctx-kbd mono">⌘D</span></button>
      <button class="ctx-item" data-ctx="multi"><span>${state.multiSelected.has(noiseProbe.id) ? "Remove from Multi-Select" : "Add to Multi-Select"}</span><span class="ctx-kbd mono">⇧Click</span></button>
      <div class="ctx-sep"></div>
      <button class="ctx-item danger" data-ctx="del"><span>Remove Noise Component</span><span class="ctx-kbd mono">Del</span></button>
    `;
  } else if (comp) {
    html = `
      <div class="ctx-head mono"><span>${comp.id}</span><span>${comp.part_number}</span></div>
      <button class="ctx-item" data-ctx="inspect"><span>Inspect Live DSO &amp; FFT</span><span class="ctx-kbd mono">Click</span></button>
      <button class="ctx-item" data-ctx="datasheet"><span>Datasheet &amp; Tolerances</span><span class="ctx-kbd mono">Spec</span></button>
      <button class="ctx-item" data-ctx="rotate"><span>Rotate 90° CW</span><span class="ctx-kbd mono">90°</span></button>
      <button class="ctx-item" data-ctx="dup"><span>Duplicate Component</span><span class="ctx-kbd mono">⌘D</span></button>
      <button class="ctx-item" data-ctx="multi"><span>${state.multiSelected.has(comp.id) ? "Remove from Multi-Select" : "Add to Multi-Select"}</span><span class="ctx-kbd mono">⇧Click</span></button>
      <div class="ctx-sep"></div>
      <button class="ctx-item" data-ctx="fault-open"><span>FMEA: Inject Open Circuit</span><span class="ctx-kbd mono">1GΩ</span></button>
      <button class="ctx-item" data-ctx="fault-short"><span>FMEA: Inject Short Circuit</span><span class="ctx-kbd mono">0.05Ω</span></button>
      ${comp.metadata?.fault ? `<button class="ctx-item" data-ctx="fault-normal"><span>FMEA: Restore Normal</span><span class="ctx-kbd mono">OK</span></button>` : ""}
      <button class="ctx-item" data-ctx="drop-emi"><span>Drop EMI Emitter Nearby</span><span class="ctx-kbd mono">EMC</span></button>
      <button class="ctx-item danger" data-ctx="del"><span>Delete Component</span><span class="ctx-kbd mono">Del</span></button>
    `;
  } else {
    html = `
      <div class="ctx-head mono"><span>BOARD CANVAS</span><span>${boardPt ? `${boardPt.x.toFixed(0)}, ${boardPt.y.toFixed(0)}mm` : "PCB"}</span></div>
      <button class="ctx-item" data-ctx="drop-emi-here"><span>Drop EMI Noise Emitter Here</span><span class="ctx-kbd mono">EMI</span></button>
      <button class="ctx-item" data-ctx="drop-thm-here"><span>Drop Thermal Hotspot Here</span><span class="ctx-kbd mono">THM</span></button>
      <div class="ctx-sep"></div>
      <button class="ctx-item" data-ctx="open-perf"><span>Open Performance &amp; Exp Lab</span><span class="ctx-kbd mono">Perf</span></button>
      <button class="ctx-item" data-ctx="open-bench"><span>Toggle Multi-Channel Scope Bench</span><span class="ctx-kbd mono">S</span></button>
      <button class="ctx-item" data-ctx="open-mcp"><span>MCP Server &amp; API Gateway…</span><span class="ctx-kbd mono">MCP</span></button>
    `;
  }

  menu.innerHTML = html;
  menu.classList.remove("hidden");
  const mw = 212, mh = menu.offsetHeight || 220;
  const lx = Math.max(8, Math.min(window.innerWidth - mw - 8, clientX));
  const ly = Math.max(8, Math.min(window.innerHeight - mh - 8, clientY));
  menu.style.left = `${lx}px`;
  menu.style.top = `${ly}px`;

  for (const item of menu.querySelectorAll("[data-ctx]")) {
    item.onclick = () => {
      const act = item.dataset.ctx;
      closeStudioContextMenu();
      if (act === "inspect" && targetId) openComponentDso(targetId);
      else if (act === "toggle-mute" && noiseProbe) updateNoiseProbePatch(noiseProbe.id, { enabled: !noiseProbe.enabled }, true);
      else if (act === "datasheet" && comp) openDatasheetForComponent(comp);
      else if (act === "rotate" && comp) applyComponentPatch(comp.id, { rotation_deg: (comp.rotation_deg + 90) % 360 });
      else if (act === "dup" && targetId) {
        state.engine.select_component(targetId);
        el("btn-comp-dup")?.click();
      } else if (act === "multi" && targetId) toggleMultiSelectId(targetId);
      else if (act === "fault-open" && comp) injectComponentFaultUi(comp.id, "open");
      else if (act === "fault-short" && comp) injectComponentFaultUi(comp.id, "short");
      else if (act === "fault-normal" && comp) injectComponentFaultUi(comp.id, "normal");
      else if (act === "drop-emi" && comp) addNoiseComponent("emi_radiator", comp.position_mm.x + 5, comp.position_mm.y + 3);
      else if (act === "drop-emi-here") addNoiseComponent("emi_radiator", boardPt?.x ?? Number.NaN, boardPt?.y ?? Number.NaN);
      else if (act === "drop-thm-here") addNoiseComponent("thermal_hotspot", boardPt?.x ?? Number.NaN, boardPt?.y ?? Number.NaN);
      else if (act === "open-perf") openBoardInspectorTab("perf");
      else if (act === "open-bench") toggleScopeBench();
      else if (act === "open-mcp") openMcpModal();
      else if (act === "del" && targetId) {
        if (noiseProbe) removeSpatialNoiseProbe(targetId);
        else {
          state.engine.remove_component(targetId);
          state.circuit = JSON.parse(state.engine.get_circuit_json());
          if (state.engine.selected_component() === null) closeComponentDso(false);
          refreshEngineeringReports();
          renderOutliner();
          renderSchematicSvg();
          setWhisper(`Deleted ${targetId}`);
        }
      }
    };
  }
}

// --- OpenCircuit MCP Server & API Gateway Modal ---
function openMcpModal() {
  state.mcpOpen = true;
  el("mcp-modal")?.classList.remove("hidden");
  const badges = el("mcp-tools-badges");
  if (badges && !badges.dataset.filled) {
    badges.dataset.filled = "1";
    badges.innerHTML = MCP_TOOLS_CATALOG.map((t) => `<span class="mcp-tool-badge">${t}</span>`).join("");
  }
  pingConnectGatewayMcp();
}

function closeMcpModal() {
  state.mcpOpen = false;
  el("mcp-modal")?.classList.add("hidden");
}

async function pingConnectGatewayMcp() {
  const pill = el("mcp-gw-status");
  if (!pill) return;
  pill.classList.remove("online");
  pill.textContent = "Gateway: Checking…";
  try {
    const r = await fetch("http://127.0.0.1:8080/mcp", { signal: AbortSignal.timeout(1200) });
    if (r.ok) {
      pill.classList.add("online");
      pill.textContent = "MCP + SSE :8080 Online";
      return;
    }
    const h = await fetch("http://127.0.0.1:8080/healthz", { signal: AbortSignal.timeout(1200) });
    if (h.ok) {
      pill.textContent = ":8080 Legacy (restart `task up`)";
      return;
    }
  } catch {}
  pill.textContent = "Standalone WASM · `task up:web`";
}

function runLiveMcpToolPreview() {
  if (!state.engine) return;
  const tool = el("mcp-test-tool")?.value || "analyze_circuit_performance";
  const out = el("mcp-test-output");
  if (!out) return;
  let payload = {};
  try {
    if (tool === "analyze_circuit_performance") {
      const rep = JSON.parse(state.engine.analyze_performance_json(""));
      payload = {
        circuit_id: rep.circuit_id,
        overall_score: rep.overall_score,
        efficiency_pct: Number(rep.efficiency_pct.toFixed(1)),
        total_input_power_w: Number(rep.total_input_power_w.toFixed(3)),
        peak_temp_c: Number(rep.peak_temp_c.toFixed(1)),
        hottest_component_id: rep.hottest_component_id,
        worst_snr_db: Number(rep.worst_snr_db.toFixed(1)),
        active_noise_emitters: rep.active_noise_emitters,
        bode_3db_bw_hz: rep.bode?.bandwidth_3db_hz ? Math.round(rep.bode.bandwidth_3db_hz) : null,
        top_insights: (rep.insights || []).slice(0, 3).map((i) => `[${i.severity}] ${i.title}`),
      };
    } else if (tool === "calculate_trace_impedance") {
      payload = JSON.parse(
        state.engine.calculate_impedance_json(
          JSON.stringify({ topology: state.impTopo || "microstrip", width_mm: 0.35, spacing_mm: 0.2, dielectric_h_mm: 0.2, copper_oz: 1.0, epsilon_r: 4.2 }),
        ),
      );
    } else if (tool === "generate_design_review") {
      const d = JSON.parse(state.engine.generate_design_review_json());
      payload = {
        sign_off_status: d.sign_off_status,
        readiness_score: d.readiness_score,
        passed_gates: `${d.passed_gates}/${d.total_gates}`,
        bom_total_usd: Number((d.bom_total_usd || 0).toFixed(2)),
        cam_file_count: d.cam_file_count,
        gates: (d.gates || []).map((g) => `${g.passed ? "PASS" : "ACTION"} · ${g.name}: ${g.metric}`),
      };
    } else if (tool === "auto_fix_drc") {
      const res = JSON.parse(state.engine.auto_fix_drc_json());
      state.circuit = res.circuit;
      refreshEngineeringReports();
      renderBoardMechanicsList();
      renderSchematicSvg();
      payload = res.fix;
    } else if (tool === "add_keepout_zone") {
      const bw = state.circuit?.board?.width_mm || 92;
      const bh = state.circuit?.board?.height_mm || 64;
      state.circuit = JSON.parse(
        state.engine.add_keepout_zone_json("rf_antenna", "2.4GHz RF Antenna", bw * 0.5 - 11, -bh * 0.5 + 8.5, 16, 11),
      );
      el("yaml-editor").value = state.engine.export_yaml();
      refreshEngineeringReports();
      renderBoardMechanicsList();
      renderSchematicSvg();
      payload = {
        action: "added",
        total_keepouts: state.circuit.board.keepouts?.length || 0,
        keepouts: state.circuit.board.keepouts,
      };
    } else if (tool === "add_mounting_holes") {
      state.circuit = JSON.parse(state.engine.add_corner_mounting_holes_json("M3"));
      el("yaml-editor").value = state.engine.export_yaml();
      refreshEngineeringReports();
      renderBoardMechanicsList();
      renderSchematicSvg();
      payload = {
        action: "updated",
        preset: "corners_m3",
        total_holes: state.circuit.board.mounting_holes?.length || 0,
        mounting_holes: state.circuit.board.mounting_holes,
      };
    } else if (tool === "search_component_catalog") {
      payload = {
        total_catalog_size: state.catalog.length,
        sample_matches: state.catalog.slice(0, 4).map((p) => ({ part_id: p.part_id, mpn: p.mpn, category: p.category, package: p.package })),
      };
    } else {
      payload = JSON.parse(state.engine.run_drc_erc_json());
    }
    out.textContent = JSON.stringify(
      {
        jsonrpc: "2.0",
        id: 1,
        result: {
          tool,
          isError: false,
          structuredContent: payload,
        },
      },
      null,
      2,
    );
  } catch (err) {
    out.textContent = `// Error: ${err}`;
  }
}

function wireProStudioFeatures() {
  // Performance & Experiment Lab
  el("btn-perf-refresh")?.addEventListener("click", () => {
    refreshPerformanceLab();
    setWhisper("Updated Circuit Performance & AC Bode report");
  });
  el("bode-net-select")?.addEventListener("change", (e) => {
    state.perfBodeNet = e.target.value;
    refreshPerformanceLab();
  });
  el("btn-exp-pin")?.addEventListener("click", () => {
    if (!state.engine) return;
    if (!state.perfReport) refreshPerformanceLab();
    state.expBaseline = {
      circuitJson: state.engine.get_circuit_json(),
      report: JSON.parse(JSON.stringify(state.perfReport)),
      label: new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" }),
    };
    renderExperimentCompareCard();
    setWhisper("Pinned Baseline A — tweak parts or drop EMI noise to compare live A/B deltas");
  });
  el("btn-exp-restore")?.addEventListener("click", () => {
    if (!state.expBaseline || !state.engine) return;
    state.circuit = JSON.parse(state.engine.restore_circuit_json(state.expBaseline.circuitJson));
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderOutliner();
    renderSpatialProbesList();
    renderSchematicSvg();
    refreshPerformanceLab();
    setWhisper("Restored Baseline A circuit snapshot");
  });
  el("btn-exp-clear")?.addEventListener("click", () => {
    state.expBaseline = null;
    renderExperimentCompareCard();
  });
  el("btn-perf-open-bench")?.addEventListener("click", () => toggleScopeBench(true));

  // IPC-2141 Impedance Calculator
  for (const btn of document.querySelectorAll("#imp-topo-group button")) {
    btn.onclick = () => {
      state.impTopo = btn.dataset.impTopo;
      document.querySelectorAll("#imp-topo-group button").forEach((b) => b.classList.toggle("active", b === btn));
      refreshImpedanceCalc();
    };
  }
  for (const id of ["imp-w", "imp-s", "imp-h", "imp-oz", "imp-er"]) {
    el(id)?.addEventListener("input", refreshImpedanceCalc);
  }

  // Multi-Channel Scope Bench
  el("btn-scope-bench")?.addEventListener("click", () => toggleScopeBench());
  el("btn-bench-close")?.addEventListener("click", () => toggleScopeBench(false));
  el("bench-add-net")?.addEventListener("change", (e) => {
    const net = e.target.value;
    if (net && !state.benchChannels.includes(net) && state.benchChannels.length < 4) {
      state.benchChannels.push(net);
      renderBenchChannelPills();
    }
    e.target.value = "";
  });

  // Altium Multi-Select Align Bar
  for (const btn of document.querySelectorAll("#align-bar [data-align]")) {
    btn.onclick = () => runAltiumAlign(btn.dataset.align);
  }
  el("btn-align-clear")?.addEventListener("click", () => {
    state.multiSelected.clear();
    syncAlignBarUi();
    renderOutliner();
  });

  // Floating Altium Cross-Probe Net HUD + DRC Smart Auto-Fix + Net Class + Design Sign-Off Dossier
  el("btn-net-clear")?.addEventListener("click", () => setCrossProbedNet(null));
  el("net-class-sel")?.addEventListener("change", (e) => {
    const net = state.highlightedNet;
    if (!net || !state.engine) return;
    const res = JSON.parse(state.engine.set_net_class_json(net, e.target.value));
    state.circuit = res.circuit;
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    updateNetProbeHudStats();
    setWhisper(`Net ${net} → ${res.net_class} (${res.width_mm.toFixed(2)}mm copper)`);
  });
  el("btn-open-review")?.addEventListener("click", openDesignReviewModal);
  el("btn-export-review")?.addEventListener("click", openDesignReviewModal);
  el("btn-open-gerber-viewer")?.addEventListener("click", openGerberViewerModal);
  el("btn-eco-compare")?.addEventListener("click", openEcoDiffModal);
  el("btn-eco-modal-close")?.addEventListener("click", closeEcoDiffModal);
  el("eco-diff-modal")?.addEventListener("click", (e) => {
    if (e.target === el("eco-diff-modal")) closeEcoDiffModal();
  });
  el("btn-eco-run-compare")?.addEventListener("click", runEcoDiffModalCompare);
  el("eco-compare-target")?.addEventListener("change", () => {
    const val = el("eco-compare-target")?.value || "baseline";
    el("eco-custom-src-wrap")?.classList.toggle("hidden", val !== "custom");
    if (val !== "custom") runEcoDiffModalCompare();
  });
  el("btn-eco-modal-setbase")?.addEventListener("click", () => {
    if (!state.engine) return;
    state.engine.set_eco_baseline();
    renderEcoDiffPanel();
    if (el("eco-compare-target")) el("eco-compare-target").value = "baseline";
    el("eco-custom-src-wrap")?.classList.add("hidden");
    runEcoDiffModalCompare();
    setWhisper("Updated ECO baseline to active board revision");
  });
  el("btn-eco-copy-md")?.addEventListener("click", async () => {
    const md = ecoDiffModalState.lastReport?.markdown || el("eco-md-pre")?.textContent || "";
    try {
      await navigator.clipboard.writeText(md);
      setWhisper("Copied Hardware ECO Diff PR Markdown to clipboard");
    } catch {
      setWhisper("PR Markdown ready in preview pane");
    }
  });
  el("btn-eco-dl-md")?.addEventListener("click", () => {
    const md = ecoDiffModalState.lastReport?.markdown || el("eco-md-pre")?.textContent || "";
    downloadText(`${state.circuit?.id || "opencircuit"}_eco_diff.md`, md, "text/markdown");
    setWhisper("Downloaded Hardware ECO Diff Markdown (.md)");
  });
  el("btn-eco-dl-json")?.addEventListener("click", () => {
    const rep = ecoDiffModalState.lastReport;
    if (!rep) return;
    downloadText(`${state.circuit?.id || "opencircuit"}_eco_diff.json`, JSON.stringify(rep, null, 2), "application/json");
    setWhisper("Downloaded Hardware ECO Diff report (.json)");
  });
  document.querySelectorAll("#eco-domain-filters [data-eco-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      ecoDiffModalState.filter = btn.dataset.ecoFilter || "all";
      document.querySelectorAll("#eco-domain-filters [data-eco-filter]").forEach((b) =>
        b.classList.toggle("active", b === btn),
      );
      renderEcoModalChangesList();
    });
  });
  el("btn-open-printpack-cam")?.addEventListener("click", () => el("btn-export-printpack-pdf")?.click());
  el("btn-gerber-close")?.addEventListener("click", closeGerberViewerModal);
  el("gerber-modal")?.addEventListener("click", (e) => {
    if (e.target === el("gerber-modal")) closeGerberViewerModal();
  });
  el("btn-gerber-dl-zip")?.addEventListener("click", () => el("btn-export-fab-zip")?.click());
  el("btn-review-close")?.addEventListener("click", closeDesignReviewModal);
  el("review-modal")?.addEventListener("click", (e) => {
    if (e.target === el("review-modal")) closeDesignReviewModal();
  });
  el("btn-review-autofix")?.addEventListener("click", () => {
    runDrcAutoFixUi();
    openDesignReviewModal();
  });
  el("btn-review-copy")?.addEventListener("click", async () => {
    const txt = el("review-md-pre")?.textContent || "";
    try {
      await navigator.clipboard.writeText(txt);
      setWhisper("Copied Markdown Engineering Design Review to clipboard");
    } catch {
      setWhisper("Design Review Markdown ready");
    }
  });
  el("btn-review-download")?.addEventListener("click", () => {
    const txt = el("review-md-pre")?.textContent || "";
    downloadText(`${state.circuit?.id || "opencircuit"}_design_review.md`, txt, "text/markdown");
    setWhisper(`Downloaded ${state.circuit?.id || "opencircuit"}_design_review.md`);
  });
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeDesignReviewModal();
  });
  el("btn-net-to-bench")?.addEventListener("click", () => {
    const net = state.highlightedNet;
    if (net) {
      if (!state.benchChannels.includes(net)) {
        if (state.benchChannels.length >= 4) state.benchChannels.shift();
        state.benchChannels.push(net);
      }
      toggleScopeBench(true);
    }
  });
  el("btn-drc-autofix")?.addEventListener("click", runDrcAutoFixUi);
  el("btn-export-canonical-v2")?.addEventListener("click", () => {
    if (!state.engine?.export_canonical_snapshot_json) return;
    const snap = JSON.parse(state.engine.export_canonical_snapshot_json());
    const slug = (state.circuit?.id || "opencircuit").replace(/[^a-zA-Z0-9_-]/g, "_");
    downloadText(`${slug}.canonical.v2.json`, snap.canonical_json || JSON.stringify(snap, null, 2), "application/json");
    setWhisper(`Exported RFC-8785 design/v2 snapshot (${snap.bytes}B · sim_sha ${snap.sim_semantic_sha256.slice(0, 10)}…)`);
  });
  el("btn-add-cutout")?.addEventListener("click", () => {
    if (!state.engine?.add_board_cutout_json || !state.circuit) return;
    const bh = state.circuit.board.height_mm || 64;
    state.circuit = JSON.parse(state.engine.add_board_cutout_json("HV Isolation Slot", 0, -bh * 0.34, 14, 2.5, false));
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    scheduleLiveMcpPush("add_board_cutout");
    setWhisper("Added 14×2.5mm internal milling cutout slot (checked by DRC-303 & plotted to .gko)");
  });
  el("btn-add-zone")?.addEventListener("click", () => {
    if (!state.engine?.add_copper_zone_json || !state.circuit) return;
    const bw = state.circuit.board.width_mm || 92;
    const bh = state.circuit.board.height_mm || 64;
    state.circuit = JSON.parse(
      state.engine.add_copper_zone_json("GND", "inner1", -bw * 0.42, -bh * 0.36, -4, bh * 0.36, 0.3),
    );
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    scheduleLiveMcpPush("add_copper_zone");
    setWhisper("Added Inner1 GND polygon copper pour zone (checked by DRC-304 & plotted to .g1l)");
  });
  el("btn-add-testpoint")?.addEventListener("click", () => {
    if (!state.engine?.add_testpoint_json || !state.circuit) return;
    const net = state.highlightedNet || (state.circuit.nets || []).find((n) => !n.is_ground)?.name || "GND";
    const count = (state.circuit.board?.testpoints || []).length;
    const x = -24 + (count % 8) * 6.5;
    const y = Math.min((state.circuit.board?.height_mm || 64) * 0.5 - 6, 20);
    state.circuit = JSON.parse(state.engine.add_testpoint_json(net, x, y, 1.3, "top", "ict_nail"));
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    scheduleLiveMcpPush("add_testpoint");
    setWhisper(`Added ENIG gold DFT testpoint on net ${net} (checked by ERC-407 & DRC-305)`);
  });
  el("btn-add-harness")?.addEventListener("click", () => {
    if (!state.engine?.add_harness_connector_json || !state.circuit) return;
    const netA = state.highlightedNet || (state.circuit.nets || []).find((n) => !n.is_ground)?.name || "VCC";
    state.circuit = JSON.parse(state.engine.add_harness_connector_json("jst_xh", netA, "GND", 250.0));
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderSchematicSvg();
    scheduleLiveMcpPush("add_harness");
    setWhisper(`Added mated JST-XH connector pair & 250mm shielded harness on ${netA}/GND (ERC-408 & DRC-306 verified)`);
  });
  el("btn-export-wirelist")?.addEventListener("click", () => {
    if (!state.engine?.export_wirelist_csv) return;
    const csv = state.engine.export_wirelist_csv();
    if (!csv || csv.trim().split("\n").length <= 1) {
      setWhisper("No harnesses declared yet — click + Harness Pair or load Mixed-Signal Schmitt Sensor + PVT/DFT Suite");
      return;
    }
    const slug = (state.circuit?.id || "opencircuit").replace(/[^a-zA-Z0-9_-]/g, "_");
    downloadText(`${slug}.wirelist.csv`, csv, "text/csv");
    setWhisper(`Exported ASTM B258 From-To harness wirelist (${csv.trim().split("\n").length - 1} conductors)`);
  });
  let lastSystemReport = null;
  function renderSystemReportBox(rep) {
    const box = el("v2-system-box");
    const edWrap = el("v2-system-editor-wrap");
    if (!box) return;
    box.classList.remove("hidden");
    edWrap?.classList.remove("hidden");
    const status = rep.passed
      ? `<strong style="color:#16a34a">✓ 3D SYSTEM PASS</strong>`
      : `<strong style="color:#dc2626">✕ SYSTEM FAIL (${rep.error_count}E)</strong>`;
    let html = `<div style="display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:5px;flex-wrap:wrap">` +
      `<span>${status} · ${rep.board_count} PCBs · ${rep.total_wires}W @ ${Number(rep.ambient_temp_c).toFixed(0)}°C</span>` +
      `<span style="opacity:.75">sha: <code>${escapeHtml(String(rep.system_sha256 || "").slice(0, 12))}…</code></span></div>`;
    html += `<div style="font-size:9.5px;opacity:.85;margin-bottom:6px">Worst IR Drop: <strong>${Number(rep.worst_vdrop_mv).toFixed(2)}mV</strong> · Max Ampacity: <strong>${Number(rep.worst_ampacity_pct).toFixed(1)}%</strong> · Copper Loss: <strong>${Number(rep.total_harness_loss_mw).toFixed(1)}mW</strong> · BOM: <strong>${(rep.bom || []).length} SKUs</strong></div>`;
    if (rep.enclosure) {
      const enc = rep.enclosure;
      const encCol = enc.passed ? "#0284c7" : "#dc2626";
      const encSt = enc.passed
        ? `✓ FIT (min margin ${Number(enc.min_margin_mm).toFixed(1)}mm)`
        : `✕ COLLISION (${enc.collision_count} hit${enc.collision_count === 1 ? "" : "s"}, ${Number(enc.min_margin_mm).toFixed(1)}mm)`;
      html += `<div class="sys-enclosure-badge" style="font-size:9.5px;margin-bottom:5px;padding:3px 6px;border-radius:3px;border:1px solid ${encCol}44;background:${encCol}11;color:${encCol}">` +
        `<strong>${escapeHtml(enc.name || "Enclosure")}</strong> (${enc.inner_mm.map((v) => Number(v).toFixed(0)).join("×")}mm): <strong>${encSt}</strong>` +
        `</div>`;
    }
    if (rep.thermal) {
      const th = rep.thermal;
      const thCol = th.passed ? "#059669" : "#ea580c";
      const thSt = th.passed ? "✓ OK" : "✕ OVERTEMP";
      html += `<div class="sys-thermal-badge" style="font-size:9.5px;margin-bottom:6px;padding:3px 6px;border-radius:3px;border:1px solid ${thCol}44;background:${thCol}11;color:${thCol}">` +
        `<strong>Thermal (${escapeHtml(th.enclosure_material)})</strong>: <strong>${thSt}</strong> · Cavity <strong>${Number(th.cavity_temp_c).toFixed(1)}°C</strong> (+${Number(th.cavity_rise_c).toFixed(1)}°C) · Tj <strong>${Number(th.peak_junction_c).toFixed(1)}°C</strong> · ${Number(th.total_power_w).toFixed(2)}W @ ${Number(th.airflow_cfm).toFixed(1)} CFM` +
        `</div>`;
    }
    if (rep.issues?.length) {
      html += `<div style="font-size:9.5px;color:#dc2626;margin-bottom:5px">` +
        rep.issues.slice(0, 4).map((i) => `<div><strong>[${escapeHtml(i.code)}]</strong> ${escapeHtml(i.message)}</div>`).join("") +
        `</div>`;
    }
    if (rep.wires?.length) {
      html += `<table class="sys-ir-table" style="width:100%;border-collapse:collapse;font-size:9.5px;margin-bottom:6px">` +
        `<thead><tr style="border-bottom:1px solid rgba(148,163,184,0.35);text-align:left;opacity:.75">` +
        `<th style="padding:2px 3px">Wire</th><th style="padding:2px 3px">AWG</th><th style="padding:2px 3px">R(T)</th><th style="padding:2px 3px">I</th><th style="padding:2px 3px">ΔV</th><th style="padding:2px 3px">Amp%</th><th style="padding:2px 3px">St</th></tr></thead><tbody>`;
      for (const w of rep.wires) {
        html += `<tr class="sys-wire-row" data-ic-id="${escapeHtml(w.interconnect_id)}" data-wire-id="${escapeHtml(w.wire_id)}" style="cursor:pointer;border-bottom:1px solid rgba(148,163,184,0.16)" title="Click to inspect ${escapeHtml(w.from_endpoint)} -> ${escapeHtml(w.to_endpoint)} (${escapeHtml(w.net)})">` +
          `<td style="padding:2px 3px;font-weight:600">${escapeHtml(w.wire_id)}</td>` +
          `<td style="padding:2px 3px">${w.awg}</td>` +
          `<td style="padding:2px 3px">${Number(w.resistance_mohm).toFixed(1)}mΩ</td>` +
          `<td style="padding:2px 3px">${Number(w.estimated_current_a).toFixed(2)}A</td>` +
          `<td style="padding:2px 3px">${Number(w.vdrop_mv).toFixed(1)}mV</td>` +
          `<td style="padding:2px 3px">${Number(w.ampacity_utilization_pct).toFixed(0)}%</td>` +
          `<td style="padding:2px 3px;color:${w.passed ? "#16a34a" : "#dc2626"};font-weight:700">${w.passed ? "✓" : "✕"}</td></tr>`;
      }
      html += `</tbody></table>`;
    }
    html += `<div id="v2-system-pick-card" class="hidden" style="font-size:9.5px;padding:5px 7px;margin-bottom:6px;border-radius:4px;border:1px solid rgba(56,189,248,0.45);background:rgba(56,189,248,0.08)"></div>`;
    if (rep.boards?.length) {
      html += `<div style="font-size:9.5px;opacity:.9;display:flex;gap:4px;flex-wrap:wrap;align-items:center"><span>Open PCB:</span>` +
        rep.boards
          .map(
            (b) =>
              `<button type="button" class="mini-btn mono sys-open-board-btn" data-board-id="${escapeHtml(b.id)}" style="padding:1px 6px;font-size:9.5px" title="Exit 3D System and open '${escapeHtml(b.id)}' in full single-board Studio editor">${escapeHtml(b.id)} (${b.component_count}p/${b.connector_count}c) →</button>`,
          )
          .join("") +
        `</div>`;
    }
    box.innerHTML = html;

    const openSystemBoardInStudio = (boardId) => {
      if (!state.engine?.open_system_board_json) return;
      try {
        state.circuit = JSON.parse(state.engine.open_system_board_json(boardId));
        el("v2-system-editor-wrap")?.classList.add("hidden");
        el("yaml-editor").value = state.engine.export_yaml();
        renderComponentTree();
        renderNetTree();
        refreshEngineeringReports();
        renderSchematicSvg();
        setWhisper(`Opened constituent system board '${boardId}' in full Studio editor`);
      } catch (err) {
        setWhisper(`Open system board error: ${err}`);
      }
    };

    const showSystemPick = (picked) => {
      const card = box.querySelector("#v2-system-pick-card");
      if (!card || !picked) return;
      card.classList.remove("hidden");
      box.querySelectorAll(".sys-wire-row").forEach((r) => {
        const match = picked.kind === "wire" && r.dataset.wireId === picked.wire_id && r.dataset.icId === picked.interconnect_id;
        r.style.background = match ? "rgba(56,189,248,0.16)" : "";
      });
      if (picked.kind === "wire") {
        const w = (rep.wires || []).find((x) => x.wire_id === picked.wire_id && x.interconnect_id === picked.interconnect_id);
        const wIssues = (rep.issues || []).filter((i) => i.scope === `${picked.interconnect_id}.${picked.wire_id}`);
        if (w) {
          card.innerHTML =
            `<div><strong>3D Cable Wire: ${escapeHtml(w.interconnect_id)}.${escapeHtml(w.wire_id)}</strong> (${escapeHtml(w.net)} · ${w.awg} AWG · ${escapeHtml(w.color)})</div>` +
            `<div style="opacity:.85;margin-top:2px">${escapeHtml(w.from_endpoint)} → ${escapeHtml(w.to_endpoint)} · R(T)=${Number(w.resistance_mohm).toFixed(2)}mΩ · I=${Number(w.estimated_current_a).toFixed(2)}A · ΔV=<strong>${Number(w.vdrop_mv).toFixed(2)}mV</strong> · Amp=${Number(w.ampacity_utilization_pct).toFixed(1)}%</div>` +
            (wIssues.length
              ? `<div style="color:#dc2626;margin-top:2px">${wIssues.map((i) => `[${escapeHtml(i.code)}] ${escapeHtml(i.message)}`).join(" · ")}</div>`
              : "");
        }
      } else if (picked.board_id) {
        const b = (rep.boards || []).find((x) => x.id === picked.board_id);
        const kindLabel = picked.kind === "connector" ? "3D Connector" : picked.kind === "component" ? "3D Component" : "3D PCB";
        card.innerHTML =
          `<div style="display:flex;justify-content:space-between;align-items:center;gap:6px;flex-wrap:wrap">` +
          `<span><strong>${kindLabel}: ${escapeHtml(picked.label || picked.id)}</strong>${b ? ` · ${b.component_count}p / ${b.connector_count}c · ${b.drc_errors} DRC` : ""}</span>` +
          `<button type="button" class="btn-solid mono sys-pick-open-btn" style="padding:1px 6px;font-size:9.5px">Open ${escapeHtml(picked.board_id)} →</button>` +
          `</div>`;
        card.querySelector(".sys-pick-open-btn")?.addEventListener("click", () => openSystemBoardInStudio(picked.board_id));
      }
      setWhisper(`3D System Pick: ${picked.label || picked.id}`);
    };

    window.__inspectSystemPick = showSystemPick;
    box.querySelectorAll(".sys-wire-row").forEach((tr) => {
      tr.addEventListener("click", () =>
        showSystemPick({
          kind: "wire",
          interconnect_id: tr.dataset.icId,
          wire_id: tr.dataset.wireId,
          label: `${tr.dataset.icId}.${tr.dataset.wireId}`,
        }),
      );
    });
    box.querySelectorAll(".sys-open-board-btn").forEach((btn) => {
      btn.addEventListener("click", () => openSystemBoardInStudio(btn.dataset.boardId));
    });
  }

  function applySystem3dYaml(yamlStr, modeLabel) {
    const box = el("v2-system-box");
    if (!state.engine?.enter_system_3d_mode_json) return;
    try {
      const ta = el("v2-system-yaml");
      if (ta && yamlStr) ta.value = yamlStr;
      const src = ta?.value || yamlStr || "";
      const rep = JSON.parse(state.engine.enter_system_3d_mode_json(src));
      lastSystemReport = rep;
      renderSystemReportBox(rep);
      setWhisper(`3D System (${modeLabel}): ${rep.passed ? "PASS" : "FAIL"} · ${rep.board_count} PCBs · ΔVmax=${Number(rep.worst_vdrop_mv).toFixed(1)}mV · ${(rep.bom || []).length} BOM SKUs`);
    } catch (e) {
      if (box) {
        box.classList.remove("hidden");
        box.textContent = `System 3D error: ${e}`;
      }
    }
  }

  el("btn-verify-system")?.addEventListener("click", () => {
    const ta = el("v2-system-yaml");
    const defaultYaml =
      ta && ta.value.trim()
        ? ta.value
        : state.engine?.sample_stacked_system_manifest_yaml?.() || state.engine?.sample_system_manifest_yaml?.() || "";
    applySystem3dYaml(defaultYaml, "Stacked 3D");
  });
  el("btn-sys-layout-stack")?.addEventListener("click", () => {
    const yaml = state.engine?.sample_stacked_system_manifest_yaml?.() || "";
    applySystem3dYaml(yaml, "Stacked Mezzanine Z=26mm");
  });
  el("btn-sys-layout-side")?.addEventListener("click", () => {
    const yaml = state.engine?.sample_system_manifest_yaml?.() || "";
    applySystem3dYaml(yaml, "Side-by-Side");
  });
  el("btn-sys-apply-yaml")?.addEventListener("click", () => {
    applySystem3dYaml(el("v2-system-yaml")?.value || "", "Live YAML");
  });
  el("btn-sys-export-step")?.addEventListener("click", () => {
    if (!state.engine?.export_system_step_ap214) return;
    try {
      const src = el("v2-system-yaml")?.value || "";
      const step = state.engine.export_system_step_ap214(src);
      const slug = (lastSystemReport?.system_id || "opencircuit_system").replace(/[^a-zA-Z0-9_-]/g, "_");
      const solidCount = (step.match(/MANIFOLD_SOLID_BREP/g) || []).length;
      downloadText(`${slug}.assembly.step`, step, "application/step");
      setWhisper(`Exported multi-board STEP AP214 mechanical assembly (${solidCount} solids · ${(step.length / 1024).toFixed(1)} KB)`);
    } catch (e) {
      setWhisper(`System STEP export error: ${e}`);
    }
  });
  el("btn-sys-export-spice")?.addEventListener("click", () => {
    if (!state.engine?.export_system_spice_netlist) return;
    try {
      const src = el("v2-system-yaml")?.value || "";
      const cir = state.engine.export_system_spice_netlist(src);
      const slug = (lastSystemReport?.system_id || "opencircuit_system").replace(/[^a-zA-Z0-9_-]/g, "_");
      const subckts = (cir.match(/^\.SUBCKT /gm) || []).length;
      downloadText(`${slug}.system.cir`, cir, "text/plain");
      setWhisper(`Exported multi-board hierarchical SPICE .CIR (${subckts} board .SUBCKTs + ASTM B258 harnesses · ${(cir.length / 1024).toFixed(1)} KB)`);
    } catch (e) {
      setWhisper(`System SPICE export error: ${e}`);
    }
  });
  el("btn-sys-export-dossier")?.addEventListener("click", () => {
    if (!state.engine?.export_system_signoff_markdown) return;
    try {
      const src = el("v2-system-yaml")?.value || "";
      const md = state.engine.export_system_signoff_markdown(src);
      const slug = (lastSystemReport?.system_id || "opencircuit_system").replace(/[^a-zA-Z0-9_-]/g, "_");
      downloadText(`${slug}.signoff.md`, md, "text/markdown");
      setWhisper(`Exported 5-gate Multi-Board System Sign-Off Dossier (${(md.length / 1024).toFixed(1)} KB · SYS-501..504)`);
    } catch (e) {
      setWhisper(`System Dossier export error: ${e}`);
    }
  });
  el("btn-sys-export-zip")?.addEventListener("click", () => {
    if (!state.engine?.export_system_release_zip_bytes) return;
    try {
      const src = el("v2-system-yaml")?.value || "";
      const bytes = state.engine.export_system_release_zip_bytes(src);
      const slug = (lastSystemReport?.system_id || "opencircuit_system").replace(/[^a-zA-Z0-9_-]/g, "_");
      const blob = new Blob([bytes], { type: "application/zip" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${slug}.release.zip`;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      setWhisper(`Exported deterministic multi-board Release .ZIP (${(bytes.length / 1024).toFixed(1)} KB · CAM + STEP + Dossier + SHA256SUMS.txt)`);
    } catch (e) {
      setWhisper(`System Release ZIP error: ${e}`);
    }
  });
  el("btn-sys-exit-3d")?.addEventListener("click", () => {
    state.engine?.exit_system_3d_mode?.();
    el("v2-system-editor-wrap")?.classList.add("hidden");
    setWhisper("Returned to single-board 3D PCB viewport");
  });
  el("btn-export-system-bom")?.addEventListener("click", () => {
    if (!state.engine?.verify_system_assembly_json) return;
    try {
      const src = el("v2-system-yaml")?.value || "";
      const rep = lastSystemReport || JSON.parse(state.engine.verify_system_assembly_json(src));
      lastSystemReport = rep;
      const slug = (rep.system_id || "opencircuit_system").replace(/[^a-zA-Z0-9_-]/g, "_");
      downloadText(`${slug}.system_bom.csv`, rep.system_bom_csv || "", "text/csv");
      setWhisper(`Exported consolidated multi-board System BOM (${(rep.bom || []).length} SKUs across ${rep.board_count} PCBs + harnesses)`);
    } catch (e) {
      setWhisper(`System BOM export error: ${e}`);
    }
  });
  el("btn-run-analyses")?.addEventListener("click", () => {
    if (!state.engine?.run_declared_analyses_json) return;
    const box = el("v2-analyses-box");
    try {
      const rep = JSON.parse(state.engine.run_declared_analyses_json());
      if (!box) return;
      box.classList.remove("hidden");
      if (!rep.has_analyses) {
        box.innerHTML = `<span style="opacity:.8">No <code>analyses:</code> declared on this board — load preset <strong>Mixed-Signal Schmitt Sensor + PVT/DFT Suite</strong> or declare <code>analyses:</code> in YAML.</span>`;
        return;
      }
      const status = rep.all_passed
        ? `<strong style="color:#16a34a">✓ ${rep.passed_checks}/${rep.total_checks} PASSED</strong>`
        : `<strong style="color:#dc2626">✕ ${rep.passed_checks}/${rep.total_checks} PASSED</strong>`;

      let html = `<div style="display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:6px;flex-wrap:wrap">` +
        `<span>${status} <span style="opacity:.7">(${Number(rep.wall_time_ms || 0).toFixed(1)}ms)</span></span>`;
      if (rep.monte_carlo) {
        const mc = rep.monte_carlo;
        const cpkVal = mc.cpk != null ? Number(mc.cpk) : null;
        const cpkCol = cpkVal == null ? "#64748b" : cpkVal >= 1.67 ? "#16a34a" : cpkVal >= 1.33 ? "#d97706" : "#dc2626";
        const yld = Number(mc.yield_pct ?? 100).toFixed(1);
        html += `<span style="display:inline-flex;gap:4px">` +
          `<span style="padding:1px 5px;border-radius:3px;background:rgba(16,185,129,.12);color:#059669;font-weight:700">Yield ${yld}%</span>` +
          (cpkVal != null ? `<span style="padding:1px 5px;border-radius:3px;background:rgba(15,23,42,.08);color:${cpkCol};font-weight:700">Cpk ${cpkVal.toFixed(2)}</span>` : "") +
          `</span>`;
      }
      html += `</div>`;

      // Interactive SVG Monte Carlo Cpk Histogram (Pillar 9)
      if (rep.monte_carlo && Array.isArray(rep.monte_carlo.histogram) && rep.monte_carlo.histogram.length > 0) {
        const mc = rep.monte_carlo;
        const bins = mc.histogram;
        const st = mc.target_stat || { mean: 0, std_dev: 0, min: 0, max: 0 };
        const W = 280;
        const H = 82;
        const padL = 10;
        const padR = 10;
        const padT = 14;
        const padB = 18;
        const plotW = W - padL - padR;
        const plotH = H - padT - padB;
        const maxCount = Math.max(1, ...bins.map((b) => b.count || 0));
        const dMin = Math.min(bins[0].lo, mc.min_v_limit ?? Infinity);
        const dMax = Math.max(bins[bins.length - 1].hi, mc.max_v_limit ?? -Infinity);
        const xSpan = Math.max(1e-4, dMax - dMin);
        const xOf = (v) => padL + ((v - dMin) / xSpan) * plotW;

        let svg = `<svg class="mc-cpk-histogram" viewBox="0 0 ${W} ${H}" style="width:100%;height:auto;display:block;background:rgba(15,23,42,0.03);border:1px solid rgba(148,163,184,0.25);border-radius:4px;margin-bottom:6px">`;
        // Histogram bars
        for (const b of bins) {
          const x0 = xOf(b.lo);
          const x1 = xOf(b.hi);
          const bw = Math.max(2, x1 - x0 - 1.2);
          const bh = (b.count / maxCount) * plotH;
          const by = padT + (plotH - bh);
          const fill = b.in_spec ? "#10b981" : "#ef4444";
          const pct = mc.trials ? ((b.count / mc.trials) * 100).toFixed(0) : "0";
          svg += `<rect x="${(x0 + 0.6).toFixed(2)}" y="${by.toFixed(2)}" width="${bw.toFixed(2)}" height="${bh.toFixed(2)}" rx="1" fill="${fill}" fill-opacity="0.78"><title>${b.lo.toFixed(4)}V – ${b.hi.toFixed(4)}V: ${b.count}/${mc.trials} trials (${pct}%)</title></rect>`;
        }
        // Gaussian bell-curve overlay
        if (st.std_dev > 1e-9) {
          const pts = [];
          const peakGauss = 1.0 / (st.std_dev * Math.sqrt(2 * Math.PI));
          for (let i = 0; i <= 36; i++) {
            const vx = dMin + (i / 36) * xSpan;
            const z = (vx - st.mean) / st.std_dev;
            const g = (Math.exp(-0.5 * z * z) / (st.std_dev * Math.sqrt(2 * Math.PI))) / peakGauss;
            const gx = xOf(vx);
            const gy = padT + plotH - g * plotH * 0.92;
            pts.push(`${gx.toFixed(1)},${gy.toFixed(1)}`);
          }
          svg += `<polyline points="${pts.join(" ")}" fill="none" stroke="#0f172a" stroke-width="1.2" opacity="0.65"/>`;
        }
        // LSL / USL spec limit dashed lines
        if (mc.min_v_limit != null) {
          const lx = xOf(mc.min_v_limit);
          svg += `<line x1="${lx.toFixed(1)}" y1="${padT - 4}" x2="${lx.toFixed(1)}" y2="${padT + plotH}" stroke="#dc2626" stroke-width="1.1" stroke-dasharray="2.5,2"/>` +
            `<text x="${(lx + 2).toFixed(1)}" y="10" font-size="7.5" fill="#dc2626" font-family="ui-monospace,monospace">LSL ${Number(mc.min_v_limit).toFixed(2)}V</text>`;
        }
        if (mc.max_v_limit != null) {
          const ux = xOf(mc.max_v_limit);
          svg += `<line x1="${ux.toFixed(1)}" y1="${padT - 4}" x2="${ux.toFixed(1)}" y2="${padT + plotH}" stroke="#dc2626" stroke-width="1.1" stroke-dasharray="2.5,2"/>` +
            `<text x="${Math.min(W - 44, ux - 34).toFixed(1)}" y="10" font-size="7.5" fill="#dc2626" font-family="ui-monospace,monospace">USL ${Number(mc.max_v_limit).toFixed(2)}V</text>`;
        }
        // Axis baseline & μ ± 3σ caption
        svg += `<line x1="${padL}" y1="${padT + plotH}" x2="${W - padR}" y2="${padT + plotH}" stroke="#94a3b8" stroke-width="0.8"/>` +
          `<text x="${padL}" y="${H - 4}" font-size="7.5" fill="#475569" font-family="ui-monospace,monospace">${escapeHtml(mc.target_net || "Net")} · μ=${Number(st.mean).toFixed(3)}V · σ=${(Number(st.std_dev) * 1000).toFixed(1)}mV (n=${mc.trials})</text></svg>`;
        html += svg;
      }

      // Interactive PVT Corner Comparison Table (Pillar 9)
      if (rep.corners?.length) {
        const targetNet = rep.monte_carlo?.target_net || rep.ac_sweep?.target_net || Object.keys(rep.corners[0].node_voltages_v || {}).find((k) => k !== "GND") || "";
        const nomCorner = rep.corners.find((c) => /nom/i.test(c.name)) || rep.corners[Math.floor(rep.corners.length / 2)];
        const nomV = targetNet ? Number(nomCorner?.node_voltages_v?.[targetNet] ?? 0) : null;
        html += `<table class="pvt-corner-table" style="width:100%;border-collapse:collapse;font-size:9.5px;margin-bottom:6px">` +
          `<thead><tr style="border-bottom:1px solid rgba(148,163,184,0.35);text-align:left;opacity:.75">` +
          `<th style="padding:2px 3px">Corner</th><th style="padding:2px 3px">°C</th><th style="padding:2px 3px">Vdd</th>` +
          (targetNet ? `<th style="padding:2px 3px">${escapeHtml(targetNet.slice(0, 9))}</th>` : "") +
          `<th style="padding:2px 3px">Peak</th><th style="padding:2px 3px">St</th></tr></thead><tbody>`;
        rep.corners.forEach((c, idx) => {
          const tv = targetNet ? Number(c.node_voltages_v?.[targetNet] ?? 0) : null;
          const dv = tv != null && nomV != null ? tv - nomV : null;
          const dvTxt = dv != null && Math.abs(dv) > 1e-4 ? ` (${dv >= 0 ? "+" : ""}${(dv * 1000).toFixed(0)}mV)` : "";
          html += `<tr class="pvt-corner-row" data-corner-idx="${idx}" style="cursor:pointer;border-bottom:1px solid rgba(148,163,184,0.16)">` +
            `<td style="padding:2px 3px;font-weight:600">${escapeHtml(c.name)}</td>` +
            `<td style="padding:2px 3px">${Number(c.ambient_temp_c).toFixed(0)}°</td>` +
            `<td style="padding:2px 3px">${(Number(c.supply_scale) * 100).toFixed(0)}%</td>` +
            (tv != null ? `<td style="padding:2px 3px">${tv.toFixed(2)}V<span style="opacity:.65">${dvTxt}</span></td>` : "") +
            `<td style="padding:2px 3px">${Number(c.peak_temperature_c).toFixed(1)}°</td>` +
            `<td style="padding:2px 3px;color:${c.passed ? "#16a34a" : "#dc2626"};font-weight:700">${c.passed ? "✓" : "✕"}</td></tr>`;
        });
        html += `</tbody></table><div id="pvt-corner-detail" class="hidden" style="font-size:9.5px;padding:4px 6px;margin-bottom:5px;border-radius:3px;background:rgba(15,23,42,0.04);opacity:.9"></div>`;
      }

      // AC Bode + Parametric strip
      const footerBits = [];
      if (rep.ac_sweep) {
        footerBits.push(`AC(${escapeHtml(rep.ac_sweep.target_net)}): BW=${(Number(rep.ac_sweep.bandwidth_3db_hz || 0) / 1000).toFixed(1)}kHz · Peak=${Number(rep.ac_sweep.peaking_db || 0).toFixed(2)}dB (${rep.ac_sweep.passed ? "PASS" : "FAIL"})`);
      }
      if (rep.parametric) {
        const p = rep.parametric;
        const vr = p.min_target_v != null && p.max_target_v != null ? ` ${Number(p.min_target_v).toFixed(2)}–${Number(p.max_target_v).toFixed(2)}V` : "";
        footerBits.push(`Sweep(${escapeHtml(p.component)}, ${p.steps}pts):${vr} · Imax=${Number(p.max_component_current_ma || 0).toFixed(1)}mA`);
      }
      if (footerBits.length) {
        html += `<div style="font-size:9.5px;opacity:.82;line-height:1.4">${footerBits.join("<br>")}</div>`;
      }

      box.innerHTML = html;
      // Interactive PVT corner click -> show full net voltages delta vs nominal
      if (rep.corners?.length) {
        const nomC = rep.corners.find((c) => /nom/i.test(c.name)) || rep.corners[0];
        const detailEl = box.querySelector("#pvt-corner-detail");
        box.querySelectorAll(".pvt-corner-row").forEach((tr) => {
          tr.addEventListener("click", () => {
            const c = rep.corners[Number(tr.dataset.cornerIdx)];
            if (!c || !detailEl) return;
            const nets = Object.entries(c.node_voltages_v || {})
              .filter(([k]) => k !== "GND")
              .map(([k, v]) => {
                const d = Number(v) - Number(nomC?.node_voltages_v?.[k] ?? v);
                return `${escapeHtml(k)}=${Number(v).toFixed(3)}V (${d >= 0 ? "+" : ""}${(d * 1000).toFixed(1)}mV)`;
              })
              .join(" · ");
            detailEl.classList.remove("hidden");
            detailEl.innerHTML = `<strong>${escapeHtml(c.name)}</strong> (${c.assertions_passed}/${c.assertions_total} assert · ${Number(c.total_power_w * 1000).toFixed(1)}mW): ${nets}`;
          });
        });
      }
      setWhisper(`Executed Pillar 8/9 verification plan: ${rep.passed_checks}/${rep.total_checks} checks passed`);
    } catch (e) {
      if (box) {
        box.classList.remove("hidden");
        box.textContent = `Analyses error: ${e.message}`;
      }
    }
  });

  // Embedded SQLite WAL Lab Notebook: Record Runs, Compare Deltas, Pin Notes & Export .sqlite
  el("v2-variant-select")?.addEventListener("change", (e) => {
    if (!state.engine?.compile_yaml_variant_json) return;
    const variant = e.target.value || "";
    const yamlSrc = state.lastSourceYaml || el("yaml-editor")?.value || state.engine.export_yaml();
    if (!state.lastSourceYaml && parseYamlVariantNames(yamlSrc).length > 0) {
      state.lastSourceYaml = yamlSrc;
    }
    try {
      const out = JSON.parse(state.engine.compile_yaml_variant_json(yamlSrc, variant || null));
      state.circuit = out.circuit;
      refreshEngineeringReports();
      renderNetTree();
      renderSchematicSvg();
      refreshLabNotebookUi();
      setWhisper(variant ? `Switched assembly SKU variant -> ${variant} (DNP footprints dimmed)` : "Switched to Default (All Populated) assembly SKU");
    } catch (err) {
      setWhisper(`Variant switch error: ${err}`);
    }
  });
  el("btn-storage-export-db")?.addEventListener("click", () => {
    window.open(`${WORKSPACE_API_BASE}/api/v1/storage/export.sqlite`, "_blank", "noopener");
    setWhisper("Downloading portable opencircuit-workspace.sqlite snapshot");
  });
  el("btn-record-sim-run")?.addEventListener("click", () => recordCurrentSimRunToSqlite());
  el("btn-refresh-lab-db")?.addEventListener("click", () => refreshLabNotebookUi());
  el("btn-add-sqlite-note")?.addEventListener("click", () => addEngineeringNoteToSqlite());
  el("sqlite-note-input")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") addEngineeringNoteToSqlite();
  });
  setTimeout(() => {
    refreshLabNotebookUi();
  }, 900);

  // Global dismiss for Context Menu & MCP Modal
  window.addEventListener("pointerdown", (e) => {
    if (!e.target.closest("#ctx-menu")) closeStudioContextMenu();
  });
  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      closeStudioContextMenu();
      if (state.mcpOpen) closeMcpModal();
    }
  });

  // OpenCircuit MCP & API Connect Modal + Live Bidirectional SSE Sync + Board Mechanics
  el("btn-mech-m3")?.addEventListener("click", () => addBoardCornerMountingHolesUi("M3"));
  el("btn-mech-m2")?.addEventListener("click", () => addBoardCornerMountingHolesUi("M2"));
  el("btn-mech-rf-ko")?.addEventListener("click", () => addBoardKeepoutZoneUi("rf_antenna"));
  el("btn-mech-cu-ko")?.addEventListener("click", () => addBoardKeepoutZoneUi("copper_keepout"));
  el("btn-mech-clear")?.addEventListener("click", () => {
    if (!state.engine) return;
    state.circuit = JSON.parse(state.engine.clear_board_mechanics_json());
    el("yaml-editor").value = state.engine.export_yaml();
    refreshEngineeringReports();
    renderBoardMechanicsList();
    renderSchematicSvg();
    scheduleLiveMcpPush("clear_board_mechanics");
    setWhisper("Cleared board keepout zones & mounting holes");
  });

  el("btn-mcp-modal")?.addEventListener("click", openMcpModal);
  el("btn-mcp-close")?.addEventListener("click", closeMcpModal);
  el("mcp-modal")?.addEventListener("click", (e) => {
    if (e.target === el("mcp-modal")) closeMcpModal();
  });
  el("btn-mcp-ping")?.addEventListener("click", pingConnectGatewayMcp);
  el("btn-mcp-live-sync")?.addEventListener("click", () => toggleMcpLiveSync());
  el("btn-mcp-push-board")?.addEventListener("click", () => pushStudioBoardToMcp("manual_push"));
  el("btn-mcp-run-test")?.addEventListener("click", runLiveMcpToolPreview);
  el("btn-copy-mcp-stdio")?.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(el("mcp-stdio-pre").textContent);
      setWhisper("Copied OpenCircuit stdio MCP server config to clipboard");
    } catch {
      setWhisper("MCP stdio config ready");
    }
  });
  el("btn-copy-mcp-curl")?.addEventListener("click", async () => {
    const cmd = `curl -s http://127.0.0.1:8080/mcp -H 'Content-Type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'`;
    try {
      await navigator.clipboard.writeText(cmd);
      setWhisper("Copied HTTP MCP cURL command to clipboard");
    } catch {
      setWhisper("HTTP MCP endpoint: POST http://127.0.0.1:8080/mcp");
    }
  });
}

function openDesignReviewModal() {
  if (!state.engine) return;
  const modal = el("review-modal");
  if (!modal) return;
  modal.classList.remove("hidden");
  markBuilderEvent("signoff", true);
  try {
    const d = JSON.parse(state.engine.generate_design_review_json());
    if (el("review-board-sub")) el("review-board-sub").textContent = d.board_summary;
    const pill = el("review-status-pill");
    if (pill) {
      const cls = d.sign_off_status === "READY_FOR_FAB" ? "ready" : d.sign_off_status === "REVIEW_REQUIRED" ? "review" : "blocked";
      pill.className = `review-status-pill mono ${cls}`;
      pill.textContent = `${d.sign_off_status.replaceAll("_", " ")} · ${d.readiness_score}/100`;
    }
    el("btn-review-autofix")?.classList.toggle("hidden", (d.performance?.drc_errors || 0) === 0);
    if (el("review-score-lbl")) el("review-score-lbl").textContent = `${d.passed_gates}/${d.total_gates} gates passed`;
    if (el("review-bom-lbl")) el("review-bom-lbl").textContent = `${d.unique_mpns} MPNs · $${d.bom_total_usd.toFixed(2)}/unit · ${d.cam_file_count} CAM`;
    if (el("review-gates-list")) {
      el("review-gates-list").innerHTML = (d.gates || [])
        .map(
          (g) => `<div class="review-gate-row ${g.passed ? "pass" : "fail"}">
            <div class="review-gate-top">
              <span>${g.name}</span>
              <span class="review-gate-badge mono">${g.passed ? "PASS" : "ACTION"}</span>
            </div>
            <div class="review-gate-meta mono">
              <span>${g.metric}</span>
              <span class="muted-xs">Target: ${g.threshold}</span>
            </div>
            <div class="review-gate-note">${g.note}</div>
          </div>`,
        )
        .join("");
    }
    if (el("review-md-pre")) el("review-md-pre").textContent = d.markdown_report || "";
  } catch (err) {
    if (el("review-md-pre")) el("review-md-pre").textContent = `// Error generating design review: ${err}`;
  }
}

function closeDesignReviewModal() {
  el("review-modal")?.classList.add("hidden");
}

// ===== INTERACTIVE RS-274X GERBER & EXCELLON DRILL 2D LAYER VIEWER =====
const gerberViewState = {
  layers: [],
  cam: { cx: 0, cy: 0, zoom: 1.0, bw: 96, bh: 68 },
  drag: null,
  measureMode: false,
  measureActive: false,
  measureStart: null,
  measureEnd: null,
  bound: false,
};

function parseRs274xToSvgParts(content, color, opacity = 0.82) {
  const parts = [];
  let decDigits = 4;
  const fsMatch = content.match(/%FSLAX\d(\d)Y\d(\d)\*%/);
  if (fsMatch) decDigits = parseInt(fsMatch[1], 10) || 4;
  const scale = Math.pow(10, decDigits);

  const apertures = new Map();
  let curAp = { shape: "C", d: 0.25, w: 0.25, h: 0.25 };
  let curX = 0;
  let curY = 0;
  let inRegion = false;
  let regionPts = [];
  let flashes = 0;
  let draws = 0;

  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith("G04")) continue;
    const apC = line.match(/^%ADD(\d+)C,([0-9.]+)(?:X[0-9.]+)?\*%$/);
    if (apC) {
      const d = parseFloat(apC[2]) || 0.25;
      apertures.set(parseInt(apC[1], 10), { shape: "C", d, w: d, h: d });
      continue;
    }
    const apR = line.match(/^%ADD(\d+)R,([0-9.]+)X([0-9.]+)\*%$/);
    if (apR) {
      const w = parseFloat(apR[2]) || 0.6;
      const h = parseFloat(apR[3]) || 0.6;
      apertures.set(parseInt(apR[1], 10), { shape: "R", d: Math.max(w, h), w, h });
      continue;
    }
    if (line.startsWith("%")) continue;
    if (line.startsWith("G36")) {
      inRegion = true;
      regionPts = [];
      continue;
    }
    if (line.startsWith("G37")) {
      if (regionPts.length >= 3) {
        parts.push(`<polygon points="${regionPts.map((p) => `${p[0].toFixed(3)},${p[1].toFixed(3)}`).join(" ")}" fill="${color}" fill-opacity="${(opacity * 0.45).toFixed(2)}" stroke="${color}" stroke-width="0.12"/>`);
      }
      inRegion = false;
      regionPts = [];
      continue;
    }
    const selAp = line.match(/^(?:G54)?D(\d+)\*$/);
    if (selAp) {
      const id = parseInt(selAp[1], 10);
      if (id >= 10 && apertures.has(id)) curAp = apertures.get(id);
      continue;
    }
    const coord = line.match(/^(?:X(-?\d+))?(?:Y(-?\d+))?(?:D0?([123]))?\*$/);
    if (coord && (coord[1] !== undefined || coord[2] !== undefined)) {
      const nx = coord[1] !== undefined ? parseInt(coord[1], 10) / scale : curX;
      const ny = coord[2] !== undefined ? parseInt(coord[2], 10) / scale : curY;
      const dcode = coord[3] || "1";
      if (inRegion) {
        regionPts.push([nx, ny]);
      } else if (dcode === "1") {
        draws += 1;
        const sw = Math.max(0.1, curAp.d);
        parts.push(`<line x1="${curX.toFixed(3)}" y1="${curY.toFixed(3)}" x2="${nx.toFixed(3)}" y2="${ny.toFixed(3)}" stroke="${color}" stroke-width="${sw.toFixed(3)}" stroke-linecap="round" stroke-opacity="${opacity}"/>`);
      } else if (dcode === "3") {
        flashes += 1;
        if (curAp.shape === "R") {
          parts.push(`<rect x="${(nx - curAp.w * 0.5).toFixed(3)}" y="${(ny - curAp.h * 0.5).toFixed(3)}" width="${curAp.w.toFixed(3)}" height="${curAp.h.toFixed(3)}" fill="${color}" fill-opacity="${opacity}"/>`);
        } else {
          parts.push(`<circle cx="${nx.toFixed(3)}" cy="${ny.toFixed(3)}" r="${(curAp.d * 0.5).toFixed(3)}" fill="${color}" fill-opacity="${opacity}"/>`);
        }
      }
      curX = nx;
      curY = ny;
    }
  }
  return { svg: parts.join(""), draws, flashes, apertures: apertures.size };
}

function parseExcellonToSvgParts(content, color = "#38bdf8") {
  const parts = [];
  const tools = new Map();
  let curDiam = 0.8;
  let hits = 0;
  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith(";")) continue;
    const tdef = line.match(/^T(\d+)C([0-9.]+)/);
    if (tdef) {
      tools.set(parseInt(tdef[1], 10), parseFloat(tdef[2]) || 0.8);
      continue;
    }
    const tsel = line.match(/^T(\d+)$/);
    if (tsel) {
      const id = parseInt(tsel[1], 10);
      if (tools.has(id)) curDiam = tools.get(id);
      continue;
    }
    const xy = line.match(/^X(-?[0-9.]+)Y(-?[0-9.]+)$/);
    if (xy) {
      const x = parseFloat(xy[1]);
      const y = parseFloat(xy[2]);
      if (Number.isFinite(x) && Number.isFinite(y)) {
        hits += 1;
        const r = Math.max(0.18, curDiam * 0.5);
        parts.push(`<circle cx="${x.toFixed(3)}" cy="${y.toFixed(3)}" r="${r.toFixed(3)}" fill="#070b14" stroke="${color}" stroke-width="0.16"/>`);
      }
    }
  }
  return { svg: parts.join(""), draws: 0, flashes: hits, apertures: tools.size };
}

function gerberLayerStyle(filename, role) {
  const low = `${filename} ${role}`.toLowerCase();
  if (low.includes(".gtl") || low.includes("top copper")) return { color: "#ef4444", opacity: 0.86, side: "top" };
  if (low.includes(".g1l") || low.includes("inner1") || low.includes("inner layer 1")) return { color: "#f59e0b", opacity: 0.72, side: "inner" };
  if (low.includes(".g2l") || low.includes("inner2") || low.includes("inner layer 2")) return { color: "#a855f7", opacity: 0.72, side: "inner" };
  if (low.includes(".gbl") || low.includes("bottom copper")) return { color: "#3b82f6", opacity: 0.82, side: "bottom" };
  if (low.includes(".gts") || low.includes("top soldermask")) return { color: "#10b981", opacity: 0.45, side: "top" };
  if (low.includes(".gbs") || low.includes("bottom soldermask")) return { color: "#14b8a6", opacity: 0.35, side: "bottom" };
  if (low.includes(".gto") || low.includes("silkscreen")) return { color: "#f8fafc", opacity: 0.88, side: "top" };
  if (low.includes(".gtp") || low.includes("paste")) return { color: "#94a3b8", opacity: 0.58, side: "top" };
  if (low.includes(".gko") || low.includes("outline")) return { color: "#eab308", opacity: 0.98, side: "both" };
  if (low.includes(".drl") || low.includes("drill")) return { color: "#38bdf8", opacity: 0.96, side: "both" };
  return { color: "#cbd5e1", opacity: 0.65, side: "both" };
}

function applyGerberViewBox() {
  const svg = el("gerber-svg");
  if (!svg) return;
  const c = gerberViewState.cam;
  const vw = (c.bw + 16) / c.zoom;
  const vh = (c.bh + 16) / c.zoom;
  svg.setAttribute("viewBox", `${(c.cx - vw * 0.5).toFixed(2)} ${(c.cy - vh * 0.5).toFixed(2)} ${vw.toFixed(2)} ${vh.toFixed(2)}`);
}

function renderGerberViewerSvg() {
  const svg = el("gerber-svg");
  if (!svg) return;
  const c = gerberViewState.cam;
  const hw = c.bw * 0.5;
  const hh = c.bh * 0.5;
  let out = `<defs><pattern id="grb-grid" width="5" height="5" patternUnits="userSpaceOnUse"><path d="M 5 0 L 0 0 0 5" fill="none" stroke="rgba(148,163,184,0.09)" stroke-width="0.12"/></pattern></defs>`;
  out += `<rect x="${(-hw - 40).toFixed(1)}" y="${(-hh - 40).toFixed(1)}" width="${(c.bw + 80).toFixed(1)}" height="${(c.bh + 80).toFixed(1)}" fill="url(#grb-grid)"/>`;
  out += `<line x1="${(-hw - 8).toFixed(1)}" y1="0" x2="${(hw + 8).toFixed(1)}" y2="0" stroke="rgba(148,163,184,0.18)" stroke-width="0.14"/>`;
  out += `<line x1="0" y1="${(-hh - 8).toFixed(1)}" x2="0" y2="${(hh + 8).toFixed(1)}" stroke="rgba(148,163,184,0.18)" stroke-width="0.14"/>`;
  for (const layer of gerberViewState.layers) {
    if (!layer.visible) continue;
    out += `<g data-gerber-layer="${escapeHtml(layer.filename)}">${layer.svg}</g>`;
  }
  if (gerberViewState.measureStart && gerberViewState.measureEnd) {
    const a = gerberViewState.measureStart;
    const b = gerberViewState.measureEnd;
    const dx = b.x - a.x;
    const dy = b.y - a.y;
    const dist = Math.hypot(dx, dy);
    const mil = dist / 0.0254;
    const mx = (a.x + b.x) * 0.5;
    const my = (a.y + b.y) * 0.5;
    out += `<g id="gerber-caliper-overlay" pointer-events="none">
      <line x1="${a.x.toFixed(3)}" y1="${a.y.toFixed(3)}" x2="${b.x.toFixed(3)}" y2="${b.y.toFixed(3)}" stroke="#22d3ee" stroke-width="0.35" stroke-dasharray="1.1,0.7"/>
      <circle cx="${a.x.toFixed(3)}" cy="${a.y.toFixed(3)}" r="0.65" fill="#22d3ee"/>
      <circle cx="${b.x.toFixed(3)}" cy="${b.y.toFixed(3)}" r="0.65" fill="#22d3ee"/>
      <text x="${(mx + 1.2).toFixed(2)}" y="${(my - 1.2).toFixed(2)}" fill="#22d3ee" font-size="2.6" font-family="ui-monospace, monospace" font-weight="700">${dist.toFixed(2)}mm (${mil.toFixed(0)}mil)</text>
    </g>`;
    const ml = el("gerber-measure-lbl");
    if (ml) {
      ml.textContent = `D=${dist.toFixed(2)}mm (${mil.toFixed(0)}mil) · ΔX=${Math.abs(dx).toFixed(2)} · ΔY=${Math.abs(dy).toFixed(2)}`;
      ml.classList.remove("hidden");
    }
  } else {
    el("gerber-measure-lbl")?.classList.add("hidden");
  }
  svg.innerHTML = out;
  applyGerberViewBox();
}

function renderGerberLayerToggles() {
  const list = el("gerber-layers-list");
  if (!list) return;
  list.innerHTML = gerberViewState.layers
    .map(
      (l, idx) => `<label style="display:flex;align-items:center;gap:7px;padding:4px 6px;border-radius:4px;cursor:pointer;font-size:10.5px;background:${l.visible ? "rgba(148,163,184,0.08)" : "transparent"}" class="mono">
        <input type="checkbox" data-gerber-idx="${idx}" ${l.visible ? "checked" : ""} />
        <span style="width:9px;height:9px;border-radius:2px;background:${l.color};flex-shrink:0"></span>
        <span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap" title="${escapeHtml(l.role)}">${escapeHtml(l.filename)}</span>
        <span class="muted-xs">${l.draws + l.flashes}</span>
      </label>`,
    )
    .join("");
  for (const cb of list.querySelectorAll("input[data-gerber-idx]")) {
    cb.onchange = (e) => {
      const i = parseInt(e.target.dataset.gerberIdx, 10);
      if (gerberViewState.layers[i]) {
        gerberViewState.layers[i].visible = e.target.checked;
        renderGerberViewerSvg();
      }
    };
  }
}

function openGerberViewerModal() {
  const modal = el("gerber-modal");
  if (!modal || !state.engine?.get_cam_package_json) return;
  const pkg = JSON.parse(state.engine.get_cam_package_json());
  const bw = pkg.board_width_mm || state.circuit?.board?.width_mm || 92;
  const bh = pkg.board_height_mm || state.circuit?.board?.height_mm || 64;
  gerberViewState.cam = { cx: 0, cy: 0, zoom: 1.0, bw, bh };

  const plotFiles = (pkg.files || []).filter(
    (f) => f.format === "RS-274X" || f.format === "Excellon" || /\.(gtl|gbl|g1l|g2l|gts|gbs|gto|gtp|gko|drl)$/i.test(f.filename),
  );
  gerberViewState.layers = plotFiles.map((f) => {
    const st = gerberLayerStyle(f.filename, f.layer_role || "");
    const parsed =
      f.format === "Excellon" || f.filename.toLowerCase().endsWith(".drl")
        ? parseExcellonToSvgParts(f.content || "", st.color)
        : parseRs274xToSvgParts(f.content || "", st.color, st.opacity);
    return {
      filename: f.filename,
      role: f.layer_role || f.format,
      color: st.color,
      side: st.side,
      visible: true,
      ...parsed,
    };
  });

  if (el("gerber-board-sub")) {
    el("gerber-board-sub").textContent = `${state.circuit?.name || pkg.circuit_id} · ${bw.toFixed(1)}×${bh.toFixed(1)}mm (${pkg.layer_count}L) · ${pkg.total_pads} pads · ${pkg.total_vias} vias · ${pkg.total_drill_hits} drills`;
  }
  if (el("gerber-stats-lbl")) {
    el("gerber-stats-lbl").textContent = `${gerberViewState.layers.length} layers`;
  }

  if (!gerberViewState.bound) {
    gerberViewState.bound = true;
    const svg = el("gerber-svg");
    const gerberClientToMm = (clientX, clientY) => {
      const rect = svg?.getBoundingClientRect();
      if (!rect || rect.width <= 0) return { x: 0, y: 0 };
      const c = gerberViewState.cam;
      const vw = (c.bw + 16) / c.zoom;
      const vh = (c.bh + 16) / c.zoom;
      return {
        x: c.cx + ((clientX - rect.left) / rect.width - 0.5) * vw,
        y: c.cy + ((clientY - rect.top) / rect.height - 0.5) * vh,
      };
    };
    const setMeasureMode = (on) => {
      gerberViewState.measureMode = on;
      el("btn-gerber-measure")?.classList.toggle("active", on);
      if (svg) svg.style.cursor = on ? "crosshair" : "grab";
      if (!on) {
        gerberViewState.measureActive = false;
        gerberViewState.measureStart = null;
        gerberViewState.measureEnd = null;
        renderGerberViewerSvg();
      }
    };
    el("btn-gerber-measure")?.addEventListener("click", () => setMeasureMode(!gerberViewState.measureMode));
    svg?.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const factor = e.deltaY < 0 ? 1.18 : 1 / 1.18;
        gerberViewState.cam.zoom = Math.max(0.4, Math.min(18.0, gerberViewState.cam.zoom * factor));
        applyGerberViewBox();
      },
      { passive: false },
    );
    svg?.addEventListener("pointerdown", (e) => {
      if (gerberViewState.measureMode || e.shiftKey) {
        const pt = gerberClientToMm(e.clientX, e.clientY);
        if (!gerberViewState.measureActive) {
          gerberViewState.measureStart = pt;
          gerberViewState.measureEnd = pt;
          gerberViewState.measureActive = true;
        } else {
          gerberViewState.measureEnd = pt;
          gerberViewState.measureActive = false;
        }
        renderGerberViewerSvg();
        return;
      }
      gerberViewState.drag = { x: e.clientX, y: e.clientY };
      svg.style.cursor = "grabbing";
    });
    window.addEventListener("pointermove", (e) => {
      if (modal.classList.contains("hidden")) return;
      const rect = svg?.getBoundingClientRect();
      if (rect && rect.width > 0 && (e.target === svg || svg?.contains(e.target))) {
        const pt = gerberClientToMm(e.clientX, e.clientY);
        if (el("gerber-cursor-mm")) el("gerber-cursor-mm").textContent = `X: ${pt.x.toFixed(2)} · Y: ${pt.y.toFixed(2)} mm`;
        if (gerberViewState.measureActive && gerberViewState.measureStart) {
          gerberViewState.measureEnd = pt;
          renderGerberViewerSvg();
        }
      }
      if (!gerberViewState.drag || !rect) return;
      const c = gerberViewState.cam;
      const vw = (c.bw + 16) / c.zoom;
      const vh = (c.bh + 16) / c.zoom;
      c.cx -= ((e.clientX - gerberViewState.drag.x) / Math.max(1, rect.width)) * vw;
      c.cy -= ((e.clientY - gerberViewState.drag.y) / Math.max(1, rect.height)) * vh;
      gerberViewState.drag = { x: e.clientX, y: e.clientY };
      applyGerberViewBox();
    });
    window.addEventListener("pointerup", () => {
      if (gerberViewState.drag) {
        gerberViewState.drag = null;
        if (svg) svg.style.cursor = gerberViewState.measureMode ? "crosshair" : "grab";
      }
    });
    el("btn-gerber-fit")?.addEventListener("click", () => {
      gerberViewState.cam.cx = 0;
      gerberViewState.cam.cy = 0;
      gerberViewState.cam.zoom = 1.0;
      applyGerberViewBox();
    });
    const setPreset = (mode) => {
      for (const l of gerberViewState.layers) {
        l.visible = mode === "all" || l.side === "both" || l.side === mode;
      }
      renderGerberLayerToggles();
      renderGerberViewerSvg();
    };
    el("btn-gerber-preset-all")?.addEventListener("click", () => setPreset("all"));
    el("btn-gerber-preset-top")?.addEventListener("click", () => setPreset("top"));
    el("btn-gerber-preset-bot")?.addEventListener("click", () => setPreset("bottom"));
  }

  renderGerberLayerToggles();
  renderGerberViewerSvg();
  modal.classList.remove("hidden");
  setWhisper(`Opened RS-274X Gerber Viewer (${gerberViewState.layers.length} CAM layers parsed)`);
}

function closeGerberViewerModal() {
  el("gerber-modal")?.classList.add("hidden");
}

// ============================================================================
// HARDWARE ECO DIFF & REVISION COMPARE MODAL (DUAL RFC-8785 HASHES + PR MD)
// ============================================================================

const ecoDiffModalState = {
  filter: "all",
  lastReport: null,
};

function populateEcoCompareTargetOptions() {
  const sel = el("eco-compare-target");
  if (!sel) return;
  const prev = sel.value || "baseline";
  const opts = [`<option value="baseline">ECO Baseline Snapshot (current session)</option>`];
  const entry = typeof getActiveCircuitEntry === "function" ? getActiveCircuitEntry() : null;
  if (entry?.snapshots?.length) {
    opts.push(`<optgroup label="Saved Revision Snapshots">`);
    entry.snapshots.forEach((sn, idx) => {
      const ts = sn.createdAt ? new Date(sn.createdAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : "";
      const lbl = escAttr(sn.label || sn.name || `Snapshot #${entry.snapshots.length - idx}`);
      opts.push(`<option value="snap:${idx}">${lbl}${ts ? ` (${ts})` : ""}</option>`);
    });
    opts.push(`</optgroup>`);
  }
  if (Array.isArray(state.presets) && state.presets.length) {
    opts.push(`<optgroup label="Built-in Reference Presets">`);
    state.presets.forEach((p) => {
      opts.push(`<option value="preset:${escAttr(p.id)}">${escAttr(p.name)} (${escAttr(p.id)})</option>`);
    });
    opts.push(`</optgroup>`);
  }
  opts.push(`<option value="custom">Custom YAML / KiCad / SPICE Source…</option>`);
  sel.innerHTML = opts.join("");
  if ([...sel.options].some((o) => o.value === prev)) {
    sel.value = prev;
  } else {
    sel.value = "baseline";
  }
}

function renderEcoModalChangesList() {
  const list = el("eco-modal-changes");
  const rep = ecoDiffModalState.lastReport;
  if (!list || !rep) return;
  const all = rep.eco?.changes || [];
  const rows = ecoDiffModalState.filter === "all" ? all : all.filter((c) => c.domain === ecoDiffModalState.filter);
  if (!rows.length) {
    list.innerHTML = `<div class="mono-box" style="margin:0;opacity:.75">No structural changes in this filter scope.</div>`;
    return;
  }
  list.innerHTML = rows
    .map((c) => {
      const sym = c.kind === "added" ? "+" : c.kind === "removed" ? "-" : "~";
      const clickable = c.domain === "component" || c.domain === "net" ? `data-eco-target="${escAttr(c.target)}" data-eco-domain="${escAttr(c.domain)}" style="cursor:pointer"` : "";
      return `<div class="drc-row ${escAttr(c.kind)}" ${clickable}><span class="drc-code">${sym} ${escAttr(c.target)}</span><span><span style="opacity:.65;margin-right:6px">[${escAttr(c.domain)}]</span>${escAttr(c.detail)}</span></div>`;
    })
    .join("");
  list.querySelectorAll("[data-eco-target]").forEach((row) => {
    row.addEventListener("click", () => {
      const target = row.dataset.ecoTarget;
      const domain = row.dataset.ecoDomain;
      if (domain === "component" && state.circuit?.components?.some((c) => c.id === target)) {
        closeEcoDiffModal();
        openComponentDso(target);
        setWhisper(`Focused ECO component ${target}`);
      } else if (domain === "net" && state.circuit?.nets?.some((n) => n.name === target)) {
        closeEcoDiffModal();
        setCrossProbedNet(target);
        setWhisper(`Highlighted ECO net ${target}`);
      }
    });
  });
}

function runEcoDiffModalCompare() {
  if (!state.engine) return;
  const selVal = el("eco-compare-target")?.value || "baseline";
  let kind = "baseline";
  let value = "";
  if (selVal.startsWith("preset:")) {
    kind = "preset";
    value = selVal.slice("preset:".length);
  } else if (selVal.startsWith("snap:")) {
    const idx = parseInt(selVal.slice("snap:".length), 10);
    const entry = typeof getActiveCircuitEntry === "function" ? getActiveCircuitEntry() : null;
    const snap = entry?.snapshots?.[idx];
    if (!snap?.yaml) {
      setWhisper("Selected snapshot has no stored YAML source");
      return;
    }
    kind = "source";
    value = snap.yaml;
  } else if (selVal === "custom") {
    kind = "source";
    value = el("eco-custom-src")?.value || "";
    if (!value.trim()) {
      setWhisper("Paste baseline YAML, KiCad, or SPICE source to compare");
      return;
    }
  }

  let report = null;
  try {
    if (typeof state.engine.diff_current_against_json === "function") {
      report = JSON.parse(state.engine.diff_current_against_json(kind, value));
    } else if (typeof state.engine.get_full_eco_diff_json === "function") {
      report = JSON.parse(state.engine.get_full_eco_diff_json());
    } else {
      const eco = JSON.parse(state.engine.get_eco_diff_json());
      report = {
        base: { id: "baseline", name: "ECO Baseline", source_sha256: "0".repeat(64), sim_semantic_sha256: "0".repeat(64), drc_errors: 0 },
        head: { id: state.circuit?.id || "active", name: state.circuit?.name || "Active", source_sha256: "0".repeat(64), sim_semantic_sha256: "0".repeat(64), drc_errors: 0 },
        impact_class: eco.total_changes === 0 ? "IDENTICAL" : "ELECTRICAL_CHANGE",
        source_changed: eco.total_changes > 0,
        sim_semantic_changed: eco.total_changes > 0,
        drc_error_delta: 0,
        eco,
        markdown: `## OpenCircuit Hardware ECO Diff\n\n- Changes: ${eco.total_changes}\n`,
      };
    }
  } catch (err) {
    setWhisper(`ECO Diff failed: ${err}`);
    return;
  }

  ecoDiffModalState.lastReport = report;
  const badge = el("eco-impact-badge");
  if (badge) {
    badge.textContent = report.impact_class;
    if (report.impact_class === "IDENTICAL") {
      badge.style.background = "rgba(16,185,129,0.16)";
      badge.style.color = "#10b981";
    } else if (report.impact_class === "LAYOUT_OR_METADATA_ONLY") {
      badge.style.background = "rgba(6,182,212,0.16)";
      badge.style.color = "#0891b2";
    } else {
      badge.style.background = "rgba(245,158,11,0.18)";
      badge.style.color = "#d97706";
    }
  }

  const hashStrip = el("eco-hash-strip");
  if (hashStrip) {
    const bSrc = (report.base?.source_sha256 || "").slice(0, 14);
    const hSrc = (report.head?.source_sha256 || "").slice(0, 14);
    const bSim = (report.base?.sim_semantic_sha256 || "").slice(0, 14);
    const hSim = (report.head?.sim_semantic_sha256 || "").slice(0, 14);
    hashStrip.innerHTML = `
      <div><strong>Base</strong>: ${escAttr(report.base?.name || report.base?.id || "—")} · <code>src:${bSrc}</code></div>
      <div><strong>Head</strong>: ${escAttr(report.head?.name || report.head?.id || "—")} · <code>src:${hSrc}</code></div>
      <div><strong>sim_semantic_sha256</strong>: <code>${bSim}</code> → <code>${hSim}</code> ${report.sim_semantic_changed ? '<span style="color:#d97706">(CHANGED)</span>' : '<span style="color:#10b981">(INVARIANT ✓)</span>'}</div>
    `;
  }

  const kpiStrip = el("eco-kpi-strip");
  const eco = report.eco || {};
  if (kpiStrip) {
    const cards = [
      ["Parts Δ", `+${eco.components_added || 0} / ~${eco.components_modified || 0} / -${eco.components_removed || 0}`],
      ["Net Changes", String(eco.nets_changed || 0)],
      ["Copper Δ", `${(eco.copper_delta_mm || 0) >= 0 ? "+" : ""}${(eco.copper_delta_mm || 0).toFixed(1)} mm`],
      ["Vias Δ", `${(eco.via_delta || 0) >= 0 ? "+" : ""}${eco.via_delta || 0}`],
      ["BOM Δ", `${(eco.bom_cost_delta_usd || 0) >= 0 ? "+" : ""}$${(eco.bom_cost_delta_usd || 0).toFixed(2)}`],
      ["DRC Errors", `${report.base?.drc_errors ?? 0} → ${report.head?.drc_errors ?? 0} (${(report.drc_error_delta || 0) >= 0 ? "+" : ""}${report.drc_error_delta || 0})`],
    ];
    kpiStrip.innerHTML = cards
      .map(
        ([k, v]) => `<div class="mcp-card" style="padding:8px 10px"><div class="muted-xs mono">${k}</div><div class="mono" style="font-weight:700;font-size:12px;margin-top:2px">${v}</div></div>`,
      )
      .join("");
  }

  const md = report.markdown || "";
  if (el("eco-md-pre")) el("eco-md-pre").textContent = md;
  if (el("eco-md-bytes")) el("eco-md-bytes").textContent = `${md.length} B`;
  renderEcoModalChangesList();
}

function openEcoDiffModal() {
  const modal = el("eco-diff-modal");
  if (!modal || !state.engine) return;
  populateEcoCompareTargetOptions();
  el("eco-custom-src-wrap")?.classList.toggle("hidden", (el("eco-compare-target")?.value || "baseline") !== "custom");
  runEcoDiffModalCompare();
  modal.classList.remove("hidden");
  setWhisper("Opened Hardware ECO Diff & Revision Compare");
}

function closeEcoDiffModal() {
  el("eco-diff-modal")?.classList.add("hidden");
}

// ============================================================================
// ALTIUM BOARD MECHANICS (KEEPOUTS & MOUNTING HOLES) & LIVE BIDIRECTIONAL MCP SYNC
// ============================================================================

function addBoardCornerMountingHolesUi(metric = "M3") {
  if (!state.engine) return;
  state.circuit = JSON.parse(state.engine.add_corner_mounting_holes_json(metric));
  el("yaml-editor").value = state.engine.export_yaml();
  syncHistoryButtons();
  refreshEngineeringReports();
  renderBoardMechanicsList();
  renderSchematicSvg();
  scheduleLiveMcpPush("add_mounting_holes");
  setWhisper(`Added 4× ${metric} plated corner mounting holes (ENIG rings + DFM-302 check)`);
}

function addBoardKeepoutZoneUi(kind = "rf_antenna") {
  if (!state.engine || !state.circuit) return;
  const bw = state.circuit.board.width_mm || 92;
  const bh = state.circuit.board.height_mm || 64;
  const existing = (state.circuit.board.keepouts || []).length;
  const isCu = kind === "copper_keepout";
  const x = isCu ? -bw * 0.5 + 13 + (existing % 3) * 4 : bw * 0.5 - 12 - (existing % 3) * 4;
  const y = isCu ? bh * 0.5 - 9.5 : -bh * 0.5 + 8.5 + (existing % 2) * 12;
  const w = isCu ? 15 : 17;
  const h = isCu ? 10 : 11;
  const label = isCu ? "HV Copper Keepout" : "2.4GHz RF Antenna";
  state.circuit = JSON.parse(state.engine.add_keepout_zone_json(kind, label, x, y, w, h));
  el("yaml-editor").value = state.engine.export_yaml();
  syncHistoryButtons();
  refreshEngineeringReports();
  renderBoardMechanicsList();
  renderSchematicSvg();
  scheduleLiveMcpPush("add_keepout_zone");
  setWhisper(`Added ${label} (${w}×${h}mm) — checking DRC-301 exclusions`);
}

function renderBoardMechanicsList() {
  const list = el("board-mechanics-list");
  const badge = el("mech-count-badge");
  const clearBtn = el("btn-mech-clear");
  if (!list || !state.circuit) return;
  const keepouts = state.circuit.board.keepouts || [];
  const holes = state.circuit.board.mounting_holes || [];
  const total = keepouts.length + holes.length;
  if (badge) badge.textContent = `${total} ${total === 1 ? "item" : "items"}`;
  if (clearBtn) clearBtn.classList.toggle("hidden", total === 0);

  if (total === 0) {
    list.innerHTML = `<div class="muted-xs" style="padding:2px 0">No explicit keepout zones or mounting holes.</div>`;
    return;
  }

  let html = "";
  for (const kz of keepouts) {
    const isCu = kz.kind === "copper_keepout";
    const tagCls = isCu ? "cu" : "rf";
    const tagTxt = isCu ? "CU KO" : kz.kind === "courtyard_keepout" ? "CY KO" : "RF KO";
    html += `<div class="mech-row">
      <div class="mech-row-left">
        <span class="mech-tag ${tagCls}">${tagTxt}</span>
        <span>${escapeHtml(kz.id)} · ${kz.width_mm.toFixed(0)}×${kz.height_mm.toFixed(0)}mm @ (${kz.center_mm.x.toFixed(0)},${kz.center_mm.y.toFixed(0)})</span>
      </div>
      <button class="mech-del-btn" data-del-ko="${escapeHtml(kz.id)}" title="Remove ${escapeHtml(kz.id)}">×</button>
    </div>`;
  }
  if (holes.length > 0) {
    const d = holes[0].drill_mm?.toFixed(1) || "3.2";
    const p = holes[0].pad_mm?.toFixed(1) || "6.2";
    html += `<div class="mech-row">
      <div class="mech-row-left">
        <span class="mech-tag mh">PTH ×${holes.length}</span>
        <span>Ø${d}mm drill / Ø${p}mm ENIG (${holes.map((h) => h.id).join(", ")})</span>
      </div>
      <button class="mech-del-btn" data-del-all-mh="1" title="Remove Mounting Holes">×</button>
    </div>`;
  }
  list.innerHTML = html;

  for (const btn of list.querySelectorAll("[data-del-ko]")) {
    btn.onclick = () => {
      const id = btn.dataset.delKo;
      state.circuit = JSON.parse(state.engine.remove_keepout_zone_json(id));
      el("yaml-editor").value = state.engine.export_yaml();
      refreshEngineeringReports();
      renderBoardMechanicsList();
      renderSchematicSvg();
      scheduleLiveMcpPush("remove_keepout_zone");
      setWhisper(`Removed keepout ${id}`);
    };
  }
  const delMh = list.querySelector("[data-del-all-mh]");
  if (delMh) {
    delMh.onclick = () => {
      for (const h of [...(state.circuit.board.mounting_holes || [])]) {
        state.circuit = JSON.parse(state.engine.remove_mounting_hole_json(h.id));
      }
      el("yaml-editor").value = state.engine.export_yaml();
      refreshEngineeringReports();
      renderBoardMechanicsList();
      renderSchematicSvg();
      scheduleLiveMcpPush("remove_mounting_holes");
      setWhisper("Removed mounting holes");
    };
  }
}

function appendMcpSyncLog(line) {
  const ts = new Date().toLocaleTimeString([], { hour12: false, hour: "2-digit", minute: "2-digit", second: "2-digit" });
  state.mcpSyncLog.unshift(`[${ts}] ${line}`);
  if (state.mcpSyncLog.length > 18) state.mcpSyncLog.pop();
  const box = el("mcp-live-log");
  if (box) box.textContent = state.mcpSyncLog.join("\n");
}

function updateMcpSyncButtonsUi() {
  const btn = el("btn-mcp-live-sync");
  const dot = el("mcp-sync-dot");
  const lbl = el("mcp-pill-label");
  if (btn) {
    btn.classList.toggle("active", state.mcpLiveSync);
    btn.textContent = state.mcpLiveSync ? "Live Sync: ON" : "Live Sync: OFF";
  }
  if (dot) dot.classList.toggle("active", state.mcpLiveSync);
  if (lbl) lbl.textContent = state.mcpLiveSync ? "MCP · LIVE" : "MCP";
}

function toggleMcpLiveSync(forceOn = null) {
  const next = forceOn === null ? !state.mcpLiveSync : Boolean(forceOn);
  if (state.mcpEventSource) {
    state.mcpEventSource.close();
    state.mcpEventSource = null;
  }
  state.mcpLiveSync = next;
  updateMcpSyncButtonsUi();

  if (!next) {
    appendMcpSyncLog("Disconnected from :8080 Live Sync SSE stream");
    setWhisper("MCP Live Sync paused");
    return;
  }

  const url = `http://127.0.0.1:8080/collab/stream?room=studio-live&client_id=${encodeURIComponent(state.mcpClientId)}`;
  appendMcpSyncLog("Connecting to :8080/collab/stream?room=studio-live …");
  try {
    const es = new EventSource(url);
    state.mcpEventSource = es;
    es.onopen = () => {
      appendMcpSyncLog("Connected · listening for AI agent MCP edits in real time");
      setWhisper("Live MCP ↔ 3D Studio Sync active (:8080)");
    };
    es.onmessage = (evt) => {
      if (!evt.data) return;
      try {
        const msg = JSON.parse(evt.data);
        if (msg.event_type === "connected") {
          appendMcpSyncLog(`Room studio-live joined (${msg.peers || 1} peer(s))`);
          return;
        }
        if (msg.client_id && msg.client_id === state.mcpClientId) return;
        if (msg.yaml_src && (msg.event_type === "mcp_sync" || msg.event_type === "sync")) {
          applyRemoteMcpYaml(msg.yaml_src, msg.user_name || "MCP Agent", msg.tool_name || msg.event_type);
        }
      } catch (err) {
        appendMcpSyncLog(`SSE parse notice: ${err}`);
      }
    };
    es.onerror = () => {
      appendMcpSyncLog("Waiting for Connect-Go Gateway (:8080) — run `task up:web`");
    };
  } catch (err) {
    state.mcpLiveSync = false;
    updateMcpSyncButtonsUi();
    appendMcpSyncLog(`SSE unavailable: ${err}`);
  }
}

function applyRemoteMcpYaml(yamlSrc, actor = "MCP Agent", toolName = "mcp_sync") {
  if (!state.engine || !yamlSrc) return;
  try {
    state.mcpApplyingRemote = true;
    const res = JSON.parse(state.engine.apply_synced_yaml_json(yamlSrc));
    state.circuit = res.circuit;
    el("circuit-title").textContent = state.circuit.name;
    el("yaml-editor").value = state.engine.export_yaml();
    el("yaml-status").textContent = "Synced (MCP)";
    syncBoardPlatformUi();
    syncHistoryButtons();
    refreshEngineeringReports();
    renderOutliner();
    renderNetTree();
    renderSwitchBench();
    renderSpatialProbesList();
    renderBoardMechanicsList();
    renderSchematicSvg();
    if (state.activeToolTab === "perf") refreshPerformanceLab();
    appendMcpSyncLog(`← ${actor} · ${toolName} (${state.circuit.components.length} parts, ${state.circuit.board.keepouts?.length || 0} KO, ${state.circuit.board.mounting_holes?.length || 0} MH)`);
    setWhisper(`Live MCP Sync: ${actor} executed ${toolName}`);
  } catch (err) {
    appendMcpSyncLog(`Failed applying synced YAML: ${err}`);
  } finally {
    state.mcpApplyingRemote = false;
  }
}

function scheduleLiveMcpPush(reason = "studio_edit") {
  if (!state.mcpLiveSync || state.mcpApplyingRemote) return;
  clearTimeout(state.mcpPushTimer);
  state.mcpPushTimer = setTimeout(() => {
    pushStudioBoardToMcp(reason);
  }, 450);
}

async function pushStudioBoardToMcp(reason = "studio_sync") {
  if (!state.engine) return;
  const yaml = state.engine.export_yaml();
  try {
    const r = await fetch("http://127.0.0.1:8080/api/v1/mcp/tools/compile_yaml_circuit", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        "X-OpenCircuit-Source": state.mcpClientId,
      },
      body: JSON.stringify({ yaml_source: yaml }),
      signal: AbortSignal.timeout(3000),
    });
    if (r.ok) {
      appendMcpSyncLog(`→ Studio pushed board YAML to MCP gateway (${reason})`);
      if (reason === "manual_push") setWhisper("Pushed active 3D Studio PCB into MCP agent workspace");
    } else {
      appendMcpSyncLog(`Push returned HTTP ${r.status}`);
    }
  } catch (err) {
    appendMcpSyncLog(`Gateway :8080 unreachable for push (${err.message || err})`);
  }
}

function installBrowserLifecycleGuards() {
  // Automatically suspend the 60Hz WebGPU/WASM loop when the browser tab is hidden
  document.addEventListener("visibilitychange", () => {
    state.pageHidden = document.hidden;
    if (document.hidden) {
      if (state.rafId) {
        cancelAnimationFrame(state.rafId);
        state.rafId = 0;
      }
      state.lastRafTs = 0;
    } else if (!state.rafId && state.engine) {
      state.rafId = requestAnimationFrame(loop);
    }
  });

  // Deterministic teardown on navigation / reload so WebGPU surfaces, SSE sockets,
  // ResizeObservers, timers, and WASM linear memory never leak across page transitions.
  const disposeAll = () => {
    if (state.rafId) {
      cancelAnimationFrame(state.rafId);
      state.rafId = 0;
    }
    clearTimeout(state.mcpPushTimer);
    if (state.mcpEventSource) {
      state.mcpEventSource.close();
      state.mcpEventSource = null;
    }
    if (state.collabSource) {
      state.collabSource.close();
      state.collabSource = null;
    }
    if (state.viewportRO) {
      state.viewportRO.disconnect();
      state.viewportRO = null;
    }
    disconnectScopeObservers();
    state.compHistory.clear();
    state.netHistory.clear();
    state.labelPool.clear();
    if (state.engine && typeof state.engine.free === "function") {
      try {
        state.engine.free();
      } catch {}
      state.engine = null;
    }
  };
  window.addEventListener("pagehide", disposeAll, { once: true });
}

// Automated Browser Memory-Leak, DOM Churn & Frame-Budget Soak Profiler
// Runnable from #btn-perf-leak OR programmatically via window.__opencircuitProfile()
async function runBrowserLeakAndPerfAudit(soakFrames = 75) {
  if (!state.engine) return null;
  const origPreset = state.activePresetId || "mosfet_led_driver";
  const origView = state.activeView || "3d";
  const btn = el("btn-perf-leak");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "Auditing…";
  }

  const snapMem = () => {
    const bm = state.engine?.get_browser_memory_stats_json
      ? JSON.parse(state.engine.get_browser_memory_stats_json())
      : {};
    const pm = performance.memory;
    return {
      domNodes: document.getElementsByTagName("*").length,
      jsHeapBytes: pm ? pm.usedJSHeapSize : null,
      wasmBytes: bm.wasm_linear_memory_bytes || 0,
      gpuAllocs: bm.gpu_buffer_allocs || 0,
      vbCapBytes: bm.vertex_buffer_cap_bytes || 0,
      ibCapBytes: bm.index_buffer_cap_bytes || 0,
      fastPatches: bm.fast_telemetry_patches || 0,
      fullRebuilds: bm.full_mesh_rebuilds || 0,
    };
  };

  const waitFrames = (n) =>
    new Promise((resolve) => {
      let count = 0;
      const step = () => {
        if (++count >= n) resolve();
        else requestAnimationFrame(step);
      };
      requestAnimationFrame(step);
    });

  try {
    const clickView = (v) => document.querySelector(`#view-tab-group .view-btn[data-view="${v}"]`)?.click();
    const runOneStressCycle = async () => {
      const cyclePresets = ["rlc_opamp_filter", "breadboard_logic_lab", origPreset];
      for (const pid of cyclePresets) {
        if (state.presets.some((p) => p.id === pid)) {
          loadPresetById(pid);
          await waitFrames(6);
        }
      }
      clickView("split");
      await waitFrames(10);
      const firstComp = state.circuit?.components?.[0]?.id;
      if (firstComp) {
        openComponentDso(firstComp);
        await waitFrames(8);
        closeComponentDso(true);
      }
      clickView(origView);
      await waitFrames(8);
    };

    // 1. Prime lazy panels once (first-open DSO hydration), then snapshot baseline
    await runOneStressCycle();
    const before = snapMem();

    // 2. Run a full repeat stress cycle — true leak check requires delta == 0 across repeated cycles!
    await runOneStressCycle();
    state.engine?.fit_to_board();

    // 3. Measure steady-state soak window (ZERO mesh rebuilds, ZERO GPU allocs, ZERO DOM leak!)
    const steadyStart = snapMem();
    state.jsFrameCount = 0;
    state.jsFrameIdx = 0;
    state.rafDeltaCount = 0;
    state.rafDeltaIdx = 0;
    await waitFrames(soakFrames);
    const after = snapMem();

    const perfSnap = JSON.parse(state.engine.get_perf_telemetry_json());
    const domDeltaCycle = after.domNodes - before.domNodes;
    const domDeltaSteady = after.domNodes - steadyStart.domNodes;
    const gpuAllocsSteady = after.gpuAllocs - steadyStart.gpuAllocs;
    const fullRebuildsSteady = after.fullRebuilds - steadyStart.fullRebuilds;
    const fastPatchesSteady = after.fastPatches - steadyStart.fastPatches;
    const wasmDeltaKb = Math.round((after.wasmBytes - steadyStart.wasmBytes) / 1024);
    const jsHeapDeltaKb =
      after.jsHeapBytes !== null && steadyStart.jsHeapBytes !== null
        ? Math.round((after.jsHeapBytes - steadyStart.jsHeapBytes) / 1024)
        : null;
    const jsP50 = Number(ringPercentile(state.jsFrameRing, state.jsFrameCount, 0.5).toFixed(2));
    const jsP95 = Number(ringPercentile(state.jsFrameRing, state.jsFrameCount, 0.95).toFixed(2));
    const rafP50 = Number(ringPercentile(state.rafDeltaRing, state.rafDeltaCount, 0.5).toFixed(2));
    const rafP95 = Number(ringPercentile(state.rafDeltaRing, state.rafDeltaCount, 0.95).toFixed(2));

    const healthy =
      Math.abs(domDeltaSteady) <= 2 &&
      Math.abs(domDeltaCycle) <= 12 &&
      gpuAllocsSteady === 0 &&
      fullRebuildsSteady === 0 &&
      wasmDeltaKb === 0 &&
      jsP95 < 8.0;

    const report = {
      verdict: healthy ? "PASS" : "WARN",
      fps: Math.round(perfSnap.fps || 60),
      rafP50Ms: rafP50,
      rafP95Ms: rafP95,
      jsP50Ms: jsP50,
      jsP95Ms: jsP95,
      wasmGpuP50Ms: Number(perfSnap.p50_ms.toFixed(2)),
      wasmGpuP95Ms: Number(perfSnap.p95_ms.toFixed(2)),
      domNodesAfter: after.domNodes,
      domDeltaCycle,
      domDeltaSteady,
      wasmLinearMb: Number((after.wasmBytes / (1024 * 1024)).toFixed(2)),
      wasmDeltaSteadyKb: wasmDeltaKb,
      jsHeapMb: after.jsHeapBytes !== null ? Number((after.jsHeapBytes / (1024 * 1024)).toFixed(2)) : null,
      jsHeapDeltaSteadyKb: jsHeapDeltaKb,
      gpuAllocsSteady,
      fullRebuildsSteady,
      fastPatchesSteady,
      gpuBufferCapKb: Math.round((after.vbCapBytes + after.ibCapBytes) / 1024),
    };

    state.perfLeakSummary =
      `${report.verdict} · DOM Δ${domDeltaSteady >= 0 ? "+" : ""}${domDeltaSteady} (cycle ${domDeltaCycle >= 0 ? "+" : ""}${domDeltaCycle}) · GPU alloc Δ${gpuAllocsSteady} · WASM Δ${wasmDeltaKb}KB · JS P95 ${jsP95}ms`;
    if (state.perfOpen) renderPerfHud();
    setWhisper(`Browser Leak & Perf Audit: ${report.verdict} (JS P95 ${jsP95}ms · DOM Δ${domDeltaSteady} · GPU Δ${gpuAllocsSteady})`);
    return report;
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "Leak Check";
    }
  }
}

window.__opencircuitProfile = runBrowserLeakAndPerfAudit;

boot();

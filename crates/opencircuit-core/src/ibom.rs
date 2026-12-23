//! Standalone Interactive HTML BOM (iBOM) Exporter for SMT / THT Bench Assembly & QA Inspection.
//! Emits a single, deterministic, 100% offline self-contained `.ibom.html` file with:
//! - Grouped BOM checklist (Qty, RefDes, Value, MPN, Footprint, LCSC) with `localStorage` Placed state
//! - Interactive SVG PCB map (outline, traces, pads, Pin-1 dots, connectors, testpoints, mounting holes)
//! - Bidirectional BOM-row <-> PCB-footprint cross-highlighting, search filter, Top/Bottom mirror & Dark/Light mode
//! - RFC-8785 cryptographic provenance header (`source_sha256` & `sim_semantic_sha256`).

use crate::canonical::build_canonical_snapshot;
use crate::export::generate_bom;
use crate::layout::component_courtyard_half;
use crate::model::*;
use serde::Serialize;

#[derive(Serialize)]
struct IbomPart {
    id: String,
    label: String,
    part_number: String,
    footprint: String,
    x: f64,
    y: f64,
    rot: f64,
    hx: f64,
    hy: f64,
    dnp: bool,
    pins: Vec<(String, String, f64, f64)>,
}

#[derive(Serialize)]
struct IbomTrace {
    layer: &'static str,
    width: f64,
    pts: Vec<[f64; 2]>,
}

#[derive(Serialize)]
struct IbomConnector {
    id: String,
    label: String,
    x: f64,
    y: f64,
    rot: f64,
    pins: usize,
    pitch: f64,
}

#[derive(Serialize)]
struct IbomTestpoint {
    id: String,
    net: String,
    x: f64,
    y: f64,
    d: f64,
}

#[derive(Serialize)]
struct IbomHole {
    id: String,
    x: f64,
    y: f64,
    drill: f64,
    pad: f64,
}

#[derive(Serialize)]
struct IbomRow {
    qty: usize,
    refs: Vec<String>,
    part_number: String,
    value: String,
    footprint: String,
    lcsc: String,
    digikey: String,
}

#[derive(Serialize)]
struct IbomPayload {
    id: String,
    name: String,
    source_sha256: String,
    sim_semantic_sha256: String,
    width_mm: f64,
    height_mm: f64,
    layers: u32,
    outline: Vec<[f64; 2]>,
    parts: Vec<IbomPart>,
    traces: Vec<IbomTrace>,
    connectors: Vec<IbomConnector>,
    testpoints: Vec<IbomTestpoint>,
    holes: Vec<IbomHole>,
    rows: Vec<IbomRow>,
}

fn is_dnp_part(comp: &Component) -> bool {
    comp.metadata
        .get("dnp")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Generates a deterministic, offline, self-contained Interactive HTML BOM (`.ibom.html`)
/// for bench hand-soldering, prototype kitting, and optical assembly inspection.
pub fn export_interactive_bom_html(circuit: &Circuit) -> String {
    let snap = build_canonical_snapshot(circuit);
    export_interactive_bom_html_with_snapshot(circuit, &snap)
}

pub(crate) fn export_interactive_bom_html_with_snapshot(
    circuit: &Circuit,
    snap: &crate::canonical::CanonicalDesignSnapshot,
) -> String {
    let bom = generate_bom(circuit);

    let parts: Vec<IbomPart> = circuit
        .components
        .iter()
        .map(|c| {
            let (hx, hy) = component_courtyard_half(c);
            let pins = c
                .pins
                .iter()
                .map(|p| {
                    let wp = p.local_position_mm.rotate_deg(c.rotation_deg).add(c.position_mm);
                    (p.name.clone(), p.net_name.clone(), wp.x, wp.y)
                })
                .collect();
            IbomPart {
                id: c.id.clone(),
                label: c.label.clone(),
                part_number: c.part_number.clone(),
                footprint: format!("{:?}", c.footprint),
                x: c.position_mm.x,
                y: c.position_mm.y,
                rot: c.rotation_deg,
                hx,
                hy,
                dnp: is_dnp_part(c),
                pins,
            }
        })
        .collect();

    let traces: Vec<IbomTrace> = circuit
        .traces
        .iter()
        .map(|t| IbomTrace {
            layer: match t.layer {
                CopperLayer::Top => "top",
                CopperLayer::Inner1 => "inner1",
                CopperLayer::Inner2 => "inner2",
                CopperLayer::Bottom => "bottom",
            },
            width: t.width_mm,
            pts: t.points_mm.iter().map(|p| [p.x, p.y]).collect(),
        })
        .collect();

    let connectors: Vec<IbomConnector> = circuit
        .connectors
        .iter()
        .map(|c| IbomConnector {
            id: c.id.clone(),
            label: c.label.clone(),
            x: c.position_mm.x,
            y: c.position_mm.y,
            rot: c.rotation_deg,
            pins: c.pins.len().max(2),
            pitch: c.family.pitch_mm(),
        })
        .collect();

    let testpoints: Vec<IbomTestpoint> = circuit
        .board
        .testpoints
        .iter()
        .map(|t| IbomTestpoint {
            id: t.id.clone(),
            net: t.net.clone(),
            x: t.position_mm.x,
            y: t.position_mm.y,
            d: t.diameter_mm,
        })
        .collect();

    let holes: Vec<IbomHole> = circuit
        .board
        .mounting_holes
        .iter()
        .map(|h| IbomHole {
            id: h.id.clone(),
            x: h.position_mm.x,
            y: h.position_mm.y,
            drill: h.drill_mm,
            pad: h.pad_mm,
        })
        .collect();

    let rows: Vec<IbomRow> = bom
        .lines
        .into_iter()
        .map(|l| IbomRow {
            qty: l.quantity,
            refs: l.designators,
            part_number: l.part_number,
            value: l.value,
            footprint: l.footprint,
            lcsc: l.lcsc_part,
            digikey: l.digikey_part,
        })
        .collect();

    let payload = IbomPayload {
        id: circuit.id.clone(),
        name: circuit.name.clone(),
        source_sha256: snap.source_sha256.clone(),
        sim_semantic_sha256: snap.sim_semantic_sha256.clone(),
        width_mm: circuit.board.width_mm,
        height_mm: circuit.board.height_mm,
        layers: circuit.board.layer_count,
        outline: circuit.board.outline.clone(),
        parts,
        traces,
        connectors,
        testpoints,
        holes,
        rows,
    };

    // Safe inline JSON script embedding (escape `</` to prevent premature `</script>`)
    let json_data = serde_json::to_string(&payload)
        .unwrap_or_else(|_| "{}".to_string())
        .replace("</", "<\\/");
    let title = html_escape(&circuit.name);
    let sha_short = &snap.source_sha256[..12.min(snap.source_sha256.len())];

    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>{title}: OpenCircuit Interactive BOM</title>
<style>
/* The OpenCircuit look, with system fonts so the file stays small and works offline. */
:root{{--bg:#060607;--panel:#131315;--low:#0f0f11;--well:#08080a;--border:#2b2b30;--edge:#5b5b63;--fg:#f4f3ef;--muted:#9a9aa2;--accent:#f4f3ef;--on:#0b0b0c;--ok:#7fd1ae;--dnp:#ff6b57;--pcb:#131315;--hover:#1e1e21;--copper:#f5a06a;--brass:#d8b657;--verdigris:#7fd1ae;--cobalt:#7fa6f5}}
body.light{{--bg:#ffffff;--panel:#ffffff;--low:#ffffff;--well:#f3f3f1;--border:#d6d6d2;--edge:#8d8d88;--fg:#0b0b0c;--muted:#66666c;--accent:#0b0b0c;--on:#ffffff;--ok:#12684a;--dnp:#b3261e;--pcb:#f3f3f1;--hover:#e9e9e6;--copper:#a04a12;--brass:#7a5c00;--verdigris:#12684a;--cobalt:#2450b0}}
*{{box-sizing:border-box}}
body{{margin:0;font:13px/1.45 "Hubot Sans","Mona Sans",ui-sans-serif,-apple-system,"Segoe UI",sans-serif;background:var(--bg);color:var(--fg);height:100vh;display:flex;flex-direction:column;overflow:hidden}}
.mono{{font-family:"Martian Mono",ui-monospace,"SF Mono",Menlo,Consolas,monospace;font-variant-numeric:tabular-nums}}
:focus-visible{{outline:2px solid var(--fg);outline-offset:-2px}}
header{{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:10px 14px;flex-wrap:wrap}}
.brand{{display:flex;align-items:center;gap:12px}}
.brand svg{{width:24px;height:22px;flex:none}}
h1{{margin:0;font-size:16px;font-weight:650;letter-spacing:-.01em}}
.sub{{font-size:11px;color:var(--muted)}}
.controls{{display:flex;align-items:center;gap:6px;flex-wrap:wrap}}
input[type=search]{{background:var(--well);color:var(--fg);border:1px solid var(--border);padding:0 10px;height:32px;font:inherit;width:220px}}
input[type=checkbox]{{width:16px;height:16px;margin:0;accent-color:var(--fg)}}
button{{background:var(--hover);color:var(--fg);border:0;box-shadow:inset 0 1px rgb(255 255 255/.08);height:32px;padding:0 12px;font:inherit;cursor:pointer}}
button:hover{{background:var(--border)}}
button.active{{background:var(--fg);color:var(--on)}}
.prog-wrap{{display:flex;align-items:center;gap:10px;font-size:12px;margin-left:8px}}
.prog-bar{{width:120px;height:6px;background:var(--well);box-shadow:inset 0 0 0 1px var(--border);overflow:hidden}}
.prog-fill{{height:100%;background:var(--fg);width:0%;transition:width .15s}}
main{{flex:1;display:grid;grid-template-columns:minmax(380px,46%) 1fr;gap:4px;padding:0 4px 4px;min-height:0}}
.bom-pane,.map-pane{{background:linear-gradient(var(--panel),var(--low));border:1px solid var(--border);clip-path:polygon(12px 0,100% 0,100% 100%,0 100%,0 12px);min-height:0}}
.bom-pane{{overflow:auto}}
table{{width:100%;border-collapse:collapse;font-size:12px}}
thead th{{position:sticky;top:0;background:var(--panel);border-bottom:1px solid var(--border);text-align:left;padding:10px 8px;font-weight:600;color:var(--muted);z-index:2}}
th:first-child,td:first-child{{padding-left:16px}}
tbody tr{{cursor:pointer}}
tbody tr:hover{{background:var(--hover)}}
tbody tr.selected{{background:var(--hover);box-shadow:inset 3px 0 var(--fg)}}
tbody tr.placed{{color:var(--muted)}}
td{{padding:6px 8px;vertical-align:middle}}
.map-pane{{position:relative;display:flex;flex-direction:column}}
#pcb-svg{{flex:1;width:100%;height:100%;cursor:grab;user-select:none;min-height:0}}
#detail-bar{{padding:9px 14px;border-top:1px solid var(--border);font-size:11px;display:flex;justify-content:space-between;gap:12px;color:var(--muted)}}
.comp-box{{transition:fill .1s,stroke .1s}}
.comp-box.hl{{stroke:var(--fg)!important;stroke-width:.9!important;fill:var(--copper)!important;fill-opacity:.55}}
.comp-box.done{{stroke:var(--ok)!important;fill:var(--ok)!important;fill-opacity:.2}}
@media(max-width:820px){{body{{height:auto;min-height:100vh;overflow:auto}}main{{grid-template-columns:minmax(0,1fr)}}.map-pane{{order:-1;height:56vh}}.bom-pane{{overflow-x:auto}}}}
</style>
</head>
<body>
<header>
  <div class="brand">
    <svg viewBox="3 4 60 56" aria-hidden="true"><path fill="currentColor" d="M58 24.5V21.2L42.8 6H21.2L6 21.2v21.6L21.2 58h21.6L58 42.8v-3.3h-8L39.5 50h-15L14 39.5v-15L24.5 14h15L50 24.5z"/><circle fill="currentColor" cx="54" cy="32" r="5.6"/></svg>
    <div>
      <h1>{title}</h1>
      <div class="sub mono" id="hdr-sub">RFC-8785 source_sha256: {sha_short}…</div>
    </div>
  </div>
  <div class="controls">
    <input id="q" type="search" aria-label="Find a part" placeholder="Find a part"/>
    <button id="btn-flip">Other side</button>
    <button id="btn-theme">Black on white</button>
    <button id="btn-fit">Fit</button>
    <div class="prog-wrap mono">
      <div class="prog-bar"><div class="prog-fill" id="prog-fill"></div></div>
      <span id="prog-txt">0 / 0</span>
    </div>
  </div>
</header>
<main>
  <section class="bom-pane">
    <table>
      <thead><tr><th style="width:28px" aria-label="Placed"></th><th style="width:34px">Qty</th><th>Parts</th><th>Value</th><th>Part number</th><th>Package</th><th>LCSC</th></tr></thead>
      <tbody id="bom-body"></tbody>
    </table>
  </section>
  <section class="map-pane">
    <svg id="pcb-svg"></svg>
    <div id="detail-bar" class="mono">
      <span id="sel-info">Pick a row or a part to see where it goes. Space marks it as placed.</span>
      <span id="hash-info"></span>
    </div>
  </section>
</main>
<script>
const DATA = {json_data};
const STORE_KEY = "oc_ibom_" + DATA.source_sha256.slice(0, 16);
let placed = new Set(JSON.parse(localStorage.getItem(STORE_KEY) || "[]"));
let selectedRow = -1;
let highlightRefs = new Set();
let flipped = false;
let cam = {{ cx: 0, cy: 0, zoom: 1.0 }};
let drag = null;

const $ = (id) => document.getElementById(id);
$("hdr-sub").textContent = `${{DATA.id}} · ${{DATA.width_mm.toFixed(1)}}×${{DATA.height_mm.toFixed(1)}}mm (${{DATA.layers}}L) · source_sha256: ${{DATA.source_sha256.slice(0, 16)}}…`;
$("hash-info").textContent = `sim_sha: ${{DATA.sim_semantic_sha256.slice(0, 12)}}…`;

function savePlaced() {{
  localStorage.setItem(STORE_KEY, JSON.stringify([...placed]));
  const total = DATA.rows.length;
  const done = DATA.rows.filter((r, i) => placed.has(i)).length;
  $("prog-txt").textContent = `${{done}} / ${{total}}`;
  $("prog-fill").style.width = total ? `${{(done / total) * 100}}%` : "0%";
}}

function renderTable() {{
  const q = ($("q").value || "").trim().toLowerCase();
  const tbody = $("bom-body");
  tbody.innerHTML = "";
  DATA.rows.forEach((row, idx) => {{
    const hay = `${{row.refs.join(" ")}} ${{row.value}} ${{row.part_number}} ${{row.footprint}} ${{row.lcsc}}`.toLowerCase();
    if (q && !hay.includes(q)) return;
    const tr = document.createElement("tr");
    if (idx === selectedRow) tr.classList.add("selected");
    if (placed.has(idx)) tr.classList.add("placed");
    tr.innerHTML = `<td><input type="checkbox" ${{placed.has(idx) ? "checked" : ""}}/></td>
      <td class="mono">${{row.qty}}</td>
      <td class="mono" style="font-weight:600">${{row.refs.join(", ")}}</td>
      <td class="mono">${{row.value}}</td>
      <td class="mono">${{row.part_number}}</td>
      <td class="mono">${{row.footprint}}</td>
      <td class="mono">${{row.lcsc}}</td>`;
    tr.querySelector("input").addEventListener("click", (e) => {{
      e.stopPropagation();
      if (e.target.checked) placed.add(idx); else placed.delete(idx);
      savePlaced();
      renderTable();
      renderSvg();
    }});
    tr.addEventListener("click", () => selectRow(idx));
    tbody.appendChild(tr);
  }});
}}

function selectRow(idx) {{
  selectedRow = idx;
  highlightRefs = new Set((DATA.rows[idx] && DATA.rows[idx].refs) || []);
  const row = DATA.rows[idx];
  if (row) {{
    $("sel-info").textContent = `${{row.refs.join(", ")}} · ${{row.value}} (${{row.part_number}}) · ${{row.footprint}} · LCSC:${{row.lcsc}} · DigiKey:${{row.digikey}}`;
  }}
  renderTable();
  renderSvg();
}}

function applyViewBox() {{
  const vw = (DATA.width_mm + 20) / cam.zoom;
  const vh = (DATA.height_mm + 20) / cam.zoom;
  $("pcb-svg").setAttribute("viewBox", `${{(cam.cx - vw * 0.5).toFixed(2)}} ${{(cam.cy - vh * 0.5).toFixed(2)}} ${{vw.toFixed(2)}} ${{vh.toFixed(2)}}`);
}}

function renderSvg() {{
  const svg = $("pcb-svg");
  const hw = DATA.width_mm * 0.5, hh = DATA.height_mm * 0.5;
  const placedRefs = new Set();
  DATA.rows.forEach((r, i) => {{ if (placed.has(i)) r.refs.forEach((ref) => placedRefs.add(ref)); }});
  const layerCol = {{ top: "var(--copper)", inner1: "var(--brass)", inner2: "var(--verdigris)", bottom: "var(--cobalt)" }};
  let s = `<g transform="${{flipped ? "scale(-1,1)" : ""}}">`;
  if (DATA.outline && DATA.outline.length >= 3) {{
    s += `<polygon points="${{DATA.outline.map((p) => p.join(",")).join(" ")}}" fill="var(--pcb)" stroke="var(--edge)" stroke-width="0.6"/>`;
  }} else {{
    s += `<rect x="${{-hw}}" y="${{-hh}}" width="${{DATA.width_mm}}" height="${{DATA.height_mm}}" rx="1.2" fill="var(--pcb)" stroke="var(--edge)" stroke-width="0.6"/>`;
  }}
  for (const t of DATA.traces) {{
    if (t.pts.length < 2) continue;
    s += `<polyline points="${{t.pts.map((p) => p.join(",")).join(" ")}}" fill="none" stroke="${{layerCol[t.layer] || "var(--edge)"}}" stroke-width="${{Math.max(0.25, t.width)}}" stroke-opacity="0.45" stroke-linecap="round" stroke-linejoin="round"/>`;
  }}
  for (const h of DATA.holes) {{
    s += `<circle cx="${{h.x}}" cy="${{h.y}}" r="${{h.pad * 0.5}}" fill="var(--copper)" fill-opacity="0.8" stroke="none" stroke-width="0.25"/>`;
    s += `<circle cx="${{h.x}}" cy="${{h.y}}" r="${{h.drill * 0.5}}" fill="var(--bg)" stroke="var(--edge)" stroke-width="0.25"/>`;
  }}
  for (const tp of DATA.testpoints) {{
    s += `<circle cx="${{tp.x}}" cy="${{tp.y}}" r="${{Math.max(0.6, tp.d * 0.5)}}" fill="var(--brass)" stroke="none" stroke-width="0.22"/>`;
  }}
  for (const cn of DATA.connectors) {{
    const w = cn.pins * cn.pitch + 2, h = 4.6;
    s += `<g transform="translate(${{cn.x}},${{cn.y}}) rotate(${{cn.rot}})"><rect x="${{-w/2}}" y="${{-h/2}}" width="${{w}}" height="${{h}}" rx="0.5" fill="var(--hover)" stroke="var(--edge)" stroke-width="0.4"/></g>`;
  }}
  for (const p of DATA.parts) {{
    const isHl = highlightRefs.has(p.id);
    const isDone = placedRefs.has(p.id);
    const cls = "comp-box" + (isHl ? " hl" : isDone ? " done" : "");
    for (const pin of p.pins) {{
      s += `<circle cx="${{pin[2].toFixed(2)}}" cy="${{pin[3].toFixed(2)}}" r="0.55" fill="var(--copper)"/>`;
    }}
    s += `<g data-ref="${{p.id}}" style="cursor:pointer">`;
    s += `<g transform="translate(${{p.x}},${{p.y}}) rotate(${{p.rot}})">`;
    s += `<rect class="${{cls}}" x="${{-p.hx}}" y="${{-p.hy}}" width="${{p.hx * 2}}" height="${{p.hy * 2}}" rx="0.4" fill="var(--hover)" fill-opacity=".85" stroke="${{p.dnp ? "var(--dnp)" : "var(--edge)"}}" stroke-width="0.4" ${{p.dnp ? 'stroke-dasharray="0.9,0.6"' : ""}}/>`;
    s += `<circle cx="${{-p.hx + 0.8}}" cy="${{-p.hy + 0.8}}" r="0.35" fill="var(--fg)"/>`;
    s += `</g>`;
    s += `<text x="${{p.x}}" y="${{p.y + 0.7}}" text-anchor="middle" font-size="${{Math.max(0.9, Math.min(2.1, (p.hx * 2) / (p.id.length * 0.62))).toFixed(2)}}" fill="${{"var(--fg)"}}" font-family="ui-monospace,monospace" font-weight="700" transform="${{flipped ? `scale(-1,1) translate(${{-2*p.x}},0)` : ""}}">${{p.id}}</text>`;
    s += `</g>`;
  }}
  s += `</g>`;
  svg.innerHTML = s;
  applyViewBox();
  for (const g of svg.querySelectorAll("g[data-ref]")) {{
    g.addEventListener("click", (e) => {{
      e.stopPropagation();
      const ref = g.dataset.ref;
      const idx = DATA.rows.findIndex((r) => r.refs.includes(ref));
      if (idx >= 0) selectRow(idx);
    }});
  }}
}}

$("q").addEventListener("input", renderTable);
$("btn-flip").addEventListener("click", () => {{ flipped = !flipped; $("btn-flip").classList.toggle("active", flipped); renderSvg(); }});
$("btn-theme").addEventListener("click", () => document.body.classList.toggle("light"));
$("btn-fit").addEventListener("click", () => {{ cam = {{ cx: 0, cy: 0, zoom: 1.0 }}; applyViewBox(); }});
$("pcb-svg").addEventListener("wheel", (e) => {{
  e.preventDefault();
  cam.zoom = Math.max(0.4, Math.min(16, cam.zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15)));
  applyViewBox();
}}, {{ passive: false }});
$("pcb-svg").addEventListener("pointerdown", (e) => {{ drag = {{ x: e.clientX, y: e.clientY }}; }});
window.addEventListener("pointermove", (e) => {{
  if (!drag) return;
  const r = $("pcb-svg").getBoundingClientRect();
  cam.cx -= ((e.clientX - drag.x) / Math.max(1, r.width)) * ((DATA.width_mm + 20) / cam.zoom);
  cam.cy -= ((e.clientY - drag.y) / Math.max(1, r.height)) * ((DATA.height_mm + 20) / cam.zoom);
  drag = {{ x: e.clientX, y: e.clientY }};
  applyViewBox();
}});
window.addEventListener("pointerup", () => {{ drag = null; }});
window.addEventListener("keydown", (e) => {{
  if (e.code === "Space" && document.activeElement !== $("q") && selectedRow >= 0) {{
    e.preventDefault();
    if (placed.has(selectedRow)) placed.delete(selectedRow); else placed.add(selectedRow);
    savePlaced(); renderTable(); renderSvg();
  }}
}});

savePlaced();
renderTable();
renderSvg();
</script>
</body>
</html>
"##
    )
}

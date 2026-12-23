(() => {
  "use strict";

  const listEl = document.getElementById("comp-list");
  const pagerEl = document.getElementById("comp-pager");
  const emptyEl = document.getElementById("comp-empty");
  const countEl = document.getElementById("comp-count");
  const catBarEl = document.getElementById("comp-cat-bar");
  const searchEl = document.getElementById("comp-search");
  const clearBtn = document.getElementById("comp-search-clear");
  const bodyFilterEl = document.getElementById("comp-body-filter");
  const sortEl = document.getElementById("comp-sort");
  const detailCol = document.getElementById("comp-inspector");
  const detailBody = document.getElementById("comp-detail-body");
  const closeBtn = document.getElementById("btn-close-inspector");
  const backdropEl = document.getElementById("comp-detail-backdrop");
  const resetBtn = document.getElementById("btn-reset-filters");
  const statTotalParts = document.getElementById("stat-total-parts");
  const statTotalCats = document.getElementById("stat-total-cats");

  if (!listEl || !detailBody) return;

  const FEATURED_PREFIXES = [
    "esp32",
    "stm32",
    "rp2040",
    "nrf52",
    "ao3400",
    "irfz44",
    "lm2596",
    "bme280",
    "ina219",
    "tl072",
    "ne555",
  ];

  function featuredRank(part) {
    const id = (part.part_id || "").toLowerCase();
    for (let i = 0; i < FEATURED_PREFIXES.length; i++) {
      if (id.startsWith(FEATURED_PREFIXES[i])) return i;
    }
    return 999;
  }

  let catalog = [];
  let filtered = [];
  let activeCategory = "All";
  let selectedId = "";
  let codeFormat = "yaml";
  let currentPage = 1;
  let showAll = false;
  const PAGE_SIZE = 20;

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function componentThumbPath(part) {
    const kind = part?.simulation?.kind || "resistor";
    if (part?.package?.has_rf_shield || part?.category === "MCUs & Wireless") {
      return "./assets/components/subcircuit_module.png";
    }
    if (kind === "mosfet_n" || kind === "mosfet_p") {
      return "./assets/components/mosfet_n.png";
    }
    if (kind.startsWith("logic_")) {
      return "./assets/components/logic_xor.png";
    }
    const known = new Set([
      "bjt_npn",
      "capacitor",
      "clock",
      "diode",
      "inductor",
      "led",
      "op_amp",
      "resistor",
      "switch",
      "voltage_source",
    ]);
    return `./assets/components/${known.has(kind) ? kind : "subcircuit_module"}.png`;
  }

  function fmtNum(n, unit = "") {
    if (n === null || n === undefined || Number.isNaN(Number(n))) return "—";
    const num = Number(n);
    const rounded = Math.abs(num) >= 100
      ? num.toFixed(0)
      : Math.abs(num) >= 10
        ? Number(num.toFixed(1)).toString()
        : Math.abs(num) >= 0.01
          ? Number(num.toFixed(2)).toString()
          : num.toExponential(1);
    return unit ? `${rounded} ${unit}` : rounded;
  }

  function fmtCurrent(amps) {
    const a = Number(amps);
    if (Number.isNaN(a)) return "—";
    if (a < 0.01) return `${Number((a * 1000).toFixed(1))} mA`;
    if (a < 1) return `${Math.round(a * 1000)} mA`;
    return `${Number(a.toFixed(2))} A`;
  }

  function fmtPrice(usd) {
    const v = Number(usd);
    if (Number.isNaN(v)) return "—";
    return v < 0.1 ? `$${v.toFixed(3)}` : `$${v.toFixed(2)}`;
  }

  function yamlScalar(v) {
    if (v === null || v === undefined) return "null";
    if (typeof v === "boolean" || typeof v === "number") return String(v);
    const s = String(v);
    if (s === "" || /[:#\[\]{}&*!|>'"%@`\n]/.test(s) || /^\s|\s$/.test(s)) {
      return JSON.stringify(s);
    }
    return s;
  }

  function toOcspecYaml(part) {
    const lines = [
      `ocspec: ${yamlScalar(part.ocspec || "v1")}`,
      `part_id: ${yamlScalar(part.part_id)}`,
      `mpn: ${yamlScalar(part.mpn)}`,
      `manufacturer: ${yamlScalar(part.manufacturer)}`,
      `name: ${yamlScalar(part.name)}`,
      `category: ${yamlScalar(part.category)}`,
      `summary: ${yamlScalar(part.summary)}`,
      `lifecycle: ${yamlScalar(part.lifecycle)}`,
      `rohs_compliant: ${Boolean(part.rohs_compliant)}`,
      `lcsc_part: ${yamlScalar(part.lcsc_part)}`,
      `unit_price_usd: ${part.unit_price_usd}`,
      `datasheet_url: ${yamlScalar(part.datasheet_url)}`,
      `simulation:`,
      `  kind: ${yamlScalar(part.simulation?.kind)}`,
      `  primary_value: ${part.simulation?.primary_value}`,
      `  secondary_value: ${part.simulation?.secondary_value}`,
      `  gain: ${part.simulation?.gain}`,
      `  duty_cycle: ${part.simulation?.duty_cycle}`,
      `  waveform: ${yamlScalar(part.simulation?.waveform)}`,
      `  esr_ohms: ${part.simulation?.esr_ohms}`,
      `  esl_nh: ${part.simulation?.esl_nh}`,
      `ratings:`,
      `  v_supply_min_v: ${Number(part.ratings?.v_supply_min_v ?? 0).toFixed(2)}`,
      `  v_supply_nom_v: ${part.ratings?.v_supply_nom_v}`,
      `  v_supply_max_v: ${Number(part.ratings?.v_supply_max_v ?? 0).toFixed(2)}`,
      `  v_abs_max_v: ${part.ratings?.v_abs_max_v}`,
      `  i_max_a: ${part.ratings?.i_max_a}`,
      `  p_max_w: ${part.ratings?.p_max_w}`,
      `  temp_min_c: ${part.ratings?.temp_min_c}`,
      `  temp_max_c: ${part.ratings?.temp_max_c}`,
      `  r_theta_ja_c_w: ${part.ratings?.r_theta_ja_c_w}`,
      `  esd_hbm_kv: ${part.ratings?.esd_hbm_kv}`,
      `tolerances:`,
      `  tolerance_pct: ${part.tolerances?.tolerance_pct}`,
      `  tempco_ppm: ${part.tolerances?.tempco_ppm}`,
      `  distribution: ${yamlScalar(part.tolerances?.distribution)}`,
      `  technology: ${yamlScalar(part.tolerances?.technology)}`,
      `package:`,
      `  name: ${yamlScalar(part.package?.name)}`,
      `  footprint: ${yamlScalar(part.package?.footprint)}`,
      `  body_style: ${yamlScalar(part.package?.body_style)}`,
      `  dimensions_mm: [${(part.package?.dimensions_mm || []).join(", ")}]`,
      `  body_color_hex: ${yamlScalar(part.package?.body_color_hex)}`,
      `  has_rf_shield: ${Boolean(part.package?.has_rf_shield)}`,
      `  pin_pitch_mm: ${part.package?.pin_pitch_mm}`,
      `pins:`,
    ];
    for (const pin of part.pins || []) {
      lines.push(`  - number: ${pin.number}`);
      lines.push(`    name: ${yamlScalar(pin.name)}`);
      lines.push(`    pin_type: ${yamlScalar(pin.pin_type)}`);
      lines.push(`    description: ${yamlScalar(pin.description)}`);
      if (pin.sim_pin) {
        lines.push(`    sim_pin: ${yamlScalar(pin.sim_pin)}`);
      }
    }
    const ks = part.key_specs && typeof part.key_specs === "object"
      ? Object.entries(part.key_specs)
      : [];
    if (ks.length) {
      lines.push(`key_specs:`);
      for (const [k, v] of ks) {
        lines.push(`  ${yamlScalar(k)}: ${yamlScalar(v)}`);
      }
    }
    return lines.join("\n");
  }

  function renderCategories() {
    const counts = new Map();
    for (const p of catalog) {
      counts.set(p.category, (counts.get(p.category) || 0) + 1);
    }
    const sortedCats = Array.from(counts.entries()).sort((a, b) => b[1] - a[1]);
    if (statTotalCats) statTotalCats.textContent = String(sortedCats.length);

    const buttons = [
      `<button type="button" class="lib-cat-btn${activeCategory === "All" ? " active" : ""}" data-cat="All" aria-pressed="${activeCategory === "All"}">All <span class="cat-n">${catalog.length}</span></button>`,
      ...sortedCats.map(([cat, n]) => {
        const active = activeCategory === cat;
        return `<button type="button" class="lib-cat-btn${active ? " active" : ""}" data-cat="${escapeHtml(cat)}" aria-pressed="${active}">${escapeHtml(cat)} <span class="cat-n">${n}</span></button>`;
      }),
    ];
    catBarEl.innerHTML = buttons.join("");
  }

  function applyFilters() {
    const q = (searchEl?.value || "").trim().toLowerCase();
    const bodyFilter = bodyFilterEl?.value || "all";
    const sortBy = sortEl?.value || "featured";

    if (clearBtn) clearBtn.hidden = q.length === 0;

    filtered = catalog.filter((p) => {
      if (activeCategory !== "All" && p.category !== activeCategory) return false;
      if (bodyFilter === "rf_shield" && !p.package?.has_rf_shield) return false;
      if (bodyFilter !== "all" && bodyFilter !== "rf_shield" && p.package?.body_style !== bodyFilter) {
        return false;
      }
      if (!q) return true;
      const hay = [
        p.part_id,
        p.mpn,
        p.manufacturer,
        p.name,
        p.category,
        p.summary,
        p.lcsc_part,
        p.package?.name,
        p.package?.footprint,
        p.tolerances?.technology,
        p.simulation?.kind,
      ].join(" ").toLowerCase();
      return hay.includes(q);
    });

    filtered.sort((a, b) => {
      if (sortBy === "mpn") return a.mpn.localeCompare(b.mpn);
      if (sortBy === "price_asc") return (a.unit_price_usd ?? 999) - (b.unit_price_usd ?? 999);
      if (sortBy === "esd_desc") return (b.ratings?.esd_hbm_kv ?? 0) - (a.ratings?.esd_hbm_kv ?? 0);
      if (sortBy === "tol_asc") return (a.tolerances?.tolerance_pct ?? 999) - (b.tolerances?.tolerance_pct ?? 999);
      const fa = featuredRank(a);
      const fb = featuredRank(b);
      if (fa !== fb) return fa - fb;
      return a.mpn.localeCompare(b.mpn);
    });

    currentPage = 1;
    if (filtered.length > 0 && !filtered.some((p) => p.part_id === selectedId)) {
      selectedId = filtered[0].part_id;
      renderDetail(filtered[0]);
    }
    renderList();
  }

  function highlightSelectedRow() {
    for (const row of listEl.querySelectorAll(".comp-row")) {
      const sel = row.dataset.partId === selectedId;
      row.classList.toggle("is-selected", sel);
      row.setAttribute("aria-selected", sel ? "true" : "false");
    }
  }

  function renderList() {
    const totalPages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
    if (currentPage > totalPages) currentPage = totalPages;
    const startIdx = showAll ? 0 : (currentPage - 1) * PAGE_SIZE;
    const endIdx = showAll ? filtered.length : Math.min(filtered.length, startIdx + PAGE_SIZE);
    const visible = filtered.slice(startIdx, endIdx);

    if (countEl) {
      const catSuffix = activeCategory === "All" ? "" : ` in ${activeCategory}`;
      const rangeSuffix = !showAll && filtered.length > PAGE_SIZE
        ? ` (viewing ${startIdx + 1}–${endIdx})`
        : "";
      countEl.textContent = `Showing ${filtered.length} of ${catalog.length} components${catSuffix}${rangeSuffix}`;
    }

    if (filtered.length === 0) {
      listEl.innerHTML = "";
      if (pagerEl) pagerEl.hidden = true;
      if (emptyEl) emptyEl.hidden = false;
      return;
    }
    if (emptyEl) emptyEl.hidden = true;

    listEl.innerHTML = visible.map((p) => {
      const isSelected = p.part_id === selectedId;
      const thumb = componentThumbPath(p);
      const vNom = fmtNum(p.ratings?.v_supply_nom_v, "V");
      const iMax = fmtCurrent(p.ratings?.i_max_a);
      const tol = `±${p.tolerances?.tolerance_pct ?? 0}%`;
      const rfBadge = p.package?.has_rf_shield ? " · RF shield" : "";
      return `
        <button type="button" class="comp-row${isSelected ? " is-selected" : ""}" role="option" aria-selected="${isSelected}" data-part-id="${escapeHtml(p.part_id)}">
          <span class="comp-thumb"><img src="${thumb}" alt="" width="48" height="48" loading="lazy" /></span>
          <span class="comp-row-main">
            <span class="comp-row-top">
              <span class="comp-mpn">${escapeHtml(p.mpn)}</span>
              <span class="comp-price">${fmtPrice(p.unit_price_usd)} · ${escapeHtml(p.lcsc_part || "—")}</span>
            </span>
            <span class="comp-name">${escapeHtml(p.name)}</span>
            <span class="comp-summary">${escapeHtml(p.summary)}</span>
            <span class="comp-specs-line">
              <span>${escapeHtml(p.manufacturer)}</span>
              <span><strong>${escapeHtml(p.package?.name || "—")}</strong>${rfBadge}</span>
              <span>${vNom} · ${iMax}</span>
              <span>${tol}</span>
            </span>
          </span>
        </button>
      `;
    }).join("");

    if (pagerEl) {
      if (filtered.length <= PAGE_SIZE) {
        pagerEl.hidden = true;
        pagerEl.innerHTML = "";
      } else {
        pagerEl.hidden = false;
        const pageBtns = [];
        if (!showAll) {
          pageBtns.push(`<button type="button" class="lib-page-btn" data-page="${currentPage - 1}" ${currentPage <= 1 ? "disabled" : ""}>Prev</button>`);
          for (let p = 1; p <= totalPages; p++) {
            pageBtns.push(`<button type="button" class="lib-page-btn${p === currentPage ? " active" : ""}" data-page="${p}" aria-current="${p === currentPage ? "page" : "false"}">${p}</button>`);
          }
          pageBtns.push(`<button type="button" class="lib-page-btn" data-page="${currentPage + 1}" ${currentPage >= totalPages ? "disabled" : ""}>Next</button>`);
        }
        pagerEl.innerHTML = `
          <div class="lib-pager-pages">${pageBtns.join("")}</div>
          <button type="button" class="lib-page-btn" data-toggle-all="1">${showAll ? `Paginate (${PAGE_SIZE}/page)` : `Show all ${filtered.length}`}</button>
        `;
      }
    }
  }

  function renderDetail(part) {
    if (!part) return;
    const thumb = componentThumbPath(part);
    const dims = Array.isArray(part.package?.dimensions_mm)
      ? part.package.dimensions_mm.map((d) => Number(d).toFixed(1)).join(" × ") + " mm"
      : "—";
    const keySpecs = part.key_specs && typeof part.key_specs === "object"
      ? Object.entries(part.key_specs)
      : [];
    const codeText = codeFormat === "json"
      ? JSON.stringify(part, null, 2)
      : toOcspecYaml(part);

    const dsLink = part.datasheet_url
      ? `<a href="${escapeHtml(part.datasheet_url)}" target="_blank" rel="noopener noreferrer" class="lib-btn-ghost">Vendor datasheet ↗</a>`
      : "";

    detailBody.innerHTML = `
      <div class="det-head">
        <div class="det-art"><img src="${thumb}" alt="${escapeHtml(part.name)}" width="62" height="62" /></div>
        <div>
          <div class="det-meta-top">
            <span class="det-cat-dot">${escapeHtml(part.category)}</span>
            <span>${escapeHtml(part.manufacturer)}</span>
            <span>${escapeHtml(part.lifecycle || "Active")}${part.rohs_compliant ? " · RoHS" : ""}</span>
          </div>
          <h2 class="det-mpn">${escapeHtml(part.mpn)}</h2>
          <p class="det-name">${escapeHtml(part.name)}</p>
        </div>
      </div>

      <p class="det-summary">${escapeHtml(part.summary)}</p>

      <div class="det-actions">
        <a href="./index.html" class="lib-btn-dark">Open in Studio ↗</a>
        ${dsLink}
        <button type="button" class="lib-btn-ghost" id="btn-dl-ocspec">Download .ocspec.yaml</button>
      </div>

      ${keySpecs.length ? `
        <div class="det-highlights">
          ${keySpecs.map(([k, v]) => `
            <div class="det-hl-item">
              <span class="det-hl-k">${escapeHtml(k)}</span>
              <span class="det-hl-v">${escapeHtml(v)}</span>
            </div>
          `).join("")}
        </div>
      ` : ""}

      <h3 class="det-sec-h">Electrical &amp; thermal ratings</h3>
      <dl class="det-kv">
        <div><dt>Supply nominal</dt><dd>${fmtNum(part.ratings?.v_supply_nom_v, "V")}</dd></div>
        <div><dt>Absolute max</dt><dd>${fmtNum(part.ratings?.v_abs_max_v, "V")}</dd></div>
        <div><dt>Supply window</dt><dd>${fmtNum(part.ratings?.v_supply_min_v)}–${fmtNum(part.ratings?.v_supply_max_v, "V")}</dd></div>
        <div><dt>Max current</dt><dd>${fmtCurrent(part.ratings?.i_max_a)}</dd></div>
        <div><dt>Max power</dt><dd>${fmtNum(part.ratings?.p_max_w, "W")}</dd></div>
        <div><dt>Temp range</dt><dd>${part.ratings?.temp_min_c}°C to ${part.ratings?.temp_max_c}°C</dd></div>
        <div><dt>Thermal RθJA</dt><dd>${fmtNum(part.ratings?.r_theta_ja_c_w, "°C/W")}</dd></div>
        <div><dt>ESD HBM</dt><dd>${fmtNum(part.ratings?.esd_hbm_kv, "kV")}</dd></div>
        <div><dt>Tolerance</dt><dd>±${part.tolerances?.tolerance_pct ?? 0}% (${part.tolerances?.tempco_ppm ?? 0} ppm/°C)</dd></div>
        <div><dt>Technology</dt><dd>${escapeHtml(part.tolerances?.technology || "—")}</dd></div>
        <div><dt>MNA sim model</dt><dd>${escapeHtml(part.simulation?.kind || "—")}</dd></div>
        <div><dt>LCSC &amp; price</dt><dd>${escapeHtml(part.lcsc_part || "—")} · ${fmtPrice(part.unit_price_usd)}</dd></div>
      </dl>

      <h3 class="det-sec-h">Package &amp; 3D geometry</h3>
      <dl class="det-kv">
        <div><dt>Package</dt><dd>${escapeHtml(part.package?.name || "—")}</dd></div>
        <div><dt>Footprint</dt><dd>${escapeHtml(part.package?.footprint || "—")}</dd></div>
        <div><dt>3D body style</dt><dd>${escapeHtml(part.package?.body_style || "—")}</dd></div>
        <div><dt>Dimensions</dt><dd>${dims}</dd></div>
        <div><dt>Pin pitch</dt><dd>${fmtNum(part.package?.pin_pitch_mm, "mm")}</dd></div>
        <div><dt>RF shield can</dt><dd>${part.package?.has_rf_shield ? "Integrated metallic can" : "None"}</dd></div>
        <div><dt>Body finish</dt><dd><span class="det-swatch" style="background:${escapeHtml(part.package?.body_color_hex || "var(--part)")}"></span>${escapeHtml(part.package?.body_color_hex || "—")}</dd></div>
        <div><dt>Parasitics</dt><dd>ESR ${part.simulation?.esr_ohms ?? 0} Ω · ESL ${part.simulation?.esl_nh ?? 0} nH</dd></div>
      </dl>

      <h3 class="det-sec-h">Pinout (${(part.pins || []).length} pins)</h3>
      <div class="det-pin-wrap">
        <table class="det-pin-table">
          <thead>
            <tr>
              <th>#</th>
              <th>Name</th>
              <th>Type</th>
              <th>Description</th>
            </tr>
          </thead>
          <tbody>
            ${(part.pins || []).map((pin) => `
              <tr>
                <td>${pin.number}</td>
                <td><code>${escapeHtml(pin.name)}</code></td>
                <td>${escapeHtml(pin.pin_type)}</td>
                <td>${escapeHtml(pin.description)}</td>
              </tr>
            `).join("")}
          </tbody>
        </table>
      </div>

      <h3 class="det-sec-h">Normalized ocspec/v1 definition</h3>
      <div class="det-code-shell">
        <div class="det-code-bar">
          <div class="det-fmt-group" role="group" aria-label="Specification serialization">
            <button type="button" class="det-fmt-btn${codeFormat === "yaml" ? " active" : ""}" data-fmt="yaml" aria-pressed="${codeFormat === "yaml"}">YAML</button>
            <button type="button" class="det-fmt-btn${codeFormat === "json" ? " active" : ""}" data-fmt="json" aria-pressed="${codeFormat === "json"}">JSON</button>
          </div>
          <button type="button" class="det-copy-btn" id="btn-copy-ocspec">Copy ocspec/v1</button>
        </div>
        <pre class="det-code-pre"><code id="det-code-text">${escapeHtml(codeText)}</code></pre>
      </div>
    `;

    // Wire inspector controls
    const dlBtn = document.getElementById("btn-dl-ocspec");
    dlBtn?.addEventListener("click", () => {
      const yaml = toOcspecYaml(part);
      const blob = new Blob([yaml + "\n"], { type: "text/yaml;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `${part.part_id || "component"}.ocspec.yaml`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
    });

    const copyBtn = document.getElementById("btn-copy-ocspec");
    copyBtn?.addEventListener("click", async () => {
      const currentCode = codeFormat === "json"
        ? JSON.stringify(part, null, 2)
        : toOcspecYaml(part);
      try {
        await navigator.clipboard.writeText(currentCode);
        copyBtn.textContent = "Copied";
      } catch {
        copyBtn.textContent = "Copy ready";
      }
    });
    copyBtn?.addEventListener("blur", () => {
      copyBtn.textContent = "Copy ocspec/v1";
    });

    for (const fmtBtn of detailBody.querySelectorAll(".det-fmt-btn")) {
      fmtBtn.addEventListener("click", () => {
        codeFormat = fmtBtn.dataset.fmt || "yaml";
        renderDetail(part);
      });
    }
  }

  function openMobileInspector() {
    if (window.matchMedia("(max-width: 64rem)").matches && detailCol) {
      detailCol.classList.add("is-mobile-open");
      document.body.style.overflow = "hidden";
    }
  }

  function closeMobileInspector() {
    if (detailCol) {
      detailCol.classList.remove("is-mobile-open");
      document.body.style.overflow = "";
    }
  }

  // Event wiring
  listEl.addEventListener("click", (e) => {
    const row = e.target.closest(".comp-row");
    if (!row) return;
    const part = catalog.find((p) => p.part_id === row.dataset.partId);
    if (!part) return;
    selectedId = part.part_id;
    highlightSelectedRow();
    renderDetail(part);
    openMobileInspector();
  });

  catBarEl?.addEventListener("click", (e) => {
    const btn = e.target.closest(".lib-cat-btn");
    if (!btn) return;
    activeCategory = btn.dataset.cat || "All";
    renderCategories();
    applyFilters();
  });

  searchEl?.addEventListener("input", applyFilters);
  clearBtn?.addEventListener("click", () => {
    if (searchEl) searchEl.value = "";
    applyFilters();
    searchEl?.focus();
  });
  bodyFilterEl?.addEventListener("change", applyFilters);
  sortEl?.addEventListener("change", applyFilters);

  resetBtn?.addEventListener("click", () => {
    activeCategory = "All";
    if (searchEl) searchEl.value = "";
    if (bodyFilterEl) bodyFilterEl.value = "all";
    if (sortEl) sortEl.value = "featured";
    renderCategories();
    applyFilters();
  });

  closeBtn?.addEventListener("click", closeMobileInspector);
  backdropEl?.addEventListener("click", closeMobileInspector);

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      closeMobileInspector();
    } else if (e.key === "/" && document.activeElement !== searchEl && !["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement?.tagName || "")) {
      e.preventDefault();
      searchEl?.focus();
    }
  });

  pagerEl?.addEventListener("click", (e) => {
    const toggle = e.target.closest("[data-toggle-all]");
    if (toggle) {
      showAll = !showAll;
      currentPage = 1;
      renderList();
      return;
    }
    const btn = e.target.closest("[data-page]");
    if (!btn || btn.disabled) return;
    currentPage = Number(btn.dataset.page) || 1;
    renderList();
    document.getElementById("explorer")?.scrollIntoView({ behavior: "smooth", block: "start" });
  });

  // Load real 100-part catalog JSON
  fetch("./site/data/catalog.json")
    .then((res) => {
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return res.json();
    })
    .then((data) => {
      catalog = Array.isArray(data) ? data : [];
      if (statTotalParts) statTotalParts.textContent = String(catalog.length);
      renderCategories();
      applyFilters();
      if (filtered[0]) {
        selectedId = filtered[0].part_id;
        renderDetail(filtered[0]);
        highlightSelectedRow();
      }
    })
    .catch((err) => {
      if (countEl) countEl.textContent = "Unable to load component catalog.";
      detailBody.innerHTML = `<p class="lib-loading">Failed to load <code>./site/data/catalog.json</code> (${escapeHtml(err.message)}).</p>`;
    });
})();

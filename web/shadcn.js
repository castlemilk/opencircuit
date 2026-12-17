// OpenCircuit Shadcn/UI (New York Style) Accessible Select Popover Engine
// Automatically enhances every native <select> into a Radix/Shadcn portal dropdown
// while preserving 100% native .value / onchange / DOM API compatibility.

const CHEVRON_SVG = `<svg class="sh-select-chevron" width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 6.2L8 9.7l3.5-3.5"/></svg>`;
const CHECK_SVG = `<svg class="sh-select-check" width="12" height="12" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="3.5,8.5 6.6,11.6 12.6,4.6"/></svg>`;

let activePortal = null;
let activeTrigger = null;
let activeSelect = null;
let activeIndex = -1;

const nativeValueDesc = Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value");

function getSelectedLabel(select) {
  const opt = select.selectedOptions?.[0] || [...select.options].find((o) => o.value === select.value) || select.options[0];
  return opt ? opt.textContent : "Select…";
}

export function closeShadcnSelect(restoreFocus = false) {
  if (activePortal) {
    activePortal.remove();
    activePortal = null;
  }
  if (activeTrigger) {
    activeTrigger.setAttribute("aria-expanded", "false");
    activeTrigger.classList.remove("open");
    if (restoreFocus) activeTrigger.focus();
    activeTrigger = null;
  }
  activeSelect = null;
  activeIndex = -1;
}

function highlightItem(idx) {
  if (!activePortal) return;
  const items = [...activePortal.querySelectorAll(".sh-select-item")];
  if (!items.length) return;
  activeIndex = ((idx % items.length) + items.length) % items.length;
  items.forEach((it, i) => {
    const active = i === activeIndex;
    it.classList.toggle("highlighted", active);
    if (active) it.scrollIntoView({ block: "nearest" });
  });
}

function chooseOption(select, trigger, value) {
  const changed = select.value !== value;
  nativeValueDesc.set.call(select, value);
  syncTriggerLabel(select, trigger);
  closeShadcnSelect(true);
  if (changed) {
    select.dispatchEvent(new Event("input", { bubbles: true }));
    select.dispatchEvent(new Event("change", { bubbles: true }));
  }
}

function openShadcnSelect(select, trigger) {
  if (activeTrigger === trigger) {
    closeShadcnSelect(false);
    return;
  }
  closeShadcnSelect(false);

  const opts = [...select.options];
  if (opts.length === 0) return;

  const portal = document.createElement("div");
  portal.className = "sh-select-content";
  if (select.classList.contains("mono")) portal.classList.add("mono");
  portal.setAttribute("role", "listbox");

  const list = document.createElement("div");
  list.className = "sh-select-viewport";

  let selIdx = 0;
  opts.forEach((opt, i) => {
    const isSel = opt.value === select.value;
    if (isSel) selIdx = i;
    const item = document.createElement("button");
    item.type = "button";
    item.className = `sh-select-item ${isSel ? "selected" : ""}`;
    item.setAttribute("role", "option");
    item.setAttribute("aria-selected", String(isSel));
    item.dataset.val = opt.value;
    item.innerHTML = `<span class="sh-select-item-text"></span><span class="sh-select-item-ind">${isSel ? CHECK_SVG : ""}</span>`;
    item.querySelector(".sh-select-item-text").textContent = opt.textContent;
    item.onmouseenter = () => highlightItem(i);
    item.onclick = (e) => {
      e.stopPropagation();
      chooseOption(select, trigger, opt.value);
    };
    list.appendChild(item);
  });

  portal.appendChild(list);
  document.body.appendChild(portal);

  // Measure and position cleanly without viewport overflow
  const rect = trigger.getBoundingClientRect();
  const minW = Math.max(rect.width, select.classList.contains("mini-select") ? 132 : 164);
  portal.style.minWidth = `${Math.round(minW)}px`;
  portal.style.maxWidth = `${Math.min(300, window.innerWidth - 16)}px`;

  const pRect = portal.getBoundingClientRect();
  const spaceBelow = window.innerHeight - rect.bottom - 10;
  const openUp = spaceBelow < Math.min(pRect.height, 210) && rect.top > spaceBelow;
  const top = openUp ? Math.max(8, rect.top - pRect.height - 4) : Math.min(window.innerHeight - pRect.height - 8, rect.bottom + 4);
  const left = Math.min(Math.max(8, rect.left), window.innerWidth - pRect.width - 8);

  portal.style.top = `${Math.round(top)}px`;
  portal.style.left = `${Math.round(left)}px`;
  portal.dataset.side = openUp ? "top" : "bottom";

  activePortal = portal;
  activeTrigger = trigger;
  activeSelect = select;
  trigger.setAttribute("aria-expanded", "true");
  trigger.classList.add("open");
  highlightItem(selIdx);
}

function syncTriggerLabel(select, trigger) {
  const span = trigger.querySelector(".sh-select-value");
  if (span) span.textContent = getSelectedLabel(select);
}

export function enhanceShadcnSelect(select) {
  if (!select || select.dataset.shUpgraded === "1") return;
  select.dataset.shUpgraded = "1";

  const isCompact = select.classList.contains("mini-select");
  const isMono = select.classList.contains("mono");

  const wrap = document.createElement("div");
  wrap.className = `sh-select-wrap ${isCompact ? "sh-compact" : ""}`;
  select.parentNode.insertBefore(wrap, select);
  wrap.appendChild(select);
  select.classList.add("sh-select-native");
  select.tabIndex = -1;

  const trigger = document.createElement("button");
  trigger.type = "button";
  trigger.className = `sh-select-trigger ${isCompact ? "sh-compact" : ""} ${isMono ? "mono" : ""}`;
  trigger.setAttribute("role", "combobox");
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");
  if (select.title) trigger.title = select.title;
  trigger.innerHTML = `<span class="sh-select-value"></span>${CHEVRON_SVG}`;
  syncTriggerLabel(select, trigger);
  wrap.appendChild(trigger);

  trigger.onclick = (e) => {
    e.stopPropagation();
    openShadcnSelect(select, trigger);
  };

  trigger.onkeydown = (e) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (activeTrigger !== trigger) openShadcnSelect(select, trigger);
    }
  };

  // Patch native .value setter so programmatic JS updates instantly refresh the Shadcn trigger!
  Object.defineProperty(select, "value", {
    configurable: true,
    get() {
      return nativeValueDesc.get.call(this);
    },
    set(v) {
      nativeValueDesc.set.call(this, v);
      syncTriggerLabel(select, trigger);
    },
  });

  // Watch dynamic <option> rebuilds (innerHTML = ...) and auto-sync!
  const mo = new MutationObserver(() => syncTriggerLabel(select, trigger));
  mo.observe(select, { childList: true, subtree: true, characterData: true, attributes: true });
}

export function initShadcnUi(root = document) {
  root.querySelectorAll("select").forEach((sel) => enhanceShadcnSelect(sel));

  if (window.__shGlobalBound) return;
  window.__shGlobalBound = true;

  document.addEventListener("pointerdown", (e) => {
    if (!activePortal) return;
    if (activePortal.contains(e.target) || activeTrigger?.contains(e.target)) return;
    closeShadcnSelect(false);
  });

  window.addEventListener("keydown", (e) => {
    if (!activePortal || !activeSelect || !activeTrigger) return;
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      closeShadcnSelect(true);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      highlightItem(activeIndex + 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      highlightItem(activeIndex - 1);
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      const item = activePortal.querySelectorAll(".sh-select-item")[activeIndex];
      if (item) chooseOption(activeSelect, activeTrigger, item.dataset.val);
    } else if (e.key === "Tab") {
      closeShadcnSelect(false);
    }
  }, true);

  window.addEventListener("resize", () => closeShadcnSelect(false));
  window.addEventListener("scroll", (e) => {
    if (activePortal && !activePortal.contains(e.target)) closeShadcnSelect(false);
  }, true);
}

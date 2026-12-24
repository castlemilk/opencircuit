/**
 * OpenCircuit Studio — Lab-Grade Digital Storage Oscilloscope (DSO),
 * Trigger Engine (Auto / Normal / Single-Shot + Persistence),
 * Hann-Windowed FFT Spectrum Analyzer & Adaptive Device Characteristic Curves.
 */

import { FIGURES, tone } from "./design/tokens.js";

const palette = (dark) => Object.freeze({
  dark,
  bg: tone("void", 1, dark),
  bgGlow: tone("light", dark ? 0.14 : 0, dark),
  grid: tone("light", 0.11, dark),
  gridMajor: tone("light", 0.24, dark),
  ink: tone("ink", 1, dark),
  inkMuted: tone("ink-3", 1, dark),
  ch1: tone("copper", 1, dark),
  ch1Glow: tone("copper", 0.22, dark),
  ch1FillTop: tone("copper", 0.18, dark),
  ch1FillBot: tone("copper", 0, dark),
  ch2: tone("brass", 1, dark),
  ch2Glow: tone("brass", 0.2, dark),
  ch3: tone("verdigris", 1, dark),
  trig: tone("caution", 1, dark),
  trigSoft: tone("caution", 0.45, dark),
  cursorBg: tone("light", 0.08, dark),
  barFill: tone("brass", 0.3, dark),
  barPeak: tone("copper", 1, dark),
  envelope: tone("ink", 0.85, dark),
});
const PALETTE_DARK = palette(true);
const PALETTE_LIGHT = palette(false);

function scopePalette(dark = true) {
  return dark ? PALETTE_DARK : PALETTE_LIGHT;
}

// WeakMap-backed canvas dimension, 2D context, and radial-gradient caches:
// eliminates 180+ forced getBoundingClientRect() layout reads/sec & per-frame gradient allocations,
// and releases all cached state automatically if a canvas is ever detached from the DOM.
const canvasSizeCache = new WeakMap();
const canvasCtxCache = new WeakMap();
const backdropGradCache = new WeakMap();
let sharedCanvasRO = null;
const observedParents = new WeakSet();

function ensureParentObserved(parent) {
  if (!parent || observedParents.has(parent) || typeof ResizeObserver === "undefined") return;
  if (!sharedCanvasRO) {
    sharedCanvasRO = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const cr = entry.contentRect;
        if (cr.width > 0 && cr.height > 0) {
          canvasSizeCache.set(entry.target, { width: cr.width, height: cr.height });
        }
      }
    });
  }
  observedParents.add(parent);
  sharedCanvasRO.observe(parent);
}

export function disconnectScopeObservers() {
  if (sharedCanvasRO) {
    sharedCanvasRO.disconnect();
    sharedCanvasRO = null;
  }
}

function prepCanvas(canvas) {
  const parent = canvas.parentElement;
  ensureParentObserved(parent);
  let dims = parent ? canvasSizeCache.get(parent) : null;
  if (!dims || dims.width < 20 || dims.height < 20) {
    const rect = parent ? parent.getBoundingClientRect() : { width: 300, height: 140 };
    dims = { width: rect.width, height: rect.height };
    if (parent && rect.width >= 20 && rect.height >= 20) {
      canvasSizeCache.set(parent, dims);
    }
  }
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(120, Math.round(dims.width * dpr));
  const h = Math.max(80, Math.round(dims.height * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
    backdropGradCache.delete(canvas);
  }
  let ctx = canvasCtxCache.get(canvas);
  if (!ctx) {
    ctx = canvas.getContext("2d");
    if (ctx) canvasCtxCache.set(canvas, ctx);
  }
  return { ctx, w, h, dpr };
}

function paintScopeBackdrop(ctx, w, h, pal) {
  ctx.fillStyle = pal.bg;
  ctx.fillRect(0, 0, w, h);
  if (pal.dark) {
    const canvas = ctx.canvas;
    let cached = backdropGradCache.get(canvas);
    if (!cached || cached.w !== w || cached.h !== h) {
      const rad = ctx.createRadialGradient(w * 0.5, h * 0.42, 10, w * 0.5, h * 0.5, Math.max(w, h) * 0.72);
      rad.addColorStop(0, pal.bgGlow);
      rad.addColorStop(1, tone("shade", 0));
      cached = { w, h, rad };
      backdropGradCache.set(canvas, cached);
    }
    ctx.fillStyle = cached.rad;
    ctx.fillRect(0, 0, w, h);
  }
}

/**
 * Finds a stable triggered sweep window inside `samples` matching edge `slope` and threshold `trigLevelV`.
 * Supports Auto, Normal, and Single-Shot modes with 25% pre-trigger history.
 */
export function resolveTriggerWindow(samples, windowLen, acqMode, slope, explicitTrigV) {
  if (!samples || samples.length < 2) {
    return { window: samples || [], triggered: false, trigLevelV: explicitTrigV ?? 0, trigIdx: -1 };
  }

  let vMin = Infinity;
  let vMax = -Infinity;
  for (const s of samples) {
    if (s.v < vMin) vMin = s.v;
    if (s.v > vMax) vMax = s.v;
  }
  const autoMid = 0.5 * (vMin + vMax);
  const trigV = explicitTrigV !== null && explicitTrigV !== undefined && Number.isFinite(explicitTrigV)
    ? explicitTrigV
    : autoMid;

  if (samples.length <= windowLen) {
    return { window: samples, triggered: false, trigLevelV: trigV, trigIdx: -1 };
  }

  const preTrig = Math.floor(windowLen * 0.25);
  const minPost = acqMode === "single" ? Math.min(18, Math.floor(windowLen * 0.3)) : windowLen - preTrig;
  const maxTrigIdx = Math.max(preTrig + 1, samples.length - minPost);
  const hyst = Math.max(0.02, (vMax - vMin) * 0.015);

  const checkEdge = (prev, curr) => {
    if (slope === "rising") return prev <= trigV - hyst * 0.5 && curr > trigV + hyst * 0.5;
    if (slope === "falling") return prev >= trigV + hyst * 0.5 && curr < trigV - hyst * 0.5;
    return (
      (prev <= trigV - hyst * 0.5 && curr > trigV + hyst * 0.5) ||
      (prev >= trigV + hyst * 0.5 && curr < trigV - hyst * 0.5)
    );
  };

  // Scan backwards for the newest trigger event that has pre-trigger & post-trigger samples
  for (let i = maxTrigIdx; i > preTrig; i--) {
    if (checkEdge(samples[i - 1].v, samples[i].v)) {
      const idealStart = Math.max(0, i - preTrig);
      const start = Math.min(idealStart, Math.max(0, samples.length - windowLen));
      return {
        window: samples.slice(start, start + windowLen),
        triggered: true,
        trigLevelV: trigV,
        trigIdx: i - start,
        trigTimeS: samples[i].t,
      };
    }
  }

  // Fallback for Auto mode: roll latest window cleanly even on flat DC signals
  return {
    window: samples.slice(-windowLen),
    triggered: false,
    trigLevelV: trigV,
    trigIdx: -1,
    trigTimeS: null,
  };
}

/**
 * Computes rich DSO signal metrics: Vpp, Vrms, Vmin, Vmax, Ipeak, Freq, Duty %, Noise RMS (mV), SNR (dB).
 */
export function computeDsoStats(samples) {
  if (!samples || samples.length === 0) {
    return {
      vpp: 0,
      vrms: 0,
      vMin: 0,
      vMax: 0,
      iPeakMa: 0,
      freqHz: 0,
      dutyPct: 0,
      avgPowerMw: 0,
      trigLevel: 0,
      noiseRmsMv: 0,
      snrDb: 99,
    };
  }
  let vMin = Infinity;
  let vMax = -Infinity;
  let sumV = 0;
  let sumV2 = 0;
  let iPeakMa = 0;
  let sumP = 0;

  for (const s of samples) {
    if (s.v < vMin) vMin = s.v;
    if (s.v > vMax) vMax = s.v;
    sumV += s.v;
    sumV2 += s.v * s.v;
    const ia = Math.abs(s.iMa);
    if (ia > iPeakMa) iPeakMa = ia;
    sumP += s.pMw;
  }
  const n = samples.length;
  const meanV = sumV / n;
  const mid = 0.5 * (vMin + vMax);
  let hiCount = 0;
  const crossings = [];
  if (vMax - vMin > 0.12) {
    for (let i = 0; i < n; i++) {
      if (samples[i].v > mid) hiCount++;
      if (i > 0 && samples[i - 1].v <= mid && samples[i].v > mid) {
        crossings.push(samples[i].t);
      }
    }
  }
  let freqHz = 0;
  if (crossings.length >= 2) {
    const dtAvg = (crossings[crossings.length - 1] - crossings[0]) / (crossings.length - 1);
    if (dtAvg > 1e-5) freqHz = 1 / dtAvg;
  }
  const dutyPct = vMax - vMin > 0.12 ? (hiCount / n) * 100 : 0;

  // High-frequency noise estimator using jump-rejected 2nd-difference RMS (captures noise on PWM plateaus too!)
  let noiseRmsV = 0;
  if (n >= 6) {
    const SQRT6 = Math.sqrt(6);
    const edgeCut = Math.max(1.2, (vMax - vMin) * 0.42);
    const diffs = [];
    for (let i = 1; i < n - 1; i++) {
      const jump = Math.max(Math.abs(samples[i + 1].v - samples[i].v), Math.abs(samples[i].v - samples[i - 1].v));
      if (jump > edgeCut) continue;
      const d2 = Math.abs(samples[i + 1].v - 2 * samples[i].v + samples[i - 1].v) / SQRT6;
      diffs.push(d2);
    }
    if (diffs.length >= 4) {
      diffs.sort((a, b) => a - b);
      // 75th percentile / 1.1503 estimates Gaussian sigma accurately even if half the duty cycle is GND-clamped
      const q75 = diffs[Math.floor(diffs.length * 0.75)] || 0;
      noiseRmsV = q75 / 1.1503;
    }
  }
  const acRms = Math.sqrt(Math.max(0, sumV2 / n - meanV * meanV));
  const sigRef = Math.max(acRms, Math.abs(meanV) * 0.5, 0.05);
  const snrDb = noiseRmsV > 1e-5 ? Math.max(-10, Math.min(96, 20 * Math.log10(sigRef / noiseRmsV))) : 96;

  return {
    vpp: Math.max(0, vMax - vMin),
    vrms: Math.sqrt(sumV2 / n),
    vMin,
    vMax,
    iPeakMa,
    freqHz,
    dutyPct,
    avgPowerMw: sumP / n,
    trigLevel: mid,
    noiseRmsMv: noiseRmsV * 1000,
    snrDb,
  };
}

/**
 * Draws the Lab-Grade Dual/Tri-Trace Triggered DSO + Phosphor Persistence + Interactive Scrubber.
 */
export function drawComponentDso(canvas, allSamples, opts) {
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  const {
    windowLen = 80,
    acqMode = "auto",
    trigSlope = "rising",
    trigLevelV = null,
    cursorU = null,
    dragStartU = null,
    refNetName = "",
    netHistory = [],
    darkScope = true,
    persistTrails = [],
    frozenWindow = null,
  } = opts;

  const pal = scopePalette(darkScope);
  paintScopeBackdrop(ctx, w, h, pal);

  const padL = 44 * dpr;
  const padR = 44 * dpr;
  const padT = 16 * dpr;
  const padB = 20 * dpr;
  const pw = w - padL - padR;
  const ph = h - padT - padB;

  // Tektronix-inspired 10×6 precision graticule
  ctx.lineWidth = 1;
  for (let i = 0; i <= 10; i++) {
    const x = Math.round(padL + (pw * i) / 10) + 0.5;
    ctx.strokeStyle = i === 5 ? pal.gridMajor : pal.grid;
    ctx.beginPath();
    ctx.moveTo(x, padT);
    ctx.lineTo(x, padT + ph);
    ctx.stroke();
  }
  for (let j = 0; j <= 6; j++) {
    const y = Math.round(padT + (ph * j) / 6) + 0.5;
    ctx.strokeStyle = j === 3 ? pal.gridMajor : pal.grid;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + pw, y);
    ctx.stroke();
  }

  // Minor center-axis vernier calibration ticks (horizontal & vertical)
  ctx.strokeStyle = pal.gridMajor;
  const midY = padT + ph * 0.5;
  const midX = padL + pw * 0.5;
  for (let k = 0; k <= 50; k++) {
    const x = padL + (pw * k) / 50;
    ctx.beginPath();
    ctx.moveTo(x, midY - 2.2 * dpr);
    ctx.lineTo(x, midY + 2.2 * dpr);
    ctx.stroke();
  }
  for (let k = 0; k <= 30; k++) {
    const y = padT + (ph * k) / 30;
    ctx.beginPath();
    ctx.moveTo(midX - 2.2 * dpr, y);
    ctx.lineTo(midX + 2.2 * dpr, y);
    ctx.stroke();
  }

  // Outer bezel hairline
  ctx.strokeStyle = pal.gridMajor;
  ctx.strokeRect(padL, padT, pw, ph);

  const trigRes = frozenWindow
    ? { window: frozenWindow, triggered: true, trigLevelV: trigLevelV ?? 0, trigIdx: Math.floor(frozenWindow.length * 0.25) }
    : resolveTriggerWindow(allSamples, windowLen, acqMode, trigSlope, trigLevelV);

  const samples = trigRes.window;
  if (!samples || samples.length < 2) {
    return { sampled: null, trigRes, vMin: 0, vMax: 5 };
  }

  let vMin = Infinity, vMax = -Infinity, iMin = Infinity, iMax = -Infinity;
  const refVals = refNetName && netHistory.length > 0
    ? samples.map((s) => {
        let best = 0;
        let bestDt = Infinity;
        for (let k = netHistory.length - 1; k >= 0; k--) {
          const dt = Math.abs(netHistory[k].t - s.t);
          if (dt < bestDt) {
            bestDt = dt;
            best = netHistory[k].volts[refNetName] ?? 0;
            if (dt < 0.0005) break;
          }
        }
        return best;
      })
    : null;

  for (let idx = 0; idx < samples.length; idx++) {
    const s = samples[idx];
    if (s.v < vMin) vMin = s.v;
    if (s.v > vMax) vMax = s.v;
    if (refVals) {
      if (refVals[idx] < vMin) vMin = refVals[idx];
      if (refVals[idx] > vMax) vMax = refVals[idx];
    }
    if (s.iMa < iMin) iMin = s.iMa;
    if (s.iMa > iMax) iMax = s.iMa;
  }

  // Keep user-specified trigger level nicely visible in scale when within reasonable range
  if (trigLevelV !== null && trigLevelV !== undefined && Number.isFinite(trigLevelV)) {
    if (trigLevelV < vMin) vMin = trigLevelV;
    if (trigLevelV > vMax) vMax = trigLevelV;
  }

  const vPad = Math.max(0.45, (vMax - vMin) * 0.22);
  vMin -= vPad;
  vMax += vPad;

  const iPad = Math.max(2.0, (iMax - iMin) * 0.24);
  iMin -= iPad;
  iMax += iPad;

  const mapX = (idx, len = samples.length) => padL + (idx / Math.max(1, len - 1)) * pw;
  const mapV = (v) => padT + ((vMax - v) / Math.max(1e-6, vMax - vMin)) * ph;
  const mapI = (im) => padT + ((iMax - im) / Math.max(1e-6, iMax - iMin)) * ph;

  // 1. Phosphor Persistence Afterglow Trails (visualizes thermal noise spread, EMI & jitter!)
  if (persistTrails && persistTrails.length > 0) {
    const count = persistTrails.length;
    for (let tIdx = 0; tIdx < count; tIdx++) {
      const trail = persistTrails[tIdx];
      if (!trail || trail.length < 2) continue;
      const alpha = 0.05 + (tIdx / Math.max(1, count)) * 0.22;
      ctx.save();
      ctx.globalAlpha = alpha;
      ctx.strokeStyle = pal.ch1;
      ctx.lineWidth = 1.3 * dpr;
      ctx.beginPath();
      for (let i = 0; i < trail.length; i++) {
        const x = mapX(i, trail.length);
        const y = mapV(trail[i].v);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
      ctx.restore();
    }
  }

  // 2. Trigger Level Reference Line + Left Chevron + Top Trigger-Time Marker (▼ T)
  const showTrigOverlay = acqMode !== "auto" || (trigLevelV !== null && trigLevelV !== undefined);
  if (showTrigOverlay) {
    const ty = Math.max(padT + 2, Math.min(padT + ph - 2, mapV(trigRes.trigLevelV)));
    ctx.save();
    ctx.setLineDash([4 * dpr, 3.5 * dpr]);
    ctx.strokeStyle = pal.trigSoft;
    ctx.lineWidth = 1.2 * dpr;
    ctx.beginPath();
    ctx.moveTo(padL, ty);
    ctx.lineTo(padL + pw, ty);
    ctx.stroke();
    ctx.restore();

    // Left amber trigger level arrow
    ctx.fillStyle = pal.trig;
    ctx.beginPath();
    ctx.moveTo(padL - 6 * dpr, ty - 3.5 * dpr);
    ctx.lineTo(padL + 1 * dpr, ty);
    ctx.lineTo(padL - 6 * dpr, ty + 3.5 * dpr);
    ctx.closePath();
    ctx.fill();

    // Compact right-inside trigger voltage badge
    const tLabel = `T ${trigRes.trigLevelV.toFixed(2)}V`;
    ctx.font = `600 condensed ${8.5 * dpr}px ${FIGURES}`;
    const tw = ctx.measureText(tLabel).width + 8 * dpr;
    ctx.fillStyle = pal.tone("ground", 0.88, dark);
    ctx.strokeStyle = pal.trigSoft;
    ctx.lineWidth = 1;
    const bx = padL + pw - tw - 4 * dpr;
    const by = Math.max(padT + 2 * dpr, Math.min(padT + ph - 14 * dpr, ty - 7 * dpr));
    ctx.fillRect(bx, by, tw, 13 * dpr);
    ctx.strokeRect(bx, by, tw, 13 * dpr);
    ctx.fillStyle = pal.trig;
    ctx.fillText(tLabel, bx + 4 * dpr, by + 9.5 * dpr);

    // Top pre-trigger horizontal time marker (▼ at 25%)
    const tx = padL + pw * 0.25;
    ctx.fillStyle = pal.trig;
    ctx.beginPath();
    ctx.moveTo(tx - 3.5 * dpr, padT - 5 * dpr);
    ctx.lineTo(tx + 3.5 * dpr, padT - 5 * dpr);
    ctx.lineTo(tx, padT + 1 * dpr);
    ctx.closePath();
    ctx.fill();
  }

  // 3. CH3 Optional Reference Net Voltage Trace (Emerald)
  if (refVals) {
    ctx.save();
    ctx.strokeStyle = pal.ch3;
    ctx.lineWidth = 1.65 * dpr;
    ctx.setLineDash([5 * dpr, 2.5 * dpr]);
    ctx.beginPath();
    refVals.forEach((rv, idx) => {
      const x = mapX(idx);
      const y = mapV(rv);
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.stroke();
    ctx.restore();
  }

  // 4. CH2 Current Trace (Cyan / Cobalt with subtle phosphor glow)
  ctx.save();
  if (pal.dark) {
    ctx.shadowColor = pal.ch2Glow;
    ctx.shadowBlur = 5 * dpr;
  }
  ctx.strokeStyle = pal.ch2;
  ctx.lineWidth = 1.7 * dpr;
  ctx.lineJoin = "round";
  ctx.beginPath();
  samples.forEach((s, idx) => {
    const x = mapX(idx);
    const y = mapI(s.iMa);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.stroke();
  ctx.restore();

  // 5. CH1 Voltage Trace (Coral-Vermilion with smooth area gradient + phosphor glow)
  const ch1Grad = ctx.createLinearGradient(0, padT, 0, padT + ph);
  ch1Grad.addColorStop(0, pal.ch1FillTop);
  ch1Grad.addColorStop(1, pal.ch1FillBot);
  ctx.beginPath();
  samples.forEach((s, idx) => {
    const x = mapX(idx);
    const y = mapV(s.v);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.lineTo(mapX(samples.length - 1), padT + ph);
  ctx.lineTo(mapX(0), padT + ph);
  ctx.closePath();
  ctx.fillStyle = ch1Grad;
  ctx.fill();

  ctx.save();
  if (pal.dark) {
    ctx.shadowColor = pal.ch1Glow;
    ctx.shadowBlur = 6 * dpr;
  }
  ctx.strokeStyle = pal.ch1;
  ctx.lineWidth = 2.1 * dpr;
  ctx.lineJoin = "round";
  ctx.beginPath();
  samples.forEach((s, idx) => {
    const x = mapX(idx);
    const y = mapV(s.v);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.stroke();
  ctx.restore();

  // Y-Axis Labels (Left: Volts CH1, Right: mA CH2)
  ctx.font = `600 condensed ${9 * dpr}px ${FIGURES}`;
  ctx.fillStyle = pal.ch1;
  ctx.fillText(`${vMax.toFixed(1)}V`, 4 * dpr, padT + 8 * dpr);
  ctx.fillText(`${vMin.toFixed(1)}V`, 4 * dpr, padT + ph);

  ctx.fillStyle = pal.ch2;
  const rX = padL + pw + 4 * dpr;
  ctx.fillText(`${iMax.toFixed(0)}mA`, rX, padT + 8 * dpr);
  ctx.fillText(`${iMin.toFixed(0)}mA`, rX, padT + ph);

  // X-Axis Time Span
  const t0 = samples[0].t;
  const t1 = samples[samples.length - 1].t;
  ctx.fillStyle = pal.inkMuted;
  ctx.fillText(`${(t0 * 1000).toFixed(0)}ms`, padL, h - 5 * dpr);
  ctx.fillText(`Δ${((t1 - t0) * 1000).toFixed(0)}ms`, padL + pw * 0.44, h - 5 * dpr);
  ctx.fillText(`${(t1 * 1000).toFixed(0)}ms`, padL + pw - 34 * dpr, h - 5 * dpr);

  // Interactive Sample Scrubber / Delta Measurement Cursor
  let sampled = null;
  if (cursorU !== null && cursorU >= 0 && cursorU <= 1) {
    const frac = Math.min(1, Math.max(0, (cursorU * w - padL) / pw));
    const idx = Math.min(samples.length - 1, Math.max(0, Math.round(frac * (samples.length - 1))));
    const s = samples[idx];
    const cx = mapX(idx);
    const vy = mapV(s.v);
    const iy = mapI(s.iMa);

    let delta = null;
    if (dragStartU !== null) {
      const f0 = Math.min(1, Math.max(0, (dragStartU * w - padL) / pw));
      const idx0 = Math.min(samples.length - 1, Math.max(0, Math.round(f0 * (samples.length - 1))));
      const x0 = mapX(idx0);
      ctx.fillStyle = pal.cursorBg;
      ctx.fillRect(Math.min(x0, cx), padT, Math.abs(cx - x0), ph);
      ctx.strokeStyle = pal.ink;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(x0, padT);
      ctx.lineTo(x0, padT + ph);
      ctx.stroke();
      const s0 = samples[idx0];
      delta = { dtMs: (s.t - s0.t) * 1000, dv: s.v - s0.v };
    }

    ctx.strokeStyle = pal.ink;
    ctx.lineWidth = 1 * dpr;
    ctx.beginPath();
    ctx.moveTo(cx, padT);
    ctx.lineTo(cx, padT + ph);
    ctx.stroke();

    ctx.fillStyle = pal.ch1;
    ctx.beginPath(); ctx.arc(cx, vy, 3.8 * dpr, 0, Math.PI * 2); ctx.fill();
    ctx.fillStyle = pal.ch2;
    ctx.beginPath(); ctx.arc(cx, iy, 3.4 * dpr, 0, Math.PI * 2); ctx.fill();
    let refV = null;
    if (refVals) {
      refV = refVals[idx];
      ctx.fillStyle = pal.ch3;
      ctx.beginPath(); ctx.arc(cx, mapV(refV), 3.4 * dpr, 0, Math.PI * 2); ctx.fill();
    }
    sampled = { ...s, delta, refV, refNetName };
  }

  return { sampled, trigRes, vMin, vMax, windowSamples: samples };
}

/**
 * Draws the Component-Specific Secondary Characteristic Sampler Graph
 * styled in precision dark OLED lab instrument aesthetic (or light paper if selected).
 */
export function drawCharacteristicGraph(canvas, comp, samples, acSweep, frame, darkScope = true) {
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  const pal = scopePalette(darkScope);
  paintScopeBackdrop(ctx, w, h, pal);

  const padL = 42 * dpr, padR = 16 * dpr, padT = 16 * dpr, padB = 22 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;

  const drawAxes = (xLabel, yLabel) => {
    ctx.strokeStyle = pal.grid;
    ctx.lineWidth = 1;
    for (let i = 0; i <= 4; i++) {
      const y = Math.round(padT + (ph * i) / 4) + 0.5;
      ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
    }
    for (let i = 0; i <= 6; i++) {
      const x = Math.round(padL + (pw * i) / 6) + 0.5;
      ctx.beginPath(); ctx.moveTo(x, padT); ctx.lineTo(x, padT + ph); ctx.stroke();
    }
    ctx.strokeStyle = pal.gridMajor;
    ctx.beginPath();
    ctx.moveTo(padL, padT);
    ctx.lineTo(padL, padT + ph);
    ctx.lineTo(padL + pw, padT + ph);
    ctx.stroke();
    ctx.font = `600 condensed ${9 * dpr}px ${FIGURES}`;
    ctx.fillStyle = pal.inkMuted;
    ctx.fillText(yLabel, 4 * dpr, padT + 8 * dpr);
    ctx.fillText(xLabel, padL + pw - 52 * dpr, h - 5 * dpr);
  };

  const curState = frame?.component_states?.[comp.id];

  // 1. LED / Diode: Shockley I-V Exponential Curve + Glowing Q-Point
  if (comp.kind === "led" || comp.kind === "diode") {
    drawAxes("Vf (V)", "If (mA)");
    const vf = comp.params.primary_value || 2.1;
    const vMax = Math.max(vf + 1.2, 4.0);
    const iMax = 80;
    const nVt = Math.max(0.035, 0.02585 * Math.min(6.5, Math.max(1.2, vf / 0.36)));
    const isVal = 20 / Math.exp(vf / nVt);

    ctx.strokeStyle = pal.ch2;
    ctx.lineWidth = 1.9 * dpr;
    ctx.beginPath();
    for (let k = 0; k <= 80; k++) {
      const v = (k / 80) * vMax;
      const iMa = Math.min(iMax, isVal * (Math.exp(Math.min(v, vf + 0.45) / nVt) - 1));
      const x = padL + (v / vMax) * pw;
      const y = padT + (1 - iMa / iMax) * ph;
      if (k === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.stroke();

    const vx = padL + (vf / vMax) * pw;
    ctx.save();
    ctx.setLineDash([3 * dpr, 3 * dpr]);
    ctx.strokeStyle = pal.trigSoft;
    ctx.beginPath(); ctx.moveTo(vx, padT); ctx.lineTo(vx, padT + ph); ctx.stroke();
    ctx.restore();
    ctx.fillStyle = pal.trig;
    ctx.fillText(`Vf=${vf.toFixed(1)}V`, vx + 4 * dpr, padT + 10 * dpr);

    if (curState) {
      const vOp = Math.max(0, Math.min(vMax, curState.voltage_drop_v));
      const iOp = Math.max(0, Math.min(iMax, curState.current_a * 1000));
      const ox = padL + (vOp / vMax) * pw;
      const oy = padT + (1 - iOp / iMax) * ph;
      ctx.fillStyle = pal.ch1Glow;
      ctx.beginPath(); ctx.arc(ox, oy, 9.5 * dpr, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = pal.ch1;
      ctx.beginPath(); ctx.arc(ox, oy, 4 * dpr, 0, Math.PI * 2); ctx.fill();
      ctx.fillText(`Q(${vOp.toFixed(2)}V, ${iOp.toFixed(1)}mA)`, Math.min(ox + 8 * dpr, padL + pw - 98 * dpr), Math.max(oy - 6 * dpr, padT + 12 * dpr));
    }
    return { title: comp.kind === "led" ? "Shockley LED I–V Curve" : "Diode I–V Characteristic", subtitle: `Vf ${vf.toFixed(2)}V · Live Q-Point` };
  }

  // 2. MOSFET / BJT: Family I-V Output Curves + Live Switching Locus
  if (comp.kind === "mosfet_n" || comp.kind === "mosfet_p" || comp.kind === "bjt_npn") {
    drawAxes("Vds (V)", "Ids (mA)");
    const vMax = 12.5;
    const iMax = Math.max(260, ...(samples.map((s) => Math.abs(s.iMa) * 1.25)));
    const vth = comp.params.primary_value || 2.0;
    const kn = comp.params.gain || 1.0;

    const vgsLevels = [vth + 0.6, vth + 1.4, vth + 2.5];
    ctx.strokeStyle = pal.gridMajor;
    ctx.lineWidth = 1.15 * dpr;
    for (const vg of vgsLevels) {
      const vov = Math.max(0.1, vg - vth);
      ctx.beginPath();
      for (let k = 0; k <= 60; k++) {
        const vds = (k / 60) * vMax;
        const idsA = vds < vov ? kn * (vov * vds - 0.5 * vds * vds) : 0.5 * kn * vov * vov * (1 + 0.02 * vds);
        const im = Math.min(iMax, idsA * 1000);
        const x = padL + (vds / vMax) * pw;
        const y = padT + (1 - im / iMax) * ph;
        if (k === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      }
      ctx.stroke();
    }

    if (samples.length > 2) {
      ctx.strokeStyle = pal.ch2;
      ctx.lineWidth = 1.75 * dpr;
      ctx.beginPath();
      samples.slice(-60).forEach((s, idx) => {
        const x = padL + (Math.max(0, Math.min(vMax, s.v)) / vMax) * pw;
        const y = padT + (1 - Math.max(0, Math.min(iMax, s.iMa)) / iMax) * ph;
        if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      });
      ctx.stroke();
    }

    if (curState) {
      const ox = padL + (Math.max(0, Math.min(vMax, curState.voltage_drop_v)) / vMax) * pw;
      const oy = padT + (1 - Math.max(0, Math.min(iMax, curState.current_a * 1000)) / iMax) * ph;
      ctx.fillStyle = pal.ch1Glow;
      ctx.beginPath(); ctx.arc(ox, oy, 9 * dpr, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = pal.ch1;
      ctx.beginPath(); ctx.arc(ox, oy, 4 * dpr, 0, Math.PI * 2); ctx.fill();
    }
    return { title: "Output I–V Load-Line Trajectory", subtitle: `Vth ${vth.toFixed(1)}V · Switching locus` };
  }

  // 3. CMOS Logic Gates & Clocks: Multi-Rail Digital Logic Analyzer
  if (comp.kind.startsWith("logic_") || comp.kind === "clock") {
    const recent = samples.slice(-90);
    const pins = comp.pins.filter((p) => !p.net_name.toUpperCase().startsWith("GND"));
    const lanes = Math.max(1, pins.length);
    const laneH = (h - 24 * dpr) / lanes;

    ctx.font = `600 condensed ${9.5 * dpr}px ${FIGURES}`;
    pins.forEach((pin, idx) => {
      const yBase = 12 * dpr + idx * laneH;
      const yHi = yBase + laneH * 0.24;
      const yLo = yBase + laneH * 0.78;
      ctx.strokeStyle = pal.grid;
      ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(padL, yLo); ctx.lineTo(w - padR, yLo); ctx.stroke();

      const isOut = pin.name === "Y" || pin.name === "+";
      ctx.fillStyle = isOut ? pal.ch1 : pal.ch2;
      ctx.fillText(pin.name, 8 * dpr, yBase + laneH * 0.56);

      if (recent.length > 1) {
        ctx.strokeStyle = isOut ? pal.ch1 : pal.ch2;
        ctx.lineWidth = 1.9 * dpr;
        ctx.beginPath();
        recent.forEach((s, k) => {
          const pv = s.pinVoltages?.[pin.name] ?? s.v;
          const isHi = pv >= 2.2;
          const x = padL + (k / (recent.length - 1)) * (w - padL - padR);
          const y = isHi ? yHi : yLo;
          if (k === 0) ctx.moveTo(x, y);
          else {
            const prevHi = (recent[k - 1].pinVoltages?.[pin.name] ?? recent[k - 1].v) >= 2.2;
            if (prevHi !== isHi) ctx.lineTo(x, prevHi ? yHi : yLo);
            ctx.lineTo(x, y);
          }
        });
        ctx.stroke();
      }
    });
    return { title: "Digital Logic Analyzer Timing", subtitle: "CMOS 2.5V threshold rails" };
  }

  // 4. Op-Amp: Small-Signal AC Bode Gain Response
  if (comp.kind === "op_amp" && acSweep?.length) {
    drawAxes("log Hz", "Gain dB");
    const outNet = comp.pins.find((p) => p.name === "OUT")?.net_name;
    const fMin = Math.log10(acSweep[0].frequency_hz);
    const fMax = Math.log10(acSweep[acSweep.length - 1].frequency_hz);
    const dbMin = -45, dbMax = 25;
    ctx.strokeStyle = pal.ch1;
    ctx.lineWidth = 2.1 * dpr;
    ctx.beginPath();
    let started = false;
    for (const pt of acSweep) {
      const db = outNet ? pt.magnitude_db?.[outNet] : undefined;
      if (db === undefined) continue;
      const x = padL + ((Math.log10(pt.frequency_hz) - fMin) / Math.max(0.01, fMax - fMin)) * pw;
      const y = padT + ((dbMax - Math.max(dbMin, Math.min(dbMax, db))) / (dbMax - dbMin)) * ph;
      if (!started) { ctx.moveTo(x, y); started = true; } else ctx.lineTo(x, y);
    }
    ctx.stroke();
    return { title: "Small-Signal Bode Response", subtitle: `Net ${outNet || "OUT"} · Magnitude (dB)` };
  }

  // 5. Capacitor / Inductor: Reactive V-I Phase Portrait (Lissajous)
  if (comp.kind === "capacitor" || comp.kind === "inductor") {
    drawAxes("V (V)", "I (mA)");
    const recent = samples.slice(-90);
    if (recent.length > 2) {
      let vMin = Infinity, vMax = -Infinity, iMin = Infinity, iMax = -Infinity;
      for (const s of recent) {
        if (s.v < vMin) vMin = s.v;
        if (s.v > vMax) vMax = s.v;
        if (s.iMa < iMin) iMin = s.iMa;
        if (s.iMa > iMax) iMax = s.iMa;
      }
      const vSpan = Math.max(0.5, vMax - vMin) * 1.25;
      const iSpan = Math.max(4, iMax - iMin) * 1.25;
      const vc = 0.5 * (vMin + vMax);
      const ic = 0.5 * (iMin + iMax);

      ctx.strokeStyle = pal.ch2;
      ctx.lineWidth = 1.8 * dpr;
      ctx.beginPath();
      recent.forEach((s, idx) => {
        const x = padL + (0.5 + (s.v - vc) / vSpan) * pw;
        const y = padT + (0.5 - (s.iMa - ic) / iSpan) * ph;
        if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      });
      ctx.stroke();

      const last = recent[recent.length - 1];
      const lx = padL + (0.5 + (last.v - vc) / vSpan) * pw;
      const ly = padT + (0.5 - (last.iMa - ic) / iSpan) * ph;
      ctx.fillStyle = pal.ch1;
      ctx.beginPath(); ctx.arc(lx, ly, 4 * dpr, 0, Math.PI * 2); ctx.fill();
    }
    const energy =
      comp.kind === "capacitor"
        ? 0.5 * comp.params.primary_value * (curState?.voltage_drop_v ?? 0) ** 2 * 1e3
        : 0.5 * comp.params.primary_value * (curState?.current_a ?? 0) ** 2 * 1e3;
    return { title: "Reactive V–I Phase Portrait", subtitle: `Stored E = ${energy.toFixed(3)} mJ` };
  }

  // 6. Default (Resistor / Sources / Switch): Power & Thermal Trajectory
  drawAxes("Time", "Temp °C");
  const recent = samples.slice(-90);
  const maxT = comp.params.thermal?.max_temp_c || 125;
  const yMax = Math.max(maxT * 1.05, ...(recent.map((s) => s.tempC * 1.1)));

  const limY = padT + (1 - (maxT * 0.82) / yMax) * ph;
  ctx.save();
  ctx.setLineDash([4 * dpr, 3 * dpr]);
  ctx.strokeStyle = pal.trigSoft;
  ctx.beginPath(); ctx.moveTo(padL, limY); ctx.lineTo(padL + pw, limY); ctx.stroke();
  ctx.restore();
  ctx.fillStyle = pal.trig;
  ctx.fillText(`Derate ${(maxT * 0.82).toFixed(0)}°C`, padL + 4 * dpr, limY - 3 * dpr);

  if (recent.length > 1) {
    ctx.strokeStyle = pal.ch1;
    ctx.lineWidth = 2 * dpr;
    ctx.beginPath();
    recent.forEach((s, idx) => {
      const x = padL + (idx / (recent.length - 1)) * pw;
      const y = padT + (1 - Math.min(yMax, s.tempC) / yMax) * ph;
      if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    });
    ctx.stroke();

    const pMax = Math.max((comp.params.thermal?.rated_power_w || 0.25) * 1500, ...(recent.map((s) => s.pMw * 1.2)));
    ctx.strokeStyle = pal.ch3;
    ctx.lineWidth = 1.5 * dpr;
    ctx.beginPath();
    recent.forEach((s, idx) => {
      const x = padL + (idx / (recent.length - 1)) * pw;
      const y = padT + (1 - Math.min(pMax, s.pMw) / pMax) * ph;
      if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    });
    ctx.stroke();
  }
  return {
    title: "Thermal & Power Dissipation",
    subtitle: `Rated ${(comp.params.thermal?.rated_power_w ?? 0.25).toFixed(2)}W · Max ${maxT.toFixed(0)}°C`,
  };
}

/**
 * Live Hann-Windowed FFT Harmonic Spectrum, THD % & Noise Floor Analyzer (OLED Dark / Light Lab Theme).
 */
export function drawFftSpectrum(canvas, allSamples, darkScope = true) {
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  const pal = scopePalette(darkScope);
  paintScopeBackdrop(ctx, w, h, pal);

  const padL = 42 * dpr, padR = 16 * dpr, padT = 16 * dpr, padB = 22 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;

  ctx.strokeStyle = pal.grid;
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = Math.round(padT + (ph * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
  }
  for (let i = 0; i <= 6; i++) {
    const x = Math.round(padL + (pw * i) / 6) + 0.5;
    ctx.beginPath(); ctx.moveTo(x, padT); ctx.lineTo(x, padT + ph); ctx.stroke();
  }
  ctx.strokeStyle = pal.gridMajor;
  ctx.beginPath();
  ctx.moveTo(padL, padT); ctx.lineTo(padL, padT + ph); ctx.lineTo(padL + pw, padT + ph);
  ctx.stroke();

  const N = Math.min(128, Math.pow(2, Math.floor(Math.log2(Math.max(16, allSamples.length)))));
  if (allSamples.length < 16) {
    return { title: "FFT Harmonic Spectrum", subtitle: "Collecting samples…" };
  }
  const seg = allSamples.slice(-N);
  const dtAvg = Math.max(1e-5, (seg[seg.length - 1].t - seg[0].t) / (seg.length - 1));
  const fs = 1 / dtAvg;

  let mean = 0;
  for (const s of seg) mean += s.v;
  mean /= N;

  const half = N >> 1;
  const mags = new Float64Array(half);
  let maxMag = 1e-6;
  let peakBin = 1;
  const sortedMags = [];

  for (let k = 1; k < half; k++) {
    let re = 0, im = 0;
    const wStep = (2 * Math.PI * k) / N;
    for (let n = 0; n < N; n++) {
      const hann = 0.5 * (1 - Math.cos((2 * Math.PI * n) / (N - 1)));
      const x = (seg[n].v - mean) * hann;
      const ang = wStep * n;
      re += x * Math.cos(ang);
      im -= x * Math.sin(ang);
    }
    const mag = (2 * Math.hypot(re, im)) / (N * 0.5);
    mags[k] = mag;
    sortedMags.push(mag);
    if (mag > maxMag) {
      maxMag = mag;
      peakBin = k;
    }
  }

  sortedMags.sort((a, b) => a - b);
  const floorMag = sortedMags[Math.floor(sortedMags.length * 0.35)] || 1e-4;
  const floorDb = 20 * Math.log10(Math.max(floorMag, 1e-4));

  const fFund = (peakBin * fs) / N;
  const fNyq = fs * 0.5;
  let harmEnergy = 0;
  for (let hIdx = 2; hIdx <= 6; hIdx++) {
    const b = peakBin * hIdx;
    if (b < half) {
      const m = Math.max(mags[b], b > 1 ? mags[b - 1] : 0, b + 1 < half ? mags[b + 1] : 0);
      harmEnergy += m * m;
    }
  }
  const thdPct = maxMag > 0.02 ? (Math.sqrt(harmEnergy) / maxMag) * 100 : 0;

  const dbMin = -66, dbMax = 14;
  const mapDb = (v) => {
    const db = 20 * Math.log10(Math.max(v, 1e-4));
    const norm = Math.min(1, Math.max(0, (db - dbMin) / (dbMax - dbMin)));
    return padT + (1 - norm) * ph;
  };

  // Noise floor dashed indicator line
  const floorY = mapDb(floorMag);
  ctx.save();
  ctx.setLineDash([3 * dpr, 3 * dpr]);
  ctx.strokeStyle = pal.trigSoft;
  ctx.lineWidth = 1;
  ctx.beginPath(); ctx.moveTo(padL, floorY); ctx.lineTo(padL + pw, floorY); ctx.stroke();
  ctx.restore();

  // Gradient spectral bars + glowing continuous envelope
  const barW = Math.max(1.8 * dpr, (pw / half) * 0.68);
  const barGrad = ctx.createLinearGradient(0, padT, 0, padT + ph);
  barGrad.addColorStop(0, pal.ch2);
  barGrad.addColorStop(1, pal.barFill);

  ctx.beginPath();
  for (let k = 1; k < half; k++) {
    const x = padL + ((k - 1) / Math.max(1, half - 2)) * pw;
    const y = mapDb(mags[k]);
    ctx.fillStyle = k === peakBin ? pal.barPeak : barGrad;
    ctx.fillRect(x - barW * 0.5, y, barW, padT + ph - y);
    if (k === 1) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.strokeStyle = pal.envelope;
  ctx.lineWidth = 1.25 * dpr;
  ctx.stroke();

  const pxPeak = padL + ((peakBin - 1) / Math.max(1, half - 2)) * pw;
  const pyPeak = mapDb(mags[peakBin]);
  ctx.fillStyle = pal.ch1Glow;
  ctx.beginPath(); ctx.arc(pxPeak, pyPeak, 7 * dpr, 0, Math.PI * 2); ctx.fill();
  ctx.fillStyle = pal.barPeak;
  ctx.beginPath(); ctx.arc(pxPeak, pyPeak, 3.4 * dpr, 0, Math.PI * 2); ctx.fill();

  ctx.font = `600 condensed ${9 * dpr}px ${FIGURES}`;
  ctx.fillStyle = pal.inkMuted;
  ctx.fillText(`+14dB`, 3 * dpr, padT + 8 * dpr);
  ctx.fillText(`-66dB`, 3 * dpr, padT + ph);
  ctx.fillText(`0Hz`, padL, h - 5 * dpr);
  ctx.fillText(`${(fNyq * 0.5).toFixed(0)}Hz`, padL + pw * 0.45, h - 5 * dpr);
  ctx.fillText(`${fNyq.toFixed(0)}Hz`, padL + pw - 32 * dpr, h - 5 * dpr);

  ctx.fillStyle = pal.barPeak;
  ctx.fillText(`f₁ ${fFund.toFixed(1)}Hz`, Math.min(padL + pw - 74 * dpr, pxPeak + 7 * dpr), Math.max(padT + 10 * dpr, pyPeak - 3 * dpr));
  ctx.fillStyle = pal.trig;
  ctx.fillText(`Floor ${floorDb.toFixed(0)}dBV`, padL + pw - 72 * dpr, Math.max(padT + 12 * dpr, floorY - 3 * dpr));

  return {
    title: "FFT Harmonic Spectrum (Hann)",
    subtitle: `f₁ ${fFund.toFixed(1)}Hz · THD ${thdPct.toFixed(1)}% · Floor ${floorDb.toFixed(0)}dBV`,
  };
}


/**
 * Draws an AC Bode Transfer Function plot (Gain dB solid + Phase deg dashed) across logarithmic decades.
 */
export function drawBodePlot(canvas, bode, darkScope = true) {
  if (!canvas) return;
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  const pal = scopePalette(darkScope);
  paintScopeBackdrop(ctx, w, h, pal);

  const pts = bode?.points || [];
  if (pts.length < 2) {
    ctx.font = `600 condensed ${10 * dpr}px ${FIGURES}`;
    ctx.fillStyle = pal.inkMuted;
    ctx.fillText("No AC transfer points available", 14 * dpr, h * 0.5);
    return;
  }

  const padL = 38 * dpr, padR = 32 * dpr, padT = 14 * dpr, padB = 20 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;
  const logMin = Math.log10(Math.max(1, pts[0].freq_hz));
  const logMax = Math.log10(Math.max(10, pts[pts.length - 1].freq_hz));

  let magMin = -60, magMax = 10;
  for (const p of pts) {
    if (p.mag_db > magMax - 4) magMax = Math.ceil((p.mag_db + 6) / 10) * 10;
    if (p.mag_db < magMin) magMin = Math.max(-90, Math.floor(p.mag_db / 10) * 10);
  }
  const mapX = (f) => padL + ((Math.log10(Math.max(1, f)) - logMin) / Math.max(0.1, logMax - logMin)) * pw;
  const mapMag = (db) => padT + (1 - (Math.max(magMin, Math.min(magMax, db)) - magMin) / Math.max(1, magMax - magMin)) * ph;
  const mapPhase = (deg) => padT + (1 - (Math.max(-180, Math.min(180, deg)) + 180) / 360) * ph;

  // Grid (horizontal + log decades)
  ctx.strokeStyle = pal.grid;
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = Math.round(padT + (ph * i) / 4) + 0.5;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
  }
  const startDec = Math.ceil(logMin);
  const endDec = Math.floor(logMax);
  ctx.font = `600 condensed ${8.5 * dpr}px ${FIGURES}`;
  ctx.fillStyle = pal.inkMuted;
  for (let d = startDec; d <= endDec; d++) {
    const f = Math.pow(10, d);
    const x = Math.round(mapX(f)) + 0.5;
    ctx.beginPath(); ctx.moveTo(x, padT); ctx.lineTo(x, padT + ph); ctx.stroke();
    const lbl = f >= 1e6 ? `${f / 1e6}M` : f >= 1e3 ? `${f / 1e3}k` : `${f}`;
    ctx.fillText(lbl, x - 7 * dpr, h - 5 * dpr);
  }

  // 0 dB reference hairline
  if (0 >= magMin && 0 <= magMax) {
    const y0 = Math.round(mapMag(0)) + 0.5;
    ctx.strokeStyle = pal.gridMajor;
    ctx.setLineDash([3 * dpr, 3 * dpr]);
    ctx.beginPath(); ctx.moveTo(padL, y0); ctx.lineTo(padL + pw, y0); ctx.stroke();
    ctx.setLineDash([]);
  }

  // Phase curve (dashed amber)
  ctx.strokeStyle = pal.trig;
  ctx.lineWidth = 1.2 * dpr;
  ctx.setLineDash([4 * dpr, 3 * dpr]);
  ctx.beginPath();
  pts.forEach((p, idx) => {
    const x = mapX(p.freq_hz), y = mapPhase(p.phase_deg);
    if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.stroke();
  ctx.setLineDash([]);

  // Gain curve (solid cyan/vermilion with subtle under-fill)
  ctx.beginPath();
  pts.forEach((p, idx) => {
    const x = mapX(p.freq_hz), y = mapMag(p.mag_db);
    if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.strokeStyle = pal.ch2;
  ctx.lineWidth = 2.0 * dpr;
  ctx.stroke();

  // -3dB bandwidth marker
  if (bode.bandwidth_3db_hz) {
    const bx = mapX(bode.bandwidth_3db_hz);
    const by = mapMag(bode.dc_gain_db - 3);
    ctx.strokeStyle = pal.barPeak;
    ctx.lineWidth = 1.1 * dpr;
    ctx.setLineDash([2 * dpr, 2 * dpr]);
    ctx.beginPath(); ctx.moveTo(bx, padT); ctx.lineTo(bx, padT + ph); ctx.stroke();
    ctx.setLineDash([]);
    ctx.fillStyle = pal.barPeak;
    ctx.beginPath(); ctx.arc(bx, by, 3.2 * dpr, 0, Math.PI * 2); ctx.fill();
  }

  // Axis edge labels
  ctx.fillStyle = pal.ch2;
  ctx.fillText(`${magMax.toFixed(0)}dB`, 3 * dpr, padT + 8 * dpr);
  ctx.fillText(`${magMin.toFixed(0)}dB`, 3 * dpr, padT + ph);
  ctx.fillStyle = pal.trig;
  ctx.fillText(`+180°`, padL + pw + 3 * dpr, padT + 8 * dpr);
  ctx.fillText(`-180°`, padL + pw + 3 * dpr, padT + ph);
}

export const BENCH_CHANNEL_COLORS = [tone("copper"), tone("brass"), tone("verdigris"), tone("cobalt")];

/**
 * Draws the collapsible Multi-Channel Logic & Analog Scope Bench (1..4 synchronized live circuit nets).
 */
export function drawMultiNetScopeBench(canvas, channels, netHistory, opts = {}) {
  if (!canvas) return null;
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  ctx.fillStyle = tone("void");
  ctx.fillRect(0, 0, w, h);

  if (!channels || channels.length === 0) {
    ctx.font = `600 condensed ${11 * dpr}px ${FIGURES}`;
    ctx.fillStyle = tone("ink-3");
    ctx.fillText("Select 1–4 circuit nets above to watch synchronized real-time waveforms", 16 * dpr, h * 0.52);
    return null;
  }

  const n = channels.length;
  const overlay = Boolean(opts.overlay);
  const padL = 78 * dpr;
  const padR = 92 * dpr;
  const pw = Math.max(40, w - padL - padR);
  const laneH = overlay ? h : h / n;
  const slice = (Array.isArray(netHistory) ? netHistory : []).slice(-160);

  // Vertical time grid
  ctx.strokeStyle = tone("light", 0.11);
  ctx.lineWidth = 1;
  for (let i = 0; i <= 10; i++) {
    const gx = Math.round(padL + (pw * i) / 10) + 0.5;
    ctx.beginPath(); ctx.moveTo(gx, 0); ctx.lineTo(gx, h); ctx.stroke();
  }

  // Shared vertical bounds when overlaid
  let sharedMin = Infinity, sharedMax = -Infinity;
  if (overlay && slice.length > 0) {
    for (const netName of channels) {
      for (const s of slice) {
        const v = s?.volts?.[netName] ?? 0;
        if (v < sharedMin) sharedMin = v;
        if (v > sharedMax) sharedMax = v;
      }
    }
    const span = Math.max(0.5, sharedMax - sharedMin);
    sharedMin -= span * 0.14;
    sharedMax += span * 0.14;
  }

  channels.forEach((netName, idx) => {
    const y0 = overlay ? 0 : idx * laneH;
    const col = BENCH_CHANNEL_COLORS[idx % BENCH_CHANNEL_COLORS.length];
    if (!overlay && idx > 0) {
      ctx.strokeStyle = tone("light", 0.18);
      ctx.beginPath();
      ctx.moveTo(0, Math.round(y0) + 0.5);
      ctx.lineTo(w, Math.round(y0) + 0.5);
      ctx.stroke();
    }

    const vals = slice.map((s) => (s?.volts?.[netName] ?? 0));
    let vmin = 0, vmax = 5;
    if (overlay && Number.isFinite(sharedMin) && Number.isFinite(sharedMax)) {
      vmin = sharedMin;
      vmax = sharedMax;
    } else if (vals.length > 0) {
      vmin = Infinity; vmax = -Infinity;
      for (const v of vals) {
        if (v < vmin) vmin = v;
        if (v > vmax) vmax = v;
      }
      const span = Math.max(0.5, vmax - vmin);
      vmin -= span * 0.14;
      vmax += span * 0.14;
    }

    // Left channel tag
    const tagRowY = overlay ? (16 + idx * 18) * dpr : y0 + laneH * 0.44;
    ctx.fillStyle = col;
    ctx.font = `700 condensed ${9.5 * dpr}px ${FIGURES}`;
    ctx.fillText(`CH${idx + 1}`, 8 * dpr, tagRowY);
    ctx.fillStyle = tone("ink-2");
    ctx.font = `600 condensed ${9.5 * dpr}px ${FIGURES}`;
    ctx.fillText(netName.slice(0, 9), overlay ? 34 * dpr : 8 * dpr, overlay ? tagRowY : y0 + laneH * 0.78);

    if (vals.length >= 2) {
      const top = y0 + (overlay ? 14 : 5) * dpr;
      const usable = Math.max(8, laneH - (overlay ? 22 : 10) * dpr);
      ctx.beginPath();
      vals.forEach((v, k) => {
        const x = padL + (k / (vals.length - 1)) * pw;
        const y = top + (1 - (v - vmin) / Math.max(1e-4, vmax - vmin)) * usable;
        if (k === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
      });
      ctx.strokeStyle = col;
      ctx.lineWidth = 1.65 * dpr;
      ctx.stroke();

      const lastV = vals[vals.length - 1];
      let rawMin = Infinity, rawMax = -Infinity;
      for (const v of vals) {
        if (v < rawMin) rawMin = v;
        if (v > rawMax) rawMax = v;
      }
      const vpp = rawMax - rawMin;
      const rightY = overlay ? tagRowY : y0 + laneH * 0.44;
      ctx.fillStyle = overlay ? col : tone("ink");
      ctx.font = `700 condensed ${9.5 * dpr}px ${FIGURES}`;
      ctx.fillText(`${lastV >= 0 ? "+" : ""}${lastV.toFixed(2)}V`, padL + pw + 8 * dpr, rightY);
      if (!overlay) {
        ctx.fillStyle = tone("ink-3");
        ctx.font = `500 condensed ${8.5 * dpr}px ${FIGURES}`;
        ctx.fillText(`pp ${vpp.toFixed(2)}V`, padL + pw + 8 * dpr, y0 + laneH * 0.78);
      }
    }
  });

  // Dual measurement cursors (T1 & T2) with Δt, 1/Δt, and CH1 ΔV readout
  let readout = null;
  if (opts.cursors?.enabled && slice.length >= 2) {
    const t1 = Math.max(0, Math.min(1, opts.cursors.t1 ?? 0.25));
    const t2 = Math.max(0, Math.min(1, opts.cursors.t2 ?? 0.75));
    const x1 = padL + t1 * pw;
    const x2 = padL + t2 * pw;

    // Shaded delta band between cursors
    ctx.fillStyle = tone("light", 0.05);
    ctx.fillRect(Math.min(x1, x2), 0, Math.abs(x2 - x1), h);

    for (const [cx, lbl, color] of [[x1, "T1", tone("ink")], [x2, "T2", tone("copper")]]) {
      ctx.save();
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.2 * dpr;
      ctx.setLineDash([4 * dpr, 3 * dpr]);
      ctx.beginPath();
      ctx.moveTo(Math.round(cx) + 0.5, 0);
      ctx.lineTo(Math.round(cx) + 0.5, h);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.fillStyle = color;
      ctx.fillRect(cx - 10 * dpr, 2 * dpr, 20 * dpr, 13 * dpr);
      ctx.fillStyle = tone("on-ink");
      ctx.font = `700 condensed ${8.5 * dpr}px ${FIGURES}`;
      ctx.fillText(lbl, cx - 6 * dpr, 11.5 * dpr);
      ctx.restore();
    }

    const i1 = Math.min(slice.length - 1, Math.round(t1 * (slice.length - 1)));
    const i2 = Math.min(slice.length - 1, Math.round(t2 * (slice.length - 1)));
    const s1 = slice[i1], s2 = slice[i2];
    const ch0 = channels[0];
    const v1 = s1?.volts?.[ch0] ?? 0;
    const v2 = s2?.volts?.[ch0] ?? 0;
    const dt = Math.abs((s2?.t ?? i2 * 0.002) - (s1?.t ?? i1 * 0.002));
    readout = { dt, freq: dt > 1e-6 ? 1 / dt : 0, dv: v2 - v1, v1, v2, net: ch0 };
  }
  return readout;
}

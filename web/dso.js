/**
 * Precision Digital Storage Oscilloscope (DSO), Interactive Signal Sampler,
 * and Component-Specific Characteristic Curve Renderers.
 */

const PAPER = "#fbfbf9";
const GRID = "#e8e8e3";
const GRID_MAJOR = "#d6d6d0";
const INK = "#1a1a1a";
const INK_MUTED = "#787873";
const VERMILION = "#dc3826";
const COBALT = "#1d4ed8";
const EMERALD = "#15803d";

function prepCanvas(canvas) {
  const rect = canvas.parentElement.getBoundingClientRect();
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(120, Math.round(rect.width * dpr));
  const h = Math.max(80, Math.round(rect.height * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  return { ctx: canvas.getContext("2d"), w, h, dpr };
}

/**
 * Finds a stable trigger alignment index in `samples` using CH1 voltage crossing midpoint.
 */
function findTriggerWindow(samples, windowLen, trigMode) {
  if (samples.length <= windowLen) return samples;
  if (trigMode === "auto") return samples.slice(-windowLen);

  let vMin = Infinity;
  let vMax = -Infinity;
  for (const s of samples) {
    if (s.v < vMin) vMin = s.v;
    if (s.v > vMax) vMax = s.v;
  }
  const mid = 0.5 * (vMin + vMax);
  const span = vMax - vMin;
  if (span < 0.08) return samples.slice(-windowLen);

  // Search backwards for clean rising or falling edge leaving room for a full window
  const preTrig = Math.floor(windowLen * 0.25);
  const maxStart = samples.length - windowLen;
  for (let i = maxStart + preTrig; i > preTrig; i--) {
    const prev = samples[i - 1].v;
    const curr = samples[i].v;
    const crossed =
      trigMode === "rising"
        ? prev <= mid && curr > mid
        : prev >= mid && curr < mid;
    if (crossed) {
      const start = Math.max(0, i - preTrig);
      return samples.slice(start, start + windowLen);
    }
  }
  return samples.slice(-windowLen);
}

/**
 * Computes DSO summary metrics (Vpp, Vrms, Ipeak, estimated freq, average power).
 */
export function computeDsoStats(samples) {
  if (!samples || samples.length === 0) {
    return { vpp: 0, vrms: 0, iPeakMa: 0, freqHz: 0, avgPowerMw: 0, trigLevel: 0 };
  }
  let vMin = Infinity;
  let vMax = -Infinity;
  let sumV2 = 0;
  let iPeakMa = 0;
  let sumP = 0;

  for (const s of samples) {
    if (s.v < vMin) vMin = s.v;
    if (s.v > vMax) vMax = s.v;
    sumV2 += s.v * s.v;
    const ia = Math.abs(s.iMa);
    if (ia > iPeakMa) iPeakMa = ia;
    sumP += s.pMw;
  }
  const mid = 0.5 * (vMin + vMax);
  let crossings = [];
  if (vMax - vMin > 0.15) {
    for (let i = 1; i < samples.length; i++) {
      if (samples[i - 1].v <= mid && samples[i].v > mid) {
        crossings.push(samples[i].t);
      }
    }
  }
  let freqHz = 0;
  if (crossings.length >= 2) {
    const dtAvg = (crossings[crossings.length - 1] - crossings[0]) / (crossings.length - 1);
    if (dtAvg > 1e-5) freqHz = 1 / dtAvg;
  }
  return {
    vpp: Math.max(0, vMax - vMin),
    vrms: Math.sqrt(sumV2 / samples.length),
    iPeakMa,
    freqHz,
    avgPowerMw: sumP / samples.length,
    trigLevel: mid,
  };
}

/**
 * Draws the Dual-Trace Triggered DSO + Interactive Sample Cursor Scrubber.
 * Returns the sampled point under `cursorUvX` (if hovering/scrubbing).
 */
export function drawComponentDso(canvas, allSamples, opts) {
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  const { windowLen = 80, trigMode = "auto", cursorU = null, dragStartU = null, refNetName = "", netHistory = [] } = opts;

  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, w, h);

  const padL = 44 * dpr;
  const padR = 44 * dpr;
  const padT = 14 * dpr;
  const padB = 20 * dpr;
  const pw = w - padL - padR;
  const ph = h - padT - padB;

  // Swiss Tektronix-inspired 10x6 precision graticule
  ctx.lineWidth = 1;
  for (let i = 0; i <= 10; i++) {
    const x = padL + (pw * i) / 10;
    ctx.strokeStyle = i === 5 ? GRID_MAJOR : GRID;
    ctx.beginPath();
    ctx.moveTo(x, padT);
    ctx.lineTo(x, padT + ph);
    ctx.stroke();
  }
  for (let j = 0; j <= 6; j++) {
    const y = padT + (ph * j) / 6;
    ctx.strokeStyle = j === 3 ? GRID_MAJOR : GRID;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + pw, y);
    ctx.stroke();
  }

  // Minor center-axis calibration ticks
  ctx.strokeStyle = GRID_MAJOR;
  const midY = padT + ph * 0.5;
  for (let k = 0; k <= 50; k++) {
    const x = padL + (pw * k) / 50;
    ctx.beginPath();
    ctx.moveTo(x, midY - 2.5 * dpr);
    ctx.lineTo(x, midY + 2.5 * dpr);
    ctx.stroke();
  }

  const samples = findTriggerWindow(allSamples, windowLen, trigMode);
  if (samples.length < 2) return null;

  let vMin = Infinity, vMax = -Infinity, iMin = Infinity, iMax = -Infinity;
  // Optional CH3 Reference Net lookup aligned by simulation timestamp
  const refVals = refNetName && netHistory.length > 0
    ? samples.map((s) => {
        // Fast scan from end of netHistory for nearest timestamp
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
  const vPad = Math.max(0.4, (vMax - vMin) * 0.22);
  vMin -= vPad;
  vMax += vPad;

  const iPad = Math.max(2.0, (iMax - iMin) * 0.24);
  iMin -= iPad;
  iMax += iPad;

  const mapX = (idx) => padL + (idx / (samples.length - 1)) * pw;
  const mapV = (v) => padT + ((vMax - v) / Math.max(1e-6, vMax - vMin)) * ph;
  const mapI = (im) => padT + ((iMax - im) / Math.max(1e-6, iMax - iMin)) * ph;

  // Trigger level dashed reference line
  if (trigMode !== "auto") {
    const trigV = 0.5 * (vMin + vMax);
    const ty = mapV(trigV);
    ctx.save();
    ctx.setLineDash([4 * dpr, 4 * dpr]);
    ctx.strokeStyle = "rgba(220, 56, 38, 0.35)";
    ctx.beginPath();
    ctx.moveTo(padL, ty);
    ctx.lineTo(padL + pw, ty);
    ctx.stroke();
    ctx.restore();
    // Small trigger chevron at left margin
    ctx.fillStyle = VERMILION;
    ctx.beginPath();
    ctx.moveTo(padL - 5 * dpr, ty - 3 * dpr);
    ctx.lineTo(padL, ty);
    ctx.lineTo(padL - 5 * dpr, ty + 3 * dpr);
    ctx.closePath();
    ctx.fill();
  }

  // CH3 Optional Reference Net Voltage Trace (Swiss Emerald dashed/solid)
  if (refVals) {
    ctx.save();
    ctx.strokeStyle = EMERALD;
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

  // CH2 Current Trace (Cobalt)
  ctx.strokeStyle = COBALT;
  ctx.lineWidth = 1.6 * dpr;
  ctx.beginPath();
  samples.forEach((s, idx) => {
    const x = mapX(idx);
    const y = mapI(s.iMa);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.stroke();

  // CH1 Voltage Trace (Signal Vermilion) with subtle translucent under-fill
  ctx.strokeStyle = VERMILION;
  ctx.lineWidth = 2.0 * dpr;
  ctx.beginPath();
  samples.forEach((s, idx) => {
    const x = mapX(idx);
    const y = mapV(s.v);
    if (idx === 0) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  });
  ctx.stroke();

  // Y-Axis Labels (Left: Volts CH1, Right: mA CH2)
  ctx.font = `${9.5 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = VERMILION;
  ctx.fillText(`${vMax.toFixed(1)}V`, 4 * dpr, padT + 8 * dpr);
  ctx.fillText(`${vMin.toFixed(1)}V`, 4 * dpr, padT + ph);

  ctx.fillStyle = COBALT;
  const rX = padL + pw + 4 * dpr;
  ctx.fillText(`${iMax.toFixed(0)}mA`, rX, padT + 8 * dpr);
  ctx.fillText(`${iMin.toFixed(0)}mA`, rX, padT + ph);

  // X-Axis Time Span
  const t0 = samples[0].t;
  const t1 = samples[samples.length - 1].t;
  ctx.fillStyle = INK_MUTED;
  ctx.fillText(`${(t0 * 1000).toFixed(0)}ms`, padL, h - 5 * dpr);
  ctx.fillText(`Δ${((t1 - t0) * 1000).toFixed(0)}ms`, padL + pw * 0.45, h - 5 * dpr);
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

    // Optional drag measurement window highlight
    let delta = null;
    if (dragStartU !== null) {
      const f0 = Math.min(1, Math.max(0, (dragStartU * w - padL) / pw));
      const idx0 = Math.min(samples.length - 1, Math.max(0, Math.round(f0 * (samples.length - 1))));
      const x0 = mapX(idx0);
      ctx.fillStyle = "rgba(26, 26, 26, 0.07)";
      ctx.fillRect(Math.min(x0, cx), padT, Math.abs(cx - x0), ph);
      ctx.strokeStyle = INK;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(x0, padT);
      ctx.lineTo(x0, padT + ph);
      ctx.stroke();
      const s0 = samples[idx0];
      delta = { dtMs: (s.t - s0.t) * 1000, dv: s.v - s0.v };
    }

    ctx.strokeStyle = INK;
    ctx.lineWidth = 1 * dpr;
    ctx.beginPath();
    ctx.moveTo(cx, padT);
    ctx.lineTo(cx, padT + ph);
    ctx.stroke();

    // Sample dots on CH1, CH2, and optional CH3 Reference Net
    ctx.fillStyle = VERMILION;
    ctx.beginPath(); ctx.arc(cx, vy, 3.8 * dpr, 0, Math.PI * 2); ctx.fill();
    ctx.fillStyle = COBALT;
    ctx.beginPath(); ctx.arc(cx, iy, 3.4 * dpr, 0, Math.PI * 2); ctx.fill();
    let refV = null;
    if (refVals) {
      refV = refVals[idx];
      ctx.fillStyle = EMERALD;
      ctx.beginPath(); ctx.arc(cx, mapV(refV), 3.4 * dpr, 0, Math.PI * 2); ctx.fill();
    }

    sampled = { ...s, delta, refV, refNetName };
  }
  return sampled;
}

/**
 * Draws the Component-Specific Secondary Characteristic Sampler Graph!
 * Automatically adapts to MOSFET/BJT, LED/Diode, Resistor Thermal, Capacitor/Inductor Lissajous,
 * Op-Amp Bode, or CMOS Digital Logic Analyzer!
 */
export function drawCharacteristicGraph(canvas, comp, samples, acSweep, frame) {
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, w, h);

  const padL = 42 * dpr, padR = 16 * dpr, padT = 16 * dpr, padB = 22 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;

  const drawAxes = (xLabel, yLabel) => {
    ctx.strokeStyle = GRID;
    ctx.lineWidth = 1;
    for (let i = 0; i <= 4; i++) {
      const y = padT + (ph * i) / 4;
      ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
    }
    for (let i = 0; i <= 6; i++) {
      const x = padL + (pw * i) / 6;
      ctx.beginPath(); ctx.moveTo(x, padT); ctx.lineTo(x, padT + ph); ctx.stroke();
    }
    ctx.strokeStyle = GRID_MAJOR;
    ctx.beginPath();
    ctx.moveTo(padL, padT);
    ctx.lineTo(padL, padT + ph);
    ctx.lineTo(padL + pw, padT + ph);
    ctx.stroke();
    ctx.font = `${9.5 * dpr}px ui-monospace, monospace`;
    ctx.fillStyle = INK_MUTED;
    ctx.fillText(yLabel, 4 * dpr, padT + 8 * dpr);
    ctx.fillText(xLabel, padL + pw - 52 * dpr, h - 5 * dpr);
  };

  const curState = frame?.component_states?.[comp.id];

  // 1. LED / Diode: Shockley I-V Exponential Curve + Live Operating Point Dot
  if (comp.kind === "led" || comp.kind === "diode") {
    drawAxes("Vf (V)", "If (mA)");
    const vf = comp.params.primary_value || 2.1;
    const vMax = Math.max(vf + 1.2, 4.0);
    const iMax = 80;
    const nVt = Math.max(0.035, 0.02585 * Math.min(6.5, Math.max(1.2, vf / 0.36)));
    const isVal = 20 / Math.exp(vf / nVt);

    ctx.strokeStyle = INK;
    ctx.lineWidth = 1.6 * dpr;
    ctx.beginPath();
    for (let k = 0; k <= 80; k++) {
      const v = (k / 80) * vMax;
      const iMa = Math.min(iMax, isVal * (Math.exp(Math.min(v, vf + 0.45) / nVt) - 1));
      const x = padL + (v / vMax) * pw;
      const y = padT + (1 - iMa / iMax) * ph;
      if (k === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.stroke();

    // Knee reference line at Vf
    const vx = padL + (vf / vMax) * pw;
    ctx.save();
    ctx.setLineDash([3 * dpr, 3 * dpr]);
    ctx.strokeStyle = GRID_MAJOR;
    ctx.beginPath(); ctx.moveTo(vx, padT); ctx.lineTo(vx, padT + ph); ctx.stroke();
    ctx.restore();
    ctx.fillStyle = INK_MUTED;
    ctx.fillText(`Vf=${vf.toFixed(1)}V`, vx + 3 * dpr, padT + 10 * dpr);

    if (curState) {
      const vOp = Math.max(0, Math.min(vMax, curState.voltage_drop_v));
      const iOp = Math.max(0, Math.min(iMax, curState.current_a * 1000));
      const ox = padL + (vOp / vMax) * pw;
      const oy = padT + (1 - iOp / iMax) * ph;
      ctx.fillStyle = "rgba(220, 56, 38, 0.22)";
      ctx.beginPath(); ctx.arc(ox, oy, 9 * dpr, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = VERMILION;
      ctx.beginPath(); ctx.arc(ox, oy, 4 * dpr, 0, Math.PI * 2); ctx.fill();
      ctx.fillText(`Q(${vOp.toFixed(2)}V, ${iOp.toFixed(1)}mA)`, Math.min(ox + 8 * dpr, padL + pw - 95 * dpr), Math.max(oy - 6 * dpr, padT + 12 * dpr));
    }
    return { title: comp.kind === "led" ? "Shockley LED I–V Curve" : "Diode I–V Characteristic", subtitle: `Vf ${vf.toFixed(2)}V · Live Q-Point` };
  }

  // 2. MOSFET / BJT: Family I-V Output Curves + Live Switching Trajectory
  if (comp.kind === "mosfet_n" || comp.kind === "mosfet_p" || comp.kind === "bjt_npn") {
    drawAxes("Vds (V)", "Ids (mA)");
    const vMax = 12.5;
    const iMax = Math.max(260, ...(samples.map((s) => Math.abs(s.iMa) * 1.25)));
    const vth = comp.params.primary_value || 2.0;
    const kn = comp.params.gain || 1.0;

    // Draw 3 subtle Vgs family reference curves
    const vgsLevels = [vth + 0.6, vth + 1.4, vth + 2.5];
    ctx.strokeStyle = GRID_MAJOR;
    ctx.lineWidth = 1.1 * dpr;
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

    // Switching load-line trajectory from recent samples
    if (samples.length > 2) {
      ctx.strokeStyle = "rgba(29, 78, 216, 0.55)";
      ctx.lineWidth = 1.6 * dpr;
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
      ctx.fillStyle = "rgba(220, 56, 38, 0.22)";
      ctx.beginPath(); ctx.arc(ox, oy, 8.5 * dpr, 0, Math.PI * 2); ctx.fill();
      ctx.fillStyle = VERMILION;
      ctx.beginPath(); ctx.arc(ox, oy, 4 * dpr, 0, Math.PI * 2); ctx.fill();
    }
    return { title: "Output I–V Load-Line Trajectory", subtitle: `Vth ${vth.toFixed(1)}V · Switching locus` };
  }

  // 3. CMOS Logic Gates & Clocks: Multi-Rail Digital Logic Analyzer Timing Diagram
  if (comp.kind.startsWith("logic_") || comp.kind === "clock") {
    const recent = samples.slice(-90);
    const pins = comp.pins.filter((p) => !p.net_name.toUpperCase().startsWith("GND"));
    const lanes = Math.max(1, pins.length);
    const laneH = (h - 24 * dpr) / lanes;

    ctx.font = `${10 * dpr}px ui-monospace, monospace`;
    pins.forEach((pin, idx) => {
      const yBase = 12 * dpr + idx * laneH;
      const yHi = yBase + laneH * 0.24;
      const yLo = yBase + laneH * 0.78;
      ctx.strokeStyle = GRID;
      ctx.lineWidth = 1;
      ctx.beginPath(); ctx.moveTo(padL, yLo); ctx.lineTo(w - padR, yLo); ctx.stroke();

      ctx.fillStyle = pin.name === "Y" || pin.name === "+" ? VERMILION : INK;
      ctx.fillText(pin.name, 8 * dpr, yBase + laneH * 0.56);

      if (recent.length > 1) {
        ctx.strokeStyle = pin.name === "Y" || pin.name === "+" ? VERMILION : COBALT;
        ctx.lineWidth = 1.8 * dpr;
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
    ctx.strokeStyle = VERMILION;
    ctx.lineWidth = 2 * dpr;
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

      ctx.strokeStyle = COBALT;
      ctx.lineWidth = 1.7 * dpr;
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
      ctx.fillStyle = VERMILION;
      ctx.beginPath(); ctx.arc(lx, ly, 4 * dpr, 0, Math.PI * 2); ctx.fill();
    }
    const energy =
      comp.kind === "capacitor"
        ? 0.5 * comp.params.primary_value * (curState?.voltage_drop_v ?? 0) ** 2 * 1e3
        : 0.5 * comp.params.primary_value * (curState?.current_a ?? 0) ** 2 * 1e3;
    return { title: "Reactive V–I Phase Portrait", subtitle: `Stored E = ${energy.toFixed(3)} mJ` };
  }

  // 6. Default (Resistor / Sources / Switch): Power & Thermal Trajectory vs Rated Limit
  drawAxes("Time", "Temp °C");
  const recent = samples.slice(-90);
  const maxT = comp.params.thermal?.max_temp_c || 125;
  const yMax = Math.max(maxT * 1.05, ...(recent.map((s) => s.tempC * 1.1)));

  // Safe thermal limit dashed line
  const limY = padT + (1 - (maxT * 0.82) / yMax) * ph;
  ctx.save();
  ctx.setLineDash([4 * dpr, 3 * dpr]);
  ctx.strokeStyle = "rgba(220, 56, 38, 0.5)";
  ctx.beginPath(); ctx.moveTo(padL, limY); ctx.lineTo(padL + pw, limY); ctx.stroke();
  ctx.restore();
  ctx.fillStyle = VERMILION;
  ctx.fillText(`Derate ${(maxT * 0.82).toFixed(0)}°C`, padL + 4 * dpr, limY - 3 * dpr);

  if (recent.length > 1) {
    ctx.strokeStyle = VERMILION;
    ctx.lineWidth = 2 * dpr;
    ctx.beginPath();
    recent.forEach((s, idx) => {
      const x = padL + (idx / (recent.length - 1)) * pw;
      const y = padT + (1 - Math.min(yMax, s.tempC) / yMax) * ph;
      if (idx === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    });
    ctx.stroke();

    // Instantaneous power envelope in emerald
    const pMax = Math.max((comp.params.thermal?.rated_power_w || 0.25) * 1500, ...(recent.map((s) => s.pMw * 1.2)));
    ctx.strokeStyle = EMERALD;
    ctx.lineWidth = 1.4 * dpr;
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
 * Live Hann-Windowed FFT Harmonic Spectrum & Total Harmonic Distortion (THD %) Analyzer
 * rendered in crisp Swiss precision dBV scale inside the Component DSO drawer!
 */
export function drawFftSpectrum(canvas, allSamples) {
  const { ctx, w, h, dpr } = prepCanvas(canvas);
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, w, h);

  const padL = 42 * dpr, padR = 16 * dpr, padT = 16 * dpr, padB = 22 * dpr;
  const pw = w - padL - padR, ph = h - padT - padB;

  // Grid & dBV axes (0 dBV down to -60 dBV)
  ctx.strokeStyle = GRID;
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = padT + (ph * i) / 4;
    ctx.beginPath(); ctx.moveTo(padL, y); ctx.lineTo(padL + pw, y); ctx.stroke();
  }
  for (let i = 0; i <= 6; i++) {
    const x = padL + (pw * i) / 6;
    ctx.beginPath(); ctx.moveTo(x, padT); ctx.lineTo(x, padT + ph); ctx.stroke();
  }
  ctx.strokeStyle = GRID_MAJOR;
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

  // Compute Hann-windowed real DFT magnitude for bins 1..N/2
  const half = N >> 1;
  const mags = new Float64Array(half);
  let maxMag = 1e-6;
  let peakBin = 1;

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
    const mag = (2 * Math.hypot(re, im)) / (N * 0.5); // compensated for Hann coherent gain
    mags[k] = mag;
    if (mag > maxMag) {
      maxMag = mag;
      peakBin = k;
    }
  }

  const fFund = (peakBin * fs) / N;
  const fNyq = fs * 0.5;
  // Total Harmonic Distortion (THD) relative to fundamental peak bin
  let harmEnergy = 0;
  for (let hIdx = 2; hIdx <= 6; hIdx++) {
    const b = peakBin * hIdx;
    if (b < half) {
      const m = Math.max(mags[b], b > 1 ? mags[b - 1] : 0, b + 1 < half ? mags[b + 1] : 0);
      harmEnergy += m * m;
    }
  }
  const thdPct = maxMag > 0.02 ? (Math.sqrt(harmEnergy) / maxMag) * 100 : 0;

  const dbMin = -60, dbMax = 12;
  const mapDb = (v) => {
    const db = 20 * Math.log10(Math.max(v, 1e-4));
    const norm = Math.min(1, Math.max(0, (db - dbMin) / (dbMax - dbMin)));
    return padT + (1 - norm) * ph;
  };

  // Draw crisp vertical spectral bars + continuous envelope
  const barW = Math.max(1.5 * dpr, (pw / half) * 0.65);
  ctx.beginPath();
  for (let k = 1; k < half; k++) {
    const x = padL + ((k - 1) / Math.max(1, half - 2)) * pw;
    const y = mapDb(mags[k]);
    ctx.fillStyle = k === peakBin ? VERMILION : "rgba(29, 78, 216, 0.28)";
    ctx.fillRect(x - barW * 0.5, y, barW, padT + ph - y);
    if (k === 1) ctx.moveTo(x, y);
    else ctx.lineTo(x, y);
  }
  ctx.strokeStyle = INK;
  ctx.lineWidth = 1.2 * dpr;
  ctx.stroke();

  // Annotate fundamental peak
  const pxPeak = padL + ((peakBin - 1) / Math.max(1, half - 2)) * pw;
  const pyPeak = mapDb(mags[peakBin]);
  ctx.fillStyle = VERMILION;
  ctx.beginPath(); ctx.arc(pxPeak, pyPeak, 3.6 * dpr, 0, Math.PI * 2); ctx.fill();

  ctx.font = `${9.5 * dpr}px ui-monospace, monospace`;
  ctx.fillStyle = INK_MUTED;
  ctx.fillText(`+12dB`, 3 * dpr, padT + 8 * dpr);
  ctx.fillText(`-60dB`, 3 * dpr, padT + ph);
  ctx.fillText(`0Hz`, padL, h - 5 * dpr);
  ctx.fillText(`${(fNyq * 0.5).toFixed(0)}Hz`, padL + pw * 0.45, h - 5 * dpr);
  ctx.fillText(`${fNyq.toFixed(0)}Hz`, padL + pw - 32 * dpr, h - 5 * dpr);

  ctx.fillStyle = VERMILION;
  ctx.fillText(`f₁ ${fFund.toFixed(1)}Hz`, Math.min(padL + pw - 68 * dpr, pxPeak + 6 * dpr), Math.max(padT + 10 * dpr, pyPeak - 3 * dpr));

  return {
    title: "FFT Harmonic Spectrum (Hann)",
    subtitle: `f₁ ${fFund.toFixed(1)}Hz · THD ${thdPct.toFixed(1)}% · N=${N}`,
  };
}

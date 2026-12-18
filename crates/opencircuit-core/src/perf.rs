//! Engine-wide performance instrumentation, rolling frame profiler, Perfetto/Chrome trace
//! export, anomaly diagnostics, and statistical benchmark reporting.
//! Works identically on native targets and `wasm32-unknown-unknown` via `web_time`.

use crate::autorouter::autoroute_board;
use crate::library::make_component;
use crate::model::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

const MAX_FRAME_HISTORY: usize = 120;
const MAX_TRACE_EVENTS: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameSample {
    pub timestamp_us: u64,
    pub sim_us: u32,
    pub mesh_us: u32,
    pub gpu_us: u32,
    pub total_us: u32,
    pub newton_iters: u32,
    pub converged: bool,
    pub fast_patched: bool,
    pub full_rebuilt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfAnomaly {
    pub code: String,
    pub severity: String, // "info" | "warn" | "critical"
    pub message: String,
    pub suggestion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfSnapshot {
    pub fps: f64,
    pub frame_count: u64,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub max_ms: f64,
    pub avg_sim_ms: f64,
    pub avg_mesh_ms: f64,
    pub avg_gpu_ms: f64,
    pub budget_pct: f64,
    pub avg_newton_iters: f64,
    pub max_newton_iters: u32,
    pub non_converged_frames: u64,
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub vertex_buffer_kb: f64,
    pub full_mesh_rebuilds: u64,
    pub fast_telemetry_patches: u64,
    pub gpu_buffer_allocs: u64,
    pub patch_hit_rate_pct: f64,
    pub anomalies: Vec<PerfAnomaly>,
    pub history: Vec<FrameSample>,
}

/// Complete-duration Chrome Trace Event (`ph: "X"`) compatible with Perfetto (`ui.perfetto.dev`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceEvent {
    pub name: String,
    pub cat: String,
    pub ph: &'static str,
    pub ts: u64,
    pub dur: u64,
    pub pid: u32,
    pub tid: u32,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, serde_json::Value>,
}

/// Rolling frame-level profiler embedded inside Browser WASM, Native Desktop, and CLI Profiler.
#[derive(Debug, Clone)]
pub struct PerfProfiler {
    start_instant: web_time::Instant,
    last_frame_instant: Option<web_time::Instant>,
    ema_dt_s: f64,
    frame_count: u64,
    history: VecDeque<FrameSample>,
    trace_events: VecDeque<TraceEvent>,

    // Cumulative hardware / renderer counters
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub vertex_buffer_bytes: usize,
    pub full_mesh_rebuilds: u64,
    pub fast_telemetry_patches: u64,
    pub gpu_buffer_allocs: u64,
    pub non_converged_frames: u64,
}

impl Default for PerfProfiler {
    fn default() -> Self {
        Self::new()
    }
}

impl PerfProfiler {
    pub fn new() -> Self {
        Self {
            start_instant: web_time::Instant::now(),
            last_frame_instant: None,
            ema_dt_s: 1.0 / 60.0,
            frame_count: 0,
            history: VecDeque::with_capacity(MAX_FRAME_HISTORY),
            trace_events: VecDeque::with_capacity(MAX_TRACE_EVENTS),
            vertex_count: 0,
            triangle_count: 0,
            vertex_buffer_bytes: 0,
            full_mesh_rebuilds: 0,
            fast_telemetry_patches: 0,
            gpu_buffer_allocs: 0,
            non_converged_frames: 0,
        }
    }

    pub fn reset_counters(&mut self) {
        self.history.clear();
        self.trace_events.clear();
        self.frame_count = 0;
        self.full_mesh_rebuilds = 0;
        self.fast_telemetry_patches = 0;
        self.gpu_buffer_allocs = 0;
        self.non_converged_frames = 0;
    }

    pub fn now_us(&self) -> u64 {
        self.start_instant.elapsed().as_micros() as u64
    }

    pub fn record_span(
        &mut self,
        name: &str,
        cat: &str,
        ts_us: u64,
        dur_us: u64,
        tid: u32,
        args: BTreeMap<String, serde_json::Value>,
    ) {
        if self.trace_events.len() >= MAX_TRACE_EVENTS {
            self.trace_events.pop_front();
        }
        self.trace_events.push_back(TraceEvent {
            name: name.to_string(),
            cat: cat.to_string(),
            ph: "X",
            ts: ts_us,
            dur: dur_us.max(1),
            pid: 1,
            tid,
            args,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_frame(
        &mut self,
        frame_start_us: u64,
        sim_us: u32,
        mesh_us: u32,
        gpu_us: u32,
        total_us: u32,
        newton_iters: u32,
        converged: bool,
        fast_patched: bool,
        full_rebuilt: bool,
    ) {
        let now = web_time::Instant::now();
        if let Some(prev) = self.last_frame_instant {
            let dt = now.duration_since(prev).as_secs_f64().clamp(0.002, 0.25);
            self.ema_dt_s = self.ema_dt_s * 0.90 + dt * 0.10;
        }
        self.last_frame_instant = Some(now);
        self.frame_count += 1;
        if !converged {
            self.non_converged_frames += 1;
        }

        if self.history.len() >= MAX_FRAME_HISTORY {
            self.history.pop_front();
        }
        self.history.push_back(FrameSample {
            timestamp_us: frame_start_us,
            sim_us,
            mesh_us,
            gpu_us,
            total_us,
            newton_iters,
            converged,
            fast_patched,
            full_rebuilt,
        });

        // Emit structured Perfetto trace spans for this frame
        let mut sim_args = BTreeMap::new();
        sim_args.insert("newton_iters".into(), serde_json::json!(newton_iters));
        sim_args.insert("converged".into(), serde_json::json!(converged));
        if sim_us > 0 {
            self.record_span("sim.mna_step", "sim", frame_start_us, sim_us as u64, 1, sim_args);
        }
        let mesh_ts = frame_start_us + sim_us as u64;
        if mesh_us > 0 {
            let mut m_args = BTreeMap::new();
            m_args.insert("vertices".into(), serde_json::json!(self.vertex_count));
            m_args.insert("mode".into(), serde_json::json!(if fast_patched { "fast_patch" } else { "full_rebuild" }));
            let label = if fast_patched {
                "render.telemetry_patch"
            } else {
                "render.full_mesh_build"
            };
            self.record_span(label, "render", mesh_ts, mesh_us as u64, 2, m_args);
        }
        let gpu_ts = mesh_ts + mesh_us as u64;
        if gpu_us > 0 {
            self.record_span(
                "render.gpu_submit",
                "gpu",
                gpu_ts,
                gpu_us as u64,
                3,
                BTreeMap::new(),
            );
        }
        self.record_span(
            "engine.step_and_render",
            "frame",
            frame_start_us,
            total_us as u64,
            0,
            BTreeMap::new(),
        );
    }

    pub fn snapshot(&self) -> PerfSnapshot {
        let n = self.history.len();
        let mut totals: Vec<f64> = self
            .history
            .iter()
            .map(|f| f.total_us as f64 / 1000.0)
            .collect();
        totals.sort_by(|a, b| a.total_cmp(b));

        let pct = |p: f64| -> f64 {
            if totals.is_empty() {
                return 0.0;
            }
            let idx = (((totals.len() - 1) as f64) * p).round() as usize;
            totals[idx.min(totals.len() - 1)]
        };

        let p50_ms = pct(0.50);
        let p95_ms = pct(0.95);
        let p99_ms = pct(0.99);
        let max_ms = totals.last().copied().unwrap_or(0.0);

        let inv = if n > 0 { 1.0 / n as f64 } else { 0.0 };
        let avg_sim_ms = self.history.iter().map(|f| f.sim_us as f64 / 1000.0).sum::<f64>() * inv;
        let avg_mesh_ms = self.history.iter().map(|f| f.mesh_us as f64 / 1000.0).sum::<f64>() * inv;
        let avg_gpu_ms = self.history.iter().map(|f| f.gpu_us as f64 / 1000.0).sum::<f64>() * inv;
        let avg_newton_iters = self.history.iter().map(|f| f.newton_iters as f64).sum::<f64>() * inv;
        let max_newton_iters = self.history.iter().map(|f| f.newton_iters).max().unwrap_or(0);

        let total_scene_updates = self.full_mesh_rebuilds + self.fast_telemetry_patches;
        let patch_hit_rate_pct = if total_scene_updates > 0 {
            (self.fast_telemetry_patches as f64 / total_scene_updates as f64) * 100.0
        } else {
            100.0
        };

        let mut anomalies = Vec::new();
        if p95_ms > 16.67 {
            anomalies.push(PerfAnomaly {
                code: "PERF-101".into(),
                severity: "critical".into(),
                message: format!("P95 engine frame time {p95_ms:.2}ms exceeds 60Hz budget (16.67ms)"),
                suggestion: "Inspect largest phase (Sim / Mesh / GPU) or lower board complexity".into(),
            });
        } else if p95_ms > 10.0 {
            anomalies.push(PerfAnomaly {
                code: "PERF-102".into(),
                severity: "warn".into(),
                message: format!("P95 engine frame time {p95_ms:.2}ms using >60% of 60Hz budget"),
                suggestion: "Monitor thermal/mesh spikes on large circuits".into(),
            });
        }
        if self.non_converged_frames > 0 {
            anomalies.push(PerfAnomaly {
                code: "SIM-201".into(),
                severity: "warn".into(),
                message: format!("{} frame(s) hit Newton-Raphson max iteration limit", self.non_converged_frames),
                suggestion: "Reduce timestep or check floating / stiff nonlinear nodes".into(),
            });
        } else if max_newton_iters >= 28 {
            anomalies.push(PerfAnomaly {
                code: "SIM-202".into(),
                severity: "info".into(),
                message: format!("High Newton-Raphson iteration peak ({max_newton_iters} iters)"),
                suggestion: "Check sharp switching transients or high-gain feedback loops".into(),
            });
        }
        if self.frame_count > 30 && self.gpu_buffer_allocs > self.full_mesh_rebuilds + 8 {
            anomalies.push(PerfAnomaly {
                code: "GPU-301".into(),
                severity: "warn".into(),
                message: format!("Elevated GPU buffer allocations ({} allocs)", self.gpu_buffer_allocs),
                suggestion: "Verify persistent vertex/index buffer reuse capacity".into(),
            });
        }
        if self.vertex_count > 85_000 {
            anomalies.push(PerfAnomaly {
                code: "MESH-401".into(),
                severity: "info".into(),
                message: format!("Dense 3D geometry ({} vertices / {} tris)", self.vertex_count, self.triangle_count),
                suggestion: "Consider instancing or lower segment count for huge boards".into(),
            });
        }

        PerfSnapshot {
            fps: if self.ema_dt_s > 1e-4 { 1.0 / self.ema_dt_s } else { 60.0 },
            frame_count: self.frame_count,
            p50_ms,
            p95_ms,
            p99_ms,
            max_ms,
            avg_sim_ms,
            avg_mesh_ms,
            avg_gpu_ms,
            budget_pct: (p50_ms / 16.667) * 100.0,
            avg_newton_iters,
            max_newton_iters,
            non_converged_frames: self.non_converged_frames,
            vertex_count: self.vertex_count,
            triangle_count: self.triangle_count,
            vertex_buffer_kb: self.vertex_buffer_bytes as f64 / 1024.0,
            full_mesh_rebuilds: self.full_mesh_rebuilds,
            fast_telemetry_patches: self.fast_telemetry_patches,
            gpu_buffer_allocs: self.gpu_buffer_allocs,
            patch_hit_rate_pct,
            anomalies,
            history: self.history.iter().cloned().collect(),
        }
    }

    /// Exports captured trace spans in Chrome Trace Event Format (`ui.perfetto.dev` compatible).
    pub fn export_chrome_trace_json(&self) -> String {
        let meta = vec![
            serde_json::json!({"name": "process_name", "ph": "M", "pid": 1, "args": {"name": "OpenCircuit Engine"}}),
            serde_json::json!({"name": "thread_name", "ph": "M", "pid": 1, "tid": 0, "args": {"name": "Frame Total"}}),
            serde_json::json!({"name": "thread_name", "ph": "M", "pid": 1, "tid": 1, "args": {"name": "MNA Physics Solver"}}),
            serde_json::json!({"name": "thread_name", "ph": "M", "pid": 1, "tid": 2, "args": {"name": "3D Geometry / Patch"}}),
            serde_json::json!({"name": "thread_name", "ph": "M", "pid": 1, "tid": 3, "args": {"name": "wgpu Render Submit"}}),
        ];
        let mut events: Vec<serde_json::Value> = meta;
        for ev in &self.trace_events {
            if let Ok(v) = serde_json::to_value(ev) {
                events.push(v);
            }
        }
        serde_json::json!({
            "displayTimeUnit": "ms",
            "traceEvents": events,
        })
        .to_string()
    }
}

// ============================================================================
// STATISTICAL MICRO-BENCHMARK HARNESS + REGRESSION DIFF ENGINE
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchEntry {
    pub name: String,
    pub category: String,
    pub iterations: usize,
    pub min_us: f64,
    pub p50_us: f64,
    pub mean_us: f64,
    pub p95_us: f64,
    pub p99_us: f64,
    pub ops_per_sec: f64,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchSuiteReport {
    pub label: String,
    pub profile: String,
    pub entries: Vec<BenchEntry>,
    pub issues_detected: Vec<PerfAnomaly>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchDiffEntry {
    pub name: String,
    pub baseline_p50_us: f64,
    pub current_p50_us: f64,
    pub speedup: f64,
    pub delta_pct: f64,
    pub status: String, // "FASTER" | "SAME" | "REGRESSION"
}

/// Runs a zero-dependency statistical benchmark with warmup rounds and exact percentile statistics.
pub fn run_bench<F>(
    name: &str,
    category: &str,
    warmup: usize,
    iterations: usize,
    notes: impl Into<String>,
    mut f: F,
) -> BenchEntry
where
    F: FnMut(),
{
    for _ in 0..warmup {
        f();
    }
    let mut samples_us = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let t0 = web_time::Instant::now();
        f();
        let dt_us = t0.elapsed().as_nanos() as f64 / 1000.0;
        samples_us.push(dt_us);
    }
    samples_us.sort_by(|a, b| a.total_cmp(b));
    let pct = |p: f64| -> f64 {
        if samples_us.is_empty() {
            return 0.0;
        }
        let idx = (((samples_us.len() - 1) as f64) * p).round() as usize;
        samples_us[idx.min(samples_us.len() - 1)]
    };
    let min_us = samples_us.first().copied().unwrap_or(0.0);
    let p50_us = pct(0.50);
    let p95_us = pct(0.95);
    let p99_us = pct(0.99);
    let mean_us = if samples_us.is_empty() {
        0.0
    } else {
        samples_us.iter().sum::<f64>() / samples_us.len() as f64
    };
    let ops_per_sec = if mean_us > 1e-6 { 1_000_000.0 / mean_us } else { 0.0 };

    BenchEntry {
        name: name.to_string(),
        category: category.to_string(),
        iterations,
        min_us,
        p50_us,
        mean_us,
        p95_us,
        p99_us,
        ops_per_sec,
        notes: notes.into(),
    }
}

/// Compares a current benchmark report against a saved baseline to quantify speedups & catch regressions.
pub fn compare_benchmarks(
    baseline: &BenchSuiteReport,
    current: &BenchSuiteReport,
) -> Vec<BenchDiffEntry> {
    compare_benchmarks_with_threshold(baseline, current, 15.0)
}

/// Compares benchmarks with a configurable regression percentage threshold (for release gates).
pub fn compare_benchmarks_with_threshold(
    baseline: &BenchSuiteReport,
    current: &BenchSuiteReport,
    regression_threshold_pct: f64,
) -> Vec<BenchDiffEntry> {
    let base_map: BTreeMap<&str, &BenchEntry> = baseline
        .entries
        .iter()
        .map(|e| (e.name.as_str(), e))
        .collect();
    let mut out = Vec::new();
    for cur in &current.entries {
        if let Some(base) = base_map.get(cur.name.as_str()) {
            let b = base.p50_us.max(0.01);
            let c = cur.p50_us.max(0.01);
            let speedup = b / c;
            let delta_pct = ((c - b) / b) * 100.0;
            let status = if delta_pct <= -8.0 {
                "FASTER"
            } else if delta_pct >= regression_threshold_pct {
                "REGRESSION"
            } else {
                "SAME"
            };
            out.push(BenchDiffEntry {
                name: cur.name.clone(),
                baseline_p50_us: base.p50_us,
                current_p50_us: cur.p50_us,
                speedup,
                delta_pct,
                status: status.to_string(),
            });
        }
    }
    out
}

/// Formats a benchmark suite (+ optional baseline comparison) as a Markdown release checkpoint report.
pub fn format_benchmark_markdown(
    report: &BenchSuiteReport,
    baseline_label: Option<&str>,
    diffs: &[BenchDiffEntry],
) -> String {
    let mut md = String::new();
    md.push_str(&format!(
        "# OpenCircuit Performance Checkpoint (`{}` · `{}`)\n\n",
        report.label, report.profile
    ));
    if !diffs.is_empty() {
        md.push_str(&format!(
            "## Release Delta vs `{}`\n\n",
            baseline_label.unwrap_or("baseline")
        ));
        md.push_str("| Benchmark | Baseline P50 | Current P50 | Speedup | Delta | Status |\n");
        md.push_str("|---|---:|---:|---:|---:|---|\n");
        for d in diffs {
            let icon = match d.status.as_str() {
                "FASTER" => "FAST",
                "REGRESSION" => "REGR",
                _ => "OK",
            };
            md.push_str(&format!(
                "| `{}` | {:.1} µs | {:.1} µs | **{:.2}×** | {:+.1}% | {} |\n",
                d.name, d.baseline_p50_us, d.current_p50_us, d.speedup, d.delta_pct, icon
            ));
        }
        md.push('\n');
    }

    md.push_str("## Full Suite Telemetry\n\n");
    md.push_str("| Benchmark | Category | P50 (µs) | Mean (µs) | P95 (µs) | Ops/sec | Notes |\n");
    md.push_str("|---|---|---:|---:|---:|---:|---|\n");
    for e in &report.entries {
        md.push_str(&format!(
            "| `{}` | {} | {:.1} | {:.1} | {:.1} | {:.0} | {} |\n",
            e.name, e.category, e.p50_us, e.mean_us, e.p95_us, e.ops_per_sec, e.notes
        ));
    }

    if !report.issues_detected.is_empty() {
        md.push_str("\n## Detected Anomalies\n\n");
        for a in &report.issues_detected {
            md.push_str(&format!(
                "- **[{} · {}]** {} — _{}_\n",
                a.code,
                a.severity.to_uppercase(),
                a.message,
                a.suggestion
            ));
        }
    } else {
        md.push_str("\n> **Status**: Clean — 0 critical performance anomalies detected.\n");
    }
    md
}

/// Synthesizes a realistic multi-stage mixed-signal & power stress-test board
/// (`5 * stages + 2` components) for scaling benchmarks & bottleneck discovery.
pub fn build_stress_circuit(stages: usize) -> Circuit {
    let stages = stages.clamp(2, 30);
    let cols = 6usize;
    let rows = (stages + cols - 1) / cols;
    let width_mm = (cols as f64 * 26.0 + 28.0).clamp(110.0, 220.0);
    let height_mm = (rows as f64 * 24.0 + 28.0).clamp(80.0, 160.0);

    let mut circuit = Circuit::new(
        format!("stress_{stages}_stages"),
        format!("Stress Benchmark · {} Mixed-Signal Stages", stages),
    );
    circuit.description =
        "Synthetic multi-stage PWM MOSFET + RC + LED + Diode stress benchmark board.".into();
    circuit.board = BoardConfig {
        width_mm,
        height_mm,
        thickness_mm: 1.6,
        layer_count: 4,
        solder_mask: SolderMaskColor::MatteObsidian,
        style: BoardStyle::Pcb,
        ambient_temp_c: 25.0,
        silkscreen_title: format!("STRESS BENCH {} STAGES", stages),
        gnd_copper_pour: true,
        ..Default::default()
    };

    let mut vcc = make_component("V1", ComponentKind::VoltageSource, Vec2::new(-width_mm * 0.44, -height_mm * 0.35));
    vcc.params.primary_value = 12.0;
    vcc.pins[0].net_name = "VCC_12V".into();
    vcc.pins[1].net_name = "GND".into();
    circuit.components.push(vcc);

    let mut clk = make_component("CLK1", ComponentKind::Clock, Vec2::new(-width_mm * 0.44, height_mm * 0.25));
    clk.params.primary_value = 5.0;
    clk.params.secondary_value = 40.0;
    clk.params.waveform = WaveformKind::Pwm;
    clk.params.duty_cycle = 0.5;
    clk.pins[0].net_name = "PWM_BUS".into();
    clk.pins[1].net_name = "GND".into();
    circuit.components.push(clk);

    for s in 0..stages {
        let col = s % cols;
        let row = s / cols;
        let bx = -width_mm * 0.34 + (col as f64) * 24.0;
        let by = -height_mm * 0.34 + (row as f64) * 22.0;
        let n_gate = format!("G_{s}");
        let n_drain = format!("D_{s}");
        let n_led = format!("A_{s}");

        let mut rg = make_component(&format!("RG{}", s + 1), ComponentKind::Resistor, Vec2::new(bx - 5.0, by - 4.0));
        rg.params.primary_value = 100.0 + (s as f64) * 15.0;
        rg.pins[0].net_name = "PWM_BUS".into();
        rg.pins[1].net_name = n_gate.clone();

        let mut q = make_component(&format!("Q{}", s + 1), ComponentKind::MosfetN, Vec2::new(bx, by + 3.0));
        q.pins[0].net_name = n_gate.clone();
        q.pins[1].net_name = n_drain.clone();
        q.pins[2].net_name = "GND".into();

        let mut rl = make_component(&format!("RL{}", s + 1), ComponentKind::Resistor, Vec2::new(bx + 6.0, by - 4.0));
        rl.params.primary_value = 220.0 + (s as f64) * 10.0;
        rl.pins[0].net_name = "VCC_12V".into();
        rl.pins[1].net_name = n_led.clone();

        let mut led = make_component(&format!("LED{}", s + 1), ComponentKind::Led, Vec2::new(bx + 6.0, by + 3.0));
        led.pins[0].net_name = n_led.clone();
        led.pins[1].net_name = n_drain.clone();

        let mut cap = make_component(&format!("C{}", s + 1), ComponentKind::Capacitor, Vec2::new(bx - 5.0, by + 4.0));
        cap.params.primary_value = 4.7e-6;
        cap.pins[0].net_name = n_gate;
        cap.pins[1].net_name = "GND".into();

        circuit.components.extend([rg, q, rl, led, cap]);
    }

    autoroute_board(&mut circuit);
    circuit
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perf_profiler_records_percentiles_anomalies_and_chrome_trace() {
        let mut p = PerfProfiler::new();
        p.vertex_count = 12_000;
        p.triangle_count = 6_000;
        p.vertex_buffer_bytes = 12_000 * 96;
        p.full_mesh_rebuilds = 1;
        p.fast_telemetry_patches = 19;
        for i in 0..20 {
            p.record_frame(i * 16_000, 120, 65, 450, 680, 4, true, i > 0, i == 0);
        }
        let snap = p.snapshot();
        assert_eq!(snap.frame_count, 20);
        assert!(snap.p50_ms > 0.5 && snap.p50_ms < 1.0);
        assert!((snap.patch_hit_rate_pct - 95.0).abs() < 1e-3);
        let trace = p.export_chrome_trace_json();
        assert!(trace.contains("sim.mna_step"));
        assert!(trace.contains("render.telemetry_patch"));
    }

    #[test]
    fn stress_circuit_builds_and_compares_benchmarks() {
        let stress = build_stress_circuit(10);
        assert_eq!(stress.components.len(), 52);
        assert!(!stress.traces.is_empty());

        let base = BenchSuiteReport {
            label: "before".into(),
            profile: "release".into(),
            entries: vec![BenchEntry {
                name: "sim::step".into(),
                category: "sim".into(),
                iterations: 100,
                min_us: 90.0,
                p50_us: 100.0,
                mean_us: 102.0,
                p95_us: 115.0,
                p99_us: 120.0,
                ops_per_sec: 10_000.0,
                notes: "".into(),
            }],
            issues_detected: vec![],
        };
        let cur = BenchSuiteReport {
            label: "after".into(),
            profile: "release".into(),
            entries: vec![BenchEntry {
                name: "sim::step".into(),
                category: "sim".into(),
                iterations: 100,
                min_us: 20.0,
                p50_us: 25.0,
                mean_us: 26.0,
                p95_us: 30.0,
                p99_us: 32.0,
                ops_per_sec: 40_000.0,
                notes: "".into(),
            }],
            issues_detected: vec![],
        };
        let diffs = compare_benchmarks(&base, &cur);
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].status, "FASTER");
        assert!((diffs[0].speedup - 4.0).abs() < 1e-6);
    }
}

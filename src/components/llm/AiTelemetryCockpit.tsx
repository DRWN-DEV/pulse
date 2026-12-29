import React, { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Activity,
  AlertTriangle,
  ChevronDown,
  ChevronUp,
  Cpu,
  Flame,
  Gauge,
  HardDrive,
  RefreshCw,
  ShieldAlert,
  Square,
  Thermometer,
  Wrench,
  Zap,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import type { AiPcTelemetrySnapshot, LlmEnginePhaseEvent } from "../../types";

interface AiTelemetryCockpitProps {
  streaming: boolean;
  livePhase: LlmEnginePhaseEvent | null;
  onStopStream: () => void;
  onRestartEngine: () => Promise<void>;
  onBoostVram: () => Promise<void>;
}

const PHASE_META: Record<
  string,
  { label: string; color: string; bg: string; pulse: boolean; stepIdx: number }
> = {
  idle: {
    label: "GPU READY",
    color: "#34D399",
    bg: "rgba(16,185,129,0.14)",
    pulse: false,
    stepIdx: -1,
  },
  assembling_context: {
    label: "BRAIN CONTEXT",
    color: "#A5B4FC",
    bg: "rgba(99,102,241,0.18)",
    pulse: true,
    stepIdx: 0,
  },
  prefilling_kv: {
    label: "GPU PREFILL",
    color: "#38BDF8",
    bg: "rgba(56,189,248,0.18)",
    pulse: true,
    stepIdx: 1,
  },
  running_tool: {
    label: "PULSE TOOL",
    color: "#FBBF24",
    bg: "rgba(245,158,11,0.18)",
    pulse: true,
    stepIdx: 2,
  },
  enforcing_action: {
    label: "VERIFYING ACTION",
    color: "#F472B6",
    bg: "rgba(236,72,153,0.18)",
    pulse: true,
    stepIdx: 2,
  },
  generating: {
    label: "STREAMING",
    color: "#22D3EE",
    bg: "rgba(34,211,238,0.18)",
    pulse: true,
    stepIdx: 3,
  },
  recovering: {
    label: "WATCHDOG",
    color: "#FB7185",
    bg: "rgba(244,63,94,0.2)",
    pulse: true,
    stepIdx: 1,
  },
};

const PIPELINE_STEPS = ["Context", "Prefill", "Tools", "Stream"];

function buildSparklinePoints(values: number[], maxVal: number, width: number, height: number): string {
  if (values.length < 2) return "";
  const safeMax = Math.max(maxVal, 1);
  const stepX = width / Math.max(1, values.length - 1);
  return values
    .map((v, i) => {
      const x = (i * stepX).toFixed(1);
      const y = (height - (Math.min(v, safeMax) / safeMax) * (height - 4) - 2).toFixed(1);
      return `${x},${y}`;
    })
    .join(" ");
}

export const AiTelemetryCockpit: React.FC<AiTelemetryCockpitProps> = ({
  streaming,
  livePhase,
  onStopStream,
  onRestartEngine,
  onBoostVram,
}) => {
  const [expanded, setExpanded] = useState(true);
  const [snap, setSnap] = useState<AiPcTelemetrySnapshot | null>(null);
  const [gpuHist, setGpuHist] = useState<number[]>(() => Array(24).fill(0));
  const [tpsHist, setTpsHist] = useState<number[]>(() => Array(24).fill(0));
  const [cpuHist, setCpuHist] = useState<number[]>(() => Array(24).fill(0));
  const [restarting, setRestarting] = useState(false);
  const [boosting, setBoosting] = useState(false);

  // Adaptive polling: 900ms while actively streaming/thinking, 2600ms when idle
  useEffect(() => {
    let alive = true;
    const poll = async () => {
      if (document.visibilityState !== "visible") return;
      try {
        const next = await api.getAiPcTelemetry();
        if (!alive) return;
        setSnap(next);
        setGpuHist((prev) => [...prev.slice(-29), next.gpu_util_pct]);
        setTpsHist((prev) => [...prev.slice(-29), Math.round(next.tok_per_sec)]);
        setCpuHist((prev) => [...prev.slice(-29), Math.round(next.sys_cpu_pct)]);
      } catch {
        // ignore transient poll errors
      }
    };
    void poll();
    const id = window.setInterval(() => void poll(), streaming ? 900 : 2600);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [streaming]);

  const effectivePhase = streaming
    ? livePhase?.phase && livePhase.phase !== "idle"
      ? livePhase.phase
      : snap?.phase && snap.phase !== "idle"
        ? snap.phase
        : "prefilling_kv"
    : snap?.phase || "idle";

  const phaseMeta = PHASE_META[effectivePhase] ?? PHASE_META.idle;
  const phaseDetail = streaming
    ? livePhase?.detail || snap?.phase_detail || "Running on GPU..."
    : snap?.engine_state === "ready"
      ? `${snap.active_model_name ?? "Model"} ready · ${snap.gpu_layers_used >= 99 ? "100% GPU" : `ngl ${snap.gpu_layers_used}`}`
      : "Engine idle — load a model to run on GPU";

  const vramPct = snap && snap.vram_total_mb > 0 ? Math.min(100, (snap.vram_used_mb / snap.vram_total_mb) * 100) : 0;
  const ctxPct = snap && snap.ctx_size > 0 ? Math.min(100, (snap.prompt_tokens / snap.ctx_size) * 100) : 0;
  const gpuUtil = snap?.gpu_util_pct ?? 0;
  const sysCpu = snap?.sys_cpu_pct ?? 0;
  const sysRamPct = snap?.sys_ram_pct ?? 0;
  const stallWarn = Boolean(streaming && snap?.stall_warning);

  const miniGpuLine = useMemo(() => buildSparklinePoints(gpuHist.slice(-18), 100, 66, 20), [gpuHist]);
  const fullGpuLine = useMemo(() => buildSparklinePoints(gpuHist, 100, 180, 38), [gpuHist]);
  const fullTpsLine = useMemo(
    () => buildSparklinePoints(tpsHist, Math.max(60, ...tpsHist), 180, 38),
    [tpsHist]
  );
  const fullCpuLine = useMemo(() => buildSparklinePoints(cpuHist, 100, 180, 28), [cpuHist]);

  const handleRestart = async () => {
    setRestarting(true);
    try {
      await onRestartEngine();
    } finally {
      setRestarting(false);
    }
  };

  const handleBoost = async () => {
    setBoosting(true);
    try {
      await onBoostVram();
    } finally {
      setBoosting(false);
    }
  };

  return (
    <div
      className="rounded-xl border overflow-hidden shrink-0 transition-colors"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: stallWarn
          ? "rgba(245,158,11,0.55)"
          : streaming
            ? "var(--accent-border)"
            : "var(--border-subtle)",
      }}
    >
      {/* Always-Visible Compact Live Telemetry Strip */}
      <div className="px-3 py-1.5 flex items-center justify-between gap-2 flex-wrap">
        <div className="flex items-center gap-2 min-w-0">
          {/* Live Neural Engine Phase Pill */}
          <span
            className="flex items-center gap-1.5 px-2 py-0.5 rounded-lg font-mono text-[10px] font-semibold shrink-0"
            style={{ backgroundColor: phaseMeta.bg, color: phaseMeta.color }}
          >
            <span
              className={`w-1.5 h-1.5 rounded-full ${phaseMeta.pulse ? "animate-ping" : ""}`}
              style={{ backgroundColor: phaseMeta.color }}
            />
            {phaseMeta.label}
            {streaming && snap && snap.elapsed_ms > 0 && (
              <span className="opacity-80">· {(snap.elapsed_ms / 1000).toFixed(1)}s</span>
            )}
          </span>

          {/* Compact Sparkline */}
          <svg
            width={66}
            height={20}
            viewBox="0 0 66 20"
            className="hidden sm:block shrink-0 rounded bg-black/25 border border-white/5"
            aria-label="Live GPU Utilization Sparkline"
          >
            {miniGpuLine && (
              <polyline
                fill="none"
                stroke="#22D3EE"
                strokeWidth="1.5"
                strokeLinecap="round"
                strokeLinejoin="round"
                points={miniGpuLine}
              />
            )}
          </svg>

          {/* Compact Hardware Readouts */}
          <div className="flex items-center gap-2 font-mono text-[10.5px] flex-wrap">
            <span
              className="flex items-center gap-1"
              style={{ color: gpuUtil >= 50 ? "#22D3EE" : "var(--text-secondary)" }}
              title="NVIDIA GPU Compute Utilization"
            >
              <Zap className="w-3 h-3 text-cyan-400" />
              GPU <strong>{gpuUtil}%</strong>
            </span>
            {snap?.temperature_c != null && (
              <span className="hidden md:inline opacity-75">
                {snap.temperature_c}°C
                {snap.power_draw_w != null ? ` · ${snap.power_draw_w.toFixed(0)}W` : ""}
              </span>
            )}
            <span className="opacity-25">|</span>
            <span
              className="flex items-center gap-1"
              style={{ color: vramPct > 90 ? "#FB7185" : "var(--text-secondary)" }}
              title="GPU VRAM Used / Total"
            >
              VRAM{" "}
              <strong>
                {snap ? (snap.vram_used_mb / 1024).toFixed(1) : "—"}
              </strong>
              /{snap ? (snap.vram_total_mb / 1024).toFixed(0) : "8"}G
            </span>
            <span className="opacity-25">|</span>
            <span
              className="flex items-center gap-1"
              style={{ color: sysCpu >= 80 ? "#F59E0B" : "var(--text-secondary)" }}
              title="Total PC CPU Usage"
            >
              <Cpu className="w-3 h-3 text-indigo-400" />
              CPU <strong>{sysCpu.toFixed(0)}%</strong>
            </span>
            <span className="hidden lg:inline opacity-75" title="Total PC System RAM">
              RAM {snap ? `${snap.sys_ram_used_gb.toFixed(1)}/${snap.sys_ram_total_gb.toFixed(0)}G` : "—"}
            </span>
            {snap && snap.tok_per_sec > 0 && (
              <>
                <span className="opacity-25 hidden md:inline">|</span>
                <span className="hidden md:inline text-emerald-400 font-semibold">
                  {snap.tok_per_sec.toFixed(1)} tok/s
                </span>
              </>
            )}
          </div>
        </div>

        {/* Right Controls */}
        <div className="flex items-center gap-1 shrink-0">
          {snap?.slot_processing !== null && snap?.slot_processing !== undefined && (
            <span
              className="hidden xl:inline-flex items-center gap-1 px-1.5 py-0.5 rounded font-mono text-[9.5px] border"
              style={{
                backgroundColor: snap.slot_processing ? "rgba(34,211,238,0.14)" : "var(--bg-canvas)",
                borderColor: snap.slot_processing ? "rgba(34,211,238,0.35)" : "var(--border-subtle)",
                color: snap.slot_processing ? "#67E8F9" : "var(--text-muted)",
              }}
              title="Direct llama-server /slots GPU worker state"
            >
              SLOT: {snap.slot_processing ? "ACTIVE" : "IDLE"}
            </span>
          )}
          {streaming && (
            <button
              type="button"
              onClick={onStopStream}
              className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10px] font-medium text-rose-300 cursor-pointer hover:bg-rose-500/20"
              style={{ borderColor: "rgba(244,63,94,0.4)" }}
              title="Abort current AI turn immediately"
            >
              <Square className="w-2.5 h-2.5" /> Stop
            </button>
          )}
          <button
            type="button"
            disabled={restarting}
            onClick={() => void handleRestart()}
            className="p-1 rounded-lg border hover:bg-white/10 cursor-pointer disabled:opacity-40"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title="Force-restart GPU Engine & reset VRAM slot if ever sluggish"
          >
            <RefreshCw className={`w-3 h-3 ${restarting ? "animate-spin text-amber-400" : ""}`} />
          </button>
          <button
            type="button"
            onClick={() => setExpanded((e) => !e)}
            className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10px] font-mono cursor-pointer hover:bg-white/10"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
            title={expanded ? "Collapse Neural Cockpit" : "Expand Live AI & PC Mini-Dashboard"}
          >
            <Activity className="w-3 h-3 text-emerald-400" />
            <span>Cockpit</span>
            {expanded ? <ChevronUp className="w-3 h-3" /> : <ChevronDown className="w-3 h-3" />}
          </button>
        </div>
      </div>

      {/* Automatic Watchdog Stall Alert Banner */}
      <AnimatePresence initial={false}>
        {stallWarn && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            className="px-3 py-2 border-t flex items-center justify-between gap-2 text-xs bg-amber-500/15"
            style={{ borderColor: "rgba(245,158,11,0.35)" }}
          >
            <div className="flex items-center gap-2 text-amber-200 min-w-0">
              <AlertTriangle className="w-3.5 h-3.5 text-amber-400 shrink-0" />
              <span className="truncate">
                {snap?.phase === "prefilling_kv"
                  ? `GPU at ${gpuUtil}% during KV prefill (${Math.round((snap?.last_chunk_age_ms ?? 0) / 1000)}s) — ${
                      gpuUtil <= 2 && sysCpu >= 55
                        ? "CPU fallback detected; click Restart GPU for native CUDA offload."
                        : "Pulse Watchdog auto-recovers at 45s."
                    }`
                  : `GPU at ${gpuUtil}% with no token for ${Math.round((snap?.last_chunk_age_ms ?? 0) / 1000)}s — Pulse Watchdog auto-recovers at 18s.`}
              </span>
            </div>
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={onStopStream}
                className="px-2 py-0.5 rounded-md bg-rose-500/25 text-rose-200 text-[10.5px] font-semibold cursor-pointer"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void handleRestart()}
                className="px-2 py-0.5 rounded-md bg-amber-500/30 text-amber-100 text-[10.5px] font-semibold cursor-pointer"
              >
                Restart GPU
              </button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Expandable 4-Card Live AI & PC Mini-Dashboard */}
      <AnimatePresence initial={false}>
        {expanded && (
          <motion.div
            key="cockpit-body"
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            transition={springs.layout}
            className="overflow-hidden border-t"
            style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)" }}
          >
            <div className="p-2.5 grid grid-cols-1 md:grid-cols-2 xl:grid-cols-4 gap-2">
              {/* Card 1: RTX GPU Core, Power & Live Sparkline */}
              <div
                className="rounded-xl border p-2.5 space-y-1.5"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-wider opacity-70">
                  <span className="flex items-center gap-1">
                    <Flame className="w-3 h-3 text-cyan-400" /> GPU Core &amp; Power
                  </span>
                  <span className="text-cyan-300 font-semibold">{gpuUtil}%</span>
                </div>
                <svg
                  viewBox="0 0 180 38"
                  className="w-full h-9 rounded-lg bg-black/30 border border-white/5"
                >
                  {fullGpuLine && (
                    <polyline
                      fill="none"
                      stroke="#22D3EE"
                      strokeWidth="1.8"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      points={fullGpuLine}
                    />
                  )}
                  {fullTpsLine && (
                    <polyline
                      fill="none"
                      stroke="#818CF8"
                      strokeWidth="1.4"
                      strokeDasharray="3 2"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      points={fullTpsLine}
                    />
                  )}
                </svg>
                <div className="flex items-center justify-between text-[10px] font-mono opacity-80">
                  <span className="flex items-center gap-1">
                    <Thermometer className="w-3 h-3 text-amber-400" />
                    {snap?.temperature_c != null ? `${snap.temperature_c}°C` : "—"}
                  </span>
                  <span>
                    {snap?.power_draw_w != null
                      ? `${snap.power_draw_w.toFixed(0)}W${snap.power_limit_w ? `/${snap.power_limit_w.toFixed(0)}W` : ""}`
                      : "—"}
                  </span>
                  <span>{snap?.gpu_clock_mhz ? `${snap.gpu_clock_mhz}MHz` : "—"}</span>
                </div>
              </div>

              {/* Card 2: VRAM & KV Context Window */}
              <div
                className="rounded-xl border p-2.5 space-y-2"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-wider opacity-70">
                  <span className="flex items-center gap-1">
                    <Gauge className="w-3 h-3 text-emerald-400" /> VRAM &amp; KV Budget
                  </span>
                  <button
                    type="button"
                    disabled={boosting || streaming}
                    onClick={() => void handleBoost()}
                    className="text-[9.5px] px-1.5 py-0.2 rounded bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25 cursor-pointer disabled:opacity-40"
                    title="Hibernate idle social tabs & reload model at max GPU layers"
                  >
                    {boosting ? "Boosting..." : "Reclaim"}
                  </button>
                </div>

                {/* VRAM Bar */}
                <div className="space-y-1">
                  <div className="flex justify-between text-[10px] font-mono">
                    <span className="opacity-70">VRAM</span>
                    <span>
                      {snap ? `${(snap.vram_used_mb / 1024).toFixed(2)} / ${(snap.vram_total_mb / 1024).toFixed(1)} GB` : "—"}
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full overflow-hidden bg-white/10">
                    <div
                      className="h-full rounded-full transition-all duration-300"
                      style={{
                        width: `${vramPct}%`,
                        backgroundColor:
                          vramPct > 92 ? "#F43F5E" : vramPct > 80 ? "#F59E0B" : "#10B981",
                      }}
                    />
                  </div>
                </div>

                {/* Context KV Bar */}
                <div className="space-y-1">
                  <div className="flex justify-between text-[10px] font-mono">
                    <span className="opacity-70">KV Context</span>
                    <span>
                      {snap ? `${(snap.prompt_tokens / 1000).toFixed(1)}k / ${(snap.ctx_size / 1000).toFixed(1)}k` : "—"}
                    </span>
                  </div>
                  <div className="h-1.5 rounded-full overflow-hidden bg-white/10">
                    <div
                      className="h-full rounded-full transition-all duration-300"
                      style={{
                        width: `${ctxPct}%`,
                        backgroundColor:
                          ctxPct > 80 ? "#F59E0B" : "#6366F1",
                      }}
                    />
                  </div>
                </div>
              </div>

              {/* Card 3: PC CPU & Memory Process Breakdown */}
              <div
                className="rounded-xl border p-2.5 space-y-1.5"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-wider opacity-70">
                  <span className="flex items-center gap-1">
                    <HardDrive className="w-3 h-3 text-indigo-400" /> PC CPU &amp; RAM
                  </span>
                  <span className="text-indigo-300 font-semibold">{sysCpu.toFixed(0)}% CPU</span>
                </div>
                <svg
                  viewBox="0 0 180 28"
                  className="w-full h-7 rounded-lg bg-black/25 border border-white/5"
                >
                  {fullCpuLine && (
                    <polyline
                      fill="none"
                      stroke="#A5B4FC"
                      strokeWidth="1.6"
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      points={fullCpuLine}
                    />
                  )}
                </svg>
                <div className="grid grid-cols-2 gap-x-2 gap-y-0.5 text-[9.5px] font-mono opacity-80">
                  <span>
                    RAM: {snap ? `${snap.sys_ram_used_gb.toFixed(1)}/${snap.sys_ram_total_gb.toFixed(0)}G` : "—"} ({sysRamPct.toFixed(0)}%)
                  </span>
                  <span className="text-right text-emerald-300">
                    Pulse: {snap ? `${snap.pulse_ram_mb.toFixed(0)}MB` : "—"}
                  </span>
                  <span>
                    LLM: {snap ? `${snap.llama_ram_mb.toFixed(0)}MB` : "—"} ({snap ? `${snap.llama_cpu_pct.toFixed(0)}%` : "0%"})
                  </span>
                  <span className="text-right opacity-70">
                    WebViews: {snap ? `${snap.webview_ram_mb.toFixed(0)}MB` : "—"}
                  </span>
                </div>
              </div>

              {/* Card 4: Live AI Brain Pipeline & Watchdog */}
              <div
                className="rounded-xl border p-2.5 space-y-1.5"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between text-[10px] font-mono uppercase tracking-wider opacity-70">
                  <span className="flex items-center gap-1">
                    <ShieldAlert className="w-3 h-3 text-purple-400" /> AI Brain &amp; Watchdog
                  </span>
                  <span>
                    R{snap?.round || 0}/{snap?.max_rounds || 6}
                  </span>
                </div>

                {/* 4-Stage Pipeline Indicator */}
                <div className="grid grid-cols-4 gap-1">
                  {PIPELINE_STEPS.map((step, idx) => {
                    const active = phaseMeta.stepIdx === idx;
                    const passed = phaseMeta.stepIdx > idx;
                    return (
                      <div
                        key={step}
                        className="text-center py-0.5 rounded font-mono text-[9px] border transition-colors"
                        style={{
                          backgroundColor: active
                            ? phaseMeta.bg
                            : passed
                              ? "rgba(16,185,129,0.12)"
                              : "var(--bg-canvas)",
                          borderColor: active
                            ? phaseMeta.color
                            : passed
                              ? "rgba(16,185,129,0.3)"
                              : "var(--border-subtle)",
                          color: active
                            ? phaseMeta.color
                            : passed
                              ? "#34D399"
                              : "var(--text-muted)",
                        }}
                      >
                        {step}
                      </div>
                    );
                  })}
                </div>

                <div className="text-[10px] truncate opacity-85" title={phaseDetail}>
                  {snap?.active_tool ? (
                    <span className="font-mono text-amber-300 flex items-center gap-1">
                      <Wrench className="w-2.5 h-2.5 shrink-0" />
                      {snap.active_tool}
                    </span>
                  ) : (
                    phaseDetail
                  )}
                </div>

                <div className="flex items-center justify-between text-[9.5px] font-mono opacity-75">
                  <span>
                    Peak {snap ? snap.peak_tok_per_sec.toFixed(0) : "0"} t/s · TTFT{" "}
                    {snap?.ttft_ms ? `${snap.ttft_ms}ms` : "—"}
                  </span>
                  <span>
                    Tools {snap?.tools_executed ?? 0}
                    {snap && snap.stalls_recovered > 0 ? ` · 🛡${snap.stalls_recovered}` : ""}
                  </span>
                </div>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};

import React, { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertTriangle,
  ChevronDown,
  ChevronUp,
  Gauge,
  RefreshCw,
  Square,
  Thermometer,
  Wrench,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import type {
  AiPcTelemetrySnapshot,
  LlmEnginePhaseEvent,
  LlmRuntimeBenchmark,
} from "../../types";

interface AiTelemetryCockpitProps {
  streaming: boolean;
  livePhase: LlmEnginePhaseEvent | null;
  onStopStream: () => void;
  onRestartEngine: () => Promise<void>;
  onBoostVram: () => Promise<void>;
  providerLabel?: string;
  isCloudProvider?: boolean;
}

const PHASE_META: Record<string, { label: string; color: string; pulse: boolean }> = {
  idle: { label: "Ready", color: "#34D399", pulse: false },
  assembling_context: { label: "Context", color: "#A5B4FC", pulse: true },
  prefilling_kv: { label: "Prefill", color: "#38BDF8", pulse: true },
  deep_reasoning: { label: "Deep Think", color: "#C084FC", pulse: true },
  running_tool: { label: "Tool", color: "#FBBF24", pulse: true },
  enforcing_action: { label: "Verify", color: "#F472B6", pulse: true },
  generating: { label: "Streaming", color: "#22D3EE", pulse: true },
  recovering: { label: "Watchdog", color: "#FB7185", pulse: true },
};

function buildSparklinePoints(values: number[], maxVal: number, width: number, height: number): string {
  if (values.length < 2) return "";
  const safeMax = Math.max(maxVal, 1);
  const stepX = width / Math.max(1, values.length - 1);
  return values
    .map((v, i) => {
      const x = (i * stepX).toFixed(1);
      const y = (height - (Math.min(v, safeMax) / safeMax) * (height - 3) - 1.5).toFixed(1);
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
  providerLabel,
  isCloudProvider = false,
}) => {
  const [expanded, setExpanded] = useState(false);
  const [snap, setSnap] = useState<AiPcTelemetrySnapshot | null>(null);
  const [gpuHist, setGpuHist] = useState<number[]>(() => Array(20).fill(0));
  const [restarting, setRestarting] = useState(false);
  const [boosting, setBoosting] = useState(false);
  const [benchmarking, setBenchmarking] = useState(false);
  const [lastBench, setLastBench] = useState<LlmRuntimeBenchmark | null>(null);
  const [benchErr, setBenchErr] = useState<string | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  const handleBenchmark = async () => {
    setBenchmarking(true);
    setBenchErr(null);
    try {
      const res = await api.benchmarkLocalLlmRuntime();
      setLastBench(res);
    } catch (e) {
      setBenchErr(String(e));
    } finally {
      setBenchmarking(false);
    }
  };

  useEffect(() => {
    let alive = true;
    const poll = async () => {
      if (document.visibilityState !== "visible") return;
      try {
        const next = await api.getAiPcTelemetry();
        if (!alive) return;
        setSnap(next);
        setGpuHist((prev) => [...prev.slice(-23), next.gpu_util_pct]);
      } catch {
        // ignore transient poll errors
      }
    };
    void poll();
    const id = window.setInterval(() => void poll(), streaming ? 950 : 3000);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [streaming]);

  // Close popover on outside click
  useEffect(() => {
    if (!expanded) return;
    const onDocClick = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setExpanded(false);
      }
    };
    window.addEventListener("mousedown", onDocClick);
    return () => window.removeEventListener("mousedown", onDocClick);
  }, [expanded]);

  const effectivePhase = streaming
    ? livePhase?.phase && livePhase.phase !== "idle"
      ? livePhase.phase
      : snap?.phase && snap.phase !== "idle"
        ? snap.phase
        : "prefilling_kv"
    : snap?.phase || "idle";

  const phaseMeta = PHASE_META[effectivePhase] ?? PHASE_META.idle;
  const isEngineReady = snap?.engine_state === "ready";
  const statusColor = isCloudProvider
    ? streaming
      ? "#22D3EE"
      : "#34D399"
    : !streaming && !isEngineReady
      ? "#64748B"
      : phaseMeta.color;
  const statusText = isCloudProvider
    ? streaming
      ? phaseMeta.label
      : providerLabel || "Cloud"
    : !streaming && !isEngineReady
      ? "Standby"
      : phaseMeta.label;

  const vramPct =
    snap && snap.vram_total_mb > 0 ? Math.min(100, (snap.vram_used_mb / snap.vram_total_mb) * 100) : 0;
  const ctxPct =
    snap && snap.ctx_size > 0 ? Math.min(100, (snap.prompt_tokens / snap.ctx_size) * 100) : 0;
  const gpuUtil = snap?.gpu_util_pct ?? 0;
  const sysCpu = snap?.sys_cpu_pct ?? 0;
  const stallWarn = Boolean(streaming && !isCloudProvider && snap?.stall_warning);
  const partialOffload = Boolean(
    !isCloudProvider &&
      snap &&
      snap.engine_state === "ready" &&
      snap.gpu_layers_used > 0 &&
      snap.gpu_layers_used < 99
  );

  const miniLine = useMemo(() => buildSparklinePoints(gpuHist.slice(-16), 100, 42, 13), [gpuHist]);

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
    <div ref={containerRef} className="relative shrink-0">
      {/* Whisper-Thin Minimalist Live Hardware Strip */}
      <div
        className="h-[30px] px-3 border-b flex items-center justify-between gap-2 select-none"
        style={{
          backgroundColor: stallWarn ? "rgba(245, 158, 11, 0.1)" : "rgba(5, 8, 17, 0.86)",
          borderColor: stallWarn ? "rgba(245, 158, 11, 0.35)" : "rgba(148, 163, 184, 0.12)",
        }}
      >
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex items-center gap-2 min-w-0 flex-1 text-left cursor-pointer group"
          title="Click for detailed GPU, VRAM, KV context & PC diagnostics"
        >
          {/* Minimalist Glowing Dot + Phase */}
          <span className="flex items-center gap-1.5 font-mono text-[10px] font-semibold shrink-0" style={{ color: statusColor }}>
            <span
              className={`w-1.5 h-1.5 rounded-full ${phaseMeta.pulse && streaming ? "animate-ping" : ""}`}
              style={{ backgroundColor: statusColor, boxShadow: `0 0 8px ${statusColor}` }}
            />
            {statusText}
          </span>

          {/* Tiny GPU Sparkline */}
          {!isCloudProvider && (
            <svg width={42} height={13} viewBox="0 0 42 13" className="shrink-0 opacity-75">
              {miniLine && (
                <polyline
                  fill="none"
                  stroke="#22D3EE"
                  strokeWidth="1.25"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  points={miniLine}
                />
              )}
            </svg>
          )}

          {/* Minimalist Monospace Readouts */}
          <div className="flex items-center gap-2 font-mono text-[10px] text-slate-400 truncate">
            {snap && snap.tok_per_sec > 0 && (
              <span className="text-emerald-400 font-semibold">{snap.tok_per_sec.toFixed(0)} t/s</span>
            )}
            {!isCloudProvider && snap && snap.vram_total_mb > 0 && (
              <span style={{ color: vramPct > 90 ? "#FB7185" : undefined }}>
                VRAM {(snap.vram_used_mb / 1024).toFixed(1)}/{(snap.vram_total_mb / 1024).toFixed(0)}G
              </span>
            )}
            {!isCloudProvider && (
              <span className="hidden sm:inline" style={{ color: gpuUtil >= 50 ? "#67E8F9" : undefined }}>
                GPU {gpuUtil}%
              </span>
            )}
            <span className="hidden md:inline">CPU {sysCpu.toFixed(0)}%</span>
            {snap?.active_tool && streaming && (
              <span className="text-amber-300 flex items-center gap-1 truncate">
                <Wrench className="w-2.5 h-2.5 shrink-0" />
                {snap.active_tool}
              </span>
            )}
          </div>
        </button>

        {/* Right Minimalist Action Controls */}
        <div className="flex items-center gap-1 shrink-0">
          {partialOffload && !streaming && (
            <button
              type="button"
              disabled={boosting}
              onClick={() => void handleBoost()}
              className="flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-amber-500/20 text-amber-300 font-mono text-[9.5px] font-semibold cursor-pointer hover:bg-amber-500/30 disabled:opacity-40"
              title={`Partial GPU offload (${snap?.gpu_layers_used} layers on GPU) causes slow tok/s. Click to hibernate idle WebViews & reload 100% on GPU!`}
            >
              <Gauge className="w-2.5 h-2.5" />
              {boosting ? "Boosting..." : `Partial ${snap?.gpu_layers_used}L · Boost`}
            </button>
          )}
          {stallWarn && (
            <button
              type="button"
              onClick={() => void handleRestart()}
              className="flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-amber-500/20 text-amber-300 font-mono text-[9.5px] font-semibold cursor-pointer hover:bg-amber-500/30"
              title="GPU appears stalled — click to reset VRAM slot"
            >
              <AlertTriangle className="w-2.5 h-2.5" />
              Reset GPU
            </button>
          )}
          {streaming && (
            <button
              type="button"
              onClick={onStopStream}
              className="flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-rose-500/20 text-rose-300 font-mono text-[9.5px] font-semibold cursor-pointer hover:bg-rose-500/30"
              title="Stop current generation"
            >
              <Square className="w-2.5 h-2.5" />
              Stop
            </button>
          )}
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="p-1 rounded-md text-slate-500 hover:text-slate-200 hover:bg-white/5 cursor-pointer transition-colors"
            title={expanded ? "Hide performance popover" : "Inspect performance details"}
          >
            {expanded ? <ChevronUp className="w-3 h-3" /> : <ChevronDown className="w-3 h-3" />}
          </button>
        </div>
      </div>

      {/* Floating Minimalist Diagnostics Popover (zero vertical shift in chat!) */}
      <AnimatePresence>
        {expanded && (
          <motion.div
            key="telemetry-popover"
            initial={{ opacity: 0, y: -6, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -6, scale: 0.98 }}
            transition={springs.snappy}
            className="absolute left-2.5 right-2.5 top-[34px] z-40 rounded-2xl border p-3 backdrop-blur-xl shadow-2xl space-y-2.5"
            style={{
              backgroundColor: "rgba(7, 11, 22, 0.96)",
              borderColor: "rgba(52, 211, 153, 0.24)",
              boxShadow: "0 18px 42px rgba(0, 0, 0, 0.65)",
            }}
          >
            <div className="flex items-center justify-between text-[10px] font-mono text-slate-400">
              <span className="uppercase tracking-wider font-semibold text-slate-300 flex items-center gap-1.5">
                <span>Performance</span>
                {!isCloudProvider && snap?.engine_state === "ready" && (
                  <span
                    className="px-1.5 py-0.2 rounded text-[9px]"
                    style={{
                      backgroundColor: partialOffload
                        ? "rgba(245,158,11,0.18)"
                        : "rgba(16,185,129,0.16)",
                      color: partialOffload ? "#FBBF24" : "#34D399",
                    }}
                  >
                    {partialOffload ? `PARTIAL ${snap.gpu_layers_used}L` : "100% GPU"}
                  </span>
                )}
              </span>
              <span className="flex items-center gap-2">
                {snap?.temperature_c != null && (
                  <span className="flex items-center gap-0.5 text-amber-300">
                    <Thermometer className="w-3 h-3" />
                    {snap.temperature_c}°C
                  </span>
                )}
                {snap?.power_draw_w != null && <span>{snap.power_draw_w.toFixed(0)}W</span>}
                <span>Peak {snap ? snap.peak_tok_per_sec.toFixed(0) : "0"} t/s</span>
              </span>
            </div>

            {/* Clean Progress Bars */}
            <div className="grid grid-cols-2 gap-2.5">
              <div className="space-y-1">
                <div className="flex justify-between font-mono text-[9.5px] text-slate-400">
                  <span>VRAM</span>
                  <span className="text-slate-200">
                    {snap && snap.vram_total_mb > 0
                      ? `${(snap.vram_used_mb / 1024).toFixed(1)}/${(snap.vram_total_mb / 1024).toFixed(1)}G`
                      : "N/A"}
                  </span>
                </div>
                <div className="h-1.5 rounded-full overflow-hidden bg-white/10">
                  <div
                    className="h-full rounded-full transition-all duration-300"
                    style={{
                      width: `${vramPct}%`,
                      backgroundColor: vramPct > 92 ? "#F43F5E" : vramPct > 80 ? "#F59E0B" : "#10B981",
                    }}
                  />
                </div>
              </div>

              <div className="space-y-1">
                <div className="flex justify-between font-mono text-[9.5px] text-slate-400">
                  <span>KV Context</span>
                  <span className="text-slate-200">
                    {snap ? `${(snap.prompt_tokens / 1000).toFixed(1)}k/${(snap.ctx_size / 1000).toFixed(1)}k` : "—"}
                  </span>
                </div>
                <div className="h-1.5 rounded-full overflow-hidden bg-white/10">
                  <div
                    className="h-full rounded-full transition-all duration-300"
                    style={{
                      width: `${ctxPct}%`,
                      backgroundColor: ctxPct > 80 ? "#F59E0B" : "#22D3EE",
                    }}
                  />
                </div>
              </div>
            </div>

            {/* 3-Layer Speed Telemetry Strip (Decode · Prefill/Reasoning · Local Retrieval) */}
            <div className="grid grid-cols-3 gap-1.5 font-mono text-[9.5px]">
              <div className="px-2 py-1 rounded-lg bg-white/[0.04] border border-white/10">
                <div className="text-slate-500 text-[8.5px] uppercase">L1 Decode</div>
                <div className="text-emerald-300 font-semibold truncate">
                  {snap && snap.ttft_ms > 0 ? `TTFT ${snap.ttft_ms}ms` : snap?.spec_accelerator ?? "100% GPU"}
                </div>
              </div>
              <div className="px-2 py-1 rounded-lg bg-white/[0.04] border border-white/10">
                <div className="text-slate-500 text-[8.5px] uppercase">L2 Prefill/Think</div>
                <div className="text-cyan-300 font-semibold truncate">
                  {snap?.kv_cached_tokens
                    ? `KV ${snap.kv_cached_tokens}t`
                    : snap?.reasoning_tier === "high"
                      ? "Tier 2 High"
                      : snap?.reasoning_tier === "low_medium"
                        ? "Tier 1 Med"
                        : "Tier 0 Fast"}
                </div>
              </div>
              <div className="px-2 py-1 rounded-lg bg-white/[0.04] border border-white/10">
                <div className="text-slate-500 text-[8.5px] uppercase">L3 Memory</div>
                <div className="text-violet-300 font-semibold truncate">
                  {snap?.cache_hit
                    ? `Cache ${snap.retrieval_ms?.toFixed(1) ?? "0.1"}ms`
                    : snap?.fast_path
                      ? `Direct ${snap.retrieval_ms?.toFixed(1) ?? "1.0"}ms`
                      : `${(snap?.retrieval_ms ?? 0).toFixed(1)}ms RRF`}
                </div>
              </div>
            </div>

            {lastBench && (
              <div className="p-2 rounded-xl border border-cyan-400/30 bg-cyan-950/30 font-mono text-[9.5px] space-y-1">
                <div className="flex items-center justify-between text-cyan-200 font-semibold">
                  <span>Live 3-Layer Benchmark</span>
                  <span>{lastBench.decode_tok_per_sec.toFixed(1)} tok/s</span>
                </div>
                <div className="text-slate-300">
                  Cold {lastBench.cold_ttft_ms}ms · Warm KV {lastBench.warm_kv_ttft_ms}ms ({lastBench.kv_cached_tokens}t cached) · L3 {lastBench.retrieval_ms.toFixed(2)}ms · VRAM {(lastBench.vram_used_mb / 1024).toFixed(1)}/{(lastBench.vram_total_mb / 1024).toFixed(1)}G
                </div>
                <div className="text-emerald-300/90 text-[9px]">{lastBench.recommendation}</div>
              </div>
            )}
            {benchErr && (
              <div className="text-[9.5px] font-mono text-rose-300 px-2 py-1 rounded-lg bg-rose-500/10 border border-rose-500/25">
                {benchErr}
              </div>
            )}

            {/* Process Footprint + Hardware Controls */}
            <div className="pt-1.5 border-t flex items-center justify-between gap-2 text-[10px] font-mono text-slate-400" style={{ borderColor: "rgba(148,163,184,0.14)" }}>
              <span>
                Pulse {snap ? `${snap.pulse_ram_mb.toFixed(0)}MB` : "—"} · RAM{" "}
                {snap ? `${snap.sys_ram_used_gb.toFixed(1)}/${snap.sys_ram_total_gb.toFixed(0)}G` : "—"}
              </span>
              <div className="flex items-center gap-1.5 shrink-0">
                {!isCloudProvider && snap?.engine_state === "ready" && (
                  <button
                    type="button"
                    disabled={benchmarking || streaming}
                    onClick={() => void handleBenchmark()}
                    className="flex items-center gap-1 px-2 py-0.5 rounded-lg bg-cyan-500/15 text-cyan-300 hover:bg-cyan-500/25 cursor-pointer disabled:opacity-40"
                    title="Measure live TTFT, KV prefix hit, tok/s, VRAM residency & local retrieval latency"
                  >
                    <Gauge className="w-3 h-3" />
                    {benchmarking ? "Testing..." : "Bench"}
                  </button>
                )}
                <button
                  type="button"
                  disabled={boosting || streaming}
                  onClick={() => void handleBoost()}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-lg bg-emerald-500/15 text-emerald-300 hover:bg-emerald-500/25 cursor-pointer disabled:opacity-40"
                  title="Hibernate idle social webviews & reclaim VRAM"
                >
                  <Gauge className="w-3 h-3" />
                  {boosting ? "..." : "Reclaim"}
                </button>
                <button
                  type="button"
                  disabled={restarting}
                  onClick={() => void handleRestart()}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-slate-300 hover:bg-white/10 cursor-pointer disabled:opacity-40"
                  style={{ borderColor: "rgba(148,163,184,0.22)" }}
                  title="Restart local GPU inference engine"
                >
                  <RefreshCw className={`w-3 h-3 ${restarting ? "animate-spin text-amber-400" : ""}`} />
                  Restart
                </button>
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};

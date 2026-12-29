import React, { useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  Check,
  Clapperboard,
  Copy,
  Eye,
  Film,
  Flame,
  Loader2,
  MessageSquareQuote,
  Palette,
  RefreshCw,
  Send,
  Sparkles,
  Volume2,
  Wand2,
  X,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import type { VideoAnalysisProgressEvent, VideoAnalysisResult } from "../../types";

interface VideoIntelligenceDrawerProps {
  analysis: VideoAnalysisResult | null;
  analyzing: boolean;
  progress?: VideoAnalysisProgressEvent | null;
  boardId?: string | null;
  onClose: () => void;
  onReanalyze: (goal: string, platforms: string[]) => Promise<void>;
  onSpawnBeats: (assetHash: string) => Promise<void>;
  onLaunchSocialPipeline: (analysis: VideoAnalysisResult) => Promise<void>;
  onCopyText: (text: string) => void;
  onToast: (msg: string, tone?: "info" | "success" | "warning" | "error") => void;
}

const ALL_PLATFORMS = [
  { id: "tiktok", label: "TikTok", color: "#FE2C55" },
  { id: "instagram", label: "Instagram", color: "#E1306C" },
  { id: "youtube", label: "YouTube", color: "#FF0000" },
  { id: "x", label: "X / Twitter", color: "#38BDF8" },
  { id: "linkedin", label: "LinkedIn", color: "#0A66C2" },
];

export const VideoIntelligenceDrawer: React.FC<VideoIntelligenceDrawerProps> = ({
  analysis,
  analyzing,
  progress,
  boardId,
  onClose,
  onReanalyze,
  onSpawnBeats,
  onLaunchSocialPipeline,
  onCopyText,
  onToast,
}) => {
  const [activePlat, setActivePlat] = useState<string>("tiktok");
  const [goalDraft, setGoalDraft] = useState(
    "Capture what actually happens in the scenes & dialogue and write authentic, scroll-stopping multi-platform captions."
  );
  const [selectedPlatforms, setSelectedPlatforms] = useState<string[]>([
    "tiktok",
    "instagram",
    "youtube",
    "x",
    "linkedin",
  ]);
  const [spawning, setSpawning] = useState(false);
  const [savingVault, setSavingVault] = useState(false);
  const [launchingAuto, setLaunchingAuto] = useState(false);
  const [showContactSheet, setShowContactSheet] = useState(false);

  const currentPost = useMemo(() => {
    if (!analysis?.platform_posts?.length) return null;
    return (
      analysis.platform_posts.find((p) => p.platform === activePlat) ??
      analysis.platform_posts[0]
    );
  }, [analysis, activePlat]);

  const hookColor =
    (analysis?.hook_score ?? 0) >= 82
      ? "#10B981"
      : (analysis?.hook_score ?? 0) >= 68
        ? "#F59E0B"
        : "#F43F5E";

  const visionBadge = useMemo(() => {
    const mode = analysis?.vision_mode || "";
    if (mode === "local_vision_whisper") {
      return { label: "Vision + Whisper", color: "#34D399", bg: "rgba(16,185,129,0.16)" };
    }
    if (mode === "local_vision_mmproj") {
      return { label: "Local GPU Vision", color: "#22D3EE", bg: "rgba(34,211,238,0.16)" };
    }
    if (mode === "local_9b_whisper") {
      return { label: "Local AI + Whisper", color: "#A78BFA", bg: "rgba(139,92,246,0.16)" };
    }
    if (mode.startsWith("cloud_vision")) {
      return { label: "Cloud Vision AI", color: "#38BDF8", bg: "rgba(56,189,248,0.16)" };
    }
    return { label: "Needs Vision AI", color: "#FBBF24", bg: "rgba(245,158,11,0.16)" };
  }, [analysis?.vision_mode]);

  const handleSaveAllToCaptionVault = async () => {
    if (!analysis) return;
    setSavingVault(true);
    try {
      for (const p of analysis.platform_posts) {
        await api.upsertContentDraft({
          title: `${analysis.file_name} · ${p.platform.toUpperCase()}`,
          platform: p.platform,
          hook: p.hook,
          caption: p.cta ? `${p.caption}\n\n${p.cta}` : p.caption,
          hashtags: p.hashtags,
          status: "ready",
        });
      }
      onToast(
        `Saved ${analysis.platform_posts.length} tailored platform captions into Caption Vault!`,
        "success"
      );
    } catch (e) {
      onToast(`Failed saving drafts: ${String(e)}`, "error");
    } finally {
      setSavingVault(false);
    }
  };

  return (
    <motion.div
      initial={{ x: 480, opacity: 0.7 }}
      animate={{ x: 0, opacity: 1 }}
      exit={{ x: 480, opacity: 0 }}
      transition={{ type: "spring", stiffness: 360, damping: 32 }}
      className="w-[475px] max-w-[92vw] h-full border-l flex flex-col shrink-0 z-30 shadow-2xl overflow-hidden"
      style={{
        backgroundColor: "var(--bg-surface)",
        borderColor: "var(--border-strong)",
      }}
    >
      {/* Header */}
      <div
        className="px-4 py-3 border-b flex items-center justify-between gap-2 shrink-0"
        style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center gap-2 min-w-0">
          <div className="w-7 h-7 rounded-lg bg-gradient-to-br from-pink-500/25 to-indigo-500/25 border border-pink-500/35 flex items-center justify-center shrink-0">
            <Sparkles className="w-3.5 h-3.5 text-pink-400" />
          </div>
          <div className="min-w-0">
            <div className="text-xs font-semibold flex items-center gap-1.5 flex-wrap">
              <span>AI Video Intelligence Lab</span>
              {analysis && (
                <span
                  className="text-[9.5px] font-mono px-1.5 py-0.5 rounded border"
                  style={{
                    backgroundColor: visionBadge.bg,
                    borderColor: `${visionBadge.color}55`,
                    color: visionBadge.color,
                  }}
                >
                  {visionBadge.label}
                </span>
              )}
            </div>
            <div className="text-[10.5px] truncate opacity-65">
              {analysis?.genre_vibe ? `${analysis.genre_vibe} · ` : ""}
              {analysis?.file_name || "Extracting scene cuts, Whisper dialogue & Vision insights..."}
            </div>
          </div>
        </div>
        <button
          onClick={onClose}
          className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer opacity-75 hover:opacity-100"
        >
          <X className="w-4 h-4" />
        </button>
      </div>

      {/* Live Multi-Stage Progress Bar (Zero Mystery Waiting!) */}
      {(analyzing || progress) && (
        <div
          className="px-4 py-2.5 border-b space-y-1.5 shrink-0"
          style={{
            background: "linear-gradient(90deg, rgba(236,72,153,0.12), rgba(34,211,238,0.10))",
            borderColor: "rgba(236,72,153,0.3)",
          }}
        >
          <div className="flex items-center justify-between text-[11px]">
            <span className="flex items-center gap-1.5 font-medium text-pink-100 truncate">
              <Loader2 className="w-3.5 h-3.5 text-pink-400 animate-spin shrink-0" />
              {progress?.detail || "Analyzing video frames & audio on Pulse Studio engine..."}
            </span>
            <span className="font-mono text-[10px] text-cyan-300 shrink-0 ml-2">
              {progress?.percent ?? 35}%
            </span>
          </div>
          <div className="w-full h-1.5 rounded-full bg-black/40 overflow-hidden">
            <div
              className="h-full rounded-full transition-all duration-300"
              style={{
                width: `${progress?.percent ?? 35}%`,
                background: "linear-gradient(90deg, #EC4899, #22D3EE)",
              }}
            />
          </div>
        </div>
      )}

      {/* Body */}
      <div className="flex-1 overflow-y-auto p-4 space-y-4">
        {analyzing && !analysis ? (
          <div className="py-16 flex flex-col items-center justify-center text-center gap-3">
            <div className="w-12 h-12 rounded-2xl bg-pink-500/15 border border-pink-500/30 flex items-center justify-center">
              <Loader2 className="w-6 h-6 text-pink-400 animate-spin" />
            </div>
            <div className="text-sm font-semibold">Watching &amp; Listening to Your Video...</div>
            <div className="text-[11px] opacity-65 max-w-xs leading-relaxed">
              Detecting scene cuts, stitching a 9-panel Storyboard Contact Sheet, transcribing dialogue via local Whisper, and running Vision AI on your RTX GPU.
            </div>
          </div>
        ) : !analysis ? (
          <div className="py-16 text-center text-xs opacity-60">
            Drop or select a video card to run Sight + Sound Video Intelligence.
          </div>
        ) : (
          <>
            {/* Primary Studio Pipeline CTA */}
            <div
              className="p-3 rounded-2xl border space-y-2.5"
              style={{
                background:
                  "linear-gradient(135deg, rgba(236,72,153,0.12), rgba(99,102,241,0.12))",
                borderColor: "rgba(236,72,153,0.35)",
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <div>
                  <div className="text-[11.5px] font-semibold text-pink-200 flex items-center gap-1.5">
                    <Zap className="w-3.5 h-3.5 text-pink-400" />
                    Auto-Review &amp; Social Publish Pipeline
                  </div>
                  <div className="text-[10.5px] opacity-75">
                    Opens editable Taste Review Studio before staging &amp; posting.
                  </div>
                </div>
                <button
                  disabled={launchingAuto}
                  onClick={async () => {
                    setLaunchingAuto(true);
                    try {
                      await onLaunchSocialPipeline(analysis);
                    } finally {
                      setLaunchingAuto(false);
                    }
                  }}
                  className="px-3 py-1.5 rounded-xl bg-gradient-to-r from-pink-500 to-indigo-500 text-white text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:brightness-110 shrink-0 disabled:opacity-50"
                >
                  {launchingAuto ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <Send className="w-3.5 h-3.5" />
                  )}
                  Review &amp; Post
                </button>
              </div>
              <div className="flex flex-wrap gap-1.5">
                {boardId && (
                  <button
                    disabled={spawning}
                    onClick={async () => {
                      setSpawning(true);
                      try {
                        await onSpawnBeats(analysis.asset_hash);
                      } finally {
                        setSpawning(false);
                      }
                    }}
                    className="flex-1 px-2.5 py-1.5 rounded-xl border text-[11px] font-medium flex items-center justify-center gap-1.5 cursor-pointer hover:bg-white/10 disabled:opacity-50"
                    style={{
                      backgroundColor: "rgba(9,9,11,0.5)",
                      borderColor: "rgba(255,255,255,0.14)",
                    }}
                  >
                    {spawning ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : (
                      <Clapperboard className="w-3.5 h-3.5 text-indigo-400" />
                    )}
                    Spawn Palette + Wired Beats
                  </button>
                )}
                <button
                  disabled={savingVault}
                  onClick={() => void handleSaveAllToCaptionVault()}
                  className="flex-1 px-2.5 py-1.5 rounded-xl border text-[11px] font-medium flex items-center justify-center gap-1.5 cursor-pointer hover:bg-white/10 disabled:opacity-50"
                  style={{
                    backgroundColor: "rgba(9,9,11,0.5)",
                    borderColor: "rgba(255,255,255,0.14)",
                  }}
                >
                  {savingVault ? (
                    <Loader2 className="w-3.5 h-3.5 animate-spin" />
                  ) : (
                    <Check className="w-3.5 h-3.5 text-emerald-400" />
                  )}
                  Save All to Caption Vault
                </button>
              </div>
            </div>

            {/* Studio Telemetry + Hook Score */}
            <div className="grid grid-cols-3 gap-2">
              <div
                className="p-2.5 rounded-xl border flex flex-col justify-between"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[10px] opacity-60 flex items-center gap-1">
                  <Flame className="w-3 h-3" style={{ color: hookColor }} />
                  Hook Score
                </div>
                <div className="font-mono text-xl font-bold mt-1" style={{ color: hookColor }}>
                  {analysis.hook_score}
                  <span className="text-[10px] opacity-50 font-normal">/100</span>
                </div>
              </div>
              <div
                className="p-2.5 rounded-xl border flex flex-col justify-between"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[10px] opacity-60 flex items-center gap-1">
                  <Film className="w-3 h-3 text-cyan-400" />
                  Cuts &amp; Format
                </div>
                <div className="font-mono text-xs font-semibold mt-1">
                  {analysis.aspect_ratio} · {analysis.duration_secs.toFixed(1)}s
                </div>
                <div className="font-mono text-[9.5px] opacity-55">
                  {analysis.scene_cut_timestamps?.length ?? 0} cuts · {Math.round(analysis.fps)}fps
                </div>
              </div>
              <div
                className="p-2.5 rounded-xl border flex flex-col justify-between"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <div className="text-[10px] opacity-60 flex items-center gap-1">
                  <Volume2 className="w-3 h-3 text-amber-400" />
                  Audio Hook
                </div>
                <div className="font-mono text-xs font-semibold mt-1 capitalize">
                  {analysis.audio.hook_energy}
                </div>
                <div className="font-mono text-[9.5px] opacity-55">
                  {analysis.transcript_segments?.length
                    ? `${analysis.transcript_segments.length} speech lines`
                    : analysis.audio.mean_volume_db !== null
                      ? `${analysis.audio.mean_volume_db} dB avg`
                      : "No audio"}
                </div>
              </div>
            </div>

            {/* Keyframe Filmstrip + Optional 3x3 Vision Contact Sheet Toggle */}
            {analysis.keyframes.length > 0 && (
              <div className="space-y-1.5">
                <div className="flex items-center justify-between">
                  <div className="text-[10.5px] font-semibold uppercase tracking-wider opacity-65 flex items-center gap-1.5">
                    <Eye className="w-3.5 h-3.5 text-cyan-400" />
                    Scene-Cut Filmstrip ({analysis.keyframes.length} Beats)
                  </div>
                  {analysis.contact_sheet_url && (
                    <button
                      onClick={() => setShowContactSheet((v) => !v)}
                      className="text-[10px] font-mono text-cyan-300 hover:underline cursor-pointer"
                    >
                      {showContactSheet ? "Show Strip" : "View 3×3 Vision Sheet"}
                    </button>
                  )}
                </div>
                {showContactSheet && analysis.contact_sheet_url ? (
                  <div
                    className="rounded-xl border overflow-hidden bg-black"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <img
                      src={analysis.contact_sheet_url}
                      alt="3x3 Storyboard Contact Sheet"
                      className="w-full h-auto object-contain"
                    />
                  </div>
                ) : (
                  <div className="grid grid-cols-3 gap-1.5">
                    {analysis.keyframes.map((kf, idx) => (
                      <div
                        key={kf.asset_hash + idx}
                        className="rounded-lg border overflow-hidden group cursor-pointer"
                        style={{
                          backgroundColor: "var(--bg-canvas)",
                          borderColor: "var(--border-subtle)",
                        }}
                        onClick={() => {
                          onCopyText(`${kf.label} (${kf.timestamp_secs.toFixed(1)}s)`);
                        }}
                        title={`${kf.label} at ${kf.timestamp_secs.toFixed(1)}s — click to copy timestamp`}
                      >
                        <div className="aspect-[16/10] bg-black overflow-hidden">
                          <img
                            src={kf.media_url}
                            alt={kf.label}
                            className="w-full h-full object-cover group-hover:scale-105 transition-transform"
                          />
                        </div>
                        <div className="px-1.5 py-0.5 text-[9px] font-mono flex justify-between opacity-75">
                          <span className="truncate">{kf.label}</span>
                          <span>{kf.timestamp_secs.toFixed(1)}s</span>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            {/* What Vision AI Saw + Whisper Spoken Transcript */}
            {(analysis.visual_description || analysis.transcript) && (
              <div
                className="p-3 rounded-xl border space-y-2.5"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                {analysis.visual_description && (
                  <div className="space-y-1">
                    <div className="text-[10px] font-semibold uppercase tracking-wider text-cyan-300 flex items-center gap-1">
                      <Eye className="w-3 h-3" />
                      Visual Breakdown (What Vision AI Saw)
                    </div>
                    <p className="text-[11.5px] leading-relaxed opacity-90">
                      {analysis.visual_description}
                    </p>
                  </div>
                )}
                {analysis.transcript && (
                  <div
                    className="pt-2 border-t space-y-1"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <div className="flex items-center justify-between">
                      <div className="text-[10px] font-semibold uppercase tracking-wider text-emerald-300 flex items-center gap-1">
                        <MessageSquareQuote className="w-3 h-3" />
                        Spoken Dialogue (Local Whisper)
                      </div>
                      <button
                        onClick={() => onCopyText(analysis.transcript || "")}
                        className="text-[10px] opacity-60 hover:opacity-100 flex items-center gap-1 cursor-pointer"
                      >
                        <Copy className="w-2.5 h-2.5" /> Copy
                      </button>
                    </div>
                    {analysis.transcript_segments && analysis.transcript_segments.length > 0 ? (
                      <div className="max-h-28 overflow-y-auto space-y-1 pr-1">
                        {analysis.transcript_segments.map((seg, i) => (
                          <div key={i} className="text-[11px] flex gap-1.5 leading-snug">
                            <span className="font-mono text-[9.5px] text-emerald-300/80 shrink-0 pt-0.5">
                              {seg.start_secs.toFixed(1)}s
                            </span>
                            <span className="opacity-85">{seg.text}</span>
                          </div>
                        ))}
                      </div>
                    ) : (
                      <p className="text-[11px] italic opacity-85 leading-relaxed">
                        &ldquo;{analysis.transcript}&rdquo;
                      </p>
                    )}
                  </div>
                )}
              </div>
            )}

            {/* Dominant Film Color Palette */}
            {analysis.palette_hex.length > 0 && (
              <div className="space-y-1.5">
                <div className="text-[10.5px] font-semibold uppercase tracking-wider opacity-65 flex items-center gap-1.5">
                  <Palette className="w-3.5 h-3.5 text-purple-400" />
                  Auto-Extracted Film Palette
                </div>
                <div className="flex items-center gap-1.5">
                  {analysis.palette_hex.map((hex) => (
                    <button
                      key={hex}
                      onClick={() => onCopyText(hex)}
                      className="flex-1 rounded-xl border overflow-hidden cursor-pointer hover:scale-105 transition-transform"
                      style={{ borderColor: "var(--border-subtle)" }}
                      title={`Copy ${hex}`}
                    >
                      <div className="h-7 w-full" style={{ backgroundColor: hex }} />
                      <div className="py-0.5 text-[9.5px] font-mono text-center bg-black/40">
                        {hex}
                      </div>
                    </button>
                  ))}
                </div>
              </div>
            )}

            {/* Creative Director Breakdown */}
            <div
              className="p-3 rounded-xl border space-y-2"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              <div className="text-[10.5px] font-semibold uppercase tracking-wider opacity-65">
                Creative Director Summary
              </div>
              <p className="text-xs leading-relaxed opacity-90">{analysis.ai_summary}</p>
              <div className="pt-1 border-t text-[11px] space-y-1" style={{ borderColor: "var(--border-subtle)" }}>
                <div>
                  <span className="font-semibold text-indigo-300">Viral Angle: </span>
                  <span className="opacity-85">{analysis.creative_angle}</span>
                </div>
                <div>
                  <span className="font-semibold text-cyan-300">Pacing Verdict: </span>
                  <span className="opacity-85">{analysis.pacing_verdict}</span>
                </div>
              </div>
              {analysis.viral_hooks.length > 0 && (
                <div className="pt-1.5 space-y-1">
                  <div className="text-[10px] font-semibold uppercase opacity-60">
                    Scroll-Stopping Hook Variants (click to copy)
                  </div>
                  {analysis.viral_hooks.map((hook, i) => (
                    <button
                      key={i}
                      onClick={() => onCopyText(hook)}
                      className="w-full text-left px-2.5 py-1.5 rounded-lg border text-[11px] hover:bg-white/5 flex items-center justify-between gap-2 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <span className="opacity-90">{hook}</span>
                      <Copy className="w-3 h-3 opacity-50 shrink-0" />
                    </button>
                  ))}
                </div>
              )}
              {analysis.recommended_cuts.length > 0 && (
                <div className="pt-1.5 space-y-1">
                  <div className="text-[10px] font-semibold uppercase opacity-60">
                    Recommended Edit Cuts
                  </div>
                  <ul className="space-y-1 text-[11px] opacity-80 list-disc pl-4">
                    {analysis.recommended_cuts.map((c, i) => (
                      <li key={i}>{c}</li>
                    ))}
                  </ul>
                </div>
              )}
            </div>

            {/* Platform-Optimized Social Captions */}
            {analysis.platform_posts.length > 0 && (
              <div
                className="p-3 rounded-xl border space-y-2.5"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                <div className="flex items-center justify-between">
                  <div className="text-[10.5px] font-semibold uppercase tracking-wider opacity-65">
                    Platform-Optimized Captions
                  </div>
                  {currentPost && (
                    <button
                      onClick={() =>
                        onCopyText(
                          `${currentPost.caption}\n\n${currentPost.cta}\n\n${currentPost.hashtags.join(" ")}`.trim()
                        )
                      }
                      className="text-[10.5px] px-2 py-0.5 rounded-md border hover:bg-white/10 flex items-center gap-1 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <Copy className="w-3 h-3" />
                      Copy Post
                    </button>
                  )}
                </div>

                <div className="flex flex-wrap gap-1">
                  {analysis.platform_posts.map((p) => {
                    const meta = ALL_PLATFORMS.find((x) => x.id === p.platform);
                    const active = currentPost?.platform === p.platform;
                    return (
                      <button
                        key={p.platform}
                        onClick={() => setActivePlat(p.platform)}
                        className="px-2.5 py-1 rounded-lg border text-[10.5px] font-medium capitalize cursor-pointer transition-all"
                        style={{
                          backgroundColor: active
                            ? `${meta?.color ?? "#6366F1"}24`
                            : "transparent",
                          borderColor: active
                            ? `${meta?.color ?? "#6366F1"}80`
                            : "var(--border-subtle)",
                          color: active ? "#FFFFFF" : "var(--text-secondary)",
                        }}
                      >
                        {meta?.label ?? p.platform}
                      </button>
                    );
                  })}
                </div>

                {currentPost && (
                  <div className="space-y-2 text-xs">
                    <div className="flex items-center justify-between text-[10px] font-mono opacity-65">
                      <span>Tone: {currentPost.tone_note}</span>
                      <span>Peak Slot: {currentPost.best_time}</span>
                    </div>
                    <div>
                      <div className="text-[10px] uppercase opacity-55 mb-0.5">Hook</div>
                      <div className="p-2 rounded-lg bg-white/5 font-medium text-[11.5px]">
                        {currentPost.hook}
                      </div>
                    </div>
                    <div>
                      <div className="text-[10px] uppercase opacity-55 mb-0.5">Caption</div>
                      <div className="p-2 rounded-lg bg-white/5 whitespace-pre-wrap text-[11.5px] leading-relaxed">
                        {currentPost.caption}
                      </div>
                    </div>
                    {currentPost.cta && (
                      <div className="text-[11px]">
                        <span className="opacity-55">CTA: </span>
                        <span className="text-emerald-300">{currentPost.cta}</span>
                      </div>
                    )}
                    {currentPost.hashtags.length > 0 && (
                      <div className="flex flex-wrap gap-1 pt-0.5">
                        {currentPost.hashtags.map((h, i) => (
                          <span
                            key={i}
                            className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300"
                          >
                            {h}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}

            {/* Re-Analyze with Custom Creative Direction */}
            <div
              className="p-3 rounded-xl border space-y-2"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              <div className="text-[10.5px] font-semibold uppercase tracking-wider opacity-65 flex items-center gap-1.5">
                <Wand2 className="w-3.5 h-3.5 text-indigo-400" />
                Re-Direct Vision AI Analysis
              </div>
              <textarea
                rows={2}
                value={goalDraft}
                onChange={(e) => setGoalDraft(e.target.value)}
                className="w-full rounded-lg border px-2.5 py-1.5 text-[11.5px] bg-transparent outline-none resize-none"
                style={{ borderColor: "var(--border-subtle)" }}
                placeholder="e.g. Emphasize the comedy plot twist, write funny Gen-Z hooks..."
              />
              <div className="flex flex-wrap gap-1">
                {ALL_PLATFORMS.map((p) => {
                  const on = selectedPlatforms.includes(p.id);
                  return (
                    <button
                      key={p.id}
                      onClick={() =>
                        setSelectedPlatforms((prev) =>
                          prev.includes(p.id)
                            ? prev.filter((x) => x !== p.id)
                            : [...prev, p.id]
                        )
                      }
                      className="px-2 py-0.5 rounded-md border text-[10px] cursor-pointer"
                      style={{
                        backgroundColor: on ? "var(--accent-soft)" : "transparent",
                        borderColor: on ? "var(--accent-border)" : "var(--border-subtle)",
                        color: on ? "var(--accent-hover)" : "var(--text-muted)",
                      }}
                    >
                      {p.label}
                    </button>
                  );
                })}
              </div>
              <button
                disabled={analyzing}
                onClick={() => void onReanalyze(goalDraft, selectedPlatforms)}
                className="w-full py-1.5 rounded-lg border text-xs font-medium flex items-center justify-center gap-1.5 cursor-pointer hover:bg-white/10 disabled:opacity-50"
                style={{ borderColor: "var(--accent-border)", color: "var(--accent-hover)" }}
              >
                {analyzing ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="w-3.5 h-3.5" />
                )}
                {analyzing ? "Watching & Analyzing..." : "Re-Analyze with Vision AI"}
              </button>
            </div>
          </>
        )}
      </div>
    </motion.div>
  );
};

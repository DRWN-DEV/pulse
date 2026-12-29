import React, { useEffect, useMemo, useState } from "react";
import { motion } from "motion/react";
import {
  Check,
  Copy,
  Eye,
  Flame,
  Loader2,
  MessageSquareQuote,
  RefreshCw,
  Send,
  Sparkles,
  Wand2,
  X,
  XCircle,
} from "lucide-react";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { api } from "../../lib/tauri";
import type { AutomationRun, SocialPostVariant, VideoKeyframe } from "../../types";

interface ReviewPublishModalProps {
  run: AutomationRun;
  automationName: string;
  onClose: () => void;
  onResolve: (
    runId: string,
    approved: boolean,
    editedPayload?: Record<string, unknown>
  ) => Promise<void>;
  onCopyText: (text: string) => void;
}

const PLATFORM_META: Record<
  string,
  { label: string; color: string; maxChars: number }
> = {
  tiktok: { label: "TikTok", color: "#FE2C55", maxChars: 2200 },
  instagram: { label: "Instagram Reels", color: "#E1306C", maxChars: 2200 },
  youtube: { label: "YouTube Shorts", color: "#FF0000", maxChars: 5000 },
  x: { label: "X / Twitter", color: "#38BDF8", maxChars: 280 },
  linkedin: { label: "LinkedIn", color: "#0A66C2", maxChars: 3000 },
  threads: { label: "Threads", color: "#A855F7", maxChars: 500 },
};

export const ReviewPublishModal: React.FC<ReviewPublishModalProps> = ({
  run,
  automationName,
  onClose,
  onResolve,
  onCopyText,
}) => {
  const lastStep = run.steps_log[run.steps_log.length - 1];
  const stepOut = (lastStep?.output ?? {}) as Record<string, unknown>;
  const initialReviewData = useMemo(
    () => (stepOut.review_data ?? {}) as Record<string, unknown>,
    [stepOut.review_data]
  );
  const promptText =
    typeof stepOut.prompt === "string"
      ? stepOut.prompt
      : "Review and customize before publishing.";

  const [reviewData, setReviewData] = useState<Record<string, unknown>>(initialReviewData);
  const [rerunningVision, setRerunningVision] = useState(false);
  const [rerunStatus, setRerunStatus] = useState<string | null>(null);

  useEffect(() => {
    setReviewData(initialReviewData);
  }, [initialReviewData]);

  const parsedPosts: SocialPostVariant[] = useMemo(() => {
    const raw = reviewData.platform_posts;
    if (Array.isArray(raw) && raw.length > 0) {
      return raw.map((item) => {
        const o = (item ?? {}) as Record<string, unknown>;
        return {
          platform: String(o.platform ?? "tiktok").toLowerCase(),
          enabled: o.enabled !== false,
          hook: String(o.hook ?? ""),
          caption: String(o.caption ?? ""),
          hashtags: Array.isArray(o.hashtags)
            ? o.hashtags.map((h) => String(h))
            : [],
          cta: String(o.cta ?? ""),
          best_time: String(o.best_time ?? "18:00"),
          tone_note: String(o.tone_note ?? "platform-native"),
        };
      });
    }
    return [];
  }, [reviewData]);

  const keyframes: VideoKeyframe[] = Array.isArray(reviewData.keyframes)
    ? (reviewData.keyframes as VideoKeyframe[])
    : [];
  const paletteHex: string[] = Array.isArray(reviewData.palette_hex)
    ? (reviewData.palette_hex as string[])
    : [];
  const aiSummary =
    typeof reviewData.ai_summary === "string" ? reviewData.ai_summary : "";
  const visualDescription =
    typeof reviewData.visual_description === "string" ? reviewData.visual_description : "";
  const transcript =
    typeof reviewData.transcript === "string" ? reviewData.transcript : "";
  const genreVibe =
    typeof reviewData.genre_vibe === "string" ? reviewData.genre_vibe : "";
  const visionMode =
    typeof reviewData.vision_mode === "string" ? reviewData.vision_mode : "";
  const needsVisionRerun = Boolean(reviewData.needs_vision_rerun);
  const assetHash =
    typeof reviewData.asset_hash === "string" ? reviewData.asset_hash : "";
  const fileName =
    typeof reviewData.file_name === "string" ? reviewData.file_name : "";
  const hookScore =
    typeof reviewData.hook_score === "number" ? reviewData.hook_score : null;

  const [posts, setPosts] = useState<SocialPostVariant[]>(parsedPosts);
  const [activeIdx, setActiveIdx] = useState(0);
  const [submitting, setSubmitting] = useState<"idle" | "approve" | "reject">("idle");

  useEffect(() => {
    setPosts(parsedPosts);
    setActiveIdx(0);
  }, [parsedPosts]);

  const activePost = posts[activeIdx] ?? null;
  const enabledCount = posts.filter((p) => p.enabled).length;

  const updatePost = (idx: number, patch: Partial<SocialPostVariant>) => {
    setPosts((prev) => prev.map((p, i) => (i === idx ? { ...p, ...patch } : p)));
  };

  const handleRerunWithVision = async () => {
    if (!assetHash || rerunningVision) return;
    setRerunningVision(true);
    setRerunStatus("Waking local Vision AI + Whisper to watch your video frames...");
    try {
      const fresh = await api.analyzeVideoAsset({
        pathOrHash: assetHash,
        platforms: posts.length ? posts.map((p) => p.platform) : undefined,
        allowCloud: true,
      });
      setReviewData((prev) => ({
        ...prev,
        ...fresh,
      }));
      setPosts(fresh.platform_posts);
      setRerunStatus(null);
    } catch (e) {
      setRerunStatus(`Vision rerun error: ${String(e)}`);
    } finally {
      setRerunningVision(false);
    }
  };

  const applyTasteTweak = (mode: "punchier" | "clean_breaks" | "no_emojis") => {
    if (!activePost) return;
    let nextCap = activePost.caption;
    if (mode === "punchier") {
      nextCap = nextCap
        .split(/\n+/)
        .map((line) => line.trim())
        .filter(Boolean)
        .slice(0, 3)
        .join("\n\n");
    } else if (mode === "clean_breaks") {
      nextCap = nextCap
        .replace(/\. /g, ".\n\n")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
    } else if (mode === "no_emojis") {
      nextCap = nextCap
        .replace(/[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/gu, "")
        .replace(/  +/g, " ")
        .trim();
    }
    updatePost(activeIdx, { caption: nextCap });
  };

  const handleSubmit = async (approved: boolean) => {
    setSubmitting(approved ? "approve" : "reject");
    try {
      await onResolve(
        run.id,
        approved,
        approved
          ? {
              ...reviewData,
              platform_posts: posts,
              edited_by_user: true,
            }
          : undefined
      );
      onClose();
    } finally {
      setSubmitting("idle");
    }
  };

  const modePill =
    visionMode === "local_vision_whisper"
      ? { label: "Vision + Whisper", color: "#34D399" }
      : visionMode === "local_vision_mmproj"
        ? { label: "Local GPU Vision", color: "#22D3EE" }
        : visionMode === "local_9b_whisper"
          ? { label: "Local AI + Whisper", color: "#A78BFA" }
          : visionMode.startsWith("cloud_vision")
            ? { label: "Cloud Vision AI", color: "#38BDF8" }
            : { label: "Offline Draft", color: "#FBBF24" };

  return (
    <motion.div
      variants={backdropVariants}
      initial="initial"
      animate="animate"
      exit="exit"
      onClick={onClose}
      className="fixed inset-0 z-[120] flex items-center justify-center p-4"
      style={{ backgroundColor: "rgba(0,0,0,0.78)", backdropFilter: "blur(10px)" }}
    >
      <motion.div
        variants={modalVariants}
        initial="initial"
        animate="animate"
        exit="exit"
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-4xl max-h-[90vh] rounded-3xl border flex flex-col overflow-hidden shadow-2xl"
        style={{
          backgroundColor: "var(--bg-elevated)",
          borderColor: "var(--accent-border)",
        }}
      >
        {/* Top Studio Header */}
        <div
          className="px-5 py-3.5 border-b flex items-center justify-between gap-3 shrink-0"
          style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2.5 min-w-0">
            <div className="w-8 h-8 rounded-xl bg-gradient-to-br from-amber-500/25 to-pink-500/25 border border-amber-500/40 flex items-center justify-center shrink-0">
              <Sparkles className="w-4 h-4 text-amber-300" />
            </div>
            <div className="min-w-0">
              <div className="text-sm font-semibold flex items-center gap-2 flex-wrap">
                <span className="truncate">Studio Taste Review · {automationName}</span>
                {genreVibe && (
                  <span className="text-[10px] font-medium px-2 py-0.5 rounded-full bg-indigo-500/20 text-indigo-200 border border-indigo-500/35 shrink-0">
                    {genreVibe}
                  </span>
                )}
                {visionMode && (
                  <span
                    className="font-mono text-[10px] px-2 py-0.5 rounded-full border shrink-0"
                    style={{
                      color: modePill.color,
                      borderColor: `${modePill.color}55`,
                      backgroundColor: `${modePill.color}18`,
                    }}
                  >
                    {modePill.label}
                  </span>
                )}
                {hookScore !== null && (
                  <span className="font-mono text-[10.5px] px-2 py-0.5 rounded-full bg-emerald-500/15 text-emerald-300 border border-emerald-500/35 flex items-center gap-1 shrink-0">
                    <Flame className="w-3 h-3" />
                    Hook {hookScore}/100
                  </span>
                )}
              </div>
              <div className="text-[11px] opacity-70 truncate">
                {fileName ? `${fileName} — ` : ""}
                {promptText}
              </div>
            </div>
          </div>
          <div className="flex items-center gap-1.5 shrink-0">
            {assetHash && (
              <button
                disabled={rerunningVision}
                onClick={() => void handleRerunWithVision()}
                className="px-2.5 py-1.5 rounded-xl border text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-white/10 disabled:opacity-50"
                style={{
                  borderColor: needsVisionRerun ? "rgba(245,158,11,0.55)" : "var(--border-subtle)",
                  backgroundColor: needsVisionRerun ? "rgba(245,158,11,0.14)" : "transparent",
                  color: needsVisionRerun ? "#FCD34D" : "var(--text-secondary)",
                }}
                title="Re-watch video frames with Local Vision GPU & regenerate all platform captions"
              >
                {rerunningVision ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="w-3.5 h-3.5" />
                )}
                {rerunningVision ? "Watching Video..." : "Regenerate with Vision AI"}
              </button>
            )}
            <button
              onClick={onClose}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {rerunStatus && (
          <div className="px-5 py-2 border-b text-xs text-cyan-200 bg-cyan-500/10 flex items-center gap-2" style={{ borderColor: "rgba(34,211,238,0.25)" }}>
            {rerunningVision && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
            <span>{rerunStatus}</span>
          </div>
        )}

        {/* Scrollable Review Workspace */}
        <div className="flex-1 overflow-y-auto p-5 space-y-4">
          {/* Video Keyframe Strip + Sight & Sound Summary */}
          {(keyframes.length > 0 || aiSummary || visualDescription || transcript) && (
            <div
              className="p-3.5 rounded-2xl border space-y-2.5"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              {keyframes.length > 0 && (
                <div className="flex gap-2 overflow-x-auto pb-1">
                  {keyframes.slice(0, 9).map((kf, i) => (
                    <div
                      key={kf.asset_hash + i}
                      className="w-32 shrink-0 rounded-xl border overflow-hidden bg-black"
                      style={{ borderColor: "var(--border-subtle)" }}
                    >
                      <div className="aspect-[16/10] overflow-hidden">
                        <img
                          src={kf.media_url}
                          alt={kf.label}
                          className="w-full h-full object-cover"
                        />
                      </div>
                      <div className="px-1.5 py-0.5 text-[9.5px] font-mono opacity-75 flex justify-between">
                        <span className="truncate">{kf.label}</span>
                        <span>{kf.timestamp_secs.toFixed(1)}s</span>
                      </div>
                    </div>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5 text-xs">
                {(visualDescription || aiSummary) && (
                  <div className="p-2.5 rounded-xl bg-white/[0.03] border space-y-1" style={{ borderColor: "var(--border-subtle)" }}>
                    <div className="text-[10px] font-semibold uppercase tracking-wider text-cyan-300 flex items-center gap-1">
                      <Eye className="w-3 h-3" />
                      What Vision AI Saw
                    </div>
                    <p className="text-[11.5px] leading-relaxed opacity-90">
                      {visualDescription || aiSummary}
                    </p>
                  </div>
                )}
                {transcript && (
                  <div className="p-2.5 rounded-xl bg-white/[0.03] border space-y-1" style={{ borderColor: "var(--border-subtle)" }}>
                    <div className="text-[10px] font-semibold uppercase tracking-wider text-emerald-300 flex items-center gap-1">
                      <MessageSquareQuote className="w-3 h-3" />
                      Spoken Audio (Whisper)
                    </div>
                    <p className="text-[11.5px] italic leading-relaxed opacity-85 line-clamp-3">
                      &ldquo;{transcript}&rdquo;
                    </p>
                  </div>
                )}
              </div>

              {paletteHex.length > 0 && (
                <div className="flex items-center justify-between pt-1">
                  <span className="text-[10px] font-mono opacity-55">
                    {aiSummary && visualDescription ? aiSummary : "Extracted film color palette"}
                  </span>
                  <div className="flex items-center gap-1 shrink-0 ml-3">
                    {paletteHex.slice(0, 5).map((hex) => (
                      <span
                        key={hex}
                        className="w-4 h-4 rounded-full border border-white/20"
                        style={{ backgroundColor: hex }}
                        title={hex}
                      />
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}

          {/* Editable Multi-Platform Social Posts */}
          {posts.length > 0 ? (
            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-1.5">
                  {posts.map((post, idx) => {
                    const meta = PLATFORM_META[post.platform] ?? {
                      label: post.platform,
                      color: "#6366F1",
                      maxChars: 2200,
                    };
                    const isSelected = idx === activeIdx;
                    return (
                      <div
                        key={post.platform + idx}
                        className="flex items-center rounded-xl border overflow-hidden transition-all"
                        style={{
                          backgroundColor: isSelected
                            ? `${meta.color}22`
                            : "var(--bg-canvas)",
                          borderColor: isSelected
                            ? `${meta.color}90`
                            : "var(--border-subtle)",
                          opacity: post.enabled ? 1 : 0.45,
                        }}
                      >
                        <label
                          className="pl-2 pr-1 py-1.5 flex items-center cursor-pointer"
                          title={`Include ${meta.label} when publishing`}
                        >
                          <input
                            type="checkbox"
                            checked={post.enabled}
                            onChange={(e) =>
                              updatePost(idx, { enabled: e.target.checked })
                            }
                            className="accent-indigo-500 cursor-pointer"
                          />
                        </label>
                        <button
                          onClick={() => setActiveIdx(idx)}
                          className="pr-3 pl-1 py-1.5 text-xs font-medium cursor-pointer"
                        >
                          {meta.label}
                        </button>
                      </div>
                    );
                  })}
                </div>
                <span className="text-[11px] font-mono opacity-65">
                  {enabledCount}/{posts.length} platforms selected
                </span>
              </div>

              {activePost && (() => {
                const meta = PLATFORM_META[activePost.platform] ?? {
                  label: activePost.platform,
                  color: "#6366F1",
                  maxChars: 2200,
                };
                const fullLen =
                  activePost.caption.length +
                  activePost.cta.length +
                  activePost.hashtags.join(" ").length;
                const overLimit = fullLen > meta.maxChars;

                return (
                  <div
                    className="p-4 rounded-2xl border space-y-3"
                    style={{
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-subtle)",
                    }}
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <span
                          className="w-2.5 h-2.5 rounded-full"
                          style={{ backgroundColor: meta.color }}
                        />
                        <span className="text-xs font-semibold">
                          Editing {meta.label} Copy
                        </span>
                        <span className="text-[10.5px] opacity-60">
                          · {activePost.tone_note}
                        </span>
                      </div>

                      <div className="flex items-center gap-1">
                        <button
                          onClick={() => applyTasteTweak("punchier")}
                          className="px-2 py-1 rounded-lg border text-[10.5px] hover:bg-white/10 flex items-center gap-1 cursor-pointer"
                          style={{ borderColor: "var(--border-subtle)" }}
                        >
                          <Wand2 className="w-3 h-3 text-indigo-400" />
                          Punchier
                        </button>
                        <button
                          onClick={() => applyTasteTweak("clean_breaks")}
                          className="px-2 py-1 rounded-lg border text-[10.5px] hover:bg-white/10 cursor-pointer"
                          style={{ borderColor: "var(--border-subtle)" }}
                        >
                          Line Breaks
                        </button>
                        <button
                          onClick={() => applyTasteTweak("no_emojis")}
                          className="px-2 py-1 rounded-lg border text-[10.5px] hover:bg-white/10 cursor-pointer"
                          style={{ borderColor: "var(--border-subtle)" }}
                        >
                          Strip Emojis
                        </button>
                        <button
                          onClick={() =>
                            onCopyText(
                              `${activePost.caption}\n\n${activePost.cta}\n\n${activePost.hashtags.join(" ")}`.trim()
                            )
                          }
                          className="px-2 py-1 rounded-lg border text-[10.5px] hover:bg-white/10 flex items-center gap-1 cursor-pointer"
                          style={{ borderColor: "var(--border-subtle)" }}
                        >
                          <Copy className="w-3 h-3" />
                          Copy
                        </button>
                      </div>
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                      <div className="sm:col-span-2 space-y-1">
                        <label className="text-[10.5px] uppercase font-mono opacity-60">
                          Opening Hook (0–3s)
                        </label>
                        <input
                          value={activePost.hook}
                          onChange={(e) => updatePost(activeIdx, { hook: e.target.value })}
                          className="w-full rounded-xl border px-3 py-2 text-xs outline-none focus:border-indigo-500"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                          }}
                        />
                      </div>
                      <div className="space-y-1">
                        <label className="text-[10.5px] uppercase font-mono opacity-60">
                          Peak Slot (HH:MM)
                        </label>
                        <input
                          value={activePost.best_time}
                          onChange={(e) =>
                            updatePost(activeIdx, { best_time: e.target.value })
                          }
                          className="w-full rounded-xl border px-3 py-2 text-xs font-mono outline-none focus:border-indigo-500"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                          }}
                        />
                      </div>
                    </div>

                    <div className="space-y-1">
                      <div className="flex items-center justify-between">
                        <label className="text-[10.5px] uppercase font-mono opacity-60">
                          Caption Body
                        </label>
                        <span
                          className={`text-[10.5px] font-mono ${
                            overLimit ? "text-rose-400 font-semibold" : "opacity-55"
                          }`}
                        >
                          {fullLen} / {meta.maxChars} chars
                        </span>
                      </div>
                      <textarea
                        rows={5}
                        value={activePost.caption}
                        onChange={(e) => updatePost(activeIdx, { caption: e.target.value })}
                        className="w-full rounded-xl border px-3 py-2 text-xs leading-relaxed outline-none resize-y focus:border-indigo-500"
                        style={{
                          backgroundColor: "var(--bg-canvas)",
                          borderColor: "var(--border-subtle)",
                        }}
                      />
                    </div>

                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                      <div className="space-y-1">
                        <label className="text-[10.5px] uppercase font-mono opacity-60">
                          Call to Action (CTA)
                        </label>
                        <input
                          value={activePost.cta}
                          onChange={(e) => updatePost(activeIdx, { cta: e.target.value })}
                          className="w-full rounded-xl border px-3 py-2 text-xs outline-none focus:border-indigo-500"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                          }}
                        />
                      </div>
                      <div className="space-y-1">
                        <label className="text-[10.5px] uppercase font-mono opacity-60">
                          Hashtags (space separated)
                        </label>
                        <input
                          value={activePost.hashtags.join(" ")}
                          onChange={(e) =>
                            updatePost(activeIdx, {
                              hashtags: e.target.value
                                .split(/[\s,]+/)
                                .map((s) => s.trim())
                                .filter(Boolean),
                            })
                          }
                          className="w-full rounded-xl border px-3 py-2 text-xs font-mono text-indigo-300 outline-none focus:border-indigo-500"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--border-subtle)",
                          }}
                        />
                      </div>
                    </div>
                  </div>
                );
              })()}
            </div>
          ) : (
            <div
              className="p-4 rounded-2xl border text-xs space-y-2"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              <div className="font-semibold">Approval Confirmation</div>
              <p className="opacity-80">{promptText}</p>
            </div>
          )}
        </div>

        {/* Footer Actions */}
        <div
          className="px-5 py-3.5 border-t flex flex-wrap items-center justify-between gap-3 shrink-0"
          style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
        >
          <button
            disabled={submitting !== "idle"}
            onClick={() => void handleSubmit(false)}
            className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl border border-rose-500/40 text-rose-300 text-xs font-medium cursor-pointer hover:bg-rose-500/15 disabled:opacity-50"
          >
            {submitting === "reject" ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <XCircle className="w-3.5 h-3.5" />
            )}
            Reject &amp; Stop Run
          </button>

          <button
            disabled={submitting !== "idle" || (posts.length > 0 && enabledCount === 0)}
            onClick={() => void handleSubmit(true)}
            className="flex items-center gap-2 px-5 py-2 rounded-xl bg-gradient-to-r from-emerald-500 to-cyan-500 text-black text-xs font-bold cursor-pointer hover:brightness-110 disabled:opacity-45"
          >
            {submitting === "approve" ? (
              <Loader2 className="w-4 h-4 animate-spin" />
            ) : posts.length > 0 ? (
              <Send className="w-3.5 h-3.5" />
            ) : (
              <Check className="w-4 h-4" />
            )}
            {posts.length > 0
              ? `Approve & Publish / Stage (${enabledCount} ${enabledCount === 1 ? "Platform" : "Platforms"})`
              : "Approve & Continue Automation"}
          </button>
        </div>
      </motion.div>
    </motion.div>
  );
};

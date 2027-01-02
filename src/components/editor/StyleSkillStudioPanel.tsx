import React, { useEffect, useRef, useState } from "react";
import {
  Check,
  Code2,
  Copy,
  FileVideo,
  Film,
  Play,
  Sparkles,
  Trash2,
  Upload,
  Wand2,
  X,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { VideoStyleSkill } from "../../types";

interface Props {
  activeProjectId: string | null;
  onSkillApplied: () => void;
}

async function uploadVideoToVault(file: File): Promise<{ hash: string; original_name: string }> {
  const resp = await fetch("http://127.0.0.1:41937/vault/upload", {
    method: "POST",
    headers: {
      "Content-Type": file.type || "video/mp4",
      "x-file-name": encodeURIComponent(file.name),
    },
    body: file,
  });
  if (!resp.ok) {
    const errText = await resp.text();
    throw new Error(`Vault upload failed (${resp.status}): ${errText}`);
  }
  const data = (await resp.json()) as { hash: string; original_name?: string };
  return { hash: data.hash, original_name: data.original_name || file.name };
}

export const StyleSkillStudioPanel: React.FC<Props> = ({ activeProjectId, onSkillApplied }) => {
  const { editorStyleSkills, refreshEditor, pushToast } = usePulse();
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  const [dragOver, setDragOver] = useState(false);
  const [skillName, setSkillName] = useState("");
  const [category, setCategory] = useState("short_form");
  const [focusNotes, setFocusNotes] = useState("");
  const [localPathInput, setLocalPathInput] = useState("");
  const [extracting, setExtracting] = useState(false);
  const [progress, setProgress] = useState<{ stage: string; percent: number; detail: string } | null>(
    null
  );
  const [inspectSkill, setInspectSkill] = useState<VideoStyleSkill | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [applyingId, setApplyingId] = useState<string | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void api
      .onEvent<{ stage: string; percent: number; detail: string }>(
        "pulse://video-analysis-progress",
        (ev) => {
          setProgress(ev);
          if (ev.percent >= 100) {
            window.setTimeout(() => setProgress(null), 1500);
          }
        }
      )
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const runExtraction = async (pathOrHash: string, inferredName?: string) => {
    setExtracting(true);
    setProgress({
      stage: "extracting",
      percent: 12,
      detail: "Measuring FFmpeg cuts, pacing rhythm, color DNA, loudness & storytelling micro-details...",
    });
    try {
      const created = await api.editorExtractStyleSkill({
        pathOrHash,
        name: skillName.trim() || inferredName || null,
        category,
        focusNotes: focusNotes.trim() || null,
        allowCloud: true,
      });
      await refreshEditor();
      setSkillName("");
      setFocusNotes("");
      setLocalPathInput("");
      pushToast(
        `Extracted Style Skill Preset "${created.name}" (${created.pacing_profile.cuts_per_min} cuts/min) & synced to DARWIN!`,
        "success"
      );
    } catch (e) {
      pushToast(`Style Skill extraction failed: ${String(e)}`, "error");
    } finally {
      setExtracting(false);
      setProgress(null);
    }
  };

  const handleFileSelected = async (file: File | null | undefined) => {
    if (!file) return;
    if (!file.type.startsWith("video/") && !/\.(mp4|mov|mkv|webm|avi|m4v)$/i.test(file.name)) {
      pushToast("Drop a video file (.mp4, .mov, .mkv, .webm)", "warning");
      return;
    }
    setExtracting(true);
    setProgress({ stage: "upload", percent: 5, detail: `Streaming ${file.name} to local Vault...` });
    try {
      const uploaded = await uploadVideoToVault(file);
      const baseName = file.name.replace(/\.[^.]+$/, "").replace(/[_-]+/g, " ").trim();
      await runExtraction(uploaded.hash, baseName ? `${baseName} Style` : undefined);
    } catch (e) {
      setExtracting(false);
      setProgress(null);
      pushToast(String(e), "error");
    }
  };

  const handleApplySkill = async (skill: VideoStyleSkill) => {
    if (!activeProjectId) {
      pushToast("Create or select a Video Project first in Timeline Studio.", "warning");
      return;
    }
    setApplyingId(skill.id);
    try {
      await api.editorApplyStyleSkill(activeProjectId, skill.id);
      await refreshEditor();
      pushToast(`Applied "${skill.name}" preset to timeline!`, "success");
      onSkillApplied();
    } catch (e) {
      pushToast(`Apply preset failed: ${String(e)}`, "error");
    } finally {
      setApplyingId(null);
    }
  };

  const handleCopyMarkdown = (skill: VideoStyleSkill) => {
    void api.copyTextToClipboard(skill.skill_markdown);
    setCopiedId(skill.id);
    pushToast(`Copied AI-optimized SKILL.md for "${skill.name}"`, "success");
    window.setTimeout(() => setCopiedId(null), 1800);
  };

  return (
    <div className="h-full overflow-y-auto p-4 space-y-4">
      {/* Reference Video Drop Zone -> AI Style Skill Compiler */}
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragOver(true);
        }}
        onDragLeave={() => setDragOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragOver(false);
          const f = e.dataTransfer.files?.[0];
          void handleFileSelected(f);
        }}
        className="rounded-2xl border-2 border-dashed p-4 transition-all"
        style={{
          backgroundColor: dragOver ? "rgba(244, 63, 94, 0.12)" : "var(--bg-surface)",
          borderColor: dragOver ? "rgba(244, 63, 94, 0.75)" : "rgba(34, 211, 238, 0.3)",
        }}
      >
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="space-y-1 max-w-2xl">
            <div className="flex items-center gap-2 font-bold text-[14px]">
              <Wand2 className="w-4 h-4 text-rose-400" />
              <span>Reference Video → AI Style Skill Creator</span>
              <span className="px-2 py-0.5 rounded-full text-[9.5px] font-mono bg-cyan-500/15 text-cyan-300 border border-cyan-500/30">
                AI-OPTIMIZED SKILL.MD + LIVE PREVIEW
              </span>
            </div>
            <p className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              Drop any reference video to extract its exact pacing, cut cadence, storytelling beats, color DNA, kinetic typography, motion graphics &amp; audio mix down to micro-details. Saved as a reusable Preset (with live reference preview) usable by Local AI, Cloud AI, DARWIN &amp; Antigravity MCP.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <input
              ref={fileInputRef}
              type="file"
              accept="video/*"
              className="hidden"
              onChange={(e) => {
                void handleFileSelected(e.target.files?.[0]);
                e.target.value = "";
              }}
            />
            <button
              type="button"
              disabled={extracting}
              onClick={() => fileInputRef.current?.click()}
              className="px-3.5 py-2 rounded-xl text-[11.5px] font-semibold text-white bg-gradient-to-r from-rose-500 to-cyan-500 hover:brightness-110 disabled:opacity-50 flex items-center gap-1.5 cursor-pointer"
            >
              <Upload className="w-3.5 h-3.5" />
              {extracting ? "Extracting Style DNA..." : "Pick / Drop Reference Video"}
            </button>
          </div>
        </div>

        {/* Optional Metadata & Local File Path Input */}
        <div className="grid grid-cols-1 md:grid-cols-4 gap-2 mt-3">
          <input
            value={skillName}
            onChange={(e) => setSkillName(e.target.value)}
            placeholder="Preset Name (e.g. Fast Viral Hook)"
            className="px-2.5 py-1.5 rounded-xl border text-[11.5px] outline-none focus:border-cyan-400/50"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          />
          <select
            value={category}
            onChange={(e) => setCategory(e.target.value)}
            className="px-2.5 py-1.5 rounded-xl border text-[11.5px] outline-none"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            <option value="short_form">Short-Form (TikTok / Reels / Shorts)</option>
            <option value="cinematic">Cinematic Storytelling</option>
            <option value="explainer">Tech / Explainer</option>
            <option value="documentary">Documentary</option>
            <option value="viral_hook">High-Retention Hook Style</option>
            <option value="custom">Custom Style</option>
          </select>
          <input
            value={focusNotes}
            onChange={(e) => setFocusNotes(e.target.value)}
            placeholder="Micro-details to copy (e.g. punch-in zooms, yellow captions)..."
            className="px-2.5 py-1.5 rounded-xl border text-[11.5px] outline-none focus:border-cyan-400/50"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          />
          <div className="flex items-center gap-1.5">
            <input
              value={localPathInput}
              onChange={(e) => setLocalPathInput(e.target.value)}
              placeholder="Or local path C:\...\ref.mp4"
              className="flex-1 min-w-0 px-2.5 py-1.5 rounded-xl border text-[11px] font-mono outline-none focus:border-cyan-400/50"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
            <button
              type="button"
              disabled={extracting || !localPathInput.trim()}
              onClick={() => void runExtraction(localPathInput.trim())}
              className="px-2.5 py-1.5 rounded-xl border text-[11px] font-semibold text-cyan-300 hover:bg-cyan-500/15 disabled:opacity-40 cursor-pointer shrink-0"
              style={{ borderColor: "rgba(34,211,238,0.4)" }}
            >
              Extract
            </button>
          </div>
        </div>

        {progress && (
          <div className="mt-3 space-y-1">
            <div className="flex items-center justify-between text-[10.5px] font-mono text-cyan-300">
              <span>{progress.detail}</span>
              <span>{progress.percent}%</span>
            </div>
            <div className="h-1.5 rounded-full bg-slate-800 overflow-hidden">
              <div
                className="h-full bg-gradient-to-r from-rose-400 to-cyan-400 transition-all duration-200"
                style={{ width: `${Math.max(5, progress.percent)}%` }}
              />
            </div>
          </div>
        )}
      </div>

      {/* Saved Style Skill Presets Grid (with Live Reference Video Preview!) */}
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <span
            className="text-[11px] font-semibold uppercase tracking-wider flex items-center gap-1.5"
            style={{ color: "var(--text-muted)" }}
          >
            <Sparkles className="w-3.5 h-3.5 text-rose-400" />
            Saved Style Skill Presets ({editorStyleSkills.length})
          </span>
          <span className="text-[10.5px]" style={{ color: "var(--text-muted)" }}>
            Each preset plays its reference video preview &amp; compiles an AI-ready SKILL.md
          </span>
        </div>

        {editorStyleSkills.length === 0 ? (
          <div
            className="rounded-2xl border border-dashed p-10 text-center space-y-2"
            style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
          >
            <FileVideo className="w-8 h-8 mx-auto opacity-40" />
            <div className="text-[13px] font-semibold" style={{ color: "var(--text-primary)" }}>
              No Video Style Skill Presets Yet
            </div>
            <p className="text-[11.5px] max-w-md mx-auto">
              Drop any reference video above to clone its pacing, storytelling arc, visual grading, motion graphics, and audio rhythm into an AI-native Preset.
            </p>
          </div>
        ) : (
          <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3.5">
            {editorStyleSkills.map((skill) => (
              <div
                key={skill.id}
                className="rounded-2xl border overflow-hidden flex flex-col justify-between"
                style={{
                  backgroundColor: "var(--bg-surface)",
                  borderColor: "var(--border-subtle)",
                }}
              >
                {/* Live Reference Video Preview Player */}
                <div className="relative bg-black/90 aspect-video overflow-hidden group">
                  {skill.reference_preview_url ? (
                    <video
                      src={skill.reference_preview_url}
                      poster={skill.reference_thumb_url ?? undefined}
                      controls
                      muted
                      playsInline
                      preload="metadata"
                      className="w-full h-full object-contain"
                    />
                  ) : (
                    <div className="w-full h-full flex flex-col items-center justify-center text-slate-500 gap-1">
                      <Film className="w-7 h-7 opacity-40" />
                      <span className="text-[10.5px] font-mono">Reference Style Blueprint</span>
                    </div>
                  )}
                  <div className="absolute top-2 left-2 flex items-center gap-1 pointer-events-none">
                    <span className="px-2 py-0.5 rounded-full text-[9.5px] font-mono bg-black/75 text-cyan-300 border border-cyan-500/40">
                      {skill.reference_aspect_ratio} · {skill.reference_duration_secs.toFixed(1)}s
                    </span>
                    <span className="px-2 py-0.5 rounded-full text-[9.5px] font-mono bg-black/75 text-rose-300 border border-rose-500/40">
                      {skill.pacing_profile.cuts_per_min.toFixed(0)} cuts/m
                    </span>
                  </div>
                </div>

                {/* Micro-Details Telemetry & Actions */}
                <div className="p-3 space-y-2.5 flex-1 flex flex-col justify-between">
                  <div className="space-y-1.5">
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="font-bold text-[13px] truncate">{skill.name}</div>
                        <div className="text-[10px] font-mono text-cyan-300/80">
                          {skill.category} · {skill.pacing_profile.rhythm_curve} · {skill.visual_dna.color_grade_preset}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={async () => {
                          await api.editorDeleteStyleSkill(skill.id);
                          await refreshEditor();
                          pushToast(`Deleted Style Skill "${skill.name}"`, "info");
                        }}
                        className="p-1 rounded-lg hover:bg-rose-500/20 text-slate-400 hover:text-rose-300 cursor-pointer shrink-0"
                        title="Delete preset"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>

                    <p className="text-[11px] leading-snug line-clamp-2" style={{ color: "var(--text-muted)" }}>
                      {skill.summary}
                    </p>

                    {/* Dominant Color DNA Swatches + Key Micro-Metrics */}
                    <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
                      {skill.visual_dna.palette_hex.slice(0, 5).map((hex, i) => (
                        <span
                          key={`${skill.id}-hex-${i}`}
                          className="w-4 h-4 rounded-md border border-white/20"
                          style={{ backgroundColor: hex }}
                          title={`Color DNA: ${hex}`}
                        />
                      ))}
                      <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-white/5 text-slate-300">
                        Avg {skill.pacing_profile.avg_shot_secs}s
                      </span>
                      <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-white/5 text-slate-300">
                        {skill.audio_mix_spec.speech_wpm} WPM
                      </span>
                      <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-white/5 text-slate-300">
                        {skill.typography_motion_spec.text_animation}
                      </span>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5 pt-1 border-t border-white/10">
                    <button
                      type="button"
                      disabled={applyingId === skill.id}
                      onClick={() => void handleApplySkill(skill)}
                      className="flex-1 py-1.5 px-2.5 rounded-xl text-[11px] font-semibold text-slate-950 bg-cyan-400 hover:brightness-110 disabled:opacity-50 flex items-center justify-center gap-1 cursor-pointer"
                    >
                      <Play className="w-3 h-3" />
                      {applyingId === skill.id ? "Applying..." : "Apply Preset"}
                    </button>
                    <button
                      type="button"
                      onClick={() => setInspectSkill(skill)}
                      className="py-1.5 px-2.5 rounded-xl border text-[11px] font-medium hover:bg-white/5 flex items-center gap-1 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                      title="Inspect AI-optimized SKILL.md micro-blueprint"
                    >
                      <Code2 className="w-3 h-3 text-cyan-400" />
                      Spec
                    </button>
                    <button
                      type="button"
                      onClick={() => handleCopyMarkdown(skill)}
                      className="p-1.5 rounded-xl border hover:bg-white/5 cursor-pointer"
                      style={{ borderColor: "var(--border-subtle)" }}
                      title="Copy AI SKILL.md for Antigravity / Claude / Gemini"
                    >
                      {copiedId === skill.id ? (
                        <Check className="w-3.5 h-3.5 text-emerald-400" />
                      ) : (
                        <Copy className="w-3.5 h-3.5 text-slate-300" />
                      )}
                    </button>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* AI-Optimized SKILL.md Micro-Spec Inspector Modal */}
      {inspectSkill && (
        <div className="fixed inset-0 z-50 bg-black/70 backdrop-blur-sm flex items-center justify-center p-4">
          <div
            className="w-full max-w-3xl max-h-[85vh] rounded-2xl border flex flex-col overflow-hidden"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "rgba(34,211,238,0.4)" }}
          >
            <div className="px-4 py-3 border-b border-white/10 flex items-center justify-between gap-2">
              <div>
                <div className="font-bold text-[14px] flex items-center gap-2">
                  <Code2 className="w-4 h-4 text-cyan-400" />
                  <span>{inspectSkill.name} — AI-Optimized SKILL.md</span>
                </div>
                <div className="text-[10.5px] font-mono" style={{ color: "var(--text-muted)" }}>
                  ID: {inspectSkill.id} · Engine: {inspectSkill.engine_used}
                </div>
              </div>
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => handleCopyMarkdown(inspectSkill)}
                  className="px-3 py-1 rounded-lg bg-cyan-400 text-slate-950 font-semibold text-[11px] flex items-center gap-1 cursor-pointer"
                >
                  <Copy className="w-3 h-3" /> Copy SKILL.md
                </button>
                <button
                  type="button"
                  onClick={() => setInspectSkill(null)}
                  className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
            </div>
            <pre className="p-4 overflow-y-auto text-[11.5px] font-mono leading-relaxed whitespace-pre-wrap text-cyan-100/90">
              {inspectSkill.skill_markdown}
            </pre>
          </div>
        </div>
      )}
    </div>
  );
};

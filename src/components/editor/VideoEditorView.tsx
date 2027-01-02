import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  Copy,
  Cpu,
  Download,
  FileVideo,
  Film,
  Layers,
  Pause,
  Play,
  Plus,
  Scissors,
  Send,
  SkipBack,
  Sparkles,
  Trash2,
  Type,
  Upload,
  Volume2,
  Wand2,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  EditorAudioTrackItem,
  EditorClip,
  EditorMotionGraphic,
  EditorTextElement,
  VideoEditProject,
} from "../../types";
import { StyleSkillStudioPanel } from "./StyleSkillStudioPanel";
import { VideoDropAnalyzerPanel } from "./VideoDropAnalyzerPanel";

type EditorSubTab = "timeline" | "skills" | "analyzer";
type SelectedItem =
  | { kind: "clip"; id: string }
  | { kind: "motion"; id: string }
  | { kind: "text"; id: string }
  | { kind: "audio"; id: string }
  | null;

const COLOR_GRADE_CSS: Record<string, string> = {
  neutral: "none",
  cinematic_teal_orange: "contrast(1.12) saturate(1.16) sepia(0.12) hue-rotate(-6deg)",
  high_contrast_punch: "contrast(1.24) saturate(1.26) brightness(1.03)",
  cyber_neon: "contrast(1.20) saturate(1.38) hue-rotate(8deg)",
  warm_film: "contrast(1.08) saturate(1.10) sepia(0.18)",
  crisp_clean: "contrast(1.06) saturate(1.06) brightness(1.04)",
  moody_noir: "contrast(1.32) saturate(0.42) brightness(0.92)",
};

const ANTIGRAVITY_MCP_SNIPPET = JSON.stringify(
  {
    mcpServers: {
      pulse: {
        url: "http://127.0.0.1:41937/mcp",
      },
    },
  },
  null,
  2
);

function formatTC(secs: number): string {
  const safe = Math.max(0, secs);
  const mins = Math.floor(safe / 60);
  const rem = safe - mins * 60;
  return `${String(mins).padStart(2, "0")}:${rem.toFixed(1).padStart(4, "0")}`;
}

export const VideoEditorView: React.FC = () => {
  const { editorProjects, editorStyleSkills, refreshEditor, pushToast, builtinMcp } = usePulse();

  const [tab, setTab] = useState<EditorSubTab>("timeline");
  const [activeProjectId, setActiveProjectId] = useState<string | null>(null);
  const [playhead, setPlayhead] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [selectedItem, setSelectedItem] = useState<SelectedItem>(null);
  const [aiPrompt, setAiPrompt] = useState("");
  const [runningAi, setRunningAi] = useState(false);
  const [lastAiNote, setLastAiNote] = useState<string | null>(null);
  const [rendering, setRendering] = useState(false);
  const [copiedMcp, setCopiedMcp] = useState(false);
  const [creatingProject, setCreatingProject] = useState(false);
  const [newProjName, setNewProjName] = useState("");
  const [dragOverTimeline, setDragOverTimeline] = useState(false);

  const videoRef = useRef<HTMLVideoElement | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!activeProjectId && editorProjects.length > 0) {
      setActiveProjectId(editorProjects[0].id);
    } else if (activeProjectId && !editorProjects.some((p) => p.id === activeProjectId)) {
      setActiveProjectId(editorProjects[0]?.id ?? null);
    }
  }, [editorProjects, activeProjectId]);

  const project: VideoEditProject | null = useMemo(
    () => editorProjects.find((p) => p.id === activeProjectId) ?? editorProjects[0] ?? null,
    [editorProjects, activeProjectId]
  );

  const tl = project?.timeline ?? null;
  const totalDuration = Math.max(5, tl?.duration_secs ?? 15);

  // Active video clip at current playhead
  const activeClip: EditorClip | null = useMemo(() => {
    if (!tl) return null;
    return (
      tl.clips.find((c) => playhead >= c.start_sec && playhead <= c.start_sec + c.duration_sec) ??
      tl.clips[0] ??
      null
    );
  }, [tl, playhead]);

  // Live playback timer
  useEffect(() => {
    if (!playing || !tl) return;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      setPlayhead((prev) => {
        const next = prev + dt;
        if (next >= totalDuration) {
          setPlaying(false);
          return 0;
        }
        return next;
      });
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [playing, tl, totalDuration]);

  // Keep HTML5 <video> element synced cleanly to playhead
  useEffect(() => {
    const el = videoRef.current;
    if (!el || !activeClip?.preview_url) return;
    const localTime = activeClip.in_sec + Math.max(0, playhead - activeClip.start_sec) * (activeClip.speed || 1);
    el.playbackRate = Math.min(4, Math.max(0.25, activeClip.speed || 1));
    el.volume = Math.min(1, Math.max(0, activeClip.volume ?? 1));
    if (Math.abs(el.currentTime - localTime) > (playing ? 0.35 : 0.08)) {
      try {
        el.currentTime = localTime;
      } catch {
        // Ignore while metadata loads
      }
    }
    if (playing && el.paused) {
      void el.play().catch(() => {});
    } else if (!playing && !el.paused) {
      el.pause();
    }
  }, [playhead, playing, activeClip]);

  const ensureProject = async (fallbackName = "AI Edit Project"): Promise<VideoEditProject> => {
    if (project) return project;
    const created = await api.editorCreateProject({ name: fallbackName, aspectRatio: "9:16" });
    await refreshEditor();
    setActiveProjectId(created.id);
    return created;
  };

  const handleImportVideoFile = async (file: File | null | undefined) => {
    if (!file) return;
    if (!file.type.startsWith("video/") && !/\.(mp4|mov|mkv|webm|avi|m4v)$/i.test(file.name)) {
      pushToast("Drop a video file (.mp4, .mov, .mkv, .webm)", "warning");
      return;
    }
    try {
      const resp = await fetch("http://127.0.0.1:41937/vault/upload", {
        method: "POST",
        headers: {
          "Content-Type": file.type || "video/mp4",
          "x-file-name": encodeURIComponent(file.name),
        },
        body: file,
      });
      if (!resp.ok) throw new Error(`Vault upload failed (${resp.status})`);
      const uploaded = (await resp.json()) as { hash: string };
      if (!project) {
        const created = await api.editorCreateProject({
          name: file.name.replace(/\.[^.]+$/, ""),
          sourcePathOrHash: uploaded.hash,
        });
        await refreshEditor();
        setActiveProjectId(created.id);
      } else {
        await api.editorApplyOperations(project.id, [
          { op: "add_clip", path_or_hash: uploaded.hash, label: file.name },
        ]);
        await refreshEditor();
      }
      pushToast(`Imported "${file.name}" onto Video Timeline!`, "success");
    } catch (e) {
      pushToast(`Video import failed: ${String(e)}`, "error");
    }
  };

  const runQuickOp = async (ops: Record<string, unknown>[], toastMsg?: string) => {
    try {
      const target = await ensureProject();
      await api.editorApplyOperations(target.id, ops);
      await refreshEditor();
      if (toastMsg) pushToast(toastMsg, "success");
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  const handleAiPromptEdit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!aiPrompt.trim()) return;
    setRunningAi(true);
    try {
      const target = await ensureProject();
      const res = await api.editorAiPromptEdit(target.id, aiPrompt.trim(), true);
      await refreshEditor();
      setLastAiNote(`${res.summary} (${res.operations_applied} ops · ${res.engine_used})`);
      setAiPrompt("");
      pushToast(`AI edited timeline (${res.operations_applied} ops)`, "success");
    } catch (err) {
      pushToast(String(err), "error");
    } finally {
      setRunningAi(false);
    }
  };

  const handleRenderMp4 = async () => {
    if (!project) return;
    setRendering(true);
    try {
      const res = await api.editorRenderProject(project.id);
      await refreshEditor();
      const mb = (res.file_size_bytes / (1024 * 1024)).toFixed(1);
      pushToast(`Rendered MP4 (${mb} MB) → ${res.output_path}`, "success");
    } catch (err) {
      pushToast(`Render failed: ${String(err)}`, "error");
    } finally {
      setRendering(false);
    }
  };

  const handleSaveEditedProject = async (next: VideoEditProject) => {
    try {
      await api.editorUpdateProject(next);
      await refreshEditor();
    } catch (e) {
      pushToast(String(e), "error");
    }
  };

  // Compute live zoom animation scale for active clip
  const liveZoom = useMemo(() => {
    if (!activeClip) return 1;
    const progress = Math.min(
      1,
      Math.max(0, (playhead - activeClip.start_sec) / Math.max(0.1, activeClip.duration_sec))
    );
    const z0 = activeClip.zoom_scale || 1;
    const z1 = activeClip.zoom_end_scale || z0;
    return z0 + (z1 - z0) * progress;
  }, [activeClip, playhead]);

  const visibleTexts = useMemo(
    () =>
      (tl?.text_elements ?? []).filter(
        (t) => playhead >= t.start_sec && playhead <= t.start_sec + t.duration_sec
      ),
    [tl, playhead]
  );

  const visibleMotions = useMemo(
    () =>
      (tl?.motion_graphics ?? []).filter(
        (m) => playhead >= m.start_sec && playhead <= m.start_sec + m.duration_sec
      ),
    [tl, playhead]
  );

  const selectedClipObj: EditorClip | null =
    selectedItem?.kind === "clip" ? tl?.clips.find((c) => c.id === selectedItem.id) ?? null : null;
  const selectedMotionObj: EditorMotionGraphic | null =
    selectedItem?.kind === "motion"
      ? tl?.motion_graphics.find((m) => m.id === selectedItem.id) ?? null
      : null;
  const selectedTextObj: EditorTextElement | null =
    selectedItem?.kind === "text"
      ? tl?.text_elements.find((t) => t.id === selectedItem.id) ?? null
      : null;
  const selectedAudioObj: EditorAudioTrackItem | null =
    selectedItem?.kind === "audio"
      ? tl?.audio_items.find((a) => a.id === selectedItem.id) ?? null
      : null;

  const previewAspectClass =
    tl?.aspect_ratio === "16:9"
      ? "aspect-video w-full max-w-[620px]"
      : tl?.aspect_ratio === "1:1"
        ? "aspect-square h-[320px]"
        : tl?.aspect_ratio === "4:5"
          ? "aspect-[4/5] h-[340px]"
          : "aspect-[9/16] h-[350px]";

  return (
    <div className="h-full w-full flex flex-col overflow-hidden">
      {/* Top Studio Header Bar */}
      <header
        className="shrink-0 px-4 py-2.5 border-b flex flex-wrap items-center justify-between gap-2"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex items-center gap-1.5 font-bold text-[13.5px]">
            <Film className="w-4 h-4 text-rose-400" />
            <span>AI Video Space</span>
          </div>

          {/* 3 Seamless Sub-Tabs */}
          <div
            className="flex items-center gap-1 p-0.5 rounded-xl border"
            style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
          >
            {(
              [
                { id: "timeline", label: "Timeline Studio", icon: <Layers className="w-3 h-3" /> },
                {
                  id: "skills",
                  label: `Style Skills (${editorStyleSkills.length})`,
                  icon: <Wand2 className="w-3 h-3" />,
                },
                { id: "analyzer", label: "Drop & Analyze", icon: <FileVideo className="w-3 h-3" /> },
              ] as { id: EditorSubTab; label: string; icon: React.ReactNode }[]
            ).map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => setTab(t.id)}
                className="px-2.5 py-1 rounded-lg text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer transition-all"
                style={{
                  backgroundColor: tab === t.id ? "rgba(244, 63, 94, 0.2)" : "transparent",
                  color: tab === t.id ? "#FDA4AF" : "var(--text-muted)",
                  boxShadow: tab === t.id ? "inset 0 0 0 1px rgba(244,63,94,0.45)" : "none",
                }}
              >
                {t.icon}
                {t.label}
              </button>
            ))}
          </div>

          {/* Project Selector */}
          {tab === "timeline" && (
            <div className="flex items-center gap-1.5">
              <select
                value={project?.id ?? ""}
                onChange={(e) => {
                  setActiveProjectId(e.target.value || null);
                  setSelectedItem(null);
                  setPlayhead(0);
                }}
                className="px-2.5 py-1 rounded-lg border text-[11px] font-medium outline-none max-w-[170px]"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              >
                {editorProjects.length === 0 ? (
                  <option value="">No project yet</option>
                ) : (
                  editorProjects.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} ({p.timeline.aspect_ratio})
                    </option>
                  ))
                )}
              </select>

              {creatingProject ? (
                <form
                  onSubmit={async (e) => {
                    e.preventDefault();
                    const created = await api.editorCreateProject({
                      name: newProjName.trim() || "New AI Cut",
                      aspectRatio: "9:16",
                    });
                    await refreshEditor();
                    setActiveProjectId(created.id);
                    setNewProjName("");
                    setCreatingProject(false);
                    pushToast(`Created project "${created.name}"`, "success");
                  }}
                  className="flex items-center gap-1"
                >
                  <input
                    autoFocus
                    value={newProjName}
                    onChange={(e) => setNewProjName(e.target.value)}
                    placeholder="Project title..."
                    className="w-32 px-2 py-1 rounded-lg border text-[11px] outline-none"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "rgba(34,211,238,0.5)" }}
                  />
                  <button
                    type="submit"
                    className="px-2 py-1 rounded-lg bg-cyan-400 text-slate-950 font-semibold text-[10.5px] cursor-pointer"
                  >
                    Create
                  </button>
                </form>
              ) : (
                <button
                  type="button"
                  onClick={() => setCreatingProject(true)}
                  className="px-2 py-1 rounded-lg border text-[11px] font-medium hover:bg-white/5 flex items-center gap-1 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <Plus className="w-3 h-3" /> New
                </button>
              )}
            </div>
          )}
        </div>

        {/* Right: Antigravity MCP Live Connect + Export MP4 */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => {
              void api.copyTextToClipboard(ANTIGRAVITY_MCP_SNIPPET);
              setCopiedMcp(true);
              pushToast(
                "Copied Antigravity MCP config (`http://127.0.0.1:41937/mcp`) — Antigravity can now edit this timeline & extract Style Skills directly!",
                "success"
              );
              window.setTimeout(() => setCopiedMcp(false), 2000);
            }}
            className="px-2.5 py-1 rounded-xl border text-[10.5px] font-semibold flex items-center gap-1.5 cursor-pointer hover:bg-cyan-500/15 transition-colors"
            style={{
              backgroundColor: "rgba(34, 211, 238, 0.1)",
              borderColor: "rgba(34, 211, 238, 0.4)",
              color: "#67E8F9",
            }}
            title="Copy MCP JSON for Antigravity / Claude / Cursor (9 Video Editor + Style Skill MCP tools live on :41937)"
          >
            {copiedMcp ? <Check className="w-3 h-3 text-emerald-300" /> : <Cpu className="w-3 h-3" />}
            <span>
              {copiedMcp
                ? "Copied Antigravity MCP!"
                : `Antigravity MCP ${builtinMcp?.running ? ":41937 LIVE" : "Connect"}`}
            </span>
          </button>

          {tab === "timeline" && project && (
            <button
              type="button"
              disabled={rendering || (tl?.clips.length ?? 0) === 0}
              onClick={() => void handleRenderMp4()}
              className="px-3 py-1 rounded-xl text-[11px] font-semibold text-slate-950 bg-emerald-400 hover:brightness-110 disabled:opacity-45 flex items-center gap-1.5 cursor-pointer"
              title="Export edited timeline to MP4 using bundled FFmpeg"
            >
              <Download className="w-3.5 h-3.5" />
              {rendering ? "Rendering MP4..." : "Export MP4"}
            </button>
          )}
        </div>
      </header>

      {/* Main Content Area */}
      {tab === "skills" ? (
        <StyleSkillStudioPanel
          activeProjectId={project?.id ?? null}
          onSkillApplied={() => setTab("timeline")}
        />
      ) : tab === "analyzer" ? (
        <VideoDropAnalyzerPanel
          activeProjectId={project?.id ?? null}
          onSentToTimeline={(pid) => {
            setActiveProjectId(pid);
            setTab("timeline");
          }}
          onExtractStyleFromAnalysis={async (assetHash, filename) => {
            try {
              const stem = filename.replace(/\.[^.]+$/, "").replace(/[_-]+/g, " ").trim();
              await api.editorExtractStyleSkill({
                pathOrHash: assetHash,
                name: `${stem} Style Skill`,
                allowCloud: true,
              });
              await refreshEditor();
              pushToast(`Cloned "${stem}" into a reusable Style Skill Preset!`, "success");
              setTab("skills");
            } catch (e) {
              pushToast(String(e), "error");
            }
          }}
        />
      ) : (
        <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
          {/* Upper Workspace: Preview Monitor + Element Inspector */}
          <div className="flex-1 min-h-0 grid grid-cols-1 lg:grid-cols-12 overflow-hidden">
            {/* Center Live Composited Preview Monitor */}
            <div className="lg:col-span-8 flex flex-col items-center justify-between p-3 bg-black/45 overflow-hidden border-r border-white/5">
              {/* Top Quick Framing & Grade Bar */}
              <div className="w-full flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-1">
                  {["9:16", "16:9", "1:1", "4:5"].map((ar) => (
                    <button
                      key={ar}
                      type="button"
                      onClick={() => void runQuickOp([{ op: "set_aspect_ratio", aspect_ratio: ar }])}
                      className="px-2 py-0.5 rounded-md text-[10px] font-mono border cursor-pointer"
                      style={{
                        backgroundColor:
                          tl?.aspect_ratio === ar ? "rgba(34,211,238,0.18)" : "transparent",
                        borderColor:
                          tl?.aspect_ratio === ar ? "rgba(34,211,238,0.55)" : "var(--border-subtle)",
                        color: tl?.aspect_ratio === ar ? "#67E8F9" : "var(--text-muted)",
                      }}
                    >
                      {ar}
                    </button>
                  ))}
                  <select
                    value={tl?.global_color_grade ?? "neutral"}
                    onChange={(e) =>
                      void runQuickOp([{ op: "set_color_grade", color_grade: e.target.value }])
                    }
                    className="ml-1 px-2 py-0.5 rounded-md border text-[10px] font-mono outline-none"
                    style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                  >
                    <option value="neutral">LUT: Neutral</option>
                    <option value="cinematic_teal_orange">LUT: Cinematic Teal/Orange</option>
                    <option value="high_contrast_punch">LUT: High Contrast Punch</option>
                    <option value="cyber_neon">LUT: Cyber Neon</option>
                    <option value="warm_film">LUT: Warm Film</option>
                    <option value="crisp_clean">LUT: Crisp Clean</option>
                    <option value="moody_noir">LUT: Moody Noir</option>
                  </select>
                </div>

                {tl?.applied_skill_name && (
                  <span className="px-2 py-0.5 rounded-full text-[10px] font-mono bg-rose-500/15 text-rose-300 border border-rose-500/35 flex items-center gap-1">
                    <Wand2 className="w-2.5 h-2.5" />
                    Skill: {tl.applied_skill_name}
                  </span>
                )}
              </div>

              {/* Composited Aspect-Locked Stage Canvas */}
              <div className="flex-1 min-h-0 w-full flex items-center justify-center py-2 overflow-hidden">
                <div
                  className={`relative rounded-xl overflow-hidden border border-cyan-500/30 bg-slate-950 shadow-2xl ${previewAspectClass}`}
                >
                  {activeClip?.preview_url ? (
                    <video
                      ref={videoRef}
                      src={activeClip.preview_url}
                      playsInline
                      className="w-full h-full object-cover transition-transform duration-75"
                      style={{
                        filter:
                          COLOR_GRADE_CSS[activeClip.color_grade || tl?.global_color_grade || "neutral"] ??
                          "none",
                        transform: `scale(${liveZoom.toFixed(3)}) translate(${activeClip.pan_x}%, ${activeClip.pan_y}%)`,
                        opacity: activeClip.opacity ?? 1,
                      }}
                    />
                  ) : (
                    <div className="w-full h-full flex flex-col items-center justify-center text-center p-4 gap-2 text-slate-400">
                      <Film className="w-8 h-8 opacity-35 text-cyan-400" />
                      <div className="text-[11.5px] font-medium">
                        Drop a video onto the timeline or click Import Video
                      </div>
                      <button
                        type="button"
                        onClick={() => fileInputRef.current?.click()}
                        className="px-3 py-1 rounded-lg bg-cyan-400/20 text-cyan-200 border border-cyan-400/40 text-[11px] font-semibold cursor-pointer"
                      >
                        + Import Video Clip
                      </button>
                    </div>
                  )}

                  {/* Live Rendered Motion Graphics Layer */}
                  {visibleMotions.map((mg) => {
                    const isSel = selectedItem?.kind === "motion" && selectedItem.id === mg.id;
                    if (mg.kind === "progress_bar") {
                      const pct = Math.min(100, (playhead / totalDuration) * 100);
                      return (
                        <div
                          key={mg.id}
                          onClick={() => setSelectedItem({ kind: "motion", id: mg.id })}
                          className="absolute left-[4%] right-[4%] bottom-2.5 h-1.5 rounded-full overflow-hidden cursor-pointer"
                          style={{
                            backgroundColor: mg.bg_color || "rgba(15,23,42,0.7)",
                            outline: isSel ? "2px solid #FFFFFF" : "none",
                          }}
                        >
                          <div
                            className="h-full transition-all duration-75"
                            style={{ width: `${pct}%`, backgroundColor: mg.accent_color || "#22D3EE" }}
                          />
                        </div>
                      );
                    }
                    if (mg.kind === "glow_frame") {
                      return (
                        <div
                          key={mg.id}
                          onClick={() => setSelectedItem({ kind: "motion", id: mg.id })}
                          className="absolute inset-3 rounded-xl pointer-events-auto cursor-pointer"
                          style={{
                            border: `2px solid ${mg.accent_color || "#22D3EE"}`,
                            boxShadow: `0 0 24px ${mg.accent_color || "#22D3EE"}66, inset 0 0 18px ${mg.accent_color || "#22D3EE"}33`,
                          }}
                        />
                      );
                    }
                    return (
                      <div
                        key={mg.id}
                        onClick={() => setSelectedItem({ kind: "motion", id: mg.id })}
                        className="absolute -translate-x-1/2 -translate-y-1/2 rounded-xl px-3 py-1.5 backdrop-blur-md cursor-pointer transition-all"
                        style={{
                          left: `${mg.x_pct}%`,
                          top: `${mg.y_pct}%`,
                          maxWidth: `${mg.width_pct}%`,
                          backgroundColor: mg.bg_color || "rgba(4,15,28,0.84)",
                          borderLeft: `3px solid ${mg.accent_color || "#22D3EE"}`,
                          color: mg.text_color || "#F8FAFC",
                          outline: isSel ? "2px solid #FFFFFF" : "1px solid rgba(255,255,255,0.14)",
                        }}
                      >
                        <div className="font-bold text-[11.5px] leading-tight truncate">{mg.title || mg.label}</div>
                        {mg.subtitle && (
                          <div className="text-[9.5px] opacity-80 truncate">{mg.subtitle}</div>
                        )}
                      </div>
                    );
                  })}

                  {/* Live Rendered Kinetic Text Layer (with emphasis-word color highlights!) */}
                  {visibleTexts.map((t) => {
                    const isSel = selectedItem?.kind === "text" && selectedItem.id === t.id;
                    const displayStr = t.uppercase ? t.text.toUpperCase() : t.text;
                    const emphSet = new Set(t.emphasis_words.map((w) => w.toLowerCase()));
                    const scaledFont = Math.max(12, Math.min(28, t.font_size * 0.36));
                    return (
                      <div
                        key={t.id}
                        onClick={() => setSelectedItem({ kind: "text", id: t.id })}
                        className="absolute -translate-x-1/2 -translate-y-1/2 px-2.5 py-1 rounded-lg text-center max-w-[88%] cursor-pointer select-none"
                        style={{
                          left: `${t.x_pct}%`,
                          top: `${t.y_pct}%`,
                          fontFamily: t.font_family || "Inter",
                          fontSize: `${scaledFont}px`,
                          fontWeight: t.font_weight || 800,
                          color: t.color || "#FFFFFF",
                          backgroundColor: t.bg_color || "rgba(2, 8, 18, 0.7)",
                          textShadow: `0 2px 6px ${t.stroke_color || "#000"}`,
                          outline: isSel ? "2px solid #22D3EE" : "none",
                        }}
                      >
                        {displayStr.split(" ").map((word, idx) => {
                          const cleanW = word.replace(/[^a-z0-9]/gi, "").toLowerCase();
                          const isEmph = emphSet.has(cleanW) || emphSet.has(word.toLowerCase());
                          return (
                            <span
                              key={idx}
                              style={{ color: isEmph ? t.highlight_color || "#22D3EE" : undefined }}
                            >
                              {word}{" "}
                            </span>
                          );
                        })}
                      </div>
                    );
                  })}
                </div>
              </div>

              {/* Transport Controls & Playhead Scrubber */}
              <div className="w-full flex items-center gap-2.5 pt-1">
                <button
                  type="button"
                  onClick={() => {
                    setPlaying(false);
                    setPlayhead(0);
                  }}
                  className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
                  title="Jump to start"
                >
                  <SkipBack className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => setPlaying((p) => !p)}
                  className="w-8 h-8 rounded-full bg-cyan-400 text-slate-950 flex items-center justify-center hover:brightness-110 cursor-pointer shrink-0"
                  title={playing ? "Pause" : "Play timeline"}
                >
                  {playing ? <Pause className="w-4 h-4" /> : <Play className="w-4 h-4 ml-0.5" />}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void runQuickOp(
                      [{ op: "split_clip", at_sec: Number(playhead.toFixed(2)) }],
                      `Split clip at ${formatTC(playhead)}`
                    )
                  }
                  className="px-2 py-1 rounded-lg border text-[10.5px] flex items-center gap-1 hover:bg-white/10 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)" }}
                  title="Split video clip at current playhead"
                >
                  <Scissors className="w-3 h-3 text-rose-400" /> Split
                </button>
                <input
                  type="range"
                  min={0}
                  max={totalDuration}
                  step={0.05}
                  value={playhead}
                  onChange={(e) => setPlayhead(parseFloat(e.target.value))}
                  className="flex-1 accent-cyan-400 cursor-pointer"
                />
                <span className="font-mono text-[11px] text-cyan-300 shrink-0">
                  {formatTC(playhead)} / {formatTC(totalDuration)}
                </span>
              </div>
            </div>

            {/* Right Inspector Panel (Edits Selected Clip / Motion FX / Kinetic Text / Audio) */}
            <div
              className="lg:col-span-4 p-3 overflow-y-auto space-y-3"
              style={{ backgroundColor: "var(--bg-surface)" }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[11px] font-semibold uppercase tracking-wider text-cyan-300">
                  Micro-Element Inspector
                </span>
                {selectedItem && (
                  <button
                    type="button"
                    onClick={() => {
                      void runQuickOp([{ op: "delete_item", id: selectedItem.id }], "Deleted element");
                      setSelectedItem(null);
                    }}
                    className="px-2 py-0.5 rounded-md bg-rose-500/20 text-rose-300 text-[10px] font-semibold flex items-center gap-1 cursor-pointer"
                  >
                    <Trash2 className="w-3 h-3" /> Delete
                  </button>
                )}
              </div>

              {selectedClipObj && project && (
                <div className="space-y-2.5 text-[11.5px]">
                  <div className="font-semibold text-cyan-200 truncate">Clip: {selectedClipObj.label}</div>
                  <div className="grid grid-cols-2 gap-2">
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Start (s)</span>
                      <input
                        type="number"
                        step="0.1"
                        value={selectedClipObj.start_sec}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              clips: project.timeline.clips.map((c) =>
                                c.id === selectedClipObj.id
                                  ? { ...c, start_sec: Math.max(0, parseFloat(e.target.value) || 0) }
                                  : c
                              ),
                            },
                          })
                        }
                        className="w-full px-2 py-1 rounded-lg border font-mono text-[11px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Duration (s)</span>
                      <input
                        type="number"
                        step="0.1"
                        value={selectedClipObj.duration_sec}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              clips: project.timeline.clips.map((c) =>
                                c.id === selectedClipObj.id
                                  ? { ...c, duration_sec: Math.max(0.2, parseFloat(e.target.value) || 1) }
                                  : c
                              ),
                            },
                          })
                        }
                        className="w-full px-2 py-1 rounded-lg border font-mono text-[11px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Speed ({selectedClipObj.speed.toFixed(2)}×)</span>
                      <input
                        type="range"
                        min={0.5}
                        max={2.5}
                        step={0.05}
                        value={selectedClipObj.speed}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              clips: project.timeline.clips.map((c) =>
                                c.id === selectedClipObj.id
                                  ? { ...c, speed: parseFloat(e.target.value) }
                                  : c
                              ),
                            },
                          })
                        }
                        className="w-full accent-cyan-400"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">
                        Zoom End ({selectedClipObj.zoom_end_scale.toFixed(2)}×)
                      </span>
                      <input
                        type="range"
                        min={1.0}
                        max={1.45}
                        step={0.02}
                        value={selectedClipObj.zoom_end_scale}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              clips: project.timeline.clips.map((c) =>
                                c.id === selectedClipObj.id
                                  ? { ...c, zoom_end_scale: parseFloat(e.target.value) }
                                  : c
                              ),
                            },
                          })
                        }
                        className="w-full accent-rose-400"
                      />
                    </label>
                  </div>
                </div>
              )}

              {selectedTextObj && project && (
                <div className="space-y-2.5 text-[11.5px]">
                  <div className="font-semibold text-amber-200">Kinetic Text ({selectedTextObj.role})</div>
                  <textarea
                    rows={2}
                    value={selectedTextObj.text}
                    onChange={(e) =>
                      void handleSaveEditedProject({
                        ...project,
                        timeline: {
                          ...project.timeline,
                          text_elements: project.timeline.text_elements.map((t) =>
                            t.id === selectedTextObj.id ? { ...t, text: e.target.value } : t
                          ),
                        },
                      })
                    }
                    className="w-full px-2.5 py-1.5 rounded-lg border text-[11.5px] outline-none"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  />
                  <div className="grid grid-cols-2 gap-2">
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Start (s)</span>
                      <input
                        type="number"
                        step="0.1"
                        value={selectedTextObj.start_sec}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              text_elements: project.timeline.text_elements.map((t) =>
                                t.id === selectedTextObj.id
                                  ? { ...t, start_sec: Math.max(0, parseFloat(e.target.value) || 0) }
                                  : t
                              ),
                            },
                          })
                        }
                        className="w-full px-2 py-1 rounded-lg border font-mono text-[11px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Duration (s)</span>
                      <input
                        type="number"
                        step="0.1"
                        value={selectedTextObj.duration_sec}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              text_elements: project.timeline.text_elements.map((t) =>
                                t.id === selectedTextObj.id
                                  ? { ...t, duration_sec: Math.max(0.2, parseFloat(e.target.value) || 1) }
                                  : t
                              ),
                            },
                          })
                        }
                        className="w-full px-2 py-1 rounded-lg border font-mono text-[11px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Y Position ({Math.round(selectedTextObj.y_pct)}%)</span>
                      <input
                        type="range"
                        min={10}
                        max={90}
                        value={selectedTextObj.y_pct}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              text_elements: project.timeline.text_elements.map((t) =>
                                t.id === selectedTextObj.id
                                  ? { ...t, y_pct: parseFloat(e.target.value) }
                                  : t
                              ),
                            },
                          })
                        }
                        className="w-full accent-amber-400"
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Highlight Color</span>
                      <input
                        type="color"
                        value={selectedTextObj.highlight_color || "#22D3EE"}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              text_elements: project.timeline.text_elements.map((t) =>
                                t.id === selectedTextObj.id ? { ...t, highlight_color: e.target.value } : t
                              ),
                            },
                          })
                        }
                        className="w-full h-7 rounded cursor-pointer bg-transparent"
                      />
                    </label>
                  </div>
                </div>
              )}

              {selectedMotionObj && project && (
                <div className="space-y-2.5 text-[11.5px]">
                  <div className="font-semibold text-purple-200">Motion Graphic ({selectedMotionObj.kind})</div>
                  <input
                    value={selectedMotionObj.title}
                    onChange={(e) =>
                      void handleSaveEditedProject({
                        ...project,
                        timeline: {
                          ...project.timeline,
                          motion_graphics: project.timeline.motion_graphics.map((m) =>
                            m.id === selectedMotionObj.id ? { ...m, title: e.target.value } : m
                          ),
                        },
                      })
                    }
                    placeholder="Title..."
                    className="w-full px-2.5 py-1.5 rounded-lg border text-[11.5px]"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  />
                  <input
                    value={selectedMotionObj.subtitle}
                    onChange={(e) =>
                      void handleSaveEditedProject({
                        ...project,
                        timeline: {
                          ...project.timeline,
                          motion_graphics: project.timeline.motion_graphics.map((m) =>
                            m.id === selectedMotionObj.id ? { ...m, subtitle: e.target.value } : m
                          ),
                        },
                      })
                    }
                    placeholder="Subtitle..."
                    className="w-full px-2.5 py-1.5 rounded-lg border text-[11.5px]"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  />
                  <div className="grid grid-cols-2 gap-2">
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Start (s)</span>
                      <input
                        type="number"
                        step="0.1"
                        value={selectedMotionObj.start_sec}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              motion_graphics: project.timeline.motion_graphics.map((m) =>
                                m.id === selectedMotionObj.id
                                  ? { ...m, start_sec: Math.max(0, parseFloat(e.target.value) || 0) }
                                  : m
                              ),
                            },
                          })
                        }
                        className="w-full px-2 py-1 rounded-lg border font-mono text-[11px]"
                        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                      />
                    </label>
                    <label className="space-y-1">
                      <span className="text-[10px] text-slate-400">Accent</span>
                      <input
                        type="color"
                        value={selectedMotionObj.accent_color || "#22D3EE"}
                        onChange={(e) =>
                          void handleSaveEditedProject({
                            ...project,
                            timeline: {
                              ...project.timeline,
                              motion_graphics: project.timeline.motion_graphics.map((m) =>
                                m.id === selectedMotionObj.id ? { ...m, accent_color: e.target.value } : m
                              ),
                            },
                          })
                        }
                        className="w-full h-7 rounded cursor-pointer bg-transparent"
                      />
                    </label>
                  </div>
                </div>
              )}

              {selectedAudioObj && (
                <div className="space-y-2 text-[11.5px]">
                  <div className="font-semibold text-emerald-300">Audio / SFX: {selectedAudioObj.label}</div>
                  <div className="text-[10.5px] font-mono text-slate-400">
                    Start: {selectedAudioObj.start_sec.toFixed(2)}s · Dur: {selectedAudioObj.duration_sec.toFixed(2)}s · Vol: {Math.round(selectedAudioObj.volume * 100)}%
                  </div>
                </div>
              )}

              {!selectedItem && (
                <div className="space-y-2.5 text-[11px]" style={{ color: "var(--text-muted)" }}>
                  <p>
                    Click any Clip, Motion Graphic, Kinetic Text, or SFX bar on the timeline below to inspect &amp; fine-tune its micro-parameters — OR prompt Local AI / Antigravity MCP to edit everything at once!
                  </p>
                  <div
                    className="rounded-xl border p-2.5 space-y-1.5"
                    style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
                  >
                    <div className="font-semibold text-[11px] text-cyan-300 flex items-center gap-1">
                      <Copy className="w-3 h-3" /> Antigravity MCP Ready
                    </div>
                    <div className="text-[10px] font-mono leading-relaxed">
                      • pulse_editor_get_project<br />
                      • pulse_editor_edit_timeline<br />
                      • pulse_editor_extract_style_skill<br />
                      • pulse_editor_apply_style_skill<br />
                      • pulse_editor_render_video
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Lower Workspace: Quick-Add Toolbar + Multi-Track Timeline + AI Prompt-to-Edit Bar */}
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setDragOverTimeline(true);
            }}
            onDragLeave={() => setDragOverTimeline(false)}
            onDrop={(e) => {
              e.preventDefault();
              setDragOverTimeline(false);
              void handleImportVideoFile(e.dataTransfer.files?.[0]);
            }}
            className="h-[255px] shrink-0 border-t flex flex-col overflow-hidden"
            style={{
              backgroundColor: dragOverTimeline ? "rgba(34,211,238,0.12)" : "var(--bg-shell)",
              borderColor: dragOverTimeline ? "rgba(34,211,238,0.7)" : "var(--border-subtle)",
            }}
          >
            {/* Quick-Add Element Toolbar */}
            <div className="px-3 py-1.5 border-b border-white/5 flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                <input
                  ref={fileInputRef}
                  type="file"
                  accept="video/*"
                  className="hidden"
                  onChange={(e) => {
                    void handleImportVideoFile(e.target.files?.[0]);
                    e.target.value = "";
                  }}
                />
                <button
                  type="button"
                  onClick={() => fileInputRef.current?.click()}
                  className="px-2 py-1 rounded-lg bg-cyan-500/20 text-cyan-200 border border-cyan-500/35 text-[10.5px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-cyan-500/30"
                >
                  <Upload className="w-3 h-3" /> + Video Clip
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void runQuickOp(
                      [
                        {
                          op: "add_text",
                          text: "WATCH THIS HOOK",
                          role: "hook",
                          start_sec: Number(playhead.toFixed(2)),
                          duration_sec: 3.0,
                          animation: "word_pop",
                        },
                      ],
                      "Added Kinetic Text at playhead"
                    )
                  }
                  className="px-2 py-1 rounded-lg bg-amber-500/15 text-amber-200 border border-amber-500/35 text-[10.5px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-amber-500/25"
                >
                  <Type className="w-3 h-3" /> + Kinetic Text
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void runQuickOp(
                      [
                        {
                          op: "add_motion_graphic",
                          kind: "lower_third",
                          title: "Key Takeaway",
                          subtitle: "Pulse AI Motion FX",
                          start_sec: Number(playhead.toFixed(2)),
                          duration_sec: 3.2,
                        },
                      ],
                      "Added Lower Third motion graphic"
                    )
                  }
                  className="px-2 py-1 rounded-lg bg-purple-500/15 text-purple-200 border border-purple-500/35 text-[10.5px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-purple-500/25"
                >
                  <Sparkles className="w-3 h-3" /> + Motion FX
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void runQuickOp(
                      [
                        {
                          op: "add_motion_graphic",
                          kind: "progress_bar",
                          start_sec: 0,
                          duration_sec: totalDuration,
                        },
                      ],
                      "Added animated Progress Bar"
                    )
                  }
                  className="px-2 py-1 rounded-lg border text-[10.5px] font-medium hover:bg-white/5 cursor-pointer"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  + Progress Bar
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void runQuickOp(
                      [{ op: "add_sfx", sfx_preset: "whoosh", start_sec: Number(playhead.toFixed(2)) }],
                      "Added Whoosh SFX"
                    )
                  }
                  className="px-2 py-1 rounded-lg bg-emerald-500/15 text-emerald-200 border border-emerald-500/35 text-[10.5px] font-semibold flex items-center gap-1 cursor-pointer hover:bg-emerald-500/25"
                >
                  <Volume2 className="w-3 h-3" /> + SFX Hit
                </button>
              </div>

              {editorStyleSkills.length > 0 && (
                <select
                  defaultValue=""
                  onChange={async (e) => {
                    const sid = e.target.value;
                    if (!sid) return;
                    const target = await ensureProject();
                    await api.editorApplyStyleSkill(target.id, sid);
                    await refreshEditor();
                    pushToast("Applied Reference Style Skill Preset!", "success");
                    e.target.value = "";
                  }}
                  className="px-2 py-1 rounded-lg border text-[10.5px] font-medium outline-none"
                  style={{
                    backgroundColor: "rgba(244, 63, 94, 0.12)",
                    borderColor: "rgba(244, 63, 94, 0.4)",
                    color: "#FDA4AF",
                  }}
                >
                  <option value="">Apply Style Skill Preset...</option>
                  {editorStyleSkills.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name} ({s.pacing_profile.cuts_per_min.toFixed(0)} cuts/m)
                    </option>
                  ))}
                </select>
              )}
            </div>

            {/* Multi-Track Scrollable Timeline Lanes */}
            <div className="flex-1 min-h-0 overflow-y-auto px-3 py-2 space-y-1.5 relative">
              {/* Vertical Playhead Needle */}
              <div
                className="pointer-events-none absolute top-0 bottom-0 w-0.5 bg-cyan-400 z-20"
                style={{
                  left: `calc(88px + (100% - 104px) * ${Math.min(1, playhead / totalDuration)})`,
                }}
              />

              {/* Track 1: Video Clips */}
              <div className="flex items-center gap-2 h-9">
                <div className="w-20 shrink-0 text-[10px] font-mono text-cyan-300 uppercase">Video</div>
                <div className="flex-1 h-full rounded-lg bg-slate-900/70 border border-white/5 relative overflow-hidden">
                  {(tl?.clips ?? []).map((c) => {
                    const leftPct = (c.start_sec / totalDuration) * 100;
                    const widthPct = Math.max(4, (c.duration_sec / totalDuration) * 100);
                    const sel = selectedItem?.kind === "clip" && selectedItem.id === c.id;
                    return (
                      <button
                        key={c.id}
                        type="button"
                        onClick={() => {
                          setSelectedItem({ kind: "clip", id: c.id });
                          setPlayhead(c.start_sec);
                        }}
                        className="absolute top-1 bottom-1 rounded-md px-2 text-left text-[10px] font-semibold truncate cursor-pointer border"
                        style={{
                          left: `${leftPct}%`,
                          width: `${widthPct}%`,
                          backgroundColor: "rgba(6, 182, 212, 0.28)",
                          borderColor: sel ? "#FFFFFF" : "rgba(34, 211, 238, 0.65)",
                          color: "#ECFEFF",
                        }}
                      >
                        {c.label} ({c.duration_sec.toFixed(1)}s)
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Track 2: Motion Graphics */}
              <div className="flex items-center gap-2 h-8">
                <div className="w-20 shrink-0 text-[10px] font-mono text-purple-300 uppercase">Motion FX</div>
                <div className="flex-1 h-full rounded-lg bg-slate-900/60 border border-white/5 relative overflow-hidden">
                  {(tl?.motion_graphics ?? []).map((m) => {
                    const leftPct = (m.start_sec / totalDuration) * 100;
                    const widthPct = Math.max(4, (m.duration_sec / totalDuration) * 100);
                    const sel = selectedItem?.kind === "motion" && selectedItem.id === m.id;
                    return (
                      <button
                        key={m.id}
                        type="button"
                        onClick={() => {
                          setSelectedItem({ kind: "motion", id: m.id });
                          setPlayhead(m.start_sec);
                        }}
                        className="absolute top-1 bottom-1 rounded-md px-2 text-left text-[10px] font-medium truncate cursor-pointer border"
                        style={{
                          left: `${leftPct}%`,
                          width: `${widthPct}%`,
                          backgroundColor: "rgba(168, 85, 247, 0.26)",
                          borderColor: sel ? "#FFFFFF" : "rgba(192, 132, 252, 0.6)",
                          color: "#F3E8FF",
                        }}
                      >
                        {m.kind}: {m.title || m.label}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Track 3: Kinetic Text & Captions */}
              <div className="flex items-center gap-2 h-8">
                <div className="w-20 shrink-0 text-[10px] font-mono text-amber-300 uppercase">Text</div>
                <div className="flex-1 h-full rounded-lg bg-slate-900/60 border border-white/5 relative overflow-hidden">
                  {(tl?.text_elements ?? []).map((t) => {
                    const leftPct = (t.start_sec / totalDuration) * 100;
                    const widthPct = Math.max(4, (t.duration_sec / totalDuration) * 100);
                    const sel = selectedItem?.kind === "text" && selectedItem.id === t.id;
                    return (
                      <button
                        key={t.id}
                        type="button"
                        onClick={() => {
                          setSelectedItem({ kind: "text", id: t.id });
                          setPlayhead(t.start_sec);
                        }}
                        className="absolute top-1 bottom-1 rounded-md px-2 text-left text-[10px] font-medium truncate cursor-pointer border"
                        style={{
                          left: `${leftPct}%`,
                          width: `${widthPct}%`,
                          backgroundColor: "rgba(245, 158, 11, 0.24)",
                          borderColor: sel ? "#FFFFFF" : "rgba(251, 191, 36, 0.6)",
                          color: "#FEF3C7",
                        }}
                      >
                        {t.text}
                      </button>
                    );
                  })}
                </div>
              </div>

              {/* Track 4: Audio & SFX */}
              <div className="flex items-center gap-2 h-7">
                <div className="w-20 shrink-0 text-[10px] font-mono text-emerald-300 uppercase">Audio/SFX</div>
                <div className="flex-1 h-full rounded-lg bg-slate-900/50 border border-white/5 relative overflow-hidden">
                  {(tl?.audio_items ?? []).map((a) => {
                    const leftPct = (a.start_sec / totalDuration) * 100;
                    const widthPct = Math.max(3, (a.duration_sec / totalDuration) * 100);
                    const sel = selectedItem?.kind === "audio" && selectedItem.id === a.id;
                    return (
                      <button
                        key={a.id}
                        type="button"
                        onClick={() => {
                          setSelectedItem({ kind: "audio", id: a.id });
                          setPlayhead(a.start_sec);
                        }}
                        className="absolute top-0.5 bottom-0.5 rounded px-1.5 text-left text-[9.5px] font-mono truncate cursor-pointer border"
                        style={{
                          left: `${leftPct}%`,
                          width: `${widthPct}%`,
                          backgroundColor: "rgba(16, 185, 129, 0.24)",
                          borderColor: sel ? "#FFFFFF" : "rgba(52, 211, 153, 0.55)",
                          color: "#D1FAE5",
                        }}
                      >
                        {a.label}
                      </button>
                    );
                  })}
                </div>
              </div>
            </div>

            {/* Bottom AI Prompt-to-Edit Bar (Local AI / Cloud API / Antigravity MCP parity) */}
            <form
              onSubmit={handleAiPromptEdit}
              className="px-3 py-2 border-t border-cyan-500/20 flex items-center gap-2"
              style={{ backgroundColor: "var(--bg-surface)" }}
            >
              <Sparkles className="w-4 h-4 text-cyan-400 shrink-0" />
              <input
                value={aiPrompt}
                onChange={(e) => setAiPrompt(e.target.value)}
                placeholder={'Prompt DARWIN Local/Cloud AI to edit (e.g. Add hook "Stop Scrolling", cyber neon grade, progress bar & whoosh SFX)...'}
                className="flex-1 bg-transparent text-[11.5px] outline-none"
              />
              {lastAiNote && (
                <span className="hidden xl:inline text-[10px] font-mono text-emerald-300 truncate max-w-[260px]">
                  {lastAiNote}
                </span>
              )}
              <button
                type="submit"
                disabled={runningAi || !aiPrompt.trim()}
                className="px-3 py-1 rounded-xl bg-gradient-to-r from-cyan-400 to-emerald-400 text-slate-950 font-semibold text-[11px] flex items-center gap-1 cursor-pointer disabled:opacity-45 shrink-0"
              >
                <Send className="w-3 h-3" />
                {runningAi ? "Editing..." : "AI Edit"}
              </button>
            </form>
          </div>
        </div>
      )}
    </div>
  );
};

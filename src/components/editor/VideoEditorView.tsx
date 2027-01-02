import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Columns2,
  Copy,
  Cpu,
  Download,
  Film,
  Grid2x2,
  Pause,
  Play,
  Plus,
  RotateCcw,
  SkipBack,
  Smartphone,
  Sparkles,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type {
  EditorColorGrade,
  EditorHardwareInfo,
  EditorRenderOptions,
  EditorTrackMeta,
  VideoEditProject,
} from "../../types";
import {
  ExportStudioModal,
  LeftStudioDock,
  RightStudioDock,
  type CoDirectorMessage,
  type LeftDockTab,
  type RightDockTab,
} from "./EditorSidePanels";
import { BrollFinderPanel } from "./BrollFinderPanel";
import { ProTimeline, type NleToolMode, type TimelineSelection } from "./ProTimeline";
import { StyleSkillStudioPanel } from "./StyleSkillStudioPanel";
import { VideoDropAnalyzerPanel } from "./VideoDropAnalyzerPanel";
import { WebGlMonitor, type ScopesFrameSample } from "./WebGlMonitor";
import {
  DEFAULT_COLOR_GRADE,
  DEFAULT_TRACKS,
  formatSmpte,
  mergeEffectiveColorGrade,
} from "./editorMath";

type EditorWorkspace = "editing" | "broll" | "color" | "text_cut" | "skills" | "analyzer";

export const VideoEditorView: React.FC = () => {
  const {
    editorProjects,
    editorStyleSkills,
    refreshEditor,
    pushToast,
    localLlmStatus,
    refreshLocalLlm,
  } = usePulse();

  const [workspace, setWorkspace] = useState<EditorWorkspace>("editing");
  const [leftTab, setLeftTab] = useState<LeftDockTab>("media");
  const [rightTab, setRightTab] = useState<RightDockTab>("copilot");
  const [activeProjectId, setActiveProjectId] = useState<string | null>(null);
  const [projectDraft, setProjectDraft] = useState<VideoEditProject | null>(null);
  const [undoStack, setUndoStack] = useState<VideoEditProject[]>([]);
  const [redoStack, setRedoStack] = useState<VideoEditProject[]>([]);

  const [playhead, setPlayhead] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [playbackRate, setPlaybackRate] = useState(1);
  const [loopInOut, setLoopInOut] = useState(false);
  const [tool, setTool] = useState<NleToolMode>("select");
  const [selected, setSelected] = useState<TimelineSelection>(null);

  const [useProxy, setUseProxy] = useState(true);
  const [showSafeZones, setShowSafeZones] = useState(false);
  const [showSocialMask, setShowSocialMask] = useState(false);
  const [splitCompare, setSplitCompare] = useState(false);
  const [splitPosPct, setSplitPosPct] = useState(50);
  const [scopesSample, setScopesSample] = useState<ScopesFrameSample | null>(null);
  const [vuLevels, setVuLevels] = useState<[number, number]>([0, 0]);

  const [hwInfo, setHwInfo] = useState<EditorHardwareInfo | null>(null);
  const [busyMagic, setBusyMagic] = useState<string | null>(null);
  const [aiPrompt, setAiPrompt] = useState("");
  const [runningAi, setRunningAi] = useState(false);
  const [coMessages, setCoMessages] = useState<CoDirectorMessage[]>([]);

  const [exportOpen, setExportOpen] = useState(false);
  const [rendering, setRendering] = useState(false);
  const [renderProgress, setRenderProgress] = useState<{ percent: number; stage: string } | null>(
    null
  );
  const [uploading, setUploading] = useState(false);
  const [mcpCopied, setMcpCopied] = useState(false);

  const videoInputRef = useRef<HTMLInputElement | null>(null);
  const persistTimerRef = useRef<number | null>(null);

  // Sync hardware capabilities & active AI readiness
  const loadHwInfo = useCallback(async () => {
    try {
      const info = await api.editorGetHardwareInfo();
      setHwInfo(info);
    } catch {
      // non-fatal
    }
  }, []);

  useEffect(() => {
    void loadHwInfo();
  }, [loadHwInfo, localLlmStatus?.state, localLlmStatus?.active_model_name]);

  // Listen for live FFmpeg render progress
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    void api
      .onEvent<{ project_id: string; percent: number; stage: string }>(
        "pulse://editor-render-progress",
        (ev) => {
          setRenderProgress({ percent: ev.percent, stage: ev.stage });
        }
      )
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  // Ensure a default project exists on first open
  useEffect(() => {
    if (editorProjects.length === 0) {
      void api
        .editorCreateProject({
          name: "Premiere AI Cut (9:16)",
          description: "Hardware-accelerated multi-track AI editing workspace",
          aspectRatio: "9:16",
        })
        .then((p) => {
          setActiveProjectId(p.id);
          setProjectDraft(p);
          void refreshEditor();
        })
        .catch(() => {});
      return;
    }
    const target =
      editorProjects.find((p) => p.id === activeProjectId) ?? editorProjects[0];
    if (target) {
      setActiveProjectId(target.id);
      setProjectDraft(target);
    }
  }, [editorProjects, activeProjectId, refreshEditor]);

  const tl = projectDraft?.timeline ?? null;
  const totalDuration = Math.max(5, tl?.duration_secs ?? 15);
  const fps = tl?.fps || 30;

  // Debounced persist + Undo snapshot tracking
  const commitProjectChange = useCallback(
    (mutator: (p: VideoEditProject) => VideoEditProject, immediate = false) => {
      setProjectDraft((prev) => {
        if (!prev) return prev;
        setUndoStack((s) => [...s.slice(-29), prev]);
        setRedoStack([]);
        const next = mutator(prev);
        if (persistTimerRef.current) window.clearTimeout(persistTimerRef.current);
        const persist = () => {
          void api
            .editorUpdateProject(next)
            .then(() => refreshEditor())
            .catch(() => {});
        };
        if (immediate) {
          persist();
        } else {
          persistTimerRef.current = window.setTimeout(persist, 260);
        }
        return next;
      });
    },
    [refreshEditor]
  );

  const handleUndo = useCallback(() => {
    if (undoStack.length === 0 || !projectDraft) return;
    const prev = undoStack[undoStack.length - 1];
    setUndoStack((s) => s.slice(0, -1));
    setRedoStack((r) => [...r.slice(-29), projectDraft]);
    setProjectDraft(prev);
    void api.editorUpdateProject(prev).then(() => refreshEditor());
  }, [undoStack, projectDraft, refreshEditor]);

  const handleRedo = useCallback(() => {
    if (redoStack.length === 0 || !projectDraft) return;
    const next = redoStack[redoStack.length - 1];
    setRedoStack((r) => r.slice(0, -1));
    setUndoStack((u) => [...u.slice(-29), projectDraft]);
    setProjectDraft(next);
    void api.editorUpdateProject(next).then(() => refreshEditor());
  }, [redoStack, projectDraft, refreshEditor]);

  // Smooth rAF playhead advancement (supports J/K/L shuttle speeds + In/Out loop!)
  useEffect(() => {
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000) * playbackRate;
      last = now;
      setPlayhead((p) => {
        const loopStart = loopInOut && tl?.in_point_sec != null ? tl.in_point_sec : 0;
        const loopEnd =
          loopInOut && tl?.out_point_sec != null && tl.out_point_sec > loopStart
            ? tl.out_point_sec
            : totalDuration;
        const next = p + dt;
        if (playbackRate > 0 && next >= loopEnd) {
          if (loopInOut) return loopStart;
          setPlaying(false);
          return loopEnd;
        }
        if (playbackRate < 0 && next <= loopStart) {
          setPlaying(false);
          return loopStart;
        }
        return Math.max(0, next);
      });
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [playing, playbackRate, totalDuration, loopInOut, tl?.in_point_sec, tl?.out_point_sec]);

  // Active clips & overlays at playhead
  const activeClip = useMemo(() => {
    if (!tl) return null;
    // Prefer visible higher track (V2) if overlapping, else V1
    const candidates = tl.clips.filter(
      (c) => !c.disabled && playhead >= c.start_sec && playhead <= c.start_sec + c.duration_sec
    );
    if (candidates.length > 0) {
      candidates.sort((a, b) => (b.track ?? 0) - (a.track ?? 0));
      return candidates[0];
    }
    return tl.clips[0] ?? null;
  }, [tl, playhead]);

  const activeMotionGraphics = useMemo(() => {
    if (!tl) return [];
    const fxTrack = (tl.tracks ?? DEFAULT_TRACKS).find((t) => t.id === "FX1");
    if (fxTrack && !fxTrack.visible) return [];
    return tl.motion_graphics.filter(
      (m) => playhead >= m.start_sec && playhead <= m.start_sec + m.duration_sec
    );
  }, [tl, playhead]);

  const activeTexts = useMemo(() => {
    if (!tl) return [];
    const txtTrack = (tl.tracks ?? DEFAULT_TRACKS).find((t) => t.id === "T1");
    if (txtTrack && !txtTrack.visible) return [];
    return tl.text_elements.filter(
      (t) => playhead >= t.start_sec && playhead <= t.start_sec + t.duration_sec
    );
  }, [tl, playhead]);

  const effectiveColorGrade = useMemo(
    () =>
      mergeEffectiveColorGrade(
        tl?.global_color_grade,
        tl?.color_grade,
        activeClip?.color_tuning
      ),
    [tl?.global_color_grade, tl?.color_grade, activeClip?.color_tuning]
  );

  const runOps = useCallback(
    async (ops: Record<string, unknown>[], toastMsg?: string) => {
      if (!projectDraft) return;
      try {
        setUndoStack((s) => [...s.slice(-29), projectDraft]);
        setRedoStack([]);
        const updated = await api.editorApplyOperations(projectDraft.id, ops);
        setProjectDraft(updated);
        await refreshEditor();
        if (toastMsg) pushToast(toastMsg, "success");
      } catch (e) {
        pushToast(`Edit error: ${String(e)}`, "error");
      }
    },
    [projectDraft, refreshEditor, pushToast]
  );

  // Premiere Pro Keyboard Shortcuts (Space, J/K/L, V, C, S, I/O, M, Arrows, Ctrl+Z/Y/K/D, Del)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement)?.tagName?.toLowerCase();
      if (tag === "input" || tag === "textarea" || tag === "select") return;
      if (workspace === "skills" || workspace === "analyzer") return;

      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) handleRedo();
        else handleUndo();
        return;
      }
      if (mod && e.key.toLowerCase() === "y") {
        e.preventDefault();
        handleRedo();
        return;
      }
      if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        void runOps([{ op: "split_clip", at_sec: playhead }], `Split clip @ ${playhead.toFixed(2)}s`);
        return;
      }
      if (mod && e.key.toLowerCase() === "d" && selected?.kind === "clip") {
        e.preventDefault();
        void runOps([{ op: "duplicate_clip", id: selected.id }], "Duplicated clip");
        return;
      }
      if (e.code === "Space") {
        e.preventDefault();
        setPlaybackRate(1);
        setPlaying((p) => !p);
      } else if (e.key.toLowerCase() === "k") {
        setPlaying(false);
        setPlaybackRate(1);
      } else if (e.key.toLowerCase() === "l") {
        setPlaying(true);
        setPlaybackRate((r) => (r <= 0 ? 1 : Math.min(4, r * 2)));
      } else if (e.key.toLowerCase() === "j") {
        setPlaying(true);
        setPlaybackRate((r) => (r >= 0 ? -1 : Math.max(-4, r * 2)));
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        setPlaying(false);
        setPlayhead((p) => Math.min(totalDuration, p + (e.shiftKey ? 10 / fps : 1 / fps)));
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        setPlaying(false);
        setPlayhead((p) => Math.max(0, p - (e.shiftKey ? 10 / fps : 1 / fps)));
      } else if (e.key.toLowerCase() === "v") {
        setTool("select");
      } else if (e.key.toLowerCase() === "c") {
        setTool("razor");
      } else if (e.key.toLowerCase() === "s") {
        commitProjectChange(
          (p) => ({
            ...p,
            timeline: { ...p.timeline, snap_enabled: !(p.timeline.snap_enabled ?? true) },
          }),
          true
        );
      } else if (e.key.toLowerCase() === "i") {
        void runOps([{ op: "set_in_out", in_sec: playhead, out_sec: tl?.out_point_sec ?? null }]);
      } else if (e.key.toLowerCase() === "o") {
        void runOps([{ op: "set_in_out", in_sec: tl?.in_point_sec ?? 0, out_sec: playhead }]);
      } else if (e.key.toLowerCase() === "m") {
        void runOps([{ op: "add_marker", time_sec: playhead, label: `Marker ${playhead.toFixed(1)}s` }]);
      } else if ((e.key === "Delete" || e.key === "Backspace") && selected) {
        e.preventDefault();
        if (selected.kind === "clip" && e.shiftKey) {
          void runOps([{ op: "ripple_delete_clip", id: selected.id }], "Ripple-deleted clip");
        } else {
          void runOps([{ op: "delete_item", id: selected.id }], "Deleted selected element");
        }
        setSelected(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    workspace,
    handleUndo,
    handleRedo,
    runOps,
    playhead,
    selected,
    totalDuration,
    fps,
    commitProjectChange,
    tl?.in_point_sec,
    tl?.out_point_sec,
  ]);

  const handleUploadVideoFile = async (file: File | null | undefined) => {
    if (!file || !projectDraft) return;
    setUploading(true);
    try {
      const resp = await fetch("http://127.0.0.1:41937/vault/upload", {
        method: "POST",
        headers: {
          "Content-Type": file.type || "video/mp4",
          "x-file-name": encodeURIComponent(file.name),
        },
        body: file,
      });
      if (!resp.ok) throw new Error(`Upload HTTP ${resp.status}`);
      const uploaded = (await resp.json()) as { hash: string };
      await runOps(
        [{ op: "add_clip", path_or_hash: uploaded.hash, label: file.name, track: 0 }],
        `Imported "${file.name}" + extracted waveform peaks!`
      );
    } catch (e) {
      pushToast(`Import failed: ${String(e)}`, "error");
    } finally {
      setUploading(false);
    }
  };

  const handleSendAiPrompt = async (promptOverride?: string) => {
    if (!projectDraft) return;
    const text = (promptOverride ?? aiPrompt).trim();
    if (!text) return;
    if (!promptOverride) setAiPrompt("");
    setCoMessages((prev) => [
      ...prev,
      { id: `u-${Date.now()}`, role: "user", text },
    ]);
    setRunningAi(true);
    try {
      setUndoStack((s) => [...s.slice(-29), projectDraft]);
      const res = await api.editorAiPromptEdit(projectDraft.id, text, true);
      setProjectDraft(res.project);
      await refreshEditor();
      setCoMessages((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: "assistant",
          text: res.assistant_reply || res.summary,
          engine: res.engine_used,
          opsCount: res.operations_applied,
          notes: res.applied_notes,
        },
      ]);
      if (res.operations_applied > 0) {
        pushToast(`AI Co-Director applied ${res.operations_applied} edit(s)`, "success");
      }
    } catch (e) {
      setCoMessages((prev) => [
        ...prev,
        { id: `e-${Date.now()}`, role: "error", text: String(e) },
      ]);
    } finally {
      setRunningAi(false);
    }
  };

  const handleStartLocalAi = async () => {
    try {
      pushToast("Booting Local GPU AI model...", "info");
      const models = await api.listLocalLlmModels();
      const target = models.find((m) => m.downloaded && m.is_default) ?? models.find((m) => m.downloaded);
      if (target) {
        await api.startLocalLlmModel(target.id);
      } else {
        await api.restartLocalLlmModel();
      }
      await refreshLocalLlm();
      await loadHwInfo();
      pushToast("Local GPU AI is LIVE inside the Video Editor!", "success");
    } catch (e) {
      pushToast(`Could not start Local AI: ${String(e)}`, "error");
    }
  };

  const handleRemoveSilences = async () => {
    if (!projectDraft) return;
    setBusyMagic("silences");
    try {
      setUndoStack((s) => [...s.slice(-29), projectDraft]);
      const res = await api.editorRemoveSilences(projectDraft.id);
      setProjectDraft(res.project);
      await refreshEditor();
      pushToast(res.summary, "success");
    } catch (e) {
      pushToast(`Auto-cut silences failed: ${String(e)}`, "error");
    } finally {
      setBusyMagic(null);
    }
  };

  const handleDetectBeats = async () => {
    if (!projectDraft) return;
    setBusyMagic("beats");
    try {
      const res = await api.editorDetectBeats(
        projectDraft.id,
        selected?.kind === "clip" ? selected.id : null
      );
      setProjectDraft(res.project);
      await refreshEditor();
      pushToast(res.summary, "success");
    } catch (e) {
      pushToast(`Beat detection failed: ${String(e)}`, "error");
    } finally {
      setBusyMagic(null);
    }
  };

  const handleGenerateProxy = async (clipId: string) => {
    if (!projectDraft) return;
    setBusyMagic("proxy");
    try {
      const res = await api.editorGenerateProxy(projectDraft.id, clipId);
      setProjectDraft(res.project);
      await refreshEditor();
      pushToast(res.summary, "success");
    } catch (e) {
      pushToast(`Proxy generation failed: ${String(e)}`, "error");
    } finally {
      setBusyMagic(null);
    }
  };

  const handleAutoCaptionClip = async () => {
    if (!projectDraft) return;
    setBusyMagic("captions");
    try {
      setUndoStack((s) => [...s.slice(-29), projectDraft]);
      pushToast("Transcribing audio via local Whisper CPU & generating T1 captions...", "info");
      const res = await api.editorAutoCaptionClip(
        projectDraft.id,
        selected?.kind === "clip" ? selected.id : null
      );
      setProjectDraft(res.project);
      await refreshEditor();
      setLeftTab("transcript");
      pushToast(res.summary, "success");
    } catch (e) {
      pushToast(`Auto-captions failed: ${String(e)}`, "error");
    } finally {
      setBusyMagic(null);
    }
  };

  const handleStartExport = async (opts: EditorRenderOptions) => {
    if (!projectDraft) return;
    setRendering(true);
    setRenderProgress({ percent: 8, stage: "Launching hardware FFmpeg encoder..." });
    try {
      const res = await api.editorRenderProject(projectDraft.id, null, opts);
      await refreshEditor();
      setRenderProgress({ percent: 100, stage: `Done via ${res.encoder_used || "FFmpeg"}!` });
      pushToast(
        `Exported ${(res.file_size_bytes / 1_048_576).toFixed(1)} MB MP4 via ${res.encoder_used || "FFmpeg"}!`,
        "success"
      );
    } catch (e) {
      pushToast(`Render failed: ${String(e)}`, "error");
      setRenderProgress(null);
    } finally {
      setRendering(false);
    }
  };

  const handleSwitchWorkspace = (w: EditorWorkspace) => {
    setWorkspace(w);
    if (w === "editing") {
      setLeftTab("media");
      setRightTab("copilot");
    } else if (w === "color") {
      setLeftTab("effects");
      setRightTab("color");
    } else if (w === "text_cut") {
      setLeftTab("transcript");
      setRightTab("inspector");
    }
  };

  const copyAntigravityMcp = async () => {
    const snippet = JSON.stringify(
      {
        mcpServers: {
          "pulse-video-studio": {
            url: "http://127.0.0.1:41937/mcp",
            project_id: projectDraft?.id,
            tools: [
              "pulse_editor_get_project",
              "pulse_editor_edit_timeline",
              "pulse_editor_prompt_edit",
              "pulse_editor_magic_action",
              "pulse_editor_search_broll",
              "pulse_editor_import_broll",
              "pulse_editor_extract_style_skill",
              "pulse_editor_apply_style_skill",
              "pulse_editor_render_video",
            ],
          },
        },
      },
      null,
      2
    );
    await api.copyTextToClipboard(snippet);
    setMcpCopied(true);
    pushToast("Copied Antigravity MCP Video Studio config!", "success");
    window.setTimeout(() => setMcpCopied(false), 1800);
  };

  const updateColorGrade = (patch: Partial<EditorColorGrade>) => {
    commitProjectChange((p) => {
      const nextGrade: EditorColorGrade = {
        ...DEFAULT_COLOR_GRADE,
        ...(p.timeline.color_grade ?? {}),
        ...patch,
      };
      return {
        ...p,
        timeline: {
          ...p.timeline,
          global_color_grade: nextGrade.preset,
          color_grade: nextGrade,
        },
      };
    });
  };

  return (
    <div className="h-full flex flex-col overflow-hidden bg-[#05080f]">
      {/* Hidden File Picker */}
      <input
        ref={videoInputRef}
        type="file"
        accept="video/*"
        className="hidden"
        onChange={(e) => {
          void handleUploadVideoFile(e.target.files?.[0]);
          e.target.value = "";
        }}
      />

      {/* TOP PREMIERE-CLASS STUDIO BAR */}
      <div className="px-3 py-1.5 border-b border-cyan-500/20 bg-[#080d16] flex flex-wrap items-center justify-between gap-2 shrink-0">
        {/* Left: Workspace Mode Switcher + Project Selector */}
        <div className="flex items-center gap-2 flex-wrap">
          <div className="flex items-center gap-1.5 pr-1">
            <Film className="w-4 h-4 text-rose-400" />
            <span className="font-bold text-[12.5px] tracking-tight">Pulse NLE</span>
          </div>

          <div className="flex items-center rounded-xl border border-white/10 bg-[#04080f] p-0.5 text-[10.5px]">
            {(
              [
                ["editing", "Editing"],
                ["broll", "B-Roll Feed"],
                ["color", "Color & Scopes"],
                ["text_cut", "Text Cut"],
                ["skills", `Style Skills (${editorStyleSkills.length})`],
                ["analyzer", "Drop & Analyze"],
              ] as const
            ).map(([id, lbl]) => (
              <button
                key={id}
                type="button"
                onClick={() => handleSwitchWorkspace(id)}
                className="px-2.5 py-1 rounded-lg font-medium cursor-pointer transition-colors"
                style={{
                  backgroundColor: workspace === id ? "rgba(34,211,238,0.18)" : "transparent",
                  color: workspace === id ? "#ECFEFF" : "#94A3B8",
                }}
              >
                {lbl}
              </button>
            ))}
          </div>

          {/* Project Switcher */}
          <div className="flex items-center gap-1">
            <select
              value={projectDraft?.id ?? ""}
              onChange={(e) => setActiveProjectId(e.target.value)}
              className="px-2 py-1 rounded-lg border border-white/12 bg-[#04080f] text-[10.5px] font-medium max-w-[170px] outline-none"
            >
              {editorProjects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
            <button
              type="button"
              onClick={async () => {
                const p = await api.editorCreateProject({
                  name: `Cut #${editorProjects.length + 1}`,
                  aspectRatio: tl?.aspect_ratio ?? "9:16",
                });
                await refreshEditor();
                setActiveProjectId(p.id);
              }}
              className="px-2 py-1 rounded-lg border border-white/12 hover:bg-white/5 text-[10.5px] flex items-center gap-0.5 cursor-pointer"
              title="New Sequence / Project"
            >
              <Plus className="w-3 h-3" />
            </button>
          </div>
        </div>

        {/* Right: Hardware Badge + AI Live Pill + Antigravity MCP + Export Studio */}
        <div className="flex items-center gap-1.5">
          {hwInfo && (
            <span
              className="hidden xl:inline-flex items-center gap-1 px-2 py-1 rounded-lg border border-emerald-400/25 bg-emerald-500/8 text-[10px] font-mono text-emerald-300"
              title={`Detected encoders: ${hwInfo.available_encoders.join(", ")}`}
            >
              <Cpu className="w-3 h-3" />
              {hwInfo.hw_encoder.replace("h264_", "").toUpperCase()}
            </span>
          )}

          <button
            type="button"
            onClick={() => void copyAntigravityMcp()}
            className="px-2.5 py-1 rounded-lg border border-cyan-400/35 bg-cyan-500/10 hover:bg-cyan-500/20 text-cyan-200 text-[10.5px] font-mono flex items-center gap-1 cursor-pointer"
            title="Copy Antigravity MCP connection config (87 live tools)"
          >
            {mcpCopied ? <Copy className="w-3 h-3 text-emerald-300" /> : <Sparkles className="w-3 h-3" />}
            <span>{mcpCopied ? "Copied!" : "MCP :41937"}</span>
          </button>

          <button
            type="button"
            onClick={() => setExportOpen(true)}
            className="px-3 py-1 rounded-lg holo-cta text-[11px] font-semibold flex items-center gap-1 cursor-pointer"
          >
            <Download className="w-3.5 h-3.5" />
            Export MP4
          </button>
        </div>
      </div>

      {/* BODY: B-Roll Feed OR Style Skills OR Drop Analyzer OR Full Premiere Pro NLE Workspace */}
      {workspace === "broll" ? (
        <div className="flex-1 min-h-0">
          <BrollFinderPanel
            activeProjectId={projectDraft?.id ?? null}
            playhead={playhead}
            onImportedToTimeline={(updated) => {
              setProjectDraft(updated);
              void refreshEditor();
              handleSwitchWorkspace("editing");
            }}
          />
        </div>
      ) : workspace === "skills" ? (
        <div className="flex-1 min-h-0">
          <StyleSkillStudioPanel
            activeProjectId={projectDraft?.id ?? null}
            onSkillApplied={() => handleSwitchWorkspace("editing")}
          />
        </div>
      ) : workspace === "analyzer" ? (
        <div className="flex-1 min-h-0">
          <VideoDropAnalyzerPanel
            activeProjectId={projectDraft?.id ?? null}
            onSentToTimeline={(pid) => {
              setActiveProjectId(pid);
              handleSwitchWorkspace("text_cut");
            }}
            onExtractStyleFromAnalysis={async (assetHash, filename) => {
              try {
                pushToast(`Cloning Reference Style Skill from ${filename}...`, "info");
                await api.editorExtractStyleSkill({
                  pathOrHash: assetHash,
                  name: `${filename.replace(/\.[^.]+$/, "")} Style`,
                  allowCloud: true,
                });
                await refreshEditor();
                setWorkspace("skills");
                pushToast("Saved Style Skill Preset with live preview!", "success");
              } catch (e) {
                pushToast(`Style extraction failed: ${String(e)}`, "error");
              }
            }}
          />
        </div>
      ) : (
        projectDraft &&
        tl && (
          <div className="flex-1 min-h-0 flex flex-col overflow-hidden">
            {/* UPPER 3-COLUMN STUDIO DECK (Media/FX/Text | WebGL2 Monitor + Transport + VU | AI/Inspector/Lumetri/Curves) */}
            <div className="flex-1 min-h-0 flex overflow-hidden">
              <LeftStudioDock
                tab={leftTab}
                onTabChange={setLeftTab}
                timeline={tl}
                styleSkills={editorStyleSkills}
                busyMagic={busyMagic}
                onImportClick={() => videoInputRef.current?.click()}
                onSelectClip={(cid, start) => {
                  setSelected({ kind: "clip", id: cid });
                  setPlayhead(start);
                }}
                onGenerateProxy={(cid) => void handleGenerateProxy(cid)}
                onExtractWaveform={async (cid) => {
                  try {
                    const updated = await api.editorExtractWaveform(projectDraft.id, cid);
                    setProjectDraft(updated);
                    pushToast("Extracted clip audio waveform peaks!", "success");
                  } catch (e) {
                    pushToast(String(e), "error");
                  }
                }}
                onApplyLutPreset={(presetId) => updateColorGrade({ preset: presetId })}
                onAddMotionPreset={(kind, title, subtitle) =>
                  void runOps(
                    [{ op: "add_motion_graphic", kind, title, subtitle, start_sec: playhead, duration_sec: 3.5 }],
                    `Added ${title}`
                  )
                }
                onAddSfxPreset={(sfx) =>
                  void runOps([{ op: "add_sfx", sfx_preset: sfx, start_sec: playhead }], `Added SFX: ${sfx}`)
                }
                onApplyTransition={(tr) => {
                  const targetClipId =
                    selected?.kind === "clip" ? selected.id : tl.clips[0]?.id;
                  if (!targetClipId) return;
                  void runOps(
                    [{ op: "update_clip", id: targetClipId, transition_in: tr }],
                    `Applied '${tr}' transition`
                  );
                }}
                onApplyStyleSkill={async (sid) => {
                  try {
                    const updated = await api.editorApplyStyleSkill(projectDraft.id, sid);
                    setProjectDraft(updated);
                    await refreshEditor();
                    pushToast("Applied Reference Style Skill to timeline!", "success");
                  } catch (e) {
                    pushToast(String(e), "error");
                  }
                }}
                onSeek={(sec) => {
                  setPlaying(false);
                  setPlayhead(sec);
                }}
                onDeleteTranscriptSegment={async (cid, s, e) => {
                  try {
                    setUndoStack((u) => [...u.slice(-29), projectDraft]);
                    const res = await api.editorDeleteTranscriptRange(projectDraft.id, cid, s, e);
                    setProjectDraft(res.project);
                    await refreshEditor();
                    pushToast(res.summary, "success");
                  } catch (err) {
                    pushToast(String(err), "error");
                  }
                }}
                onRemoveSilences={() => void handleRemoveSilences()}
                onDetectBeats={() => void handleDetectBeats()}
                onAutoCaptionClip={() => void handleAutoCaptionClip()}
                onOpenBrollFinder={() => setWorkspace("broll")}
                onOpenAnalyzer={() => setWorkspace("analyzer")}
              />

              {/* CENTER: PROGRAM MONITOR + MONITOR HUD + STEREO VU METER + JKL TRANSPORT */}
              <div className="flex-1 min-w-0 flex flex-col bg-[#03060c]">
                {/* Monitor Top Controls */}
                <div className="px-3 py-1 border-b border-white/8 bg-[#070c15] flex flex-wrap items-center justify-between gap-2 text-[10px]">
                  <div className="flex items-center gap-1">
                    {(["9:16", "16:9", "1:1", "4:5"] as const).map((ar) => (
                      <button
                        key={ar}
                        type="button"
                        onClick={() =>
                          void runOps([{ op: "set_aspect_ratio", aspect_ratio: ar }])
                        }
                        className="px-1.5 py-0.5 rounded font-mono cursor-pointer transition-colors"
                        style={{
                          backgroundColor: tl.aspect_ratio === ar ? "rgba(34,211,238,0.22)" : "transparent",
                          color: tl.aspect_ratio === ar ? "#67E8F9" : "#64748B",
                        }}
                      >
                        {ar}
                      </button>
                    ))}
                  </div>

                  {/* Pro Monitor Overlays: Before/After Wipe, Safe Zones, TikTok Mask, Proxy Toggle */}
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => setSplitCompare((v) => !v)}
                      className={`px-2 py-0.5 rounded font-mono flex items-center gap-1 cursor-pointer border ${
                        splitCompare
                          ? "border-cyan-400/60 bg-cyan-500/20 text-cyan-200"
                          : "border-white/10 text-slate-400 hover:text-slate-200"
                      }`}
                      title="Toggle Before/After Color Grade Split-Screen Wipe"
                    >
                      <Columns2 className="w-3 h-3" /> Compare
                    </button>
                    <button
                      type="button"
                      onClick={() => setShowSafeZones((v) => !v)}
                      className={`px-2 py-0.5 rounded font-mono flex items-center gap-1 cursor-pointer border ${
                        showSafeZones
                          ? "border-amber-400/60 bg-amber-500/18 text-amber-200"
                          : "border-white/10 text-slate-400 hover:text-slate-200"
                      }`}
                      title="Toggle Title/Action Safe Guides"
                    >
                      <Grid2x2 className="w-3 h-3" /> Safe
                    </button>
                    {tl.aspect_ratio === "9:16" && (
                      <button
                        type="button"
                        onClick={() => setShowSocialMask((v) => !v)}
                        className={`px-2 py-0.5 rounded font-mono flex items-center gap-1 cursor-pointer border ${
                          showSocialMask
                            ? "border-rose-400/60 bg-rose-500/18 text-rose-200"
                            : "border-white/10 text-slate-400 hover:text-slate-200"
                        }`}
                        title="Toggle TikTok / Reels / Shorts UI Overlay Safe Mask"
                      >
                        <Smartphone className="w-3 h-3" /> UI Mask
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => setUseProxy((v) => !v)}
                      className={`px-2 py-0.5 rounded font-mono flex items-center gap-1 cursor-pointer border ${
                        useProxy
                          ? "border-emerald-400/50 bg-emerald-500/14 text-emerald-200"
                          : "border-white/10 text-slate-400"
                      }`}
                      title="Use 720p editing proxy when available for zero-stutter 4K scrubbing"
                    >
                      <Zap className="w-2.5 h-2.5" /> Proxy
                    </button>
                  </div>
                </div>

                {/* Monitor + Live Stereo VU Meter */}
                <div className="flex-1 min-h-0 flex items-stretch overflow-hidden">
                  <WebGlMonitor
                    aspectRatio={tl.aspect_ratio}
                    activeClip={activeClip}
                    activeMotionGraphics={activeMotionGraphics}
                    activeTexts={activeTexts}
                    colorGrade={effectiveColorGrade}
                    playhead={playhead}
                    playing={playing}
                    playbackRate={playbackRate}
                    totalDuration={totalDuration}
                    useProxy={useProxy}
                    showSafeZones={showSafeZones}
                    showSocialMask={showSocialMask}
                    splitCompare={splitCompare}
                    splitPosPct={splitPosPct}
                    onSplitPosChange={setSplitPosPct}
                    selectedId={selected?.id ?? null}
                    onSelectOverlay={(kind, id) => {
                      setSelected({ kind, id });
                      setRightTab("inspector");
                    }}
                    onDragOverlay={(kind, id, xPct, yPct) => {
                      commitProjectChange((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          motion_graphics:
                            kind === "motion"
                              ? p.timeline.motion_graphics.map((m) =>
                                  m.id === id ? { ...m, x_pct: xPct, y_pct: yPct } : m
                                )
                              : p.timeline.motion_graphics,
                          text_elements:
                            kind === "text"
                              ? p.timeline.text_elements.map((t) =>
                                  t.id === id ? { ...t, x_pct: xPct, y_pct: yPct } : t
                                )
                              : p.timeline.text_elements,
                        },
                      }));
                    }}
                    onUploadFile={(f) => void handleUploadVideoFile(f)}
                    onPickVideoClick={() => videoInputRef.current?.click()}
                    onFrameSample={rightTab === "color" ? setScopesSample : undefined}
                    onVuLevel={(l, r) => setVuLevels([l, r])}
                  />

                  {/* Vertical Broadcast Stereo VU / LUFS Meter */}
                  <div className="w-7 shrink-0 border-l border-white/8 bg-[#050911] py-2 px-1 flex flex-col items-center justify-between">
                    <span className="text-[7.5px] font-mono text-slate-500">dB</span>
                    <div className="flex-1 w-full flex items-end justify-center gap-0.5 py-1">
                      {[vuLevels[0], vuLevels[1]].map((lvl, idx) => (
                        <div
                          key={idx}
                          className="w-1.5 h-full rounded-full bg-slate-900 overflow-hidden flex flex-col justify-end"
                        >
                          <div
                            className="w-full rounded-full transition-all duration-75"
                            style={{
                              height: `${Math.round(lvl * 100)}%`,
                              background:
                                lvl > 0.85
                                  ? "linear-gradient(to top, #10B981, #FBBF24, #F43F5E)"
                                  : "linear-gradient(to top, #10B981, #22D3EE)",
                            }}
                          />
                        </div>
                      ))}
                    </div>
                    <span className="text-[7.5px] font-mono text-emerald-400">L R</span>
                  </div>
                </div>

                {/* Pro Transport Bar (J-K-L Shuttle · Frame Step · SMPTE · In/Out Loop) */}
                <div className="px-3 py-1.5 border-t border-white/8 bg-[#070c15] flex items-center justify-between gap-2">
                  <div className="flex items-center gap-1 text-[10.5px] font-mono text-cyan-300">
                    <span>{formatSmpte(playhead, fps)}</span>
                    <span className="text-slate-600">/</span>
                    <span className="text-slate-400">{formatSmpte(totalDuration, fps)}</span>
                    {playbackRate !== 1 && (
                      <span className="px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-300 text-[9px]">
                        {playbackRate}x
                      </span>
                    )}
                  </div>

                  {/* Center Transport Buttons */}
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => {
                        setPlaying(false);
                        setPlayhead(0);
                      }}
                      className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer text-slate-300"
                      title="Jump to Start"
                    >
                      <SkipBack className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPlaying(false);
                        setPlayhead((p) => Math.max(0, p - 1 / fps));
                      }}
                      className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer text-slate-300"
                      title="Step Back 1 Frame (←)"
                    >
                      <ChevronLeft className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPlaybackRate(1);
                        setPlaying((p) => !p);
                      }}
                      className="w-8 h-8 rounded-full holo-cta flex items-center justify-center cursor-pointer"
                      title="Play / Pause (Space · J/K/L Shuttle)"
                    >
                      {playing ? <Pause className="w-4 h-4" /> : <Play className="w-4 h-4 ml-0.5" />}
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPlaying(false);
                        setPlayhead((p) => Math.min(totalDuration, p + 1 / fps));
                      }}
                      className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer text-slate-300"
                      title="Step Forward 1 Frame (→)"
                    >
                      <ChevronRight className="w-3.5 h-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setLoopInOut((l) => !l)}
                      className={`p-1.5 rounded-lg cursor-pointer border ${
                        loopInOut
                          ? "border-cyan-400/50 bg-cyan-500/20 text-cyan-300"
                          : "border-transparent text-slate-400 hover:bg-white/10"
                      }`}
                      title="Loop In/Out Work Area (I / O)"
                    >
                      <RotateCcw className="w-3.5 h-3.5" />
                    </button>
                  </div>

                  {/* Right In/Out Quick Buttons */}
                  <div className="flex items-center gap-1 text-[9.5px] font-mono">
                    <button
                      type="button"
                      onClick={() =>
                        void runOps([
                          { op: "set_in_out", in_sec: playhead, out_sec: tl.out_point_sec ?? null },
                        ])
                      }
                      className="px-1.5 py-0.5 rounded border border-white/10 hover:bg-white/10 text-slate-300 cursor-pointer"
                      title="Mark In (I)"
                    >
                      {"{"} In
                    </button>
                    <button
                      type="button"
                      onClick={() =>
                        void runOps([
                          { op: "set_in_out", in_sec: tl.in_point_sec ?? 0, out_sec: playhead },
                        ])
                      }
                      className="px-1.5 py-0.5 rounded border border-white/10 hover:bg-white/10 text-slate-300 cursor-pointer"
                      title="Mark Out (O)"
                    >
                      Out {"}"}
                    </button>
                    {uploading && (
                      <span className="text-cyan-300 animate-pulse ml-1">Uploading...</span>
                    )}
                  </div>
                </div>
              </div>

              {/* RIGHT DOCK: AI CO-DIRECTOR · EFFECT CONTROLS · LUMETRI COLOR · KEYFRAMES */}
              <RightStudioDock
                tab={rightTab}
                onTabChange={setRightTab}
                project={projectDraft}
                selected={selected}
                playhead={playhead}
                colorGrade={effectiveColorGrade}
                scopesSample={scopesSample}
                hwInfo={hwInfo}
                messages={coMessages}
                aiPrompt={aiPrompt}
                runningAi={runningAi}
                canUndo={undoStack.length > 0}
                onAiPromptChange={setAiPrompt}
                onSendAiPrompt={(override) => void handleSendAiPrompt(override)}
                onStartLocalAi={() => void handleStartLocalAi()}
                onUndo={handleUndo}
                onUpdateProjectLocal={commitProjectChange}
                onUpdateColorGrade={updateColorGrade}
                onResetColorGrade={() => updateColorGrade({ ...DEFAULT_COLOR_GRADE })}
                onAddKeyframeAtPlayhead={(clipId, property, value, easing) => {
                  const clip = tl.clips.find((c) => c.id === clipId);
                  if (!clip) return;
                  const localT = Math.max(0, Math.min(clip.duration_sec, playhead - clip.start_sec));
                  void runOps(
                    [{ op: "add_keyframe", clip_id: clipId, property, time_sec: localT, value, easing }],
                    `Added ${property} keyframe @ ${localT.toFixed(2)}s`
                  );
                }}
                onDeleteKeyframe={(_clipId, kfId) =>
                  void runOps([{ op: "delete_keyframe", keyframe_id: kfId }])
                }
                onDeleteSelected={(ripple) => {
                  if (!selected) return;
                  if (selected.kind === "clip" && ripple) {
                    void runOps([{ op: "ripple_delete_clip", id: selected.id }], "Ripple-deleted clip");
                  } else {
                    void runOps([{ op: "delete_item", id: selected.id }], "Deleted element");
                  }
                  setSelected(null);
                }}
              />
            </div>

            {/* BOTTOM PREMIERE-PRO INTERACTIVE MULTI-TRACK TIMELINE */}
            <ProTimeline
              timeline={tl}
              playhead={playhead}
              selected={selected}
              tool={tool}
              canUndo={undoStack.length > 0}
              canRedo={redoStack.length > 0}
              busyMagic={busyMagic}
              onToolChange={setTool}
              onSeek={(s) => {
                setPlaying(false);
                setPlayhead(s);
              }}
              onSelect={(sel) => {
                setSelected(sel);
                if (sel && rightTab === "copilot") {
                  // Keep user's chosen dock or allow smooth inspection
                }
              }}
              onUndo={handleUndo}
              onRedo={handleRedo}
              onToggleSnap={() =>
                commitProjectChange(
                  (p) => ({
                    ...p,
                    timeline: { ...p.timeline, snap_enabled: !(p.timeline.snap_enabled ?? true) },
                  }),
                  true
                )
              }
              onSplitAt={(sec, clipId) =>
                void runOps(
                  [{ op: "split_clip", at_sec: sec, ...(clipId ? { id: clipId } : {}) }],
                  `Split clip @ ${sec.toFixed(2)}s`
                )
              }
              onDuplicateSelected={() => {
                if (selected?.kind === "clip") {
                  void runOps([{ op: "duplicate_clip", id: selected.id }], "Duplicated clip");
                }
              }}
              onDeleteSelected={(ripple) => {
                if (!selected) return;
                if (selected.kind === "clip" && ripple) {
                  void runOps([{ op: "ripple_delete_clip", id: selected.id }], "Ripple-deleted clip");
                } else {
                  void runOps([{ op: "delete_item", id: selected.id }], "Deleted element");
                }
                setSelected(null);
              }}
              onAddMarkerAtPlayhead={() =>
                void runOps([
                  { op: "add_marker", time_sec: playhead, label: `Marker ${playhead.toFixed(1)}s` },
                ])
              }
              onAddQuickText={() =>
                void runOps(
                  [
                    {
                      op: "add_text",
                      text: "STOP SCROLLING",
                      role: "hook",
                      start_sec: playhead,
                      duration_sec: 2.8,
                      animation: "word_pop",
                    },
                  ],
                  "Added Kinetic Text"
                )
              }
              onAddQuickMotion={() =>
                void runOps(
                  [
                    {
                      op: "add_motion_graphic",
                      kind: "lower_third",
                      title: "PULSE STUDIO",
                      subtitle: "AI Directed Edit",
                      start_sec: playhead,
                      duration_sec: 3.5,
                    },
                  ],
                  "Added Motion Graphic"
                )
              }
              onRemoveSilences={() => void handleRemoveSilences()}
              onDetectBeats={() => void handleDetectBeats()}
              onMoveItem={(kind, id, newStartSec) => {
                if (kind === "clip") {
                  void runOps([{ op: "move_clip", id, start_sec: newStartSec }]);
                } else if (kind === "text") {
                  void runOps([{ op: "update_text", id, start_sec: newStartSec }]);
                } else if (kind === "motion") {
                  void runOps([{ op: "update_motion_graphic", id, start_sec: newStartSec }]);
                } else {
                  commitProjectChange(
                    (p) => ({
                      ...p,
                      timeline: {
                        ...p.timeline,
                        audio_items: p.timeline.audio_items.map((a) =>
                          a.id === id ? { ...a, start_sec: newStartSec } : a
                        ),
                      },
                    }),
                    true
                  );
                }
              }}
              onTrimClip={(clipId, _edge, newStartSec, newInSec, newDurationSec) => {
                void runOps([
                  {
                    op: "trim_clip",
                    id: clipId,
                    start_sec: newStartSec,
                    in_sec: newInSec,
                    duration_sec: newDurationSec,
                  },
                ]);
              }}
              onToggleTrack={(trackId, patch: Partial<EditorTrackMeta>) => {
                commitProjectChange(
                  (p) => ({
                    ...p,
                    timeline: {
                      ...p.timeline,
                      tracks: (p.timeline.tracks ?? DEFAULT_TRACKS).map((t) =>
                        t.id === trackId ? { ...t, ...patch } : t
                      ),
                    },
                  }),
                  true
                );
              }}
            />
          </div>
        )
      )}

      {/* Hardware Export Studio Modal */}
      <ExportStudioModal
        open={exportOpen}
        onClose={() => setExportOpen(false)}
        hwInfo={hwInfo}
        projectName={projectDraft?.name ?? "Pulse Edit"}
        rendering={rendering}
        renderProgress={renderProgress}
        lastRenderPath={projectDraft?.last_render_path ?? null}
        onStartExport={(opts) => void handleStartExport(opts)}
      />
    </div>
  );
};

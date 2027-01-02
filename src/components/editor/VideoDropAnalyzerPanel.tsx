import React, { useEffect, useRef, useState } from "react";
import {
  Copy,
  FileVideo,
  Film,
  Flame,
  Layers,
  Sparkles,
  Upload,
  Volume2,
  Wand2,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { VideoAnalysisResult } from "../../types";

interface Props {
  activeProjectId: string | null;
  onSentToTimeline: (projectId: string) => void;
  onExtractStyleFromAnalysis: (assetHash: string, filename: string) => void;
}

export const VideoDropAnalyzerPanel: React.FC<Props> = ({
  activeProjectId,
  onSentToTimeline,
  onExtractStyleFromAnalysis,
}) => {
  const { refreshEditor, pushToast } = usePulse();
  const fileRef = useRef<HTMLInputElement | null>(null);

  const [analyses, setAnalyses] = useState<VideoAnalysisResult[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [creativeGoal, setCreativeGoal] = useState("");
  const [analyzing, setAnalyzing] = useState(false);
  const [progress, setProgress] = useState<{ stage: string; percent: number; detail: string } | null>(
    null
  );

  const loadAnalyses = async () => {
    try {
      const list = await api.listVideoAnalyses(25);
      setAnalyses(list);
      if (!selectedId && list.length > 0) {
        setSelectedId(list[0].id);
      }
    } catch (e) {
      console.error("Failed loading video analyses", e);
    }
  };

  useEffect(() => {
    void loadAnalyses();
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

  const handleDropOrPick = async (file: File | null | undefined) => {
    if (!file) return;
    if (!file.type.startsWith("video/") && !/\.(mp4|mov|mkv|webm|avi|m4v)$/i.test(file.name)) {
      pushToast("Drop a video file (.mp4, .mov, .mkv, .webm)", "warning");
      return;
    }
    setAnalyzing(true);
    setProgress({ stage: "upload", percent: 8, detail: `Uploading ${file.name} to local Vault...` });
    try {
      const resp = await fetch("http://127.0.0.1:41937/vault/upload", {
        method: "POST",
        headers: {
          "Content-Type": file.type || "video/mp4",
          "x-file-name": encodeURIComponent(file.name),
        },
        body: file,
      });
      if (!resp.ok) {
        throw new Error(`Upload failed (${resp.status})`);
      }
      const uploaded = (await resp.json()) as { hash: string };
      const res = await api.editorAnalyzeDroppedVideo(
        uploaded.hash,
        creativeGoal.trim() || null,
        true
      );
      await loadAnalyses();
      setSelectedId(res.id);
      pushToast(`Analyzed "${res.file_name}" & synced to DARWIN 3D Brain!`, "success");
    } catch (e) {
      pushToast(`Video analysis failed: ${String(e)}`, "error");
    } finally {
      setAnalyzing(false);
      setProgress(null);
    }
  };

  const selected = analyses.find((a) => a.id === selectedId) ?? analyses[0] ?? null;

  const handleSendToTimeline = async (item: VideoAnalysisResult) => {
    try {
      let targetPid = activeProjectId;
      if (!targetPid) {
        const created = await api.editorCreateProject({
          name: item.file_name.replace(/\.[^.]+$/, ""),
          description: item.ai_summary,
          aspectRatio: item.aspect_ratio,
          sourcePathOrHash: item.asset_hash,
        });
        targetPid = created.id;
      } else {
        await api.editorApplyOperations(targetPid, [
          { op: "add_clip", path_or_hash: item.asset_hash, label: item.file_name },
        ]);
      }
      await api.editorApplyAnalysisCaptions(targetPid, item.id);
      await refreshEditor();
      pushToast("Imported video + timed captions & scene cut markers onto Timeline!", "success");
      onSentToTimeline(targetPid);
    } catch (e) {
      pushToast(`Send to timeline failed: ${String(e)}`, "error");
    }
  };

  return (
    <div className="h-full overflow-y-auto p-4 space-y-4">
      {/* Full-Width Drag & Drop Zone */}
      <div
        onDragOver={(e) => {
          e.preventDefault();
          setDragOver(true);
        }}
        onDragLeave={() => setDragOver(false)}
        onDrop={(e) => {
          e.preventDefault();
          setDragOver(false);
          void handleDropOrPick(e.dataTransfer.files?.[0]);
        }}
        className="rounded-2xl border-2 border-dashed p-5 transition-all"
        style={{
          backgroundColor: dragOver ? "rgba(34, 211, 238, 0.14)" : "var(--bg-surface)",
          borderColor: dragOver ? "rgba(34, 211, 238, 0.8)" : "rgba(34, 211, 238, 0.3)",
        }}
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="space-y-1">
            <div className="font-bold text-[14px] flex items-center gap-2">
              <FileVideo className="w-4 h-4 text-cyan-400" />
              <span>Drag &amp; Drop Deep Video Analyzer (Sight + Sound + Cuts)</span>
            </div>
            <p className="text-[11.5px]" style={{ color: "var(--text-muted)" }}>
              Drop any `.mp4`, `.mov`, `.mkv`, or `.webm` clip here to inspect FFmpeg scene cuts, 9-frame contact sheet, dominant color palette, audio LUFS &amp; Hook Energy, Whisper transcript, and AI visual breakdown — then send directly to Timeline or clone its Style Skill!
            </p>
          </div>
          <div className="flex items-center gap-2">
            <input
              ref={fileRef}
              type="file"
              accept="video/*"
              className="hidden"
              onChange={(e) => {
                void handleDropOrPick(e.target.files?.[0]);
                e.target.value = "";
              }}
            />
            <button
              type="button"
              disabled={analyzing}
              onClick={() => fileRef.current?.click()}
              className="px-3.5 py-2 rounded-xl text-[11.5px] font-semibold text-slate-950 bg-cyan-400 hover:brightness-110 disabled:opacity-50 flex items-center gap-1.5 cursor-pointer"
            >
              <Upload className="w-3.5 h-3.5" />
              {analyzing ? "Analyzing Video..." : "Drop or Choose Video"}
            </button>
          </div>
        </div>

        <input
          value={creativeGoal}
          onChange={(e) => setCreativeGoal(e.target.value)}
          placeholder="Optional analysis focus (e.g. 'Analyze hook retention, pacing rhythm & visual storytelling')..."
          className="mt-3 w-full px-3 py-1.5 rounded-xl border text-[11.5px] outline-none focus:border-cyan-400/50"
          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
        />

        {progress && (
          <div className="mt-3 space-y-1">
            <div className="flex justify-between text-[10.5px] font-mono text-cyan-300">
              <span>{progress.detail}</span>
              <span>{progress.percent}%</span>
            </div>
            <div className="h-1.5 rounded-full bg-slate-800 overflow-hidden">
              <div
                className="h-full bg-gradient-to-r from-cyan-400 to-emerald-400 transition-all duration-200"
                style={{ width: `${Math.max(5, progress.percent)}%` }}
              />
            </div>
          </div>
        )}
      </div>

      {/* Results Split View */}
      {analyses.length > 0 && selected && (
        <div className="grid grid-cols-1 lg:grid-cols-12 gap-4">
          {/* History List */}
          <div className="lg:col-span-4 space-y-1.5">
            <div className="text-[10.5px] font-semibold uppercase tracking-wider px-1" style={{ color: "var(--text-muted)" }}>
              Analyzed Videos ({analyses.length})
            </div>
            <div className="space-y-1.5 max-h-[520px] overflow-y-auto pr-1">
              {analyses.map((a) => {
                const act = a.id === selected.id;
                return (
                  <button
                    key={a.id}
                    type="button"
                    onClick={() => setSelectedId(a.id)}
                    className="w-full text-left p-2.5 rounded-xl border transition-all cursor-pointer"
                    style={{
                      backgroundColor: act ? "rgba(34, 211, 238, 0.14)" : "var(--bg-surface)",
                      borderColor: act ? "rgba(34, 211, 238, 0.55)" : "var(--border-subtle)",
                    }}
                  >
                    <div className="font-semibold text-[12px] truncate">{a.file_name}</div>
                    <div className="flex items-center justify-between text-[10px] font-mono mt-0.5 text-slate-400">
                      <span>
                        {a.aspect_ratio} · {a.duration_secs.toFixed(1)}s · {(a.scene_cut_timestamps ?? []).length} cuts
                      </span>
                      <span className="text-emerald-300">Hook {Math.round(a.hook_score)}/100</span>
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Selected Video Forensic Detail */}
          <div
            className="lg:col-span-8 rounded-2xl border p-4 space-y-4"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="font-bold text-[15px]">{selected.file_name}</h2>
                <div className="text-[10.5px] font-mono text-cyan-300">
                  {selected.width}×{selected.height} ({selected.aspect_ratio}) · {selected.fps.toFixed(1)} fps · {selected.duration_secs.toFixed(2)}s · {(selected.scene_cut_timestamps ?? []).length} scene cuts
                </div>
              </div>
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void handleSendToTimeline(selected)}
                  className="px-3 py-1.5 rounded-xl bg-cyan-400 text-slate-950 font-semibold text-[11px] flex items-center gap-1 cursor-pointer hover:brightness-110"
                >
                  <Film className="w-3.5 h-3.5" />
                  Send to Timeline + Captions
                </button>
                <button
                  type="button"
                  onClick={() => onExtractStyleFromAnalysis(selected.asset_hash, selected.file_name)}
                  className="px-3 py-1.5 rounded-xl bg-rose-500/20 text-rose-200 border border-rose-500/40 font-semibold text-[11px] flex items-center gap-1 cursor-pointer hover:bg-rose-500/30"
                >
                  <Wand2 className="w-3.5 h-3.5" />
                  Clone into Style Skill
                </button>
              </div>
            </div>

            {/* Live Video Preview + 3x3 Contact Sheet */}
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              <div className="rounded-xl overflow-hidden bg-black border border-white/10 aspect-video">
                <video
                  key={selected.asset_hash}
                  src={`http://127.0.0.1:41937/vault/blob/${selected.asset_hash}`}
                  controls
                  playsInline
                  className="w-full h-full object-contain"
                />
              </div>
              {selected.contact_sheet_url ? (
                <div className="rounded-xl overflow-hidden bg-black border border-white/10 aspect-video">
                  <img
                    src={selected.contact_sheet_url}
                    alt="3x3 Keyframe Contact Sheet"
                    className="w-full h-full object-contain"
                  />
                </div>
              ) : (
                <div className="rounded-xl border border-dashed border-white/10 flex items-center justify-center text-[11px] text-slate-500">
                  Contact sheet ready after FFmpeg extraction
                </div>
              )}
            </div>

            {/* Telemetry Bar */}
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
              <div className="p-2.5 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] text-slate-400 flex items-center gap-1">
                  <Flame className="w-3 h-3 text-amber-400" /> Hook Energy
                </div>
                <div className="font-mono font-bold text-[15px] text-emerald-300">
                  {Math.round(selected.hook_score)} / 100
                </div>
              </div>
              <div className="p-2.5 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] text-slate-400 flex items-center gap-1">
                  <Volume2 className="w-3 h-3 text-cyan-400" /> Loudness
                </div>
                <div className="font-mono font-bold text-[15px]">
                  {selected.audio.mean_volume_db != null
                    ? `${selected.audio.mean_volume_db.toFixed(1)} dB`
                    : "N/A"}
                </div>
              </div>
              <div className="p-2.5 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] text-slate-400 flex items-center gap-1">
                  <Layers className="w-3 h-3 text-rose-400" /> Scene Cuts
                </div>
                <div className="font-mono font-bold text-[15px]">
                  {(selected.scene_cut_timestamps ?? []).length}
                </div>
              </div>
              <div className="p-2.5 rounded-xl border" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10px] text-slate-400 mb-1">Color DNA</div>
                <div className="flex items-center gap-1">
                  {selected.palette_hex.slice(0, 5).map((h, idx) => (
                    <span
                      key={idx}
                      className="w-4 h-4 rounded border border-white/20"
                      style={{ backgroundColor: h }}
                      title={h}
                    />
                  ))}
                </div>
              </div>
            </div>

            {/* Summary & Transcript */}
            {selected.ai_summary && (
              <div className="p-3 rounded-xl border space-y-1" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="text-[10.5px] font-semibold text-cyan-300 flex items-center gap-1">
                  <Sparkles className="w-3 h-3" /> AI Visual &amp; Storytelling Breakdown
                </div>
                <p className="text-[12px] leading-relaxed">{selected.ai_summary}</p>
              </div>
            )}

            {selected.transcript && (
              <div className="p-3 rounded-xl border space-y-1.5" style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}>
                <div className="flex items-center justify-between">
                  <span className="text-[10.5px] font-semibold text-emerald-300">
                    Whisper Transcript ({(selected.transcript_segments ?? []).length} timed segments)
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      void api.copyTextToClipboard(selected.transcript ?? "");
                      pushToast("Copied transcript to clipboard", "success");
                    }}
                    className="text-[10px] px-2 py-0.5 rounded border border-white/10 hover:bg-white/5 flex items-center gap-1 cursor-pointer"
                  >
                    <Copy className="w-3 h-3" /> Copy
                  </button>
                </div>
                <p className="text-[11.5px] leading-relaxed max-h-32 overflow-y-auto" style={{ color: "var(--text-secondary)" }}>
                  {selected.transcript}
                </p>
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
};

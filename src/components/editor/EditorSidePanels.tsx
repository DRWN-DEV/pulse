import React, { useRef, useState } from "react";
import {
  Bot,
  Check,
  Cpu,
  Diamond,
  Download,
  FileText,
  Film,
  FlipHorizontal,
  FlipVertical,
  FolderOpen,
  Layers,
  Palette,
  Play,
  RotateCcw,
  Scissors,
  Search,
  Send,
  Sliders,
  Sparkles,
  Trash2,
  Undo2,
  Upload,
  Volume2,
  Wand2,
  X,
  Zap,
} from "lucide-react";
import type {
  EditorColorGrade,
  EditorHardwareInfo,
  EditorRenderOptions,
  EditorTimelineData,
  VideoEditProject,
  VideoStyleSkill,
} from "../../types";
import { ColorWheelControl, LumetriScopesCanvas } from "./LumetriScopesCanvas";
import type { ScopesFrameSample } from "./WebGlMonitor";
import type { TimelineSelection } from "./ProTimeline";
import { DEFAULT_COLOR_GRADE, LUT_PRESETS, formatShortTime } from "./editorMath";

export interface CoDirectorMessage {
  id: string;
  role: "user" | "assistant" | "error";
  text: string;
  engine?: string;
  opsCount?: number;
  notes?: string[];
}

export type LeftDockTab = "media" | "effects" | "transcript";
export type RightDockTab = "copilot" | "inspector" | "color" | "keyframes";

interface LeftDockProps {
  tab: LeftDockTab;
  onTabChange: (t: LeftDockTab) => void;
  timeline: EditorTimelineData;
  styleSkills: VideoStyleSkill[];
  busyMagic: string | null;
  onImportClick: () => void;
  onSelectClip: (clipId: string, startSec: number) => void;
  onGenerateProxy: (clipId: string) => void;
  onExtractWaveform: (clipId: string) => void;
  onApplyLutPreset: (presetId: string) => void;
  onAddMotionPreset: (kind: string, title: string, subtitle: string) => void;
  onAddSfxPreset: (preset: string) => void;
  onApplyTransition: (transition: string) => void;
  onApplyStyleSkill: (skillId: string) => void;
  onSeek: (sec: number) => void;
  onDeleteTranscriptSegment: (clipId: string, startSec: number, endSec: number) => void;
  onRemoveSilences: () => void;
  onDetectBeats: () => void;
  onAutoCaptionClip: () => void;
  onOpenBrollFinder: () => void;
  onOpenAnalyzer: () => void;
}

export const LeftStudioDock: React.FC<LeftDockProps> = ({
  tab,
  onTabChange,
  timeline,
  styleSkills,
  busyMagic,
  onImportClick,
  onSelectClip,
  onGenerateProxy,
  onExtractWaveform,
  onApplyLutPreset,
  onAddMotionPreset,
  onAddSfxPreset,
  onApplyTransition,
  onApplyStyleSkill,
  onSeek,
  onDeleteTranscriptSegment,
  onRemoveSilences,
  onDetectBeats,
  onAutoCaptionClip,
  onOpenBrollFinder,
  onOpenAnalyzer,
}) => {
  const clipsWithTranscript = timeline.clips.filter(
    (c) => (c.transcript_segments?.length ?? 0) > 0
  );

  return (
    <aside className="w-[248px] xl:w-[272px] shrink-0 border-r border-white/10 bg-[#070b13] flex flex-col min-h-0">
      {/* Dock Tabs */}
      <div className="px-2 py-1.5 border-b border-white/8 flex items-center gap-1 bg-[#090e18]">
        {(
          [
            ["media", FolderOpen, "Media"],
            ["effects", Sparkles, "FX / LUTs"],
            ["transcript", FileText, "Text Cut"],
          ] as const
        ).map(([id, Icon, lbl]) => (
          <button
            key={id}
            type="button"
            onClick={() => onTabChange(id)}
            className="flex-1 py-1 px-1.5 rounded-lg text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer transition-colors"
            style={{
              backgroundColor: tab === id ? "rgba(34,211,238,0.16)" : "transparent",
              color: tab === id ? "#67E8F9" : "#94A3B8",
            }}
          >
            <Icon className="w-3 h-3" />
            <span>{lbl}</span>
          </button>
        ))}
      </div>

      {/* Tab Body */}
      <div className="flex-1 overflow-y-auto p-2.5 space-y-3 text-[11px]">
        {tab === "media" && (
          <>
            <button
              type="button"
              onClick={onImportClick}
              className="w-full py-2 px-3 rounded-xl border border-dashed border-cyan-400/40 bg-cyan-500/8 hover:bg-cyan-500/15 text-cyan-200 font-semibold text-[11px] flex items-center justify-center gap-1.5 cursor-pointer transition-colors"
            >
              <Upload className="w-3.5 h-3.5" /> Import Video / B-Roll
            </button>

            <button
              type="button"
              onClick={onOpenBrollFinder}
              className="w-full py-1.5 px-3 rounded-xl border border-purple-400/35 bg-purple-500/10 hover:bg-purple-500/20 text-purple-200 font-semibold text-[10.5px] flex items-center justify-center gap-1.5 cursor-pointer transition-colors"
              title="Search & scrape free stock B-Roll from Mixkit, Coverr, Wikimedia & Archive"
            >
              <Search className="w-3 h-3" /> Find &amp; Scrape Stock B-Roll
            </button>

            <div className="space-y-1.5">
              <div className="text-[9.5px] font-mono uppercase tracking-wider text-slate-400 flex items-center justify-between">
                <span>Project Clips ({timeline.clips.length})</span>
                <span className="text-cyan-300">{timeline.aspect_ratio}</span>
              </div>
              {timeline.clips.length === 0 ? (
                <div className="p-3 rounded-xl border border-white/8 bg-white/[0.02] text-[10.5px] text-slate-400 leading-relaxed">
                  No footage in bin yet. Drop any `.mp4`, `.mov`, `.mkv`, or `.webm` clip onto the monitor or click Import above.
                </div>
              ) : (
                timeline.clips.map((c) => (
                  <div
                    key={c.id}
                    onClick={() => onSelectClip(c.id, c.start_sec)}
                    className="p-2 rounded-xl border border-white/10 bg-[#0b1220] hover:border-cyan-400/45 cursor-pointer transition-all space-y-1.5"
                  >
                    <div className="flex items-center gap-2">
                      {c.thumb_url ? (
                        <img
                          src={c.thumb_url}
                          alt={c.label}
                          className="w-11 h-7 rounded object-cover bg-black shrink-0 border border-white/10"
                        />
                      ) : (
                        <div className="w-11 h-7 rounded bg-cyan-500/15 border border-cyan-400/20 flex items-center justify-center shrink-0">
                          <Film className="w-3.5 h-3.5 text-cyan-300" />
                        </div>
                      )}
                      <div className="min-w-0 flex-1">
                        <div className="font-semibold text-[11px] truncate text-slate-100">
                          {c.label}
                        </div>
                        <div className="text-[9.5px] font-mono text-slate-400">
                          V{(c.track ?? 0) + 1} · {c.duration_sec.toFixed(1)}s · {c.speed}x
                          {c.proxy_url ? " · PROXY" : ""}
                        </div>
                      </div>
                    </div>
                    <div className="flex items-center gap-1">
                      <button
                        type="button"
                        disabled={busyMagic !== null}
                        onClick={(e) => {
                          e.stopPropagation();
                          onGenerateProxy(c.id);
                        }}
                        className="flex-1 py-1 px-1.5 rounded-md bg-white/5 hover:bg-cyan-500/20 text-[9.5px] font-mono text-cyan-200 flex items-center justify-center gap-1 cursor-pointer disabled:opacity-40"
                        title="Generate fast 720p editing proxy via hardware FFmpeg"
                      >
                        <Zap className="w-2.5 h-2.5" /> {c.proxy_url ? "Re-Proxy" : "720p Proxy"}
                      </button>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onExtractWaveform(c.id);
                        }}
                        className="py-1 px-1.5 rounded-md bg-white/5 hover:bg-emerald-500/20 text-[9.5px] font-mono text-emerald-200 cursor-pointer"
                        title="Extract Audio Waveform Peaks"
                      >
                        Wave
                      </button>
                    </div>
                  </div>
                ))
              )}
            </div>

            {/* Saved Style Skill Presets quick-apply */}
            {styleSkills.length > 0 && (
              <div className="space-y-1.5 pt-2 border-t border-white/8">
                <div className="text-[9.5px] font-mono uppercase tracking-wider text-rose-300">
                  Style Skill Presets ({styleSkills.length})
                </div>
                {styleSkills.slice(0, 6).map((s) => (
                  <button
                    key={s.id}
                    type="button"
                    onClick={() => onApplyStyleSkill(s.id)}
                    className="w-full text-left p-2 rounded-xl border border-rose-500/25 bg-rose-500/8 hover:bg-rose-500/16 cursor-pointer transition-colors"
                  >
                    <div className="font-semibold text-[11px] text-rose-100 truncate">{s.name}</div>
                    <div className="text-[9.5px] font-mono text-rose-300/80">
                      {s.pacing_profile.cuts_per_min.toFixed(0)} cuts/m · {s.visual_dna.color_grade_preset}
                    </div>
                  </button>
                ))}
              </div>
            )}
          </>
        )}

        {tab === "effects" && (
          <>
            {/* 12 Pro LUT Presets */}
            <div className="space-y-1.5">
              <div className="text-[9.5px] font-mono uppercase tracking-wider text-cyan-300">
                Cinema LUT Presets (12)
              </div>
              <div className="grid grid-cols-2 gap-1.5">
                {LUT_PRESETS.map((lut) => {
                  const act = (timeline.color_grade?.preset ?? timeline.global_color_grade) === lut.id;
                  return (
                    <button
                      key={lut.id}
                      type="button"
                      onClick={() => onApplyLutPreset(lut.id)}
                      className="p-1.5 rounded-lg border text-left cursor-pointer transition-all"
                      style={{
                        borderColor: act ? "#22D3EE" : "rgba(255,255,255,0.09)",
                        backgroundColor: act ? "rgba(34,211,238,0.16)" : "rgba(255,255,255,0.02)",
                      }}
                    >
                      <div
                        className="h-2.5 rounded-sm mb-1"
                        style={{
                          background: `linear-gradient(90deg, ${lut.swatch[0]}, ${lut.swatch[1]})`,
                        }}
                      />
                      <div className="text-[10px] font-semibold truncate text-slate-100">
                        {lut.label}
                      </div>
                      <div className="text-[8.5px] font-mono text-slate-400">{lut.tag}</div>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Transitions */}
            <div className="space-y-1.5 pt-2 border-t border-white/8">
              <div className="text-[9.5px] font-mono uppercase tracking-wider text-indigo-300">
                Clip Transitions
              </div>
              <div className="flex flex-wrap gap-1">
                {["cut", "fade", "zoom_punch", "whip_pan", "flash", "glitch"].map((tr) => (
                  <button
                    key={tr}
                    type="button"
                    onClick={() => onApplyTransition(tr)}
                    className="px-2 py-1 rounded-md border border-indigo-400/25 bg-indigo-500/10 hover:bg-indigo-500/25 text-[10px] font-mono text-indigo-200 cursor-pointer"
                  >
                    {tr.replace("_", " ")}
                  </button>
                ))}
              </div>
            </div>

            {/* Essential Graphics / Motion Templates */}
            <div className="space-y-1.5 pt-2 border-t border-white/8">
              <div className="text-[9.5px] font-mono uppercase tracking-wider text-fuchsia-300">
                Essential Motion Graphics
              </div>
              <div className="grid grid-cols-2 gap-1">
                {[
                  ["lower_third", "Lower Third", "Speaker Name"],
                  ["callout_box", "Callout Box", "Key Stat"],
                  ["progress_bar", "Progress Bar", "Retention"],
                  ["stat_counter", "Stat Counter", "+340%"],
                  ["kinetic_badge", "Kinetic Badge", "NEW"],
                  ["chapter_pill", "Chapter Pill", "Part 01"],
                  ["glow_frame", "Glow Frame", "Neon Border"],
                  ["sound_wave", "Sound Wave", "Visualizer"],
                ].map(([kind, title, sub]) => (
                  <button
                    key={kind}
                    type="button"
                    onClick={() => onAddMotionPreset(kind, title, sub)}
                    className="p-1.5 rounded-lg border border-fuchsia-400/25 bg-fuchsia-500/8 hover:bg-fuchsia-500/20 text-left cursor-pointer"
                  >
                    <div className="text-[10px] font-semibold text-fuchsia-100 truncate">{title}</div>
                    <div className="text-[8.5px] text-fuchsia-300/70 truncate">{sub}</div>
                  </button>
                ))}
              </div>
            </div>

            {/* Built-In SFX Library */}
            <div className="space-y-1.5 pt-2 border-t border-white/8">
              <div className="text-[9.5px] font-mono uppercase tracking-wider text-emerald-300">
                SFX Impact Library
              </div>
              <div className="flex flex-wrap gap-1">
                {["whoosh", "impact", "riser", "pop", "shimmer"].map((sfx) => (
                  <button
                    key={sfx}
                    type="button"
                    onClick={() => onAddSfxPreset(sfx)}
                    className="px-2 py-1 rounded-md border border-emerald-400/25 bg-emerald-500/10 hover:bg-emerald-500/25 text-[10px] font-mono text-emerald-200 cursor-pointer flex items-center gap-1"
                  >
                    <Volume2 className="w-2.5 h-2.5" /> {sfx}
                  </button>
                ))}
              </div>
            </div>
          </>
        )}

        {tab === "transcript" && (
          <div className="space-y-2.5">
            <div className="p-2.5 rounded-xl border border-cyan-400/25 bg-cyan-500/8 space-y-1.5">
              <div className="text-[10.5px] font-semibold text-cyan-200 flex items-center gap-1">
                <Scissors className="w-3.5 h-3.5" /> Premiere Text-Based Editing
              </div>
              <p className="text-[10px] text-slate-300 leading-relaxed">
                Click any spoken line to seek, or hit the Cut icon to ripple-delete that exact moment from the video &amp; captions.
              </p>
              <button
                type="button"
                disabled={busyMagic !== null || timeline.clips.length === 0}
                onClick={onAutoCaptionClip}
                className="w-full py-1.5 px-2.5 rounded-lg bg-cyan-400/20 hover:bg-cyan-400/30 text-cyan-100 border border-cyan-400/45 text-[10px] font-semibold flex items-center justify-center gap-1.5 cursor-pointer disabled:opacity-45"
                title="Transcribe active timeline clip via local Whisper CPU and populate T1 captions + word-level Text Cut"
              >
                <Wand2 className="w-3 h-3" />
                {busyMagic === "captions" ? "Transcribing Clip..." : "1-Click Auto-Captions (Whisper)"}
              </button>
              <div className="flex gap-1 pt-0.5">
                <button
                  type="button"
                  disabled={busyMagic !== null}
                  onClick={onRemoveSilences}
                  className="flex-1 py-1 px-2 rounded-lg bg-emerald-500/20 text-emerald-200 border border-emerald-400/35 text-[9.5px] font-semibold cursor-pointer disabled:opacity-45"
                >
                  Auto-Cut Silences
                </button>
                <button
                  type="button"
                  disabled={busyMagic !== null}
                  onClick={onDetectBeats}
                  className="flex-1 py-1 px-2 rounded-lg bg-rose-500/20 text-rose-200 border border-rose-400/35 text-[9.5px] font-semibold cursor-pointer disabled:opacity-45"
                >
                  Beat-Sync
                </button>
              </div>
            </div>

            {clipsWithTranscript.length === 0 ? (
              <div className="p-3 rounded-xl border border-white/10 bg-white/[0.02] space-y-2 text-[10.5px] text-slate-400">
                <p>
                  No Whisper transcript attached to this timeline yet. Click{" "}
                  <strong className="text-cyan-300">1-Click Auto-Captions</strong> above to transcribe your clip directly onto Track T1 and unlock instant word-level text cutting!
                </p>
                <button
                  type="button"
                  onClick={onOpenAnalyzer}
                  className="w-full py-1.5 rounded-lg border border-cyan-400/35 bg-cyan-500/10 hover:bg-cyan-500/20 text-cyan-200 font-semibold text-[10.5px] cursor-pointer"
                >
                  Open Drop &amp; Analyze
                </button>
              </div>
            ) : (
              clipsWithTranscript.map((c) => (
                <div key={c.id} className="space-y-1">
                  <div className="text-[9.5px] font-mono text-cyan-300 uppercase truncate">
                    {c.label}
                  </div>
                  {(c.transcript_segments ?? []).map((seg, i) => (
                    <div
                      key={`${c.id}-${i}`}
                      className="p-2 rounded-lg border border-white/8 bg-[#0b1220] hover:border-cyan-400/40 flex items-start justify-between gap-2 group"
                    >
                      <button
                        type="button"
                        onClick={() => onSeek(c.start_sec + seg.start_secs)}
                        className="text-left flex-1 cursor-pointer"
                      >
                        <div className="text-[9px] font-mono text-cyan-300/80">
                          {formatShortTime(seg.start_secs)} – {formatShortTime(seg.end_secs)}
                        </div>
                        <div className="text-[10.5px] text-slate-200 leading-snug">{seg.text}</div>
                      </button>
                      <button
                        type="button"
                        onClick={() =>
                          onDeleteTranscriptSegment(
                            c.id,
                            c.start_sec + seg.start_secs,
                            c.start_sec + seg.end_secs
                          )
                        }
                        className="p-1 rounded bg-rose-500/15 text-rose-300 hover:bg-rose-500/35 opacity-75 group-hover:opacity-100 cursor-pointer shrink-0"
                        title="Ripple-cut this spoken phrase from video"
                      >
                        <Scissors className="w-3 h-3" />
                      </button>
                    </div>
                  ))}
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </aside>
  );
};

interface RightDockProps {
  tab: RightDockTab;
  onTabChange: (t: RightDockTab) => void;
  project: VideoEditProject;
  selected: TimelineSelection;
  playhead: number;
  colorGrade: EditorColorGrade;
  scopesSample: ScopesFrameSample | null;
  hwInfo: EditorHardwareInfo | null;
  messages: CoDirectorMessage[];
  aiPrompt: string;
  runningAi: boolean;
  canUndo: boolean;
  onAiPromptChange: (s: string) => void;
  onSendAiPrompt: (promptOverride?: string) => void;
  onStartLocalAi: () => void;
  onUndo: () => void;
  onUpdateProjectLocal: (mutator: (p: VideoEditProject) => VideoEditProject, commit?: boolean) => void;
  onUpdateColorGrade: (patch: Partial<EditorColorGrade>) => void;
  onResetColorGrade: () => void;
  onAddKeyframeAtPlayhead: (clipId: string, property: string, value: number, easing: string) => void;
  onDeleteKeyframe: (clipId: string, kfId: string) => void;
  onDeleteSelected: (ripple: boolean) => void;
}

export const RightStudioDock: React.FC<RightDockProps> = ({
  tab,
  onTabChange,
  project,
  selected,
  playhead,
  colorGrade,
  scopesSample,
  hwInfo,
  messages,
  aiPrompt,
  runningAi,
  canUndo,
  onAiPromptChange,
  onSendAiPrompt,
  onStartLocalAi,
  onUndo,
  onUpdateProjectLocal,
  onUpdateColorGrade,
  onResetColorGrade,
  onAddKeyframeAtPlayhead,
  onDeleteKeyframe,
  onDeleteSelected,
}) => {
  const [kfProp, setKfProp] = useState<string>("scale");
  const [kfEasing, setKfEasing] = useState<string>("ease_in_out");
  const chatEndRef = useRef<HTMLDivElement | null>(null);

  const tl = project.timeline;
  const selClip =
    selected?.kind === "clip"
      ? tl.clips.find((c) => c.id === selected.id) ?? null
      : tl.clips[0] ?? null;
  const selMotion =
    selected?.kind === "motion"
      ? tl.motion_graphics.find((m) => m.id === selected.id) ?? null
      : null;
  const selText =
    selected?.kind === "text"
      ? tl.text_elements.find((t) => t.id === selected.id) ?? null
      : null;
  const selAudio =
    selected?.kind === "audio"
      ? tl.audio_items.find((a) => a.id === selected.id) ?? null
      : null;

  const engineReady = Boolean(hwInfo?.local_llm_ready || hwInfo?.cloud_provider_ready);

  return (
    <aside className="w-[310px] xl:w-[348px] shrink-0 border-l border-white/10 bg-[#070b13] flex flex-col min-h-0">
      {/* Right Dock Tabs */}
      <div className="px-2 py-1.5 border-b border-white/8 flex items-center gap-1 bg-[#090e18]">
        {(
          [
            ["copilot", Bot, "AI Director"],
            ["inspector", Sliders, "Effects"],
            ["color", Palette, "Lumetri"],
            ["keyframes", Diamond, "Curves"],
          ] as const
        ).map(([id, Icon, lbl]) => (
          <button
            key={id}
            type="button"
            onClick={() => onTabChange(id)}
            className="flex-1 py-1 px-1 rounded-lg text-[10px] font-semibold flex items-center justify-center gap-1 cursor-pointer transition-colors"
            style={{
              backgroundColor: tab === id ? "rgba(34,211,238,0.16)" : "transparent",
              color: tab === id ? "#67E8F9" : "#94A3B8",
            }}
          >
            <Icon className="w-3 h-3" />
            <span>{lbl}</span>
          </button>
        ))}
      </div>

      {/* TAB 1: DARWIN AI CO-DIRECTOR */}
      {tab === "copilot" && (
        <div className="flex-1 min-h-0 flex flex-col">
          {/* Live AI Engine Banner */}
          <div className="px-3 py-2 border-b border-white/8 bg-[#0a101b] flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 min-w-0">
              <span
                className={`w-2 h-2 rounded-full shrink-0 ${
                  engineReady
                    ? "bg-emerald-400 shadow-[0_0_8px_#34D399]"
                    : "bg-amber-400 animate-pulse"
                }`}
              />
              <div className="min-w-0">
                <div className="text-[10.5px] font-semibold text-slate-100 truncate">
                  {hwInfo?.local_llm_ready
                    ? `Local GPU · ${hwInfo.active_ai_model}`
                    : hwInfo?.cloud_provider_ready
                      ? `Cloud · ${hwInfo.cloud_provider_ready.toUpperCase()} (${hwInfo.active_ai_model})`
                      : "AI Engine Standby"}
                </div>
                <div className="text-[9px] font-mono text-slate-400 truncate">
                  {hwInfo?.hw_encoder_label ?? "Probing hardware..."} · MCP :41937
                </div>
              </div>
            </div>
            {!engineReady && (
              <button
                type="button"
                onClick={onStartLocalAi}
                className="px-2 py-1 rounded-lg bg-emerald-400 text-slate-950 font-semibold text-[9.5px] cursor-pointer shrink-0 hover:brightness-110"
              >
                Start Local AI
              </button>
            )}
          </div>

          {/* Quick Creative Co-Director Chips */}
          <div className="px-2.5 py-2 border-b border-white/5 flex flex-wrap gap-1">
            {[
              ["Cut Silences", "Remove all dead-air silences and tighten the pacing"],
              ["Beat-Sync", "Detect audio beats and place beat-sync markers"],
              ["Teal & Orange", "Give this a cinematic teal and orange Lumetri grade with subtle vignette"],
              ["Viral Hook", 'Add a kinetic hook "WAIT FOR THIS" at 0.2s, progress bar, and whoosh SFX'],
              ["Zoom Punch", "Add a subtle slow zoom from 1.0 to 1.12 on the main clip"],
            ].map(([label, promptText]) => (
              <button
                key={label}
                type="button"
                disabled={runningAi}
                onClick={() => onSendAiPrompt(promptText)}
                className="px-2 py-0.5 rounded-full border border-cyan-400/25 bg-cyan-500/10 hover:bg-cyan-500/20 text-[9.5px] text-cyan-200 cursor-pointer disabled:opacity-45"
              >
                {label}
              </button>
            ))}
          </div>

          {/* Chat Feed */}
          <div className="flex-1 overflow-y-auto p-3 space-y-2.5 text-[11.5px]">
            {messages.length === 0 && (
              <div className="p-3 rounded-xl border border-cyan-500/20 bg-cyan-500/6 space-y-1.5 text-slate-300">
                <div className="font-semibold text-cyan-200 flex items-center gap-1.5">
                  <Sparkles className="w-3.5 h-3.5" /> DARWIN Premiere Co-Director
                </div>
                <p className="text-[11px] leading-relaxed text-slate-400">
                  Chat naturally OR direct complex Premiere-grade edits across clips, Lumetri Color, keyframes, kinetic captions, silence removal, beat detection, and Style Skills — powered by your active Local GPU, Cloud API, or Antigravity MCP!
                </p>
              </div>
            )}
            {messages.map((m) => (
              <div
                key={m.id}
                className={`p-2.5 rounded-xl border leading-relaxed ${
                  m.role === "user"
                    ? "ml-6 bg-cyan-500/15 border-cyan-400/35 text-cyan-50"
                    : m.role === "error"
                      ? "mr-2 bg-rose-500/15 border-rose-500/40 text-rose-200"
                      : "mr-2 bg-[#0d1524] border-white/10 text-slate-100"
                }`}
              >
                <div className="whitespace-pre-wrap text-[11.5px]">{m.text}</div>
                {m.notes && m.notes.length > 0 && (
                  <div className="mt-1.5 pt-1.5 border-t border-white/10 space-y-0.5">
                    {m.notes.slice(0, 5).map((n, idx) => (
                      <div key={idx} className="text-[9.5px] font-mono text-emerald-300 flex items-center gap-1">
                        <Check className="w-2.5 h-2.5 shrink-0" />
                        <span className="truncate">{n}</span>
                      </div>
                    ))}
                  </div>
                )}
                {m.role === "assistant" && (
                  <div className="mt-1.5 flex items-center justify-between text-[9px] font-mono text-slate-400">
                    <span>{m.engine}</span>
                    {Boolean(m.opsCount && m.opsCount > 0) && canUndo && (
                      <button
                        type="button"
                        onClick={onUndo}
                        className="text-amber-300 hover:underline flex items-center gap-0.5 cursor-pointer"
                      >
                        <Undo2 className="w-2.5 h-2.5" /> Undo Edit
                      </button>
                    )}
                  </div>
                )}
              </div>
            ))}
            <div ref={chatEndRef} />
          </div>

          {/* Prompt Composer */}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              onSendAiPrompt();
            }}
            className="p-2.5 border-t border-white/10 bg-[#090e18] flex items-center gap-1.5"
          >
            <input
              value={aiPrompt}
              onChange={(e) => onAiPromptChange(e.target.value)}
              placeholder="Ask DARWIN or direct any edit..."
              className="flex-1 px-2.5 py-1.5 rounded-xl bg-[#04080f] border border-white/12 focus:border-cyan-400/60 text-[11.5px] outline-none"
            />
            <button
              type="submit"
              disabled={runningAi || !aiPrompt.trim()}
              className="px-2.5 py-1.5 rounded-xl holo-cta text-[11px] font-semibold flex items-center gap-1 cursor-pointer disabled:opacity-40 shrink-0"
            >
              <Send className="w-3 h-3" />
              {runningAi ? "..." : "Send"}
            </button>
          </form>
        </div>
      )}

      {/* TAB 2: EFFECT CONTROLS INSPECTOR */}
      {tab === "inspector" && (
        <div className="flex-1 overflow-y-auto p-3 space-y-3 text-[11px]">
          {selText && (
            <div className="space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="font-mono text-[10px] uppercase text-amber-300">
                  Kinetic Text ({selText.role})
                </span>
                <button
                  type="button"
                  onClick={() => onDeleteSelected(false)}
                  className="text-rose-400 hover:text-rose-300 cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
              <textarea
                rows={2}
                value={selText.text}
                onChange={(e) =>
                  onUpdateProjectLocal((p) => ({
                    ...p,
                    timeline: {
                      ...p.timeline,
                      text_elements: p.timeline.text_elements.map((t) =>
                        t.id === selText.id ? { ...t, text: e.target.value } : t
                      ),
                    },
                  }))
                }
                className="w-full p-2 rounded-lg border border-white/12 bg-[#04080f] text-[11.5px] outline-none"
              />
              <div className="grid grid-cols-2 gap-2">
                <label className="space-y-0.5">
                  <span className="text-[9.5px] text-slate-400">Font Size ({selText.font_size}px)</span>
                  <input
                    type="range"
                    min={18}
                    max={96}
                    value={selText.font_size}
                    onChange={(e) =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          text_elements: p.timeline.text_elements.map((t) =>
                            t.id === selText.id ? { ...t, font_size: Number(e.target.value) } : t
                          ),
                        },
                      }))
                    }
                    className="w-full accent-amber-400"
                  />
                </label>
                <label className="space-y-0.5">
                  <span className="text-[9.5px] text-slate-400">Y Position ({selText.y_pct}%)</span>
                  <input
                    type="range"
                    min={8}
                    max={92}
                    value={selText.y_pct}
                    onChange={(e) =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          text_elements: p.timeline.text_elements.map((t) =>
                            t.id === selText.id ? { ...t, y_pct: Number(e.target.value) } : t
                          ),
                        },
                      }))
                    }
                    className="w-full accent-amber-400"
                  />
                </label>
              </div>
              <div className="flex items-center gap-3">
                <label className="flex items-center gap-1.5 text-[10px]">
                  <input
                    type="color"
                    value={selText.color}
                    onChange={(e) =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          text_elements: p.timeline.text_elements.map((t) =>
                            t.id === selText.id ? { ...t, color: e.target.value } : t
                          ),
                        },
                      }))
                    }
                    className="w-5 h-5 rounded cursor-pointer"
                  />
                  Text
                </label>
                <label className="flex items-center gap-1.5 text-[10px]">
                  <input
                    type="color"
                    value={selText.highlight_color}
                    onChange={(e) =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          text_elements: p.timeline.text_elements.map((t) =>
                            t.id === selText.id ? { ...t, highlight_color: e.target.value } : t
                          ),
                        },
                      }))
                    }
                    className="w-5 h-5 rounded cursor-pointer"
                  />
                  Highlight
                </label>
                <label className="flex items-center gap-1 text-[10px] cursor-pointer ml-auto">
                  <input
                    type="checkbox"
                    checked={selText.uppercase}
                    onChange={(e) =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          text_elements: p.timeline.text_elements.map((t) =>
                            t.id === selText.id ? { ...t, uppercase: e.target.checked } : t
                          ),
                        },
                      }))
                    }
                  />
                  CAPS
                </label>
              </div>
            </div>
          )}

          {selMotion && (
            <div className="space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="font-mono text-[10px] uppercase text-fuchsia-300">
                  Motion Graphic · {selMotion.kind}
                </span>
                <button
                  type="button"
                  onClick={() => onDeleteSelected(false)}
                  className="text-rose-400 hover:text-rose-300 cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
              <input
                value={selMotion.title}
                onChange={(e) =>
                  onUpdateProjectLocal((p) => ({
                    ...p,
                    timeline: {
                      ...p.timeline,
                      motion_graphics: p.timeline.motion_graphics.map((m) =>
                        m.id === selMotion.id ? { ...m, title: e.target.value } : m
                      ),
                    },
                  }))
                }
                placeholder="Title"
                className="w-full px-2 py-1.5 rounded-lg border border-white/12 bg-[#04080f] text-[11px]"
              />
              <input
                value={selMotion.subtitle}
                onChange={(e) =>
                  onUpdateProjectLocal((p) => ({
                    ...p,
                    timeline: {
                      ...p.timeline,
                      motion_graphics: p.timeline.motion_graphics.map((m) =>
                        m.id === selMotion.id ? { ...m, subtitle: e.target.value } : m
                      ),
                    },
                  }))
                }
                placeholder="Subtitle"
                className="w-full px-2 py-1.5 rounded-lg border border-white/12 bg-[#04080f] text-[11px]"
              />
              <div className="flex items-center justify-between">
                <label className="flex items-center gap-1.5 text-[10px]">
                  <input
                    type="color"
                    value={selMotion.accent_color}
                    onChange={(e) =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          motion_graphics: p.timeline.motion_graphics.map((m) =>
                            m.id === selMotion.id ? { ...m, accent_color: e.target.value } : m
                          ),
                        },
                      }))
                    }
                    className="w-5 h-5 rounded cursor-pointer"
                  />
                  Accent
                </label>
                <span className="text-[10px] font-mono text-slate-400">
                  Drag directly on monitor to move
                </span>
              </div>
            </div>
          )}

          {selAudio && (
            <div className="space-y-2.5">
              <div className="flex items-center justify-between">
                <span className="font-mono text-[10px] uppercase text-emerald-300">
                  Audio / SFX · {selAudio.label}
                </span>
                <button
                  type="button"
                  onClick={() => onDeleteSelected(false)}
                  className="text-rose-400 hover:text-rose-300 cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
              <label className="block space-y-1">
                <div className="flex justify-between text-[10px]">
                  <span className="text-slate-400">Gain Volume</span>
                  <span className="font-mono text-emerald-300">
                    {Math.round(selAudio.volume * 100)}%
                  </span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={2}
                  step={0.05}
                  value={selAudio.volume}
                  onChange={(e) =>
                    onUpdateProjectLocal((p) => ({
                      ...p,
                      timeline: {
                        ...p.timeline,
                        audio_items: p.timeline.audio_items.map((a) =>
                          a.id === selAudio.id ? { ...a, volume: Number(e.target.value) } : a
                        ),
                      },
                    }))
                  }
                  className="w-full accent-emerald-400"
                />
              </label>
            </div>
          )}

          {!selText && !selMotion && !selAudio && selClip && (
            <div className="space-y-3">
              <div className="flex items-center justify-between">
                <span className="font-mono text-[10px] uppercase text-cyan-300 truncate">
                  Transform &amp; FX · {selClip.label}
                </span>
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    onClick={() =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          clips: p.timeline.clips.map((c) =>
                            c.id === selClip.id ? { ...c, flip_h: !c.flip_h } : c
                          ),
                        },
                      }))
                    }
                    className={`p-1 rounded border cursor-pointer ${
                      selClip.flip_h ? "border-cyan-400 text-cyan-300 bg-cyan-500/15" : "border-white/10 text-slate-400"
                    }`}
                    title="Flip Horizontal"
                  >
                    <FlipHorizontal className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      onUpdateProjectLocal((p) => ({
                        ...p,
                        timeline: {
                          ...p.timeline,
                          clips: p.timeline.clips.map((c) =>
                            c.id === selClip.id ? { ...c, flip_v: !c.flip_v } : c
                          ),
                        },
                      }))
                    }
                    className={`p-1 rounded border cursor-pointer ${
                      selClip.flip_v ? "border-cyan-400 text-cyan-300 bg-cyan-500/15" : "border-white/10 text-slate-400"
                    }`}
                    title="Flip Vertical"
                  >
                    <FlipVertical className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onDeleteSelected(true)}
                    className="p-1 rounded border border-rose-500/30 text-rose-400 hover:bg-rose-500/20 cursor-pointer"
                    title="Ripple Delete Clip"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                </div>
              </div>

              {(
                [
                  ["Scale", "zoom_scale", "scale", 0.4, 2.5, 0.02, `${Math.round(selClip.zoom_scale * 100)}%`],
                  ["End Zoom (Ken Burns)", "zoom_end_scale", null, 0.4, 2.5, 0.02, `${Math.round(selClip.zoom_end_scale * 100)}%`],
                  ["Position X", "pan_x", "pos_x", -50, 50, 1, `${selClip.pan_x ?? 0}%`],
                  ["Position Y", "pan_y", "pos_y", -50, 50, 1, `${selClip.pan_y ?? 0}%`],
                  ["Rotation", "rotation", "rotation", -180, 180, 1, `${selClip.rotation ?? 0}°`],
                  ["Opacity", "opacity", "opacity", 0, 1, 0.02, `${Math.round((selClip.opacity ?? 1) * 100)}%`],
                  ["Speed / Time Remap", "speed", null, 0.25, 4.0, 0.05, `${selClip.speed.toFixed(2)}x`],
                  ["Audio Gain", "volume", "volume", 0, 2, 0.05, `${Math.round(selClip.volume * 100)}%`],
                  ["Gaussian Blur", "blur", "blur", 0, 25, 0.5, `${(selClip.blur ?? 0).toFixed(1)}px`],
                  ["Fade In (s)", "fade_in_sec", null, 0, 3, 0.1, `${(selClip.fade_in_sec ?? 0).toFixed(1)}s`],
                  ["Fade Out (s)", "fade_out_sec", null, 0, 3, 0.1, `${(selClip.fade_out_sec ?? 0).toFixed(1)}s`],
                ] as const
              ).map(([label, field, kfName, min, max, step, disp]) => {
                const rawVal = Number((selClip as unknown as Record<string, unknown>)[field] ?? 0);
                return (
                  <div key={field} className="space-y-0.5">
                    <div className="flex items-center justify-between text-[10px]">
                      <div className="flex items-center gap-1">
                        {kfName && (
                          <button
                            type="button"
                            onClick={() =>
                              onAddKeyframeAtPlayhead(selClip.id, kfName, rawVal, "ease_in_out")
                            }
                            className="text-amber-300/70 hover:text-amber-300 cursor-pointer"
                            title={`Add ${label} Keyframe at Playhead (${playhead.toFixed(2)}s)`}
                          >
                            <Diamond className="w-2.5 h-2.5" />
                          </button>
                        )}
                        <span className="text-slate-300">{label}</span>
                      </div>
                      <span className="font-mono text-cyan-300">{disp}</span>
                    </div>
                    <input
                      type="range"
                      min={min}
                      max={max}
                      step={step}
                      value={rawVal}
                      onChange={(e) => {
                        const v = Number(e.target.value);
                        onUpdateProjectLocal((p) => ({
                          ...p,
                          timeline: {
                            ...p.timeline,
                            clips: p.timeline.clips.map((c) => {
                              if (c.id !== selClip.id) return c;
                              const next = { ...c, [field]: v };
                              if (field === "speed") {
                                next.duration_sec = Math.max(
                                  0.2,
                                  Math.round(((c.out_sec - c.in_sec) / Math.max(0.25, v)) * 100) / 100
                                );
                              }
                              return next;
                            }),
                          },
                        }));
                      }}
                      className="w-full accent-cyan-400"
                    />
                  </div>
                );
              })}

              {/* Blend Mode */}
              <div className="pt-1 border-t border-white/8 flex items-center justify-between">
                <span className="text-[10px] text-slate-400">Blend Mode</span>
                <select
                  value={selClip.blend_mode || "normal"}
                  onChange={(e) =>
                    onUpdateProjectLocal((p) => ({
                      ...p,
                      timeline: {
                        ...p.timeline,
                        clips: p.timeline.clips.map((c) =>
                          c.id === selClip.id ? { ...c, blend_mode: e.target.value } : c
                        ),
                      },
                    }))
                  }
                  className="px-2 py-1 rounded-lg bg-[#04080f] border border-white/15 text-[10px] font-mono outline-none"
                >
                  <option value="normal">Normal</option>
                  <option value="screen">Screen</option>
                  <option value="multiply">Multiply</option>
                  <option value="overlay">Overlay</option>
                  <option value="lighten">Add / Lighten</option>
                </select>
              </div>
            </div>
          )}

          {!selText && !selMotion && !selAudio && !selClip && (
            <div className="p-4 rounded-xl border border-white/8 bg-white/[0.02] text-center text-slate-400 space-y-1">
              <Layers className="w-5 h-5 mx-auto opacity-50" />
              <div>Select any clip, text, motion graphic, or audio track on the timeline to inspect &amp; keyframe its micro-controls.</div>
            </div>
          )}
        </div>
      )}

      {/* TAB 3: LUMETRI PRO COLOR STUDIO + LIVE SCOPES */}
      {tab === "color" && (
        <div className="flex-1 overflow-y-auto p-3 space-y-3 text-[11px]">
          <LumetriScopesCanvas sample={scopesSample} />

          <div className="flex items-center justify-between">
            <span className="font-mono text-[10px] uppercase text-cyan-300">
              3-Way Color Wheels
            </span>
            <button
              type="button"
              onClick={onResetColorGrade}
              className="text-[10px] text-slate-400 hover:text-cyan-300 flex items-center gap-1 cursor-pointer"
            >
              <RotateCcw className="w-3 h-3" /> Reset All
            </button>
          </div>

          <div className="grid grid-cols-3 gap-2 p-2 rounded-xl border border-white/8 bg-[#050a12]">
            <ColorWheelControl
              label="Lift"
              mode="lift"
              rgb={colorGrade.lift_rgb ?? [0, 0, 0]}
              onChange={(rgb) => onUpdateColorGrade({ lift_rgb: rgb })}
            />
            <ColorWheelControl
              label="Gamma"
              mode="gamma"
              rgb={colorGrade.gamma_rgb ?? [1, 1, 1]}
              onChange={(rgb) => onUpdateColorGrade({ gamma_rgb: rgb })}
            />
            <ColorWheelControl
              label="Gain"
              mode="gain"
              rgb={colorGrade.gain_rgb ?? [1, 1, 1]}
              onChange={(rgb) => onUpdateColorGrade({ gain_rgb: rgb })}
            />
          </div>

          {/* Basic & Creative Lumetri Sliders */}
          <div className="space-y-2">
            {(
              [
                ["Exposure", "exposure", -2, 2, 0.05, `${colorGrade.exposure >= 0 ? "+" : ""}${colorGrade.exposure.toFixed(2)}`],
                ["Contrast", "contrast", -100, 100, 1, `${colorGrade.contrast}`],
                ["Highlights", "highlights", -100, 100, 1, `${colorGrade.highlights}`],
                ["Shadows", "shadows", -100, 100, 1, `${colorGrade.shadows}`],
                ["Whites", "whites", -100, 100, 1, `${colorGrade.whites}`],
                ["Blacks", "blacks", -100, 100, 1, `${colorGrade.blacks}`],
                ["Temperature", "temperature", -100, 100, 1, `${colorGrade.temperature}`],
                ["Tint", "tint", -100, 100, 1, `${colorGrade.tint}`],
                ["Saturation", "saturation", 0, 200, 1, `${colorGrade.saturation}%`],
                ["Vibrance", "vibrance", -100, 100, 1, `${colorGrade.vibrance}`],
                ["Sharpness", "sharpness", 0, 100, 1, `${colorGrade.sharpness}`],
                ["Vignette", "vignette", 0, 100, 1, `${colorGrade.vignette}%`],
                ["Film Grain", "grain", 0, 100, 1, `${colorGrade.grain}%`],
              ] as const
            ).map(([label, key, min, max, step, disp]) => (
              <div key={key} className="space-y-0.5">
                <div className="flex justify-between text-[10px]">
                  <span className="text-slate-300">{label}</span>
                  <span
                    className="font-mono text-cyan-300 cursor-pointer"
                    onDoubleClick={() =>
                      onUpdateColorGrade({
                        [key]: (DEFAULT_COLOR_GRADE as unknown as Record<string, number>)[key],
                      })
                    }
                    title="Double-click value to reset"
                  >
                    {disp}
                  </span>
                </div>
                <input
                  type="range"
                  min={min}
                  max={max}
                  step={step}
                  value={Number((colorGrade as unknown as Record<string, number>)[key] ?? 0)}
                  onChange={(e) => onUpdateColorGrade({ [key]: Number(e.target.value) })}
                  className="w-full accent-cyan-400"
                />
              </div>
            ))}
          </div>
        </div>
      )}

      {/* TAB 4: KEYFRAME CURVE EDITOR */}
      {tab === "keyframes" && (
        <div className="flex-1 overflow-y-auto p-3 space-y-3 text-[11px]">
          {!selClip ? (
            <div className="p-3 rounded-xl border border-white/8 text-slate-400">
              Select a video clip on the timeline to animate Scale, Position, Rotation, Opacity, Blur, or Volume curves.
            </div>
          ) : (
            <>
              <div className="flex items-center justify-between gap-2">
                <select
                  value={kfProp}
                  onChange={(e) => setKfProp(e.target.value)}
                  className="flex-1 px-2 py-1 rounded-lg bg-[#04080f] border border-white/15 text-[10.5px] font-mono outline-none"
                >
                  <option value="scale">Scale</option>
                  <option value="pos_x">Position X (%)</option>
                  <option value="pos_y">Position Y (%)</option>
                  <option value="rotation">Rotation (°)</option>
                  <option value="opacity">Opacity (0–1)</option>
                  <option value="blur">Blur (px)</option>
                  <option value="volume">Volume (0–2)</option>
                </select>
                <select
                  value={kfEasing}
                  onChange={(e) => setKfEasing(e.target.value)}
                  className="px-2 py-1 rounded-lg bg-[#04080f] border border-white/15 text-[10.5px] font-mono outline-none"
                >
                  <option value="ease_in_out">Ease In/Out</option>
                  <option value="spring">Spring</option>
                  <option value="ease_out">Ease Out</option>
                  <option value="ease_in">Ease In</option>
                  <option value="linear">Linear</option>
                </select>
              </div>

              <button
                type="button"
                onClick={() => {
                  const defaultVal =
                    kfProp === "scale" || kfProp === "opacity" || kfProp === "volume" ? 1.15 : 0;
                  onAddKeyframeAtPlayhead(selClip.id, kfProp, defaultVal, kfEasing);
                }}
                className="w-full py-1.5 rounded-xl border border-amber-400/40 bg-amber-500/15 hover:bg-amber-500/25 text-amber-200 font-semibold text-[10.5px] flex items-center justify-center gap-1.5 cursor-pointer"
              >
                <Diamond className="w-3 h-3" /> Add {kfProp} Keyframe @{" "}
                {Math.max(0, playhead - selClip.start_sec).toFixed(2)}s
              </button>

              {/* Visual SVG Curve Graph */}
              {(() => {
                const propKfs = (selClip.keyframes ?? [])
                  .filter((k) => k.property === kfProp)
                  .sort((a, b) => a.time_sec - b.time_sec);
                const dur = Math.max(0.5, selClip.duration_sec);
                const vals = propKfs.map((k) => k.value);
                const minV = vals.length ? Math.min(...vals) - 0.2 : 0;
                const maxV = vals.length ? Math.max(...vals) + 0.2 : 2;
                const spanV = Math.max(0.2, maxV - minV);
                const pts = propKfs.map((k) => {
                  const x = 10 + (k.time_sec / dur) * 260;
                  const y = 92 - ((k.value - minV) / spanV) * 76;
                  return { k, x, y };
                });
                const polyline = pts.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" ");
                return (
                  <div className="space-y-2">
                    <div className="rounded-xl border border-white/10 bg-[#04080f] p-2">
                      <svg viewBox="0 0 280 104" className="w-full h-24">
                        <line x1="10" y1="20" x2="270" y2="20" stroke="rgba(255,255,255,0.06)" />
                        <line x1="10" y1="56" x2="270" y2="56" stroke="rgba(255,255,255,0.08)" />
                        <line x1="10" y1="92" x2="270" y2="92" stroke="rgba(255,255,255,0.06)" />
                        {pts.length >= 2 && (
                          <polyline
                            fill="none"
                            stroke="#22D3EE"
                            strokeWidth="2"
                            points={polyline}
                          />
                        )}
                        {pts.map(({ k, x, y }) => (
                          <g key={k.id}>
                            <rect
                              x={x - 4}
                              y={y - 4}
                              width="8"
                              height="8"
                              transform={`rotate(45 ${x} ${y})`}
                              fill="#FBBF24"
                              stroke="#020617"
                              strokeWidth="1.5"
                            />
                          </g>
                        ))}
                      </svg>
                    </div>

                    <div className="space-y-1">
                      {propKfs.length === 0 ? (
                        <div className="text-[10px] text-slate-500 text-center py-2">
                          No keyframes for `{kfProp}` yet. Scrub playhead &amp; click Add Keyframe above!
                        </div>
                      ) : (
                        propKfs.map((kf) => (
                          <div
                            key={kf.id}
                            className="px-2 py-1.5 rounded-lg border border-white/8 bg-[#0b1220] flex items-center justify-between gap-2 text-[10px] font-mono"
                          >
                            <span className="text-amber-300">{kf.time_sec.toFixed(2)}s</span>
                            <input
                              type="number"
                              step={0.05}
                              value={kf.value}
                              onChange={(e) => {
                                const nv = Number(e.target.value);
                                onUpdateProjectLocal((p) => ({
                                  ...p,
                                  timeline: {
                                    ...p.timeline,
                                    clips: p.timeline.clips.map((c) =>
                                      c.id === selClip.id
                                        ? {
                                            ...c,
                                            keyframes: (c.keyframes ?? []).map((x) =>
                                              x.id === kf.id ? { ...x, value: nv } : x
                                            ),
                                          }
                                        : c
                                    ),
                                  },
                                }));
                              }}
                              className="w-16 px-1.5 py-0.5 rounded bg-[#04080f] border border-white/15 text-cyan-200"
                            />
                            <span className="text-slate-400">{kf.easing}</span>
                            <button
                              type="button"
                              onClick={() => onDeleteKeyframe(selClip.id, kf.id)}
                              className="text-rose-400 hover:text-rose-300 cursor-pointer"
                            >
                              <X className="w-3 h-3" />
                            </button>
                          </div>
                        ))
                      )}
                    </div>
                  </div>
                );
              })()}
            </>
          )}
        </div>
      )}
    </aside>
  );
};

interface ExportModalProps {
  open: boolean;
  onClose: () => void;
  hwInfo: EditorHardwareInfo | null;
  projectName: string;
  rendering: boolean;
  renderProgress: { percent: number; stage: string } | null;
  lastRenderPath: string | null;
  onStartExport: (opts: EditorRenderOptions) => void;
}

export const ExportStudioModal: React.FC<ExportModalProps> = ({
  open,
  onClose,
  hwInfo,
  projectName,
  rendering,
  renderProgress,
  lastRenderPath,
  onStartExport,
}) => {
  const [preset, setPreset] = useState<string>("youtube_1080p");
  const [useHw, setUseHw] = useState(true);
  const [normLufs, setNormLufs] = useState(true);

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-50 bg-black/75 backdrop-blur-md flex items-center justify-center p-4">
      <div className="w-full max-w-lg rounded-2xl border border-cyan-400/30 bg-[#080f1a] shadow-2xl overflow-hidden">
        <div className="px-4 py-3 border-b border-white/10 flex items-center justify-between">
          <div className="flex items-center gap-2">
            <Download className="w-4 h-4 text-emerald-400" />
            <span className="font-bold text-[13.5px]">Hardware Export Studio — {projectName}</span>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1 rounded-lg hover:bg-white/10 cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 space-y-4 text-xs">
          {/* Hardware Encoder Banner */}
          <div className="p-3 rounded-xl border border-emerald-400/30 bg-emerald-500/10 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Cpu className="w-4 h-4 text-emerald-300" />
              <div>
                <div className="font-semibold text-emerald-100">
                  {hwInfo?.hw_encoder_label ?? "Auto-Detected FFmpeg Encoder"}
                </div>
                <div className="text-[10px] font-mono text-emerald-300/80">
                  Available: {(hwInfo?.available_encoders ?? ["libx264"]).join(", ")}
                </div>
              </div>
            </div>
            <label className="flex items-center gap-1.5 text-[11px] font-semibold cursor-pointer">
              <input
                type="checkbox"
                checked={useHw}
                onChange={(e) => setUseHw(e.target.checked)}
                className="accent-emerald-400"
              />
              GPU Accel
            </label>
          </div>

          {/* Preset Cards */}
          <div className="grid grid-cols-2 gap-2">
            {[
              ["youtube_1080p", "YouTube / Web 1080p", "H.264 VBR CQ19 · Balanced"],
              ["tiktok_9_16_60", "TikTok / Reels 60fps", "1080×1920 @ 60fps Vertical"],
              ["youtube_4k", "4K Cinema UHD", "2160p High Detail"],
              ["fast_draft_720p", "Fast Review Draft", "720p Ultra-Fast Render"],
              ["master_high", "Master High Bitrate", "CQ16 Archival Studio Quality"],
            ].map(([id, title, desc]) => (
              <button
                key={id}
                type="button"
                onClick={() => setPreset(id)}
                className="p-2.5 rounded-xl border text-left cursor-pointer transition-all"
                style={{
                  borderColor: preset === id ? "#22D3EE" : "rgba(255,255,255,0.1)",
                  backgroundColor: preset === id ? "rgba(34,211,238,0.14)" : "rgba(255,255,255,0.02)",
                }}
              >
                <div className="font-semibold text-slate-100">{title}</div>
                <div className="text-[10px] text-slate-400 mt-0.5">{desc}</div>
              </button>
            ))}
          </div>

          <label className="flex items-center justify-between p-2.5 rounded-xl border border-white/10 bg-white/[0.02] cursor-pointer">
            <div>
              <div className="font-semibold text-slate-100">Broadcast Audio Loudness (-14 LUFS)</div>
              <div className="text-[10px] text-slate-400">
                Applies EBU R128 loudness normalization for YouTube, TikTok &amp; Reels parity
              </div>
            </div>
            <input
              type="checkbox"
              checked={normLufs}
              onChange={(e) => setNormLufs(e.target.checked)}
              className="accent-cyan-400"
            />
          </label>

          {renderProgress && (
            <div className="space-y-1">
              <div className="flex justify-between text-[10.5px] font-mono text-cyan-300">
                <span>{renderProgress.stage}</span>
                <span>{renderProgress.percent}%</span>
              </div>
              <div className="h-2 rounded-full bg-slate-800 overflow-hidden">
                <div
                  className="h-full bg-gradient-to-r from-cyan-400 to-emerald-400 transition-all duration-300"
                  style={{ width: `${renderProgress.percent}%` }}
                />
              </div>
            </div>
          )}

          {lastRenderPath && !rendering && (
            <div className="p-2.5 rounded-xl border border-emerald-500/30 bg-emerald-500/10 text-[10.5px] font-mono text-emerald-200 break-all">
              Last Render: {lastRenderPath}
            </div>
          )}
        </div>

        <div className="px-4 py-3 border-t border-white/10 flex items-center justify-end gap-2 bg-[#060b13]">
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1.5 rounded-xl border border-white/15 text-xs hover:bg-white/5 cursor-pointer"
          >
            Close
          </button>
          <button
            type="button"
            disabled={rendering}
            onClick={() =>
              onStartExport({
                preset,
                use_hw_accel: useHw,
                normalize_lufs: normLufs,
              })
            }
            className="px-4 py-1.5 rounded-xl holo-cta font-semibold text-xs flex items-center gap-1.5 cursor-pointer disabled:opacity-45"
          >
            <Play className="w-3.5 h-3.5" />
            {rendering ? "Encoding MP4..." : "Render Production MP4"}
          </button>
        </div>
      </div>
    </div>
  );
};

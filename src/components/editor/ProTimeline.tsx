import React, { useMemo, useRef, useState } from "react";
import {
  Activity,
  Copy,
  Eye,
  EyeOff,
  Flag,
  Lock,
  Magnet,
  MousePointer2,
  Redo2,
  Scissors,
  Sparkles,
  Trash2,
  Type,
  Undo2,
  Unlock,
  Volume2,
  VolumeX,
  Wand2,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import type {
  EditorAudioTrackItem,
  EditorClip,
  EditorMotionGraphic,
  EditorTextElement,
  EditorTimelineData,
  EditorTrackMeta,
} from "../../types";
import { DEFAULT_TRACKS, formatSmpte } from "./editorMath";

export type NleToolMode = "select" | "razor" | "ripple";

export type TimelineSelection =
  | { kind: "clip"; id: string }
  | { kind: "motion"; id: string }
  | { kind: "text"; id: string }
  | { kind: "audio"; id: string }
  | null;

interface Props {
  timeline: EditorTimelineData;
  playhead: number;
  selected: TimelineSelection;
  tool: NleToolMode;
  canUndo: boolean;
  canRedo: boolean;
  busyMagic: string | null;
  onToolChange: (tool: NleToolMode) => void;
  onSeek: (sec: number) => void;
  onSelect: (sel: TimelineSelection) => void;
  onUndo: () => void;
  onRedo: () => void;
  onToggleSnap: () => void;
  onSplitAt: (sec: number, clipId?: string) => void;
  onDuplicateSelected: () => void;
  onDeleteSelected: (ripple: boolean) => void;
  onAddMarkerAtPlayhead: () => void;
  onAddQuickText: () => void;
  onAddQuickMotion: () => void;
  onRemoveSilences: () => void;
  onDetectBeats: () => void;
  onMoveItem: (
    kind: "clip" | "motion" | "text" | "audio",
    id: string,
    newStartSec: number,
    newTrack?: number
  ) => void;
  onTrimClip: (
    clipId: string,
    edge: "left" | "right",
    newStartSec: number,
    newInSec: number,
    newDurationSec: number
  ) => void;
  onToggleTrack: (trackId: string, patch: Partial<EditorTrackMeta>) => void;
}

interface DragState {
  mode: "move" | "trim_left" | "trim_right";
  kind: "clip" | "motion" | "text" | "audio";
  id: string;
  startClientX: number;
  origStart: number;
  origDur: number;
  origIn: number;
  origSrcDur: number;
  speed: number;
  track: number;
}

export const ProTimeline: React.FC<Props> = ({
  timeline,
  playhead,
  selected,
  tool,
  canUndo,
  canRedo,
  busyMagic,
  onToolChange,
  onSeek,
  onSelect,
  onUndo,
  onRedo,
  onToggleSnap,
  onSplitAt,
  onDuplicateSelected,
  onDeleteSelected,
  onAddMarkerAtPlayhead,
  onAddQuickText,
  onAddQuickMotion,
  onRemoveSilences,
  onDetectBeats,
  onMoveItem,
  onTrimClip,
  onToggleTrack,
}) => {
  const [pxPerSec, setPxPerSec] = useState(64);
  const [snapGuideSec, setSnapGuideSec] = useState<number | null>(null);
  const [dragPreview, setDragPreview] = useState<{
    id: string;
    startSec: number;
    durationSec: number;
  } | null>(null);
  const dragRef = useRef<DragState | null>(null);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const totalDuration = Math.max(12, timeline.duration_secs + 4);
  const timelineWidthPx = Math.max(820, Math.ceil(totalDuration * pxPerSec));
  const tracks = timeline.tracks && timeline.tracks.length > 0 ? timeline.tracks : DEFAULT_TRACKS;
  const snapEnabled = timeline.snap_enabled ?? true;
  const fps = timeline.fps || 30;

  // Compute all snap anchor points (playhead, clip edges, markers, 0s)
  const snapTargets = useMemo(() => {
    const pts = new Set<number>([0, playhead]);
    for (const c of timeline.clips) {
      pts.add(c.start_sec);
      pts.add(c.start_sec + c.duration_sec);
    }
    for (const m of timeline.markers) pts.add(m.time_sec);
    if (timeline.in_point_sec != null) pts.add(timeline.in_point_sec);
    if (timeline.out_point_sec != null) pts.add(timeline.out_point_sec);
    return Array.from(pts);
  }, [timeline, playhead]);

  const snapTime = (rawSec: number, excludeSec?: number): number => {
    const clamped = Math.max(0, rawSec);
    if (!snapEnabled) {
      setSnapGuideSec(null);
      return Math.round(clamped * 100) / 100;
    }
    const thresholdSec = 10 / pxPerSec;
    let best = clamped;
    let bestDist = thresholdSec;
    let snapped: number | null = null;
    for (const pt of snapTargets) {
      if (excludeSec != null && Math.abs(pt - excludeSec) < 0.001) continue;
      const d = Math.abs(pt - clamped);
      if (d < bestDist) {
        bestDist = d;
        best = pt;
        snapped = pt;
      }
    }
    setSnapGuideSec(snapped);
    return Math.round(best * 100) / 100;
  };

  const clientXToTime = (clientX: number, trackRect: DOMRect) => {
    const x = Math.max(0, clientX - trackRect.left);
    return Math.max(0, Math.min(totalDuration, x / pxPerSec));
  };

  const beginDrag = (
    e: React.PointerEvent,
    st: DragState
  ) => {
    e.stopPropagation();
    if (tool === "razor" && st.kind === "clip") {
      const parentRect = (e.currentTarget.parentElement as HTMLElement)?.getBoundingClientRect();
      if (parentRect) {
        const t = clientXToTime(e.clientX, parentRect);
        onSplitAt(t, st.id);
      }
      return;
    }
    onSelect({ kind: st.kind, id: st.id });
    dragRef.current = st;

    const onMove = (ev: PointerEvent) => {
      const d = dragRef.current;
      if (!d) return;
      const deltaSec = (ev.clientX - d.startClientX) / pxPerSec;
      if (d.mode === "move") {
        const nextStart = snapTime(d.origStart + deltaSec, d.origStart);
        setDragPreview({ id: d.id, startSec: nextStart, durationSec: d.origDur });
      } else if (d.mode === "trim_right") {
        const maxDur = Math.max(0.25, (d.origSrcDur - d.origIn) / Math.max(0.25, d.speed));
        const nextEnd = snapTime(d.origStart + d.origDur + deltaSec);
        const nextDur = Math.max(0.2, Math.min(maxDur, nextEnd - d.origStart));
        setDragPreview({ id: d.id, startSec: d.origStart, durationSec: nextDur });
      } else if (d.mode === "trim_left") {
        const maxShift = d.origDur - 0.2;
        const minShift = -d.origIn / Math.max(0.25, d.speed);
        const clampedDelta = Math.max(minShift, Math.min(maxShift, deltaSec));
        const nextStart = snapTime(d.origStart + clampedDelta);
        const actualShift = nextStart - d.origStart;
        const nextDur = Math.max(0.2, d.origDur - actualShift);
        setDragPreview({ id: d.id, startSec: nextStart, durationSec: nextDur });
      }
    };

    const onUp = (ev: PointerEvent) => {
      const d = dragRef.current;
      dragRef.current = null;
      setSnapGuideSec(null);
      setDragPreview(null);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      if (!d) return;
      const deltaSec = (ev.clientX - d.startClientX) / pxPerSec;
      if (Math.abs(deltaSec) < 0.02) return;

      if (d.mode === "move") {
        const finalStart = snapTime(d.origStart + deltaSec, d.origStart);
        setSnapGuideSec(null);
        onMoveItem(d.kind, d.id, finalStart, d.track);
      } else if (d.mode === "trim_right" && d.kind === "clip") {
        const maxDur = Math.max(0.25, (d.origSrcDur - d.origIn) / Math.max(0.25, d.speed));
        const nextEnd = snapTime(d.origStart + d.origDur + deltaSec);
        setSnapGuideSec(null);
        const nextDur = Math.max(0.2, Math.min(maxDur, nextEnd - d.origStart));
        onTrimClip(d.id, "right", d.origStart, d.origIn, Math.round(nextDur * 100) / 100);
      } else if (d.mode === "trim_left" && d.kind === "clip") {
        const maxShift = d.origDur - 0.2;
        const minShift = -d.origIn / Math.max(0.25, d.speed);
        const clampedDelta = Math.max(minShift, Math.min(maxShift, deltaSec));
        const nextStart = snapTime(d.origStart + clampedDelta);
        setSnapGuideSec(null);
        const actualShift = nextStart - d.origStart;
        const nextIn = Math.max(0, d.origIn + actualShift * d.speed);
        const nextDur = Math.max(0.2, d.origDur - actualShift);
        onTrimClip(
          d.id,
          "left",
          Math.round(nextStart * 100) / 100,
          Math.round(nextIn * 100) / 100,
          Math.round(nextDur * 100) / 100
        );
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  // Ruler tick spacing adapts cleanly to zoom level
  const majorTickSec = pxPerSec >= 120 ? 1 : pxPerSec >= 55 ? 2 : pxPerSec >= 28 ? 5 : 10;
  const ticks: number[] = [];
  for (let t = 0; t <= totalDuration; t += majorTickSec) {
    ticks.push(t);
  }

  const renderClipWaveform = (clip: EditorClip) => {
    const peaks = clip.waveform_peaks;
    if (!peaks || peaks.length === 0) return null;
    // Slice peaks matching clip's [in_sec, out_sec] window inside source_duration_secs
    const srcDur = Math.max(0.2, clip.source_duration_secs || clip.duration_sec);
    const startIdx = Math.max(0, Math.floor((clip.in_sec / srcDur) * peaks.length));
    const endIdx = Math.min(peaks.length, Math.max(startIdx + 4, Math.ceil((clip.out_sec / srcDur) * peaks.length)));
    const slice = peaks.slice(startIdx, endIdx);
    if (slice.length === 0) return null;
    const step = 100 / slice.length;
    return (
      <svg
        viewBox="0 0 100 28"
        preserveAspectRatio="none"
        className="absolute left-0 right-0 bottom-0 h-5 w-full opacity-50 pointer-events-none"
      >
        {slice.map((p, i) => {
          const h = Math.max(2, Math.min(26, p * 26));
          return (
            <rect
              key={i}
              x={i * step}
              y={28 - h}
              width={Math.max(0.5, step * 0.72)}
              height={h}
              fill="#67E8F9"
              rx="0.4"
            />
          );
        })}
      </svg>
    );
  };

  const renderVideoTrackLane = (trackIndex: number, trackMeta: EditorTrackMeta) => {
    const clips = timeline.clips.filter((c) => (c.track ?? 0) === trackIndex);
    return (
      <div
        className="relative w-full h-full"
        style={{ opacity: trackMeta.visible ? 1 : 0.35 }}
      >
        {clips.map((c) => {
          const isPreview = dragPreview?.id === c.id;
          const start = isPreview ? dragPreview.startSec : c.start_sec;
          const dur = isPreview ? dragPreview.durationSec : c.duration_sec;
          const leftPx = start * pxPerSec;
          const widthPx = Math.max(18, dur * pxPerSec);
          const isSel = selected?.kind === "clip" && selected.id === c.id;
          const baseColor = trackIndex === 1 ? "rgba(139, 92, 246, 0.28)" : "rgba(6, 182, 212, 0.24)";
          const borderColor = isSel
            ? "#FFFFFF"
            : trackIndex === 1
              ? "rgba(167, 139, 250, 0.65)"
              : "rgba(34, 211, 238, 0.65)";

          return (
            <div
              key={c.id}
              onPointerDown={(e) => {
                if (trackMeta.locked || c.locked) return;
                beginDrag(e, {
                  mode: "move",
                  kind: "clip",
                  id: c.id,
                  startClientX: e.clientX,
                  origStart: c.start_sec,
                  origDur: c.duration_sec,
                  origIn: c.in_sec,
                  origSrcDur: c.source_duration_secs || c.out_sec,
                  speed: c.speed || 1,
                  track: trackIndex,
                });
              }}
              className={`absolute top-1 bottom-1 rounded-lg border overflow-hidden select-none group ${
                tool === "razor" ? "cursor-crosshair" : "cursor-grab active:cursor-grabbing"
              }`}
              style={{
                left: `${leftPx}px`,
                width: `${widthPx}px`,
                backgroundColor: baseColor,
                borderColor,
                boxShadow: isSel ? "0 0 14px rgba(34,211,238,0.45)" : undefined,
              }}
              title={`${c.label} (${c.duration_sec.toFixed(2)}s · ${c.speed}x) — Drag to move, edges to trim`}
            >
              {/* Left Trim Handle */}
              {tool !== "razor" && !trackMeta.locked && (
                <div
                  onPointerDown={(e) =>
                    beginDrag(e, {
                      mode: "trim_left",
                      kind: "clip",
                      id: c.id,
                      startClientX: e.clientX,
                      origStart: c.start_sec,
                      origDur: c.duration_sec,
                      origIn: c.in_sec,
                      origSrcDur: c.source_duration_secs || c.out_sec,
                      speed: c.speed || 1,
                      track: trackIndex,
                    })
                  }
                  className="absolute left-0 top-0 bottom-0 w-2 cursor-ew-resize hover:bg-cyan-300/70 z-20 transition-colors"
                />
              )}

              {/* Clip Label + Speed/Keyframe badges */}
              <div className="px-2 py-0.5 flex items-center justify-between gap-1 text-[10px] font-mono text-cyan-50 truncate relative z-10 pointer-events-none">
                <span className="truncate font-semibold">{c.label}</span>
                <span className="text-[9px] text-cyan-200/80 shrink-0">
                  {c.speed !== 1 ? `${c.speed}x · ` : ""}
                  {dur.toFixed(1)}s
                </span>
              </div>

              {/* Audio Waveform inside video clip */}
              {renderClipWaveform(c)}

              {/* Keyframe Diamonds */}
              {(c.keyframes ?? []).map((kf) => (
                <span
                  key={kf.id}
                  className="absolute bottom-1 w-2 h-2 rotate-45 bg-amber-300 border border-slate-950 pointer-events-none z-10"
                  style={{ left: `${Math.max(4, Math.min(widthPx - 8, kf.time_sec * pxPerSec))}px` }}
                  title={`${kf.property} = ${kf.value} @ ${kf.time_sec.toFixed(2)}s`}
                />
              ))}

              {/* Right Trim Handle */}
              {tool !== "razor" && !trackMeta.locked && (
                <div
                  onPointerDown={(e) =>
                    beginDrag(e, {
                      mode: "trim_right",
                      kind: "clip",
                      id: c.id,
                      startClientX: e.clientX,
                      origStart: c.start_sec,
                      origDur: c.duration_sec,
                      origIn: c.in_sec,
                      origSrcDur: c.source_duration_secs || c.out_sec,
                      speed: c.speed || 1,
                      track: trackIndex,
                    })
                  }
                  className="absolute right-0 top-0 bottom-0 w-2 cursor-ew-resize hover:bg-cyan-300/70 z-20 transition-colors"
                />
              )}
            </div>
          );
        })}
      </div>
    );
  };

  const renderOverlayBlocks = (
    items: (EditorMotionGraphic | EditorTextElement | EditorAudioTrackItem)[],
    kind: "motion" | "text" | "audio",
    bg: string,
    border: string,
    textColor: string,
    locked: boolean
  ) => (
    <div className="relative w-full h-full">
      {items.map((item) => {
        const isPreview = dragPreview?.id === item.id;
        const start = isPreview ? dragPreview.startSec : item.start_sec;
        const dur = isPreview ? dragPreview.durationSec : item.duration_sec;
        const leftPx = start * pxPerSec;
        const widthPx = Math.max(24, dur * pxPerSec);
        const isSel = selected?.kind === kind && selected.id === item.id;
        const title =
          kind === "text"
            ? (item as EditorTextElement).text
            : kind === "motion"
              ? (item as EditorMotionGraphic).title || (item as EditorMotionGraphic).label
              : (item as EditorAudioTrackItem).label;
        return (
          <div
            key={item.id}
            onPointerDown={(e) => {
              if (locked) return;
              beginDrag(e, {
                mode: "move",
                kind,
                id: item.id,
                startClientX: e.clientX,
                origStart: item.start_sec,
                origDur: item.duration_sec,
                origIn: 0,
                origSrcDur: item.duration_sec,
                speed: 1,
                track: 0,
              });
            }}
            className="absolute top-1 bottom-1 rounded-md border px-2 flex items-center text-[9.5px] font-mono truncate cursor-grab active:cursor-grabbing select-none"
            style={{
              left: `${leftPx}px`,
              width: `${widthPx}px`,
              backgroundColor: bg,
              borderColor: isSel ? "#FFFFFF" : border,
              color: textColor,
            }}
            title={`${title} (${start.toFixed(2)}s · ${dur.toFixed(2)}s)`}
          >
            <span className="truncate">{title}</span>
          </div>
        );
      })}
    </div>
  );

  return (
    <div className="h-[268px] shrink-0 border-t border-cyan-500/20 flex flex-col bg-[#060a11] select-none">
      {/* Premiere Pro Tool Strip */}
      <div className="px-2.5 py-1.5 border-b border-white/8 flex flex-wrap items-center justify-between gap-2 bg-[#080d16]">
        {/* Left: Edit Tools + Undo/Redo + Snap */}
        <div className="flex items-center gap-1">
          <div className="flex items-center rounded-lg border border-white/10 bg-[#04080f] p-0.5">
            {(
              [
                ["select", MousePointer2, "Select / Move / Trim (V)"],
                ["razor", Scissors, "Razor Blade Split (C)"],
              ] as const
            ).map(([id, Icon, tip]) => (
              <button
                key={id}
                type="button"
                onClick={() => onToolChange(id)}
                className="px-2 py-1 rounded-md text-[10px] font-mono flex items-center gap-1 cursor-pointer transition-colors"
                style={{
                  backgroundColor: tool === id ? "rgba(34,211,238,0.22)" : "transparent",
                  color: tool === id ? "#67E8F9" : "#94A3B8",
                }}
                title={tip}
              >
                <Icon className="w-3 h-3" />
                <span className="hidden sm:inline">{id === "select" ? "Select" : "Razor"}</span>
              </button>
            ))}
          </div>

          <button
            type="button"
            onClick={onToggleSnap}
            className="px-2 py-1 rounded-lg border text-[10px] font-mono flex items-center gap-1 cursor-pointer transition-colors"
            style={{
              backgroundColor: snapEnabled ? "rgba(34,211,238,0.16)" : "transparent",
              borderColor: snapEnabled ? "rgba(34,211,238,0.45)" : "rgba(255,255,255,0.1)",
              color: snapEnabled ? "#67E8F9" : "#64748B",
            }}
            title="Magnetic Snapping (S)"
          >
            <Magnet className="w-3 h-3" />
            <span className="hidden md:inline">Snap</span>
          </button>

          <div className="w-px h-4 bg-white/10 mx-0.5" />

          <button
            type="button"
            disabled={!canUndo}
            onClick={onUndo}
            className="p-1.5 rounded-lg border border-white/10 hover:bg-white/5 disabled:opacity-30 cursor-pointer"
            title="Undo (Ctrl+Z)"
          >
            <Undo2 className="w-3 h-3" />
          </button>
          <button
            type="button"
            disabled={!canRedo}
            onClick={onRedo}
            className="p-1.5 rounded-lg border border-white/10 hover:bg-white/5 disabled:opacity-30 cursor-pointer"
            title="Redo (Ctrl+Shift+Z)"
          >
            <Redo2 className="w-3 h-3" />
          </button>

          <div className="w-px h-4 bg-white/10 mx-0.5" />

          <button
            type="button"
            onClick={() => onSplitAt(playhead)}
            className="px-2 py-1 rounded-lg border border-white/10 hover:bg-white/5 text-[10px] font-mono flex items-center gap-1 cursor-pointer"
            title="Split clip at Playhead (Ctrl+K)"
          >
            <Scissors className="w-3 h-3 text-rose-400" />
            <span className="hidden lg:inline">Split</span>
          </button>
          <button
            type="button"
            disabled={!selected}
            onClick={onDuplicateSelected}
            className="p-1.5 rounded-lg border border-white/10 hover:bg-white/5 disabled:opacity-30 cursor-pointer"
            title="Duplicate Selected Clip (Ctrl+D)"
          >
            <Copy className="w-3 h-3" />
          </button>
          <button
            type="button"
            disabled={!selected}
            onClick={() => onDeleteSelected(true)}
            className="px-2 py-1 rounded-lg border border-rose-500/30 bg-rose-500/10 text-rose-200 hover:bg-rose-500/20 disabled:opacity-30 text-[10px] font-mono flex items-center gap-1 cursor-pointer"
            title="Ripple Delete Selected (Shift+Delete)"
          >
            <Trash2 className="w-3 h-3" />
            <span className="hidden xl:inline">Ripple Del</span>
          </button>
        </div>

        {/* Center: Instant Pro Creative & FFmpeg AI Magic Actions */}
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={onAddQuickText}
            className="px-2 py-1 rounded-lg border border-amber-400/30 bg-amber-500/10 text-amber-200 text-[10px] font-medium flex items-center gap-1 hover:bg-amber-500/20 cursor-pointer"
          >
            <Type className="w-3 h-3" /> + Text
          </button>
          <button
            type="button"
            onClick={onAddQuickMotion}
            className="px-2 py-1 rounded-lg border border-fuchsia-400/30 bg-fuchsia-500/10 text-fuchsia-200 text-[10px] font-medium flex items-center gap-1 hover:bg-fuchsia-500/20 cursor-pointer"
          >
            <Sparkles className="w-3 h-3" /> + Motion FX
          </button>
          <button
            type="button"
            onClick={onAddMarkerAtPlayhead}
            className="px-2 py-1 rounded-lg border border-white/10 hover:bg-white/5 text-[10px] font-medium flex items-center gap-1 cursor-pointer"
            title="Add Beat/Edit Marker at Playhead (M)"
          >
            <Flag className="w-3 h-3 text-cyan-300" /> Marker
          </button>
          <button
            type="button"
            disabled={busyMagic !== null}
            onClick={onRemoveSilences}
            className="px-2 py-1 rounded-lg border border-emerald-400/35 bg-emerald-500/12 text-emerald-200 text-[10px] font-semibold flex items-center gap-1 hover:bg-emerald-500/20 disabled:opacity-45 cursor-pointer"
            title="FFmpeg silencedetect — Auto jump-cut dead air across V1!"
          >
            <Wand2 className="w-3 h-3" />
            {busyMagic === "silences" ? "Cutting..." : "Auto-Cut Silences"}
          </button>
          <button
            type="button"
            disabled={busyMagic !== null}
            onClick={onDetectBeats}
            className="px-2 py-1 rounded-lg border border-rose-400/35 bg-rose-500/12 text-rose-200 text-[10px] font-semibold flex items-center gap-1 hover:bg-rose-500/20 disabled:opacity-45 cursor-pointer"
            title="Detect audio transients & stamp Beat-Sync markers!"
          >
            <Activity className="w-3 h-3" />
            {busyMagic === "beats" ? "Scanning..." : "Beat-Sync"}
          </button>
        </div>

        {/* Right: Zoom Controls */}
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => setPxPerSec((z) => Math.max(20, Math.round(z / 1.25)))}
            className="p-1 rounded hover:bg-white/10 cursor-pointer text-slate-400"
            title="Zoom Out (-)"
          >
            <ZoomOut className="w-3.5 h-3.5" />
          </button>
          <input
            type="range"
            min={20}
            max={220}
            value={pxPerSec}
            onChange={(e) => setPxPerSec(Number(e.target.value))}
            className="w-20 accent-cyan-400 cursor-pointer"
            title="Timeline Zoom"
          />
          <button
            type="button"
            onClick={() => setPxPerSec((z) => Math.min(220, Math.round(z * 1.25)))}
            className="p-1 rounded hover:bg-white/10 cursor-pointer text-slate-400"
            title="Zoom In (+)"
          >
            <ZoomIn className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => {
              const containerW = scrollRef.current?.clientWidth ?? 900;
              setPxPerSec(Math.max(22, Math.min(180, Math.floor((containerW - 30) / totalDuration))));
            }}
            className="px-1.5 py-0.5 rounded border border-white/10 text-[9.5px] font-mono text-slate-300 hover:bg-white/10 cursor-pointer"
            title="Fit Timeline to View"
          >
            Fit
          </button>
        </div>
      </div>

      {/* Multi-Track Body: Fixed Left Track Headers + Horizontally Scrollable Ruler & Lanes */}
      <div className="flex-1 min-h-0 flex overflow-hidden">
        {/* Track Headers Column */}
        <div className="w-[146px] shrink-0 border-r border-white/10 bg-[#080d16] flex flex-col">
          {/* Corner Timecode Display */}
          <div className="h-6 px-2 border-b border-white/10 flex items-center justify-between text-[9.5px] font-mono text-cyan-300">
            <span>{formatSmpte(playhead, fps)}</span>
            <span className="text-slate-500">{fps}fps</span>
          </div>
          <div className="flex-1 overflow-y-auto no-scrollbar divide-y divide-white/5">
            {tracks.map((tr) => (
              <div
                key={tr.id}
                className="px-2 flex items-center justify-between gap-1"
                style={{ height: `${tr.height_px}px` }}
              >
                <div className="min-w-0">
                  <div className="text-[10px] font-mono font-bold text-slate-200 truncate">
                    {tr.id}
                  </div>
                  <div className="text-[8.5px] text-slate-500 truncate">
                    {tr.name.replace(/^[^·]+·\s*/, "")}
                  </div>
                </div>
                <div className="flex items-center gap-0.5 shrink-0">
                  <button
                    type="button"
                    onClick={() => onToggleTrack(tr.id, { muted: !tr.muted })}
                    className={`p-0.5 rounded cursor-pointer ${
                      tr.muted ? "bg-rose-500/25 text-rose-300" : "text-slate-500 hover:text-slate-200"
                    }`}
                    title="Mute Track"
                  >
                    {tr.muted ? <VolumeX className="w-2.5 h-2.5" /> : <Volume2 className="w-2.5 h-2.5" />}
                  </button>
                  <button
                    type="button"
                    onClick={() => onToggleTrack(tr.id, { visible: !tr.visible })}
                    className={`p-0.5 rounded cursor-pointer ${
                      !tr.visible ? "bg-amber-500/25 text-amber-300" : "text-slate-500 hover:text-slate-200"
                    }`}
                    title="Toggle Track Visibility"
                  >
                    {tr.visible ? <Eye className="w-2.5 h-2.5" /> : <EyeOff className="w-2.5 h-2.5" />}
                  </button>
                  <button
                    type="button"
                    onClick={() => onToggleTrack(tr.id, { locked: !tr.locked })}
                    className={`p-0.5 rounded cursor-pointer ${
                      tr.locked ? "bg-cyan-500/25 text-cyan-300" : "text-slate-500 hover:text-slate-200"
                    }`}
                    title="Lock Track"
                  >
                    {tr.locked ? <Lock className="w-2.5 h-2.5" /> : <Unlock className="w-2.5 h-2.5" />}
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>

        {/* Scrollable Ruler + Multi-Track Lanes */}
        <div ref={scrollRef} className="flex-1 min-w-0 overflow-x-auto overflow-y-auto relative">
          <div className="relative" style={{ width: `${timelineWidthPx}px` }}>
            {/* Timecode Ruler */}
            <div
              onPointerDown={(e) => {
                const rect = e.currentTarget.getBoundingClientRect();
                onSeek(clientXToTime(e.clientX, rect));
                const onMove = (ev: PointerEvent) => onSeek(clientXToTime(ev.clientX, rect));
                const onUp = () => {
                  window.removeEventListener("pointermove", onMove);
                  window.removeEventListener("pointerup", onUp);
                };
                window.addEventListener("pointermove", onMove);
                window.addEventListener("pointerup", onUp);
              }}
              className="h-6 border-b border-white/10 bg-[#070c14] relative cursor-ew-resize sticky top-0 z-30"
            >
              {/* Shaded In/Out Work Area */}
              {timeline.in_point_sec != null && timeline.out_point_sec != null && timeline.out_point_sec > timeline.in_point_sec && (
                <div
                  className="absolute top-0 bottom-0 bg-cyan-400/18 border-x border-cyan-300/60 pointer-events-none"
                  style={{
                    left: `${timeline.in_point_sec * pxPerSec}px`,
                    width: `${(timeline.out_point_sec - timeline.in_point_sec) * pxPerSec}px`,
                  }}
                />
              )}

              {ticks.map((t) => (
                <div
                  key={t}
                  className="absolute top-0 bottom-0 border-l border-white/12 pl-1 text-[8.5px] font-mono text-slate-400 pointer-events-none"
                  style={{ left: `${t * pxPerSec}px` }}
                >
                  {formatSmpte(t, fps).slice(3, 8)}
                </div>
              ))}

              {/* Beat & Scene Cut Markers */}
              {timeline.markers.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  onClick={(e) => {
                    e.stopPropagation();
                    onSeek(m.time_sec);
                  }}
                  className="absolute bottom-0 -translate-x-1/2 w-2.5 h-2.5 rounded-t-sm cursor-pointer z-20"
                  style={{
                    left: `${m.time_sec * pxPerSec}px`,
                    backgroundColor: m.color || "#F43F5E",
                  }}
                  title={`${m.label} (${m.time_sec.toFixed(2)}s)`}
                />
              ))}
            </div>

            {/* Track Lanes */}
            <div className="divide-y divide-white/5 relative">
              {tracks.map((tr) => (
                <div
                  key={tr.id}
                  className="relative bg-[#050911] hover:bg-[#08101c]/70 transition-colors"
                  style={{ height: `${tr.height_px}px` }}
                >
                  {tr.id === "V2" && renderVideoTrackLane(1, tr)}
                  {tr.id === "V1" && renderVideoTrackLane(0, tr)}
                  {tr.id === "FX1" &&
                    renderOverlayBlocks(
                      timeline.motion_graphics,
                      "motion",
                      "rgba(217, 70, 239, 0.24)",
                      "rgba(232, 121, 249, 0.58)",
                      "#FAE8FF",
                      tr.locked
                    )}
                  {tr.id === "T1" &&
                    renderOverlayBlocks(
                      timeline.text_elements,
                      "text",
                      "rgba(245, 158, 11, 0.24)",
                      "rgba(251, 191, 36, 0.58)",
                      "#FEF3C7",
                      tr.locked
                    )}
                  {tr.id === "A1" &&
                    renderOverlayBlocks(
                      timeline.audio_items.filter((a) => a.kind === "voiceover"),
                      "audio",
                      "rgba(16, 185, 129, 0.24)",
                      "rgba(52, 211, 153, 0.58)",
                      "#D1FAE5",
                      tr.locked
                    )}
                  {tr.id === "A2" &&
                    renderOverlayBlocks(
                      timeline.audio_items.filter((a) => a.kind !== "voiceover"),
                      "audio",
                      "rgba(20, 184, 166, 0.22)",
                      "rgba(45, 212, 191, 0.58)",
                      "#CCFBF1",
                      tr.locked
                    )}
                </div>
              ))}
            </div>

            {/* Live Magnetic Snap Vertical Line */}
            {snapGuideSec != null && (
              <div
                className="absolute top-0 bottom-0 w-px bg-amber-300 shadow-[0_0_8px_#FCD34D] pointer-events-none z-40"
                style={{ left: `${snapGuideSec * pxPerSec}px` }}
              />
            )}

            {/* Glowing Crimson-Cyan Playhead Beam */}
            <div
              className="absolute top-0 bottom-0 w-[1.5px] bg-rose-400 shadow-[0_0_12px_rgba(244,63,94,0.9)] pointer-events-none z-40"
              style={{ left: `${playhead * pxPerSec}px` }}
            >
              <div className="w-3 h-3 -ml-[5.5px] bg-rose-400 rounded-b-sm shadow-[0_0_10px_rgba(244,63,94,0.95)]" />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};

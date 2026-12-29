import React, { useEffect, useRef, useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  ExternalLink,
  Pause,
  Pencil,
  Pipette,
  Play,
  Plus,
  Repeat,
  Send,
  Sparkles,
  X,
} from "lucide-react";
import type { DrawStroke, StoryboardCard, VideoAnalysisResult } from "../../types";
import { SandboxedWidgetFrame } from "../common/SandboxedWidgetFrame";
import { DrawOverLayer } from "./DrawOverLayer";

export type SafeZonePreset = "off" | "tiktok" | "reels" | "youtube";

interface CardContentProps {
  card: StoryboardCard;
  onPatch: (patch: {
    data_json?: Record<string, unknown>;
    annotations_json?: DrawStroke[];
    duration_secs?: number;
  }) => void;
  onCopyText?: (text: string) => void;
  onOpenExternal?: (url: string) => void;
  safeZone?: SafeZonePreset;
  videoAnalysis?: VideoAnalysisResult;
  onAnalyzeVideo?: (card: StoryboardCard) => void;
  onLaunchVideoPipeline?: (card: StoryboardCard) => void;
}

const SafeZoneHudOverlay: React.FC<{ preset?: SafeZonePreset }> = ({ preset }) => {
  if (!preset || preset === "off") return null;
  if (preset === "tiktok" || preset === "reels") {
    return (
      <div className="absolute inset-0 pointer-events-none z-10 overflow-hidden">
        {/* Top bar danger zone */}
        <div
          className="absolute top-0 inset-x-0 h-[11%] border-b border-dashed border-amber-400/55 flex items-center justify-center"
          style={{ backgroundColor: "rgba(245,158,11,0.10)" }}
        >
          <span className="text-[8px] font-mono uppercase tracking-wider text-amber-200/80">
            {preset === "tiktok" ? "TikTok Top UI" : "Reels Top UI"}
          </span>
        </div>
        {/* Right-side engagement icons danger column */}
        <div
          className="absolute right-0 top-[38%] bottom-[22%] w-[16%] border-l border-dashed border-rose-400/60 flex flex-col items-center justify-center gap-2"
          style={{ backgroundColor: "rgba(244,63,94,0.12)" }}
        >
          <span className="w-3.5 h-3.5 rounded-full border border-rose-300/60" />
          <span className="w-3.5 h-3.5 rounded-full border border-rose-300/60" />
          <span className="w-3.5 h-3.5 rounded-full border border-rose-300/60" />
        </div>
        {/* Bottom caption & audio marquee danger zone */}
        <div
          className="absolute bottom-0 inset-x-0 h-[22%] border-t border-dashed border-rose-400/60 px-2 py-1 flex flex-col justify-end"
          style={{ backgroundColor: "rgba(244,63,94,0.14)" }}
        >
          <div className="w-2/3 h-1.5 rounded bg-rose-300/35 mb-1" />
          <div className="w-1/2 h-1 rounded bg-rose-300/25 mb-1" />
          <span className="text-[8px] font-mono uppercase text-rose-200/80">
            Caption / Audio Safe Cutoff
          </span>
        </div>
      </div>
    );
  }
  return (
    <div className="absolute inset-0 pointer-events-none z-10 p-[5%]">
      <div className="w-full h-full border border-dashed border-cyan-400/55 relative">
        <div className="absolute inset-[5%] border border-dashed border-emerald-400/50">
          <span className="absolute top-1 left-1.5 text-[8px] font-mono text-emerald-300/80 bg-black/50 px-1 rounded">
            YT 16:9 Title Safe
          </span>
        </div>
      </div>
    </div>
  );
};

interface VideoNote {
  id: string;
  time: number;
  text: string;
}

export const StoryboardCardContent: React.FC<CardContentProps> = ({
  card,
  onPatch,
  onCopyText,
  onOpenExternal,
  safeZone = "off",
  videoAnalysis,
  onAnalyzeVideo,
  onLaunchVideoPipeline,
}) => {
  const [drawActive, setDrawActive] = useState(false);
  const [guide, setGuide] = useState<"none" | "9:16" | "16:9" | "1:1" | "thirds">(
    (card.data_json.guide as "none" | "9:16" | "16:9" | "1:1" | "thirds") || "none"
  );

  const handleGuideChange = (g: typeof guide) => {
    setGuide(g);
    onPatch({ data_json: { ...card.data_json, guide: g } });
  };

  // ---- 1. IMAGE REFERENCE CARD (+ Transparent Draw-Over & Framing Guides) ----
  if (card.card_type === "image") {
    const src = card.media_url || (card.data_json.url as string) || "";
    return (
      <div className="relative flex-1 min-h-0 bg-black/50 overflow-hidden flex items-center justify-center group">
        {src ? (
          <img
            src={src}
            alt={card.title}
            draggable={false}
            className="w-full h-full object-contain select-none"
          />
        ) : (
          <span className="text-xs opacity-50">No image asset linked</span>
        )}
        <SafeZoneHudOverlay preset={safeZone} />
        <DrawOverLayer
          strokes={card.annotations_json || []}
          active={drawActive}
          guide={guide}
          onGuideChange={handleGuideChange}
          onChange={(next) => onPatch({ annotations_json: next })}
        />
        <button
          onPointerDown={(e) => e.stopPropagation()}
          onClick={() => setDrawActive(!drawActive)}
          className="absolute bottom-2 right-2 z-20 flex items-center gap-1 px-2 py-1 rounded-lg border text-[10.5px] font-medium backdrop-blur-md cursor-pointer transition-all"
          style={{
            backgroundColor: drawActive ? "var(--accent)" : "rgba(9,9,11,0.78)",
            borderColor: drawActive ? "var(--accent)" : "rgba(255,255,255,0.16)",
            color: "#FFFFFF",
          }}
        >
          <Pencil className="w-3 h-3" />
          {drawActive ? "Done Drawing" : "Draw-Over"}
        </button>
      </div>
    );
  }

  // ---- 2. FRAME-ACCURATE VIDEO REFERENCE CARD (A-B Loop, Speed, Frame Step, Timestamp Notes, Draw-Over, AI Video Intel) ----
  if (card.card_type === "video") {
    return (
      <VideoReferenceBody
        card={card}
        drawActive={drawActive}
        setDrawActive={setDrawActive}
        guide={guide}
        onGuideChange={handleGuideChange}
        onPatch={onPatch}
        safeZone={safeZone}
        videoAnalysis={videoAnalysis}
        onAnalyzeVideo={onAnalyzeVideo}
        onLaunchVideoPipeline={onLaunchVideoPipeline}
      />
    );
  }

  // ---- 3. AUDIO / VOICEOVER WAVEFORM PLAYER CARD ----
  if (card.card_type === "audio") {
    return <AudioWaveformBody card={card} />;
  }

  // ---- 4. COLOR PALETTE SWATCH CARD WITH NATIVE EYEDROPPER ----
  if (card.card_type === "palette") {
    const swatches: string[] = Array.isArray(card.data_json.swatches)
      ? (card.data_json.swatches as string[])
      : Array.isArray(card.data_json.colors)
        ? (card.data_json.colors as string[])
        : ["#09090B", "#6366F1", "#22D3EE", "#F43F5E"];
    return (
      <PaletteBody
        swatches={swatches}
        onUpdate={(next) =>
          onPatch({ data_json: { ...card.data_json, swatches: next, colors: next } })
        }
        onCopyText={onCopyText}
      />
    );
  }

  // ---- 5. LIVE WEB-EMBED CARD ----
  if (card.card_type === "web") {
    return <WebEmbedBody card={card} onPatch={onPatch} onOpenExternal={onOpenExternal} />;
  }

  // ---- 5B. SANDBOXED INTERACTIVE WIDGET / MCP APP CARD ----
  if (card.card_type === "widget") {
    return (
      <div className="flex-1 min-h-0 overflow-hidden flex flex-col">
        <SandboxedWidgetFrame
          title={card.title}
          html={typeof card.data_json.html === "string" ? card.data_json.html : undefined}
          serverId={
            typeof card.data_json.server_id === "string" ? card.data_json.server_id : undefined
          }
          resourceUri={
            typeof card.data_json.resource_uri === "string"
              ? card.data_json.resource_uri
              : undefined
          }
          allowPinToStoryboard={false}
          defaultHeight={280}
          className="h-full border-0 rounded-none"
        />
      </div>
    );
  }

  // ---- 6. STRUCTURED SCRIPT / SHOT CARD ----
  if (card.card_type === "script") {
    return <ScriptShotBody card={card} onPatch={onPatch} />;
  }

  // ---- 7. MARKDOWN REFERENCE NOTE CARD ----
  return <NoteCardBody card={card} onPatch={onPatch} />;
};

const VideoReferenceBody: React.FC<{
  card: StoryboardCard;
  drawActive: boolean;
  setDrawActive: (v: boolean) => void;
  guide: "none" | "9:16" | "16:9" | "1:1" | "thirds";
  onGuideChange: (g: "none" | "9:16" | "16:9" | "1:1" | "thirds") => void;
  onPatch: CardContentProps["onPatch"];
  safeZone?: SafeZonePreset;
  videoAnalysis?: VideoAnalysisResult;
  onAnalyzeVideo?: (card: StoryboardCard) => void;
  onLaunchVideoPipeline?: (card: StoryboardCard) => void;
}> = ({
  card,
  drawActive,
  setDrawActive,
  guide,
  onGuideChange,
  onPatch,
  safeZone,
  videoAnalysis,
  onAnalyzeVideo,
  onLaunchVideoPipeline,
}) => {
  const videoRef = useRef<HTMLVideoElement>(null);
  const [playing, setPlaying] = useState(false);
  const [curTime, setCurTime] = useState(0);
  const [dur, setDur] = useState(0);
  const [fps, setFps] = useState(30);
  const [speed, setSpeed] = useState(1);
  const [loopA, setLoopA] = useState<number | null>(null);
  const [loopB, setLoopB] = useState<number | null>(null);
  const [loopOn, setLoopOn] = useState(false);
  const [noteInput, setNoteInput] = useState("");

  const notes: VideoNote[] = Array.isArray(card.data_json.video_notes)
    ? (card.data_json.video_notes as VideoNote[])
    : [];

  const src = card.media_url || (card.data_json.url as string) || "";

  const togglePlay = () => {
    const v = videoRef.current;
    if (!v) return;
    if (v.paused) {
      void v.play();
      setPlaying(true);
    } else {
      v.pause();
      setPlaying(false);
    }
  };

  const stepFrame = (delta: number) => {
    const v = videoRef.current;
    if (!v) return;
    v.pause();
    setPlaying(false);
    const next = Math.max(0, Math.min(v.duration || 9999, v.currentTime + delta / fps));
    v.currentTime = next;
    setCurTime(next);
  };

  const fmt = (t: number) => {
    const m = Math.floor(t / 60);
    const s = Math.floor(t % 60);
    const f = Math.floor((t % 1) * fps);
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}.${String(f).padStart(2, "0")}`;
  };

  return (
    <div className="flex-1 flex flex-col min-h-0 bg-black/75" onPointerDown={(e) => e.stopPropagation()}>
      <div className="relative flex-1 min-h-[120px] flex items-center justify-center overflow-hidden">
        {src ? (
          <video
            ref={videoRef}
            src={src}
            className="w-full h-full object-contain"
            onLoadedMetadata={(e) => setDur(e.currentTarget.duration || 0)}
            onTimeUpdate={(e) => {
              const t = e.currentTarget.currentTime;
              setCurTime(t);
              if (loopOn && loopA !== null && loopB !== null && loopB > loopA && t >= loopB) {
                e.currentTarget.currentTime = loopA;
              }
            }}
            onEnded={() => setPlaying(false)}
          />
        ) : (
          <span className="text-xs opacity-50">Import a local video file to stream natively</span>
        )}
        <SafeZoneHudOverlay preset={safeZone} />
        <DrawOverLayer
          strokes={card.annotations_json || []}
          active={drawActive}
          guide={guide}
          onGuideChange={onGuideChange}
          onChange={(next) => onPatch({ annotations_json: next })}
        />
      </div>

      {/* Frame-Accurate Transport Controls */}
      <div className="px-2.5 py-1.5 border-t space-y-1.5 text-[10.5px]" style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}>
        <input
          type="range"
          min={0}
          max={dur || 1}
          step={0.01}
          value={curTime}
          onChange={(e) => {
            const t = Number(e.target.value);
            if (videoRef.current) videoRef.current.currentTime = t;
            setCurTime(t);
          }}
          className="w-full h-1 accent-indigo-500 cursor-pointer"
        />

        <div className="flex flex-wrap items-center gap-1 font-mono">
          <button onClick={() => stepFrame(-1)} className="p-1 rounded hover:bg-white/10 cursor-pointer" title="-1 Frame">
            <ChevronLeft className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={togglePlay}
            className="p-1 rounded text-white cursor-pointer"
            style={{ backgroundColor: "var(--accent)" }}
          >
            {playing ? <Pause className="w-3 h-3" /> : <Play className="w-3 h-3" />}
          </button>
          <button onClick={() => stepFrame(1)} className="p-1 rounded hover:bg-white/10 cursor-pointer" title="+1 Frame">
            <ChevronRight className="w-3.5 h-3.5" />
          </button>

          <span className="px-1 text-[10px] opacity-80">{fmt(curTime)}</span>

          {/* Speed selector */}
          <select
            value={speed}
            onChange={(e) => {
              const sp = Number(e.target.value);
              setSpeed(sp);
              if (videoRef.current) videoRef.current.playbackRate = sp;
            }}
            className="bg-transparent border rounded px-1 py-0.5 text-[10px] outline-none"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Playback Speed"
          >
            {[0.25, 0.5, 1, 1.5, 2].map((s) => (
              <option key={s} value={s} className="bg-zinc-900">
                {s}x
              </option>
            ))}
          </select>

          <select
            value={fps}
            onChange={(e) => setFps(Number(e.target.value))}
            className="bg-transparent border rounded px-1 py-0.5 text-[10px] outline-none"
            style={{ borderColor: "var(--border-subtle)" }}
            title="Frame step rate"
          >
            {[24, 30, 60].map((f) => (
              <option key={f} value={f} className="bg-zinc-900">
                {f}fps
              </option>
            ))}
          </select>

          {/* A-B Loop Controls */}
          <button
            onClick={() => setLoopA(curTime)}
            className="px-1.5 py-0.5 rounded border text-[9.5px] cursor-pointer hover:bg-white/10"
            style={{ borderColor: loopA !== null ? "#22D3EE" : "var(--border-subtle)", color: loopA !== null ? "#22D3EE" : undefined }}
            title="Set Loop Start A"
          >
            A{loopA !== null ? `:${loopA.toFixed(1)}` : ""}
          </button>
          <button
            onClick={() => {
              setLoopB(curTime);
              setLoopOn(true);
            }}
            className="px-1.5 py-0.5 rounded border text-[9.5px] cursor-pointer hover:bg-white/10"
            style={{ borderColor: loopB !== null ? "#22D3EE" : "var(--border-subtle)", color: loopB !== null ? "#22D3EE" : undefined }}
            title="Set Loop End B"
          >
            B{loopB !== null ? `:${loopB.toFixed(1)}` : ""}
          </button>
          <button
            onClick={() => setLoopOn(!loopOn)}
            className="p-1 rounded cursor-pointer"
            style={{ color: loopOn ? "#10B981" : "var(--text-muted)" }}
            title="Toggle A-B Loop"
          >
            <Repeat className="w-3 h-3" />
          </button>

          <button
            onClick={() => setDrawActive(!drawActive)}
            className="ml-auto flex items-center gap-0.5 px-1.5 py-0.5 rounded border text-[10px] cursor-pointer"
            style={{
              backgroundColor: drawActive ? "var(--accent)" : "transparent",
              borderColor: drawActive ? "var(--accent)" : "var(--border-subtle)",
              color: drawActive ? "#FFF" : "var(--text-secondary)",
            }}
          >
            <Pencil className="w-2.5 h-2.5" />
            Draw
          </button>
        </div>

        {/* AI Video Intelligence & Automation Quick Strip */}
        {(onAnalyzeVideo || onLaunchVideoPipeline) && (
          <div className="flex flex-wrap items-center gap-1 pt-0.5">
            {onAnalyzeVideo && (
              <button
                onClick={() => onAnalyzeVideo(card)}
                className="flex items-center gap-1 px-2 py-0.5 rounded-md border text-[10px] font-semibold cursor-pointer transition-all hover:brightness-110"
                style={{
                  backgroundColor: "rgba(236,72,153,0.16)",
                  borderColor: "rgba(236,72,153,0.42)",
                  color: "#F9A8D4",
                }}
                title="Run FFmpeg Keyframes + AI Vision/9B Breakdown & Multi-Platform Captions"
              >
                <Sparkles className="w-2.5 h-2.5" />
                {videoAnalysis ? `AI Intel · Hook ${videoAnalysis.hook_score}` : "AI Analyze Video"}
              </button>
            )}
            {onLaunchVideoPipeline && (
              <button
                onClick={() => onLaunchVideoPipeline(card)}
                className="flex items-center gap-1 px-2 py-0.5 rounded-md border text-[10px] font-semibold cursor-pointer transition-all hover:brightness-110"
                style={{
                  backgroundColor: "rgba(16,185,129,0.16)",
                  borderColor: "rgba(16,185,129,0.42)",
                  color: "#6EE7B7",
                }}
                title="Analyze Video → Generate Multi-Platform Captions → Human Taste Review → Stage & Post"
              >
                <Send className="w-2.5 h-2.5" />
                Review &amp; Post
              </button>
            )}
            {videoAnalysis && videoAnalysis.keyframes.length > 0 && (
              <div className="ml-auto flex items-center gap-0.5">
                {videoAnalysis.keyframes.slice(0, 5).map((kf, i) => (
                  <button
                    key={kf.asset_hash + i}
                    onClick={() => {
                      if (videoRef.current) videoRef.current.currentTime = kf.timestamp_secs;
                      setCurTime(kf.timestamp_secs);
                    }}
                    className="w-4 h-3 rounded-sm overflow-hidden border border-white/25 hover:scale-125 transition-transform cursor-pointer"
                    title={`Seek to ${kf.label} (${kf.timestamp_secs.toFixed(1)}s)`}
                  >
                    <img src={kf.media_url} alt={kf.label} className="w-full h-full object-cover" />
                  </button>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Timestamped Notes */}
        <div className="flex items-center gap-1">
          <input
            value={noteInput}
            onChange={(e) => setNoteInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && noteInput.trim()) {
                const next = [...notes, { id: `vn-${Date.now()}`, time: curTime, text: noteInput.trim() }];
                onPatch({ data_json: { ...card.data_json, video_notes: next } });
                setNoteInput("");
              }
            }}
            placeholder={`Add note @ ${fmt(curTime)}...`}
            className="flex-1 bg-transparent border rounded px-2 py-0.5 text-[10.5px] outline-none"
            style={{ borderColor: "var(--border-subtle)" }}
          />
        </div>
        {notes.length > 0 && (
          <div className="flex flex-wrap gap-1 max-h-14 overflow-y-auto">
            {notes.map((n) => (
              <button
                key={n.id}
                onClick={() => {
                  if (videoRef.current) videoRef.current.currentTime = n.time;
                  setCurTime(n.time);
                }}
                className="flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/5 hover:bg-indigo-500/20 text-[10px] cursor-pointer"
              >
                <span className="font-mono text-cyan-400">{fmt(n.time)}</span>
                <span className="truncate max-w-[120px]">{n.text}</span>
              </button>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};

const AudioWaveformBody: React.FC<{ card: StoryboardCard }> = ({ card }) => {
  const audioRef = useRef<HTMLAudioElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [playing, setPlaying] = useState(false);
  const [curTime, setCurTime] = useState(0);
  const [dur, setDur] = useState(0);
  const [peaks, setPeaks] = useState<number[]>([]);

  const src = card.media_url || "";

  useEffect(() => {
    if (!src) return;
    let cancelled = false;
    (async () => {
      try {
        const res = await fetch(src);
        const arr = await res.arrayBuffer();
        const actx = new AudioContext();
        const decoded = await actx.decodeAudioData(arr);
        const chan = decoded.getChannelData(0);
        const bars = 64;
        const step = Math.max(1, Math.floor(chan.length / bars));
        const out: number[] = [];
        for (let i = 0; i < bars; i++) {
          let peak = 0;
          for (let j = 0; j < step; j++) {
            const v = Math.abs(chan[i * step + j] || 0);
            if (v > peak) peak = v;
          }
          out.push(peak);
        }
        await actx.close();
        if (!cancelled) setPeaks(out);
      } catch {
        // Fallback synthetic waveform bars if codec decode unavailable
        if (!cancelled) setPeaks(Array.from({ length: 48 }, (_, i) => 0.25 + Math.abs(Math.sin(i * 0.45)) * 0.65));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [src]);

  useEffect(() => {
    const cvs = canvasRef.current;
    if (!cvs || peaks.length === 0) return;
    const ctx = cvs.getContext("2d");
    if (!ctx) return;
    const w = cvs.width;
    const h = cvs.height;
    ctx.clearRect(0, 0, w, h);
    const progress = dur > 0 ? curTime / dur : 0;
    const bw = w / peaks.length;
    peaks.forEach((p, i) => {
      const bh = Math.max(4, p * (h - 10));
      const played = i / peaks.length <= progress;
      ctx.fillStyle = played ? "#22D3EE" : "rgba(148,163,184,0.35)";
      ctx.fillRect(i * bw + 1, (h - bh) / 2, Math.max(2, bw - 2), bh);
    });
  }, [peaks, curTime, dur]);

  return (
    <div className="flex-1 p-3 flex flex-col justify-between gap-2" onPointerDown={(e) => e.stopPropagation()}>
      <audio
        ref={audioRef}
        src={src}
        onLoadedMetadata={(e) => setDur(e.currentTarget.duration || 0)}
        onTimeUpdate={(e) => setCurTime(e.currentTarget.currentTime)}
        onEnded={() => setPlaying(false)}
      />
      <canvas
        ref={canvasRef}
        width={300}
        height={72}
        onClick={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          const frac = (e.clientX - rect.left) / rect.width;
          if (audioRef.current && dur > 0) {
            audioRef.current.currentTime = frac * dur;
            setCurTime(frac * dur);
          }
        }}
        className="w-full h-20 rounded-xl border cursor-pointer"
        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
      />
      <div className="flex items-center justify-between">
        <button
          onClick={() => {
            if (!audioRef.current) return;
            if (audioRef.current.paused) {
              void audioRef.current.play();
              setPlaying(true);
            } else {
              audioRef.current.pause();
              setPlaying(false);
            }
          }}
          className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
          style={{ backgroundColor: "var(--accent)" }}
        >
          {playing ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
          {playing ? "Pause VO" : "Play VO"}
        </button>
        <span className="font-mono text-xs" style={{ color: "var(--text-muted)" }}>
          {curTime.toFixed(1)}s / {dur.toFixed(1)}s
        </span>
      </div>
    </div>
  );
};

const PaletteBody: React.FC<{
  swatches: string[];
  onUpdate: (next: string[]) => void;
  onCopyText?: (t: string) => void;
}> = ({ swatches, onUpdate, onCopyText }) => {
  const [hexInput, setHexInput] = useState("#6366F1");

  const pickWithEyeDropper = async () => {
    const EyeDropperCtor = (
      window as unknown as { EyeDropper?: new () => { open: () => Promise<{ sRGBHex: string }> } }
    ).EyeDropper;
    if (!EyeDropperCtor) return;
    try {
      const res = await new EyeDropperCtor().open();
      if (res?.sRGBHex) {
        const up = res.sRGBHex.toUpperCase();
        if (!swatches.includes(up)) onUpdate([...swatches, up]);
        onCopyText?.(up);
      }
    } catch {
      // user cancelled eyedropper
    }
  };

  return (
    <div className="flex-1 p-3 flex flex-col gap-2.5 overflow-y-auto" onPointerDown={(e) => e.stopPropagation()}>
      <div className="grid grid-cols-3 gap-2">
        {swatches.map((hex, idx) => (
          <div
            key={`${hex}-${idx}`}
            className="group relative rounded-xl border overflow-hidden cursor-pointer"
            style={{ borderColor: "var(--border-subtle)" }}
            onClick={() => onCopyText?.(hex)}
            title="Click to copy hex"
          >
            <div className="h-11 w-full" style={{ backgroundColor: hex }} />
            <div className="px-1.5 py-1 flex items-center justify-between font-mono text-[10px]" style={{ backgroundColor: "var(--bg-canvas)" }}>
              <span>{hex}</span>
              <Copy className="w-2.5 h-2.5 opacity-40 group-hover:opacity-100" />
            </div>
            <button
              onClick={(e) => {
                e.stopPropagation();
                onUpdate(swatches.filter((_, i) => i !== idx));
              }}
              className="opacity-0 group-hover:opacity-100 absolute top-1 right-1 w-4 h-4 rounded-full bg-black/70 text-white flex items-center justify-center cursor-pointer"
            >
              <X className="w-2.5 h-2.5" />
            </button>
          </div>
        ))}
      </div>

      <div className="flex items-center gap-1.5 mt-auto pt-1">
        <input
          type="color"
          value={hexInput}
          onChange={(e) => setHexInput(e.target.value.toUpperCase())}
          className="w-7 h-7 rounded cursor-pointer bg-transparent"
        />
        <input
          value={hexInput}
          onChange={(e) => setHexInput(e.target.value)}
          className="flex-1 px-2 py-1 rounded-lg border font-mono text-xs outline-none"
          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
        />
        <button
          onClick={() => {
            if (/^#[0-9a-fA-F]{3,8}$/.test(hexInput.trim())) {
              onUpdate([...swatches, hexInput.trim().toUpperCase()]);
            }
          }}
          className="p-1.5 rounded-lg text-white cursor-pointer"
          style={{ backgroundColor: "var(--accent)" }}
          title="Add swatch"
        >
          <Plus className="w-3.5 h-3.5" />
        </button>
        <button
          onClick={() => void pickWithEyeDropper()}
          className="p-1.5 rounded-lg border hover:bg-white/10 cursor-pointer"
          style={{ borderColor: "var(--border-subtle)", color: "#22D3EE" }}
          title="Sample any color from screen (Eyedropper)"
        >
          <Pipette className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};

const WebEmbedBody: React.FC<{
  card: StoryboardCard;
  onPatch: CardContentProps["onPatch"];
  onOpenExternal?: (url: string) => void;
}> = ({ card, onPatch, onOpenExternal }) => {
  const [url, setUrl] = useState((card.data_json.url as string) || "https://example.com");
  const activeUrl = (card.data_json.url as string) || "https://example.com";

  return (
    <div className="flex-1 flex flex-col min-h-0" onPointerDown={(e) => e.stopPropagation()}>
      <div className="px-2 py-1 border-b flex items-center gap-1.5" style={{ borderColor: "var(--border-subtle)" }}>
        <input
          value={url}
          onChange={(e) => setUrl(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              const norm = url.startsWith("http") ? url : `https://${url}`;
              onPatch({ data_json: { ...card.data_json, url: norm } });
            }
          }}
          className="flex-1 bg-transparent font-mono text-[10.5px] outline-none"
        />
        <button
          onClick={() => onOpenExternal?.(activeUrl)}
          className="p-1 rounded hover:bg-white/10 cursor-pointer opacity-70 hover:opacity-100"
          title="Open externally"
        >
          <ExternalLink className="w-3 h-3" />
        </button>
      </div>
      <iframe
        src={activeUrl}
        title={card.title}
        className="flex-1 w-full bg-white"
        sandbox="allow-scripts allow-same-origin allow-popups allow-forms"
      />
    </div>
  );
};

const ScriptShotBody: React.FC<{
  card: StoryboardCard;
  onPatch: CardContentProps["onPatch"];
}> = ({ card, onPatch }) => {
  const [scene, setScene] = useState((card.data_json.scene as string) || "01");
  const [shotType, setShotType] = useState((card.data_json.shot_type as string) || "B-Roll");
  const [visual, setVisual] = useState((card.data_json.visual as string) || "");
  const [dialogue, setDialogue] = useState((card.data_json.dialogue as string) || "");
  const [status, setStatus] = useState((card.data_json.status as string) || "drafting");

  const save = (overrides?: Partial<Record<string, string>>) => {
    onPatch({
      data_json: {
        ...card.data_json,
        scene: overrides?.scene ?? scene,
        shot_type: overrides?.shot_type ?? shotType,
        visual: overrides?.visual ?? visual,
        dialogue: overrides?.dialogue ?? dialogue,
        status: overrides?.status ?? status,
      },
    });
  };

  return (
    <div className="flex-1 p-3 flex flex-col gap-2 text-xs overflow-y-auto" onPointerDown={(e) => e.stopPropagation()}>
      <div className="flex items-center gap-1.5">
        <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/20 text-indigo-300">
          SC
        </span>
        <input
          value={scene}
          onChange={(e) => setScene(e.target.value)}
          onBlur={() => save()}
          className="w-10 font-mono text-xs bg-transparent border rounded px-1 py-0.5 outline-none"
          style={{ borderColor: "var(--border-subtle)" }}
        />
        <input
          value={shotType}
          onChange={(e) => setShotType(e.target.value)}
          onBlur={() => save()}
          placeholder="Shot Type"
          className="flex-1 text-xs bg-transparent border rounded px-2 py-0.5 outline-none"
          style={{ borderColor: "var(--border-subtle)" }}
        />
        <select
          value={status}
          onChange={(e) => {
            setStatus(e.target.value);
            save({ status: e.target.value });
          }}
          className="text-[10.5px] font-mono rounded border px-1.5 py-0.5 outline-none"
          style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
        >
          <option value="idea">Idea</option>
          <option value="drafting">Draft</option>
          <option value="ready">Ready</option>
          <option value="shot">Shot ✓</option>
        </select>
      </div>
      <textarea
        value={visual}
        onChange={(e) => setVisual(e.target.value)}
        onBlur={() => save()}
        rows={3}
        placeholder="Visual action / framing notes..."
        className="w-full rounded-lg border p-2 text-[11.5px] outline-none resize-none"
        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
      />
      <textarea
        value={dialogue}
        onChange={(e) => setDialogue(e.target.value)}
        onBlur={() => save()}
        rows={2}
        placeholder="Dialogue / Voiceover script..."
        className="w-full rounded-lg border p-2 text-[11.5px] italic outline-none resize-none"
        style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
      />
    </div>
  );
};

const NoteCardBody: React.FC<{
  card: StoryboardCard;
  onPatch: CardContentProps["onPatch"];
}> = ({ card, onPatch }) => {
  const [body, setBody] = useState((card.data_json.body as string) || "");
  return (
    <div className="flex-1 p-2.5 flex flex-col" onPointerDown={(e) => e.stopPropagation()}>
      <textarea
        value={body}
        onChange={(e) => setBody(e.target.value)}
        onBlur={() => onPatch({ data_json: { ...card.data_json, body } })}
        placeholder="Director notes, checklists, reference links..."
        className="flex-1 w-full bg-transparent text-xs font-mono leading-relaxed outline-none resize-none"
      />
    </div>
  );
};

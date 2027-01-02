import React, { useEffect, useRef, useState } from "react";
import { RotateCcw } from "lucide-react";
import type { ScopesFrameSample } from "./WebGlMonitor";

type ScopeMode = "parade" | "waveform" | "vectorscope" | "histogram";

interface ScopesProps {
  sample: ScopesFrameSample | null;
}

/**
 * Broadcast-grade Real-Time Lumetri Scopes (RGB Parade, Luma Waveform 0-100 IRE,
 * Color Vectorscope with Skin-Tone I-Line, and RGB Histogram) drawn from GPU WebGL2 frame samples.
 */
export const LumetriScopesCanvas: React.FC<ScopesProps> = ({ sample }) => {
  const [mode, setMode] = useState<ScopeMode>("parade");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const W = canvas.width;
    const H = canvas.height;
    ctx.fillStyle = "#04080f";
    ctx.fillRect(0, 0, W, H);

    // Draw IRE graticule lines
    ctx.strokeStyle = "rgba(148, 163, 184, 0.14)";
    ctx.lineWidth = 1;
    if (mode !== "vectorscope") {
      for (let i = 1; i <= 4; i++) {
        const y = Math.round((H * i) / 5);
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(W, y);
        ctx.stroke();
      }
      ctx.fillStyle = "rgba(148, 163, 184, 0.42)";
      ctx.font = "9px JetBrains Mono, monospace";
      ctx.fillText("100 IRE", 4, 10);
      ctx.fillText("50", 4, H / 2 - 2);
      ctx.fillText("0", 4, H - 3);
    } else {
      const cx = W / 2;
      const cy = H / 2;
      const r = Math.min(W, H) * 0.44;
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      ctx.stroke();
      ctx.beginPath();
      ctx.arc(cx, cy, r * 0.5, 0, Math.PI * 2);
      ctx.stroke();
      // Skin-tone I-line (~123° standard Rec.709 angle)
      ctx.strokeStyle = "rgba(251, 146, 60, 0.45)";
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.lineTo(cx - r * 0.54, cy - r * 0.84);
      ctx.stroke();
    }

    if (!sample || sample.data.length === 0) {
      ctx.fillStyle = "rgba(148, 163, 184, 0.45)";
      ctx.font = "10px Inter, sans-serif";
      ctx.textAlign = "center";
      ctx.fillText("Import / scrub video to drive live Lumetri scopes", W / 2, H / 2 + 3);
      ctx.textAlign = "left";
      return;
    }

    const { data, width: sw, height: sh } = sample;

    if (mode === "parade") {
      const third = W / 3;
      const colors = ["rgba(248, 113, 113, 0.28)", "rgba(74, 222, 128, 0.28)", "rgba(96, 165, 250, 0.28)"];
      for (let ch = 0; ch < 3; ch++) {
        ctx.fillStyle = colors[ch];
        const xOff = ch * third;
        for (let x = 0; x < sw; x += 2) {
          const px = Math.floor(xOff + (x / sw) * third);
          for (let y = 0; y < sh; y += 2) {
            const val = data[(y * sw + x) * 4 + ch];
            const py = H - 1 - Math.floor((val / 255) * (H - 4)) - 2;
            ctx.fillRect(px, py, 1.6, 1.6);
          }
        }
      }
    } else if (mode === "waveform") {
      ctx.fillStyle = "rgba(34, 211, 238, 0.30)";
      for (let x = 0; x < sw; x++) {
        const px = Math.floor((x / sw) * W);
        for (let y = 0; y < sh; y += 2) {
          const idx = (y * sw + x) * 4;
          const luma = 0.2126 * data[idx] + 0.7152 * data[idx + 1] + 0.0722 * data[idx + 2];
          const py = H - 1 - Math.floor((luma / 255) * (H - 4)) - 2;
          ctx.fillRect(px, py, 1.8, 1.8);
        }
      }
    } else if (mode === "vectorscope") {
      const cx = W / 2;
      const cy = H / 2;
      const r = Math.min(W, H) * 0.44;
      for (let y = 0; y < sh; y += 2) {
        for (let x = 0; x < sw; x += 2) {
          const idx = (y * sw + x) * 4;
          const R = data[idx] / 255;
          const G = data[idx + 1] / 255;
          const B = data[idx + 2] / 255;
          const cb = -0.1687 * R - 0.3313 * G + 0.5 * B;
          const cr = 0.5 * R - 0.4187 * G - 0.0813 * B;
          const px = cx + cb * r * 1.9;
          const py = cy - cr * r * 1.9;
          ctx.fillStyle = `rgba(${data[idx]}, ${data[idx + 1]}, ${data[idx + 2]}, 0.45)`;
          ctx.fillRect(px, py, 2, 2);
        }
      }
    } else {
      // RGB Histogram
      const bins = 64;
      const rB = new Uint32Array(bins);
      const gB = new Uint32Array(bins);
      const bB = new Uint32Array(bins);
      for (let i = 0; i < data.length; i += 4) {
        rB[(data[i] * (bins - 1)) >> 8]++;
        gB[(data[i + 1] * (bins - 1)) >> 8]++;
        bB[(data[i + 2] * (bins - 1)) >> 8]++;
      }
      let maxV = 1;
      for (let i = 0; i < bins; i++) {
        maxV = Math.max(maxV, rB[i], gB[i], bB[i]);
      }
      const drawHist = (arr: Uint32Array, fill: string, stroke: string) => {
        ctx.beginPath();
        ctx.moveTo(0, H);
        for (let i = 0; i < bins; i++) {
          const x = (i / (bins - 1)) * W;
          const y = H - (arr[i] / maxV) * (H - 8);
          ctx.lineTo(x, y);
        }
        ctx.lineTo(W, H);
        ctx.closePath();
        ctx.fillStyle = fill;
        ctx.fill();
        ctx.strokeStyle = stroke;
        ctx.lineWidth = 1.2;
        ctx.stroke();
      };
      drawHist(rB, "rgba(248,113,113,0.22)", "#F87171");
      drawHist(gB, "rgba(74,222,128,0.22)", "#4ADE80");
      drawHist(bB, "rgba(96,165,250,0.22)", "#60A5FA");
    }
  }, [sample, mode]);

  return (
    <div className="rounded-xl border border-white/10 bg-[#050a12] overflow-hidden">
      <div className="px-2 py-1 border-b border-white/8 flex items-center justify-between gap-1">
        <span className="text-[9.5px] font-mono uppercase tracking-wider text-cyan-300">
          Lumetri Scopes
        </span>
        <div className="flex items-center gap-0.5">
          {(
            [
              ["parade", "Parade"],
              ["waveform", "Luma"],
              ["vectorscope", "Vector"],
              ["histogram", "Hist"],
            ] as const
          ).map(([id, lbl]) => (
            <button
              key={id}
              type="button"
              onClick={() => setMode(id)}
              className="px-1.5 py-0.5 rounded text-[9px] font-mono cursor-pointer transition-colors"
              style={{
                backgroundColor: mode === id ? "rgba(34,211,238,0.2)" : "transparent",
                color: mode === id ? "#67E8F9" : "#94A3B8",
              }}
            >
              {lbl}
            </button>
          ))}
        </div>
      </div>
      <canvas ref={canvasRef} width={300} height={116} className="w-full h-[112px] block" />
    </div>
  );
};

interface ColorWheelProps {
  label: string;
  rgb: [number, number, number];
  mode: "lift" | "gamma" | "gain";
  onChange: (rgb: [number, number, number]) => void;
}

/**
 * Interactive DaVinci/Lumetri 3-Way Color Wheel (drag puck to push Shadows/Midtones/Highlights RGB).
 */
export const ColorWheelControl: React.FC<ColorWheelProps> = ({ label, rgb, mode, onChange }) => {
  const wheelRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);

  const neutral = mode === "lift" ? 0 : 1;
  const scale = mode === "lift" ? 0.35 : 0.65;

  // Map current RGB offset back to 2D wheel puck coordinates (-1..1)
  const dr = (rgb[0] - neutral) / scale;
  const dg = (rgb[1] - neutral) / scale;
  const db = (rgb[2] - neutral) / scale;
  const puckX = Math.max(-0.88, Math.min(0.88, dr * 0.85 - dg * 0.42 - db * 0.42));
  const puckY = Math.max(-0.88, Math.min(0.88, db * 0.78 - dg * 0.78));

  const updateFromClient = (clientX: number, clientY: number) => {
    const rect = wheelRef.current?.getBoundingClientRect();
    if (!rect) return;
    let nx = ((clientX - rect.left) / rect.width) * 2 - 1;
    let ny = ((clientY - rect.top) / rect.height) * 2 - 1;
    const dist = Math.hypot(nx, ny);
    if (dist > 0.92) {
      nx = (nx / dist) * 0.92;
      ny = (ny / dist) * 0.92;
    }
    const rOff = nx * 0.95;
    const gOff = -nx * 0.45 - ny * 0.75;
    const bOff = -nx * 0.45 + ny * 0.75;
    const clampVal = (v: number) =>
      mode === "lift"
        ? Math.max(-0.45, Math.min(0.45, Math.round(v * 100) / 100))
        : Math.max(0.45, Math.min(1.9, Math.round(v * 100) / 100));
    onChange([
      clampVal(neutral + rOff * scale),
      clampVal(neutral + gOff * scale),
      clampVal(neutral + bOff * scale),
    ]);
  };

  useEffect(() => {
    if (!dragging) return;
    const onMove = (e: PointerEvent) => updateFromClient(e.clientX, e.clientY);
    const onUp = () => setDragging(false);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  });

  const isModified =
    Math.abs(rgb[0] - neutral) > 0.015 ||
    Math.abs(rgb[1] - neutral) > 0.015 ||
    Math.abs(rgb[2] - neutral) > 0.015;

  return (
    <div className="flex flex-col items-center gap-1">
      <div className="flex items-center gap-1">
        <span className="text-[9.5px] font-mono uppercase text-slate-300">{label}</span>
        {isModified && (
          <button
            type="button"
            onClick={() => onChange([neutral, neutral, neutral])}
            className="text-slate-400 hover:text-cyan-300 cursor-pointer"
            title={`Reset ${label}`}
          >
            <RotateCcw className="w-2.5 h-2.5" />
          </button>
        )}
      </div>
      <div
        ref={wheelRef}
        onPointerDown={(e) => {
          e.preventDefault();
          setDragging(true);
          updateFromClient(e.clientX, e.clientY);
        }}
        onDoubleClick={() => onChange([neutral, neutral, neutral])}
        className="w-[74px] h-[74px] rounded-full relative cursor-crosshair border border-white/20 shadow-inner"
        style={{
          background:
            "radial-gradient(circle, rgba(15,23,42,0.85) 0%, rgba(15,23,42,0.12) 66%), conic-gradient(from 0deg, #ef4444, #eab308, #22c55e, #06b6d4, #3b82f6, #a855f7, #ef4444)",
        }}
        title={`Drag to shift ${label} RGB · Double-click to reset`}
      >
        {/* Crosshair */}
        <div className="absolute left-1/2 top-2 bottom-2 w-px bg-white/15 pointer-events-none" />
        <div className="absolute top-1/2 left-2 right-2 h-px bg-white/15 pointer-events-none" />
        {/* Draggable Puck */}
        <div
          className="absolute w-3 h-3 rounded-full border-2 border-white bg-cyan-400 shadow-[0_0_8px_rgba(34,211,238,0.9)] pointer-events-none"
          style={{
            left: `${50 + puckX * 44}%`,
            top: `${50 + puckY * 44}%`,
            transform: "translate(-50%, -50%)",
          }}
        />
      </div>
    </div>
  );
};

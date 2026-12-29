import React, { useRef, useState } from "react";
import { ArrowUpRight, Eraser, Frame, Pencil, Square, Undo2 } from "lucide-react";
import type { DrawStroke } from "../../types";

interface DrawOverLayerProps {
  strokes: DrawStroke[];
  active: boolean;
  guide: "none" | "9:16" | "16:9" | "1:1" | "thirds";
  onGuideChange: (g: "none" | "9:16" | "16:9" | "1:1" | "thirds") => void;
  onChange: (next: DrawStroke[]) => void;
}

const COLORS = ["#F43F5E", "#22D3EE", "#FACC15", "#10B981", "#FFFFFF", "#A855F7"];

export const DrawOverLayer: React.FC<DrawOverLayerProps> = ({
  strokes,
  active,
  guide,
  onGuideChange,
  onChange,
}) => {
  const svgRef = useRef<SVGSVGElement>(null);
  const [tool, setTool] = useState<"pen" | "arrow" | "rect">("arrow");
  const [color, setColor] = useState("#F43F5E");
  const [draft, setDraft] = useState<DrawStroke | null>(null);

  const getRelPoint = (e: React.PointerEvent<SVGSVGElement>) => {
    const rect = svgRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return { x: 0, y: 0 };
    return {
      x: ((e.clientX - rect.left) / rect.width) * 1000,
      y: ((e.clientY - rect.top) / rect.height) * 1000,
    };
  };

  const onPointerDown = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!active) return;
    e.stopPropagation();
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
    const pt = getRelPoint(e);
    setDraft({
      id: `st-${Date.now()}`,
      tool,
      color,
      width: 5,
      points: [pt, pt],
    });
  };

  const onPointerMove = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!active || !draft) return;
    e.stopPropagation();
    const pt = getRelPoint(e);
    if (draft.tool === "pen") {
      setDraft({ ...draft, points: [...draft.points, pt] });
    } else {
      setDraft({ ...draft, points: [draft.points[0], pt] });
    }
  };

  const onPointerUp = (e: React.PointerEvent<SVGSVGElement>) => {
    if (!active || !draft) return;
    e.stopPropagation();
    onChange([...strokes, draft]);
    setDraft(null);
  };

  const renderStroke = (s: DrawStroke) => {
    if (s.points.length < 2) return null;
    if (s.tool === "pen") {
      const d = s.points.map((p, i) => `${i === 0 ? "M" : "L"} ${p.x} ${p.y}`).join(" ");
      return (
        <path
          key={s.id}
          d={d}
          fill="none"
          stroke={s.color}
          strokeWidth={s.width}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      );
    }
    const p0 = s.points[0];
    const p1 = s.points[s.points.length - 1];
    if (s.tool === "rect") {
      const x = Math.min(p0.x, p1.x);
      const y = Math.min(p0.y, p1.y);
      const w = Math.abs(p1.x - p0.x);
      const h = Math.abs(p1.y - p0.y);
      return (
        <rect
          key={s.id}
          x={x}
          y={y}
          width={w}
          height={h}
          fill="none"
          stroke={s.color}
          strokeWidth={s.width}
          rx={6}
        />
      );
    }
    // Arrow with crisp head
    const angle = Math.atan2(p1.y - p0.y, p1.x - p0.x);
    const headLen = 28;
    const h1x = p1.x - headLen * Math.cos(angle - Math.PI / 6);
    const h1y = p1.y - headLen * Math.sin(angle - Math.PI / 6);
    const h2x = p1.x - headLen * Math.cos(angle + Math.PI / 6);
    const h2y = p1.y - headLen * Math.sin(angle + Math.PI / 6);
    return (
      <g key={s.id}>
        <line
          x1={p0.x}
          y1={p0.y}
          x2={p1.x}
          y2={p1.y}
          stroke={s.color}
          strokeWidth={s.width}
          strokeLinecap="round"
        />
        <polyline
          points={`${h1x},${h1y} ${p1.x},${p1.y} ${h2x},${h2y}`}
          fill="none"
          stroke={s.color}
          strokeWidth={s.width}
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </g>
    );
  };

  return (
    <>
      <svg
        ref={svgRef}
        viewBox="0 0 1000 1000"
        preserveAspectRatio="none"
        className={`absolute inset-0 w-full h-full z-10 ${
          active ? "cursor-crosshair pointer-events-auto" : "pointer-events-none"
        }`}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
      >
        {/* Framing Safe-Zone Guides */}
        {guide === "9:16" && (
          <g stroke="rgba(34,211,238,0.75)" strokeWidth="2.5" strokeDasharray="10 8" fill="none">
            <rect x="218" y="20" width="564" height="960" />
            <line x1="218" y1="140" x2="782" y2="140" stroke="rgba(244,63,94,0.6)" />
            <line x1="218" y1="780" x2="782" y2="780" stroke="rgba(244,63,94,0.6)" />
          </g>
        )}
        {guide === "16:9" && (
          <rect
            x="20"
            y="218"
            width="960"
            height="564"
            stroke="rgba(34,211,238,0.8)"
            strokeWidth="2.5"
            strokeDasharray="10 8"
            fill="none"
          />
        )}
        {guide === "1:1" && (
          <rect
            x="150"
            y="150"
            width="700"
            height="700"
            stroke="rgba(168,85,247,0.85)"
            strokeWidth="2.5"
            strokeDasharray="10 8"
            fill="none"
          />
        )}
        {guide === "thirds" && (
          <g stroke="rgba(255,255,255,0.45)" strokeWidth="2" strokeDasharray="6 6">
            <line x1="333" y1="0" x2="333" y2="1000" />
            <line x1="666" y1="0" x2="666" y2="1000" />
            <line x1="0" y1="333" x2="1000" y2="333" />
            <line x1="0" y1="666" x2="1000" y2="666" />
          </g>
        )}

        {strokes.map(renderStroke)}
        {draft && renderStroke(draft)}
      </svg>

      {/* Floating Draw-Over Mini Toolbar */}
      {active && (
        <div
          className="absolute top-2 left-2 right-2 z-20 flex flex-wrap items-center gap-1 px-2 py-1 rounded-xl border text-[10.5px] backdrop-blur-md"
          style={{
            backgroundColor: "rgba(9,9,11,0.86)",
            borderColor: "var(--accent-border)",
          }}
          onPointerDown={(e) => e.stopPropagation()}
        >
          <button
            onClick={() => setTool("pen")}
            className={`p-1 rounded cursor-pointer ${tool === "pen" ? "bg-indigo-500 text-white" : "text-zinc-300 hover:bg-white/10"}`}
            title="Freehand sketch"
          >
            <Pencil className="w-3 h-3" />
          </button>
          <button
            onClick={() => setTool("arrow")}
            className={`p-1 rounded cursor-pointer ${tool === "arrow" ? "bg-indigo-500 text-white" : "text-zinc-300 hover:bg-white/10"}`}
            title="Arrow callout"
          >
            <ArrowUpRight className="w-3 h-3" />
          </button>
          <button
            onClick={() => setTool("rect")}
            className={`p-1 rounded cursor-pointer ${tool === "rect" ? "bg-indigo-500 text-white" : "text-zinc-300 hover:bg-white/10"}`}
            title="Framing box"
          >
            <Square className="w-3 h-3" />
          </button>

          <div className="w-px h-3.5 bg-white/15 mx-0.5" />

          {COLORS.map((c) => (
            <button
              key={c}
              onClick={() => setColor(c)}
              className="w-3.5 h-3.5 rounded-full cursor-pointer"
              style={{
                backgroundColor: c,
                outline: color === c ? "2px solid white" : "none",
                outlineOffset: 1,
              }}
            />
          ))}

          <div className="w-px h-3.5 bg-white/15 mx-0.5" />

          <span className="flex items-center gap-0.5 text-zinc-400">
            <Frame className="w-3 h-3" />
            <select
              value={guide}
              onChange={(e) => onGuideChange(e.target.value as typeof guide)}
              className="bg-transparent text-zinc-200 outline-none text-[10px] font-mono cursor-pointer"
            >
              <option value="none" className="bg-zinc-900">No Guide</option>
              <option value="9:16" className="bg-zinc-900">9:16 Safe</option>
              <option value="16:9" className="bg-zinc-900">16:9</option>
              <option value="1:1" className="bg-zinc-900">1:1</option>
              <option value="thirds" className="bg-zinc-900">3rds</option>
            </select>
          </span>

          <div className="ml-auto flex items-center gap-0.5">
            <button
              onClick={() => onChange(strokes.slice(0, -1))}
              className="p-1 rounded text-zinc-300 hover:bg-white/10 cursor-pointer"
              title="Undo last stroke"
            >
              <Undo2 className="w-3 h-3" />
            </button>
            <button
              onClick={() => onChange([])}
              className="p-1 rounded text-rose-400 hover:bg-rose-500/20 cursor-pointer"
              title="Clear all annotations"
            >
              <Eraser className="w-3 h-3" />
            </button>
          </div>
        </div>
      )}
    </>
  );
};

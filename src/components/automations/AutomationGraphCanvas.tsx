import React, { useMemo, useRef, useState } from "react";
import {
  CheckCircle2,
  Clock,
  GitBranch,
  LayoutGrid,
  Plus,
  Trash2,
  XCircle,
  Zap,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import type { Automation, AutomationEdge, AutomationNode, AutomationStepLog } from "../../types";
import { LANE_META, getNodeLane, getNodeMeta, getTriggerMeta } from "./automationCatalog";

interface AutomationGraphCanvasProps {
  automation: Automation;
  selectedId: string;
  highlightedNodeId?: string | null;
  onSelect: (id: string) => void;
  onMoveNode: (nodeId: string, x: number, y: number) => void;
  onConnect: (fromId: string, toId: string, branch: "true" | "false" | null) => void;
  onDeleteEdge: (edgeId: string) => void;
  onDeleteNode: (nodeId: string) => void;
  onAutoLayout: () => void;
  onOpenAddNode: () => void;
  latestStepLogs: Record<string, AutomationStepLog>;
}

const NODE_W = 248;
const NODE_H = 88;
const TRIGGER_X = -260;
const TRIGGER_Y = 110;

export const AutomationGraphCanvas: React.FC<AutomationGraphCanvasProps> = ({
  automation,
  selectedId,
  highlightedNodeId,
  onSelect,
  onMoveNode,
  onConnect,
  onDeleteEdge,
  onDeleteNode,
  onAutoLayout,
  onOpenAddNode,
  latestStepLogs,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const [pan, setPan] = useState({ x: 310, y: 80 });
  const [zoom, setZoom] = useState(0.95);
  const [panning, setPanning] = useState<{ startX: number; startY: number; origX: number; origY: number } | null>(null);
  const [draggingNode, setDraggingNode] = useState<{
    id: string;
    startX: number;
    startY: number;
    origX: number;
    origY: number;
  } | null>(null);
  const [connecting, setConnecting] = useState<{
    fromId: string;
    branch: "true" | "false" | null;
    fromX: number;
    fromY: number;
    mouseX: number;
    mouseY: number;
  } | null>(null);

  const triggerMeta = getTriggerMeta(String(automation.trigger?.type ?? "manual"));

  const startNodeId = useMemo(() => {
    if (automation.nodes.length === 0) return null;
    const incoming = new Set(automation.edges.map((e) => e.to));
    const root = automation.nodes.find((n) => !incoming.has(n.id));
    return (root ?? automation.nodes[0]).id;
  }, [automation.nodes, automation.edges]);

  const toWorld = (clientX: number, clientY: number) => {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - pan.x) / zoom,
      y: (clientY - rect.top - pan.y) / zoom,
    };
  };

  const handlePointerMove = (e: React.PointerEvent) => {
    if (panning) {
      setPan({
        x: panning.origX + (e.clientX - panning.startX),
        y: panning.origY + (e.clientY - panning.startY),
      });
    } else if (draggingNode) {
      const dx = (e.clientX - draggingNode.startX) / zoom;
      const dy = (e.clientY - draggingNode.startY) / zoom;
      onMoveNode(
        draggingNode.id,
        Math.round((draggingNode.origX + dx) / 10) * 10,
        Math.round((draggingNode.origY + dy) / 10) * 10
      );
    } else if (connecting) {
      const pt = toWorld(e.clientX, e.clientY);
      setConnecting((prev) => (prev ? { ...prev, mouseX: pt.x, mouseY: pt.y } : null));
    }
  };

  const handlePointerUp = () => {
    setPanning(null);
    setDraggingNode(null);
    setConnecting(null);
  };

  const getPortOutPos = (node: AutomationNode, branch: "true" | "false" | null) => {
    if (node.node_type === "condition") {
      return {
        x: node.x + NODE_W,
        y: node.y + (branch === "true" ? 28 : branch === "false" ? 64 : NODE_H / 2),
      };
    }
    return { x: node.x + NODE_W, y: node.y + NODE_H / 2 };
  };

  const bezierPath = (x1: number, y1: number, x2: number, y2: number) => {
    const dx = Math.max(60, Math.abs(x2 - x1) * 0.5);
    return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
  };

  const nodeMap = useMemo(() => {
    const m = new Map<string, AutomationNode>();
    for (const n of automation.nodes) m.set(n.id, n);
    return m;
  }, [automation.nodes]);

  return (
    <div
      ref={containerRef}
      onPointerDown={(e) => {
        if ((e.target as HTMLElement).closest("[data-graph-node],[data-graph-ctl],[data-edge-hit]")) return;
        setPanning({ startX: e.clientX, startY: e.clientY, origX: pan.x, origY: pan.y });
      }}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onWheel={(e) => {
        if (e.ctrlKey || e.metaKey) {
          e.preventDefault();
          setZoom((z) => Math.max(0.5, Math.min(1.5, +(z - e.deltaY * 0.001).toFixed(2))));
        } else {
          setPan((p) => ({ x: p.x - e.deltaX, y: p.y - e.deltaY }));
        }
      }}
      className="relative w-full h-full overflow-hidden select-none cursor-grab active:cursor-grabbing"
      style={{
        backgroundColor: "var(--bg-canvas)",
        backgroundImage: "radial-gradient(rgba(148, 163, 184, 0.16) 1px, transparent 1px)",
        backgroundSize: `${22 * zoom}px ${22 * zoom}px`,
        backgroundPosition: `${pan.x}px ${pan.y}px`,
      }}
    >
      {/* Floating Canvas Controls */}
      <div
        data-graph-ctl
        className="absolute top-3 left-3 z-20 flex items-center gap-1.5 px-2 py-1.5 rounded-xl border backdrop-blur-md"
        style={{
          backgroundColor: "rgba(15, 17, 26, 0.85)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <button
          onClick={onOpenAddNode}
          className="flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold text-white cursor-pointer hover:brightness-110"
          style={{ backgroundColor: "var(--accent)" }}
        >
          <Plus className="w-3.5 h-3.5" />
          Add Node
        </button>
        <button
          onClick={onAutoLayout}
          className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] hover:bg-white/5 cursor-pointer"
          style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
          title="Auto-arrange workflow nodes"
        >
          <LayoutGrid className="w-3.5 h-3.5" />
          Auto-Layout
        </button>
        <div className="w-px h-4 mx-0.5" style={{ backgroundColor: "var(--border-subtle)" }} />
        <button
          onClick={() => setZoom((z) => Math.max(0.5, +(z - 0.1).toFixed(2)))}
          className="p-1 rounded hover:bg-white/10 cursor-pointer"
          title="Zoom Out"
        >
          <ZoomOut className="w-3.5 h-3.5" />
        </button>
        <span className="font-mono text-[10.5px] opacity-75 w-9 text-center">
          {Math.round(zoom * 100)}%
        </span>
        <button
          onClick={() => setZoom((z) => Math.min(1.5, +(z + 0.1).toFixed(2)))}
          className="p-1 rounded hover:bg-white/10 cursor-pointer"
          title="Zoom In"
        >
          <ZoomIn className="w-3.5 h-3.5" />
        </button>
        <button
          onClick={() => {
            setPan({ x: 310, y: 80 });
            setZoom(0.95);
          }}
          className="px-2 py-0.5 rounded text-[10.5px] font-mono hover:bg-white/10 cursor-pointer opacity-75"
        >
          Reset
        </button>
      </div>

      {/* Hint */}
      <div
        data-graph-ctl
        className="absolute bottom-3 left-3 z-20 px-2.5 py-1 rounded-lg border text-[10.5px] font-mono pointer-events-none"
        style={{
          backgroundColor: "rgba(15, 17, 26, 0.78)",
          borderColor: "var(--border-subtle)",
          color: "var(--text-muted)",
        }}
      >
        Drag nodes · Drag right port → target node to connect · Click any wire to delete
      </div>

      {/* Transformed Infinite World */}
      <div
        style={{
          transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
          transformOrigin: "0 0",
          position: "absolute",
          inset: 0,
        }}
      >
        {/* SVG Edges Layer */}
        <svg className="overflow-visible absolute inset-0 pointer-events-none" style={{ width: 1, height: 1 }}>
          {startNodeId && nodeMap.get(startNodeId) && (() => {
            const target = nodeMap.get(startNodeId)!;
            const d = bezierPath(
              TRIGGER_X + 216,
              TRIGGER_Y + 44,
              target.x,
              target.y + NODE_H / 2
            );
            return (
              <path
                d={d}
                fill="none"
                stroke={triggerMeta.color}
                strokeWidth={2}
                strokeDasharray="6 4"
                opacity={0.75}
              />
            );
          })()}

          {automation.edges.map((edge: AutomationEdge) => {
            const fromNode = nodeMap.get(edge.from);
            const toNode = nodeMap.get(edge.to);
            if (!fromNode || !toNode) return null;
            const p1 = getPortOutPos(fromNode, edge.condition_branch ?? null);
            const p2 = { x: toNode.x, y: toNode.y + NODE_H / 2 };
            const d = bezierPath(p1.x, p1.y, p2.x, p2.y);
            const stroke =
              edge.condition_branch === "true"
                ? "#10B981"
                : edge.condition_branch === "false"
                  ? "#F43F5E"
                  : "#6366F1";
            const midX = (p1.x + p2.x) / 2;
            const midY = (p1.y + p2.y) / 2;
            return (
              <g key={edge.id} className="pointer-events-auto cursor-pointer group">
                <path
                  data-edge-hit
                  d={d}
                  fill="none"
                  stroke="transparent"
                  strokeWidth={14}
                  onClick={() => onDeleteEdge(edge.id)}
                />
                <path
                  d={d}
                  fill="none"
                  stroke={stroke}
                  strokeWidth={2.2}
                  className="transition-opacity group-hover:opacity-60"
                />
                <circle cx={p2.x} cy={p2.y} r={3.5} fill={stroke} />
                {edge.condition_branch && (
                  <g transform={`translate(${midX}, ${midY})`}>
                    <rect
                      x={-22}
                      y={-10}
                      width={44}
                      height={18}
                      rx={6}
                      fill="#0F111A"
                      stroke={stroke}
                      strokeWidth={1}
                    />
                    <text
                      textAnchor="middle"
                      y={3}
                      fill={stroke}
                      fontSize={9.5}
                      fontFamily="monospace"
                      fontWeight={600}
                    >
                      {edge.condition_branch.toUpperCase()}
                    </text>
                  </g>
                )}
              </g>
            );
          })}

          {connecting && (
            <path
              d={bezierPath(
                connecting.fromX,
                connecting.fromY,
                connecting.mouseX,
                connecting.mouseY
              )}
              fill="none"
              stroke={
                connecting.branch === "true"
                  ? "#10B981"
                  : connecting.branch === "false"
                    ? "#F43F5E"
                    : "#818CF8"
              }
              strokeWidth={2.2}
              strokeDasharray="5 4"
            />
          )}
        </svg>

        {/* Trigger Root Node */}
        <div
          data-graph-node
          onClick={() => onSelect("__trigger__")}
          style={{
            position: "absolute",
            left: TRIGGER_X,
            top: TRIGGER_Y,
            width: 216,
            height: NODE_H,
            backgroundColor: "var(--bg-surface)",
            borderColor: selectedId === "__trigger__" ? triggerMeta.color : "var(--border-strong)",
            boxShadow:
              selectedId === "__trigger__"
                ? `0 0 0 1px ${triggerMeta.color}, 0 10px 28px rgba(0,0,0,0.45)`
                : "0 6px 20px rgba(0,0,0,0.35)",
          }}
          className="rounded-xl border p-3 flex flex-col justify-between cursor-pointer transition-shadow"
        >
          <div className="flex items-center justify-between gap-2">
            <span
              className="text-[9.5px] font-mono uppercase font-semibold px-1.5 py-0.5 rounded"
              style={{ backgroundColor: `${triggerMeta.color}22`, color: triggerMeta.color }}
            >
              TRIGGER · {triggerMeta.shortLabel}
            </span>
            <Zap className="w-3.5 h-3.5" style={{ color: triggerMeta.color }} />
          </div>
          <div className="text-xs font-semibold truncate">{triggerMeta.label}</div>
          <div className="text-[10px] font-mono truncate opacity-60">
            {String(
              automation.trigger?.event ||
                automation.trigger?.cron ||
                automation.trigger?.path ||
                automation.trigger?.hotkey ||
                "Ready"
            )}
          </div>
          <span
            className="absolute -right-1.5 top-1/2 -translate-y-1/2 w-3 h-3 rounded-full border-2"
            style={{ backgroundColor: triggerMeta.color, borderColor: "var(--bg-canvas)" }}
          />
        </div>

        {/* Draggable Workflow Nodes */}
        {automation.nodes.map((node) => {
          const meta = getNodeMeta(node.node_type);
          const lane = getNodeLane(node.node_type);
          const laneMeta = LANE_META[lane];
          const lockedByStrict = automation.strict_local && lane === "external_cloud";
          const isSelected = selectedId === node.id;
          const isHighlighted = highlightedNodeId === node.id;
          const log = latestStepLogs[node.id];
          const isCondition = node.node_type === "condition";

          return (
            <div
              key={node.id}
              data-graph-node
              onPointerDown={(e) => {
                if ((e.target as HTMLElement).closest("[data-port],[data-node-del]")) return;
                e.stopPropagation();
                onSelect(node.id);
                setDraggingNode({
                  id: node.id,
                  startX: e.clientX,
                  startY: e.clientY,
                  origX: node.x,
                  origY: node.y,
                });
              }}
              onPointerUp={(e) => {
                if (connecting && connecting.fromId !== node.id) {
                  e.stopPropagation();
                  onConnect(connecting.fromId, node.id, connecting.branch);
                  setConnecting(null);
                }
              }}
              style={{
                position: "absolute",
                left: node.x,
                top: node.y,
                width: NODE_W,
                height: NODE_H,
                backgroundColor: "var(--bg-surface)",
                borderColor:
                  lockedByStrict || log?.status === "failed"
                    ? "#F43F5E"
                    : isHighlighted
                      ? "#F59E0B"
                      : isSelected
                        ? meta.color
                        : "var(--border-subtle)",
                borderStyle: lockedByStrict ? "dashed" : "solid",
                boxShadow: isHighlighted
                  ? "0 0 0 2px #F59E0B, 0 0 26px rgba(245,158,11,0.45)"
                  : isSelected
                    ? `0 0 0 1px ${meta.color}, 0 12px 30px rgba(0,0,0,0.5)`
                    : "0 6px 20px rgba(0,0,0,0.32)",
              }}
              className={`group rounded-xl border p-3 flex flex-col justify-between cursor-move transition-shadow ${
                isHighlighted ? "animate-pulse" : ""
              }`}
            >
              <span
                className="absolute -left-1.5 top-1/2 -translate-y-1/2 w-3 h-3 rounded-full border-2 transition-transform"
                style={{
                  backgroundColor: connecting ? "#38BDF8" : "var(--border-strong)",
                  borderColor: "var(--bg-canvas)",
                  transform: connecting ? "scale(1.3)" : undefined,
                }}
              />

              <div className="flex items-center justify-between gap-1.5">
                <div className="flex items-center gap-1.5 min-w-0">
                  <span
                    className="text-[8.5px] font-mono font-semibold px-1.5 py-0.5 rounded shrink-0"
                    style={{
                      backgroundColor: lockedByStrict ? "rgba(244,63,94,0.18)" : laneMeta.bg,
                      color: lockedByStrict ? "#FB7185" : laneMeta.color,
                    }}
                    title={lockedByStrict ? "Locked by Strict Local / Offline Mode" : laneMeta.label}
                  >
                    {lockedByStrict ? "LOCKED" : laneMeta.short}
                  </span>
                  <span className="font-mono text-[10px] opacity-55 truncate">{node.id}</span>
                  {isCondition && <GitBranch className="w-3 h-3 text-amber-400 shrink-0" />}
                </div>
                <div className="flex items-center gap-1 shrink-0">
                  {log && (
                    <span
                      className="flex items-center gap-1 text-[9.5px] font-mono px-1.5 py-0.5 rounded"
                      style={{
                        backgroundColor:
                          log.status === "failed"
                            ? "rgba(244,63,94,0.18)"
                            : log.status === "waiting_approval"
                              ? "rgba(245,158,11,0.18)"
                              : "rgba(16,185,129,0.16)",
                        color:
                          log.status === "failed"
                            ? "#FB7185"
                            : log.status === "waiting_approval"
                              ? "#FBBF24"
                              : "#34D399",
                      }}
                    >
                      {log.status === "failed" ? (
                        <XCircle className="w-2.5 h-2.5" />
                      ) : log.status === "waiting_approval" ? (
                        <Clock className="w-2.5 h-2.5" />
                      ) : (
                        <CheckCircle2 className="w-2.5 h-2.5" />
                      )}
                      {log.duration_ms}ms
                    </span>
                  )}
                  <button
                    data-node-del
                    onClick={(e) => {
                      e.stopPropagation();
                      onDeleteNode(node.id);
                    }}
                    className="opacity-0 group-hover:opacity-100 p-1 rounded hover:bg-rose-500/20 hover:text-rose-400 cursor-pointer"
                    title="Delete node"
                  >
                    <Trash2 className="w-3 h-3" />
                  </button>
                </div>
              </div>

              <div className="text-xs font-semibold truncate">{node.label}</div>
              <div className="text-[10px] font-mono opacity-55 truncate">{meta.label}</div>

              {isCondition ? (
                <>
                  <button
                    data-port
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      const p = getPortOutPos(node, "true");
                      setConnecting({
                        fromId: node.id,
                        branch: "true",
                        fromX: p.x,
                        fromY: p.y,
                        mouseX: p.x,
                        mouseY: p.y,
                      });
                    }}
                    title="Drag from TRUE branch to next node"
                    className="absolute -right-2 top-[22px] w-4 h-4 rounded-full border-2 flex items-center justify-center text-[8px] font-bold text-black cursor-crosshair hover:scale-125 transition-transform"
                    style={{ backgroundColor: "#10B981", borderColor: "var(--bg-canvas)" }}
                  >
                    T
                  </button>
                  <button
                    data-port
                    onPointerDown={(e) => {
                      e.stopPropagation();
                      const p = getPortOutPos(node, "false");
                      setConnecting({
                        fromId: node.id,
                        branch: "false",
                        fromX: p.x,
                        fromY: p.y,
                        mouseX: p.x,
                        mouseY: p.y,
                      });
                    }}
                    title="Drag from FALSE branch to next node"
                    className="absolute -right-2 top-[58px] w-4 h-4 rounded-full border-2 flex items-center justify-center text-[8px] font-bold text-white cursor-crosshair hover:scale-125 transition-transform"
                    style={{ backgroundColor: "#F43F5E", borderColor: "var(--bg-canvas)" }}
                  >
                    F
                  </button>
                </>
              ) : (
                <button
                  data-port
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    const p = getPortOutPos(node, null);
                    setConnecting({
                      fromId: node.id,
                      branch: null,
                      fromX: p.x,
                      fromY: p.y,
                      mouseX: p.x,
                      mouseY: p.y,
                    });
                  }}
                  title="Drag to another node to connect"
                  className="absolute -right-2 top-1/2 -translate-y-1/2 w-3.5 h-3.5 rounded-full border-2 cursor-crosshair hover:scale-125 transition-transform"
                  style={{ backgroundColor: meta.color, borderColor: "var(--bg-canvas)" }}
                />
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};

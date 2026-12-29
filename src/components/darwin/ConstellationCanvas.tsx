import React, { useEffect, useRef, useState } from "react";
import { LocateFixed, Minus, Plus } from "lucide-react";
import type { DarwinConstellation, DarwinEdge, DarwinNode } from "../../types";

export const DARWIN_KIND_COLORS: Record<string, { color: string; label: string }> = {
  synthesis: { color: "#34D399", label: "Synthesis Superstar" },
  trend: { color: "#22D3EE", label: "Breakout Trend" },
  note: { color: "#818CF8", label: "Scratchpad Note" },
  goal: { color: "#FBBF24", label: "Goal / OKR" },
  task: { color: "#F59E0B", label: "Priority Task" },
  storyboard: { color: "#FB7185", label: "Storyboard" },
  capture: { color: "#C084FC", label: "Caption / Clip" },
  thought: { color: "#F8FAFC", label: "Atomic Thought" },
};

interface SimNode {
  id: string;
  x: number;
  y: number;
  vx: number;
  vy: number;
  radius: number;
  color: string;
  pinned: boolean;
  data: DarwinNode;
  anchorX: number;
  anchorY: number;
}

interface BgStar {
  x: number;
  y: number;
  r: number;
  baseAlpha: number;
  phase: number;
  speed: number;
}

interface ConstellationCanvasProps {
  nodes: DarwinNode[];
  edges: DarwinEdge[];
  constellations: DarwinConstellation[];
  selectedNodeId: string | null;
  activatedNodeIds: string[];
  activatedEdgeIds: string[];
  flyToNodeId: string | null;
  onSelectNode: (nodeId: string | null) => void;
  onPinNodePosition: (nodeId: string, x: number, y: number) => void;
}

export const ConstellationCanvas: React.FC<ConstellationCanvasProps> = ({
  nodes,
  edges,
  constellations,
  selectedNodeId,
  activatedNodeIds,
  activatedEdgeIds,
  flyToNodeId,
  onSelectNode,
  onPinNodePosition,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const simNodesRef = useRef<SimNode[]>([]);
  const simMapRef = useRef<Map<string, SimNode>>(new Map());
  const bgStarsRef = useRef<BgStar[]>([]);
  const cameraRef = useRef({ x: 0, y: 0, k: 0.92, targetX: 0, targetY: 0, targetK: 0.92 });
  const hoveredIdRef = useRef<string | null>(null);
  const draggedIdRef = useRef<string | null>(null);
  const dragMovedRef = useRef(false);
  const isPanningRef = useRef(false);
  const panStartRef = useRef({ x: 0, y: 0, camX: 0, camY: 0 });
  const [zoomPct, setZoomPct] = useState(92);

  // Latest prop refs for zero-restart 60fps animation loop
  const edgesRef = useRef(edges);
  const constellationsRef = useRef(constellations);
  const selectedRef = useRef(selectedNodeId);
  const activatedNodesRef = useRef<Set<string>>(new Set(activatedNodeIds));
  const activatedEdgesRef = useRef<Set<string>>(new Set(activatedEdgeIds));

  edgesRef.current = edges;
  constellationsRef.current = constellations;
  selectedRef.current = selectedNodeId;
  activatedNodesRef.current = new Set(activatedNodeIds);
  activatedEdgesRef.current = new Set(activatedEdgeIds);

  // Build static deep-space starfield once
  useEffect(() => {
    const stars: BgStar[] = [];
    for (let i = 0; i < 240; i++) {
      stars.push({
        x: (Math.random() - 0.5) * 2600,
        y: (Math.random() - 0.5) * 1800,
        r: Math.random() * 1.35 + 0.3,
        baseAlpha: Math.random() * 0.45 + 0.08,
        phase: Math.random() * Math.PI * 2,
        speed: Math.random() * 0.9 + 0.3,
      });
    }
    bgStarsRef.current = stars;
  }, []);

  // Reconcile simulation nodes smoothly whenever DARWIN graph evolves
  useEffect(() => {
    const constMap = new Map<string, DarwinConstellation>();
    for (const c of constellations) constMap.set(c.id, c);

    const degreeMap = new Map<string, number>();
    for (const e of edges) {
      degreeMap.set(e.source_id, (degreeMap.get(e.source_id) ?? 0) + 1);
      degreeMap.set(e.target_id, (degreeMap.get(e.target_id) ?? 0) + 1);
    }

    const prevMap = simMapRef.current;
    const nextNodes: SimNode[] = [];
    const nextMap = new Map<string, SimNode>();

    for (const n of nodes) {
      const prev = prevMap.get(n.id);
      const cMeta = n.constellation_id ? constMap.get(n.constellation_id) : undefined;
      const deg = degreeMap.get(n.id) ?? 0;
      const baseR =
        n.kind === "synthesis"
          ? 7.2
          : n.kind === "goal" || n.kind === "trend"
            ? 5.6
            : 4.4;
      const radius = Math.min(11.5, baseR + Math.sqrt(deg) * 1.05 + n.importance * 2.1);
      const color = DARWIN_KIND_COLORS[n.kind]?.color ?? "#94A3B8";
      const ax = cMeta?.anchor_x ?? 0;
      const ay = cMeta?.anchor_y ?? 0;

      const x =
        prev !== undefined
          ? prev.x
          : Math.abs(n.x) > 0.1 || Math.abs(n.y) > 0.1
            ? n.x
            : ax + (Math.random() - 0.5) * 140;
      const y =
        prev !== undefined
          ? prev.y
          : Math.abs(n.x) > 0.1 || Math.abs(n.y) > 0.1
            ? n.y
            : ay + (Math.random() - 0.5) * 140;

      const sim: SimNode = {
        id: n.id,
        x,
        y,
        vx: prev?.vx ?? 0,
        vy: prev?.vy ?? 0,
        radius,
        color,
        pinned: n.pinned,
        data: n,
        anchorX: ax,
        anchorY: ay,
      };
      nextNodes.push(sim);
      nextMap.set(n.id, sim);
    }

    simNodesRef.current = nextNodes;
    simMapRef.current = nextMap;
  }, [nodes, edges, constellations]);

  // Smooth fly-to camera animation when user clicks a star from search or Jarvis citation
  useEffect(() => {
    if (!flyToNodeId) return;
    const target = simMapRef.current.get(flyToNodeId);
    if (!target) return;
    cameraRef.current.targetX = -target.x * 1.25;
    cameraRef.current.targetY = -target.y * 1.25;
    cameraRef.current.targetK = 1.25;
    setZoomPct(125);
  }, [flyToNodeId]);

  const resetCamera = () => {
    cameraRef.current.targetX = 0;
    cameraRef.current.targetY = 0;
    cameraRef.current.targetK = 0.88;
    setZoomPct(88);
  };

  const adjustZoom = (factor: number) => {
    const nextK = Math.max(0.32, Math.min(2.8, cameraRef.current.targetK * factor));
    cameraRef.current.targetK = nextK;
    setZoomPct(Math.round(nextK * 100));
  };

  // Main 60fps Canvas Physics + Celestial Renderer
  useEffect(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let width = container.clientWidth || 800;
    let height = container.clientHeight || 600;
    let dpr = Math.min(window.devicePixelRatio || 1, 2);

    const resize = () => {
      width = container.clientWidth || 800;
      height = container.clientHeight || 600;
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(container);

    const screenToWorld = (sx: number, sy: number) => {
      const cam = cameraRef.current;
      return {
        x: (sx - width / 2 - cam.x) / cam.k,
        y: (sy - height / 2 - cam.y) / cam.k,
      };
    };

    const pickNodeAt = (sx: number, sy: number): SimNode | null => {
      const { x, y } = screenToWorld(sx, sy);
      const list = simNodesRef.current;
      let hit: SimNode | null = null;
      let bestDist = Infinity;
      const pad = 10 / Math.max(0.4, cameraRef.current.k);
      for (const n of list) {
        const d = Math.hypot(n.x - x, n.y - y);
        if (d <= n.radius + pad && d < bestDist) {
          bestDist = d;
          hit = n;
        }
      }
      return hit;
    };

    const onMouseDown = (e: MouseEvent) => {
      const rect = canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;
      const hit = pickNodeAt(sx, sy);
      dragMovedRef.current = false;
      if (hit) {
        draggedIdRef.current = hit.id;
      } else {
        isPanningRef.current = true;
        panStartRef.current = {
          x: e.clientX,
          y: e.clientY,
          camX: cameraRef.current.targetX,
          camY: cameraRef.current.targetY,
        };
      }
    };

    const onMouseMove = (e: MouseEvent) => {
      const rect = canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;

      if (draggedIdRef.current) {
        const node = simMapRef.current.get(draggedIdRef.current);
        if (node) {
          const w = screenToWorld(sx, sy);
          node.x = w.x;
          node.y = w.y;
          node.vx = 0;
          node.vy = 0;
          dragMovedRef.current = true;
        }
        return;
      }
      if (isPanningRef.current) {
        const dx = e.clientX - panStartRef.current.x;
        const dy = e.clientY - panStartRef.current.y;
        if (Math.hypot(dx, dy) > 3) dragMovedRef.current = true;
        cameraRef.current.targetX = panStartRef.current.camX + dx;
        cameraRef.current.targetY = panStartRef.current.camY + dy;
        cameraRef.current.x = cameraRef.current.targetX;
        cameraRef.current.y = cameraRef.current.targetY;
        return;
      }

      const hit = pickNodeAt(sx, sy);
      hoveredIdRef.current = hit?.id ?? null;
      canvas.style.cursor = hit ? "pointer" : "grab";
    };

    const onMouseUp = () => {
      if (draggedIdRef.current) {
        const node = simMapRef.current.get(draggedIdRef.current);
        if (node) {
          if (dragMovedRef.current) {
            node.pinned = true;
            onPinNodePosition(node.id, Math.round(node.x), Math.round(node.y));
          } else {
            onSelectNode(node.id);
          }
        }
        draggedIdRef.current = null;
      } else if (isPanningRef.current) {
        if (!dragMovedRef.current) {
          onSelectNode(null);
        }
        isPanningRef.current = false;
      }
    };

    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left - width / 2;
      const sy = e.clientY - rect.top - height / 2;
      const factor = Math.exp((e.deltaY < 0 ? 1 : -1) * 0.11);
      const cam = cameraRef.current;
      const nextK = Math.max(0.28, Math.min(3.0, cam.targetK * factor));
      const ratio = nextK / cam.targetK;
      cam.targetX = sx - (sx - cam.targetX) * ratio;
      cam.targetY = sy - (sy - cam.targetY) * ratio;
      cam.targetK = nextK;
      setZoomPct(Math.round(nextK * 100));
    };

    canvas.addEventListener("mousedown", onMouseDown);
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    canvas.addEventListener("wheel", onWheel, { passive: false });

    let rafId = 0;
    let t0 = performance.now();

    const stepPhysics = () => {
      const list = simNodesRef.current;
      const map = simMapRef.current;
      const edgeList = edgesRef.current;
      const count = list.length;
      if (count === 0) return;

      // 1. Pairwise soft repulsion with distance cutoff (ultra-fast for <=350 stars)
      const repulseDist = 210;
      const repulseSq = repulseDist * repulseDist;
      for (let i = 0; i < count; i++) {
        const a = list[i];
        for (let j = i + 1; j < count; j++) {
          const b = list[j];
          const dx = b.x - a.x;
          const dy = b.y - a.y;
          const d2 = dx * dx + dy * dy + 0.5;
          if (d2 > repulseSq) continue;
          const d = Math.sqrt(d2);
          const force = (165 / d2) * Math.min(1.0, (repulseDist - d) / repulseDist + 0.25);
          const fx = (dx / d) * force;
          const fy = (dy / d) * force;
          if (!a.pinned && draggedIdRef.current !== a.id) {
            a.vx -= fx;
            a.vy -= fy;
          }
          if (!b.pinned && draggedIdRef.current !== b.id) {
            b.vx += fx;
            b.vy += fy;
          }
        }
      }

      // 2. Spring attraction along synapses
      for (const e of edgeList) {
        const a = map.get(e.source_id);
        const b = map.get(e.target_id);
        if (!a || !b) continue;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const dist = Math.hypot(dx, dy) || 1;
        const targetDist = 86 + (1 - e.weight) * 58;
        const pull = (dist - targetDist) * 0.0085 * (0.4 + e.weight);
        const fx = (dx / dist) * pull;
        const fy = (dy / dist) * pull;
        if (!a.pinned && draggedIdRef.current !== a.id) {
          a.vx += fx;
          a.vy += fy;
        }
        if (!b.pinned && draggedIdRef.current !== b.id) {
          b.vx -= fx;
          b.vy -= fy;
        }
      }

      // 3. Gentle constellation orbital gravity + damping
      for (const n of list) {
        if (n.pinned || draggedIdRef.current === n.id) continue;
        n.vx += (n.anchorX - n.x) * 0.0032;
        n.vy += (n.anchorY - n.y) * 0.0032;
        n.vx *= 0.84;
        n.vy *= 0.84;
        const maxSpeed = 8.5;
        const speed = Math.hypot(n.vx, n.vy);
        if (speed > maxSpeed) {
          n.vx = (n.vx / speed) * maxSpeed;
          n.vy = (n.vy / speed) * maxSpeed;
        }
        n.x += n.vx;
        n.y += n.vy;
      }
    };

    const draw = (now: number) => {
      const elapsed = (now - t0) * 0.001;
      stepPhysics();

      // Smooth camera interpolation
      const cam = cameraRef.current;
      cam.x += (cam.targetX - cam.x) * 0.14;
      cam.y += (cam.targetY - cam.y) * 0.14;
      cam.k += (cam.targetK - cam.k) * 0.14;

      ctx.save();
      ctx.scale(dpr, dpr);

      // Deep space gradient backdrop
      const bgGrad = ctx.createRadialGradient(
        width * 0.5,
        height * 0.45,
        40,
        width * 0.5,
        height * 0.5,
        Math.max(width, height) * 0.85
      );
      bgGrad.addColorStop(0, "#080D1A");
      bgGrad.addColorStop(0.55, "#050811");
      bgGrad.addColorStop(1, "#020409");
      ctx.fillStyle = bgGrad;
      ctx.fillRect(0, 0, width, height);

      // Subtle parallax background starfield
      for (const s of bgStarsRef.current) {
        const sx = (s.x + cam.x * 0.15 + width * 0.5) % width;
        const sy = (s.y + cam.y * 0.15 + height * 0.5) % height;
        const px = sx < 0 ? sx + width : sx;
        const py = sy < 0 ? sy + height : sy;
        const twinkle = s.baseAlpha * (0.65 + 0.35 * Math.sin(elapsed * s.speed + s.phase));
        ctx.fillStyle = `rgba(215, 232, 255, ${twinkle.toFixed(3)})`;
        ctx.fillRect(px, py, s.r, s.r);
      }

      // Apply World Camera Transform
      ctx.save();
      ctx.translate(width / 2 + cam.x, height / 2 + cam.y);
      ctx.scale(cam.k, cam.k);

      const list = simNodesRef.current;
      const map = simMapRef.current;
      const edgeList = edgesRef.current;
      const constList = constellationsRef.current;
      const focusId = hoveredIdRef.current ?? selectedRef.current;
      const actNodes = activatedNodesRef.current;
      const actEdges = activatedEdgesRef.current;

      // Determine 1-hop neighborhood of hovered/selected star
      const neighborSet = new Set<string>();
      if (focusId) {
        neighborSet.add(focusId);
        for (const e of edgeList) {
          if (e.source_id === focusId) neighborSet.add(e.target_id);
          if (e.target_id === focusId) neighborSet.add(e.source_id);
        }
      }

      // 1. Soft Nebula Halos & Constellation Sector Titles
      for (const c of constList) {
        let sumX = 0;
        let sumY = 0;
        let cnt = 0;
        for (const n of list) {
          if (n.data.constellation_id === c.id) {
            sumX += n.x;
            sumY += n.y;
            cnt++;
          }
        }
        const cx = cnt > 0 ? sumX / cnt : c.anchor_x;
        const cy = cnt > 0 ? sumY / cnt : c.anchor_y;
        const haloR = Math.max(95, 72 + Math.sqrt(Math.max(1, cnt)) * 34);

        const grad = ctx.createRadialGradient(cx, cy, 8, cx, cy, haloR);
        grad.addColorStop(0, `${c.color}20`);
        grad.addColorStop(0.55, `${c.color}0A`);
        grad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(cx, cy, haloR, 0, Math.PI * 2);
        ctx.fill();

        // Constellation name in deep space
        ctx.font = "600 10.5px Inter, system-ui, sans-serif";
        ctx.fillStyle = `${c.color}B0`;
        ctx.textAlign = "center";
        ctx.fillText(c.name.toUpperCase(), cx, cy - haloR * 0.56);
      }

      // 2. Constellation Synapses (Edges) + J.A.R.V.I.S. Animated Energy Packets
      for (const e of edgeList) {
        const a = map.get(e.source_id);
        const b = map.get(e.target_id);
        if (!a || !b) continue;

        const isActivated = actEdges.has(e.id);
        const isFocusEdge = focusId !== null && (e.source_id === focusId || e.target_id === focusId);
        const dimmed = focusId !== null && !isFocusEdge && !isActivated;

        let stroke = "rgba(125, 175, 255, 0.22)";
        let lw = 0.75 + e.weight * 1.1;

        if (isActivated) {
          stroke = "rgba(34, 211, 238, 0.82)";
          lw = 2.0;
        } else if (isFocusEdge) {
          stroke =
            e.relation_type === "evolves_from"
              ? "rgba(52, 211, 153, 0.78)"
              : e.relation_type === "contradicts"
                ? "rgba(251, 113, 133, 0.78)"
                : e.relation_type === "wikilink"
                  ? "rgba(251, 191, 36, 0.82)"
                  : "rgba(147, 197, 253, 0.68)";
          lw = 1.5 + e.weight * 0.9;
        } else if (dimmed) {
          stroke = "rgba(100, 130, 180, 0.06)";
          lw = 0.6;
        } else if (e.relation_type === "evolves_from" || e.relation_type === "amplifies") {
          stroke = "rgba(52, 211, 153, 0.34)";
        } else if (e.relation_type === "wikilink") {
          stroke = "rgba(251, 191, 36, 0.36)";
        }

        ctx.beginPath();
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.strokeStyle = stroke;
        ctx.lineWidth = lw;
        ctx.stroke();

        // Flowing neural light packet along activated or high-weight focused synapses
        if (isActivated || (isFocusEdge && e.weight >= 0.5)) {
          const speed = isActivated ? 0.58 : 0.32;
          const phase = (elapsed * speed + (a.x * 0.013 + b.y * 0.017)) % 1;
          const p = phase < 0 ? phase + 1 : phase;
          const px = a.x + (b.x - a.x) * p;
          const py = a.y + (b.y - a.y) * p;
          ctx.beginPath();
          ctx.arc(px, py, isActivated ? 2.6 : 1.9, 0, Math.PI * 2);
          ctx.fillStyle = isActivated ? "#67E8F9" : "#E0F2FE";
          ctx.fill();
        }
      }

      // 3. Stars (Nodes) with Soft Outer Corona, Bright Core & Activated Pulse Rings
      for (const n of list) {
        const isSelected = selectedRef.current === n.id;
        const isHovered = hoveredIdRef.current === n.id;
        const isActivated = actNodes.has(n.id);
        const isNeighbor = neighborSet.has(n.id);
        const dimmed = focusId !== null && !isNeighbor && !isActivated;
        const alpha = dimmed ? 0.22 : Math.max(0.5, n.data.luminosity);

        // Expanding J.A.R.V.I.S. recall pulse ring
        if (isActivated || isSelected) {
          const pulsePhase = (elapsed * 1.15) % 1;
          const ringR = n.radius + 4 + pulsePhase * 18;
          ctx.beginPath();
          ctx.arc(n.x, n.y, ringR, 0, Math.PI * 2);
          ctx.strokeStyle = isActivated
            ? `rgba(34, 211, 238, ${(1 - pulsePhase) * 0.72})`
            : `rgba(248, 250, 252, ${(1 - pulsePhase) * 0.55})`;
          ctx.lineWidth = 1.4;
          ctx.stroke();
        }

        // Soft outer luminous corona (zero shadowBlur lag!)
        const coronaR = n.radius * (isHovered || isSelected || isActivated ? 3.5 : 2.5);
        const cGrad = ctx.createRadialGradient(n.x, n.y, n.radius * 0.3, n.x, n.y, coronaR);
        cGrad.addColorStop(0, `${n.color}${dimmed ? "22" : "58"}`);
        cGrad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = cGrad;
        ctx.beginPath();
        ctx.arc(n.x, n.y, coronaR, 0, Math.PI * 2);
        ctx.fill();

        // 4-point stellar cross flare for DARWIN Synthesis Superstars
        if (n.data.kind === "synthesis" && !dimmed) {
          const flare = n.radius * 2.4;
          ctx.strokeStyle = "rgba(167, 243, 208, 0.75)";
          ctx.lineWidth = 1.1;
          ctx.beginPath();
          ctx.moveTo(n.x - flare, n.y);
          ctx.lineTo(n.x + flare, n.y);
          ctx.moveTo(n.x, n.y - flare);
          ctx.lineTo(n.x, n.y + flare);
          ctx.stroke();
        }

        // Bright star core
        ctx.globalAlpha = alpha;
        ctx.beginPath();
        ctx.arc(n.x, n.y, n.radius, 0, Math.PI * 2);
        ctx.fillStyle = n.color;
        ctx.fill();

        // Inner white-hot center
        ctx.beginPath();
        ctx.arc(n.x, n.y, Math.max(1.5, n.radius * 0.44), 0, Math.PI * 2);
        ctx.fillStyle = "#FFFFFF";
        ctx.fill();
        ctx.globalAlpha = 1;

        // Selection ring
        if (isSelected || isHovered) {
          ctx.beginPath();
          ctx.arc(n.x, n.y, n.radius + 3.5, 0, Math.PI * 2);
          ctx.strokeStyle = "#FFFFFF";
          ctx.lineWidth = 1.4;
          ctx.stroke();
        }

        // Crisp star label (shown when zoomed in, important/synthesis, hovered, selected, or activated)
        const showLabel =
          isSelected ||
          isHovered ||
          isActivated ||
          (isNeighbor && focusId !== null) ||
          cam.k >= 1.08 ||
          (cam.k >= 0.72 && (n.data.kind === "synthesis" || n.data.importance >= 0.8));

        if (showLabel && !dimmed) {
          const label = n.data.title.length > 34 ? `${n.data.title.slice(0, 32)}…` : n.data.title;
          ctx.font = `${isSelected || isHovered || isActivated ? "600 11px" : "500 10px"} Inter, system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.fillStyle = isSelected || isActivated ? "#FFFFFF" : "rgba(226, 232, 240, 0.88)";
          ctx.fillText(label, n.x, n.y + n.radius + 13);
        }
      }

      ctx.restore();
      ctx.restore();
      rafId = window.requestAnimationFrame(draw);
    };

    rafId = window.requestAnimationFrame(draw);
    return () => {
      window.cancelAnimationFrame(rafId);
      ro.disconnect();
      canvas.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
      canvas.removeEventListener("wheel", onWheel);
    };
  }, [onPinNodePosition, onSelectNode]);

  return (
    <div ref={containerRef} className="relative w-full h-full overflow-hidden select-none">
      <canvas ref={canvasRef} className="block w-full h-full" />

      {/* Bottom-Left Archetype Legend */}
      <div
        className="absolute bottom-3 left-3 px-3 py-2 rounded-xl border backdrop-blur-md flex items-center gap-3 flex-wrap max-w-[68%] pointer-events-none"
        style={{
          backgroundColor: "rgba(7, 11, 22, 0.78)",
          borderColor: "rgba(148, 163, 184, 0.16)",
        }}
      >
        {Object.entries(DARWIN_KIND_COLORS).map(([k, meta]) => (
          <div key={k} className="flex items-center gap-1.5 text-[10px] text-slate-300">
            <span
              className="w-2 h-2 rounded-full shrink-0"
              style={{
                backgroundColor: meta.color,
                boxShadow: `0 0 6px ${meta.color}`,
              }}
            />
            <span>{meta.label}</span>
          </div>
        ))}
      </div>

      {/* Bottom-Right Zoom & Camera HUD */}
      <div
        className="absolute bottom-3 right-3 flex items-center gap-1 p-1 rounded-xl border backdrop-blur-md"
        style={{
          backgroundColor: "rgba(7, 11, 22, 0.82)",
          borderColor: "rgba(148, 163, 184, 0.18)",
        }}
      >
        <button
          type="button"
          onClick={() => adjustZoom(0.82)}
          className="p-1.5 rounded-lg hover:bg-white/10 text-slate-300 cursor-pointer"
          title="Zoom out"
        >
          <Minus className="w-3.5 h-3.5" />
        </button>
        <span className="px-1.5 text-[10.5px] font-mono text-slate-300 min-w-[40px] text-center">
          {zoomPct}%
        </span>
        <button
          type="button"
          onClick={() => adjustZoom(1.22)}
          className="p-1.5 rounded-lg hover:bg-white/10 text-slate-300 cursor-pointer"
          title="Zoom in"
        >
          <Plus className="w-3.5 h-3.5" />
        </button>
        <div className="w-px h-4 bg-white/10 mx-0.5" />
        <button
          type="button"
          onClick={resetCamera}
          className="p-1.5 rounded-lg hover:bg-white/10 text-cyan-400 cursor-pointer"
          title="Center Constellation Galaxy"
        >
          <LocateFixed className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};

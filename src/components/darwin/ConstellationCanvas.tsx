import React, { useEffect, useMemo, useRef, useState } from "react";
import { Compass, Focus, LocateFixed, Minus, Pause, Play, Plus, Trash2, X } from "lucide-react";
import type { DarwinConstellation, DarwinEdge, DarwinNode } from "../../types";

export const DARWIN_KIND_COLORS: Record<string, { color: string; label: string }> = {
  synthesis: { color: "#34D399", label: "Synthesis Superstar" },
  research: { color: "#38BDF8", label: "Deep Research" },
  trend: { color: "#22D3EE", label: "Breakout Trend" },
  note: { color: "#818CF8", label: "Scratchpad Note" },
  goal: { color: "#FBBF24", label: "Goal / OKR" },
  task: { color: "#F59E0B", label: "Priority Task" },
  storyboard: { color: "#FB7185", label: "Storyboard" },
  capture: { color: "#C084FC", label: "Caption / Clip" },
  thought: { color: "#F8FAFC", label: "Atomic Thought" },
};

interface SimNode3D {
  id: string;
  x: number;
  y: number;
  z: number;
  vx: number;
  vy: number;
  vz: number;
  radius: number;
  color: string;
  pinned: boolean;
  data: DarwinNode;
  anchorX: number;
  anchorY: number;
  anchorZ: number;
  // Living harmonic floating parameters
  phaseX: number;
  phaseY: number;
  phaseZ: number;
  bobSpeed: number;
  bobAmp: number;
}

interface ProjectedNode {
  sim: SimNode3D;
  wx: number;
  wy: number;
  wz: number;
  sx: number;
  sy: number;
  cz: number;
  scale: number;
  screenR: number;
  visible: boolean;
}

interface DeepStar3D {
  x: number;
  y: number;
  z: number;
  size: number;
  baseAlpha: number;
  phase: number;
  speed: number;
  tint: string;
}

interface ConstellationCanvasProps {
  nodes: DarwinNode[];
  edges: DarwinEdge[];
  constellations: DarwinConstellation[];
  selectedNodeId: string | null;
  activatedNodeIds: string[];
  activatedEdgeIds: string[];
  flyToNodeId: string | null;
  inferenceActive?: boolean;
  hideBottomLegend?: boolean;
  voiceVisualRef?: React.MutableRefObject<{ state: string; level: number }>;
  onSelectNode: (nodeId: string | null) => void;
  onPinNodePosition: (nodeId: string, x: number, y: number) => void;
  onDiscardNode?: (nodeId: string) => void;
}

function hashSeed(str: string): number {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0) / 4294967295;
}

function constellationAnchor3D(c: DarwinConstellation, idx: number, total: number) {
  // Golden-angle Fibonacci sphere distribution so constellations float naturally in 3D space!
  const n = Math.max(1, total);
  if (n === 1) return { x: 0, y: 0, z: 0 };
  const goldenAngle = Math.PI * (3 - Math.sqrt(5));
  const yNorm = 1 - (idx / (n - 1)) * 1.55; // [-0.55 .. 1.0] vertical elegance
  const radius = 245;
  const ringR = Math.sqrt(Math.max(0.12, 1 - yNorm * yNorm * 0.65));
  const theta = goldenAngle * idx + hashSeed(c.id) * 0.4;
  return {
    x: Math.cos(theta) * ringR * radius,
    y: yNorm * 145,
    z: Math.sin(theta) * ringR * radius,
  };
}

const ConstellationCanvasInner: React.FC<ConstellationCanvasProps> = ({
  nodes,
  edges,
  constellations,
  selectedNodeId,
  activatedNodeIds,
  activatedEdgeIds,
  flyToNodeId,
  inferenceActive = false,
  hideBottomLegend = false,
  voiceVisualRef,
  onSelectNode,
  onPinNodePosition,
  onDiscardNode,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const simNodesRef = useRef<SimNode3D[]>([]);
  const simMapRef = useRef<Map<string, SimNode3D>>(new Map());
  const projectedMapRef = useRef<Map<string, ProjectedNode>>(new Map());
  const deepStarsRef = useRef<DeepStar3D[]>([]);
  const inferenceActiveRef = useRef(inferenceActive);
  inferenceActiveRef.current = inferenceActive;
  const smoothVoiceLevelRef = useRef(0);
  const starSpriteCacheRef = useRef<Map<string, HTMLCanvasElement>>(new Map());
  const nebulaSpriteCacheRef = useRef<Map<string, HTMLCanvasElement>>(new Map());
  const edgePhaseMapRef = useRef<Map<string, number>>(new Map());
  const anchorMapRef = useRef<Map<string, { x: number; y: number; z: number }>>(new Map());
  const physicsAwakeRef = useRef(true);

  // 3D Spherical Orbital Camera State
  const camRef = useRef({
    yaw: 0.45,
    pitch: 0.24,
    targetYaw: 0.45,
    targetPitch: 0.24,
    dist: 690,
    targetDist: 690,
    lookX: 0,
    lookY: 0,
    lookZ: 0,
    targetLookX: 0,
    targetLookY: 0,
    targetLookZ: 0,
    velYaw: 0,
    velPitch: 0,
  });

  const hoveredIdRef = useRef<string | null>(null);
  const draggedIdRef = useRef<string | null>(null);
  const dragMovedRef = useRef(false);
  const dragModeRef = useRef<"none" | "orbit" | "pan" | "star">("none");
  const lastMouseRef = useRef({ x: 0, y: 0 });
  const [autoOrbit, setAutoOrbit] = useState(true);
  const autoOrbitRef = useRef(true);
  autoOrbitRef.current = autoOrbit;

  const [zoomPct, setZoomPct] = useState(100);
  // Click-to-Isolate focus depth: 1 = 1-Hop Isolated (default on click), 2 = 2-Hop Cluster, 0 = Full Galaxy
  const [isolationDepth, setIsolationDepth] = useState<1 | 2 | 0>(1);
  const isolationDepthRef = useRef<1 | 2 | 0>(1);
  isolationDepthRef.current = isolationDepth;
  const isolationFadeRef = useRef(0);

  // Compute live isolated star + connected neighbors for the floating Isolation HUD pill
  const isolatedInfo = useMemo(() => {
    if (!selectedNodeId) return null;
    const node = nodes.find((n) => n.id === selectedNodeId);
    if (!node) return null;
    const nodeById = new Map(nodes.map((n) => [n.id, n]));
    const neighbors: Array<{ node: DarwinNode; relation: string; weight: number }> = [];
    const seen = new Set<string>([node.id]);
    for (const e of edges) {
      const otherId = e.source_id === node.id ? e.target_id : e.target_id === node.id ? e.source_id : null;
      if (otherId && !seen.has(otherId)) {
        const nb = nodeById.get(otherId);
        if (nb) {
          seen.add(otherId);
          neighbors.push({ node: nb, relation: e.relation_type, weight: e.weight });
        }
      }
    }
    neighbors.sort((a, b) => b.weight - a.weight);
    return { node, neighbors };
  }, [edges, nodes, selectedNodeId]);

  // Latest prop refs for zero-restart 60fps loop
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

  // Build volumetric 3D background starfield once
  useEffect(() => {
    const tints = ["#E2E8F0", "#BAE6FD", "#A7F3D0", "#DDD6FE", "#FEF3C7"];
    const stars: DeepStar3D[] = [];
    for (let i = 0; i < 320; i++) {
      const u = Math.random();
      const v = Math.random();
      const theta = u * Math.PI * 2;
      const phi = Math.acos(2 * v - 1);
      const r = 950 + Math.random() * 750;
      stars.push({
        x: r * Math.sin(phi) * Math.cos(theta),
        y: r * Math.cos(phi),
        z: r * Math.sin(phi) * Math.sin(theta),
        size: Math.random() * 1.45 + 0.35,
        baseAlpha: Math.random() * 0.55 + 0.12,
        phase: Math.random() * Math.PI * 2,
        speed: Math.random() * 1.1 + 0.35,
        tint: tints[i % tints.length],
      });
    }
    deepStarsRef.current = stars;
  }, []);

  // Reconcile 3D simulation stars whenever DARWIN graph evolves
  useEffect(() => {
    const anchorMap = new Map<string, { x: number; y: number; z: number }>();
    constellations.forEach((c, idx) => {
      anchorMap.set(c.id, constellationAnchor3D(c, idx, constellations.length));
    });

    const degreeMap = new Map<string, number>();
    for (const e of edges) {
      degreeMap.set(e.source_id, (degreeMap.get(e.source_id) ?? 0) + 1);
      degreeMap.set(e.target_id, (degreeMap.get(e.target_id) ?? 0) + 1);
    }

    const prevMap = simMapRef.current;
    const nextNodes: SimNode3D[] = [];
    const nextMap = new Map<string, SimNode3D>();

    for (const n of nodes) {
      const prev = prevMap.get(n.id);
      const anchor = (n.constellation_id && anchorMap.get(n.constellation_id)) || { x: 0, y: 0, z: 0 };
      const deg = degreeMap.get(n.id) ?? 0;
      const baseR =
        n.kind === "synthesis"
          ? 7.8
          : n.kind === "goal" || n.kind === "trend"
            ? 5.8
            : 4.5;
      const radius = Math.min(12.2, baseR + Math.sqrt(deg) * 1.05 + n.importance * 2.2);
      const color = DARWIN_KIND_COLORS[n.kind]?.color ?? "#94A3B8";

      const s1 = hashSeed(n.id + "x");
      const s2 = hashSeed(n.id + "y");
      const s3 = hashSeed(n.id + "z");

      const x = prev !== undefined ? prev.x : anchor.x + (s1 - 0.5) * 150;
      const y = prev !== undefined ? prev.y : anchor.y + (s2 - 0.5) * 120;
      const z = prev !== undefined ? prev.z : anchor.z + (s3 - 0.5) * 150;

      const sim: SimNode3D = {
        id: n.id,
        x,
        y,
        z,
        vx: prev?.vx ?? 0,
        vy: prev?.vy ?? 0,
        vz: prev?.vz ?? 0,
        radius,
        color,
        pinned: n.pinned,
        data: n,
        anchorX: anchor.x,
        anchorY: anchor.y,
        anchorZ: anchor.z,
        phaseX: s1 * Math.PI * 2,
        phaseY: s2 * Math.PI * 2,
        phaseZ: s3 * Math.PI * 2,
        bobSpeed: 0.45 + s1 * 0.65,
        bobAmp: 4.5 + s2 * 7.5,
      };
      nextNodes.push(sim);
      nextMap.set(n.id, sim);
    }

    simNodesRef.current = nextNodes;
    simMapRef.current = nextMap;
    anchorMapRef.current = anchorMap;
    const nextEdgePhases = new Map<string, number>();
    for (const e of edges) {
      nextEdgePhases.set(e.id, hashSeed(e.id));
    }
    edgePhaseMapRef.current = nextEdgePhases;
    physicsAwakeRef.current = true;
  }, [nodes, edges, constellations]);

  // Smooth 3D Fly-To-Star camera animation (fires on explicit flyTo OR clicking any star to isolate!)
  useEffect(() => {
    const targetId = flyToNodeId ?? selectedNodeId;
    if (!targetId) return;
    const target = simMapRef.current.get(targetId);
    if (!target) return;
    const cam = camRef.current;
    cam.targetLookX = target.x;
    cam.targetLookY = target.y;
    cam.targetLookZ = target.z;
    cam.targetDist = Math.min(cam.targetDist, 410);
    setZoomPct(Math.round((690 / cam.targetDist) * 100));
  }, [flyToNodeId, selectedNodeId]);

  // Smooth 3D Fly-To-Sector camera jump
  const flyToConstellation = (constellationId: string) => {
    const members = simNodesRef.current.filter((s) => s.data.constellation_id === constellationId);
    const cam = camRef.current;
    if (members.length > 0) {
      let sx = 0;
      let sy = 0;
      let sz = 0;
      for (const m of members) {
        sx += m.x;
        sy += m.y;
        sz += m.z;
      }
      cam.targetLookX = sx / members.length;
      cam.targetLookY = sy / members.length;
      cam.targetLookZ = sz / members.length;
      cam.targetDist = 470;
    } else {
      const anchor = anchorMapRef.current.get(constellationId);
      if (anchor) {
        cam.targetLookX = anchor.x;
        cam.targetLookY = anchor.y;
        cam.targetLookZ = anchor.z;
        cam.targetDist = 510;
      }
    }
    setZoomPct(Math.round((690 / cam.targetDist) * 100));
  };

  // Effortless Keyboard 3D Navigation (WASD / Arrows orbit, +/- zoom, Home reset, Esc exit isolation)
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      const cam = camRef.current;
      if (e.key === "Escape" && selectedRef.current) {
        onSelectNode(null);
        resetCamera();
        return;
      }
      if (e.key === "ArrowLeft" || e.key.toLowerCase() === "q") {
        cam.targetYaw -= 0.16;
      } else if (e.key === "ArrowRight" || e.key.toLowerCase() === "e") {
        cam.targetYaw += 0.16;
      } else if (e.key === "ArrowUp") {
        cam.targetPitch = Math.max(-1.28, cam.targetPitch - 0.12);
      } else if (e.key === "ArrowDown") {
        cam.targetPitch = Math.min(1.28, cam.targetPitch + 0.12);
      } else if (e.key === "+" || e.key === "=") {
        adjustZoom(1.18);
      } else if (e.key === "-") {
        adjustZoom(0.84);
      } else if (e.key === "Home") {
        resetCamera();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onSelectNode]);

  const resetCamera = () => {
    const cam = camRef.current;
    cam.targetLookX = 0;
    cam.targetLookY = 0;
    cam.targetLookZ = 0;
    cam.targetDist = 690;
    cam.targetPitch = 0.24;
    setZoomPct(100);
  };

  const adjustZoom = (factor: number) => {
    const cam = camRef.current;
    cam.targetDist = Math.max(210, Math.min(1380, cam.targetDist / factor));
    setZoomPct(Math.round((690 / cam.targetDist) * 100));
  };

  // Main 60fps True 3D Physics + Perspective Projection Renderer
  useEffect(() => {
    const canvas = canvasRef.current;
    const container = containerRef.current;
    if (!canvas || !container) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let width = container.clientWidth || 800;
    let height = container.clientHeight || 600;
    // Cap DPR cleanly at 1.5: razor-sharp on HiDPI displays while cutting pixel fill-rate up to 44%
    // so 3D Constellations stay locked at buttery 60fps even during heavy GPU inference!
    let dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    let cachedBgGrad: CanvasGradient | null = null;

    const resize = () => {
      width = container.clientWidth || 800;
      height = container.clientHeight || 600;
      dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
      const cxS = width * 0.5;
      const cyS = height * 0.5;
      const grad = ctx.createRadialGradient(
        cxS,
        cyS * 0.88,
        30,
        cxS,
        cyS,
        Math.max(width, height) * 0.88
      );
      grad.addColorStop(0, "#071d2c");
      grad.addColorStop(0.45, "#030d16");
      grad.addColorStop(1, "#010509");
      cachedBgGrad = grad;
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(container);

    const pickNodeAt = (sx: number, sy: number): SimNode3D | null => {
      let hit: SimNode3D | null = null;
      let closestDepth = Infinity;
      for (const proj of projectedMapRef.current.values()) {
        if (!proj.visible) continue;
        const d = Math.hypot(proj.sx - sx, proj.sy - sy);
        if (d <= proj.screenR + 10 && proj.cz < closestDepth) {
          closestDepth = proj.cz;
          hit = proj.sim;
        }
      }
      return hit;
    };

    const onContextMenu = (e: MouseEvent) => e.preventDefault();

    const onMouseDown = (e: MouseEvent) => {
      const rect = canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;
      lastMouseRef.current = { x: e.clientX, y: e.clientY };
      dragMovedRef.current = false;

      if (e.button === 2 || e.shiftKey) {
        dragModeRef.current = "pan";
        return;
      }

      const hit = pickNodeAt(sx, sy);
      if (hit) {
        draggedIdRef.current = hit.id;
        dragModeRef.current = "star";
        physicsAwakeRef.current = true;
      } else {
        dragModeRef.current = "orbit";
        camRef.current.velYaw = 0;
        camRef.current.velPitch = 0;
      }
    };

    const onMouseMove = (e: MouseEvent) => {
      const rect = canvas.getBoundingClientRect();
      const sx = e.clientX - rect.left;
      const sy = e.clientY - rect.top;
      const dx = e.clientX - lastMouseRef.current.x;
      const dy = e.clientY - lastMouseRef.current.y;
      lastMouseRef.current = { x: e.clientX, y: e.clientY };

      if (dragModeRef.current !== "none" && Math.hypot(dx, dy) > 1.5) {
        dragMovedRef.current = true;
      }

      const cam = camRef.current;
      if (dragModeRef.current === "orbit") {
        cam.targetYaw += dx * 0.0065;
        cam.targetPitch = Math.max(-1.28, Math.min(1.28, cam.targetPitch + dy * 0.0055));
        cam.velYaw = dx * 0.0022;
        cam.velPitch = dy * 0.0018;
        canvas.style.cursor = "grabbing";
        return;
      }

      if (dragModeRef.current === "pan") {
        const panScale = cam.dist / 680;
        const cosY = Math.cos(cam.yaw);
        const sinY = Math.sin(cam.yaw);
        cam.targetLookX -= dx * cosY * panScale;
        cam.targetLookZ -= dx * sinY * panScale;
        cam.targetLookY -= dy * panScale;
        canvas.style.cursor = "move";
        return;
      }

      if (dragModeRef.current === "star" && draggedIdRef.current) {
        const sim = simMapRef.current.get(draggedIdRef.current);
        const proj = projectedMapRef.current.get(draggedIdRef.current);
        if (sim && proj) {
          const factor = 1 / Math.max(0.25, proj.scale);
          const cosY = Math.cos(cam.yaw);
          const sinY = Math.sin(cam.yaw);
          sim.x += dx * cosY * factor;
          sim.z += dx * sinY * factor;
          sim.y += dy * factor;
          sim.vx = 0;
          sim.vy = 0;
          sim.vz = 0;
        }
        canvas.style.cursor = "grabbing";
        return;
      }

      const hit = pickNodeAt(sx, sy);
      hoveredIdRef.current = hit?.id ?? null;
      canvas.style.cursor = hit ? "pointer" : "grab";
    };

    const onMouseUp = () => {
      if (dragModeRef.current === "star" && draggedIdRef.current) {
        const sim = simMapRef.current.get(draggedIdRef.current);
        if (sim) {
          if (dragMovedRef.current) {
            sim.pinned = true;
            onPinNodePosition(sim.id, Math.round(sim.x), Math.round(sim.y));
          } else {
            onSelectNode(sim.id);
          }
        }
        draggedIdRef.current = null;
      } else if (dragModeRef.current === "orbit" && !dragMovedRef.current) {
        onSelectNode(null);
      }
      dragModeRef.current = "none";
    };

    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const cam = camRef.current;
      const factor = Math.exp((e.deltaY > 0 ? 1 : -1) * 0.1);
      cam.targetDist = Math.max(210, Math.min(1380, cam.targetDist * factor));
      setZoomPct(Math.round((690 / cam.targetDist) * 100));
    };

    canvas.addEventListener("contextmenu", onContextMenu);
    canvas.addEventListener("mousedown", onMouseDown);
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    canvas.addEventListener("wheel", onWheel, { passive: false });

    let rafId = 0;
    const t0 = performance.now();

    // Pre-bake 64x64 offscreen star corona sprites ONCE per color instead of allocating
    // radial gradients every frame!
    const getCoronaSprite = (color: string): HTMLCanvasElement => {
      const existing = starSpriteCacheRef.current.get(color);
      if (existing) return existing;
      const off = document.createElement("canvas");
      off.width = 64;
      off.height = 64;
      const octx = off.getContext("2d");
      if (octx) {
        const g = octx.createRadialGradient(32, 32, 3, 32, 32, 32);
        g.addColorStop(0, `${color}88`);
        g.addColorStop(0.42, `${color}2C`);
        g.addColorStop(1, "rgba(0,0,0,0)");
        octx.fillStyle = g;
        octx.fillRect(0, 0, 64, 64);
      }
      starSpriteCacheRef.current.set(color, off);
      return off;
    };

    // Pre-bake 128x128 offscreen nebula halo sprites ONCE per constellation color (zero per-frame gradients!)
    const getNebulaSprite = (color: string): HTMLCanvasElement => {
      const existing = nebulaSpriteCacheRef.current.get(color);
      if (existing) return existing;
      const off = document.createElement("canvas");
      off.width = 128;
      off.height = 128;
      const octx = off.getContext("2d");
      if (octx) {
        const g = octx.createRadialGradient(64, 64, 5, 64, 64, 64);
        g.addColorStop(0, `${color}24`);
        g.addColorStop(0.5, `${color}0B`);
        g.addColorStop(1, "rgba(0,0,0,0)");
        octx.fillStyle = g;
        octx.fillRect(0, 0, 128, 128);
      }
      nebulaSpriteCacheRef.current.set(color, off);
      return off;
    };

    const stepPhysics3D = () => {
      if (!physicsAwakeRef.current) return;
      const list = simNodesRef.current;
      const map = simMapRef.current;
      const edgeList = edgesRef.current;
      const count = list.length;
      if (count === 0) {
        physicsAwakeRef.current = false;
        return;
      }

      // 1. 3D Soft Repulsion
      const repulseDist = 215;
      const repulseSq = repulseDist * repulseDist;
      for (let i = 0; i < count; i++) {
        const a = list[i];
        for (let j = i + 1; j < count; j++) {
          const b = list[j];
          const dx = b.x - a.x;
          const dy = b.y - a.y;
          const dz = b.z - a.z;
          const d2 = dx * dx + dy * dy + dz * dz + 1.0;
          if (d2 > repulseSq) continue;
          const d = Math.sqrt(d2);
          const force = (175 / d2) * Math.min(1.0, (repulseDist - d) / repulseDist + 0.25);
          const fx = (dx / d) * force;
          const fy = (dy / d) * force;
          const fz = (dz / d) * force;
          if (!a.pinned && draggedIdRef.current !== a.id) {
            a.vx -= fx;
            a.vy -= fy;
            a.vz -= fz;
          }
          if (!b.pinned && draggedIdRef.current !== b.id) {
            b.vx += fx;
            b.vy += fy;
            b.vz += fz;
          }
        }
      }

      // 2. 3D Synaptic Spring Tension
      for (const e of edgeList) {
        const a = map.get(e.source_id);
        const b = map.get(e.target_id);
        if (!a || !b) continue;
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const dz = b.z - a.z;
        const dist = Math.hypot(dx, dy, dz) || 1;
        const targetDist = 92 + (1 - e.weight) * 65;
        const pull = (dist - targetDist) * 0.0075 * (0.45 + e.weight);
        const fx = (dx / dist) * pull;
        const fy = (dy / dist) * pull;
        const fz = (dz / dist) * pull;
        if (!a.pinned && draggedIdRef.current !== a.id) {
          a.vx += fx;
          a.vy += fy;
          a.vz += fz;
        }
        if (!b.pinned && draggedIdRef.current !== b.id) {
          b.vx -= fx;
          b.vy -= fy;
          b.vz -= fz;
        }
      }

      // 3. 3D Constellation Sector Gravity + Smooth Damping + Kinetic-Energy Sleep
      let totalEnergy = 0;
      for (const n of list) {
        if (n.pinned || draggedIdRef.current === n.id) continue;
        n.vx += (n.anchorX - n.x) * 0.0042;
        n.vy += (n.anchorY - n.y) * 0.0042;
        n.vz += (n.anchorZ - n.z) * 0.0042;
        n.vx *= 0.85;
        n.vy *= 0.85;
        n.vz *= 0.85;
        const speed = Math.hypot(n.vx, n.vy, n.vz);
        if (speed > 7.5) {
          n.vx = (n.vx / speed) * 7.5;
          n.vy = (n.vy / speed) * 7.5;
          n.vz = (n.vz / speed) * 7.5;
        }
        n.x += n.vx;
        n.y += n.vy;
        n.z += n.vz;
        totalEnergy += speed * speed;
      }

      if (totalEnergy < 0.04 && dragModeRef.current !== "star") {
        physicsAwakeRef.current = false;
      }
    };

    const draw = (now: number) => {
      // Truly halt RAF timer when window/tab is hidden so background Pulse uses ~0% GPU/CPU
      if (document.visibilityState !== "visible") {
        rafId = 0;
        return;
      }

      const activeBrain = inferenceActiveRef.current;
      const elapsed = (now - t0) * 0.001;
      stepPhysics3D();

      const cam = camRef.current;

      // Living automatic cosmic orbital drift + user inertia
      if (dragModeRef.current === "none") {
        if (Math.abs(cam.velYaw) > 0.0001 || Math.abs(cam.velPitch) > 0.0001) {
          cam.targetYaw += cam.velYaw;
          cam.targetPitch = Math.max(-1.28, Math.min(1.28, cam.targetPitch + cam.velPitch));
          cam.velYaw *= 0.92;
          cam.velPitch *= 0.92;
        } else if (autoOrbitRef.current && !hoveredIdRef.current && !selectedRef.current) {
          cam.targetYaw += 0.0019;
        }
      }

      cam.yaw += (cam.targetYaw - cam.yaw) * 0.12;
      cam.pitch += (cam.targetPitch - cam.pitch) * 0.12;
      cam.dist += (cam.targetDist - cam.dist) * 0.12;
      cam.lookX += (cam.targetLookX - cam.lookX) * 0.1;
      cam.lookY += (cam.targetLookY - cam.lookY) * 0.1;
      cam.lookZ += (cam.targetLookZ - cam.lookZ) * 0.1;

      const cosY = Math.cos(cam.yaw);
      const sinY = Math.sin(cam.yaw);
      const cosP = Math.cos(cam.pitch + Math.sin(elapsed * 0.28) * 0.018);
      const sinP = Math.sin(cam.pitch + Math.sin(elapsed * 0.28) * 0.018);
      const fov = Math.min(width, height) * 0.92;
      const cxScreen = width * 0.5;
      const cyScreen = height * 0.5;

      const project3D = (wx: number, wy: number, wz: number) => {
        const dx = wx - cam.lookX;
        const dy = wy - cam.lookY;
        const dz = wz - cam.lookZ;
        // Rotate around Y (yaw)
        const rx = dx * cosY - dz * sinY;
        const rz1 = dx * sinY + dz * cosY;
        // Rotate around X (pitch)
        const ry = dy * cosP - rz1 * sinP;
        const rz = dy * sinP + rz1 * cosP;
        const cz = rz + cam.dist;
        if (cz < 45) {
          return { sx: 0, sy: 0, cz, scale: 0, visible: false };
        }
        const scale = fov / cz;
        return {
          sx: cxScreen + rx * scale,
          sy: cyScreen + ry * scale,
          cz,
          scale,
          visible: true,
        };
      };

      ctx.save();
      ctx.scale(dpr, dpr);

      // 1. Deep Futuristic Space Gradient Backdrop (cached on resize — zero allocation/frame)
      ctx.fillStyle = cachedBgGrad ?? "#020a12";
      ctx.fillRect(0, 0, width, height);

      // 2. Volumetric 3D Rotating Background Starfield
      for (const s of deepStarsRef.current) {
        const rx = s.x * cosY - s.z * sinY;
        const rz1 = s.x * sinY + s.z * cosY;
        const ry = s.y * cosP - rz1 * sinP;
        const rz = s.y * sinP + rz1 * cosP;
        const cz = rz + 1250;
        if (cz < 80) continue;
        const sc = fov / cz;
        const sx = cxScreen + rx * sc;
        const sy = cyScreen + ry * sc;
        if (sx < -5 || sx > width + 5 || sy < -5 || sy > height + 5) continue;
        const twinkle = s.baseAlpha * (0.62 + 0.38 * Math.sin(elapsed * s.speed + s.phase));
        ctx.globalAlpha = twinkle;
        ctx.fillStyle = s.tint;
        ctx.fillRect(sx, sy, s.size, s.size);
      }
      ctx.globalAlpha = 1;

      // 3. Futuristic 3D Holographic Orbital Meridian Rings (Astrolabe Reference Frame)
      const drawOrbitalRing = (radius: number, tiltX: number, tiltZ: number, stroke: string, dashed: boolean) => {
        const segs = 72;
        ctx.save();
        ctx.beginPath();
        let started = false;
        const ctxA = Math.cos(tiltX);
        const stxA = Math.sin(tiltX);
        const ctzA = Math.cos(tiltZ);
        const stzA = Math.sin(tiltZ);
        for (let i = 0; i <= segs; i++) {
          const a = (i / segs) * Math.PI * 2;
          const x0 = Math.cos(a) * radius;
          const y0 = 0;
          const z0 = Math.sin(a) * radius;
          // Apply ring tilt
          const y1 = y0 * ctxA - z0 * stxA;
          const z1 = y0 * stxA + z0 * ctxA;
          const x2 = x0 * ctzA - y1 * stzA;
          const y2 = x0 * stzA + y1 * ctzA;
          const p = project3D(x2, y2, z1);
          if (!p.visible) {
            started = false;
            continue;
          }
          if (!started) {
            ctx.moveTo(p.sx, p.sy);
            started = true;
          } else {
            ctx.lineTo(p.sx, p.sy);
          }
        }
        ctx.strokeStyle = stroke;
        ctx.lineWidth = 1;
        if (dashed) ctx.setLineDash([4, 8]);
        ctx.stroke();
        ctx.restore();
      };

      drawOrbitalRing(325, 0.14, elapsed * 0.04, "rgba(34, 211, 238, 0.11)", false);
      drawOrbitalRing(235, -0.52, -elapsed * 0.055, "rgba(45, 212, 191, 0.095)", true);
      drawOrbitalRing(410, 0.85, elapsed * 0.025, "rgba(16, 185, 129, 0.075)", true);

      // 3B. DARWIN Living Beating Heart Core at 3D Origin (0, 0, 0) — Audio-Reactive at 60fps (Zero React Re-Renders)
      const voiceVis = voiceVisualRef?.current;
      const vState = voiceVis?.state ?? "idle";
      const targetVoiceLvl =
        vState === "speaking" || vState === "listening"
          ? Math.max(0.08, Math.min(1, voiceVis?.level ?? 0))
          : vState === "thinking" || vState === "transcribing"
            ? 0.25 + 0.12 * Math.sin(elapsed * 5.2)
            : vState === "standby"
              ? 0.08
              : 0;
      smoothVoiceLevelRef.current += (targetVoiceLvl - smoothVoiceLevelRef.current) * 0.22;
      const vLvl = smoothVoiceLevelRef.current;

      const coreProj = project3D(0, 0, 0);
      if (coreProj.visible) {
        const beatFreq = vState === "speaking" ? 3.2 : activeBrain || vState === "listening" ? 2.4 : 1.35;
        const beat = Math.pow(0.5 + 0.5 * Math.sin(elapsed * beatFreq * Math.PI), 2);
        const voiceBoost = 1 + vLvl * 0.65;
        const coreR = Math.max(12, Math.min(46, 24 * coreProj.scale * (0.9 + beat * 0.22) * voiceBoost));
        const heartColor =
          vState === "speaking"
            ? "#34D399"
            : vState === "listening"
              ? "#22D3EE"
              : vState === "transcribing"
                ? "#38BDF8"
                : "#22D3EE";
        const heartSprite = getCoronaSprite(heartColor);
        ctx.globalAlpha = Math.min(0.95, 0.32 + beat * 0.28 + vLvl * 0.38);
        ctx.drawImage(
          heartSprite,
          coreProj.sx - coreR * 2.2,
          coreProj.sy - coreR * 2.2,
          coreR * 4.4,
          coreR * 4.4
        );
        ctx.globalAlpha = 1;

        // Expanding sonar pulse wave radiating outward from DARWIN's heart
        const wave = (elapsed * (vState === "speaking" ? 0.95 : activeBrain || vState === "listening" ? 0.65 : 0.38)) % 1;
        ctx.beginPath();
        ctx.arc(
          coreProj.sx,
          coreProj.sy,
          coreR * 0.6 + wave * Math.min(115, (64 + vLvl * 42) * coreProj.scale),
          0,
          Math.PI * 2
        );
        ctx.strokeStyle =
          vState === "speaking"
            ? `rgba(52, 211, 153, ${((1 - wave) * (0.38 + vLvl * 0.32)).toFixed(3)})`
            : `rgba(34, 211, 238, ${((1 - wave) * (0.34 + vLvl * 0.3)).toFixed(3)})`;
        ctx.lineWidth = 1.25 + vLvl * 1.1;
        ctx.stroke();

        // Live Voice Resonance Halo (concentric audio-reactive ring during Live Voice Link)
        if (vLvl > 0.04) {
          ctx.beginPath();
          ctx.arc(
            coreProj.sx,
            coreProj.sy,
            coreR * (0.95 + vLvl * 0.95),
            0,
            Math.PI * 2
          );
          ctx.strokeStyle =
            vState === "speaking"
              ? `rgba(52, 211, 153, ${(0.28 + vLvl * 0.45).toFixed(3)})`
              : `rgba(34, 211, 238, ${(0.25 + vLvl * 0.45).toFixed(3)})`;
          ctx.lineWidth = 1.5 + vLvl * 1.5;
          ctx.stroke();
        }

        // Crisp glowing core nucleus
        ctx.beginPath();
        ctx.arc(
          coreProj.sx,
          coreProj.sy,
          Math.max(2.6, Math.min(8.5, (4.5 + vLvl * 2.5) * coreProj.scale)),
          0,
          Math.PI * 2
        );
        ctx.fillStyle = vState === "speaking" ? "#D1FAE5" : "#ECFEFF";
        ctx.fill();
      }

      // 4. Project all 3D Stars with Organic Living Float / Hover Offsets
      const list = simNodesRef.current;
      const projMap = new Map<string, ProjectedNode>();
      const projectedList: ProjectedNode[] = [];

      for (const sim of list) {
        // Living zero-gravity floating hover motion
        const bobX = Math.sin(elapsed * sim.bobSpeed + sim.phaseX) * sim.bobAmp;
        const bobY = Math.cos(elapsed * (sim.bobSpeed * 0.88) + sim.phaseY) * (sim.bobAmp * 1.15);
        const bobZ = Math.sin(elapsed * (sim.bobSpeed * 0.72) + sim.phaseZ) * sim.bobAmp;
        const wx = sim.x + bobX;
        const wy = sim.y + bobY;
        const wz = sim.z + bobZ;
        const p = project3D(wx, wy, wz);
        const proj: ProjectedNode = {
          sim,
          wx,
          wy,
          wz,
          sx: p.sx,
          sy: p.sy,
          cz: p.cz,
          scale: p.scale,
          screenR: Math.max(2.2, Math.min(16, sim.radius * p.scale)),
          visible: p.visible,
        };
        projMap.set(sim.id, proj);
        if (p.visible) projectedList.push(proj);
      }
      projectedMapRef.current = projMap;

      const edgeList = edgesRef.current;
      const constList = constellationsRef.current;
      const selectedId = selectedRef.current;
      const isIsolatedMode = selectedId !== null && isolationDepthRef.current > 0;
      const targetIsoFade = isIsolatedMode ? 1 : 0;
      isolationFadeRef.current += (targetIsoFade - isolationFadeRef.current) * 0.15;
      const isoFade = isolationFadeRef.current;

      const focusId = selectedId ?? hoveredIdRef.current;
      const actNodes = activatedNodesRef.current;
      const actEdges = activatedEdgesRef.current;
      const anchors = anchorMapRef.current;
      const edgePhases = edgePhaseMapRef.current;

      const neighborSet = new Set<string>();
      const hop1Set = new Set<string>();
      if (focusId) {
        neighborSet.add(focusId);
        hop1Set.add(focusId);
        for (const e of edgeList) {
          if (e.source_id === focusId) {
            neighborSet.add(e.target_id);
            hop1Set.add(e.target_id);
          }
          if (e.target_id === focusId) {
            neighborSet.add(e.source_id);
            hop1Set.add(e.source_id);
          }
        }
        // Optional 2-Hop Neighborhood Expansion when user switches isolation pill to "2-Hop"
        if (selectedId && isolationDepthRef.current === 2) {
          for (const e of edgeList) {
            if (hop1Set.has(e.source_id)) neighborSet.add(e.target_id);
            if (hop1Set.has(e.target_id)) neighborSet.add(e.source_id);
          }
        }
      }

      // 5. Render Volumetric 3D Constellation Nebula Halos (Pre-Baked Sprites — Zero Per-Frame Gradients!)
      const projectedNebulas = constList
        .map((c, idx) => {
          let sumX = 0;
          let sumY = 0;
          let sumZ = 0;
          let cnt = 0;
          for (const pn of projectedList) {
            if (pn.sim.data.constellation_id === c.id) {
              sumX += pn.wx;
              sumY += pn.wy;
              sumZ += pn.wz;
              cnt++;
            }
          }
          const fallback = anchors.get(c.id) ?? constellationAnchor3D(c, idx, constList.length);
          const cx = cnt > 0 ? sumX / cnt : fallback.x;
          const cy = cnt > 0 ? sumY / cnt : fallback.y;
          const cz = cnt > 0 ? sumZ / cnt : fallback.z;
          const p = project3D(cx, cy, cz);
          return { c, cnt, p };
        })
        .filter((x) => x.p.visible)
        .sort((a, b) => b.p.cz - a.p.cz);

      for (const { c, cnt, p } of projectedNebulas) {
        const depthFade = Math.max(0.25, Math.min(1.0, 760 / p.cz));
        const isoNebulaDim = isIsolatedMode ? 1 - isoFade * 0.92 : 1;
        const haloR = Math.max(55, Math.min(260, (72 + Math.sqrt(Math.max(1, cnt)) * 34) * p.scale));
        const nebulaSprite = getNebulaSprite(c.color);
        ctx.globalAlpha = isoNebulaDim;
        ctx.drawImage(nebulaSprite, p.sx - haloR, p.sy - haloR, haloR * 2, haloR * 2);
        ctx.globalAlpha = 1;

        if (!isIsolatedMode) {
          // Futuristic bracketed 3D sector label
          ctx.save();
          ctx.globalAlpha = depthFade * 0.78 * isoNebulaDim;
          ctx.font = `600 ${Math.max(8.5, Math.min(11.5, 10.5 * p.scale)).toFixed(1)}px Inter, system-ui, sans-serif`;
          ctx.fillStyle = c.color;
          ctx.textAlign = "center";
          ctx.fillText(`⌈ ${c.name.toUpperCase()} ⌋`, p.sx, p.sy - haloR * 0.52);
          ctx.restore();
        }
      }

      // 6. Render 3D Synaptic Energy Filaments (Depth-Sorted, Sleek Capped Line Widths)
      const sortedEdges = edgeList
        .map((e) => {
          const a = projMap.get(e.source_id);
          const b = projMap.get(e.target_id);
          if (!a || !b || !a.visible || !b.visible) return null;
          return { e, a, b, avgZ: (a.cz + b.cz) * 0.5 };
        })
        .filter((x): x is { e: DarwinEdge; a: ProjectedNode; b: ProjectedNode; avgZ: number } => x !== null)
        .sort((x, y) => y.avgZ - x.avgZ);

      for (const { e, a, b, avgZ } of sortedEdges) {
        const isActivated = actEdges.has(e.id);
        const isDirectFocusEdge =
          focusId !== null && (e.source_id === focusId || e.target_id === focusId);
        const isIsolatedSubgraphEdge =
          isIsolatedMode && neighborSet.has(e.source_id) && neighborSet.has(e.target_id);
        const isFocusEdge = isDirectFocusEdge || isIsolatedSubgraphEdge;
        const dimmed = focusId !== null && !isFocusEdge && !isActivated;
        if (isIsolatedMode && dimmed && isoFade > 0.7) continue;
        const depthAlpha = Math.max(0.22, Math.min(1.0, 740 / avgZ));
        const avgScale = (a.scale + b.scale) * 0.5;

        let baseColor = [125, 185, 255];
        let alpha = 0.24 * depthAlpha;
        let lw = Math.max(0.6, Math.min(1.85, (0.65 + e.weight * 0.95) * avgScale));

        if (isActivated) {
          baseColor = [34, 211, 238];
          alpha = 0.88;
          lw = Math.max(1.5, Math.min(2.8, 1.9 * avgScale));
        } else if (isFocusEdge) {
          baseColor =
            e.relation_type === "evolves_from" || e.relation_type === "amplifies"
              ? [52, 211, 153]
              : e.relation_type === "contradicts"
                ? [251, 113, 133]
                : e.relation_type === "wikilink"
                  ? [251, 191, 36]
                  : [147, 197, 253];
          alpha = 0.82;
          lw = Math.max(1.2, Math.min(2.4, (1.25 + e.weight * 0.75) * avgScale));
        } else if (dimmed) {
          alpha = 0.05;
          lw = 0.55;
        } else if (e.relation_type === "evolves_from" || e.relation_type === "amplifies") {
          baseColor = [52, 211, 153];
          alpha = 0.36 * depthAlpha;
        } else if (e.relation_type === "wikilink") {
          baseColor = [251, 191, 36];
          alpha = 0.4 * depthAlpha;
        }

        // Subtle organic 3D curve arc
        const mx = (a.sx + b.sx) * 0.5;
        const my = (a.sy + b.sy) * 0.5;
        const dx = b.sx - a.sx;
        const dy = b.sy - a.sy;
        const cx = mx - dy * 0.05;
        const cy = my + dx * 0.05;

        ctx.beginPath();
        ctx.moveTo(a.sx, a.sy);
        ctx.quadraticCurveTo(cx, cy, b.sx, b.sy);
        ctx.strokeStyle = `rgba(${baseColor[0]}, ${baseColor[1]}, ${baseColor[2]}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = lw;
        ctx.stroke();

        // Bioluminescent synaptic energy packets traveling along living pathways
        if (isActivated || isFocusEdge || (!dimmed && e.weight >= 0.68)) {
          const speed = isActivated ? (activeBrain ? 0.82 : 0.65) : activeBrain ? 0.42 : 0.28;
          const phase = ((elapsed * speed + (edgePhases.get(e.id) ?? 0)) % 1 + 1) % 1;
          const inv = 1 - phase;
          const px = inv * inv * a.sx + 2 * inv * phase * cx + phase * phase * b.sx;
          const py = inv * inv * a.sy + 2 * inv * phase * cy + phase * phase * b.sy;
          const pktR = Math.max(1.4, Math.min(3.4, (isActivated ? 2.5 : 1.6) * avgScale));
          ctx.beginPath();
          ctx.arc(px, py, pktR, 0, Math.PI * 2);
          ctx.fillStyle = isActivated ? "#A5F3FC" : "#E0F2FE";
          ctx.fill();
        }
      }

      // 7. Render 3D Stars Back-to-Front (True Perspective Depth!)
      projectedList.sort((a, b) => b.cz - a.cz);
      const labelCandidates: Array<{
        text: string;
        sx: number;
        sy: number;
        fontSize: number;
        bold: boolean;
        fillStyle: string;
        priority: number;
        forceShow: boolean;
        highlightPill: boolean;
      }> = [];

      for (const pn of projectedList) {
        const n = pn.sim;
        const isSelected = selectedRef.current === n.id;
        const isHovered = hoveredIdRef.current === n.id;
        const isActivated = actNodes.has(n.id);
        const isNeighbor = neighborSet.has(n.id);
        const dimmed = focusId !== null && !isNeighbor && !isActivated;

        const depthFactor = Math.max(0.28, Math.min(1.0, 760 / pn.cz));
        const breathe = 0.92 + 0.08 * Math.sin(elapsed * 2.1 + n.phaseX);
        const r = pn.screenR * breathe * (isSelected && isIsolatedMode ? 1.24 : 1);
        const alpha = dimmed
          ? isIsolatedMode
            ? Math.max(0.045, 0.22 * (1 - isoFade))
            : 0.18
          : Math.min(1, Math.max(0.42, n.data.luminosity * depthFactor));

        // Expanding holographic pulse wave on recalled/selected stars
        if (isActivated || isSelected) {
          const pulse = (elapsed * 1.1) % 1;
          ctx.beginPath();
          ctx.arc(pn.sx, pn.sy, r + 4 + pulse * Math.min(30, 22 * pn.scale), 0, Math.PI * 2);
          ctx.strokeStyle = isActivated
            ? `rgba(34, 211, 238, ${((1 - pulse) * 0.78).toFixed(3)})`
            : `rgba(52, 211, 153, ${((1 - pulse) * 0.65).toFixed(3)})`;
          ctx.lineWidth = 1.4;
          ctx.stroke();
        }

        // Volumetric luminous corona (pre-baked offscreen sprite — zero per-frame allocations!)
        const coronaR = r * (isSelected || isHovered || isActivated ? 3.6 : 2.6);
        const sprite = getCoronaSprite(n.color);
        ctx.globalAlpha = dimmed ? (isIsolatedMode ? 0.03 : 0.22) : 0.94;
        ctx.drawImage(sprite, pn.sx - coronaR, pn.sy - coronaR, coronaR * 2, coronaR * 2);
        ctx.globalAlpha = 1;

        // 4-point celestial diamond flare on DARWIN Synthesis Superstars
        if (n.data.kind === "synthesis" && !dimmed) {
          const flare = r * 2.45;
          ctx.strokeStyle = `rgba(167, 243, 208, ${(0.82 * depthFactor).toFixed(3)})`;
          ctx.lineWidth = Math.max(0.8, Math.min(1.8, 1.2 * pn.scale));
          ctx.beginPath();
          ctx.moveTo(pn.sx - flare, pn.sy);
          ctx.lineTo(pn.sx + flare, pn.sy);
          ctx.moveTo(pn.sx, pn.sy - flare);
          ctx.lineTo(pn.sx, pn.sy + flare);
          ctx.stroke();
        }

        // Glowing 3D sphere star body
        ctx.globalAlpha = alpha;
        ctx.beginPath();
        ctx.arc(pn.sx, pn.sy, r, 0, Math.PI * 2);
        ctx.fillStyle = n.color;
        ctx.fill();

        // White-hot plasma core
        ctx.beginPath();
        ctx.arc(pn.sx - r * 0.16, pn.sy - r * 0.16, Math.max(1.2, r * 0.45), 0, Math.PI * 2);
        ctx.fillStyle = "#FFFFFF";
        ctx.fill();
        ctx.globalAlpha = 1;

        // Futuristic rotating holographic reticle on selected / hovered star
        if (isSelected || isHovered) {
          ctx.save();
          ctx.translate(pn.sx, pn.sy);
          ctx.rotate(elapsed * 0.85);
          ctx.beginPath();
          ctx.arc(0, 0, r + 5.5, 0, Math.PI * 2);
          ctx.strokeStyle = isSelected ? "rgba(52, 211, 153, 0.92)" : "rgba(226, 232, 240, 0.78)";
          ctx.lineWidth = 1.25;
          ctx.setLineDash([4, 4]);
          ctx.stroke();
          ctx.restore();
        }

        // Collect candidate labels for collision-free crisp rendering
        const showLabel =
          isSelected ||
          isHovered ||
          isActivated ||
          (isNeighbor && focusId !== null) ||
          pn.scale >= 1.15 ||
          (pn.scale >= 0.82 && (n.data.kind === "synthesis" || n.data.importance >= 0.78));

        if (showLabel && !dimmed) {
          const text = n.data.title.length > 30 ? `${n.data.title.slice(0, 28)}…` : n.data.title;
          const fontSize = Math.max(9.5, Math.min(12.2, 10.2 * Math.min(1.35, pn.scale)));
          const priority = isSelected
            ? 1000
            : isHovered
              ? 900
              : isActivated
                ? 700
                : isNeighbor && focusId !== null
                  ? 520
                  : n.data.kind === "synthesis"
                    ? 360
                    : Math.round((1 / Math.max(0.1, pn.cz)) * 100000) + n.data.importance * 100;

          labelCandidates.push({
            text,
            sx: pn.sx,
            sy: pn.sy + r + 14,
            fontSize,
            bold: isSelected || isHovered || isActivated,
            fillStyle:
              isSelected || isActivated
                ? "#FFFFFF"
                : `rgba(226, 232, 240, ${(0.92 * depthFactor).toFixed(3)})`,
            priority,
            forceShow: isSelected || isHovered || (isIsolatedMode && isNeighbor),
            highlightPill: isSelected || isHovered || isActivated || (isIsolatedMode && isNeighbor),
          });
        }
      }

      // 8. Collision-Free Priority Floating Labels (Never Overlap When Zoomed In!)
      labelCandidates.sort((a, b) => b.priority - a.priority);
      const placedLabels: Array<{ x1: number; y1: number; x2: number; y2: number }> = [];
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";

      for (const lbl of labelCandidates) {
        ctx.font = `${lbl.bold ? "600" : "500"} ${lbl.fontSize.toFixed(1)}px Inter, system-ui, sans-serif`;
        const w = ctx.measureText(lbl.text).width;
        const padX = 7;
        const padY = 4;
        const x1 = lbl.sx - w * 0.5 - padX;
        const x2 = lbl.sx + w * 0.5 + padX;
        const y1 = lbl.sy - lbl.fontSize * 0.5 - padY;
        const y2 = lbl.sy + lbl.fontSize * 0.5 + padY;

        if (!lbl.forceShow) {
          let overlaps = false;
          for (const box of placedLabels) {
            if (x1 < box.x2 && x2 > box.x1 && y1 < box.y2 && y2 > box.y1) {
              overlaps = true;
              break;
            }
          }
          if (overlaps) continue;
        }
        placedLabels.push({ x1, y1, x2, y2 });

        if (lbl.highlightPill) {
          ctx.fillStyle = "rgba(2, 11, 20, 0.78)";
          ctx.beginPath();
          ctx.roundRect(x1 + 2, y1 + 1, x2 - x1 - 4, y2 - y1 - 2, 6);
          ctx.fill();
        }
        ctx.fillStyle = lbl.fillStyle;
        ctx.fillText(lbl.text, lbl.sx, lbl.sy);
      }
      ctx.textBaseline = "alphabetic";

      ctx.restore();
      rafId = window.requestAnimationFrame(draw);
    };

    const onVisChange = () => {
      if (document.visibilityState === "visible" && rafId === 0) {
        rafId = window.requestAnimationFrame(draw);
      }
    };
    document.addEventListener("visibilitychange", onVisChange);

    rafId = window.requestAnimationFrame(draw);
    return () => {
      if (rafId) window.cancelAnimationFrame(rafId);
      document.removeEventListener("visibilitychange", onVisChange);
      ro.disconnect();
      canvas.removeEventListener("contextmenu", onContextMenu);
      canvas.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
      canvas.removeEventListener("wheel", onWheel);
    };
  }, [onPinNodePosition, onSelectNode]);

  return (
    <div ref={containerRef} className="relative w-full h-full overflow-hidden select-none">
      <canvas ref={canvasRef} className="block w-full h-full" />

      {/* FLOATING STAR ISOLATION HUD (Appears automatically when any star is clicked!) */}
      {isolatedInfo && (
        <div
          className="absolute top-14 left-1/2 -translate-x-1/2 z-20 max-w-[min(640px,calc(100%-390px))] px-3 py-2 rounded-2xl border backdrop-blur-xl shadow-2xl space-y-1.5"
          style={{
            backgroundColor: "rgba(4, 13, 24, 0.92)",
            borderColor: "rgba(34, 211, 238, 0.45)",
            boxShadow: "0 12px 36px rgba(0, 0, 0, 0.65), 0 0 24px rgba(34, 211, 238, 0.16)",
          }}
        >
          <div className="flex items-center justify-between gap-2 flex-wrap">
            <div className="flex items-center gap-1.5 min-w-0">
              <Focus className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
              <span className="text-[11px] font-bold text-slate-100 truncate max-w-[200px]">
                {isolatedInfo.node.title}
              </span>
              <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded bg-cyan-500/15 text-cyan-300 shrink-0">
                {isolatedInfo.neighbors.length} links
              </span>
            </div>

            <div className="flex items-center gap-1 shrink-0">
              {(
                [
                  { d: 1 as const, label: "1-Hop" },
                  { d: 2 as const, label: "2-Hop" },
                  { d: 0 as const, label: "Full" },
                ] as const
              ).map((opt) => (
                <button
                  key={opt.d}
                  type="button"
                  onClick={() => setIsolationDepth(opt.d)}
                  className={`px-2 py-0.5 rounded-lg text-[10px] font-mono font-semibold cursor-pointer transition-colors ${
                    isolationDepth === opt.d
                      ? "bg-emerald-500/22 text-emerald-200 border border-emerald-400/45"
                      : "text-slate-400 hover:text-slate-200 border border-transparent"
                  }`}
                >
                  {opt.label}
                </button>
              ))}
              {onDiscardNode && (
                <button
                  type="button"
                  data-noca-label="Discard Isolated Star"
                  onClick={() => onDiscardNode(isolatedInfo.node.id)}
                  className="p-1 rounded-lg hover:bg-rose-500/20 text-slate-400 hover:text-rose-300 cursor-pointer"
                  title="Discard star to DARWIN Trash"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              )}
              <button
                type="button"
                data-noca-label="Exit Isolation"
                onClick={() => {
                  onSelectNode(null);
                  resetCamera();
                }}
                className="px-2 py-0.5 rounded-lg bg-white/8 hover:bg-white/15 text-[10px] font-semibold text-slate-200 flex items-center gap-1 cursor-pointer"
                title="Exit Star Isolation (Esc)"
              >
                <X className="w-3 h-3" />
                Exit
              </button>
            </div>
          </div>

          {isolatedInfo.neighbors.length > 0 && (
            <div className="flex items-center gap-1 overflow-x-auto no-scrollbar pt-0.5">
              <span className="text-[9.5px] font-mono text-slate-500 shrink-0">Jump:</span>
              {isolatedInfo.neighbors.slice(0, 8).map(({ node: nb, relation }) => (
                <button
                  key={nb.id}
                  type="button"
                  onClick={() => onSelectNode(nb.id)}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg border border-cyan-500/25 bg-slate-950/75 hover:border-cyan-400/60 hover:bg-cyan-500/12 text-[10px] text-slate-200 cursor-pointer shrink-0 transition-colors"
                  title={`Hop to ${nb.title} (${relation})`}
                >
                  <span
                    className="w-1.5 h-1.5 rounded-full"
                    style={{ backgroundColor: DARWIN_KIND_COLORS[nb.kind]?.color ?? "#94A3B8" }}
                  />
                  <span className="max-w-[115px] truncate">{nb.title}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}

      {/* Bottom-Left Quick Sector Jump Dock + Archetype Legend (auto-hides cleanly while isolated or Voice HUD active) */}
      {!selectedNodeId && !hideBottomLegend && (
      <div className="absolute bottom-3 left-3 flex flex-col gap-1.5 max-w-[calc(100%-255px)]">
        {constellations.length > 0 && (
          <div className="flex items-center gap-1 flex-wrap">
            {constellations.slice(0, 7).map((c) => (
              <button
                key={c.id}
                type="button"
                onClick={() => flyToConstellation(c.id)}
                className="px-2 py-1 rounded-lg border backdrop-blur-md text-[10px] font-medium flex items-center gap-1.5 cursor-pointer hover:brightness-125 transition-all"
                style={{
                  backgroundColor: "rgba(5, 11, 24, 0.82)",
                  borderColor: `${c.color}44`,
                  color: "#E2E8F0",
                }}
                title={`Fly 3D camera to ${c.name} (${c.star_count} stars)`}
              >
                <span
                  className="w-1.5 h-1.5 rounded-full"
                  style={{ backgroundColor: c.color, boxShadow: `0 0 6px ${c.color}` }}
                />
                <span className="max-w-[120px] truncate">{c.name}</span>
                <span className="font-mono text-[9px] opacity-65">{c.star_count}</span>
              </button>
            ))}
          </div>
        )}
        <div
          className="px-3 py-1.5 rounded-xl border backdrop-blur-md flex items-center gap-3 flex-wrap pointer-events-none"
          style={{
            backgroundColor: "rgba(5, 9, 20, 0.78)",
            borderColor: "rgba(148, 163, 184, 0.16)",
          }}
        >
          {Object.entries(DARWIN_KIND_COLORS).map(([k, meta]) => (
            <div key={k} className="flex items-center gap-1.5 text-[10px] text-slate-300">
              <span
                className="w-2 h-2 rounded-full shrink-0"
                style={{
                  backgroundColor: meta.color,
                  boxShadow: `0 0 7px ${meta.color}`,
                }}
              />
              <span>{meta.label}</span>
            </div>
          ))}
        </div>
        <div className="px-2 text-[9.5px] font-mono text-slate-400/80 flex items-center gap-2 pointer-events-none">
          <Compass className="w-3 h-3 text-cyan-400/80" />
          {inferenceActive
            ? "DARWIN Core Active · Click Star to Isolate · Drag/Arrows to Orbit · Scroll to Zoom"
            : "Click Star to Isolate Network · Drag / Arrows Orbit · Right-Drag Pan · Esc Exit Isolation"}
        </div>
      </div>
      )}

      {/* Bottom-Right Futuristic 3D Camera HUD */}
      <div
        className="absolute bottom-3 right-3 flex items-center gap-1 p-1 rounded-xl border backdrop-blur-md"
        style={{
          backgroundColor: "rgba(5, 9, 20, 0.84)",
          borderColor: "rgba(34, 211, 238, 0.24)",
        }}
      >
        <button
          type="button"
          onClick={() => setAutoOrbit((v) => !v)}
          className="flex items-center gap-1 px-2 py-1 rounded-lg hover:bg-white/10 text-[10.5px] font-mono cursor-pointer"
          style={{ color: autoOrbit ? "#34D399" : "#94A3B8" }}
          title="Toggle live 3D orbital drift"
        >
          {autoOrbit ? <Pause className="w-3 h-3" /> : <Play className="w-3 h-3" />}
          3D Orbit
        </button>
        <div className="w-px h-4 bg-white/10 mx-0.5" />
        <button
          type="button"
          onClick={() => adjustZoom(0.84)}
          className="p-1.5 rounded-lg hover:bg-white/10 text-slate-300 cursor-pointer"
          title="Zoom out"
        >
          <Minus className="w-3.5 h-3.5" />
        </button>
        <span className="px-1 text-[10.5px] font-mono text-cyan-300 min-w-[38px] text-center">
          {zoomPct}%
        </span>
        <button
          type="button"
          onClick={() => adjustZoom(1.2)}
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
          title="Reset 3D Camera"
        >
          <LocateFixed className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
};

export const ConstellationCanvas = React.memo(ConstellationCanvasInner);
ConstellationCanvas.displayName = "ConstellationCanvas";

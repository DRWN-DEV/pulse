import React, { useEffect, useRef, useState } from "react";
import { Compass, LocateFixed, Minus, Pause, Play, Plus } from "lucide-react";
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
  onSelectNode: (nodeId: string | null) => void;
  onPinNodePosition: (nodeId: string, x: number, y: number) => void;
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
  const simNodesRef = useRef<SimNode3D[]>([]);
  const simMapRef = useRef<Map<string, SimNode3D>>(new Map());
  const projectedMapRef = useRef<Map<string, ProjectedNode>>(new Map());
  const deepStarsRef = useRef<DeepStar3D[]>([]);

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
  }, [nodes, edges, constellations]);

  // Smooth 3D Fly-To-Star camera animation
  useEffect(() => {
    if (!flyToNodeId) return;
    const target = simMapRef.current.get(flyToNodeId);
    if (!target) return;
    const cam = camRef.current;
    cam.targetLookX = target.x;
    cam.targetLookY = target.y;
    cam.targetLookZ = target.z;
    cam.targetDist = Math.min(cam.targetDist, 430);
    setZoomPct(Math.round((690 / cam.targetDist) * 100));
  }, [flyToNodeId]);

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

    const stepPhysics3D = () => {
      const list = simNodesRef.current;
      const map = simMapRef.current;
      const edgeList = edgesRef.current;
      const count = list.length;
      if (count === 0) return;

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

      // 3. 3D Constellation Sector Gravity + Smooth Damping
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
      }
    };

    const draw = (now: number) => {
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
        } else if (autoOrbitRef.current && !hoveredIdRef.current) {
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

      // 1. Deep Futuristic Space Gradient Backdrop
      const bg = ctx.createRadialGradient(
        cxScreen,
        cyScreen * 0.88,
        30,
        cxScreen,
        cyScreen,
        Math.max(width, height) * 0.88
      );
      bg.addColorStop(0, "#091326");
      bg.addColorStop(0.45, "#050915");
      bg.addColorStop(1, "#020308");
      ctx.fillStyle = bg;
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

      drawOrbitalRing(325, 0.14, elapsed * 0.04, "rgba(34, 211, 238, 0.085)", false);
      drawOrbitalRing(235, -0.52, -elapsed * 0.055, "rgba(52, 211, 153, 0.075)", true);
      drawOrbitalRing(410, 0.85, elapsed * 0.025, "rgba(129, 140, 248, 0.055)", true);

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
          screenR: Math.max(2.2, sim.radius * p.scale),
          visible: p.visible,
        };
        projMap.set(sim.id, proj);
        if (p.visible) projectedList.push(proj);
      }
      projectedMapRef.current = projMap;

      const edgeList = edgesRef.current;
      const constList = constellationsRef.current;
      const focusId = hoveredIdRef.current ?? selectedRef.current;
      const actNodes = activatedNodesRef.current;
      const actEdges = activatedEdgesRef.current;

      const neighborSet = new Set<string>();
      if (focusId) {
        neighborSet.add(focusId);
        for (const e of edgeList) {
          if (e.source_id === focusId) neighborSet.add(e.target_id);
          if (e.target_id === focusId) neighborSet.add(e.source_id);
        }
      }

      // 5. Render Volumetric 3D Constellation Nebula Halos (Back-to-Front)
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
          const fallback = constellationAnchor3D(c, idx, constList.length);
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
        const haloR = Math.max(55, (72 + Math.sqrt(Math.max(1, cnt)) * 34) * p.scale);
        const grad = ctx.createRadialGradient(p.sx, p.sy, haloR * 0.08, p.sx, p.sy, haloR);
        grad.addColorStop(0, `${c.color}24`);
        grad.addColorStop(0.5, `${c.color}0B`);
        grad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = grad;
        ctx.beginPath();
        ctx.arc(p.sx, p.sy, haloR, 0, Math.PI * 2);
        ctx.fill();

        // Futuristic bracketed 3D sector label
        ctx.save();
        ctx.globalAlpha = depthFade * 0.78;
        ctx.font = `600 ${Math.max(8.5, Math.min(11.5, 10.5 * p.scale)).toFixed(1)}px Inter, system-ui, sans-serif`;
        ctx.fillStyle = c.color;
        ctx.textAlign = "center";
        ctx.fillText(`⌈ ${c.name.toUpperCase()} ⌋`, p.sx, p.sy - haloR * 0.52);
        ctx.restore();
      }

      // 6. Render 3D Synaptic Energy Filaments (Depth-Sorted)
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
        const isFocusEdge = focusId !== null && (e.source_id === focusId || e.target_id === focusId);
        const dimmed = focusId !== null && !isFocusEdge && !isActivated;
        const depthAlpha = Math.max(0.22, Math.min(1.0, 740 / avgZ));

        let baseColor = [125, 185, 255];
        let alpha = 0.24 * depthAlpha;
        let lw = Math.max(0.6, (0.7 + e.weight * 1.1) * ((a.scale + b.scale) * 0.5));

        if (isActivated) {
          baseColor = [34, 211, 238];
          alpha = 0.88;
          lw = Math.max(1.8, 2.2 * ((a.scale + b.scale) * 0.5));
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
          lw = Math.max(1.4, (1.4 + e.weight * 0.9) * ((a.scale + b.scale) * 0.5));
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
        const bend = Math.min(18, Math.hypot(dx, dy) * 0.08);
        const cx = mx - dy * 0.05 + (bend > 0 ? 0 : 0);
        const cy = my + dx * 0.05;

        ctx.beginPath();
        ctx.moveTo(a.sx, a.sy);
        ctx.quadraticCurveTo(cx, cy, b.sx, b.sy);
        ctx.strokeStyle = `rgba(${baseColor[0]}, ${baseColor[1]}, ${baseColor[2]}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = lw;
        ctx.stroke();

        // Bioluminescent synaptic energy packets traveling along living pathways
        if (isActivated || isFocusEdge || (!dimmed && e.weight >= 0.68)) {
          const speed = isActivated ? 0.65 : 0.28;
          const phase = ((elapsed * speed + hashSeed(e.id)) % 1 + 1) % 1;
          const inv = 1 - phase;
          const px = inv * inv * a.sx + 2 * inv * phase * cx + phase * phase * b.sx;
          const py = inv * inv * a.sy + 2 * inv * phase * cy + phase * phase * b.sy;
          const pktR = Math.max(1.4, (isActivated ? 2.8 : 1.7) * ((a.scale + b.scale) * 0.5));
          ctx.beginPath();
          ctx.arc(px, py, pktR, 0, Math.PI * 2);
          ctx.fillStyle = isActivated ? "#A5F3FC" : "#E0F2FE";
          ctx.fill();
        }
      }

      // 7. Render 3D Stars Back-to-Front (True Perspective Depth!)
      projectedList.sort((a, b) => b.cz - a.cz);

      for (const pn of projectedList) {
        const n = pn.sim;
        const isSelected = selectedRef.current === n.id;
        const isHovered = hoveredIdRef.current === n.id;
        const isActivated = actNodes.has(n.id);
        const isNeighbor = neighborSet.has(n.id);
        const dimmed = focusId !== null && !isNeighbor && !isActivated;

        const depthFactor = Math.max(0.28, Math.min(1.0, 760 / pn.cz));
        const breathe = 0.92 + 0.08 * Math.sin(elapsed * 2.1 + n.phaseX);
        const r = pn.screenR * breathe;
        const alpha = dimmed ? 0.18 : Math.min(1, Math.max(0.42, n.data.luminosity * depthFactor));

        // Expanding holographic pulse wave on recalled/selected stars
        if (isActivated || isSelected) {
          const pulse = (elapsed * 1.1) % 1;
          ctx.beginPath();
          ctx.arc(pn.sx, pn.sy, r + 4 + pulse * 22 * pn.scale, 0, Math.PI * 2);
          ctx.strokeStyle = isActivated
            ? `rgba(34, 211, 238, ${((1 - pulse) * 0.78).toFixed(3)})`
            : `rgba(52, 211, 153, ${((1 - pulse) * 0.65).toFixed(3)})`;
          ctx.lineWidth = 1.4;
          ctx.stroke();
        }

        // Volumetric luminous corona
        const coronaR = r * (isSelected || isHovered || isActivated ? 3.8 : 2.75);
        const cGrad = ctx.createRadialGradient(pn.sx, pn.sy, r * 0.25, pn.sx, pn.sy, coronaR);
        cGrad.addColorStop(0, `${n.color}${dimmed ? "1A" : "66"}`);
        cGrad.addColorStop(0.45, `${n.color}${dimmed ? "08" : "22"}`);
        cGrad.addColorStop(1, "rgba(0,0,0,0)");
        ctx.fillStyle = cGrad;
        ctx.beginPath();
        ctx.arc(pn.sx, pn.sy, coronaR, 0, Math.PI * 2);
        ctx.fill();

        // 4-point celestial diamond flare on DARWIN Synthesis Superstars
        if (n.data.kind === "synthesis" && !dimmed) {
          const flare = r * 2.6;
          ctx.strokeStyle = `rgba(167, 243, 208, ${(0.82 * depthFactor).toFixed(3)})`;
          ctx.lineWidth = Math.max(0.8, 1.2 * pn.scale);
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

        // Depth-aware crisp floating label
        const showLabel =
          isSelected ||
          isHovered ||
          isActivated ||
          (isNeighbor && focusId !== null) ||
          pn.scale >= 1.15 ||
          (pn.scale >= 0.82 && (n.data.kind === "synthesis" || n.data.importance >= 0.78));

        if (showLabel && !dimmed) {
          const label = n.data.title.length > 34 ? `${n.data.title.slice(0, 32)}…` : n.data.title;
          const fontSize = Math.max(9.2, Math.min(12.2, 10.4 * pn.scale));
          ctx.font = `${isSelected || isHovered || isActivated ? "600" : "500"} ${fontSize.toFixed(1)}px Inter, system-ui, sans-serif`;
          ctx.textAlign = "center";
          ctx.fillStyle =
            isSelected || isActivated
              ? "#FFFFFF"
              : `rgba(226, 232, 240, ${(0.92 * depthFactor).toFixed(3)})`;
          ctx.fillText(label, pn.sx, pn.sy + r + 13);
        }
      }

      ctx.restore();
      rafId = window.requestAnimationFrame(draw);
    };

    rafId = window.requestAnimationFrame(draw);
    return () => {
      window.cancelAnimationFrame(rafId);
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

      {/* Bottom-Left Archetype Legend + 3D Controls Hint */}
      <div className="absolute bottom-3 left-3 flex flex-col gap-1.5 max-w-[68%] pointer-events-none">
        <div
          className="px-3 py-1.5 rounded-xl border backdrop-blur-md flex items-center gap-3 flex-wrap"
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
        <div className="px-2 text-[9.5px] font-mono text-slate-400/80 flex items-center gap-2">
          <Compass className="w-3 h-3 text-cyan-400/80" />
          Drag space to Orbit 3D · Right-Drag / Shift-Drag to Pan · Scroll to Zoom · Drag Star to Reposition
        </div>
      </div>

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

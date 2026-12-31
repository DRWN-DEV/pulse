import React, { useEffect, useRef } from "react";

interface CinematicStageFxProps {
  /** Changes whenever the workspace stage transitions to a new chamber/view */
  transitionKey: string;
  /** Automatically skipped for reduced-motion users or native WebView2 surfaces */
  disabled?: boolean;
}

interface HoloShard {
  ox: number;
  oy: number;
  dx: number;
  dy: number;
  w: number;
  h: number;
  rot: number;
  hue: string;
  delay: number;
}

/**
 * Ultra-Lightweight GPU-Friendly Fragmentation & Rebuild Transition Overlay.
 *
 * - Sits 100% idle (`display: none`, ZERO requestAnimationFrame loops, 0% CPU) at rest.
 * - On chamber/view transition, executes a crisp 340 ms crystalline fragmentation -> magnetic
 *   re-assembly & holographic scanwave synced with the 3D perspective stage entrance, then
 *   immediately releases all animation frames.
 */
export const CinematicStageFx: React.FC<CinematicStageFxProps> = ({
  transitionKey,
  disabled = false,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const prevKeyRef = useRef<string>(transitionKey);

  useEffect(() => {
    if (prevKeyRef.current === transitionKey) return;
    prevKeyRef.current = transitionKey;
    if (disabled) return;

    const canvas = canvasRef.current;
    const parent = canvas?.parentElement;
    if (!canvas || !parent) return;

    const w = parent.clientWidth;
    const h = parent.clientHeight;
    if (w < 40 || h < 40) return;

    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
    canvas.style.width = `${w}px`;
    canvas.style.height = `${h}px`;
    canvas.style.display = "block";

    const ctx = canvas.getContext("2d");
    if (!ctx) {
      canvas.style.display = "none";
      return;
    }

    // Build deterministic 5x4 holographic crystal shard lattice
    const cols = 5;
    const rows = 4;
    const cellW = w / cols;
    const cellH = h / rows;
    const shards: HoloShard[] = [];
    const hues = ["34, 211, 238", "45, 212, 191", "16, 185, 129", "56, 189, 248"];

    for (let r = 0; r < rows; r++) {
      for (let c = 0; c < cols; c++) {
        const cx = (c + 0.5) * cellW;
        const cy = (r + 0.5) * cellH;
        const nx = (cx - w * 0.5) / Math.max(1, w * 0.5);
        const ny = (cy - h * 0.5) / Math.max(1, h * 0.5);
        const seed = ((r * 7 + c * 13) % 11) / 11;
        shards.push({
          ox: cx,
          oy: cy,
          dx: nx * (36 + seed * 42) + (seed - 0.5) * 18,
          dy: ny * (26 + seed * 32) - 10,
          w: cellW * 0.72,
          h: cellH * 0.68,
          rot: (nx * 0.22 + (seed - 0.5) * 0.26) * (r % 2 === 0 ? 1 : -1),
          hue: hues[(r + c) % hues.length],
          delay: (c * 0.03 + r * 0.025),
        });
      }
    }

    const duration = 340;
    const start = performance.now();
    let raf = 0;

    const frame = (now: number) => {
      const rawT = Math.min(1, (now - start) / duration);
      ctx.save();
      ctx.scale(dpr, dpr);
      ctx.clearRect(0, 0, w, h);

      // Phase curve: 0 -> 0.36 fragment scatter, 0.36 -> 1.0 magnetic rebuild lock-in
      const scatter =
        rawT < 0.36
          ? Math.sin((rawT / 0.36) * Math.PI * 0.5)
          : Math.pow(1 - (rawT - 0.36) / 0.64, 2.1);
      const globalFade = rawT < 0.2 ? rawT / 0.2 : Math.pow(1 - rawT, 1.35);

      for (const s of shards) {
        const lt = Math.max(0, Math.min(1, (rawT - s.delay) / (1 - s.delay)));
        const localScatter =
          lt < 0.38
            ? Math.sin((lt / 0.38) * Math.PI * 0.5)
            : Math.pow(1 - (lt - 0.38) / 0.62, 2.2);
        const px = s.ox + s.dx * localScatter;
        const py = s.oy + s.dy * localScatter;
        const scale = 1 - localScatter * 0.14;
        const alpha = (0.14 * localScatter + 0.05) * globalFade;
        if (alpha < 0.004) continue;

        ctx.save();
        ctx.translate(px, py);
        ctx.rotate(s.rot * localScatter);
        ctx.scale(scale, scale);

        // Chamfered polygonal glass shard
        const hw = s.w * 0.5;
        const hh = s.h * 0.5;
        const cut = 10;
        ctx.beginPath();
        ctx.moveTo(-hw + cut, -hh);
        ctx.lineTo(hw, -hh);
        ctx.lineTo(hw, hh - cut);
        ctx.lineTo(hw - cut, hh);
        ctx.lineTo(-hw, hh);
        ctx.lineTo(-hw, -hh + cut);
        ctx.closePath();

        ctx.fillStyle = `rgba(${s.hue}, ${(alpha * 0.45).toFixed(3)})`;
        ctx.fill();
        ctx.strokeStyle = `rgba(${s.hue}, ${(alpha * 2.2).toFixed(3)})`;
        ctx.lineWidth = 1;
        ctx.stroke();
        ctx.restore();
      }

      // Holographic horizontal plasma rebuild scanbeam sweeping smoothly across the stage
      const beamY = h * rawT;
      const beamAlpha = Math.sin(rawT * Math.PI) * 0.42;
      if (beamAlpha > 0.01) {
        const grad = ctx.createLinearGradient(0, beamY - 26, 0, beamY + 12);
        grad.addColorStop(0, "rgba(34, 211, 238, 0)");
        grad.addColorStop(0.75, `rgba(34, 211, 238, ${(beamAlpha * 0.45).toFixed(3)})`);
        grad.addColorStop(1, `rgba(52, 211, 153, ${beamAlpha.toFixed(3)})`);
        ctx.fillStyle = grad;
        ctx.fillRect(0, beamY - 26, w, 38);

        ctx.fillStyle = `rgba(165, 243, 252, ${(beamAlpha * 1.4).toFixed(3)})`;
        ctx.fillRect(0, beamY, w, 1.5);
      }

      // Subtle corner plasma flash on magnetic lock-in
      if (scatter < 0.35 && rawT > 0.5) {
        const lockA = (1 - rawT) * 0.32;
        ctx.strokeStyle = `rgba(52, 211, 153, ${lockA.toFixed(3)})`;
        ctx.lineWidth = 1.5;
        ctx.strokeRect(4, 4, w - 8, h - 8);
      }

      ctx.restore();

      if (rawT < 1) {
        raf = window.requestAnimationFrame(frame);
      } else {
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        canvas.style.display = "none";
      }
    };

    raf = window.requestAnimationFrame(frame);
    return () => {
      window.cancelAnimationFrame(raf);
      canvas.style.display = "none";
    };
  }, [transitionKey, disabled]);

  return (
    <canvas
      ref={canvasRef}
      aria-hidden="true"
      data-noca-ignore="true"
      className="pointer-events-none absolute inset-0 z-35"
      style={{ display: "none" }}
    />
  );
};

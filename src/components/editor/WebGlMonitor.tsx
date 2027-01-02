import React, { useEffect, useRef, useState } from "react";
import { Film, Upload } from "lucide-react";
import type {
  EditorClip,
  EditorColorGrade,
  EditorMotionGraphic,
  EditorTextElement,
} from "../../types";
import { evaluateClipTransform, lookupLutPreset } from "./editorMath";

export interface ScopesFrameSample {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}

interface Props {
  aspectRatio: string;
  activeClip: EditorClip | null;
  activeMotionGraphics: EditorMotionGraphic[];
  activeTexts: EditorTextElement[];
  colorGrade: EditorColorGrade;
  playhead: number;
  playing: boolean;
  playbackRate: number;
  totalDuration: number;
  useProxy: boolean;
  showSafeZones: boolean;
  showSocialMask: boolean;
  splitCompare: boolean;
  splitPosPct: number;
  onSplitPosChange: (pct: number) => void;
  selectedId: string | null;
  onSelectOverlay: (kind: "motion" | "text", id: string) => void;
  onDragOverlay: (kind: "motion" | "text", id: string, xPct: number, yPct: number) => void;
  onUploadFile: (file: File) => void;
  onPickVideoClick: () => void;
  onFrameSample?: (sample: ScopesFrameSample) => void;
  onVideoRef?: (video: HTMLVideoElement | null) => void;
  onVuLevel?: (rmsLeft: number, rmsRight: number) => void;
}

const VERT_SRC = `#version 300 es
in vec2 a_pos;
out vec2 v_uv;
void main() {
  v_uv = vec2((a_pos.x + 1.0) * 0.5, 1.0 - (a_pos.y + 1.0) * 0.5);
  gl_Position = vec4(a_pos, 0.0, 1.0);
}`;

const FRAG_SRC = `#version 300 es
precision highp float;
in vec2 v_uv;
out vec4 outColor;

uniform sampler2D u_tex;
uniform float u_exposure;
uniform float u_contrast;
uniform float u_highlights;
uniform float u_shadows;
uniform float u_whites;
uniform float u_blacks;
uniform float u_temp;
uniform float u_tint;
uniform float u_saturation;
uniform float u_vibrance;
uniform float u_vignette;
uniform float u_grain;
uniform float u_time;
uniform vec3 u_lift;
uniform vec3 u_gamma;
uniform vec3 u_gain;
uniform vec3 u_lutShadow;
uniform vec3 u_lutHighlight;
uniform float u_lutContrast;
uniform float u_lutSat;
uniform float u_splitCompare;
uniform float u_splitX;
uniform float u_flipH;
uniform float u_flipV;

float hash12(vec2 p) {
  vec3 p3 = fract(vec3(p.xyx) * 0.1031);
  p3 += dot(p3, p3.yzx + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

void main() {
  vec2 uv = v_uv;
  if (u_flipH > 0.5) uv.x = 1.0 - uv.x;
  if (u_flipV > 0.5) uv.y = 1.0 - uv.y;

  vec4 raw = texture(u_tex, uv);
  vec3 col = raw.rgb;

  // Before/After split-screen wipe (left side = raw Rec.709, right side = graded)
  if (u_splitCompare > 0.5 && v_uv.x < u_splitX) {
    outColor = vec4(col, raw.a);
    return;
  }

  // 1. Exposure (photographic stops)
  col *= exp2(u_exposure);

  // 2. White Balance (Temperature & Tint)
  float tShift = u_temp * 0.0022;
  float tintShift = u_tint * 0.0018;
  col.r *= (1.0 + tShift);
  col.b *= (1.0 - tShift);
  col.g *= (1.0 - tintShift);

  // 3. Shadows / Highlights / Whites / Blacks tonal curve
  float luma = dot(col, vec3(0.2126, 0.7152, 0.0722));
  float shadowMask = pow(1.0 - clamp(luma, 0.0, 1.0), 2.2);
  float highMask = pow(clamp(luma, 0.0, 1.0), 2.2);
  col += (u_shadows * 0.0032) * shadowMask;
  col += (u_highlights * 0.0032) * highMask;
  col += (u_whites * 0.0018) * smoothstep(0.65, 1.0, luma);
  col += (u_blacks * 0.0018) * (1.0 - smoothstep(0.0, 0.35, luma));

  // 4. Lift / Gamma / Gain 3-Way Color Wheels
  col = clamp(col * (1.0 - u_lift) + u_lift, 0.0, 2.0);
  col = pow(max(col, vec3(0.0001)), 1.0 / max(u_gamma, vec3(0.15)));
  col *= u_gain;

  // 5. LUT Split-Toning (Shadow/Highlight matrix) + Contrast
  float gLuma = dot(clamp(col, 0.0, 1.0), vec3(0.2126, 0.7152, 0.0722));
  col += mix(u_lutShadow, u_lutHighlight, smoothstep(0.15, 0.85, gLuma));
  float totalContrast = max(0.2, 1.0 + (u_contrast * 0.01) + u_lutContrast);
  col = (col - 0.5) * totalContrast + 0.5;

  // 6. Saturation & Skin-Safe Vibrance
  float finalLuma = dot(col, vec3(0.2126, 0.7152, 0.0722));
  float maxC = max(col.r, max(col.g, col.b));
  float minC = min(col.r, min(col.g, col.b));
  float curSat = maxC - minC;
  float vibBoost = (u_vibrance * 0.01) * (1.0 - curSat);
  float satFactor = max(0.0, (u_saturation * 0.01) * u_lutSat + vibBoost);
  col = mix(vec3(finalLuma), col, satFactor);

  // 7. Optical Vignette
  if (u_vignette > 0.5) {
    vec2 d = (v_uv - 0.5) * 1.414;
    float vig = 1.0 - dot(d, d) * (u_vignette * 0.0075);
    col *= clamp(vig, 0.12, 1.0);
  }

  // 8. Film Grain
  if (u_grain > 0.5) {
    float n = (hash12(v_uv * 512.0 + vec2(u_time * 13.7, u_time * 7.3)) - 0.5);
    col += n * (u_grain * 0.0022);
  }

  outColor = vec4(clamp(col, 0.0, 1.0), raw.a);
}`;

function compileShader(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader | null {
  const s = gl.createShader(type);
  if (!s) return null;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    console.warn("WebGL2 shader compile error:", gl.getShaderInfoLog(s));
    gl.deleteShader(s);
    return null;
  }
  return s;
}

export const WebGlMonitor: React.FC<Props> = ({
  aspectRatio,
  activeClip,
  activeMotionGraphics,
  activeTexts,
  colorGrade,
  playhead,
  playing,
  playbackRate,
  totalDuration,
  useProxy,
  showSafeZones,
  showSocialMask,
  splitCompare,
  splitPosPct,
  onSplitPosChange,
  selectedId,
  onSelectOverlay,
  onDragOverlay,
  onUploadFile,
  onPickVideoClick,
  onFrameSample,
  onVideoRef,
  onVuLevel,
}) => {
  const stageRef = useRef<HTMLDivElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const glStateRef = useRef<{
    gl: WebGL2RenderingContext;
    prog: WebGLProgram;
    tex: WebGLTexture;
    vao: WebGLVertexArrayObject | null;
    uniforms: Record<string, WebGLUniformLocation | null>;
  } | null>(null);
  const sampleCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const lastSampleTsRef = useRef(0);
  const [webglReady, setWebglReady] = useState(true);
  const [glResetTick, setGlResetTick] = useState(0);
  const [draggingOverlay, setDraggingOverlay] = useState<{
    kind: "motion" | "text";
    id: string;
  } | null>(null);
  const [draggingSplit, setDraggingSplit] = useState(false);

  const videoSrc = activeClip
    ? (useProxy && activeClip.proxy_url ? activeClip.proxy_url : activeClip.preview_url) || ""
    : "";

  // Initialize WebGL2 pipeline once on canvas mount + gracefully survive GPU context loss/restore
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const onContextLost = (e: Event) => {
      e.preventDefault();
      glStateRef.current = null;
      setWebglReady(false);
    };
    const onContextRestored = () => {
      setGlResetTick((t) => t + 1);
    };
    canvas.addEventListener("webglcontextlost", onContextLost);
    canvas.addEventListener("webglcontextrestored", onContextRestored);

    const gl = canvas.getContext("webgl2", {
      alpha: false,
      antialias: false,
      preserveDrawingBuffer: true,
      powerPreference: "high-performance",
    });
    if (!gl) {
      setWebglReady(false);
      return () => {
        canvas.removeEventListener("webglcontextlost", onContextLost);
        canvas.removeEventListener("webglcontextrestored", onContextRestored);
      };
    }
    const vs = compileShader(gl, gl.VERTEX_SHADER, VERT_SRC);
    const fs = compileShader(gl, gl.FRAGMENT_SHADER, FRAG_SRC);
    if (!vs || !fs) {
      setWebglReady(false);
      return;
    }
    const prog = gl.createProgram();
    if (!prog) {
      setWebglReady(false);
      return;
    }
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
      console.warn("WebGL2 program link error:", gl.getProgramInfoLog(prog));
      setWebglReady(false);
      return;
    }

    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const buf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(
      gl.ARRAY_BUFFER,
      new Float32Array([-1, -1, 1, -1, -1, 1, -1, 1, 1, -1, 1, 1]),
      gl.STATIC_DRAW
    );
    const posLoc = gl.getAttribLocation(prog, "a_pos");
    gl.enableVertexAttribArray(posLoc);
    gl.vertexAttribPointer(posLoc, 2, gl.FLOAT, false, 0, 0);

    const tex = gl.createTexture();
    if (!tex) {
      setWebglReady(false);
      return;
    }
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);

    const uNames = [
      "u_tex",
      "u_exposure",
      "u_contrast",
      "u_highlights",
      "u_shadows",
      "u_whites",
      "u_blacks",
      "u_temp",
      "u_tint",
      "u_saturation",
      "u_vibrance",
      "u_vignette",
      "u_grain",
      "u_time",
      "u_lift",
      "u_gamma",
      "u_gain",
      "u_lutShadow",
      "u_lutHighlight",
      "u_lutContrast",
      "u_lutSat",
      "u_splitCompare",
      "u_splitX",
      "u_flipH",
      "u_flipV",
    ];
    const uniforms: Record<string, WebGLUniformLocation | null> = {};
    for (const n of uNames) uniforms[n] = gl.getUniformLocation(prog, n);

    glStateRef.current = { gl, prog, tex, vao, uniforms };
    setWebglReady(true);

    return () => {
      canvas.removeEventListener("webglcontextlost", onContextLost);
      canvas.removeEventListener("webglcontextrestored", onContextRestored);
      gl.deleteTexture(tex);
      gl.deleteProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      glStateRef.current = null;
    };
  }, [videoSrc, glResetTick]);

  // Keep parent video ref updated
  useEffect(() => {
    onVideoRef?.(videoRef.current);
  }, [onVideoRef, videoSrc]);

  // Sync video element seek, speed, volume, play/pause
  useEffect(() => {
    const v = videoRef.current;
    if (!v || !activeClip) return;
    const clipSpeed = Math.max(0.25, Math.min(4, activeClip.speed || 1));
    const desiredRate = Math.max(0.25, Math.min(4, Math.abs(playbackRate || 1) * clipSpeed));
    if (Math.abs(v.playbackRate - desiredRate) > 0.02) {
      v.playbackRate = desiredRate;
    }
    const xf = evaluateClipTransform(activeClip, playhead);
    v.muted = Boolean(activeClip.muted) || xf.volume <= 0.01;
    v.volume = Math.max(0, Math.min(1, xf.volume));

    const targetSrcTime = activeClip.in_sec + Math.max(0, playhead - activeClip.start_sec) * clipSpeed;
    if (Number.isFinite(targetSrcTime) && Math.abs(v.currentTime - targetSrcTime) > (playing ? 0.28 : 0.04)) {
      try {
        v.currentTime = Math.max(0, targetSrcTime);
      } catch {
        // ignore while metadata loads
      }
    }
    if (playing && playbackRate > 0) {
      if (v.paused) {
        void v.play().catch(() => {});
      }
    } else if (!v.paused) {
      v.pause();
    }
  }, [activeClip, playhead, playing, playbackRate]);

  // GPU WebGL2 draw loop (runs continuously while playing, or redraws once on grade/seek changes)
  useEffect(() => {
    let raf = 0;
    let alive = true;
    const lut = lookupLutPreset(colorGrade.preset);

    const drawFrame = (nowMs: number) => {
      if (!alive) return;
      const st = glStateRef.current;
      const v = videoRef.current;
      const canvas = canvasRef.current;
      if (st && v && canvas && v.readyState >= 2 && v.videoWidth > 0) {
        const { gl, prog, tex, vao, uniforms } = st;
        const targetW = Math.min(1280, v.videoWidth);
        const targetH = Math.max(2, Math.round((targetW / v.videoWidth) * v.videoHeight));
        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
        }
        gl.viewport(0, 0, canvas.width, canvas.height);
        gl.useProgram(prog);
        gl.bindVertexArray(vao);
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, tex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, v);

        gl.uniform1i(uniforms.u_tex, 0);
        gl.uniform1f(uniforms.u_exposure, colorGrade.exposure ?? 0);
        gl.uniform1f(uniforms.u_contrast, colorGrade.contrast ?? 0);
        gl.uniform1f(uniforms.u_highlights, colorGrade.highlights ?? 0);
        gl.uniform1f(uniforms.u_shadows, colorGrade.shadows ?? 0);
        gl.uniform1f(uniforms.u_whites, colorGrade.whites ?? 0);
        gl.uniform1f(uniforms.u_blacks, colorGrade.blacks ?? 0);
        gl.uniform1f(uniforms.u_temp, colorGrade.temperature ?? 0);
        gl.uniform1f(uniforms.u_tint, colorGrade.tint ?? 0);
        gl.uniform1f(uniforms.u_saturation, colorGrade.saturation ?? 100);
        gl.uniform1f(uniforms.u_vibrance, colorGrade.vibrance ?? 0);
        gl.uniform1f(uniforms.u_vignette, colorGrade.vignette ?? 0);
        gl.uniform1f(uniforms.u_grain, colorGrade.grain ?? 0);
        gl.uniform1f(uniforms.u_time, (nowMs * 0.001) % 60);
        gl.uniform3fv(uniforms.u_lift, colorGrade.lift_rgb ?? [0, 0, 0]);
        gl.uniform3fv(uniforms.u_gamma, colorGrade.gamma_rgb ?? [1, 1, 1]);
        gl.uniform3fv(uniforms.u_gain, colorGrade.gain_rgb ?? [1, 1, 1]);
        gl.uniform3fv(uniforms.u_lutShadow, lut.shadowTint);
        gl.uniform3fv(uniforms.u_lutHighlight, lut.highlightTint);
        gl.uniform1f(uniforms.u_lutContrast, lut.contrastBoost);
        gl.uniform1f(uniforms.u_lutSat, lut.satMult);
        gl.uniform1f(uniforms.u_splitCompare, splitCompare ? 1 : 0);
        gl.uniform1f(uniforms.u_splitX, splitPosPct / 100);
        gl.uniform1f(uniforms.u_flipH, activeClip?.flip_h ? 1 : 0);
        gl.uniform1f(uniforms.u_flipV, activeClip?.flip_v ? 1 : 0);

        gl.drawArrays(gl.TRIANGLES, 0, 6);

        // Throttled 12fps lightweight frame sample for live Lumetri Scopes (120x68)
        if (onFrameSample && nowMs - lastSampleTsRef.current > 85) {
          lastSampleTsRef.current = nowMs;
          if (!sampleCanvasRef.current) {
            sampleCanvasRef.current = document.createElement("canvas");
            sampleCanvasRef.current.width = 120;
            sampleCanvasRef.current.height = 68;
          }
          const sc = sampleCanvasRef.current;
          const ctx = sc.getContext("2d", { willReadFrequently: true });
          if (ctx) {
            ctx.drawImage(canvas, 0, 0, sc.width, sc.height);
            const img = ctx.getImageData(0, 0, sc.width, sc.height);
            onFrameSample({ data: img.data, width: sc.width, height: sc.height });
          }
        }
      }

      // Compute lightweight synthetic VU bar from clip waveform peaks during playback
      if (onVuLevel) {
        if (playing && activeClip && activeClip.waveform_peaks && activeClip.waveform_peaks.length > 0 && !activeClip.muted) {
          const rel = Math.max(0, Math.min(0.999, (playhead - activeClip.start_sec) / Math.max(0.1, activeClip.duration_sec)));
          const idx = Math.floor(rel * activeClip.waveform_peaks.length);
          const peak = (activeClip.waveform_peaks[idx] ?? 0.25) * (activeClip.volume ?? 1);
          const jitter = Math.sin(nowMs * 0.021) * 0.06;
          onVuLevel(Math.max(0, Math.min(1, peak + jitter)), Math.max(0, Math.min(1, peak - jitter * 0.7)));
        } else {
          onVuLevel(0, 0);
        }
      }

      if (playing) {
        raf = requestAnimationFrame(drawFrame);
      }
    };

    raf = requestAnimationFrame(drawFrame);
    const v = videoRef.current;
    const onSeeked = () => {
      raf = requestAnimationFrame(drawFrame);
    };
    v?.addEventListener("seeked", onSeeked);
    v?.addEventListener("loadeddata", onSeeked);

    return () => {
      alive = false;
      cancelAnimationFrame(raf);
      v?.removeEventListener("seeked", onSeeked);
      v?.removeEventListener("loadeddata", onSeeked);
    };
  }, [
    colorGrade,
    playing,
    playhead,
    splitCompare,
    splitPosPct,
    activeClip,
    onFrameSample,
    onVuLevel,
  ]);

  // Direct pointer drag for overlays & split-screen wipe
  useEffect(() => {
    if (!draggingOverlay && !draggingSplit) return;
    const onMove = (e: PointerEvent) => {
      const box = stageRef.current?.getBoundingClientRect();
      if (!box) return;
      const xPct = Math.max(4, Math.min(96, ((e.clientX - box.left) / box.width) * 100));
      const yPct = Math.max(6, Math.min(94, ((e.clientY - box.top) / box.height) * 100));
      if (draggingSplit) {
        onSplitPosChange(Math.round(xPct));
      } else if (draggingOverlay) {
        onDragOverlay(draggingOverlay.kind, draggingOverlay.id, Math.round(xPct), Math.round(yPct));
      }
    };
    const onUp = () => {
      setDraggingOverlay(null);
      setDraggingSplit(false);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [draggingOverlay, draggingSplit, onDragOverlay, onSplitPosChange]);

  const stageAspect =
    aspectRatio === "16:9"
      ? "16 / 9"
      : aspectRatio === "1:1"
        ? "1 / 1"
        : aspectRatio === "4:5"
          ? "4 / 5"
          : "9 / 16";

  const xf = activeClip ? evaluateClipTransform(activeClip, playhead) : null;
  const fallbackLut = lookupLutPreset(colorGrade.preset);
  const progressPct = Math.min(100, (playhead / Math.max(0.5, totalDuration)) * 100);

  return (
    <div
      className="relative flex-1 min-h-0 flex items-center justify-center p-2.5 overflow-hidden select-none"
      onDragOver={(e) => e.preventDefault()}
      onDrop={(e) => {
        e.preventDefault();
        const f = e.dataTransfer.files?.[0];
        if (f) onUploadFile(f);
      }}
    >
      <div
        ref={stageRef}
        className="relative rounded-xl overflow-hidden bg-[#03050a] border border-cyan-400/25 shadow-[0_24px_60px_-14px_rgba(0,0,0,0.92),0_0_0_1px_rgba(34,211,238,0.14)]"
        style={{
          aspectRatio: stageAspect,
          height: aspectRatio === "16:9" ? "auto" : "100%",
          width: aspectRatio === "16:9" ? "min(100%, 760px)" : "auto",
          maxHeight: "100%",
          maxWidth: "100%",
        }}
      >
        {activeClip && videoSrc ? (
          <>
            {/* Hidden video decoder feeding GPU WebGL2 texture */}
            <video
              ref={videoRef}
              key={videoSrc}
              src={videoSrc}
              crossOrigin="anonymous"
              playsInline
              preload="auto"
              className={
                webglReady
                  ? "sr-only"
                  : "w-full h-full object-cover"
              }
              style={
                !webglReady && xf
                  ? {
                      filter: `${fallbackLut.cssFilter} blur(${xf.blur}px)`,
                      opacity: xf.opacity,
                      transform: `translate(${xf.posX}%, ${xf.posY}%) scale(${xf.scale}) rotate(${xf.rotation}deg)`,
                    }
                  : undefined
              }
            />
            {webglReady && (
              <canvas
                ref={canvasRef}
                className="w-full h-full object-cover block"
                style={
                  xf
                    ? {
                        opacity: xf.opacity,
                        filter: xf.blur > 0.2 ? `blur(${xf.blur}px)` : undefined,
                        transform: `translate(${xf.posX}%, ${xf.posY}%) scale(${xf.scale}) rotate(${xf.rotation}deg)`,
                        clipPath:
                          (activeClip.crop_top || activeClip.crop_bottom || activeClip.crop_left || activeClip.crop_right)
                            ? `inset(${activeClip.crop_top ?? 0}% ${activeClip.crop_right ?? 0}% ${activeClip.crop_bottom ?? 0}% ${activeClip.crop_left ?? 0}%)`
                            : undefined,
                        mixBlendMode: (activeClip.blend_mode as React.CSSProperties["mixBlendMode"]) || "normal",
                      }
                    : undefined
                }
              />
            )}
          </>
        ) : (
          <div className="w-full h-full flex flex-col items-center justify-center p-5 text-center gap-3 studio-grid">
            <div className="w-12 h-12 rounded-2xl border border-cyan-400/30 bg-cyan-500/10 flex items-center justify-center shadow-[0_0_24px_rgba(34,211,238,0.18)]">
              <Film className="w-6 h-6 text-cyan-300" />
            </div>
            <div className="space-y-1 max-w-[240px]">
              <div className="text-[12.5px] font-semibold text-slate-100">
                Program Monitor Ready ({aspectRatio})
              </div>
              <div className="text-[10.5px] text-slate-400 leading-relaxed">
                Drop any `.mp4`, `.mov`, `.mkv`, or `.webm` clip here, or import footage to activate GPU WebGL2 grading &amp; live scopes.
              </div>
            </div>
            <button
              type="button"
              onClick={onPickVideoClick}
              className="px-3.5 py-1.5 rounded-lg holo-cta text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Upload className="w-3.5 h-3.5" /> Import Media
            </button>
          </div>
        )}

        {/* Interactive Before/After Grade Wipe Divider */}
        {splitCompare && activeClip && (
          <div
            onPointerDown={(e) => {
              e.stopPropagation();
              setDraggingSplit(true);
            }}
            className="absolute top-0 bottom-0 z-30 cursor-ew-resize group"
            style={{ left: `${splitPosPct}%`, width: "2px", backgroundColor: "#22D3EE" }}
          >
            <div className="absolute top-2 -left-12 px-1.5 py-0.5 rounded bg-black/75 text-[8.5px] font-mono text-slate-300 border border-white/15">
              RAW
            </div>
            <div className="absolute top-2 left-2 px-1.5 py-0.5 rounded bg-cyan-500/80 text-[8.5px] font-mono text-slate-950 font-bold">
              GRADED
            </div>
            <div className="absolute top-1/2 -translate-y-1/2 -left-3 w-6 h-6 rounded-full bg-cyan-400 text-slate-950 flex items-center justify-center text-[10px] font-bold shadow-lg">
              ↔
            </div>
          </div>
        )}

        {/* Safe Zones (Action Safe 90% & Title Safe 80%) */}
        {showSafeZones && (
          <div className="absolute inset-0 pointer-events-none z-10">
            <div className="absolute inset-[5%] border border-dashed border-cyan-300/35" />
            <div className="absolute inset-[10%] border border-dashed border-amber-300/35" />
            <div className="absolute left-1/2 top-0 bottom-0 w-px bg-white/10" />
            <div className="absolute top-1/2 left-0 right-0 h-px bg-white/10" />
          </div>
        )}

        {/* TikTok / Reels / Shorts UI Dead-Zone Mask */}
        {showSocialMask && aspectRatio === "9:16" && (
          <div className="absolute inset-0 pointer-events-none z-10">
            <div className="absolute top-0 left-0 right-0 h-[11%] bg-rose-500/12 border-b border-rose-400/30 flex items-end justify-center pb-1">
              <span className="text-[8px] font-mono text-rose-300 uppercase">Platform Top Bar</span>
            </div>
            <div className="absolute right-0 bottom-[14%] top-[46%] w-[18%] bg-rose-500/15 border-l border-rose-400/30 flex flex-col items-center justify-around py-2">
              <span className="w-5 h-5 rounded-full border border-rose-300/50" />
              <span className="w-5 h-5 rounded-full border border-rose-300/50" />
              <span className="w-5 h-5 rounded-full border border-rose-300/50" />
            </div>
            <div className="absolute bottom-0 left-0 right-0 h-[19%] bg-rose-500/15 border-t border-rose-400/30 p-2 flex items-start">
              <span className="text-[8px] font-mono text-rose-300 uppercase">
                Caption / Music Safe Dead-Zone
              </span>
            </div>
          </div>
        )}

        {/* Live Interactive Motion Graphics Layer */}
        {activeMotionGraphics.map((mg) => {
          const isSel = selectedId === mg.id;
          if (mg.kind === "progress_bar") {
            return (
              <div
                key={mg.id}
                onClick={() => onSelectOverlay("motion", mg.id)}
                className={`absolute left-0 right-0 bottom-2 h-1.5 bg-white/20 cursor-pointer z-20 ${isSel ? "ring-1 ring-white" : ""}`}
              >
                <div
                  className="h-full transition-all duration-75"
                  style={{ width: `${progressPct}%`, backgroundColor: mg.accent_color || "#22D3EE" }}
                />
              </div>
            );
          }
          if (mg.kind === "glow_frame") {
            return (
              <div
                key={mg.id}
                onClick={() => onSelectOverlay("motion", mg.id)}
                className="absolute inset-2 rounded-lg pointer-events-auto cursor-pointer z-10"
                style={{
                  border: `2px solid ${mg.accent_color || "#22D3EE"}`,
                  boxShadow: `inset 0 0 24px ${mg.accent_color || "#22D3EE"}55`,
                }}
              />
            );
          }
          return (
            <div
              key={mg.id}
              onPointerDown={(e) => {
                e.stopPropagation();
                onSelectOverlay("motion", mg.id);
                setDraggingOverlay({ kind: "motion", id: mg.id });
              }}
              className={`absolute px-2.5 py-1.5 rounded-lg border backdrop-blur-md cursor-move z-20 transition-shadow ${isSel ? "ring-2 ring-cyan-300" : ""}`}
              style={{
                left: `${mg.x_pct}%`,
                top: `${mg.y_pct}%`,
                transform: "translate(-50%, -50%)",
                backgroundColor: mg.bg_color || "rgba(4, 12, 22, 0.84)",
                borderColor: mg.accent_color || "#22D3EE",
                color: mg.text_color || "#F8FAFC",
                maxWidth: "84%",
              }}
            >
              <div className="flex items-center gap-1.5">
                <span
                  className="w-1 h-4 rounded-full shrink-0"
                  style={{ backgroundColor: mg.accent_color || "#22D3EE" }}
                />
                <div className="min-w-0">
                  <div className="text-[11px] font-bold leading-tight truncate">{mg.title || mg.label}</div>
                  {mg.subtitle && (
                    <div className="text-[9px] opacity-80 truncate">{mg.subtitle}</div>
                  )}
                </div>
              </div>
            </div>
          );
        })}

        {/* Live Draggable Kinetic Text & Captions Layer */}
        {activeTexts.map((t) => {
          const isSel = selectedId === t.id;
          const display = t.uppercase ? t.text.toUpperCase() : t.text;
          const words = display.split(/\s+/);
          const emph = new Set((t.emphasis_words ?? []).map((w) => w.toLowerCase()));
          return (
            <div
              key={t.id}
              onPointerDown={(e) => {
                e.stopPropagation();
                onSelectOverlay("text", t.id);
                setDraggingOverlay({ kind: "text", id: t.id });
              }}
              className={`absolute px-2.5 py-1 rounded-lg text-center cursor-move z-20 max-w-[90%] ${isSel ? "ring-2 ring-amber-300" : ""}`}
              style={{
                left: `${t.x_pct}%`,
                top: `${t.y_pct}%`,
                transform: "translate(-50%, -50%)",
                backgroundColor: t.bg_color || "rgba(2, 8, 18, 0.72)",
                fontFamily: t.font_family || "Inter, sans-serif",
                fontWeight: t.font_weight || 800,
                fontSize: `${Math.max(11, Math.min(24, t.font_size * 0.34))}px`,
                color: t.color || "#FFFFFF",
                textShadow: `0 2px 10px ${t.stroke_color || "#020617"}`,
                lineHeight: 1.15,
              }}
            >
              {words.map((w, idx) => {
                const isEmph = emph.has(w.toLowerCase().replace(/[^a-z0-9]/g, ""));
                return (
                  <span
                    key={idx}
                    style={{
                      color: isEmph ? t.highlight_color || "#22D3EE" : undefined,
                      marginRight: idx < words.length - 1 ? "0.28em" : 0,
                    }}
                  >
                    {w}
                  </span>
                );
              })}
            </div>
          );
        })}

        {/* WebGL2 GPU Live Badge */}
        {activeClip && (
          <div className="absolute bottom-2 right-2 px-1.5 py-0.5 rounded bg-black/70 border border-white/10 text-[8.5px] font-mono text-cyan-300/90 pointer-events-none z-20">
            {webglReady ? "GPU WebGL2" : "2D"} · {useProxy && activeClip.proxy_url ? "PROXY 720p" : "FULL RES"}
          </div>
        )}
      </div>
    </div>
  );
};

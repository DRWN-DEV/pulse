import type { EditorClip, EditorColorGrade, EditorKeyframe, EditorTrackMeta } from "../../types";

export const DEFAULT_COLOR_GRADE: EditorColorGrade = {
  preset: "neutral",
  exposure: 0,
  contrast: 0,
  highlights: 0,
  shadows: 0,
  whites: 0,
  blacks: 0,
  temperature: 0,
  tint: 0,
  saturation: 100,
  vibrance: 0,
  sharpness: 0,
  vignette: 0,
  grain: 0,
  lift_rgb: [0, 0, 0],
  gamma_rgb: [1, 1, 1],
  gain_rgb: [1, 1, 1],
};

export interface LutPresetDef {
  id: string;
  label: string;
  tag: string;
  swatch: [string, string];
  /** Uniform tint shift [r,g,b] for shadows, [r,g,b] for highlights, contrast, saturation */
  shadowTint: [number, number, number];
  highlightTint: [number, number, number];
  contrastBoost: number;
  satMult: number;
  cssFilter: string;
}

export const LUT_PRESETS: LutPresetDef[] = [
  {
    id: "neutral",
    label: "Rec.709 Neutral",
    tag: "RAW",
    swatch: ["#64748B", "#CBD5E1"],
    shadowTint: [0, 0, 0],
    highlightTint: [0, 0, 0],
    contrastBoost: 0,
    satMult: 1,
    cssFilter: "none",
  },
  {
    id: "cinematic_teal_orange",
    label: "Teal & Orange",
    tag: "CINEMA",
    swatch: ["#0891B2", "#F97316"],
    shadowTint: [-0.04, 0.02, 0.06],
    highlightTint: [0.06, 0.01, -0.05],
    contrastBoost: 0.12,
    satMult: 1.14,
    cssFilter: "contrast(1.12) saturate(1.14) brightness(0.98)",
  },
  {
    id: "kodak_2383",
    label: "Kodak 2383 Print",
    tag: "FILM",
    swatch: ["#0E7490", "#EAB308"],
    shadowTint: [-0.03, 0.01, 0.05],
    highlightTint: [0.07, 0.03, -0.05],
    contrastBoost: 0.16,
    satMult: 1.12,
    cssFilter: "contrast(1.16) saturate(1.12) sepia(0.08)",
  },
  {
    id: "fuji_eterna",
    label: "Fuji Eterna Soft",
    tag: "FILM",
    swatch: ["#0F766E", "#A7F3D0"],
    shadowTint: [-0.01, 0.03, 0.03],
    highlightTint: [0.02, 0.01, -0.01],
    contrastBoost: -0.04,
    satMult: 0.92,
    cssFilter: "contrast(0.96) saturate(0.92) brightness(1.03)",
  },
  {
    id: "high_contrast_punch",
    label: "Viral Punch",
    tag: "SOCIAL",
    swatch: ["#F43F5E", "#38BDF8"],
    shadowTint: [-0.01, 0, 0.01],
    highlightTint: [0.02, 0.02, 0.02],
    contrastBoost: 0.22,
    satMult: 1.24,
    cssFilter: "contrast(1.22) saturate(1.24) brightness(1.02)",
  },
  {
    id: "cyber_neon",
    label: "Cyber Neon",
    tag: "FUTURISTIC",
    swatch: ["#06B6D4", "#A855F7"],
    shadowTint: [0.01, 0.03, 0.09],
    highlightTint: [0.04, -0.02, 0.07],
    contrastBoost: 0.18,
    satMult: 1.32,
    cssFilter: "contrast(1.18) saturate(1.32) hue-rotate(-6deg)",
  },
  {
    id: "golden_hour",
    label: "Golden Hour",
    tag: "WARM",
    swatch: ["#D97706", "#FDE68A"],
    shadowTint: [0.04, 0.01, -0.05],
    highlightTint: [0.09, 0.04, -0.07],
    contrastBoost: 0.08,
    satMult: 1.18,
    cssFilter: "contrast(1.08) saturate(1.18) sepia(0.14)",
  },
  {
    id: "warm_film",
    label: "Warm 35mm",
    tag: "FILM",
    swatch: ["#B45309", "#FCD34D"],
    shadowTint: [0.03, 0.01, -0.03],
    highlightTint: [0.06, 0.03, -0.04],
    contrastBoost: 0.08,
    satMult: 1.1,
    cssFilter: "contrast(1.08) saturate(1.1) sepia(0.12)",
  },
  {
    id: "bleach_bypass",
    label: "Bleach Bypass",
    tag: "GRIT",
    swatch: ["#334155", "#94A3B8"],
    shadowTint: [-0.02, 0, 0.02],
    highlightTint: [0.02, 0.02, 0.01],
    contrastBoost: 0.32,
    satMult: 0.56,
    cssFilter: "contrast(1.32) saturate(0.56)",
  },
  {
    id: "moody_noir",
    label: "Moody Noir",
    tag: "DARK",
    swatch: ["#0F172A", "#64748B"],
    shadowTint: [-0.03, -0.02, 0.02],
    highlightTint: [-0.02, -0.02, -0.01],
    contrastBoost: 0.28,
    satMult: 0.42,
    cssFilter: "contrast(1.28) saturate(0.42) brightness(0.92)",
  },
  {
    id: "crisp_clean",
    label: "Crisp Studio",
    tag: "CLEAN",
    swatch: ["#38BDF8", "#F8FAFC"],
    shadowTint: [0, 0.01, 0.02],
    highlightTint: [0.02, 0.02, 0.02],
    contrastBoost: 0.06,
    satMult: 1.06,
    cssFilter: "contrast(1.06) saturate(1.06) brightness(1.03)",
  },
  {
    id: "hyper_vivid",
    label: "Hyper Vivid",
    tag: "HDR",
    swatch: ["#EC4899", "#10B981"],
    shadowTint: [0, 0.01, 0.02],
    highlightTint: [0.03, 0.02, 0.03],
    contrastBoost: 0.14,
    satMult: 1.44,
    cssFilter: "contrast(1.14) saturate(1.44)",
  },
];

export const DEFAULT_TRACKS: EditorTrackMeta[] = [
  { id: "V2", name: "V2 · B-Roll", kind: "video", muted: false, solo: false, locked: false, visible: true, volume: 1, height_px: 44 },
  { id: "V1", name: "V1 · Main", kind: "video", muted: false, solo: false, locked: false, visible: true, volume: 1, height_px: 58 },
  { id: "FX1", name: "FX1 · Motion", kind: "motion", muted: false, solo: false, locked: false, visible: true, volume: 1, height_px: 34 },
  { id: "T1", name: "T1 · Captions", kind: "text", muted: false, solo: false, locked: false, visible: true, volume: 1, height_px: 34 },
  { id: "A1", name: "A1 · Dialogue", kind: "audio", muted: false, solo: false, locked: false, visible: true, volume: 1, height_px: 36 },
  { id: "A2", name: "A2 · Music/SFX", kind: "audio", muted: false, solo: false, locked: false, visible: true, volume: 0.85, height_px: 36 },
];

export function formatSmpte(secs: number, fps = 30): string {
  const safe = Math.max(0, Number.isFinite(secs) ? secs : 0);
  const f = Math.max(1, Math.round(fps || 30));
  const totalFrames = Math.floor(safe * f + 0.0001);
  const frames = totalFrames % f;
  const totalSec = Math.floor(totalFrames / f);
  const s = totalSec % 60;
  const m = Math.floor(totalSec / 60) % 60;
  const h = Math.floor(totalSec / 3600);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(h)}:${pad(m)}:${pad(s)}:${pad(frames)}`;
}

export function formatShortTime(secs: number): string {
  const safe = Math.max(0, Number.isFinite(secs) ? secs : 0);
  const m = Math.floor(safe / 60);
  const s = Math.floor(safe % 60);
  const d = Math.floor((safe % 1) * 10);
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}.${d}`;
}

export function applyEasing(t: number, easing: string): number {
  const x = Math.max(0, Math.min(1, t));
  switch (easing) {
    case "ease_in":
      return x * x * x;
    case "ease_out":
      return 1 - Math.pow(1 - x, 3);
    case "ease_in_out":
      return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
    case "spring": {
      const c4 = (2 * Math.PI) / 3;
      if (x === 0 || x === 1) return x;
      return Math.pow(2, -8 * x) * Math.sin((x * 10 - 0.75) * c4) + 1;
    }
    default:
      return x;
  }
}

export function interpolateKeyframes(
  keyframes: EditorKeyframe[] | undefined,
  property: string,
  localTimeSec: number,
  fallbackValue: number
): number {
  if (!keyframes || keyframes.length === 0) return fallbackValue;
  const list = keyframes
    .filter((k) => k.property === property)
    .sort((a, b) => a.time_sec - b.time_sec);
  if (list.length === 0) return fallbackValue;
  if (localTimeSec <= list[0].time_sec) return list[0].value;
  if (localTimeSec >= list[list.length - 1].time_sec) return list[list.length - 1].value;

  for (let i = 0; i < list.length - 1; i++) {
    const a = list[i];
    const b = list[i + 1];
    if (localTimeSec >= a.time_sec && localTimeSec <= b.time_sec) {
      const span = Math.max(0.0001, b.time_sec - a.time_sec);
      const rawT = (localTimeSec - a.time_sec) / span;
      const eased = applyEasing(rawT, b.easing || a.easing || "linear");
      return a.value + (b.value - a.value) * eased;
    }
  }
  return fallbackValue;
}

export function evaluateClipTransform(clip: EditorClip, playheadSec: number) {
  const local = Math.max(0, playheadSec - clip.start_sec);
  const progress = Math.max(0, Math.min(1, local / Math.max(0.1, clip.duration_sec)));
  const baseScale = clip.zoom_scale + (clip.zoom_end_scale - clip.zoom_scale) * progress;

  let opacity = interpolateKeyframes(clip.keyframes, "opacity", local, clip.opacity ?? 1);
  if ((clip.fade_in_sec ?? 0) > 0.02 && local < (clip.fade_in_sec ?? 0)) {
    opacity *= Math.max(0, local / (clip.fade_in_sec ?? 0.02));
  }
  const rem = clip.duration_sec - local;
  if ((clip.fade_out_sec ?? 0) > 0.02 && rem < (clip.fade_out_sec ?? 0)) {
    opacity *= Math.max(0, rem / (clip.fade_out_sec ?? 0.02));
  }

  return {
    scale: interpolateKeyframes(clip.keyframes, "scale", local, baseScale),
    posX: interpolateKeyframes(clip.keyframes, "pos_x", local, clip.pan_x ?? 0),
    posY: interpolateKeyframes(clip.keyframes, "pos_y", local, clip.pan_y ?? 0),
    rotation: interpolateKeyframes(clip.keyframes, "rotation", local, clip.rotation ?? 0),
    opacity: Math.max(0, Math.min(1, opacity)),
    blur: interpolateKeyframes(clip.keyframes, "blur", local, clip.blur ?? 0),
    volume: interpolateKeyframes(clip.keyframes, "volume", local, clip.volume ?? 1),
  };
}

export function lookupLutPreset(id: string | undefined): LutPresetDef {
  return LUT_PRESETS.find((p) => p.id === id) ?? LUT_PRESETS[0];
}

export function mergeEffectiveColorGrade(
  globalPreset: string | undefined,
  globalGrade: EditorColorGrade | undefined,
  clipGrade: EditorColorGrade | null | undefined
): EditorColorGrade {
  if (clipGrade) {
    return { ...DEFAULT_COLOR_GRADE, ...clipGrade };
  }
  const base: EditorColorGrade = {
    ...DEFAULT_COLOR_GRADE,
    ...(globalGrade ?? {}),
  };
  if (base.preset === "neutral" && globalPreset && globalPreset !== "neutral") {
    base.preset = globalPreset;
  }
  return base;
}

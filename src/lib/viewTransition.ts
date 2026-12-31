import { flushSync } from "react-dom";

export type StageTransitionStyle = "hyper" | "snappy" | "reduced";

let activeTransition: ViewTransition | null = null;

/**
 * Native Chromium / WebView2 GPU View Transition controller scoped to `pulse-stage`.
 *
 * Unlike hand-drawn 2D canvas overlays, Chromium captures real GPU textures of the
 * outgoing and incoming stage DOM trees and composites percentage-based 3D depth /
 * holographic aperture animations directly on the compositor thread at 60-120fps.
 *
 * Automatically bypassed for:
 * - Native WebView2 views (`social`, `browser`) so OS child HWND clipping never flickers
 * - `reduced` motion profile or OS `prefers-reduced-motion: reduce`
 * - Rapid back-to-back clicks (skips prior transition cleanly without queuing lag)
 */
export function runStageViewTransition(
  update: () => void,
  options?: {
    disabled?: boolean;
    style?: StageTransitionStyle;
  }
): void {
  if (typeof document === "undefined" || options?.disabled) {
    update();
    return;
  }

  const root = document.documentElement;
  const motionAttr = options?.style ?? (root.getAttribute("data-motion") as StageTransitionStyle | null) ?? "hyper";
  const prefersReduced =
    typeof window !== "undefined" &&
    typeof window.matchMedia === "function" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  if (
    motionAttr === "reduced" ||
    prefersReduced ||
    typeof document.startViewTransition !== "function" ||
    root.dataset.pulseThemeVt === "active"
  ) {
    update();
    return;
  }

  // Cancel any in-flight stage transition so rapid clicks remain instant
  if (activeTransition) {
    try {
      activeTransition.skipTransition();
    } catch {
      // Ignore already-finished transition
    }
    activeTransition = null;
  }

  root.dataset.pulseStageVt = motionAttr;

  try {
    const vt = document.startViewTransition(() => {
      flushSync(update);
    });
    activeTransition = vt;
    vt.finished
      .catch(() => {})
      .finally(() => {
        if (activeTransition === vt) {
          activeTransition = null;
          delete root.dataset.pulseStageVt;
        }
      });
  } catch {
    delete root.dataset.pulseStageVt;
    update();
  }
}

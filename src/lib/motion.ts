import type { Transition } from "motion/react";

/**
 * Industry-Standard Calibrated Spring Physics (Apple macOS / Linear / Arc / Raycast)
 * Every transition is interruptible, velocity-preserving, and strictly GPU-composited.
 */
export const springs = {
  /** Shared-element sliding pills (LeftRail active highlight, tab bars, segmented controls) */
  pill: {
    type: "spring",
    stiffness: 520,
    damping: 38,
    mass: 0.85,
  } satisfies Transition,

  /** Modals, Command Palette, Floating Quick-Capture — crisp, zero wobble */
  modal: {
    type: "spring",
    stiffness: 460,
    damping: 34,
    mass: 0.85,
  } satisfies Transition,

  /** Side Drawers (Task Inspector, AI Drawer) — smooth native macOS sheet feel */
  drawer: {
    type: "spring",
    stiffness: 380,
    damping: 36,
    mass: 0.95,
  } satisfies Transition,

  /** View / Page cross-depth glide — zero input lag, effortless settle */
  page: {
    type: "spring",
    stiffness: 400,
    damping: 34,
    mass: 0.8,
  } satisfies Transition,

  /** FLIP list reorder / task complete / toast stack reflow */
  layout: {
    type: "spring",
    stiffness: 440,
    damping: 34,
    mass: 0.85,
  } satisfies Transition,

  /** Tactile micro-interactions (buttons, checkboxes, badges) */
  snappy: {
    type: "spring",
    stiffness: 580,
    damping: 32,
    mass: 0.6,
  } satisfies Transition,

  /** Collapsible sidebar width & split-view pane glide */
  panel: {
    type: "spring",
    stiffness: 360,
    damping: 34,
    mass: 0.9,
  } satisfies Transition,
} as const;

export const easings = {
  outExpo: [0.16, 1, 0.3, 1] as const,
  outQuint: [0.22, 1, 0.36, 1] as const,
  inOutCubic: [0.65, 0, 0.35, 1] as const,
};

export const backdropVariants = {
  initial: { opacity: 0 },
  animate: { opacity: 1, transition: { duration: 0.18, ease: easings.outExpo } },
  exit: { opacity: 0, transition: { duration: 0.15, ease: "easeOut" as const } },
};

export const modalVariants = {
  initial: { opacity: 0, scale: 0.96, y: 10 },
  animate: { opacity: 1, scale: 1, y: 0, transition: springs.modal },
  exit: { opacity: 0, scale: 0.97, y: 6, transition: { duration: 0.14, ease: "easeIn" as const } },
};

export const drawerVariants = {
  initial: { x: "100%", opacity: 0.85 },
  animate: { x: 0, opacity: 1, transition: springs.drawer },
  exit: { x: "100%", opacity: 0.6, transition: { duration: 0.2, ease: easings.outQuint } },
};

export const pageVariants = {
  initial: { opacity: 0, y: 8, scale: 0.992 },
  animate: { opacity: 1, y: 0, scale: 1, transition: springs.page },
  exit: { opacity: 0, y: -4, scale: 0.996, transition: { duration: 0.11, ease: "easeOut" as const } },
};

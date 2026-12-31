import type { Transition } from "motion/react";

/**
 * Calibrated Futuristic Kinetic Spring Physics
 * Strictly GPU-composited (transform + opacity only — zero layout reflow, zero VRAM bloat).
 */
export const springs = {
  /** Shared-element sliding holographic pills (Mode Dock, DARWIN ribbon, segmented controls) */
  pill: {
    type: "spring",
    stiffness: 560,
    damping: 38,
    mass: 0.78,
  } satisfies Transition,

  /** Holographic modals, Command Palette, Floating Quick-Capture — razor-crisp lock-in */
  modal: {
    type: "spring",
    stiffness: 500,
    damping: 35,
    mass: 0.8,
  } satisfies Transition,

  /** Side Drawers & Star Inspector — weightless cyber-glass slide */
  drawer: {
    type: "spring",
    stiffness: 420,
    damping: 36,
    mass: 0.88,
  } satisfies Transition,

  /** Workspace Stage cross-depth transition — kinetic forward glide */
  page: {
    type: "spring",
    stiffness: 440,
    damping: 35,
    mass: 0.75,
  } satisfies Transition,

  /** List reorder, card reflow & toast stack choreography */
  layout: {
    type: "spring",
    stiffness: 460,
    damping: 34,
    mass: 0.82,
  } satisfies Transition,

  /** Micro-interactions (toggles, badges, tactical buttons) */
  snappy: {
    type: "spring",
    stiffness: 620,
    damping: 34,
    mass: 0.56,
  } satisfies Transition,

  /** Sidebar & Split-View pane expansion */
  panel: {
    type: "spring",
    stiffness: 390,
    damping: 34,
    mass: 0.86,
  } satisfies Transition,

  /** Futuristic HUD popover & floating overlay emergence */
  holo: {
    type: "spring",
    stiffness: 520,
    damping: 33,
    mass: 0.72,
  } satisfies Transition,
} as const;

export const easings = {
  outExpo: [0.16, 1, 0.3, 1] as const,
  outQuint: [0.22, 1, 0.36, 1] as const,
  inOutCubic: [0.65, 0, 0.35, 1] as const,
};

export const backdropVariants = {
  initial: { opacity: 0 },
  animate: { opacity: 1, transition: { duration: 0.16, ease: easings.outExpo } },
  exit: { opacity: 0, transition: { duration: 0.13, ease: "easeOut" as const } },
};

export const modalVariants = {
  initial: { opacity: 0, scale: 0.94, y: 14 },
  animate: { opacity: 1, scale: 1, y: 0, transition: springs.modal },
  exit: { opacity: 0, scale: 0.96, y: 8, transition: { duration: 0.13, ease: "easeIn" as const } },
};

export const drawerVariants = {
  initial: { x: "100%", opacity: 0.75 },
  animate: { x: 0, opacity: 1, transition: springs.drawer },
  exit: { x: "100%", opacity: 0.55, transition: { duration: 0.18, ease: easings.outQuint } },
};

export const pageVariants = {
  initial: { opacity: 0, y: 14, scale: 0.964, rotateX: 2.2, rotateY: -2.2 },
  animate: {
    opacity: 1,
    y: 0,
    scale: 1,
    rotateX: 0,
    rotateY: 0,
    transition: springs.page,
  },
  exit: {
    opacity: 0,
    y: -8,
    scale: 1.022,
    rotateX: -1.6,
    rotateY: 1.8,
    transition: { duration: 0.14, ease: easings.outExpo },
  },
};

export const staggerContainer = {
  initial: {},
  animate: {
    transition: {
      staggerChildren: 0.035,
      delayChildren: 0.02,
    },
  },
};

export const staggerItem = {
  initial: { opacity: 0, y: 8, scale: 0.98 },
  animate: { opacity: 1, y: 0, scale: 1, transition: springs.holo },
};

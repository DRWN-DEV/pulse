/**
 * MagicCard — Adapted from Magic UI (MIT License, https://magicui.design)
 * Cursor-tracking radial gradient spotlight + luminous neon border powered by `motion/react`.
 */
import React, { useCallback, useEffect, useRef } from "react";
import {
  motion,
  useMotionTemplate,
  useMotionValue,
  useReducedMotion,
  useSpring,
  type HTMLMotionProps,
  type MotionStyle,
} from "motion/react";

import { cn } from "../../lib/utils";

interface MagicCardBaseProps extends Omit<HTMLMotionProps<"div">, "children"> {
  children?: React.ReactNode;
  className?: string;
  innerClassName?: string;
  gradientSize?: number;
  gradientFrom?: string;
  gradientTo?: string;
  surfaceBg?: string;
  borderBase?: string;
}

interface MagicCardGradientProps extends MagicCardBaseProps {
  mode?: "gradient";
  gradientColor?: string;
  gradientOpacity?: number;
  glowFrom?: never;
  glowTo?: never;
  glowAngle?: never;
  glowSize?: never;
  glowBlur?: never;
  glowOpacity?: never;
}

interface MagicCardOrbProps extends MagicCardBaseProps {
  mode: "orb";
  glowFrom?: string;
  glowTo?: string;
  glowAngle?: number;
  glowSize?: number;
  glowBlur?: number;
  glowOpacity?: number;
  gradientColor?: never;
  gradientOpacity?: never;
}

export type MagicCardProps = MagicCardGradientProps | MagicCardOrbProps;
type ResetReason = "enter" | "leave" | "global" | "init";

function isOrbMode(props: MagicCardProps): props is MagicCardOrbProps {
  return props.mode === "orb";
}

export function MagicCard(props: MagicCardProps) {
  const {
    children,
    className,
    innerClassName,
    gradientSize = 220,
    gradientColor = "rgba(34, 211, 238, 0.14)",
    gradientOpacity = 0.85,
    gradientFrom = "#22d3ee",
    gradientTo = "#10b981",
    surfaceBg = "var(--bg-surface)",
    borderBase = "var(--border-subtle)",
    mode = "gradient",
    glowFrom: rawGlowFrom,
    glowTo: rawGlowTo,
    glowAngle: rawGlowAngle,
    glowSize: rawGlowSize,
    glowBlur: rawGlowBlur,
    glowOpacity: rawGlowOpacity,
    style,
    onPointerMove,
    onPointerEnter,
    onPointerLeave,
    ...rest
  } = props;

  const glowFrom = isOrbMode(props) ? (rawGlowFrom ?? "#22d3ee") : "#22d3ee";
  const glowTo = isOrbMode(props) ? (rawGlowTo ?? "#10b981") : "#10b981";
  const glowAngle = isOrbMode(props) ? (rawGlowAngle ?? 110) : 110;
  const glowSize = isOrbMode(props) ? (rawGlowSize ?? 320) : 320;
  const glowBlur = isOrbMode(props) ? (rawGlowBlur ?? 52) : 52;
  const glowOpacity = isOrbMode(props) ? (rawGlowOpacity ?? 0.5) : 0.5;

  const prefersReducedMotion = useReducedMotion();

  const mouseX = useMotionValue(-gradientSize);
  const mouseY = useMotionValue(-gradientSize);

  const orbX = useSpring(mouseX, { stiffness: 260, damping: 30, mass: 0.55 });
  const orbY = useSpring(mouseY, { stiffness: 260, damping: 30, mass: 0.55 });
  const orbVisible = useSpring(0, { stiffness: 300, damping: 35 });

  const borderBackground = useMotionTemplate`
    linear-gradient(${surfaceBg} 0 0) padding-box,
    radial-gradient(${gradientSize}px circle at ${mouseX}px ${mouseY}px,
      ${gradientFrom},
      ${gradientTo},
      ${borderBase} 100%
    ) border-box
  `;

  const gradientBackground = useMotionTemplate`
    radial-gradient(${gradientSize}px circle at ${mouseX}px ${mouseY}px,
      ${gradientColor},
      transparent 100%
    )
  `;

  const modeRef = useRef(mode);
  const glowOpacityRef = useRef(glowOpacity);
  const gradientSizeRef = useRef(gradientSize);
  const prefersReducedMotionRef = useRef(prefersReducedMotion);
  const detachGlobalListenersRef = useRef<(() => void) | null>(null);

  useEffect(() => {
    modeRef.current = mode;
  }, [mode]);

  useEffect(() => {
    glowOpacityRef.current = glowOpacity;
  }, [glowOpacity]);

  useEffect(() => {
    gradientSizeRef.current = gradientSize;
  }, [gradientSize]);

  useEffect(() => {
    prefersReducedMotionRef.current = prefersReducedMotion;
  }, [prefersReducedMotion]);

  const detachGlobalListeners = useCallback(() => {
    detachGlobalListenersRef.current?.();
    detachGlobalListenersRef.current = null;
  }, []);

  const reset = useCallback(
    (reason: ResetReason = "leave") => {
      if (reason !== "enter") {
        detachGlobalListeners();
      }

      const currentMode = modeRef.current;

      if (currentMode === "orb") {
        if (reason === "enter" && !prefersReducedMotionRef.current) {
          orbVisible.set(glowOpacityRef.current);
        } else {
          orbVisible.set(0);
        }
        return;
      }

      const off = -gradientSizeRef.current;
      mouseX.set(off);
      mouseY.set(off);
    },
    [detachGlobalListeners, mouseX, mouseY, orbVisible]
  );

  const attachGlobalListeners = useCallback(() => {
    if (detachGlobalListenersRef.current) return;

    const handleGlobalPointerOut = (e: PointerEvent) => {
      if (!e.relatedTarget) reset("global");
    };
    const handleBlur = () => reset("global");
    const handleVisibility = () => {
      if (document.visibilityState !== "visible") reset("global");
    };

    window.addEventListener("pointerout", handleGlobalPointerOut);
    window.addEventListener("blur", handleBlur);
    document.addEventListener("visibilitychange", handleVisibility);

    detachGlobalListenersRef.current = () => {
      window.removeEventListener("pointerout", handleGlobalPointerOut);
      window.removeEventListener("blur", handleBlur);
      document.removeEventListener("visibilitychange", handleVisibility);
    };
  }, [reset]);

  const isReduced = () =>
    Boolean(prefersReducedMotionRef.current) ||
    document.documentElement.getAttribute("data-motion") === "reduced";

  const updatePointerPosition = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      const rect = e.currentTarget.getBoundingClientRect();
      mouseX.set(e.clientX - rect.left);
      mouseY.set(e.clientY - rect.top);
    },
    [mouseX, mouseY]
  );

  const handlePointerMove = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      onPointerMove?.(e);
      if (isReduced()) return;
      updatePointerPosition(e);
    },
    [onPointerMove, updatePointerPosition]
  );

  const handlePointerEnter = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      onPointerEnter?.(e);
      if (isReduced()) return;
      updatePointerPosition(e);
      attachGlobalListeners();
      if (modeRef.current === "orb") {
        orbVisible.set(glowOpacityRef.current);
      }
    },
    [attachGlobalListeners, onPointerEnter, orbVisible, updatePointerPosition]
  );

  const handlePointerLeave = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      onPointerLeave?.(e);
      reset("leave");
    },
    [onPointerLeave, reset]
  );

  useEffect(() => {
    reset("init");
    if (prefersReducedMotion) {
      orbVisible.jump(0);
    }
    return detachGlobalListeners;
  }, [detachGlobalListeners, orbVisible, prefersReducedMotion, reset]);

  const gradientStyle: MotionStyle & { "--gradient-opacity"?: number } = {
    background: gradientBackground,
    "--gradient-opacity": gradientOpacity,
  };

  return (
    <motion.div
      {...rest}
      className={cn(
        "group relative isolate overflow-hidden rounded-2xl border border-transparent transition-transform duration-200 ease-[cubic-bezier(0.16,1,0.3,1)]",
        className
      )}
      onPointerMove={handlePointerMove}
      onPointerLeave={handlePointerLeave}
      onPointerEnter={handlePointerEnter}
      style={{
        ...style,
        background: borderBackground,
      }}
    >
      <div
        aria-hidden="true"
        className="pointer-events-none absolute inset-px z-10 rounded-[inherit]"
        style={{ background: surfaceBg }}
      />

      {mode === "gradient" && (
        <motion.div
          aria-hidden="true"
          className="pointer-events-none absolute inset-px z-20 rounded-[inherit] opacity-0 transition-opacity duration-300 group-hover:opacity-(--gradient-opacity) motion-reduce:transition-none"
          style={gradientStyle}
        />
      )}

      {mode === "orb" && (
        <motion.div
          aria-hidden="true"
          className="pointer-events-none absolute z-20 mix-blend-screen"
          style={{
            width: glowSize,
            height: glowSize,
            x: orbX,
            y: orbY,
            translateX: "-50%",
            translateY: "-50%",
            borderRadius: 9999,
            filter: `blur(${glowBlur}px)`,
            opacity: orbVisible,
            background: `linear-gradient(${glowAngle}deg, ${glowFrom}, ${glowTo})`,
            willChange: "transform, opacity",
          }}
        />
      )}
      <div className={cn("relative z-30 h-full", innerClassName)}>{children}</div>
    </motion.div>
  );
}

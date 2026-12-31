/**
 * AnimatedThemeToggler — Adapted from Magic UI (MIT License, https://magicui.design)
 * Percentage-scaled Chromium GPU View Transition (`circle` / `hexagon` / `diamond`)
 * wired directly to Pulse's `data-theme` attribute so Windows fractional DPI scales stay exact.
 */
import type React from "react";
import { useCallback, useEffect, useRef } from "react";
import { Moon, Sun } from "lucide-react";
import { flushSync } from "react-dom";

import { cn } from "../../lib/utils";

export type ThemeTransitionVariant =
  | "circle"
  | "square"
  | "triangle"
  | "diamond"
  | "hexagon"
  | "rectangle"
  | "star";

export interface AnimatedThemeTogglerProps
  extends React.ComponentPropsWithoutRef<"button"> {
  duration?: number;
  variant?: ThemeTransitionVariant;
  fromCenter?: boolean;
  theme: "light" | "dark";
  onThemeChange: (theme: "light" | "dark") => void;
  iconClassName?: string;
}

function polygonCollapsed(point: string, vertexCount: number): string {
  const pairs = Array.from({ length: vertexCount }, () => point).join(", ");
  return `polygon(${pairs})`;
}

function getThemeTransitionClipPaths(
  variant: ThemeTransitionVariant,
  cx: number,
  cy: number,
  maxRadius: number,
  viewportWidth: number,
  viewportHeight: number
): [string, string] {
  const toX = (x: number) => `${(x / viewportWidth) * 100}%`;
  const toY = (y: number) => `${(y / viewportHeight) * 100}%`;
  const point = (x: number, y: number) => `${toX(x)} ${toY(y)}`;
  const toRadius = (r: number) =>
    `${(r / (Math.hypot(viewportWidth, viewportHeight) / Math.SQRT2)) * 100}%`;

  switch (variant) {
    case "circle":
      return [
        `circle(0% at ${point(cx, cy)})`,
        `circle(${toRadius(maxRadius)} at ${point(cx, cy)})`,
      ];
    case "hexagon": {
      const R = maxRadius * Math.SQRT2;
      const verts: string[] = [];
      for (let i = 0; i < 6; i++) {
        const a = -Math.PI / 2 + (i * Math.PI) / 3;
        verts.push(point(cx + R * Math.cos(a), cy + R * Math.sin(a)));
      }
      return [
        polygonCollapsed(point(cx, cy), 6),
        `polygon(${verts.join(", ")})`,
      ];
    }
    case "diamond": {
      const R = maxRadius * Math.SQRT2;
      const end = [
        point(cx, cy - R),
        point(cx + R, cy),
        point(cx, cy + R),
        point(cx - R, cy),
      ].join(", ");
      return [polygonCollapsed(point(cx, cy), 4), `polygon(${end})`];
    }
    default:
      return [
        `circle(0% at ${point(cx, cy)})`,
        `circle(${toRadius(maxRadius)} at ${point(cx, cy)})`,
      ];
  }
}

export const AnimatedThemeToggler = ({
  className,
  iconClassName = "w-4 h-4",
  duration = 420,
  variant = "hexagon",
  fromCenter = false,
  theme,
  onThemeChange,
  onClick,
  ...props
}: AnimatedThemeTogglerProps) => {
  const isDark = theme === "dark";
  const buttonRef = useRef<HTMLButtonElement>(null);
  const isTransitioningRef = useRef(false);
  const activeAnimRef = useRef<Animation | null>(null);

  const cancelAnim = useCallback(() => {
    activeAnimRef.current?.cancel();
    activeAnimRef.current = null;
  }, []);

  useEffect(() => {
    return () => {
      cancelAnim();
      if (!isTransitioningRef.current) return;
      isTransitioningRef.current = false;
      const root = document.documentElement;
      if (root.dataset.pulseThemeVt !== "active") return;
      delete root.dataset.pulseThemeVt;
      root.style.removeProperty("--pulse-theme-vt-duration");
      root.style.removeProperty("--pulse-theme-vt-clip-from");
    };
  }, [cancelAnim]);

  const toggleTheme = useCallback(() => {
    const button = buttonRef.current;
    if (
      !button ||
      isTransitioningRef.current ||
      document.documentElement.dataset.pulseThemeVt === "active"
    ) {
      return;
    }

    let applied = false;
    const nextTheme: "light" | "dark" = isDark ? "light" : "dark";
    const applyTheme = () => {
      if (applied) return;
      applied = true;
      document.documentElement.setAttribute("data-theme", nextTheme);
      document.documentElement.classList.toggle("dark", nextTheme === "dark");
      onThemeChange(nextTheme);
    };

    const prefersReducedMotion =
      document.documentElement.getAttribute("data-motion") === "reduced" ||
      (typeof window !== "undefined" &&
        typeof window.matchMedia === "function" &&
        window.matchMedia("(prefers-reduced-motion: reduce)").matches);

    const viewportWidth = window.innerWidth;
    const viewportHeight = window.innerHeight;

    if (
      prefersReducedMotion ||
      typeof document.startViewTransition !== "function" ||
      viewportWidth <= 0 ||
      viewportHeight <= 0
    ) {
      applyTheme();
      return;
    }

    let x: number;
    let y: number;
    if (fromCenter) {
      x = viewportWidth / 2;
      y = viewportHeight / 2;
    } else {
      const { top, left, width, height } = button.getBoundingClientRect();
      x = left + width / 2;
      y = top + height / 2;
    }

    const maxRadius = Math.hypot(
      Math.max(x, viewportWidth - x),
      Math.max(y, viewportHeight - y)
    );

    const clipPath = getThemeTransitionClipPaths(
      variant,
      x,
      y,
      maxRadius,
      viewportWidth,
      viewportHeight
    );

    const root = document.documentElement;
    root.dataset.pulseThemeVt = "active";
    root.style.setProperty("--pulse-theme-vt-duration", `${duration}ms`);
    root.style.setProperty("--pulse-theme-vt-clip-from", clipPath[0]);

    const cleanup = () => {
      isTransitioningRef.current = false;
      delete root.dataset.pulseThemeVt;
      root.style.removeProperty("--pulse-theme-vt-duration");
      root.style.removeProperty("--pulse-theme-vt-clip-from");
      cancelAnim();
    };

    isTransitioningRef.current = true;
    let transition: ViewTransition;
    try {
      transition = document.startViewTransition(() => {
        flushSync(applyTheme);
      });
    } catch {
      cleanup();
      applyTheme();
      return;
    }

    transition.finished.finally(cleanup).catch(() => {});

    transition.ready
      .then(() => {
        if (!isTransitioningRef.current) return;
        const anim = document.documentElement.animate(
          { clipPath },
          {
            duration,
            easing: "cubic-bezier(0.22, 1, 0.36, 1)",
            fill: "forwards",
            pseudoElement: "::view-transition-new(root)",
          }
        );
        activeAnimRef.current = anim;
      })
      .catch(() => {});
  }, [variant, fromCenter, duration, isDark, onThemeChange, cancelAnim]);

  const handleClick = useCallback(
    (event: React.MouseEvent<HTMLButtonElement>) => {
      onClick?.(event);
      if (event.defaultPrevented) return;
      toggleTheme();
    },
    [onClick, toggleTheme]
  );

  return (
    <button
      type="button"
      aria-pressed={isDark}
      {...props}
      ref={buttonRef}
      onClick={handleClick}
      className={cn(className)}
    >
      {isDark ? (
        <Sun className={iconClassName} aria-hidden="true" />
      ) : (
        <Moon className={iconClassName} aria-hidden="true" />
      )}
    </button>
  );
};

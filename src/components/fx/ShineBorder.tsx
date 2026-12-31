/**
 * ShineBorder — Adapted from Magic UI (MIT License, https://magicui.design)
 * Pure CSS GPU-composited luminous rotating border glow.
 */
import * as React from "react";

import { cn } from "../../lib/utils";

export interface ShineBorderProps extends React.HTMLAttributes<HTMLDivElement> {
  /** Width of the border in pixels */
  borderWidth?: number;
  /** Duration of the animation in seconds */
  duration?: number;
  /** Color of the border, single color or array of colors */
  shineColor?: string | string[];
}

export function ShineBorder({
  borderWidth = 1.5,
  duration = 10,
  shineColor = ["#22d3ee", "#2dd4bf", "#10b981"],
  className,
  style,
  ...props
}: ShineBorderProps) {
  return (
    <div
      aria-hidden="true"
      data-noca-ignore="true"
      style={
        {
          "--border-width": `${borderWidth}px`,
          "--duration": `${duration}s`,
          backgroundImage: `radial-gradient(transparent,transparent, ${
            Array.isArray(shineColor) ? shineColor.join(",") : shineColor
          },transparent,transparent)`,
          backgroundSize: "300% 300%",
          mask: `linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)`,
          WebkitMask: `linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0)`,
          WebkitMaskComposite: "xor",
          maskComposite: "exclude",
          padding: "var(--border-width)",
          ...style,
        } as React.CSSProperties
      }
      className={cn(
        "motion-safe:animate-shine pointer-events-none absolute inset-0 size-full rounded-[inherit] will-change-[background-position]",
        className
      )}
      {...props}
    />
  );
}

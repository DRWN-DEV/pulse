/**
 * GsapStage — Powered by GSAP 3.15 + @gsap/react (`useGSAP`) + `ScrambleTextPlugin`
 * Industry-standard timeline choreography for stage entrances and sci-fi HUD readouts.
 */
import type React from "react";
import { useRef } from "react";
import gsap from "gsap";
import { useGSAP } from "@gsap/react";
import { ScrambleTextPlugin } from "gsap/ScrambleTextPlugin";

gsap.registerPlugin(useGSAP, ScrambleTextPlugin);

export interface GsapStageProps {
  /** Changes whenever the stage swaps views */
  stageKey: string;
  disabled?: boolean;
  className?: string;
  children: React.ReactNode;
}

/**
 * Wraps the active stage and runs a razor-crisp GSAP `power3.out` stagger cascade
 * on any child elements tagged with `[data-gsap-stagger]` (0% idle CPU after settle).
 */
export const GsapStage: React.FC<GsapStageProps> = ({
  stageKey,
  disabled = false,
  className = "",
  children,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);

  useGSAP(
    () => {
      if (disabled || !containerRef.current) return;
      const targets = containerRef.current.querySelectorAll("[data-gsap-stagger]");
      if (targets.length === 0) return;

      gsap.fromTo(
        targets,
        {
          y: 12,
          opacity: 0,
          scale: 0.985,
        },
        {
          y: 0,
          opacity: 1,
          scale: 1,
          duration: 0.34,
          stagger: 0.032,
          ease: "power3.out",
          clearProps: "transform,opacity",
        }
      );
    },
    { scope: containerRef, dependencies: [stageKey, disabled] }
  );

  return (
    <div ref={containerRef} className={className}>
      {children}
    </div>
  );
};

export interface GsapScrambleTextProps {
  text: string;
  className?: string;
  chars?: string;
  duration?: number;
}

/**
 * Official GSAP `ScrambleTextPlugin` sci-fi HUD telemetry readout.
 */
export const GsapScrambleText: React.FC<GsapScrambleTextProps> = ({
  text,
  className = "",
  chars = "upperAndLowerCase",
  duration = 0.45,
}) => {
  const ref = useRef<HTMLSpanElement>(null);

  useGSAP(
    () => {
      if (!ref.current) return;
      if (document.documentElement.getAttribute("data-motion") === "reduced") {
        ref.current.textContent = text;
        return;
      }
      gsap.to(ref.current, {
        duration,
        scrambleText: {
          text,
          chars,
          speed: 0.55,
          revealDelay: 0.04,
        },
        ease: "none",
      });
    },
    { dependencies: [text, chars, duration] }
  );

  return (
    <span ref={ref} className={className}>
      {text}
    </span>
  );
};

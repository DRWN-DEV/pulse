/**
 * HyperText — Adapted from Magic UI (MIT License, https://magicui.design)
 * Sci-fi HUD cipher scramble-to-reveal typography that stops rAF immediately on completion.
 */
import {
  useEffect,
  useRef,
  useState,
  type ComponentType,
  type RefAttributes,
} from "react";
import {
  motion,
  useReducedMotion,
  type DOMMotionComponents,
  type HTMLMotionProps,
  type MotionProps,
} from "motion/react";

import { cn } from "../../lib/utils";

type CharacterSet = string[] | readonly string[];

const motionElements = {
  article: motion.article,
  div: motion.div,
  h1: motion.h1,
  h2: motion.h2,
  h3: motion.h3,
  h4: motion.h4,
  h5: motion.h5,
  h6: motion.h6,
  li: motion.li,
  p: motion.p,
  section: motion.section,
  span: motion.span,
} as const;

type MotionElementType = Extract<
  keyof DOMMotionComponents,
  keyof typeof motionElements
>;
type HyperTextMotionComponent = ComponentType<
  Omit<HTMLMotionProps<"div">, "ref"> & RefAttributes<HTMLElement>
>;

export interface HyperTextProps extends Omit<MotionProps, "children"> {
  children: string;
  className?: string;
  duration?: number;
  delay?: number;
  as?: MotionElementType;
  startOnView?: boolean;
  animateOnHover?: boolean;
  preserveCase?: boolean;
  characterSet?: CharacterSet;
}

const DEFAULT_CHARACTER_SET = Object.freeze(
  "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".split("")
) as readonly string[];

const getRandomInt = (max: number): number => Math.floor(Math.random() * max);

export function HyperText({
  children,
  className,
  duration = 420,
  delay = 0,
  as: Component = "span",
  startOnView = false,
  animateOnHover = true,
  preserveCase = true,
  characterSet = DEFAULT_CHARACTER_SET,
  ...props
}: HyperTextProps) {
  const MotionComponent = motionElements[Component] as HyperTextMotionComponent;
  const prefersReduced = useReducedMotion();

  const [scrambledText, setScrambledText] = useState<string[] | null>(null);
  const displayText = scrambledText ?? Array.from(children);
  const [isAnimating, setIsAnimating] = useState(false);
  const elementRef = useRef<HTMLElement | null>(null);

  const isReducedMotion = () =>
    Boolean(prefersReduced) ||
    document.documentElement.getAttribute("data-motion") === "reduced";

  const handleAnimationTrigger = () => {
    if (animateOnHover && !isAnimating && !isReducedMotion()) {
      setIsAnimating(true);
    }
  };

  // Trigger decode whenever `children` changes or enters view
  useEffect(() => {
    if (isReducedMotion()) {
      setScrambledText(null);
      setIsAnimating(false);
      return;
    }

    if (!startOnView) {
      const startTimeout = setTimeout(() => {
        setIsAnimating(true);
      }, delay);
      return () => clearTimeout(startTimeout);
    }

    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.at(-1)?.isIntersecting) {
          setTimeout(() => {
            setIsAnimating(true);
          }, delay);
          observer.disconnect();
        }
      },
      { threshold: 0.1 }
    );

    if (elementRef.current) {
      observer.observe(elementRef.current);
    }

    return () => observer.disconnect();
  }, [children, delay, startOnView, prefersReduced]);

  useEffect(() => {
    let animationFrameId: number | null = null;

    if (isAnimating) {
      const letters = Array.from(children);
      const startTime = performance.now();

      const animate = (currentTime: number) => {
        const elapsed = currentTime - startTime;
        const progress = Math.min(elapsed / duration, 1);

        if (progress < 1) {
          const revealed = progress * letters.length;
          setScrambledText(
            letters.map((letter, index) =>
              letter === " " || index <= revealed
                ? letter
                : characterSet[getRandomInt(characterSet.length)]
            )
          );
          animationFrameId = requestAnimationFrame(animate);
        } else {
          setScrambledText(null);
          setIsAnimating(false);
        }
      };

      animationFrameId = requestAnimationFrame(animate);
    }

    return () => {
      if (animationFrameId !== null) {
        cancelAnimationFrame(animationFrameId);
      }
    };
  }, [children, duration, isAnimating, characterSet]);

  return (
    <MotionComponent
      ref={elementRef}
      className={cn("inline-flex overflow-hidden", className)}
      onMouseEnter={handleAnimationTrigger}
      {...props}
    >
      {displayText.map((letter, index) => (
        <span key={index} className={letter === " " ? "w-[0.3em] inline-block" : undefined}>
          {preserveCase ? letter : letter.toUpperCase()}
        </span>
      ))}
    </MotionComponent>
  );
}

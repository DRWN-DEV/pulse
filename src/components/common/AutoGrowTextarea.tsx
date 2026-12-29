import React, { useEffect, useLayoutEffect, useRef } from "react";

interface AutoGrowTextareaProps
  extends Omit<React.TextareaHTMLAttributes<HTMLTextAreaElement>, "rows"> {
  minRows?: number;
  maxHeight?: number;
  /** When true, pressing Enter (without Shift) calls `onEnterSubmit` instead of inserting a newline. */
  submitOnEnter?: boolean;
  onEnterSubmit?: () => void;
}

export const AutoGrowTextarea: React.FC<AutoGrowTextareaProps> = ({
  value,
  minRows = 1,
  maxHeight = 220,
  submitOnEnter = false,
  onEnterSubmit,
  onKeyDown,
  className = "",
  style,
  ...rest
}) => {
  const ref = useRef<HTMLTextAreaElement | null>(null);

  const resize = () => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    const next = Math.min(el.scrollHeight, maxHeight);
    el.style.height = `${Math.max(next, 24)}px`;
    el.style.overflowY = el.scrollHeight > maxHeight ? "auto" : "hidden";
  };

  useLayoutEffect(() => {
    resize();
  }, [value, maxHeight]);

  useEffect(() => {
    const onResize = () => resize();
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [maxHeight]);

  return (
    <textarea
      ref={ref}
      rows={minRows}
      value={value}
      onKeyDown={(e) => {
        if (submitOnEnter && e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
          e.preventDefault();
          onEnterSubmit?.();
          return;
        }
        onKeyDown?.(e);
      }}
      className={`resize-none ${className}`}
      style={style}
      {...rest}
    />
  );
};

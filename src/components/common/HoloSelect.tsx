import React, { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "motion/react";
import { Check, ChevronDown } from "lucide-react";
import { springs } from "../../lib/motion";

export interface HoloSelectOption {
  value: string;
  label: string;
  dotColor?: string;
  meta?: string | number;
  description?: string;
}

interface HoloSelectProps {
  value: string;
  options: HoloSelectOption[];
  onChange: (value: string) => void;
  placeholder?: string;
  title?: string;
  size?: "xs" | "sm";
  align?: "left" | "right";
  className?: string;
  menuMinWidth?: number;
  accentBorder?: boolean;
  ariaLabel?: string;
}

interface MenuCoords {
  top: number;
  left: number;
  width: number;
  openUpward: boolean;
}

export const HoloSelect: React.FC<HoloSelectProps> = ({
  value,
  options,
  onChange,
  placeholder = "Select...",
  title,
  size = "sm",
  align = "left",
  className = "",
  menuMinWidth = 196,
  accentBorder = false,
  ariaLabel,
}) => {
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const menuRef = useRef<HTMLDivElement | null>(null);
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const [coords, setCoords] = useState<MenuCoords | null>(null);

  const selectedOption = useMemo(
    () => options.find((opt) => opt.value === value) ?? null,
    [options, value]
  );

  const updatePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const menuWidth = Math.max(rect.width, menuMinWidth);
    const estimatedHeight = Math.min(280, Math.max(84, options.length * 34 + 14));
    const spaceBelow = window.innerHeight - rect.bottom - 10;
    const spaceAbove = rect.top - 10;
    const openUpward = spaceBelow < estimatedHeight && spaceAbove > spaceBelow;

    let left = align === "right" ? rect.right - menuWidth : rect.left;
    const maxLeft = Math.max(8, window.innerWidth - menuWidth - 8);
    left = Math.max(8, Math.min(left, maxLeft));

    const top = openUpward
      ? Math.max(8, rect.top - 6)
      : Math.min(window.innerHeight - 40, rect.bottom + 6);

    setCoords({ top, left, width: menuWidth, openUpward });
  }, [align, menuMinWidth, options.length]);

  useLayoutEffect(() => {
    if (!open) return;
    updatePosition();
    const idx = options.findIndex((o) => o.value === value);
    setActiveIndex(idx >= 0 ? idx : 0);
  }, [open, options, updatePosition, value]);

  useEffect(() => {
    if (!open) return;

    const handlePointerDown = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (triggerRef.current?.contains(target)) return;
      if (menuRef.current?.contains(target)) return;
      setOpen(false);
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setOpen(false);
        triggerRef.current?.focus();
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIndex((prev) => (options.length > 0 ? (prev + 1) % options.length : 0));
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIndex((prev) =>
          options.length > 0 ? (prev - 1 + options.length) % options.length : 0
        );
      } else if (e.key === "Home") {
        e.preventDefault();
        setActiveIndex(0);
      } else if (e.key === "End") {
        e.preventDefault();
        setActiveIndex(Math.max(0, options.length - 1));
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        const opt = options[activeIndex];
        if (opt) {
          onChange(opt.value);
          setOpen(false);
          triggerRef.current?.focus();
        }
      } else if (e.key === "Tab") {
        setOpen(false);
      }
    };

    const handleReposition = () => updatePosition();

    window.addEventListener("mousedown", handlePointerDown, true);
    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("resize", handleReposition);
    window.addEventListener("scroll", handleReposition, true);
    return () => {
      window.removeEventListener("mousedown", handlePointerDown, true);
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("resize", handleReposition);
      window.removeEventListener("scroll", handleReposition, true);
    };
  }, [activeIndex, onChange, open, options, updatePosition]);

  const heightCls = size === "xs" ? "h-7 px-2 text-[10.5px]" : "h-7 px-2.5 text-[11px]";

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-label={ariaLabel ?? title ?? placeholder}
        title={title}
        onClick={() => setOpen((v) => !v)}
        className={`holo-select-trigger ${heightCls} rounded-xl border inline-flex items-center justify-between gap-2 outline-none cursor-pointer transition-all select-none ${className}`}
        data-open={open ? "true" : "false"}
        data-accent-border={accentBorder ? "true" : "false"}
      >
        <span className="flex items-center gap-1.5 min-w-0">
          {selectedOption?.dotColor && (
            <span
              className="w-1.5 h-1.5 rounded-full shrink-0"
              style={{
                backgroundColor: selectedOption.dotColor,
                boxShadow: `0 0 7px ${selectedOption.dotColor}`,
              }}
            />
          )}
          <span className="truncate font-medium">
            {selectedOption ? selectedOption.label : placeholder}
          </span>
        </span>
        <span className="flex items-center gap-1 shrink-0">
          {selectedOption?.meta !== undefined && selectedOption.meta !== "" && (
            <span className="text-[9.5px] font-mono px-1.5 py-0.5 rounded-md bg-cyan-400/10 text-cyan-300/90 border border-cyan-400/20 leading-none">
              {selectedOption.meta}
            </span>
          )}
          <ChevronDown
            className="w-3.5 h-3.5 text-cyan-300/80 transition-transform duration-200"
            style={{ transform: open ? "rotate(180deg)" : "rotate(0deg)" }}
          />
        </span>
      </button>

      {typeof document !== "undefined" &&
        createPortal(
          <AnimatePresence>
            {open && coords && (
              <motion.div
                ref={menuRef}
                role="listbox"
                aria-label={ariaLabel ?? title ?? "Options"}
                initial={{
                  opacity: 0,
                  scale: 0.96,
                  y: coords.openUpward ? 6 : -6,
                }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{
                  opacity: 0,
                  scale: 0.97,
                  y: coords.openUpward ? 4 : -4,
                }}
                transition={springs.holo}
                className="holo-select-menu fixed z-[9999] rounded-xl overflow-hidden"
                style={{
                  top: coords.top,
                  left: coords.left,
                  width: coords.width,
                  transform: coords.openUpward ? "translateY(-100%)" : undefined,
                }}
              >
                {/* Top plasma rim shimmer */}
                <div
                  className="h-[1.5px] w-full pointer-events-none"
                  style={{
                    background:
                      "linear-gradient(90deg, transparent 0%, rgba(34,211,238,0.72) 25%, rgba(45,212,191,0.82) 50%, rgba(34,211,238,0.72) 75%, transparent 100%)",
                  }}
                />
                <div className="p-1.5 max-h-[268px] overflow-y-auto space-y-0.5">
                  {options.map((opt, idx) => {
                    const isSelected = opt.value === value;
                    const isActive = idx === activeIndex;
                    return (
                      <button
                        key={opt.value}
                        type="button"
                        role="option"
                        aria-selected={isSelected}
                        onMouseEnter={() => setActiveIndex(idx)}
                        onClick={() => {
                          onChange(opt.value);
                          setOpen(false);
                          triggerRef.current?.focus();
                        }}
                        className="holo-select-item w-full px-2.5 py-1.5 rounded-lg text-left flex items-center justify-between gap-2 cursor-pointer transition-colors"
                        data-selected={isSelected ? "true" : "false"}
                        data-active={isActive ? "true" : "false"}
                      >
                        <span className="flex items-center gap-2 min-w-0 flex-1">
                          {opt.dotColor ? (
                            <span
                              className="w-2 h-2 rounded-full shrink-0"
                              style={{
                                backgroundColor: opt.dotColor,
                                boxShadow: `0 0 8px ${opt.dotColor}`,
                              }}
                            />
                          ) : (
                            <span className="w-1.5 h-1.5 rounded-full shrink-0 bg-cyan-400/35" />
                          )}
                          <span className="min-w-0 flex-1">
                            <span className="block text-[11.5px] font-medium truncate leading-tight">
                              {opt.label}
                            </span>
                            {opt.description && (
                              <span className="block text-[9.5px] text-slate-400 truncate mt-0.5">
                                {opt.description}
                              </span>
                            )}
                          </span>
                        </span>

                        <span className="flex items-center gap-1.5 shrink-0">
                          {opt.meta !== undefined && opt.meta !== "" && (
                            <span
                              className="text-[10px] font-mono px-1.5 py-0.5 rounded-md leading-none"
                              style={{
                                backgroundColor: isSelected
                                  ? "rgba(34, 211, 238, 0.18)"
                                  : "rgba(148, 163, 184, 0.1)",
                                color: isSelected ? "#67E8F9" : "#94A3B8",
                              }}
                            >
                              {opt.meta}
                            </span>
                          )}
                          {isSelected && <Check className="w-3.5 h-3.5 text-cyan-300 shrink-0" />}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </motion.div>
            )}
          </AnimatePresence>,
          document.body
        )}
    </>
  );
};

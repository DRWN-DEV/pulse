import React from "react";
import { AnimatePresence, motion } from "motion/react";
import { LocateFixed, RotateCcw, X } from "lucide-react";
import { springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";

export const ToastContainer: React.FC = () => {
  const { toasts, dismissToast } = usePulse();

  return (
    <div className="fixed bottom-4 right-4 z-[60] flex flex-col gap-2 max-w-sm pointer-events-none">
      <AnimatePresence mode="popLayout" initial={false}>
        {toasts.map((t) => {
          const dotColor =
            t.tone === "success"
              ? "#10B981"
              : t.tone === "warning"
                ? "#F59E0B"
                : t.tone === "error"
                  ? "#F43F5E"
                  : "var(--accent)";
          return (
            <motion.div
              key={t.id}
              layout
              initial={{ opacity: 0, y: 16, scale: 0.94 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, x: 24, scale: 0.94, transition: { duration: 0.16 } }}
              transition={springs.layout}
              className="pointer-events-auto flex items-center gap-2.5 px-3.5 py-2.5 rounded-xl border text-xs backdrop-blur-md"
              style={{
                backgroundColor: "var(--bg-glass)",
                borderColor: "var(--border-strong)",
                boxShadow: "var(--shadow-elevated)",
              }}
            >
              <span className="w-2 h-2 rounded-full shrink-0" style={{ backgroundColor: dotColor }} />
              <span className="flex-1 leading-snug">{t.message}</span>
              {t.undoAction && (
                <button
                  onClick={async () => {
                    await t.undoAction?.();
                    dismissToast(t.id);
                  }}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-md font-semibold cursor-pointer hover:bg-white/10 shrink-0"
                  style={{ color: "var(--accent-hover)" }}
                >
                  {t.actionLabel === "Pinpoint" ? (
                    <LocateFixed className="w-3 h-3" />
                  ) : (
                    <RotateCcw className="w-3 h-3" />
                  )}
                  {t.actionLabel || "Undo"}
                </button>
              )}
              <button
                onClick={() => dismissToast(t.id)}
                className="opacity-50 hover:opacity-100 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </motion.div>
          );
        })}
      </AnimatePresence>
    </div>
  );
};

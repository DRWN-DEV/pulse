import React, { useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { ArrowRight, Check, Sparkles, X } from "lucide-react";
import { isOverdue } from "../../lib/dates";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";

export const DailyRolloverModal: React.FC = () => {
  const { rolloverOpen, setRolloverOpen, tasks, refreshProductivity, pushToast } = usePulse();

  const candidates = useMemo(
    () =>
      tasks.filter(
        (t) =>
          t.status !== "done" &&
          t.status !== "archived" &&
          (t.horizon === "today" || isOverdue(t.due_date, t.status))
      ),
    [tasks]
  );

  const [selected, setSelected] = useState<Set<string>>(() => new Set(candidates.map((t) => t.id)));

  useEffect(() => {
    if (rolloverOpen) {
      setSelected(new Set(candidates.map((t) => t.id)));
    }
  }, [rolloverOpen, candidates]);

  const toggle = (id: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const applyRollover = async (target: "today" | "tomorrow" | "week" | "backlog") => {
    const ids = candidates.filter((c) => selected.has(c.id)).map((c) => c.id);
    if (ids.length === 0) {
      setRolloverOpen(false);
      return;
    }
    const moved = await api.rolloverTasks(ids, target);
    await refreshProductivity();
    pushToast(`Rolled over ${moved} task(s) → ${target}`, "success");
    setRolloverOpen(false);
  };

  return (
    <AnimatePresence>
      {rolloverOpen && (
        <motion.div
          key="rollover-backdrop"
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.62)", backdropFilter: "blur(10px)" }}
          onClick={() => setRolloverOpen(false)}
        >
          <motion.div
            key="rollover-dialog"
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-full max-w-lg rounded-2xl border overflow-hidden"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
        <div
          className="px-5 py-4 border-b flex items-center justify-between"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-2">
            <Sparkles className="w-4 h-4 text-amber-400" />
            <h2 className="text-sm font-semibold">Daily Review &amp; Clean Rollover</h2>
          </div>
          <button onClick={() => setRolloverOpen(false)} className="cursor-pointer opacity-60 hover:opacity-100">
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          {candidates.length === 0 ? (
            <div className="text-center py-6 space-y-2">
              <Check className="w-8 h-8 mx-auto text-emerald-400" />
              <div className="text-sm font-medium">Zero unfinished Today or Overdue tasks!</div>
              <p className="text-xs" style={{ color: "var(--text-muted)" }}>
                You closed the loop cleanly. Ready for tomorrow.
              </p>
            </div>
          ) : (
            <>
              <p className="text-xs" style={{ color: "var(--text-secondary)" }}>
                Select unfinished Today &amp; overdue items to carry forward cleanly without losing momentum:
              </p>
              <div className="max-h-64 overflow-y-auto space-y-1.5">
                {candidates.map((t) => {
                  const checked = selected.has(t.id);
                  return (
                    <button
                      key={t.id}
                      onClick={() => toggle(t.id)}
                      className="w-full flex items-center gap-2.5 px-3 py-2 rounded-xl border text-left text-xs cursor-pointer"
                      style={{
                        backgroundColor: checked ? "var(--accent-soft)" : "var(--bg-surface)",
                        borderColor: checked ? "var(--accent-border)" : "var(--border-subtle)",
                      }}
                    >
                      <span
                        className="w-4 h-4 rounded border flex items-center justify-center shrink-0"
                        style={{
                          backgroundColor: checked ? "var(--accent)" : "transparent",
                          borderColor: checked ? "var(--accent)" : "var(--border-strong)",
                        }}
                      >
                        {checked && <Check className="w-2.5 h-2.5 text-white" strokeWidth={3} />}
                      </span>
                      <span className="flex-1 truncate font-medium">{t.title}</span>
                      {t.due_date && (
                        <span className="font-mono text-[10px] text-rose-400">{t.due_date}</span>
                      )}
                    </button>
                  );
                })}
              </div>

              <div className="grid grid-cols-3 gap-2 pt-2">
                <button
                  onClick={() => void applyRollover("today")}
                  className="flex items-center justify-center gap-1 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <ArrowRight className="w-3.5 h-3.5" /> Reschedule Today
                </button>
                <button
                  onClick={() => void applyRollover("tomorrow")}
                  className="flex items-center justify-center gap-1 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  <ArrowRight className="w-3.5 h-3.5" /> Roll to Tomorrow
                </button>
                <button
                  onClick={() => void applyRollover("backlog")}
                  className="flex items-center justify-center gap-1 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
                >
                  Move to Backlog
                </button>
              </div>
            </>
          )}
        </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

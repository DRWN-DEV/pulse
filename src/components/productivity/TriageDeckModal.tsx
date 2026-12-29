import React, { useCallback, useEffect, useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Calendar,
  CalendarClock,
  Check,
  CheckCircle2,
  Clock,
  LocateFixed,
  SkipForward,
  Sparkles,
  Sun,
  Trash2,
  X,
} from "lucide-react";
import { formatShortDate, formatTimeHHMM, isOverdue, priorityMeta } from "../../lib/dates";
import { backdropVariants, modalVariants, springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";

export const TriageDeckModal: React.FC = () => {
  const {
    triageDeckOpen,
    setTriageDeckOpen,
    tasks,
    snoozeTask,
    toggleTaskDone,
    deleteTask,
    pinpointTask,
  } = usePulse();

  const [skippedIds, setSkippedIds] = useState<string[]>([]);
  const [actedCount, setActedCount] = useState(0);

  useEffect(() => {
    if (triageDeckOpen) {
      setSkippedIds([]);
      setActedCount(0);
    }
  }, [triageDeckOpen]);

  const deck = useMemo(() => {
    const candidates = tasks.filter(
      (t) =>
        t.status !== "done" &&
        t.status !== "archived" &&
        !skippedIds.includes(t.id) &&
        (t.horizon === "inbox" || t.status === "inbox" || isOverdue(t.due_date, t.status))
    );
    return candidates.sort((a, b) => {
      const ao = isOverdue(a.due_date, a.status) ? 1 : 0;
      const bo = isOverdue(b.due_date, b.status) ? 1 : 0;
      return bo - ao || b.priority - a.priority;
    });
  }, [tasks, skippedIds]);

  const current = deck[0] ?? null;

  const act = useCallback(
    async (kind: "today" | "tomorrow" | "next_week" | "done" | "delete" | "skip" | "pinpoint") => {
      if (!current) return;
      if (kind === "skip") {
        setSkippedIds((prev) => [...prev, current.id]);
        return;
      }
      if (kind === "pinpoint") {
        setTriageDeckOpen(false);
        pinpointTask(current, { openDrawer: true });
        return;
      }
      setActedCount((c) => c + 1);
      if (kind === "done") {
        await toggleTaskDone(current);
      } else if (kind === "delete") {
        await deleteTask(current);
      } else {
        await snoozeTask(current, kind);
      }
    },
    [current, deleteTask, pinpointTask, setTriageDeckOpen, snoozeTask, toggleTaskDone]
  );

  useEffect(() => {
    if (!triageDeckOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const k = e.key.toLowerCase();
      if (k === "j") {
        e.preventDefault();
        void act("today");
      } else if (k === "k") {
        e.preventDefault();
        void act("tomorrow");
      } else if (k === "w") {
        e.preventDefault();
        void act("next_week");
      } else if (k === "d") {
        e.preventDefault();
        void act("done");
      } else if (k === "l") {
        e.preventDefault();
        void act("pinpoint");
      } else if (k === "x") {
        e.preventDefault();
        void act("delete");
      } else if (e.key === " ") {
        e.preventDefault();
        void act("skip");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [act, triageDeckOpen]);

  const totalScope = deck.length + actedCount;
  const pct = totalScope > 0 ? Math.round((actedCount / totalScope) * 100) : 100;

  return (
    <AnimatePresence>
      {triageDeckOpen && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
          style={{ backgroundColor: "rgba(0,0,0,0.62)", backdropFilter: "blur(10px)" }}
          onClick={() => setTriageDeckOpen(false)}
        >
          <motion.div
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-full max-w-lg rounded-2xl border overflow-hidden aurora-rim"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            {/* Header + Progress Bar */}
            <div
              className="px-5 py-3.5 border-b space-y-2.5"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Sparkles className="w-4 h-4 text-amber-400" />
                  <h2 className="text-sm font-semibold">60-Second Zero-Decision Triage Deck</h2>
                  <span
                    className="font-mono text-[10px] px-1.5 py-0.5 rounded"
                    style={{ backgroundColor: "var(--bg-surface)", color: "var(--text-muted)" }}
                  >
                    {deck.length} left
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => setTriageDeckOpen(false)}
                  className="p-1 rounded-lg hover:bg-white/10 opacity-60 hover:opacity-100 cursor-pointer"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
              <div className="h-1 rounded-full overflow-hidden" style={{ backgroundColor: "var(--bg-surface)" }}>
                <motion.div
                  animate={{ width: `${pct}%` }}
                  transition={springs.snappy}
                  className="h-full rounded-full"
                  style={{ backgroundColor: "var(--accent)" }}
                />
              </div>
            </div>

            {/* Active Card */}
            <div className="p-6">
              {!current ? (
                <div className="py-8 text-center space-y-2.5">
                  <CheckCircle2 className="w-10 h-10 mx-auto text-emerald-400" />
                  <div className="text-base font-semibold">Zero Inbox &amp; Overdue Clutter</div>
                  <p className="text-xs" style={{ color: "var(--text-muted)" }}>
                    {actedCount > 0
                      ? `You cleanly triaged ${actedCount} item(s). Your schedule is crystal clear.`
                      : "Nothing waiting in Inbox or Overdue right now."}
                  </p>
                  <button
                    type="button"
                    onClick={() => setTriageDeckOpen(false)}
                    className="mt-2 px-4 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer"
                    style={{ backgroundColor: "var(--accent)" }}
                  >
                    Back to Workspace
                  </button>
                </div>
              ) : (
                <AnimatePresence mode="wait">
                  <motion.div
                    key={current.id}
                    initial={{ opacity: 0, x: 24, scale: 0.97 }}
                    animate={{ opacity: 1, x: 0, scale: 1 }}
                    exit={{ opacity: 0, x: -24, scale: 0.97 }}
                    transition={springs.snappy}
                    className="space-y-5"
                  >
                    <div
                      className="rounded-2xl border p-5 space-y-3"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: isOverdue(current.due_date, current.status)
                          ? "rgba(244,63,94,0.45)"
                          : "var(--border-strong)",
                      }}
                    >
                      <div className="flex items-center gap-2 flex-wrap">
                        {isOverdue(current.due_date, current.status) ? (
                          <span className="text-[10px] font-mono font-semibold px-2 py-0.5 rounded bg-rose-500/20 text-rose-300">
                            OVERDUE
                          </span>
                        ) : (
                          <span
                            className="text-[10px] font-mono uppercase px-2 py-0.5 rounded"
                            style={{ backgroundColor: "var(--accent-soft)", color: "var(--accent-hover)" }}
                          >
                            {current.horizon}
                          </span>
                        )}
                        {current.priority > 0 && (
                          <span
                            className="text-[10px] font-mono px-2 py-0.5 rounded"
                            style={{
                              color: priorityMeta(current.priority).color,
                              backgroundColor: priorityMeta(current.priority).bg,
                            }}
                          >
                            {priorityMeta(current.priority).label}
                          </span>
                        )}
                        {(current.scheduled_date || current.due_date) && (
                          <span className="text-[10.5px] font-mono flex items-center gap-1 opacity-75">
                            <Calendar className="w-3 h-3" />
                            {formatShortDate(current.scheduled_date || current.due_date)}
                          </span>
                        )}
                        {current.time_block_start && (
                          <span className="text-[10.5px] font-mono flex items-center gap-1 text-cyan-400">
                            <Clock className="w-3 h-3" />
                            {formatTimeHHMM(current.time_block_start)}
                          </span>
                        )}
                      </div>

                      <h3 className="text-lg font-semibold leading-snug">{current.title}</h3>

                      {current.notes_md && (
                        <p
                          className="text-xs leading-relaxed line-clamp-3 whitespace-pre-wrap"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          {current.notes_md}
                        </p>
                      )}
                    </div>

                    {/* Keyboard-First Action Grid */}
                    <div className="grid grid-cols-2 sm:grid-cols-4 gap-2">
                      <button
                        type="button"
                        onClick={() => void act("today")}
                        className="flex flex-col items-center gap-1 p-2.5 rounded-xl border text-xs font-medium cursor-pointer hover:brightness-110 transition-all"
                        style={{
                          backgroundColor: "var(--accent-soft)",
                          borderColor: "var(--accent-border)",
                          color: "var(--accent-hover)",
                        }}
                      >
                        <Sun className="w-4 h-4" />
                        <span>Today</span>
                        <kbd className="text-[9.5px] font-mono opacity-65">J</kbd>
                      </button>

                      <button
                        type="button"
                        onClick={() => void act("tomorrow")}
                        className="flex flex-col items-center gap-1 p-2.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10 transition-all"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-primary)",
                        }}
                      >
                        <CalendarClock className="w-4 h-4 text-cyan-400" />
                        <span>Tomorrow</span>
                        <kbd className="text-[9.5px] font-mono opacity-55">K</kbd>
                      </button>

                      <button
                        type="button"
                        onClick={() => void act("next_week")}
                        className="flex flex-col items-center gap-1 p-2.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-white/10 transition-all"
                        style={{
                          backgroundColor: "var(--bg-surface)",
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-primary)",
                        }}
                      >
                        <Calendar className="w-4 h-4 text-amber-400" />
                        <span>Next Week</span>
                        <kbd className="text-[9.5px] font-mono opacity-55">W</kbd>
                      </button>

                      <button
                        type="button"
                        onClick={() => void act("done")}
                        className="flex flex-col items-center gap-1 p-2.5 rounded-xl border text-xs font-medium cursor-pointer hover:bg-emerald-500/20 transition-all"
                        style={{
                          backgroundColor: "rgba(16,185,129,0.12)",
                          borderColor: "rgba(16,185,129,0.35)",
                          color: "#34D399",
                        }}
                      >
                        <Check className="w-4 h-4" />
                        <span>Complete</span>
                        <kbd className="text-[9.5px] font-mono opacity-65">D</kbd>
                      </button>
                    </div>

                    <div className="flex items-center justify-between pt-1 text-[11px]">
                      <button
                        type="button"
                        onClick={() => void act("pinpoint")}
                        className="flex items-center gap-1 px-2.5 py-1 rounded-lg hover:bg-white/10 cursor-pointer"
                        style={{ color: "var(--accent-hover)" }}
                      >
                        <LocateFixed className="w-3.5 h-3.5" /> Pinpoint &amp; Edit
                        <kbd className="font-mono text-[9.5px] opacity-60 ml-1">L</kbd>
                      </button>

                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={() => void act("skip")}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-lg hover:bg-white/10 cursor-pointer"
                          style={{ color: "var(--text-muted)" }}
                        >
                          <SkipForward className="w-3.5 h-3.5" /> Skip
                          <kbd className="font-mono text-[9.5px] opacity-60 ml-1">Space</kbd>
                        </button>
                        <button
                          type="button"
                          onClick={() => void act("delete")}
                          className="flex items-center gap-1 px-2.5 py-1 rounded-lg hover:bg-rose-500/15 text-rose-400 cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" /> Delete
                          <kbd className="font-mono text-[9.5px] opacity-60 ml-1">X</kbd>
                        </button>
                      </div>
                    </div>
                  </motion.div>
                </AnimatePresence>
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

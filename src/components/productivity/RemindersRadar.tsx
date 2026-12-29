import React, { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  Bell,
  Calendar,
  Check,
  Clock,
  LocateFixed,
  Play,
  Plus,
  Sparkles,
  X,
} from "lucide-react";
import {
  addDaysISO,
  formatRelativeCountdown,
  formatShortDate,
  formatTimeHHMM,
  isOverdue,
  taskDateTimeScore,
  todayISO,
} from "../../lib/dates";
import { springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";
import type { Task } from "../../types";

export const RemindersRadar: React.FC = () => {
  const {
    tasks,
    remindersRadarOpen,
    setRemindersRadarOpen,
    pinpointTask,
    toggleTaskDone,
    snoozeTask,
    startFocusTimer,
    quickCapture,
    pushToast,
  } = usePulse();

  const [quickText, setQuickText] = useState("");
  const [tickNow, setTickNow] = useState(() => new Date());
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  // Refresh relative countdowns every 30s (lightweight, zero backend polling)
  useEffect(() => {
    const id = window.setInterval(() => setTickNow(new Date()), 30_000);
    return () => window.clearInterval(id);
  }, []);

  // Close popover on outside click
  useEffect(() => {
    if (!remindersRadarOpen) return;
    window.setTimeout(() => inputRef.current?.focus(), 40);
    const onDown = (e: MouseEvent) => {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setRemindersRadarOpen(false);
      }
    };
    window.addEventListener("mousedown", onDown);
    return () => window.removeEventListener("mousedown", onDown);
  }, [remindersRadarOpen, setRemindersRadarOpen]);

  const { overdue, todayItems, weekItems, laterItems, nextUp } = useMemo(() => {
    const today = todayISO();
    const weekLimit = addDaysISO(tickNow, 7);

    const open = tasks.filter((t) => t.status !== "done" && t.status !== "archived");
    const overdueList: Task[] = [];
    const todayList: Task[] = [];
    const weekList: Task[] = [];
    const laterList: Task[] = [];

    for (const t of open) {
      const eff = t.scheduled_date || t.due_date;
      if (isOverdue(t.due_date, t.status) || (eff && eff < today)) {
        overdueList.push(t);
      } else if (eff === today || (!eff && t.horizon === "today")) {
        todayList.push(t);
      } else if (eff && eff <= weekLimit) {
        weekList.push(t);
      } else if (eff) {
        laterList.push(t);
      }
    }

    const byTime = (a: Task, b: Task) =>
      taskDateTimeScore(a.scheduled_date || a.due_date, a.time_block_start) -
        taskDateTimeScore(b.scheduled_date || b.due_date, b.time_block_start) ||
      b.priority - a.priority;

    overdueList.sort(byTime);
    todayList.sort(byTime);
    weekList.sort(byTime);
    laterList.sort(byTime);

    const timedToday = todayList.find((t) => Boolean(formatTimeHHMM(t.time_block_start)));
    const nextTimed = [...todayList, ...weekList, ...laterList].find((t) =>
      Boolean(formatTimeHHMM(t.time_block_start))
    );
    const candidate =
      timedToday ??
      nextTimed ??
      todayList[0] ??
      weekList[0] ??
      overdueList[0] ??
      laterList[0] ??
      null;

    return {
      overdue: overdueList,
      todayItems: todayList,
      weekItems: weekList,
      laterItems: laterList,
      nextUp: candidate,
    };
  }, [tasks, tickNow]);

  const totalScheduled = overdue.length + todayItems.length + weekItems.length + laterItems.length;
  const nextMeta = nextUp
    ? formatRelativeCountdown(
        nextUp.scheduled_date || nextUp.due_date,
        nextUp.time_block_start,
        tickNow
      )
    : null;

  const handleQuickAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!quickText.trim()) return;
    const created = await quickCapture(quickText.trim());
    setQuickText("");
    if (created) {
      // Keep popover open so user immediately sees it in Radar + can Pinpoint with 1 click
    }
  };

  const renderRow = (t: Task) => {
    const eff = t.scheduled_date || t.due_date;
    const hhmm = formatTimeHHMM(t.time_block_start);
    const rel = formatRelativeCountdown(eff, t.time_block_start, tickNow);
    const toneColor =
      rel.tone === "overdue"
        ? "#FB7185"
        : rel.tone === "soon"
          ? "#22D3EE"
          : rel.tone === "today"
            ? "#A5B4FC"
            : "var(--text-muted)";

    return (
      <div
        key={t.id}
        className="group flex items-center gap-2 px-2.5 py-2 rounded-xl border transition-colors hover:border-[var(--accent-border)]"
        style={{
          backgroundColor: "var(--bg-canvas)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <button
          type="button"
          onClick={() => void toggleTaskDone(t)}
          className="w-4 h-4 rounded-full border flex items-center justify-center shrink-0 cursor-pointer hover:border-emerald-400 hover:bg-emerald-500/15 transition-colors"
          style={{
            borderColor:
              t.priority === 3 ? "#F43F5E" : t.priority === 2 ? "#F59E0B" : "var(--border-strong)",
          }}
          title="Mark complete"
        >
          <Check className="w-2.5 h-2.5 opacity-0 group-hover:opacity-70 text-emerald-400" />
        </button>

        <button
          type="button"
          onClick={() => {
            pinpointTask(t, { view: eff ? "month" : "today" });
            setRemindersRadarOpen(false);
          }}
          className="flex-1 min-w-0 text-left cursor-pointer"
          title="Click to pinpoint on Calendar"
        >
          <div className="text-xs font-medium truncate">{t.title}</div>
          <div className="flex items-center gap-1.5 text-[10px] font-mono mt-0.5">
            <span style={{ color: toneColor }}>{rel.label}</span>
            {eff && !rel.label.includes(formatShortDate(eff)) && hhmm && (
              <span className="opacity-50">· {formatShortDate(eff)}</span>
            )}
          </div>
        </button>

        {/* 1-Click QoL Actions */}
        <div className="flex items-center gap-0.5 shrink-0">
          <button
            type="button"
            onClick={() => {
              pinpointTask(t, { view: eff ? "month" : "today" });
              setRemindersRadarOpen(false);
            }}
            className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer transition-colors"
            style={{ color: "var(--accent-hover)" }}
            title="Pinpoint on Calendar (scroll & spotlight)"
          >
            <LocateFixed className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            onClick={() => void snoozeTask(t, hhmm ? "plus1h" : "tomorrow")}
            className="px-1.5 py-1 rounded-lg hover:bg-white/10 font-mono text-[9.5px] cursor-pointer transition-colors"
            style={{ color: "var(--text-secondary)" }}
            title={hhmm ? "Snooze +1 hour" : "Move to Tomorrow"}
          >
            {hhmm ? "+1h" : "Tmrw"}
          </button>
          <button
            type="button"
            onClick={() => {
              startFocusTimer({ taskId: t.id, mins: t.effort_mins || 25 });
              pushToast(`Focusing on "${t.title}"`, "success");
              setRemindersRadarOpen(false);
            }}
            className="p-1.5 rounded-lg hover:bg-white/10 text-emerald-400 cursor-pointer transition-colors"
            title="Start Focus Timer"
          >
            <Play className="w-3 h-3" />
          </button>
        </div>
      </div>
    );
  };

  return (
    <div ref={containerRef} className="relative">
      {/* Compact Live Titlebar Next-Up Radar Pill */}
      <button
        type="button"
        onClick={() => setRemindersRadarOpen(!remindersRadarOpen)}
        className="flex items-center gap-1.5 h-7 px-2.5 rounded-lg border text-[11px] font-medium transition-all cursor-pointer hover:brightness-110 max-w-[230px]"
        style={{
          backgroundColor:
            overdue.length > 0
              ? "rgba(244, 63, 94, 0.14)"
              : remindersRadarOpen || nextMeta?.tone === "soon"
                ? "var(--accent-soft)"
                : "var(--bg-surface)",
          borderColor:
            overdue.length > 0
              ? "rgba(244, 63, 94, 0.42)"
              : remindersRadarOpen || nextMeta?.tone === "soon"
                ? "var(--accent-border)"
                : "var(--border-subtle)",
          color:
            overdue.length > 0
              ? "#FDA4AF"
              : nextMeta?.tone === "soon"
                ? "#67E8F9"
                : "var(--text-secondary)",
        }}
        title="Reminders & Upcoming Radar — pinpoint any task/reminder across all months (Shortcut: R)"
      >
        <Bell className={`w-3 h-3 shrink-0 ${nextMeta?.tone === "soon" ? "text-cyan-400" : ""}`} />
        {overdue.length > 0 ? (
          <span className="truncate font-mono text-[10.5px]">
            {overdue.length} overdue
          </span>
        ) : nextUp && nextMeta ? (
          <span className="truncate">
            <span className="font-mono text-[10px] mr-1 opacity-85">{nextMeta.label}</span>
            <span className="hidden xl:inline opacity-90">· {nextUp.title}</span>
          </span>
        ) : (
          <span className="hidden lg:inline">Radar</span>
        )}
        {totalScheduled > 0 && overdue.length === 0 && (
          <span
            className="font-mono text-[9.5px] px-1 rounded shrink-0"
            style={{ backgroundColor: "var(--bg-hover)", color: "var(--text-muted)" }}
          >
            {totalScheduled}
          </span>
        )}
      </button>

      {/* Slide-Down Radar Popover */}
      <AnimatePresence>
        {remindersRadarOpen && (
          <motion.div
            initial={{ opacity: 0, y: -8, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -6, scale: 0.96 }}
            transition={springs.snappy}
            className="fixed top-11 left-1/2 -translate-x-1/2 sm:absolute sm:top-9 sm:left-auto sm:right-0 sm:translate-x-0 z-50 w-[370px] max-w-[94vw] rounded-2xl border overflow-hidden"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
          >
            {/* Header */}
            <div
              className="px-3.5 py-2.5 border-b flex items-center justify-between"
              style={{ borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-center gap-2">
                <span className="w-6 h-6 rounded-lg bg-indigo-500/15 text-indigo-400 flex items-center justify-center">
                  <Bell className="w-3.5 h-3.5" />
                </span>
                <div>
                  <div className="text-xs font-semibold flex items-center gap-1.5">
                    Reminders &amp; Schedule Radar
                    <kbd
                      className="text-[9.5px] font-mono px-1 rounded"
                      style={{ backgroundColor: "var(--bg-hover)", color: "var(--text-muted)" }}
                    >
                      R
                    </kbd>
                  </div>
                  <div className="text-[10px]" style={{ color: "var(--text-muted)" }}>
                    Click any item to pinpoint &amp; spotlight it on Calendar
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={() => setRemindersRadarOpen(false)}
                className="p-1 rounded-lg hover:bg-white/10 opacity-60 hover:opacity-100 cursor-pointer"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>

            {/* 1-Line Instant Reminder Capture */}
            <form
              onSubmit={handleQuickAdd}
              className="px-3 py-2 border-b flex items-center gap-1.5"
              style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-rail)" }}
            >
              <Clock className="w-3.5 h-3.5 shrink-0 text-cyan-400" />
              <input
                ref={inputRef}
                value={quickText}
                onChange={(e) => setQuickText(e.target.value)}
                placeholder='Quick reminder: "Wash car wed 3:00 pm !med"...'
                className="flex-1 bg-transparent text-xs outline-none"
                style={{ color: "var(--text-primary)" }}
              />
              <button
                type="submit"
                disabled={!quickText.trim()}
                className="px-2 py-1 rounded-lg text-[10.5px] font-semibold text-white cursor-pointer disabled:opacity-35 flex items-center gap-0.5"
                style={{ backgroundColor: "var(--accent)" }}
              >
                <Plus className="w-3 h-3" /> Add
              </button>
            </form>

            {/* Grouped Chronological Radar List */}
            <div className="max-h-[60vh] overflow-y-auto p-3 space-y-3">
              {totalScheduled === 0 ? (
                <div className="py-8 text-center space-y-1.5">
                  <Sparkles className="w-6 h-6 mx-auto text-emerald-400 opacity-75" />
                  <div className="text-xs font-medium">Radar Clear</div>
                  <p className="text-[11px]" style={{ color: "var(--text-muted)" }}>
                    Type a reminder above (e.g. &ldquo;Call dentist fri 2pm&rdquo;) or ask Local AI.
                  </p>
                </div>
              ) : (
                <>
                  {overdue.length > 0 && (
                    <div className="space-y-1.5">
                      <div className="flex items-center justify-between text-[10px] font-semibold uppercase tracking-wider text-rose-400 px-1">
                        <span className="flex items-center gap-1">
                          <AlertCircle className="w-3 h-3" /> Overdue ({overdue.length})
                        </span>
                      </div>
                      {overdue.map(renderRow)}
                    </div>
                  )}

                  {todayItems.length > 0 && (
                    <div className="space-y-1.5">
                      <div
                        className="text-[10px] font-semibold uppercase tracking-wider px-1"
                        style={{ color: "var(--accent-hover)" }}
                      >
                        Today ({todayItems.length})
                      </div>
                      {todayItems.map(renderRow)}
                    </div>
                  )}

                  {weekItems.length > 0 && (
                    <div className="space-y-1.5">
                      <div
                        className="text-[10px] font-semibold uppercase tracking-wider px-1"
                        style={{ color: "var(--text-muted)" }}
                      >
                        Next 7 Days ({weekItems.length})
                      </div>
                      {weekItems.map(renderRow)}
                    </div>
                  )}

                  {laterItems.length > 0 && (
                    <div className="space-y-1.5">
                      <div
                        className="text-[10px] font-semibold uppercase tracking-wider px-1 flex items-center gap-1"
                        style={{ color: "var(--text-muted)" }}
                      >
                        <Calendar className="w-3 h-3" /> Later on Calendar ({laterItems.length})
                      </div>
                      {laterItems.map(renderRow)}
                    </div>
                  )}
                </>
              )}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};

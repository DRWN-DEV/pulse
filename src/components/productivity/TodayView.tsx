import React, { useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  AlertCircle,
  CheckCircle2,
  Clock,
  Pause,
  Play,
  Plus,
  RotateCcw,
  Shield,
  Sparkles,
  Volume2,
  VolumeX,
} from "lucide-react";
import { formatTimeHHMM, isOverdue, todayISO } from "../../lib/dates";
import { springs } from "../../lib/motion";
import { useFocusTimer, usePulse } from "../../store/PulseContext";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { DarwinNexusFlow } from "../common/DarwinNexusFlow";
import { BorderBeam, SpotlightCard } from "../fx";
import { TaskRow } from "./TaskRow";

const HOURS = Array.from({ length: 14 }, (_, i) => i + 8); // 08:00 -> 21:00

export const TodayView: React.FC = () => {
  const timer = useFocusTimer();
  const {
    tasks,
    quickCapture,
    updateTask,
    setRolloverOpen,
    setTriageDeckOpen,
    setRemindersRadarOpen,
    startFocusTimer,
    pauseFocusTimer,
    resetFocusTimer,
    completeFocusNow,
    toggleAmbience,
    focusShield,
    settings,
  } = usePulse();

  const [quickInput, setQuickInput] = useState("");
  const [showDone, setShowDone] = useState(true);
  const [assigningHour, setAssigningHour] = useState<number | null>(null);

  const today = todayISO();

  const { overdueTasks, activeToday, doneToday, scheduledBlocks } = useMemo(() => {
    const overdue = tasks.filter((t) => isOverdue(t.due_date, t.status));
    const todayAll = tasks.filter(
      (t) =>
        (t.horizon === "today" || t.scheduled_date === today || t.due_date === today) &&
        t.status !== "archived"
    );
    const active = todayAll
      .filter((t) => t.status !== "done")
      .sort((a, b) => b.priority - a.priority || a.sort_order - b.sort_order);
    const done = todayAll.filter((t) => t.status === "done");
    const blocks = todayAll.filter((t) => Boolean(formatTimeHHMM(t.time_block_start)));
    return { overdueTasks: overdue, activeToday: active, doneToday: done, scheduledBlocks: blocks };
  }, [tasks, today]);

  const timelineHours = useMemo(() => {
    const set = new Set<number>(HOURS);
    for (const b of scheduledBlocks) {
      const hhmm = formatTimeHHMM(b.time_block_start);
      const hr = parseInt(hhmm.slice(0, 2), 10);
      if (!Number.isNaN(hr) && hr >= 0 && hr <= 23) set.add(hr);
    }
    return Array.from(set).sort((a, b) => a - b);
  }, [scheduledBlocks]);

  const totalToday = activeToday.length + doneToday.length;
  const pct = totalToday > 0 ? Math.round((doneToday.length / totalToday) * 100) : 0;
  const ringRadius = 22;
  const circumference = 2 * Math.PI * ringRadius;
  const strokeDashoffset = circumference - (pct / 100) * circumference;

  const fmtTimer = (secs: number) => {
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const handleQuickSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!quickInput.trim()) return;
    const text = quickInput.includes("@") || /\b(today|tomorrow|mon|tue|wed|thu|fri|sat|sun)\b/i.test(quickInput)
      ? quickInput
      : `${quickInput} @today`;
    await quickCapture(text);
    setQuickInput("");
  };

  const assignTaskToHour = async (taskId: string, hour: number) => {
    const start = `${String(hour).padStart(2, "0")}:00`;
    const end = `${String(Math.min(23, hour + 1)).padStart(2, "0")}:00`;
    await updateTask({
      id: taskId,
      horizon: "today",
      scheduled_date: today,
      time_block_start: start,
      time_block_end: end,
    });
    setAssigningHour(null);
  };

  const greeting = (() => {
    const h = new Date().getHours();
    if (h < 12) return "Good morning";
    if (h < 18) return "Good afternoon";
    return "Good evening";
  })();

  const dateLabel = new Date().toLocaleDateString("en-US", {
    weekday: "long",
    month: "long",
    day: "numeric",
  });

  return (
    <div className="h-full overflow-y-auto px-7 py-6">
      <div className="max-w-[1240px] mx-auto space-y-6">
      {/* Header with Daily Progress Ring */}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-4">
          <div className="relative w-14 h-14 flex items-center justify-center">
            <svg className="w-14 h-14 -rotate-90" viewBox="0 0 56 56">
              <circle
                cx="28"
                cy="28"
                r={ringRadius}
                fill="none"
                stroke="var(--border-subtle)"
                strokeWidth="4.5"
              />
              <circle
                cx="28"
                cy="28"
                r={ringRadius}
                fill="none"
                stroke="var(--accent)"
                strokeWidth="4.5"
                strokeLinecap="round"
                strokeDasharray={circumference}
                strokeDashoffset={strokeDashoffset}
                className="transition-all duration-500"
              />
            </svg>
            <span className="absolute font-mono text-xs font-semibold">{pct}%</span>
          </div>
          <div>
            <h1 className="text-xl font-semibold tracking-tight">{greeting}</h1>
            <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
              {dateLabel} · {doneToday.length}/{totalToday} completed today
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 flex-wrap">
          <button
            onClick={() => setRemindersRadarOpen(true)}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium transition-all cursor-pointer hover:brightness-110"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
            title="View & pinpoint all upcoming reminders (Shortcut: R)"
          >
            <Clock className="w-3.5 h-3.5 text-cyan-400" />
            Reminders Radar
          </button>
          <button
            onClick={() => setTriageDeckOpen(true)}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium transition-all cursor-pointer hover:brightness-110"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
            title="Zero-decision keyboard triage for Inbox & Overdue (Shortcut: T)"
          >
            <Sparkles className="w-3.5 h-3.5 text-indigo-400" />
            Triage Deck
          </button>
          <button
            onClick={() => setRolloverOpen(true)}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium transition-all cursor-pointer hover:brightness-110"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
          >
            <Sparkles className="w-3.5 h-3.5 text-amber-400" />
            Daily Review &amp; Rollover
          </button>
        </div>
      </div>

      {/* Live Holographic DARWIN Nexus Conduit Flow */}
      <DarwinNexusFlow />

      {/* Natural Language Quick Capture Bar */}
      <form
        onSubmit={handleQuickSubmit}
        className="flex items-start gap-2.5 px-4 py-3 rounded-xl border transition-all focus-within:border-[var(--accent-border)]"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <Plus className="w-4 h-4 shrink-0 mt-1" style={{ color: "var(--accent)" }} />
        <AutoGrowTextarea
          value={quickInput}
          minRows={1}
          maxHeight={140}
          submitOnEnter
          onChange={(e) => setQuickInput(e.target.value)}
          onEnterSubmit={() => {
            document.activeElement?.closest("form")?.requestSubmit();
          }}
          placeholder='Quick capture for Today... try "Film YouTube hook 3pm 45m #content !high"'
          className="flex-1 bg-transparent text-sm leading-relaxed outline-none py-0.5"
          style={{ color: "var(--text-primary)" }}
        />
        <button
          type="submit"
          className="px-3.5 py-1.5 rounded-lg text-xs font-medium text-white cursor-pointer transition-opacity disabled:opacity-40 shrink-0"
          style={{ backgroundColor: "var(--accent)" }}
          disabled={!quickInput.trim()}
        >
          Add
        </button>
      </form>

      {/* Main 2-Column Command Grid */}
      <div className="grid grid-cols-1 xl:grid-cols-12 gap-6 items-start">
        {/* Left: Priority Stack */}
        <div className="xl:col-span-7 space-y-5">
          {overdueTasks.length > 0 && (
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-rose-400 flex items-center gap-1.5">
                  <AlertCircle className="w-3.5 h-3.5" />
                  Overdue ({overdueTasks.length})
                </h2>
                <button
                  onClick={() => setRolloverOpen(true)}
                  className="text-[11px] text-rose-400 hover:underline cursor-pointer"
                >
                  Reschedule all
                </button>
              </div>
              <div className="space-y-1.5">
                <AnimatePresence mode="popLayout" initial={false}>
                  {overdueTasks.map((t) => (
                    <TaskRow key={t.id} task={t} />
                  ))}
                </AnimatePresence>
              </div>
            </div>
          )}

          <div className="space-y-2">
            <h2
              className="text-xs font-semibold uppercase tracking-wider"
              style={{ color: "var(--text-muted)" }}
            >
              Today&apos;s Priority Stack ({activeToday.length})
            </h2>
            {activeToday.length === 0 ? (
              <div
                className="rounded-2xl border border-dashed p-8 text-center space-y-2"
                style={{ borderColor: "var(--border-strong)" }}
              >
                <CheckCircle2 className="w-8 h-8 mx-auto text-emerald-400 opacity-80" />
                <div className="text-sm font-medium">All clear for Today</div>
                <p className="text-xs" style={{ color: "var(--text-muted)" }}>
                  Add a task above, press <kbd className="font-mono px-1 rounded bg-white/10">Ctrl+K</kbd>, or pull high-impact tasks from Inbox.
                </p>
              </div>
            ) : (
              <div className="space-y-1.5">
                <AnimatePresence mode="popLayout" initial={false}>
                  {activeToday.map((t) => (
                    <TaskRow key={t.id} task={t} />
                  ))}
                </AnimatePresence>
              </div>
            )}
          </div>

          {doneToday.length > 0 && (
            <div className="space-y-2">
              <button
                onClick={() => setShowDone(!showDone)}
                className="text-xs font-semibold uppercase tracking-wider flex items-center gap-1.5 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
              >
                <span>Completed Today ({doneToday.length})</span>
                <span className="text-[10px]">{showDone ? "▾" : "▸"}</span>
              </button>
              <AnimatePresence initial={false}>
                {showDone && (
                  <motion.div
                    initial={{ opacity: 0, height: 0 }}
                    animate={{ opacity: 1, height: "auto" }}
                    exit={{ opacity: 0, height: 0 }}
                    transition={springs.layout}
                    className="space-y-1.5 overflow-hidden"
                  >
                    <AnimatePresence mode="popLayout" initial={false}>
                      {doneToday.map((t) => (
                        <TaskRow key={t.id} task={t} />
                      ))}
                    </AnimatePresence>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          )}
        </div>

        {/* Right: Integrated Focus Timer + Time-Blocking Schedule */}
        <div className="xl:col-span-5 space-y-4">
          {/* Deep Work Focus Timer Card */}
          <SpotlightCard
            data-gsap-stagger
            spotlightColor={timer.running ? "#10b981" : "#22d3ee"}
            intensity={0.13}
            borderGlow={0.58}
            proximity={72}
            className={`rounded-2xl p-4 space-y-3.5 ${timer.running ? "aurora-rim" : ""}`}
            style={{
              boxShadow: "var(--shadow-card)",
            }}
          >
            {timer.running && (
              <BorderBeam
                size={140}
                duration={5}
                borderWidth={1.5}
                colorFrom="#22d3ee"
                colorTo="#10b981"
              />
            )}
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-1">
                {(
                  [
                    { id: "pomodoro", label: "25m", mins: 25 },
                    { id: "long_break", label: "50m", mins: 50 },
                    { id: "flow", label: "Flow", mins: 0 },
                    { id: "short_break", label: "5m Break", mins: 5 },
                  ] as const
                ).map((m) => {
                  const active =
                    (m.label === "50m" && timer.mode === "pomodoro" && timer.totalSecs === 50 * 60) ||
                    (m.label === "25m" && timer.mode === "pomodoro" && timer.totalSecs === 25 * 60) ||
                    (m.id === "flow" && timer.mode === "flow") ||
                    (m.id === "short_break" && timer.mode === "short_break");
                  return (
                    <button
                      key={m.label}
                      onClick={() =>
                        resetFocusTimer(
                          m.label === "50m" ? "pomodoro" : m.id,
                          m.mins || 45
                        )
                      }
                      className="relative px-2.5 py-1 rounded-lg text-[11px] font-medium transition-colors cursor-pointer"
                      style={{
                        color: active ? "var(--accent-hover)" : "var(--text-muted)",
                      }}
                    >
                      {active && (
                        <motion.span
                          layoutId="timer-mode-pill"
                          transition={springs.pill}
                          className="absolute inset-0 rounded-lg"
                          style={{ backgroundColor: "var(--accent-soft)" }}
                        />
                      )}
                      <span className="relative z-10">{m.label}</span>
                    </button>
                  );
                })}
              </div>
              <button
                onClick={toggleAmbience}
                className="flex items-center gap-1 px-2 py-1 rounded-lg text-[11px] transition-colors cursor-pointer"
                style={{
                  backgroundColor: timer.ambienceOn ? "var(--accent-soft)" : "var(--bg-hover)",
                  color: timer.ambienceOn ? "var(--accent-hover)" : "var(--text-muted)",
                }}
                title="Toggle soft brown-noise focus ambience"
              >
                {timer.ambienceOn ? (
                  <Volume2 className="w-3.5 h-3.5" />
                ) : (
                  <VolumeX className="w-3.5 h-3.5" />
                )}
                <span>Ambience</span>
              </button>
            </div>

            <div className="flex items-center justify-between">
              <div className="font-mono text-4xl font-bold tracking-tight">
                {timer.mode === "flow"
                  ? fmtTimer(timer.elapsedSecs)
                  : fmtTimer(timer.remainingSecs)}
              </div>
              <div className="flex items-center gap-1.5">
                <button
                  onClick={() => (timer.running ? pauseFocusTimer() : startFocusTimer())}
                  className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer shadow-sm transition-transform active:scale-95"
                  style={{ backgroundColor: "var(--accent)" }}
                >
                  {timer.running ? <Pause className="w-3.5 h-3.5" /> : <Play className="w-3.5 h-3.5" />}
                  {timer.running ? "Pause" : "Focus"}
                </button>
                {timer.elapsedSecs >= 30 && (
                  <button
                    onClick={() => void completeFocusNow()}
                    className="px-2.5 py-2 rounded-xl border text-xs font-medium cursor-pointer hover:bg-emerald-500/15 hover:text-emerald-400"
                    style={{ borderColor: "var(--border-subtle)", color: "var(--text-secondary)" }}
                    title="Finish & log elapsed time now"
                  >
                    Log
                  </button>
                )}
                <button
                  onClick={() => resetFocusTimer()}
                  className="p-2 rounded-xl border cursor-pointer hover:bg-white/5"
                  style={{ borderColor: "var(--border-subtle)", color: "var(--text-muted)" }}
                  title="Reset timer"
                >
                  <RotateCcw className="w-3.5 h-3.5" />
                </button>
              </div>
            </div>

            {/* Attach Task Dropdown */}
            <div className="flex items-center justify-between gap-2 pt-1">
              <select
                value={timer.taskId || ""}
                onChange={(e) =>
                  startFocusTimer({
                    taskId: e.target.value || null,
                  })
                }
                className="flex-1 text-xs rounded-lg border px-2.5 py-1.5 outline-none"
                style={{
                  backgroundColor: "var(--bg-canvas)",
                  borderColor: "var(--border-subtle)",
                  color: "var(--text-secondary)",
                }}
              >
                <option value="">Attach to a task (optional)...</option>
                {activeToday.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.title}
                  </option>
                ))}
              </select>
              {settings.focus_shield_auto && (
                <span
                  className="flex items-center gap-1 text-[10px] font-mono px-2 py-1 rounded-md shrink-0"
                  style={{
                    backgroundColor: focusShield ? "rgba(244,63,94,0.16)" : "var(--bg-hover)",
                    color: focusShield ? "#FB7185" : "var(--text-muted)",
                  }}
                >
                  <Shield className="w-3 h-3" />
                  Auto-Shield
                </span>
              )}
            </div>
          </SpotlightCard>

          {/* Time-Blocking Schedule */}
          <div
            data-gsap-stagger
            className="rounded-2xl border p-4 space-y-2.5"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
            }}
          >
            <div className="flex items-center justify-between">
              <h3 className="text-xs font-semibold uppercase tracking-wider flex items-center gap-1.5" style={{ color: "var(--text-muted)" }}>
                <Clock className="w-3.5 h-3.5" />
                Time-Blocked Schedule
              </h3>
              <span className="text-[11px] font-mono" style={{ color: "var(--text-muted)" }}>
                {scheduledBlocks.length} blocks
              </span>
            </div>

            <div className="space-y-1 max-h-[370px] overflow-y-auto pr-1">
              {timelineHours.map((hour) => {
                const hh = `${String(hour).padStart(2, "0")}:`;
                const slotTasks = scheduledBlocks.filter((t) =>
                  formatTimeHHMM(t.time_block_start).startsWith(hh)
                );
                return (
                  <div
                    key={hour}
                    className="flex items-start gap-2.5 py-1 border-t first:border-t-0"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <span
                      className="w-11 shrink-0 font-mono text-[10.5px] pt-1"
                      style={{ color: "var(--text-muted)" }}
                    >
                      {String(hour).padStart(2, "0")}:00
                    </span>
                    <div className="flex-1 min-w-0 space-y-1">
                      {slotTasks.map((st) => (
                        <div
                          key={st.id}
                          className="px-2.5 py-1.5 rounded-lg border text-xs flex items-center justify-between gap-2"
                          style={{
                            backgroundColor: "var(--accent-soft)",
                            borderColor: "var(--accent-border)",
                          }}
                        >
                          <span className={`truncate font-medium ${st.status === "done" ? "line-through opacity-55" : ""}`}>
                            {st.title}
                          </span>
                          <span className="font-mono text-[10px] shrink-0 opacity-75">
                            {formatTimeHHMM(st.time_block_start)}
                            {st.time_block_end ? `–${formatTimeHHMM(st.time_block_end)}` : ""}
                          </span>
                        </div>
                      ))}
                      {slotTasks.length === 0 && assigningHour === hour ? (
                        <select
                          autoFocus
                          onBlur={() => setAssigningHour(null)}
                          onChange={(e) => {
                            if (e.target.value) void assignTaskToHour(e.target.value, hour);
                          }}
                          className="w-full text-xs rounded-lg border px-2 py-1 outline-none"
                          style={{
                            backgroundColor: "var(--bg-canvas)",
                            borderColor: "var(--accent-border)",
                            color: "var(--text-primary)",
                          }}
                          defaultValue=""
                        >
                          <option value="">Pick task to time-block...</option>
                          {activeToday.map((t) => (
                            <option key={t.id} value={t.id}>
                              {t.title}
                            </option>
                          ))}
                        </select>
                      ) : (
                        slotTasks.length === 0 && (
                          <button
                            onClick={() => setAssigningHour(hour)}
                            className="w-full text-left text-[11px] py-1 px-2 rounded-md opacity-0 hover:opacity-100 transition-opacity cursor-pointer"
                            style={{ backgroundColor: "var(--bg-hover)", color: "var(--text-muted)" }}
                          >
                            + Block this hour
                          </button>
                        )
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </div>
      </div>
    </div>
  );
};

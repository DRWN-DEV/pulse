import React, { useEffect, useMemo, useState } from "react";
import { ArrowRight, Calendar, ChevronLeft, ChevronRight, LocateFixed, Plus } from "lucide-react";
import {
  formatDateISO,
  formatShortDate,
  formatTimeHHMM,
  horizonForDateISO,
  todayISO,
} from "../../lib/dates";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { TaskRow } from "./TaskRow";

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

export const MonthView: React.FC = () => {
  const {
    tasks,
    createTask,
    updateTask,
    pushToast,
    selectedCalendarDate,
    setSelectedCalendarDate,
    pinpointedTaskId,
    pinpointTask,
  } = usePulse();
  const initialDate = (() => {
    if (selectedCalendarDate && /^\d{4}-\d{2}-\d{2}$/.test(selectedCalendarDate)) {
      const [y, m, d] = selectedCalendarDate.split("-").map(Number);
      if (y && m && d) return { year: y, month: m - 1, iso: selectedCalendarDate };
    }
    const now = new Date();
    return { year: now.getFullYear(), month: now.getMonth(), iso: todayISO() };
  })();
  const [year, setYear] = useState(initialDate.year);
  const [month, setMonth] = useState(initialDate.month);
  const [selectedDay, setSelectedDay] = useState(initialDate.iso);
  const [newTaskTitle, setNewTaskTitle] = useState("");
  const [dragTaskId, setDragTaskId] = useState<string | null>(null);
  const [dropDayIso, setDropDayIso] = useState<string | null>(null);

  useEffect(() => {
    if (!selectedCalendarDate || !/^\d{4}-\d{2}-\d{2}$/.test(selectedCalendarDate)) return;
    const [y, m, d] = selectedCalendarDate.split("-").map(Number);
    if (!y || !m || !d) return;
    setYear(y);
    setMonth(m - 1);
    setSelectedDay(selectedCalendarDate);
  }, [selectedCalendarDate]);

  const today = todayISO();

  const cells = useMemo(() => {
    const first = new Date(year, month, 1);
    const startOffset = (first.getDay() + 6) % 7; // Monday-first
    const daysInMonth = new Date(year, month + 1, 0).getDate();
    const grid: { iso: string; day: number; inMonth: boolean }[] = [];

    for (let i = startOffset - 1; i >= 0; i--) {
      const d = new Date(year, month, -i);
      grid.push({ iso: formatDateISO(d), day: d.getDate(), inMonth: false });
    }
    for (let d = 1; d <= daysInMonth; d++) {
      grid.push({ iso: formatDateISO(new Date(year, month, d)), day: d, inMonth: true });
    }
    while (grid.length < 42) {
      const nextIdx = grid.length - (startOffset + daysInMonth) + 1;
      const d = new Date(year, month + 1, nextIdx);
      grid.push({ iso: formatDateISO(d), day: d.getDate(), inMonth: false });
    }
    return grid;
  }, [year, month]);

  const tasksByDate = useMemo(() => {
    const map = new Map<string, typeof tasks>();
    for (const t of tasks) {
      if (t.status === "archived") continue;
      const key = t.scheduled_date || t.due_date;
      if (!key) continue;
      const arr = map.get(key) ?? [];
      arr.push(t);
      map.set(key, arr);
    }
    for (const arr of map.values()) {
      arr.sort((a, b) => {
        const ta = formatTimeHHMM(a.time_block_start) || "99:99";
        const tb = formatTimeHHMM(b.time_block_start) || "99:99";
        return ta.localeCompare(tb) || b.priority - a.priority;
      });
    }
    return map;
  }, [tasks]);

  const selectedTasks = useMemo(() => tasksByDate.get(selectedDay) ?? [], [tasksByDate, selectedDay]);

  const pinpointedDate = useMemo(() => {
    if (!pinpointedTaskId) return null;
    const found = tasks.find((t) => t.id === pinpointedTaskId);
    return found?.scheduled_date || found?.due_date || null;
  }, [pinpointedTaskId, tasks]);

  // Surface any upcoming scheduled task outside the currently viewed month so nothing hides off-screen
  const otherMonthUpcoming = useMemo(() => {
    const viewPrefix = `${year}-${String(month + 1).padStart(2, "0")}`;
    return tasks
      .filter((t) => {
        if (t.status === "done" || t.status === "archived") return false;
        const eff = t.scheduled_date || t.due_date;
        return Boolean(eff && !eff.startsWith(viewPrefix));
      })
      .sort((a, b) => {
        const da = a.scheduled_date || a.due_date || "9999-99-99";
        const db = b.scheduled_date || b.due_date || "9999-99-99";
        return da.localeCompare(db);
      });
  }, [tasks, year, month]);

  const monthLabel = new Date(year, month, 1).toLocaleDateString("en-US", {
    month: "long",
    year: "numeric",
  });

  const shiftMonth = (delta: number) => {
    const d = new Date(year, month + delta, 1);
    setYear(d.getFullYear());
    setMonth(d.getMonth());
  };

  const handleDropOnDay = async (targetIso: string) => {
    setDropDayIso(null);
    if (!dragTaskId) return;
    const tid = dragTaskId;
    setDragTaskId(null);
    const prev = tasks.find((t) => t.id === tid);
    if (!prev) return;
    const prevDate = prev.scheduled_date || prev.due_date;
    if (prevDate === targetIso) return;

    await updateTask({
      id: tid,
      horizon: horizonForDateISO(targetIso),
      scheduled_date: targetIso,
      due_date: targetIso,
    });
    setSelectedDay(targetIso);
    setSelectedCalendarDate(targetIso);
    pushToast(
      `Moved "${prev.title}" → ${formatShortDate(targetIso)} (${targetIso})`,
      "success",
      async () => {
        await updateTask({
          id: tid,
          horizon: prev.horizon,
          scheduled_date: prev.scheduled_date,
          due_date: prev.due_date,
        });
      },
      "Undo"
    );
  };

  const handleAddForSelected = async (e: React.FormEvent) => {
    e.preventDefault();
    const raw = newTaskTitle.trim();
    if (!raw) return;
    try {
      const parsed = await api.quickCaptureParse(raw);
      await createTask({
        title: parsed.title || raw,
        horizon: horizonForDateISO(selectedDay),
        priority: parsed.priority,
        scheduled_date: selectedDay,
        due_date: selectedDay,
        time_block_start: parsed.time_block_start,
        time_block_end: parsed.time_block_end,
        effort_mins: parsed.effort_mins,
        recurrence_rule: parsed.recurrence_rule,
        tag_names: parsed.tags,
      });
    } catch {
      await createTask({
        title: raw,
        horizon: horizonForDateISO(selectedDay),
        scheduled_date: selectedDay,
        due_date: selectedDay,
      });
    }
    setNewTaskTitle("");
  };

  return (
    <div className="h-full flex flex-col px-6 py-5 overflow-hidden gap-4">
      <div className="flex items-center justify-between shrink-0">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <Calendar className="w-5 h-5" style={{ color: "var(--accent)" }} />
            {monthLabel}
          </h1>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
            Monthly horizon calendar with deadline density and milestone drilldown.
          </p>
        </div>

        <div className="flex items-center gap-1.5 flex-wrap">
          {otherMonthUpcoming.length > 0 && (
            <button
              type="button"
              onClick={() => pinpointTask(otherMonthUpcoming[0], { view: "month" })}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:brightness-115 transition-all mr-1"
              style={{
                backgroundColor: "var(--accent-soft)",
                borderColor: "var(--accent-border)",
                color: "var(--accent-hover)",
              }}
              title={`${otherMonthUpcoming.length} scheduled item(s) exist in other months — click to jump directly to the next one`}
            >
              <LocateFixed className="w-3 h-3" />
              <span className="truncate max-w-[200px]">
                Next: {otherMonthUpcoming[0].title} (
                {formatShortDate(
                  otherMonthUpcoming[0].scheduled_date || otherMonthUpcoming[0].due_date
                )}
                )
              </span>
              {otherMonthUpcoming.length > 1 && (
                <span className="font-mono text-[9.5px] opacity-75">
                  +{otherMonthUpcoming.length - 1}
                </span>
              )}
              <ArrowRight className="w-3 h-3 shrink-0" />
            </button>
          )}
          <button
            onClick={() => shiftMonth(-1)}
            className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <ChevronLeft className="w-4 h-4" />
          </button>
          <button
            onClick={() => {
              const t = new Date();
              const iso = todayISO();
              setYear(t.getFullYear());
              setMonth(t.getMonth());
              setSelectedDay(iso);
              setSelectedCalendarDate(iso);
            }}
            className="px-3 py-1.5 rounded-lg border text-xs font-medium cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            Today
          </button>
          <button
            onClick={() => shiftMonth(1)}
            className="p-1.5 rounded-lg border cursor-pointer hover:bg-white/5"
            style={{ borderColor: "var(--border-subtle)" }}
          >
            <ChevronRight className="w-4 h-4" />
          </button>
        </div>
      </div>

      <div className="flex-1 grid grid-cols-1 xl:grid-cols-12 gap-4 min-h-0">
        {/* Calendar Grid */}
        <div
          className="xl:col-span-8 rounded-2xl border p-3 flex flex-col min-h-0"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <div className="grid grid-cols-7 gap-1 mb-2">
            {WEEKDAYS.map((w) => (
              <div
                key={w}
                className="text-center text-[10.5px] font-semibold uppercase tracking-wider py-1"
                style={{ color: "var(--text-muted)" }}
              >
                {w}
              </div>
            ))}
          </div>

          <div className="flex-1 grid grid-cols-7 grid-rows-6 gap-1 min-h-0">
            {cells.map((c) => {
              const dayTasks = tasksByDate.get(c.iso) ?? [];
              const isSelected = c.iso === selectedDay;
              const isToday = c.iso === today;
              const isDrop = dropDayIso === c.iso;
              const isBeacon = pinpointedDate === c.iso;
              const highCount = dayTasks.filter((t) => t.priority === 3 && t.status !== "done").length;

              return (
                <div
                  key={c.iso}
                  role="button"
                  tabIndex={0}
                  data-calendar-day={c.iso}
                  onClick={() => {
                    setSelectedDay(c.iso);
                    setSelectedCalendarDate(c.iso);
                  }}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      setSelectedDay(c.iso);
                      setSelectedCalendarDate(c.iso);
                    }
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    setDropDayIso(c.iso);
                  }}
                  onDragLeave={() => setDropDayIso((cur) => (cur === c.iso ? null : cur))}
                  onDrop={(e) => {
                    e.preventDefault();
                    void handleDropOnDay(c.iso);
                  }}
                  className={`rounded-xl border p-1.5 flex flex-col items-stretch text-left transition-all cursor-pointer overflow-hidden ${
                    isBeacon ? "pulse-day-beacon" : ""
                  }`}
                  style={{
                    backgroundColor: isDrop
                      ? "rgba(34,211,238,0.16)"
                      : isSelected
                        ? "var(--accent-soft)"
                        : c.inMonth
                          ? "var(--bg-canvas)"
                          : "transparent",
                    borderColor: isDrop
                      ? "#22D3EE"
                      : isSelected
                        ? "var(--accent)"
                        : isToday
                          ? "var(--accent-border)"
                          : "var(--border-subtle)",
                    opacity: c.inMonth ? 1 : 0.4,
                  }}
                >
                  <div className="flex items-center justify-between">
                    <span
                      className={`text-xs font-mono ${isToday ? "font-bold" : "font-medium"}`}
                      style={{ color: isToday ? "var(--accent-hover)" : "var(--text-primary)" }}
                    >
                      {c.day}
                    </span>
                    {dayTasks.length > 0 && (
                      <div className="flex items-center gap-0.5">
                        {dayTasks.slice(0, 4).map((t) => (
                          <span
                            key={t.id}
                            className="w-1.5 h-1.5 rounded-full"
                            style={{
                              backgroundColor:
                                t.status === "done"
                                  ? "#10B981"
                                  : t.priority === 3
                                    ? "#F43F5E"
                                    : "var(--accent)",
                            }}
                          />
                        ))}
                      </div>
                    )}
                  </div>
                  <div className="mt-1 space-y-0.5 overflow-hidden">
                    {dayTasks.slice(0, 2).map((t) => {
                      const hhmm = formatTimeHHMM(t.time_block_start);
                      return (
                        <div
                          key={t.id}
                          draggable
                          onDragStart={(e) => {
                            e.stopPropagation();
                            setDragTaskId(t.id);
                          }}
                          onDragEnd={() => {
                            setDragTaskId(null);
                            setDropDayIso(null);
                          }}
                          className={`text-[10px] truncate px-1 py-0.2 rounded flex items-center gap-1 cursor-grab active:cursor-grabbing ${t.status === "done" ? "line-through opacity-50" : ""}`}
                          style={{
                            backgroundColor:
                              t.priority === 3 ? "rgba(244,63,94,0.16)" : "var(--bg-hover)",
                          }}
                          title="Drag onto another day cell to reschedule"
                        >
                          {hhmm && (
                            <span className="font-mono text-[9px] text-cyan-400 shrink-0">
                              {hhmm}
                            </span>
                          )}
                          <span className="truncate">{t.title}</span>
                        </div>
                      );
                    })}
                    {dayTasks.length > 2 && (
                      <div className="text-[9.5px] font-mono px-1" style={{ color: highCount > 0 ? "#FB7185" : "var(--text-muted)" }}>
                        +{dayTasks.length - 2} more
                      </div>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* Selected Day Drilldown */}
        <div
          className="xl:col-span-4 rounded-2xl border p-4 flex flex-col min-h-0"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center justify-between mb-3">
            <div>
              <div className="text-sm font-semibold font-mono">{selectedDay}</div>
              <div className="text-xs" style={{ color: "var(--text-muted)" }}>
                {selectedTasks.length} scheduled item(s)
              </div>
            </div>
          </div>

          <form onSubmit={handleAddForSelected} className="flex items-start gap-2 mb-3">
            <AutoGrowTextarea
              value={newTaskTitle}
              minRows={1}
              maxHeight={120}
              submitOnEnter
              onChange={(e) => setNewTaskTitle(e.target.value)}
              onEnterSubmit={() => {
                const form = document.activeElement?.closest("form");
                form?.requestSubmit();
              }}
              placeholder={`Add on ${selectedDay}... (e.g. "Wash car 3pm !high")`}
              className="flex-1 px-3 py-2 rounded-xl border text-[13px] leading-snug outline-none focus:border-[var(--accent-border)]"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
            <button
              type="submit"
              className="p-2 rounded-xl text-white cursor-pointer shrink-0"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Plus className="w-4 h-4" />
            </button>
          </form>

          <div className="flex-1 overflow-y-auto space-y-1.5">
            {selectedTasks.length === 0 ? (
              <div className="text-center py-10 text-xs space-y-2" style={{ color: "var(--text-muted)" }}>
                <div>No tasks scheduled on this date.</div>
                <div className="text-[10.5px] opacity-75">
                  Tip: Type a reminder with a time above, or drag any task onto a day cell.
                </div>
              </div>
            ) : (
              selectedTasks.map((t) => (
                <div
                  key={t.id}
                  draggable
                  onDragStart={() => setDragTaskId(t.id)}
                  onDragEnd={() => {
                    setDragTaskId(null);
                    setDropDayIso(null);
                  }}
                >
                  <TaskRow task={t} compact />
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};

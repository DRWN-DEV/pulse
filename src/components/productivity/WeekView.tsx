import React, { useMemo, useState } from "react";
import { CalendarDays, Plus } from "lucide-react";
import { addDaysISO, formatTimeHHMM, todayISO } from "../../lib/dates";
import { usePulse } from "../../store/PulseContext";
import { TaskRow } from "./TaskRow";

export const WeekView: React.FC = () => {
  const { tasks, createTask, updateTask, pushToast } = usePulse();
  const [dragTaskId, setDragTaskId] = useState<string | null>(null);
  const [dropTarget, setDropTarget] = useState<string | null>(null);
  const [addingFor, setAddingFor] = useState<string | null>(null);
  const [newTitle, setNewTitle] = useState("");

  const today = todayISO();
  const days = useMemo(() => {
    const base = new Date();
    return Array.from({ length: 7 }, (_, i) => {
      const iso = addDaysISO(base, i);
      const dt = new Date(base);
      dt.setDate(base.getDate() + i);
      return {
        iso,
        dayName: i === 0 ? "Today" : i === 1 ? "Tomorrow" : dt.toLocaleDateString("en-US", { weekday: "short" }),
        dateNum: dt.toLocaleDateString("en-US", { month: "short", day: "numeric" }),
      };
    });
  }, []);

  const weekSet = useMemo(() => new Set(days.map((d) => d.iso)), [days]);

  const unscheduledWeek = tasks.filter((t) => {
    const effDate = t.scheduled_date || t.due_date;
    return (
      t.horizon === "week" &&
      t.status !== "archived" &&
      (!effDate || !weekSet.has(effDate))
    );
  });

  const handleDrop = async (targetIso: string | null) => {
    setDropTarget(null);
    if (!dragTaskId) return;
    const id = dragTaskId;
    setDragTaskId(null);
    const horizon = targetIso === today ? "today" : "week";
    await updateTask({
      id,
      horizon,
      scheduled_date: targetIso,
      due_date: targetIso,
      status: "todo",
    });
    pushToast(targetIso ? `Rescheduled to ${targetIso}` : "Moved to This Week flexible", "info");
  };

  const handleQuickAdd = async (iso: string | null) => {
    if (!newTitle.trim()) {
      setAddingFor(null);
      return;
    }
    await createTask({
      title: newTitle.trim(),
      horizon: iso === today ? "today" : "week",
      scheduled_date: iso,
      due_date: iso,
    });
    setNewTitle("");
    setAddingFor(null);
  };

  return (
    <div className="h-full flex flex-col px-6 py-5 overflow-hidden">
      <div className="flex items-center justify-between mb-4 shrink-0">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <CalendarDays className="w-5 h-5" style={{ color: "var(--accent)" }} />
            This Week — 7-Day Planner
          </h1>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
            Drag and drop tasks across days to balance your deep-work load.
          </p>
        </div>
      </div>

      {/* Horizontal 7-day + Unscheduled Kanban board */}
      <div className="flex-1 overflow-x-auto pb-2">
        <div className="flex gap-3 h-full min-w-max">
          {/* Flexible This Week column */}
          <div
            onDragOver={(e) => {
              e.preventDefault();
              setDropTarget("unscheduled");
            }}
            onDragLeave={() => setDropTarget(null)}
            onDrop={() => void handleDrop(null)}
            className="w-64 shrink-0 rounded-2xl border p-3 flex flex-col transition-colors"
            style={{
              backgroundColor:
                dropTarget === "unscheduled" ? "var(--accent-soft)" : "var(--bg-rail)",
              borderColor:
                dropTarget === "unscheduled" ? "var(--accent-border)" : "var(--border-subtle)",
            }}
          >
            <div className="flex items-center justify-between mb-2.5">
              <div>
                <div className="text-xs font-semibold">Flexible This Week</div>
                <div className="text-[10.5px] font-mono" style={{ color: "var(--text-muted)" }}>
                  {unscheduledWeek.length} tasks
                </div>
              </div>
              <button
                onClick={() => {
                  setAddingFor("unscheduled");
                  setNewTitle("");
                }}
                className="p-1 rounded-lg hover:bg-white/10 cursor-pointer"
                style={{ color: "var(--text-muted)" }}
              >
                <Plus className="w-3.5 h-3.5" />
              </button>
            </div>
            <div className="flex-1 overflow-y-auto space-y-1.5">
              {unscheduledWeek.map((t) => (
                <div
                  key={t.id}
                  draggable
                  onDragStart={() => setDragTaskId(t.id)}
                  onDragEnd={() => setDragTaskId(null)}
                >
                  <TaskRow task={t} compact />
                </div>
              ))}
              {addingFor === "unscheduled" && (
                <input
                  autoFocus
                  value={newTitle}
                  onChange={(e) => setNewTitle(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void handleQuickAdd(null);
                    if (e.key === "Escape") setAddingFor(null);
                  }}
                  onBlur={() => void handleQuickAdd(null)}
                  placeholder="Task title..."
                  className="w-full px-2.5 py-2 rounded-xl border text-xs outline-none"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    borderColor: "var(--accent-border)",
                  }}
                />
              )}
            </div>
          </div>

          {/* 7 Day Columns */}
          {days.map((day) => {
            const dayTasks = tasks
              .filter((t) => {
                if (t.status === "archived") return false;
                const effDate = t.scheduled_date || t.due_date;
                return (
                  effDate === day.iso ||
                  (!effDate && day.iso === today && t.horizon === "today")
                );
              })
              .sort((a, b) => {
                const ta = formatTimeHHMM(a.time_block_start) || "99:99";
                const tb = formatTimeHHMM(b.time_block_start) || "99:99";
                return ta.localeCompare(tb) || b.priority - a.priority;
              });
            const isOver = dropTarget === day.iso;
            const isTodayCol = day.iso === today;

            return (
              <div
                key={day.iso}
                onDragOver={(e) => {
                  e.preventDefault();
                  setDropTarget(day.iso);
                }}
                onDragLeave={() => setDropTarget(null)}
                onDrop={() => void handleDrop(day.iso)}
                className="w-64 shrink-0 rounded-2xl border p-3 flex flex-col transition-colors"
                style={{
                  backgroundColor: isOver ? "var(--accent-soft)" : "var(--bg-rail)",
                  borderColor: isOver
                    ? "var(--accent-border)"
                    : isTodayCol
                      ? "var(--accent-border)"
                      : "var(--border-subtle)",
                }}
              >
                <div className="flex items-center justify-between mb-2.5">
                  <div>
                    <div
                      className="text-xs font-semibold"
                      style={{ color: isTodayCol ? "var(--accent-hover)" : "var(--text-primary)" }}
                    >
                      {day.dayName}
                    </div>
                    <div className="text-[10.5px] font-mono" style={{ color: "var(--text-muted)" }}>
                      {day.dateNum} · {dayTasks.length}
                    </div>
                  </div>
                  <button
                    onClick={() => {
                      setAddingFor(day.iso);
                      setNewTitle("");
                    }}
                    className="p-1 rounded-lg hover:bg-white/10 cursor-pointer"
                    style={{ color: "var(--text-muted)" }}
                  >
                    <Plus className="w-3.5 h-3.5" />
                  </button>
                </div>

                <div className="flex-1 overflow-y-auto space-y-1.5">
                  {dayTasks.map((t) => (
                    <div
                      key={t.id}
                      draggable
                      onDragStart={() => setDragTaskId(t.id)}
                      onDragEnd={() => setDragTaskId(null)}
                    >
                      <TaskRow task={t} compact />
                    </div>
                  ))}
                  {addingFor === day.iso && (
                    <input
                      autoFocus
                      value={newTitle}
                      onChange={(e) => setNewTitle(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") void handleQuickAdd(day.iso);
                        if (e.key === "Escape") setAddingFor(null);
                      }}
                      onBlur={() => void handleQuickAdd(day.iso)}
                      placeholder="Add task..."
                      className="w-full px-2.5 py-2 rounded-xl border text-xs outline-none"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        borderColor: "var(--accent-border)",
                      }}
                    />
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
};

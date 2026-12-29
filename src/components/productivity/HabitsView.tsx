import React, { useMemo, useState } from "react";
import { Check, Flame, Plus, Trash2, Trophy } from "lucide-react";
import { addDaysISO, todayISO } from "../../lib/dates";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";

const HABIT_COLORS = ["#10B981", "#6366F1", "#F43F5E", "#F59E0B", "#06B6D4", "#A855F7"];

export const HabitsView: React.FC = () => {
  const { habits, analytics, refreshProductivity, pushToast } = usePulse();
  const [title, setTitle] = useState("");
  const [color, setColor] = useState(HABIT_COLORS[0]);

  const last7 = useMemo(() => {
    const now = new Date();
    return Array.from({ length: 7 }, (_, i) => {
      const iso = addDaysISO(now, i - 6);
      const dt = new Date(now);
      dt.setDate(now.getDate() + (i - 6));
      return {
        iso,
        label: dt.toLocaleDateString("en-US", { weekday: "narrow" }),
      };
    });
  }, []);

  const today = todayISO();
  const heatmap = analytics?.habit_heatmap ?? [];

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    await api.createHabit({ title: title.trim(), color, frequency: "daily", target_per_week: 7 });
    await refreshProductivity();
    pushToast(`Added habit "${title.trim()}"`, "success");
    setTitle("");
  };

  return (
    <div className="h-full overflow-y-auto px-6 py-5 max-w-5xl mx-auto space-y-6">
      <div>
        <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
          <Flame className="w-5 h-5 text-rose-400" />
          Habits &amp; Streak Engine
        </h1>
        <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
          Build compounding creator and deep-work rituals with daily check-ins and a 16-week contribution heatmap.
        </p>
      </div>

      {/* Add Habit Bar */}
      <form
        onSubmit={handleCreate}
        className="flex flex-wrap items-center gap-3 px-4 py-3 rounded-2xl border"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <input
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="New daily ritual (e.g., Ship 1 code PR before noon)..."
          className="flex-1 min-w-[200px] bg-transparent text-sm outline-none"
        />
        <div className="flex items-center gap-1.5">
          {HABIT_COLORS.map((c) => (
            <button
              key={c}
              type="button"
              onClick={() => setColor(c)}
              className="w-4 h-4 rounded-full cursor-pointer"
              style={{
                backgroundColor: c,
                outline: color === c ? `2px solid ${c}` : "none",
                outlineOffset: 2,
              }}
            />
          ))}
        </div>
        <button
          type="submit"
          disabled={!title.trim()}
          className="flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-40"
          style={{ backgroundColor: "var(--accent)" }}
        >
          <Plus className="w-3.5 h-3.5" />
          Add Habit
        </button>
      </form>

      {/* Habit Cards */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-3.5">
        {habits.map((h) => {
          const dateSet = new Set(h.recent_dates);
          return (
            <div
              key={h.id}
              className="rounded-2xl border p-4 space-y-3.5"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-3">
                  <button
                    onClick={async () => {
                      await api.toggleHabitDate(h.id, today);
                      await refreshProductivity();
                    }}
                    className="w-9 h-9 rounded-xl border flex items-center justify-center transition-all cursor-pointer active:scale-95"
                    style={{
                      backgroundColor: h.completed_today ? h.color : "var(--bg-canvas)",
                      borderColor: h.completed_today ? h.color : "var(--border-strong)",
                    }}
                    title="Toggle today's check-in"
                  >
                    <Check
                      className="w-4 h-4"
                      style={{ color: h.completed_today ? "#FFFFFF" : "var(--text-muted)" }}
                      strokeWidth={3}
                    />
                  </button>
                  <div>
                    <div className="text-sm font-semibold">{h.title}</div>
                    <div className="flex items-center gap-3 mt-0.5 text-[11px] font-mono" style={{ color: "var(--text-muted)" }}>
                      <span className="flex items-center gap-1" style={{ color: h.color }}>
                        <Flame className="w-3 h-3" /> {h.current_streak}d streak
                      </span>
                      <span className="flex items-center gap-1">
                        <Trophy className="w-3 h-3" /> Best {h.best_streak}d
                      </span>
                    </div>
                  </div>
                </div>
                <button
                  onClick={async () => {
                    await api.deleteHabit(h.id);
                    await refreshProductivity();
                  }}
                  className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                  style={{ color: "var(--text-muted)" }}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>

              {/* Last 7 Days Interactive Strip */}
              <div className="grid grid-cols-7 gap-1.5">
                {last7.map((d) => {
                  const done = dateSet.has(d.iso);
                  return (
                    <button
                      key={d.iso}
                      onClick={async () => {
                        await api.toggleHabitDate(h.id, d.iso);
                        await refreshProductivity();
                      }}
                      className="flex flex-col items-center gap-1 py-1.5 rounded-lg border transition-all cursor-pointer"
                      style={{
                        backgroundColor: done ? `${h.color}28` : "var(--bg-canvas)",
                        borderColor: done ? h.color : "var(--border-subtle)",
                      }}
                      title={`${h.title} on ${d.iso}`}
                    >
                      <span className="text-[10px] font-mono opacity-70">{d.label}</span>
                      <span
                        className="w-2.5 h-2.5 rounded-full"
                        style={{ backgroundColor: done ? h.color : "var(--border-subtle)" }}
                      />
                    </button>
                  );
                })}
              </div>
            </div>
          );
        })}
      </div>

      {/* GitHub-Style 16-Week Contribution Heatmap */}
      <div
        className="rounded-2xl border p-4 space-y-3"
        style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
      >
        <div className="flex items-center justify-between">
          <h2 className="text-xs font-semibold uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
            16-Week Consistency Heatmap
          </h2>
          <div className="flex items-center gap-1 text-[10px]" style={{ color: "var(--text-muted)" }}>
            <span>Less</span>
            {[0, 1, 2, 3, 4].map((lvl) => (
              <span
                key={lvl}
                className="w-3 h-3 rounded-sm"
                style={{
                  backgroundColor:
                    lvl === 0
                      ? "var(--bg-hover)"
                      : lvl === 1
                        ? "rgba(16,185,129,0.28)"
                        : lvl === 2
                          ? "rgba(16,185,129,0.52)"
                          : lvl === 3
                            ? "rgba(16,185,129,0.78)"
                            : "#10B981",
                }}
              />
            ))}
            <span>More</span>
          </div>
        </div>

        <div className="grid grid-flow-col grid-rows-7 gap-1.5 overflow-x-auto pb-1">
          {heatmap.map((cell) => {
            const bg =
              cell.count === 0
                ? "var(--bg-hover)"
                : cell.count === 1
                  ? "rgba(16,185,129,0.28)"
                  : cell.count === 2
                    ? "rgba(16,185,129,0.55)"
                    : cell.count === 3
                      ? "rgba(16,185,129,0.8)"
                      : "#10B981";
            return (
              <div
                key={cell.date}
                className="w-4 h-4 rounded-[4px] transition-transform hover:scale-125"
                style={{ backgroundColor: bg }}
                title={`${cell.date}: ${cell.count} habit check-in(s)`}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
};

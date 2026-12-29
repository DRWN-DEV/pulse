import React, { useMemo, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import { AlertCircle, Archive, CheckCircle2, Filter, Flame, Zap } from "lucide-react";
import { isOverdue } from "../../lib/dates";
import { springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";
import { TaskRow } from "./TaskRow";

type FilterKind = "overdue" | "high" | "quickwins" | "backlog" | "completed";

export const SmartFiltersView: React.FC = () => {
  const { tasks, tags } = usePulse();
  const [activeFilter, setActiveFilter] = useState<FilterKind>("overdue");
  const [selectedTag, setSelectedTag] = useState<string | null>(null);

  const tabs: { id: FilterKind; label: string; icon: React.ReactNode; count: number }[] = useMemo(() => {
    const overdue = tasks.filter((t) => isOverdue(t.due_date, t.status)).length;
    const high = tasks.filter((t) => t.priority === 3 && t.status !== "done").length;
    const quick = tasks.filter(
      (t) => t.status !== "done" && t.effort_mins !== null && t.effort_mins <= 15
    ).length;
    const backlog = tasks.filter((t) => t.horizon === "backlog" && t.status !== "done").length;
    const completed = tasks.filter((t) => t.status === "done").length;

    return [
      { id: "overdue", label: "Overdue", icon: <AlertCircle className="w-3.5 h-3.5 text-rose-400" />, count: overdue },
      { id: "high", label: "High Priority", icon: <Flame className="w-3.5 h-3.5 text-amber-400" />, count: high },
      { id: "quickwins", label: "Quick Wins (<15m)", icon: <Zap className="w-3.5 h-3.5 text-cyan-400" />, count: quick },
      { id: "backlog", label: "Backlog", icon: <Archive className="w-3.5 h-3.5 text-slate-400" />, count: backlog },
      { id: "completed", label: "Completed Archive", icon: <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />, count: completed },
    ];
  }, [tasks]);

  const filtered = useMemo(() => {
    let list = tasks.filter((t) => {
      switch (activeFilter) {
        case "overdue":
          return isOverdue(t.due_date, t.status);
        case "high":
          return t.priority === 3 && t.status !== "done";
        case "quickwins":
          return t.status !== "done" && t.effort_mins !== null && t.effort_mins <= 15;
        case "backlog":
          return t.horizon === "backlog" && t.status !== "done";
        case "completed":
          return t.status === "done";
      }
    });
    if (selectedTag) {
      list = list.filter((t) => t.tags.some((tg) => tg.name === selectedTag));
    }
    return list;
  }, [tasks, activeFilter, selectedTag]);

  return (
    <div className="h-full overflow-y-auto px-6 py-5 max-w-4xl mx-auto space-y-5">
      <div>
        <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
          <Filter className="w-5 h-5" style={{ color: "var(--accent)" }} />
          Smart Filters
        </h1>
        <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
          Instant lenses over your entire local SQLite task graph.
        </p>
      </div>

      {/* Filter Pills */}
      <div className="flex flex-wrap gap-2">
        {tabs.map((tab) => {
          const active = activeFilter === tab.id;
          return (
            <button
              key={tab.id}
              onClick={() => setActiveFilter(tab.id)}
              className="relative flex items-center gap-2 px-3 py-1.5 rounded-xl border text-xs font-medium transition-colors cursor-pointer"
              style={{
                backgroundColor: active ? "transparent" : "var(--bg-surface)",
                borderColor: active ? "transparent" : "var(--border-subtle)",
                color: active ? "var(--accent-hover)" : "var(--text-secondary)",
              }}
            >
              {active && (
                <motion.span
                  layoutId="smart-filter-pill"
                  transition={springs.pill}
                  className="absolute inset-0 rounded-xl border"
                  style={{
                    backgroundColor: "var(--accent-soft)",
                    borderColor: "var(--accent-border)",
                  }}
                />
              )}
              <span className="relative z-10 flex items-center gap-2">
                {tab.icon}
                <span>{tab.label}</span>
                <span className="font-mono text-[10.5px] opacity-75">{tab.count}</span>
              </span>
            </button>
          );
        })}
      </div>

      {/* Tag Sub-Filter */}
      {tags.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="text-[11px] mr-1" style={{ color: "var(--text-muted)" }}>
            Filter by tag:
          </span>
          <button
            onClick={() => setSelectedTag(null)}
            className="px-2 py-0.5 rounded-md text-[11px] cursor-pointer"
            style={{
              backgroundColor: selectedTag === null ? "var(--bg-active)" : "transparent",
              color: "var(--text-secondary)",
            }}
          >
            All
          </button>
          {tags.map((tg) => (
            <button
              key={tg.id}
              onClick={() => setSelectedTag(selectedTag === tg.name ? null : tg.name)}
              className="px-2 py-0.5 rounded-md text-[11px] font-medium cursor-pointer transition-opacity"
              style={{
                backgroundColor: `${tg.color}${selectedTag === tg.name ? "40" : "18"}`,
                color: tg.color,
                outline: selectedTag === tg.name ? `1px solid ${tg.color}` : "none",
              }}
            >
              #{tg.name}
            </button>
          ))}
        </div>
      )}

      {/* Results */}
      {filtered.length === 0 ? (
        <div
          className="rounded-2xl border border-dashed p-12 text-center text-xs"
          style={{ borderColor: "var(--border-strong)", color: "var(--text-muted)" }}
        >
          No tasks match this filter right now.
        </div>
      ) : (
        <div className="space-y-1.5">
          <AnimatePresence mode="popLayout" initial={false}>
            {filtered.map((t) => (
              <TaskRow key={t.id} task={t} />
            ))}
          </AnimatePresence>
        </div>
      )}
    </div>
  );
};

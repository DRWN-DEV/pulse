import React, { useState } from "react";
import { useAutoAnimate } from "@formkit/auto-animate/react";
import { AnimatePresence, motion } from "motion/react";
import { CheckCircle2, Plus, Target, Trash2 } from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import { MagicCard } from "../fx";

const COLORS = ["#6366F1", "#10B981", "#F43F5E", "#F59E0B", "#06B6D4", "#A855F7"];

export const GoalsView: React.FC = () => {
  const { goals, tasks, refreshProductivity, pushToast, setSelectedTaskId } = usePulse();
  const [creating, setCreating] = useState(false);
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [horizon, setHorizon] = useState<"quarterly" | "yearly">("quarterly");
  const [period, setPeriod] = useState("Q1 2027");
  const [targetVal, setTargetVal] = useState(100);
  const [unit, setUnit] = useState("%");
  const [color, setColor] = useState(COLORS[0]);
  const [goalsGridRef] = useAutoAnimate<HTMLDivElement>({ duration: 240, easing: "ease-out" });

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!title.trim()) return;
    await api.createGoal({
      title: title.trim(),
      description,
      horizon,
      period_label: period,
      color,
      target_value: targetVal,
      current_value: 0,
      unit,
    });
    await refreshProductivity();
    pushToast(`Created OKR "${title.trim()}"`, "success");
    setTitle("");
    setDescription("");
    setCreating(false);
  };

  return (
    <div className="h-full overflow-y-auto px-6 py-5 max-w-5xl mx-auto space-y-5">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <Target className="w-5 h-5" style={{ color: "var(--accent)" }} />
            Quarterly &amp; Yearly Goals (OKRs)
          </h1>
          <p className="text-xs mt-0.5" style={{ color: "var(--text-muted)" }}>
            Link daily, weekly, and monthly tasks directly to strategic outcomes with automatic progress rollups.
          </p>
        </div>
        <button
          onClick={() => setCreating(!creating)}
          className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl text-xs font-semibold text-white cursor-pointer"
          style={{ backgroundColor: "var(--accent)" }}
        >
          <Plus className="w-3.5 h-3.5" />
          New Goal
        </button>
      </div>

      <AnimatePresence initial={false}>
        {creating && (
          <motion.form
            key="create-goal-form"
            initial={{ opacity: 0, y: -8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -8 }}
            transition={springs.layout}
            onSubmit={handleCreate}
            className="rounded-2xl border p-4 space-y-3"
            style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--accent-border)" }}
          >
          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            <input
              autoFocus
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              placeholder="Objective title (e.g., Grow YouTube to 50K subscribers)"
              className="md:col-span-2 rounded-xl border px-3 py-2 text-sm outline-none"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              rows={4}
              placeholder="Key results & success criteria..."
              className="md:col-span-2 min-h-[100px] rounded-xl border px-3.5 py-2.5 text-[13px] leading-relaxed outline-none resize-y focus:border-[var(--accent-border)]"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
            <select
              value={horizon}
              onChange={(e) => setHorizon(e.target.value as "quarterly" | "yearly")}
              className="rounded-xl border px-3 py-1.5 text-xs outline-none"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            >
              <option value="quarterly">Quarterly OKR</option>
              <option value="yearly">Yearly North Star</option>
            </select>
            <input
              value={period}
              onChange={(e) => setPeriod(e.target.value)}
              placeholder="Period (e.g. Q1 2027 or 2027)"
              className="rounded-xl border px-3 py-1.5 text-xs outline-none font-mono"
              style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
            />
            <div className="flex items-center gap-2">
              <input
                type="number"
                value={targetVal}
                onChange={(e) => setTargetVal(Number(e.target.value))}
                className="w-28 rounded-xl border px-3 py-1.5 text-xs outline-none font-mono"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              />
              <input
                value={unit}
                onChange={(e) => setUnit(e.target.value)}
                placeholder="Unit (%, hrs, posts)"
                className="flex-1 rounded-xl border px-3 py-1.5 text-xs outline-none"
                style={{ backgroundColor: "var(--bg-canvas)", borderColor: "var(--border-subtle)" }}
              />
            </div>
            <div className="flex items-center gap-1.5">
              {COLORS.map((c) => (
                <button
                  key={c}
                  type="button"
                  onClick={() => setColor(c)}
                  className="w-6 h-6 rounded-full cursor-pointer transition-transform"
                  style={{
                    backgroundColor: c,
                    transform: color === c ? "scale(1.15)" : "scale(1)",
                    boxShadow: color === c ? `0 0 0 2px var(--bg-surface), 0 0 0 4px ${c}` : undefined,
                  }}
                />
              ))}
            </div>
          </div>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setCreating(false)}
              className="px-3 py-1.5 rounded-lg text-xs cursor-pointer"
              style={{ color: "var(--text-muted)" }}
            >
              Cancel
            </button>
            <button
              type="submit"
              className="px-4 py-1.5 rounded-lg text-xs font-semibold text-white cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              Save Goal
            </button>
          </div>
          </motion.form>
        )}
      </AnimatePresence>

      <div ref={goalsGridRef} className="grid grid-cols-1 lg:grid-cols-2 gap-4">
        {goals.map((g) => {
          const linked = tasks.filter((t) => t.goal_id === g.id);
          return (
            <MagicCard
              key={g.id}
              data-gsap-stagger
              gradientFrom={g.color}
              gradientTo="#22d3ee"
              gradientColor={`${g.color}1f`}
              gradientSize={260}
              className="rounded-2xl"
              innerClassName="p-4 space-y-3 flex flex-col"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="space-y-1">
                  <div className="flex items-center gap-2">
                    <span
                      className="text-[10px] font-mono uppercase px-2 py-0.5 rounded-full font-semibold"
                      style={{ backgroundColor: `${g.color}24`, color: g.color }}
                    >
                      {g.horizon} · {g.period_label}
                    </span>
                    <span className="font-mono text-xs font-bold" style={{ color: g.color }}>
                      {Math.round(g.progress_pct)}%
                    </span>
                  </div>
                  <h3 className="text-sm font-semibold">{g.title}</h3>
                  {g.description && (
                    <p className="text-xs leading-relaxed" style={{ color: "var(--text-muted)" }}>
                      {g.description}
                    </p>
                  )}
                </div>
                <button
                  onClick={async () => {
                    await api.deleteGoal(g.id);
                    await refreshProductivity();
                    pushToast("Deleted goal", "info");
                  }}
                  className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
                  style={{ color: "var(--text-muted)" }}
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>

              {/* Progress Bar */}
              <div className="space-y-1.5">
                <div
                  className="h-2 rounded-full overflow-hidden"
                  style={{ backgroundColor: "var(--bg-hover)" }}
                >
                  <motion.div
                    className="h-full rounded-full"
                    initial={false}
                    animate={{ width: `${Math.min(100, Math.max(2, g.progress_pct))}%` }}
                    transition={springs.panel}
                    style={{ backgroundColor: g.color }}
                  />
                </div>
                <div className="flex items-center justify-between text-[11px] font-mono" style={{ color: "var(--text-muted)" }}>
                  <span>
                    Key Result: {g.current_value} / {g.target_value} {g.unit}
                  </span>
                  <span>
                    {g.completed_task_count}/{g.linked_task_count} linked tasks
                  </span>
                </div>
              </div>

              {/* Interactive Key Result Slider */}
              <div className="flex items-center gap-2">
                <input
                  type="range"
                  min={0}
                  max={g.target_value || 100}
                  step={Math.max(1, Math.round((g.target_value || 100) / 50))}
                  value={g.current_value}
                  onChange={async (e) => {
                    await api.updateGoal({ id: g.id, current_value: Number(e.target.value) });
                    await refreshProductivity();
                  }}
                  className="flex-1 accent-indigo-500 cursor-pointer"
                />
              </div>

              {/* Linked Tasks */}
              {linked.length > 0 && (
                <div
                  className="pt-2 border-t space-y-1"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  {linked.map((t) => (
                    <button
                      key={t.id}
                      onClick={() => setSelectedTaskId(t.id)}
                      className="w-full flex items-center gap-2 px-2 py-1 rounded-lg text-xs text-left hover:bg-white/5 cursor-pointer"
                    >
                      <CheckCircle2
                        className="w-3.5 h-3.5 shrink-0"
                        style={{ color: t.status === "done" ? "#10B981" : "var(--text-muted)" }}
                      />
                      <span className={`truncate flex-1 ${t.status === "done" ? "line-through opacity-55" : ""}`}>
                        {t.title}
                      </span>
                      <span className="text-[10px] font-mono opacity-50">{t.horizon}</span>
                    </button>
                  ))}
                </div>
              )}
            </MagicCard>
          );
        })}
      </div>
    </div>
  );
};

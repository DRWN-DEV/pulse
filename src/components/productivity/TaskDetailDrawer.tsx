import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Brain,
  CalendarClock,
  Check,
  Clock,
  ExternalLink,
  FilePenLine,
  Globe,
  Hash,
  Layers,
  LocateFixed,
  Play,
  Plus,
  Repeat,
  Target,
  Trash2,
  X,
} from "lucide-react";
import { formatTimeHHMM } from "../../lib/dates";
import { backdropVariants, drawerVariants } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { Horizon, TaskStatus } from "../../types";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";

export const TaskDetailDrawer: React.FC = () => {
  const {
    selectedTaskId,
    setSelectedTaskId,
    tasks,
    goals,
    socialAccounts,
    updateTask,
    deleteTask,
    refreshProductivity,
    startFocusTimer,
    pinpointTask,
    snoozeTask,
    launchAiPrompt,
    openSocialSplitView,
    handoffToStoryboard,
    handoffToCaptionDraft,
  } = usePulse();

  const task = tasks.find((t) => t.id === selectedTaskId) ?? null;

  const [title, setTitle] = useState("");
  const [notesMd, setNotesMd] = useState("");
  const [newSubtask, setNewSubtask] = useState("");
  const [newTag, setNewTag] = useState("");

  useEffect(() => {
    if (task) {
      setTitle(task.title);
      setNotesMd(task.notes_md);
    }
  }, [task?.id]);

  const commitTitle = () => {
    if (task && title.trim() && title.trim() !== task.title) {
      void updateTask({ id: task.id, title: title.trim() });
    }
  };

  const commitNotes = () => {
    if (task && notesMd !== task.notes_md) {
      void updateTask({ id: task.id, notes_md: notesMd });
    }
  };

  const handleAddSubtask = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!task || !newSubtask.trim()) return;
    await api.addSubtask(task.id, newSubtask.trim());
    setNewSubtask("");
    await refreshProductivity();
  };

  const handleAddTag = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!task) return;
    const cleaned = newTag.trim().replace(/^#/, "").toLowerCase();
    if (!cleaned) return;
    const names = Array.from(new Set([...task.tags.map((t) => t.name), cleaned]));
    await updateTask({ id: task.id, tag_names: names });
    setNewTag("");
  };

  const removeTag = async (name: string) => {
    if (!task) return;
    const names = task.tags.map((t) => t.name).filter((n) => n !== name);
    await updateTask({ id: task.id, tag_names: names });
  };

  return (
    <AnimatePresence>
      {task && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-40 flex justify-end"
          style={{ backgroundColor: "rgba(0,0,0,0.44)", backdropFilter: "blur(4px)" }}
          onClick={() => setSelectedTaskId(null)}
        >
          <motion.div
            variants={drawerVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="w-[min(680px,94vw)] h-full border-l flex flex-col"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
        {/* Header */}
        <div
          className="px-4 py-3 border-b flex items-center justify-between gap-2"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-1.5 flex-wrap">
            <button
              onClick={() => {
                startFocusTimer({ taskId: task.id });
                setSelectedTaskId(null);
              }}
              className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-xs font-medium text-white cursor-pointer"
              style={{ backgroundColor: "var(--accent)" }}
            >
              <Play className="w-3 h-3" />
              Focus
            </button>
            {(task.scheduled_date || task.due_date) && (
              <button
                onClick={() => {
                  setSelectedTaskId(null);
                  pinpointTask(task, { view: "month" });
                }}
                className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/10"
                style={{ borderColor: "var(--border-subtle)", color: "#22D3EE" }}
                title="Teleport to this exact date on Calendar & spotlight it"
              >
                <LocateFixed className="w-3 h-3" />
                Calendar
              </button>
            )}
            <button
              onClick={() => {
                const eff = task.scheduled_date || task.due_date || "unscheduled";
                const tm = formatTimeHHMM(task.time_block_start);
                setSelectedTaskId(null);
                launchAiPrompt(
                  `Help me plan, break down, or reschedule my task "${task.title}" (id: ${task.id}, date: ${eff}${tm ? `, time: ${tm}` : ""}).`
                );
              }}
              className="flex items-center gap-1 px-2 py-1 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-white/10"
              style={{ borderColor: "var(--border-subtle)", color: "var(--accent-hover)" }}
              title="Open this task in Local GPU AI Studio"
            >
              <Brain className="w-3 h-3" />
              Ask AI
            </button>
            {task.actual_mins > 0 && (
              <span className="font-mono text-[11px]" style={{ color: "var(--text-muted)" }}>
                {task.actual_mins}m
              </span>
            )}
          </div>
          <div className="flex items-center gap-1 shrink-0">
            <button
              onClick={() => void deleteTask(task)}
              className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
              title="Delete task"
            >
              <Trash2 className="w-4 h-4" />
            </button>
            <button
              onClick={() => setSelectedTaskId(null)}
              className="p-1.5 rounded-lg hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-muted)" }}
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        {/* 1-Click Quick Snooze / Reschedule Bar */}
        <div
          className="px-4 py-2 border-b flex items-center gap-1.5 flex-wrap"
          style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-rail)" }}
        >
          <span
            className="text-[10px] font-semibold uppercase tracking-wider flex items-center gap-1 mr-1"
            style={{ color: "var(--text-muted)" }}
          >
            <CalendarClock className="w-3 h-3" /> Quick Move:
          </span>
          {(
            [
              { id: "today", label: "Today" },
              { id: "tomorrow", label: "Tomorrow" },
              { id: "plus1h", label: "+1 Hour" },
              { id: "next_week", label: "Next Week" },
            ] as const
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => void snoozeTask(task, opt.id)}
              className="px-2 py-0.5 rounded-lg border text-[10.5px] font-mono cursor-pointer hover:bg-white/10 transition-colors"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-secondary)",
              }}
            >
              {opt.label}
            </button>
          ))}
        </div>

        {/* Cross-Chamber Flow Strip (Plan -> Studio / Social) */}
        <div
          className="px-4 py-1.5 border-b flex items-center gap-1.5 flex-wrap"
          style={{ borderColor: "var(--border-subtle)", backgroundColor: "var(--bg-canvas)" }}
        >
          <span
            className="text-[10px] font-semibold uppercase tracking-wider mr-1"
            style={{ color: "var(--text-muted)" }}
          >
            Flow To:
          </span>
          <button
            type="button"
            onClick={() => {
              setSelectedTaskId(null);
              void handoffToStoryboard({
                title: task.title,
                body: task.notes_md || `Planned task (${task.horizon})`,
                cardType: "script",
                dataJson: {
                  visual: task.notes_md || task.title,
                  dialogue: "",
                  status: "idea",
                },
              });
            }}
            className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer hover:bg-cyan-500/15 hover:text-cyan-300 transition-colors"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
            title="Send this task onto your active Storyboard canvas"
          >
            <Layers className="w-3 h-3 text-cyan-400" />
            Storyboard
          </button>
          <button
            type="button"
            onClick={() => {
              const linkedAcc = task.social_account_id
                ? socialAccounts.find((a) => a.id === task.social_account_id)
                : null;
              setSelectedTaskId(null);
              void handoffToCaptionDraft({
                title: task.title,
                platform: linkedAcc?.platform || "tiktok",
                socialAccountId: task.social_account_id,
                hook: task.title,
                caption: task.notes_md,
                hashtags: task.tags.length > 0 ? task.tags.map((t) => `#${t.name}`) : ["#creator"],
              });
            }}
            className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer hover:bg-pink-500/15 hover:text-pink-300 transition-colors"
            style={{
              backgroundColor: "var(--bg-surface)",
              borderColor: "var(--border-subtle)",
              color: "var(--text-secondary)",
            }}
            title="Turn this task into a Caption Vault post draft"
          >
            <FilePenLine className="w-3 h-3 text-pink-400" />
            Caption Draft
          </button>
          {task.social_account_id && (
            <button
              type="button"
              onClick={() => {
                setSelectedTaskId(null);
                void openSocialSplitView({
                  accountId: task.social_account_id,
                  splitMode: "tasks",
                });
              }}
              className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer hover:bg-emerald-500/15 hover:text-emerald-300 transition-colors"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "rgba(16,185,129,0.35)",
                color: "#34D399",
              }}
              title="Open the linked Social Space beside your Tasks Split-View"
            >
              <ExternalLink className="w-3 h-3" />
              Open Social Split-View
            </button>
          )}
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-5 space-y-5">
          <div className="space-y-1">
            <span
              className="text-[10px] font-semibold uppercase tracking-wider px-1"
              style={{ color: "var(--text-muted)" }}
            >
              Task Title
            </span>
            <AutoGrowTextarea
              value={title}
              minRows={1}
              maxHeight={200}
              submitOnEnter
              onChange={(e) => setTitle(e.target.value)}
              onBlur={commitTitle}
              onEnterSubmit={commitTitle}
              placeholder="Task title..."
              className="w-full text-[17px] leading-snug font-semibold rounded-xl border px-3 py-2.5 outline-none transition-colors focus:border-[var(--accent-border)]"
              style={{
                color: "var(--text-primary)",
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
              }}
            />
          </div>

          {/* Properties Grid */}
          <div className="grid grid-cols-2 gap-2.5 text-xs">
            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Horizon
              </span>
              <select
                value={task.horizon}
                onChange={(e) => void updateTask({ id: task.id, horizon: e.target.value as Horizon })}
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <option value="inbox">Inbox</option>
                <option value="today">Today</option>
                <option value="week">This Week</option>
                <option value="month">This Month</option>
                <option value="backlog">Backlog</option>
              </select>
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Status
              </span>
              <select
                value={task.status}
                onChange={(e) => void updateTask({ id: task.id, status: e.target.value as TaskStatus })}
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <option value="inbox">Inbox</option>
                <option value="todo">To Do</option>
                <option value="in_progress">In Progress</option>
                <option value="done">Done</option>
              </select>
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Priority
              </span>
              <select
                value={task.priority}
                onChange={(e) => void updateTask({ id: task.id, priority: Number(e.target.value) })}
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <option value={0}>None</option>
                <option value={1}>P3 Low</option>
                <option value={2}>P2 Medium</option>
                <option value={3}>P1 High</option>
              </select>
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Effort (mins)
              </span>
              <input
                type="number"
                min={0}
                step={5}
                value={task.effort_mins ?? ""}
                onChange={(e) =>
                  void updateTask({
                    id: task.id,
                    effort_mins: e.target.value ? Number(e.target.value) : null,
                  })
                }
                placeholder="e.g. 30"
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none font-mono"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Due Date
              </span>
              <input
                type="date"
                value={task.due_date ?? ""}
                onChange={(e) =>
                  void updateTask({ id: task.id, due_date: e.target.value || null })
                }
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none font-mono"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
                Scheduled Date
              </span>
              <input
                type="date"
                value={task.scheduled_date ?? ""}
                onChange={(e) =>
                  void updateTask({ id: task.id, scheduled_date: e.target.value || null })
                }
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none font-mono"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                <Clock className="w-3 h-3" /> Block Start
              </span>
              <input
                type="time"
                value={formatTimeHHMM(task.time_block_start)}
                onChange={(e) =>
                  void updateTask({ id: task.id, time_block_start: e.target.value || null })
                }
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none font-mono"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                <Clock className="w-3 h-3" /> Block End
              </span>
              <input
                type="time"
                value={formatTimeHHMM(task.time_block_end)}
                onChange={(e) =>
                  void updateTask({ id: task.id, time_block_end: e.target.value || null })
                }
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none font-mono"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                <Repeat className="w-3 h-3" /> Recurrence
              </span>
              <select
                value={task.recurrence_rule ?? ""}
                onChange={(e) =>
                  void updateTask({ id: task.id, recurrence_rule: e.target.value || null })
                }
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <option value="">One-time</option>
                <option value="daily">Daily</option>
                <option value="weekdays">Weekdays</option>
                <option value="weekly">Weekly</option>
                <option value="monthly">Monthly</option>
              </select>
            </label>

            <label className="space-y-1">
              <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
                <Target className="w-3 h-3" /> Linked OKR
              </span>
              <select
                value={task.goal_id ?? ""}
                onChange={(e) =>
                  void updateTask({ id: task.id, goal_id: e.target.value || null })
                }
                className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              >
                <option value="">None</option>
                {goals.map((g) => (
                  <option key={g.id} value={g.id}>
                    {g.title}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <label className="block space-y-1 text-xs">
            <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
              <Globe className="w-3 h-3" /> Linked Social Space
            </span>
            <select
              value={task.social_account_id ?? ""}
              onChange={(e) =>
                void updateTask({ id: task.id, social_account_id: e.target.value || null })
              }
              className="w-full rounded-lg border px-2.5 py-1.5 outline-none"
              style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
            >
              <option value="">None</option>
              {socialAccounts.map((a) => (
                <option key={a.id} value={a.id}>
                  {a.name}
                </option>
              ))}
            </select>
          </label>

          {/* Tags */}
          <div className="space-y-1.5">
            <span className="text-[10.5px] uppercase tracking-wider flex items-center gap-1" style={{ color: "var(--text-muted)" }}>
              <Hash className="w-3 h-3" /> Tags
            </span>
            <div className="flex flex-wrap gap-1.5">
              {task.tags.map((tg) => (
                <span
                  key={tg.id}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-md text-xs"
                  style={{ backgroundColor: `${tg.color}24`, color: tg.color }}
                >
                  #{tg.name}
                  <button
                    onClick={() => void removeTag(tg.name)}
                    className="hover:opacity-70 cursor-pointer"
                  >
                    <X className="w-3 h-3" />
                  </button>
                </span>
              ))}
              <form onSubmit={handleAddTag} className="inline-flex">
                <input
                  value={newTag}
                  onChange={(e) => setNewTag(e.target.value)}
                  placeholder="+ add tag"
                  className="w-28 focus:w-44 transition-all px-2.5 py-1 rounded-lg border text-xs outline-none bg-transparent focus:border-[var(--accent-border)]"
                  style={{ borderColor: "var(--border-subtle)" }}
                />
              </form>
            </div>
          </div>

          {/* Subtasks */}
          <div className="space-y-2">
            <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
              Subtasks ({task.subtasks.filter((s) => s.is_done).length}/{task.subtasks.length})
            </span>
            <div className="space-y-1">
              {task.subtasks.map((st) => (
                <div
                  key={st.id}
                  className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg border text-xs"
                  style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
                >
                  <button
                    onClick={async () => {
                      await api.toggleSubtask(st.id, !st.is_done);
                      await refreshProductivity();
                    }}
                    className="w-4 h-4 rounded border flex items-center justify-center shrink-0 cursor-pointer"
                    style={{
                      backgroundColor: st.is_done ? "#10B981" : "transparent",
                      borderColor: st.is_done ? "#10B981" : "var(--border-strong)",
                    }}
                  >
                    {st.is_done && <Check className="w-2.5 h-2.5 text-white" strokeWidth={3} />}
                  </button>
                  <span className={`flex-1 ${st.is_done ? "line-through opacity-50" : ""}`}>
                    {st.title}
                  </span>
                  <button
                    onClick={async () => {
                      await api.deleteSubtask(st.id);
                      await refreshProductivity();
                    }}
                    className="opacity-50 hover:opacity-100 hover:text-rose-400 cursor-pointer"
                  >
                    <X className="w-3.5 h-3.5" />
                  </button>
                </div>
              ))}
            </div>
            <form onSubmit={handleAddSubtask} className="flex items-center gap-2">
              <input
                value={newSubtask}
                onChange={(e) => setNewSubtask(e.target.value)}
                placeholder="Add subtask..."
                className="flex-1 rounded-xl border px-3 py-2 text-[13px] outline-none focus:border-[var(--accent-border)]"
                style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
              />
              <button
                type="submit"
                className="p-2 rounded-xl border cursor-pointer hover:bg-white/5"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                <Plus className="w-4 h-4" />
              </button>
            </form>
          </div>

          {/* Rich Markdown Notes */}
          <div className="space-y-1.5">
            <span className="text-[10.5px] uppercase tracking-wider" style={{ color: "var(--text-muted)" }}>
              Markdown Notes
            </span>
            <textarea
              value={notesMd}
              onChange={(e) => setNotesMd(e.target.value)}
              onBlur={commitNotes}
              rows={10}
              placeholder="Write specs, post hooks, links, or checklists in Markdown..."
              className="w-full min-h-[220px] rounded-xl border p-3.5 text-[13px] font-mono leading-relaxed outline-none resize-y focus:border-[var(--accent-border)]"
              style={{
                backgroundColor: "var(--bg-surface)",
                borderColor: "var(--border-subtle)",
                color: "var(--text-primary)",
              }}
            />
          </div>
        </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

import React, { useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Calendar,
  CalendarClock,
  Check,
  Clock,
  ListChecks,
  LocateFixed,
  Play,
  Repeat,
  Trash2,
} from "lucide-react";
import { formatDuration, formatShortDate, formatTimeHHMM, isOverdue, priorityMeta } from "../../lib/dates";
import { springs } from "../../lib/motion";
import { usePulse } from "../../store/PulseContext";
import type { Task } from "../../types";

interface TaskRowProps {
  task: Task;
  compact?: boolean;
  extraActions?: React.ReactNode;
}

export const TaskRow: React.FC<TaskRowProps> = ({ task, compact, extraActions }) => {
  const {
    toggleTaskDone,
    deleteTask,
    setSelectedTaskId,
    startFocusTimer,
    activeFocusTaskId,
    pinpointedTaskId,
    pinpointTask,
    snoozeTask,
    section,
  } = usePulse();
  const [snoozeOpen, setSnoozeOpen] = useState(false);
  const done = task.status === "done";
  const effectiveDate = task.scheduled_date || task.due_date;
  const overdue = isOverdue(task.due_date, task.status);
  const startHHMM = formatTimeHHMM(task.time_block_start);
  const endHHMM = formatTimeHHMM(task.time_block_end);
  const pMeta = priorityMeta(task.priority);
  const doneSubs = task.subtasks.filter((s) => s.is_done).length;
  const isFocusing = activeFocusTaskId === task.id;
  const isPinpointed = pinpointedTaskId === task.id;

  return (
    <motion.div
      data-task-id={task.id}
      layout="position"
      initial={{ opacity: 0, y: 6 }}
      animate={{ opacity: done ? 0.58 : 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.97, transition: { duration: 0.14 } }}
      transition={springs.layout}
      onClick={() => setSelectedTaskId(task.id)}
      onMouseLeave={() => setSnoozeOpen(false)}
      className={`group relative flex items-start gap-3 rounded-xl border surface-card cursor-pointer ${
        compact ? "px-2.5 py-2" : "px-3.5 py-2.5"
      } ${isPinpointed ? "pulse-pinpoint-ring" : ""}`}
      style={{
        backgroundColor: isFocusing ? "var(--accent-soft)" : "var(--bg-surface)",
        borderColor: isFocusing ? "var(--accent-border)" : "var(--border-subtle)",
      }}
    >
      {/* Tactile Spring Checkbox */}
      <motion.button
        whileHover={{ scale: 1.12 }}
        whileTap={{ scale: 0.85 }}
        transition={springs.snappy}
        onClick={(e) => {
          e.stopPropagation();
          void toggleTaskDone(task);
        }}
        className="mt-0.5 w-4 h-4 rounded-full border flex items-center justify-center shrink-0 transition-colors cursor-pointer"
        style={{
          backgroundColor: done ? "#10B981" : "transparent",
          borderColor: done
            ? "#10B981"
            : task.priority === 3
              ? "#F43F5E"
              : task.priority === 2
                ? "#F59E0B"
                : "var(--border-strong)",
        }}
        title={done ? "Mark incomplete" : "Complete task"}
      >
        <AnimatePresence initial={false}>
          {done && (
            <motion.span
              key="check"
              initial={{ scale: 0, rotate: -25 }}
              animate={{ scale: 1, rotate: 0 }}
              exit={{ scale: 0 }}
              transition={springs.snappy}
              className="flex items-center justify-center"
            >
              <Check className="w-2.5 h-2.5 text-white" strokeWidth={3} />
            </motion.span>
          )}
        </AnimatePresence>
      </motion.button>

      {/* Main Content */}
      <div className="flex-1 min-w-0">
        <div className="flex items-start gap-2">
          <span
            className={`text-[13px] font-medium leading-snug line-clamp-2 break-words flex-1 ${done ? "line-through" : ""}`}
            style={{ color: "var(--text-primary)" }}
            title={task.title}
          >
            {task.title}
          </span>
          {task.priority > 0 && !compact && (
            <span
              className="text-[10px] font-mono px-1.5 py-0.2 rounded shrink-0"
              style={{ color: pMeta.color, backgroundColor: pMeta.bg }}
            >
              {pMeta.label}
            </span>
          )}
        </div>

        {/* Metadata row */}
        <div className="flex flex-wrap items-center gap-2 mt-1 text-[11px]" style={{ color: "var(--text-muted)" }}>
          {startHHMM && (
            <span className="flex items-center gap-1 font-mono text-[10.5px] text-cyan-400">
              <Clock className="w-3 h-3" />
              {startHHMM}
              {endHHMM ? `–${endHHMM}` : ""}
            </span>
          )}
          {effectiveDate && (
            <span
              className="flex items-center gap-1 font-mono text-[10.5px]"
              style={{ color: overdue ? "#FB7185" : "var(--text-muted)" }}
            >
              <Calendar className="w-3 h-3" />
              {formatShortDate(effectiveDate)}
            </span>
          )}
          {task.effort_mins && (
            <span className="font-mono text-[10.5px] opacity-80">
              {formatDuration(task.effort_mins)}
            </span>
          )}
          {task.recurrence_rule && (
            <span className="flex items-center gap-0.5 text-emerald-400 text-[10.5px]">
              <Repeat className="w-3 h-3" />
              {task.recurrence_rule}
            </span>
          )}
          {task.subtasks.length > 0 && (
            <span className="flex items-center gap-1 font-mono text-[10.5px]">
              <ListChecks className="w-3 h-3" />
              {doneSubs}/{task.subtasks.length}
            </span>
          )}
          {!compact &&
            task.tags.map((tg) => (
              <span
                key={tg.id}
                className="px-1.5 py-0.2 rounded text-[10px] font-medium"
                style={{
                  backgroundColor: `${tg.color}22`,
                  color: tg.color,
                }}
              >
                #{tg.name}
              </span>
            ))}
        </div>
      </div>

      {/* Hover Quick Actions */}
      <div
        className={`flex items-center gap-0.5 transition-opacity shrink-0 ${
          snoozeOpen ? "opacity-100" : "opacity-0 group-hover:opacity-100"
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        {extraActions}
        {effectiveDate && section !== "month" && (
          <button
            onClick={() => pinpointTask(task, { view: "month" })}
            className="p-1.5 rounded-lg hover:bg-white/10 transition-colors cursor-pointer"
            style={{ color: "#22D3EE" }}
            title={`Pinpoint on Calendar (${effectiveDate})`}
          >
            <LocateFixed className="w-3.5 h-3.5" />
          </button>
        )}
        {!done && (
          <div className="relative">
            <button
              onClick={() => setSnoozeOpen((v) => !v)}
              className="p-1.5 rounded-lg hover:bg-white/10 transition-colors cursor-pointer"
              style={{ color: "var(--text-secondary)" }}
              title="Quick Snooze / Reschedule"
            >
              <CalendarClock className="w-3.5 h-3.5" />
            </button>
            {snoozeOpen && (
              <div
                className="absolute right-0 top-7 z-30 flex items-center gap-1 p-1 rounded-xl border shadow-xl whitespace-nowrap"
                style={{
                  backgroundColor: "var(--bg-elevated)",
                  borderColor: "var(--border-strong)",
                }}
              >
                {(
                  [
                    { id: "plus1h", label: "+1h" },
                    { id: "today", label: "Today" },
                    { id: "tomorrow", label: "Tmrw" },
                    { id: "next_week", label: "+7d" },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    onClick={() => {
                      setSnoozeOpen(false);
                      void snoozeTask(task, opt.id);
                    }}
                    className="px-2 py-1 rounded-lg font-mono text-[10px] hover:bg-white/10 cursor-pointer transition-colors"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
        {!done && (
          <button
            onClick={() => startFocusTimer({ taskId: task.id })}
            className="p-1.5 rounded-lg hover:bg-white/10 transition-colors cursor-pointer"
            style={{ color: "var(--accent-hover)" }}
            title="Start Focus Timer on this task"
          >
            <Play className="w-3.5 h-3.5" />
          </button>
        )}
        <button
          onClick={() => void deleteTask(task)}
          className="p-1.5 rounded-lg hover:bg-rose-500/15 hover:text-rose-400 transition-colors cursor-pointer"
          style={{ color: "var(--text-muted)" }}
          title="Delete task"
        >
          <Trash2 className="w-3.5 h-3.5" />
        </button>
      </div>
    </motion.div>
  );
};

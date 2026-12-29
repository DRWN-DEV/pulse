import React, { useState } from "react";
import { AnimatePresence } from "motion/react";
import { ArrowRight, Inbox, Layers, Plus } from "lucide-react";
import { addDaysISO, todayISO } from "../../lib/dates";
import { usePulse } from "../../store/PulseContext";
import { AutoGrowTextarea } from "../common/AutoGrowTextarea";
import { TaskRow } from "./TaskRow";

export const InboxView: React.FC = () => {
  const { tasks, quickCapture, updateTask, pushToast, setTriageDeckOpen } = usePulse();
  const [text, setText] = useState("");

  const inboxTasks = tasks.filter(
    (t) => (t.horizon === "inbox" || t.status === "inbox") && t.status !== "done"
  );

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!text.trim()) return;
    await quickCapture(text.trim());
    setText("");
  };

  const triage = async (taskId: string, horizon: "today" | "week" | "month" | "backlog") => {
    const today = todayISO();
    const scheduled =
      horizon === "today"
        ? today
        : horizon === "week"
          ? addDaysISO(new Date(), 1)
          : horizon === "month"
            ? addDaysISO(new Date(), 10)
            : null;
    await updateTask({
      id: taskId,
      horizon,
      status: "todo",
      scheduled_date: scheduled,
    });
    pushToast(`Moved to ${horizon}`, "success");
  };

  return (
    <div className="h-full overflow-y-auto px-8 py-7 max-w-4xl mx-auto space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-xl font-semibold tracking-tight flex items-center gap-2">
            <Inbox className="w-5 h-5" style={{ color: "var(--accent)" }} />
            Inbox Triage
          </h1>
          <p className="text-xs mt-1" style={{ color: "var(--text-muted)" }}>
            Frictionless brain-dump. Capture raw thoughts with natural language and route them to Today, This Week, or This Month.
          </p>
        </div>
        {inboxTasks.length > 0 && (
          <button
            onClick={() => setTriageDeckOpen(true)}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-xl border text-xs font-medium cursor-pointer hover:brightness-110 transition-all"
            style={{
              backgroundColor: "var(--accent-soft)",
              borderColor: "var(--accent-border)",
              color: "var(--accent-hover)",
            }}
            title="Clear Inbox & Overdue one card at a time with keyboard shortcuts (Shortcut: T)"
          >
            <Layers className="w-3.5 h-3.5" />
            60s Triage Deck
            <kbd className="font-mono text-[9.5px] px-1 rounded bg-white/10">T</kbd>
          </button>
        )}
      </div>

      <form
        onSubmit={handleAdd}
        className="flex items-start gap-2.5 px-4 py-3 rounded-2xl border focus-within:border-[var(--accent-border)] transition-colors"
        style={{
          backgroundColor: "var(--bg-surface)",
          borderColor: "var(--border-subtle)",
        }}
      >
        <Plus className="w-4 h-4 shrink-0 mt-1" style={{ color: "var(--accent)" }} />
        <AutoGrowTextarea
          value={text}
          minRows={1}
          maxHeight={150}
          submitOnEnter
          onChange={(e) => setText(e.target.value)}
          onEnterSubmit={() => {
            document.activeElement?.closest("form")?.requestSubmit();
          }}
          placeholder='Dump anything... e.g., "Pitch brand collab #creator !high 20m" or "Call designer fri 2pm"'
          className="flex-1 bg-transparent text-sm leading-relaxed outline-none py-0.5"
          style={{ color: "var(--text-primary)" }}
        />
        <button
          type="submit"
          disabled={!text.trim()}
          className="px-3.5 py-1.5 rounded-xl text-xs font-semibold text-white cursor-pointer disabled:opacity-40 shrink-0"
          style={{ backgroundColor: "var(--accent)" }}
        >
          Capture
        </button>
      </form>

      {inboxTasks.length === 0 ? (
        <div
          className="rounded-2xl border border-dashed p-12 text-center space-y-2"
          style={{ borderColor: "var(--border-strong)" }}
        >
          <Inbox className="w-9 h-9 mx-auto opacity-40" />
          <div className="text-sm font-medium">Inbox Zero</div>
          <p className="text-xs" style={{ color: "var(--text-muted)" }}>
            Press <kbd className="font-mono px-1.5 py-0.5 rounded bg-white/10">Ctrl+Shift+Space</kbd> anywhere on Windows to capture straight here.
          </p>
        </div>
      ) : (
        <div className="space-y-2">
          <AnimatePresence mode="popLayout" initial={false}>
            {inboxTasks.map((t) => (
              <TaskRow
                key={t.id}
                task={t}
                extraActions={
                  <div className="flex items-center gap-1 mr-1">
                    {(["today", "week", "month"] as const).map((h) => (
                      <button
                        key={h}
                        onClick={() => void triage(t.id, h)}
                        className="flex items-center gap-0.5 px-2 py-1 rounded-md text-[10.5px] font-medium border cursor-pointer hover:bg-white/10"
                        style={{
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-secondary)",
                        }}
                        title={`Move to ${h}`}
                      >
                        <ArrowRight className="w-2.5 h-2.5" />
                        {h}
                      </button>
                    ))}
                  </div>
                }
              />
            ))}
          </AnimatePresence>
        </div>
      )}
    </div>
  );
};

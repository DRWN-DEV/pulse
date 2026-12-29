import React, { useEffect, useRef, useState } from "react";
import { motion } from "motion/react";
import {
  Camera,
  Check,
  Cpu,
  Layers,
  ListPlus,
  Play,
  Sparkles,
  Workflow,
  X,
  Zap,
} from "lucide-react";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import type { Automation, McpMacro, ParsedQuickCapture, Storyboard } from "../../types";

export const QuickCaptureWindow: React.FC = () => {
  const [mode, setMode] = useState<"task" | "storyboard" | "automations" | "mcp">("task");
  const [text, setText] = useState("");
  const [parsed, setParsed] = useState<ParsedQuickCapture | null>(null);
  const [boards, setBoards] = useState<Storyboard[]>([]);
  const [boardId, setBoardId] = useState("");
  const [macros, setMacros] = useState<McpMacro[]>([]);
  const [automations, setAutomations] = useState<Automation[]>([]);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    void Promise.all([api.listStoryboards(), api.listMcpMacros(), api.listAutomations()]).then(
      ([b, m, a]) => {
        setBoards(b);
        if (b[0]) setBoardId(b[0].id);
        setMacros(m);
        setAutomations(a);
      }
    );
    inputRef.current?.focus();

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        void api.hideQuickCaptureBar();
      } else if (e.key === "Tab" && !e.shiftKey) {
        e.preventDefault();
        setMode((m) =>
          m === "task"
            ? "storyboard"
            : m === "storyboard"
              ? "automations"
              : m === "automations"
                ? "mcp"
                : "task"
        );
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (mode !== "task" || !text.trim()) {
      setParsed(null);
      return;
    }
    const t = window.setTimeout(() => {
      void api.quickCaptureParse(text.trim()).then(setParsed).catch(() => {});
    }, 60);
    return () => window.clearTimeout(t);
  }, [text, mode]);

  const finishWithToast = (msg: string) => {
    setFeedback(msg);
    setText("");
    void api.emitMainRefresh();
    window.setTimeout(() => {
      setFeedback(null);
      void api.hideQuickCaptureBar();
    }, 850);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    try {
      if (mode === "task" && text.trim()) {
        const created = await api.quickCaptureCreate(text.trim());
        finishWithToast(`Captured "${created.title}" → @${created.horizon}`);
      } else if (mode === "storyboard" && text.trim()) {
        await api.createStoryboardCard({
          board_id: boardId || boards[0]?.id || "",
          card_type: "script",
          title: text.trim(),
          data_json: { scene: "QC", shot_type: "Quick Idea", visual: text.trim(), dialogue: "", status: "idea" },
        });
        finishWithToast(`Dropped card onto Storyboard!`);
      } else if (mode === "automations") {
        const q = text.trim().toLowerCase();
        const match =
          automations.find((a) => a.name.toLowerCase().includes(q)) ?? automations[0];
        if (match) {
          const run = await api.runAutomation(match.id, {
            source: "float_bar",
            content: text.trim(),
            title: text.trim(),
          });
          finishWithToast(`Ran "${match.name}" (${run.status} · ${run.duration_ms}ms)`);
        }
      } else if (mode === "mcp" && text.trim()) {
        const res = await api.aiChat(
          [{ role: "user", content: text.trim(), timestamp: new Date().toISOString() }],
          true
        );
        setFeedback(res.content.slice(0, 140));
        void api.emitMainRefresh();
      }
    } catch (err) {
      setFeedback(`Error: ${String(err)}`);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="h-screen w-screen p-2 flex flex-col justify-center"
      style={{ backgroundColor: "var(--bg-canvas)" }}
    >
      <motion.div
        initial={{ opacity: 0, scale: 0.96, y: -6 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={springs.modal}
        className="w-full h-full rounded-2xl border flex flex-col overflow-hidden aurora-rim"
        style={{
          backgroundColor: "var(--bg-elevated)",
          borderColor: "var(--accent-border)",
          boxShadow: "0 16px 48px rgba(0,0,0,0.65)",
        }}
      >
        {/* Top Draggable Mode Switcher */}
        <div
          onMouseDown={(e) => {
            if ((e.target as HTMLElement).closest("button,select")) return;
            if (e.buttons === 1) void api.startDraggingNamedWindow("quick-capture");
          }}
          className="px-3 py-2 border-b flex items-center justify-between gap-2 cursor-move select-none"
          style={{ backgroundColor: "var(--bg-rail)", borderColor: "var(--border-subtle)" }}
        >
          <div className="flex items-center gap-1.5">
            <span
              className="w-5 h-5 rounded-md flex items-center justify-center text-white"
              style={{ background: "linear-gradient(135deg, var(--accent), #EC4899)" }}
            >
              <Zap className="w-3 h-3" />
            </span>
            {(
              [
                { id: "task", label: "Task", icon: <ListPlus className="w-3 h-3" /> },
                { id: "storyboard", label: "Storyboard", icon: <Layers className="w-3 h-3" /> },
                { id: "automations", label: "Automations", icon: <Workflow className="w-3 h-3" /> },
                { id: "mcp", label: "MCP / Macro", icon: <Cpu className="w-3 h-3" /> },
              ] as const
            ).map((m) => {
              const active = mode === m.id;
              return (
                <button
                  key={m.id}
                  onClick={() => {
                    setMode(m.id);
                    inputRef.current?.focus();
                  }}
                  className="relative flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-medium cursor-pointer transition-colors"
                  style={{
                    color: active ? "var(--accent-hover)" : "var(--text-muted)",
                  }}
                >
                  {active && (
                    <motion.span
                      layoutId="qc-mode-pill"
                      transition={springs.pill}
                      className="absolute inset-0 rounded-lg"
                      style={{ backgroundColor: "var(--accent-soft)" }}
                    />
                  )}
                  <span className="relative z-10 flex items-center gap-1">
                    {m.icon}
                    {m.label}
                  </span>
                </button>
              );
            })}
          </div>

          <div className="flex items-center gap-1.5">
            <kbd className="font-mono text-[9.5px] px-1.5 py-0.5 rounded bg-white/5 opacity-60">
              TAB switch
            </kbd>
            <button
              onClick={() => void api.hideQuickCaptureBar()}
              className="p-1 rounded hover:bg-white/10 cursor-pointer opacity-60 hover:opacity-100"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Input Form */}
        <form onSubmit={handleSubmit} className="px-3.5 py-3 flex items-center gap-2.5">
          <Sparkles className="w-4 h-4 shrink-0" style={{ color: "var(--accent)" }} />
          <input
            ref={inputRef}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder={
              mode === "task"
                ? 'Quick task: "Post reel tomorrow 6pm #content !high every week"'
                : mode === "storyboard"
                  ? "Type a shot idea or click Paste Screenshot →"
                  : mode === "automations"
                    ? "Filter & press Enter to trigger an Automation, or click one below..."
                    : 'Run /plan, /stats, /add ... or click a Macro below'
            }
            className="flex-1 bg-transparent text-sm outline-none"
            style={{ color: "var(--text-primary)" }}
          />
          {mode === "storyboard" && (
            <button
              type="button"
              disabled={busy}
              onClick={async () => {
                setBusy(true);
                try {
                  await api.ingestClipboardImageToBoard(boardId || boards[0]?.id, "Quick Screenshot");
                  finishWithToast("Pasted clipboard screenshot straight onto Storyboard!");
                } catch (err) {
                  setFeedback(String(err));
                } finally {
                  setBusy(false);
                }
              }}
              className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg border text-[11px] font-medium cursor-pointer hover:bg-cyan-500/15 text-cyan-400 shrink-0"
              style={{ borderColor: "rgba(34,211,238,0.35)" }}
            >
              <Camera className="w-3.5 h-3.5" />
              Paste Screenshot
            </button>
          )}
          <button
            type="submit"
            disabled={busy || !text.trim()}
            className="px-3 py-1.5 rounded-lg text-xs font-semibold text-white cursor-pointer disabled:opacity-40 shrink-0"
            style={{ backgroundColor: "var(--accent)" }}
          >
            {busy ? "..." : "Send ↵"}
          </button>
        </form>

        {/* Bottom Contextual Strip */}
        <div
          className="px-3.5 py-2 border-t flex items-center gap-2 text-[11px] overflow-x-auto mt-auto"
          style={{ backgroundColor: "var(--bg-surface)", borderColor: "var(--border-subtle)" }}
        >
          {feedback ? (
            <span className="flex items-center gap-1.5 text-emerald-400 font-medium truncate">
              <Check className="w-3.5 h-3.5 shrink-0" />
              {feedback}
            </span>
          ) : mode === "task" && parsed ? (
            <div className="flex items-center gap-1.5 font-mono text-[10px]">
              <span className="text-indigo-300">@{parsed.horizon}</span>
              {parsed.due_date && <span className="text-cyan-300">{parsed.due_date}</span>}
              {parsed.time_block_start && <span className="text-amber-300">{parsed.time_block_start}</span>}
              {parsed.priority > 0 && <span className="text-rose-400">P{4 - parsed.priority}</span>}
              {parsed.recurrence_rule && <span className="text-emerald-400">↻{parsed.recurrence_rule}</span>}
              {parsed.tags.map((tg) => (
                <span key={tg} className="opacity-75">#{tg}</span>
              ))}
            </div>
          ) : mode === "storyboard" ? (
            <div className="flex items-center gap-2 w-full">
              <span className="opacity-60">Target Board:</span>
              <select
                value={boardId}
                onChange={(e) => setBoardId(e.target.value)}
                className="rounded border px-2 py-0.5 text-[11px] bg-transparent outline-none"
                style={{ borderColor: "var(--border-subtle)" }}
              >
                {boards.map((b) => (
                  <option key={b.id} value={b.id} className="bg-zinc-900">
                    {b.name}
                  </option>
                ))}
              </select>
            </div>
          ) : mode === "automations" ? (
            <div className="flex items-center gap-1.5">
              {automations
                .filter((a) => !text.trim() || a.name.toLowerCase().includes(text.trim().toLowerCase()))
                .slice(0, 6)
                .map((a) => (
                  <button
                    key={a.id}
                    onClick={async () => {
                      setBusy(true);
                      try {
                        const run = await api.runAutomation(a.id, {
                          source: "float_bar",
                          content: text.trim(),
                          title: text.trim(),
                        });
                        finishWithToast(`Ran "${a.name}" (${run.status} · ${run.duration_ms}ms)`);
                      } catch (err) {
                        setFeedback(String(err));
                      } finally {
                        setBusy(false);
                      }
                    }}
                    className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10 shrink-0"
                    style={{ borderColor: "var(--border-subtle)" }}
                  >
                    <Play className="w-2.5 h-2.5 text-emerald-400" />
                    {a.name}
                  </button>
                ))}
            </div>
          ) : mode === "mcp" ? (
            <div className="flex items-center gap-1.5">
              {macros.map((m) => (
                <button
                  key={m.id}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      const res = await api.runMcpMacro(m.id);
                      finishWithToast(`Ran "${res.macro_name}" (${res.outputs.length} steps)`);
                    } catch (err) {
                      setFeedback(String(err));
                    } finally {
                      setBusy(false);
                    }
                  }}
                  className="flex items-center gap-1 px-2 py-0.5 rounded-lg border text-[10.5px] cursor-pointer hover:bg-white/10 shrink-0"
                  style={{ borderColor: "var(--border-subtle)" }}
                >
                  <Play className="w-2.5 h-2.5 text-emerald-400" />
                  {m.name}
                </button>
              ))}
            </div>
          ) : (
            <span className="opacity-50">
              Floating anywhere on Windows · Press ESC to dismiss without touching main window
            </span>
          )}
        </div>
      </motion.div>
    </div>
  );
};

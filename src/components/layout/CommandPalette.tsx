import React, { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowRight,
  Bell,
  Bot,
  Brain,
  Calendar,
  CheckCircle2,
  Clock,
  Cpu,
  Download,
  FileText,
  Globe,
  Hash,
  Layers,
  LocateFixed,
  Play,
  Plus,
  Radar,
  Repeat,
  Search,
  Shield,
  Sparkles,
  Workflow,
  Wrench,
} from "lucide-react";
import { formatShortDate, formatTimeHHMM } from "../../lib/dates";
import { backdropVariants, modalVariants } from "../../lib/motion";
import { BorderBeam } from "../fx";
import { api } from "../../lib/tauri";
import { usePulse } from "../../store/PulseContext";
import type { GlobalSearchResult, ParsedQuickCapture } from "../../types";

export const CommandPalette: React.FC = () => {
  const {
    commandPaletteOpen,
    setCommandPaletteOpen,
    quickCapture,
    tasks,
    notes,
    socialAccounts,
    mcpTools,
    automations,
    runAutomation,
    setSection,
    selectSocialAccount,
    setSelectedTaskId,
    pinpointTask,
    setRemindersRadarOpen,
    setTriageDeckOpen,
    toggleFocusShield,
    setAiDrawerOpen,
    launchAiPrompt,
    setSettingsOpen,
    setRolloverOpen,
    sleepAllSocial,
    checkForUpdates,
    openBrowserUrl,
  } = usePulse();

  const [query, setQuery] = useState("");
  const [parsed, setParsed] = useState<ParsedQuickCapture | null>(null);
  const [ftsResult, setFtsResult] = useState<GlobalSearchResult | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (commandPaletteOpen) {
      setQuery("");
      setParsed(null);
      setFtsResult(null);
      window.setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [commandPaletteOpen]);

  // Live Rust NLP preview + FTS5 search as user types
  useEffect(() => {
    if (!commandPaletteOpen) return;
    const trimmed = query.trim();
    if (!trimmed) {
      setParsed(null);
      setFtsResult(null);
      return;
    }
    const handle = window.setTimeout(async () => {
      try {
        const [p, sr] = await Promise.all([
          api.quickCaptureParse(trimmed),
          api.globalSearch(trimmed),
        ]);
        setParsed(p);
        setFtsResult(sr);
      } catch {
        // ignore
      }
    }, 80);
    return () => window.clearTimeout(handle);
  }, [query, commandPaletteOpen]);

  const matchingSocial = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return socialAccounts.slice(0, 6);
    return socialAccounts.filter(
      (a) =>
        a.name.toLowerCase().includes(q) ||
        a.platform.toLowerCase().includes(q) ||
        (a.account_label || "").toLowerCase().includes(q)
    );
  }, [query, socialAccounts]);

  const matchingTools = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return mcpTools.slice(0, 3);
    return mcpTools
      .filter(
        (t) =>
          t.name.toLowerCase().includes(q) ||
          (t.description || "").toLowerCase().includes(q) ||
          t.server_name.toLowerCase().includes(q)
      )
      .slice(0, 5);
  }, [query, mcpTools]);

  const matchingAutomations = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return automations.slice(0, 4);
    return automations
      .filter(
        (a) =>
          a.name.toLowerCase().includes(q) ||
          a.description.toLowerCase().includes(q) ||
          String(a.trigger?.type ?? "").toLowerCase().includes(q)
      )
      .slice(0, 5);
  }, [query, automations]);

  const quickActions = useMemo(() => {
    const q = query.trim().toLowerCase();
    const all = [
      {
        id: "act-guide",
        label: "Open Pulse Guide & DARWIN Prompt Playbook [F1]",
        icon: <Sparkles className="w-4 h-4 text-emerald-400" />,
        run: () => setSection("guide"),
      },
      {
        id: "act-darwin",
        label: "Open DARWIN — Unified 3D Constellations & AI Chat [D / L]",
        icon: <Brain className="w-4 h-4 text-emerald-400" />,
        run: () => setSection("darwin"),
      },
      {
        id: "act-trends",
        label: "Open Autonomous Trends Radar Dashboard [Y]",
        icon: <Sparkles className="w-4 h-4 text-cyan-400" />,
        run: () => setSection("trends"),
      },
      {
        id: "act-browser",
        label: "Open Pulse Browser (Ad-Free Rust WebView + Trend Scraper) [G]",
        icon: <Radar className="w-4 h-4 text-cyan-400" />,
        run: () => setSection("browser"),
      },
      ...(query.trim().length > 2
        ? [
            {
              id: "act-browser-open-query",
              label: `Browse / Search "${query.trim().slice(0, 48)}" in Pulse Browser`,
              icon: <Globe className="w-4 h-4 text-cyan-400" />,
              run: () => void openBrowserUrl(query.trim()),
            },
          ]
        : []),
      {
        id: "act-radar",
        label: "Open Reminders & Upcoming Schedule Radar (R)",
        icon: <Bell className="w-4 h-4 text-cyan-400" />,
        run: () => setRemindersRadarOpen(true),
      },
      {
        id: "act-triage",
        label: "Launch 60-Second Zero-Decision Triage Deck (T)",
        icon: <Layers className="w-4 h-4 text-amber-400" />,
        run: () => setTriageDeckOpen(true),
      },
      {
        id: "act-shield",
        label: "Toggle Focus Shield (lock & mute social)",
        icon: <Shield className="w-4 h-4 text-rose-400" />,
        run: () => void toggleFocusShield(),
      },
      {
        id: "act-rollover",
        label: "Run End-of-Day Daily Review & Rollover",
        icon: <Sparkles className="w-4 h-4 text-amber-400" />,
        run: () => setRolloverOpen(true),
      },
      {
        id: "act-local-ai",
        label: "Open DARWIN Models & AI Chat [L]",
        icon: <Brain className="w-4 h-4 text-cyan-400" />,
        run: () => setSection("darwin"),
      },
      {
        id: "act-automations",
        label: "Open DARWIN · Automations Studio (Workflows, Cron, Webhooks & MCP) [W]",
        icon: <Workflow className="w-4 h-4 text-emerald-400" />,
        run: () => setSection("automations"),
      },
      {
        id: "act-ai",
        label: "Open Pulse AI & MCP Command Drawer",
        icon: <Bot className="w-4 h-4 text-indigo-400" />,
        run: () => setAiDrawerOpen(true),
      },
      {
        id: "act-sleep",
        label: "Hibernate All Active Social WebViews (Free RAM)",
        icon: <Globe className="w-4 h-4 text-emerald-400" />,
        run: () => void sleepAllSocial(),
      },
      {
        id: "act-mcp",
        label: "Open DARWIN · MCP Protocol Hub & Tool Inspector [M]",
        icon: <Cpu className="w-4 h-4 text-cyan-400" />,
        run: () => setSection("mcp"),
      },
      {
        id: "act-settings",
        label: "Open Pulse Settings & API Keychain",
        icon: <Wrench className="w-4 h-4" />,
        run: () => setSettingsOpen(true),
      },
      {
        id: "act-check-updates",
        label: "Check for Signed Pulse App Updates (GitHub Releases)",
        icon: <Download className="w-4 h-4 text-emerald-400" />,
        run: () => void checkForUpdates({ silent: false, openModalIfAvailable: true }),
      },
    ];
    if (!q) return all;
    return all.filter((a) => a.label.toLowerCase().includes(q));
  }, [checkForUpdates, openBrowserUrl, query, setAiDrawerOpen, setRemindersRadarOpen, setRolloverOpen, setSection, setSettingsOpen, setTriageDeckOpen, sleepAllSocial, toggleFocusShield]);

  const handleCaptureSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault();
    if (!query.trim()) return;
    await quickCapture(query.trim());
    setCommandPaletteOpen(false);
  };

  const displayTasks = ftsResult ? ftsResult.tasks.slice(0, 5) : tasks.slice(0, 4);
  const displayNotes = ftsResult ? ftsResult.notes.slice(0, 3) : notes.slice(0, 2);

  return (
    <AnimatePresence>
      {commandPaletteOpen && (
        <motion.div
          variants={backdropVariants}
          initial="initial"
          animate="animate"
          exit="exit"
          className="fixed inset-0 z-50 flex items-start justify-center pt-[11vh] px-4"
          style={{ backgroundColor: "rgba(0, 0, 0, 0.54)", backdropFilter: "blur(8px)" }}
          onClick={() => setCommandPaletteOpen(false)}
        >
          <motion.div
            variants={modalVariants}
            initial="initial"
            animate="animate"
            exit="exit"
            className="relative w-full max-w-2xl rounded-2xl border overflow-hidden aurora-rim"
            style={{
              backgroundColor: "var(--bg-elevated)",
              borderColor: "var(--border-strong)",
              boxShadow: "var(--shadow-elevated)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <BorderBeam
              size={180}
              duration={7}
              borderWidth={1.5}
              colorFrom="#22d3ee"
              colorTo="#10b981"
            />
        {/* Natural Language Input Header */}
        <form
          onSubmit={handleCaptureSubmit}
          className="flex items-center gap-3 px-4 py-3.5 border-b"
          style={{ borderColor: "var(--border-subtle)" }}
        >
          <Search className="w-4 h-4 shrink-0" style={{ color: "var(--accent)" }} />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && query.trim()) {
                e.preventDefault();
                launchAiPrompt(query.trim());
                setCommandPaletteOpen(false);
              }
            }}
            placeholder='Search, quick-add task, or press Ctrl+Enter to ask Local AI anything...'
            className="flex-1 bg-transparent text-sm outline-none"
            style={{ color: "var(--text-primary)" }}
          />
          {query.trim() && (
            <div className="flex items-center gap-1.5 shrink-0">
              <button
                type="button"
                onClick={() => {
                  launchAiPrompt(query.trim());
                  setCommandPaletteOpen(false);
                }}
                className="flex items-center gap-1 px-2.5 py-1 rounded-lg border text-xs font-medium text-cyan-300 cursor-pointer hover:bg-cyan-500/15"
                style={{ borderColor: "rgba(34,211,238,0.4)" }}
                title="Send directly to Local GPU AI (Ctrl+Enter)"
              >
                <Brain className="w-3.5 h-3.5" />
                Ask AI
              </button>
              <button
                type="submit"
                className="flex items-center gap-1.5 px-2.5 py-1 rounded-lg text-xs font-medium text-white cursor-pointer"
                style={{ backgroundColor: "var(--accent)" }}
              >
                <Plus className="w-3.5 h-3.5" />
                Add Task
              </button>
            </div>
          )}
          <kbd
            className="text-[10px] font-mono px-1.5 py-0.5 rounded"
            style={{ backgroundColor: "var(--bg-hover)", color: "var(--text-muted)" }}
          >
            ESC
          </kbd>
        </form>

        {/* Live NLP Parse Preview Banner */}
        {parsed && query.trim().length > 0 && (
          <div
            className="px-4 py-2.5 border-b flex flex-wrap items-center gap-2 text-xs"
            style={{
              backgroundColor: "var(--accent-soft)",
              borderColor: "var(--border-subtle)",
            }}
          >
            <span className="font-semibold" style={{ color: "var(--accent-hover)" }}>
              ↵ Quick Capture:
            </span>
            <span className="font-medium" style={{ color: "var(--text-primary)" }}>
              {parsed.title}
            </span>
            <span
              className="px-1.5 py-0.5 rounded font-mono text-[10px]"
              style={{ backgroundColor: "var(--bg-surface)", color: "var(--text-secondary)" }}
            >
              @{parsed.horizon}
            </span>
            {parsed.due_date && (
              <span className="flex items-center gap-1 px-1.5 py-0.5 rounded bg-indigo-500/20 text-indigo-300 font-mono text-[10px]">
                <Calendar className="w-3 h-3" />
                {parsed.due_date}
              </span>
            )}
            {parsed.time_block_start && (
              <span className="flex items-center gap-1 px-1.5 py-0.5 rounded bg-cyan-500/20 text-cyan-300 font-mono text-[10px]">
                <Clock className="w-3 h-3" />
                {parsed.time_block_start}–{parsed.time_block_end}
              </span>
            )}
            {parsed.priority > 0 && (
              <span className="px-1.5 py-0.5 rounded bg-rose-500/20 text-rose-300 font-mono text-[10px]">
                P{4 - parsed.priority}
              </span>
            )}
            {parsed.effort_mins && (
              <span className="px-1.5 py-0.5 rounded bg-amber-500/20 text-amber-300 font-mono text-[10px]">
                {parsed.effort_mins}m
              </span>
            )}
            {parsed.recurrence_rule && (
              <span className="flex items-center gap-1 px-1.5 py-0.5 rounded bg-emerald-500/20 text-emerald-300 font-mono text-[10px]">
                <Repeat className="w-3 h-3" />
                {parsed.recurrence_rule}
              </span>
            )}
            {parsed.tags.map((tg) => (
              <span
                key={tg}
                className="flex items-center gap-0.5 px-1.5 py-0.5 rounded bg-white/10 font-mono text-[10px]"
              >
                <Hash className="w-2.5 h-2.5" />
                {tg}
              </span>
            ))}
          </div>
        )}

        {/* Search Results & Actions */}
        <div className="max-h-[56vh] overflow-y-auto p-2 space-y-3">
          {/* Tasks */}
          {displayTasks.length > 0 && (
            <div>
              <div
                className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Tasks {ftsResult ? "(FTS5 Instant Match)" : ""}
              </div>
              {displayTasks.map((t) => {
                const eff = t.scheduled_date || t.due_date;
                const hhmm = formatTimeHHMM(t.time_block_start);
                return (
                  <div
                    key={t.id}
                    className="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-lg text-xs transition-colors hover:bg-white/5"
                  >
                    <button
                      onClick={() => {
                        pinpointTask(t, { openDrawer: true });
                        setCommandPaletteOpen(false);
                      }}
                      className="flex-1 min-w-0 flex items-center gap-2.5 text-left cursor-pointer"
                    >
                      <CheckCircle2
                        className="w-3.5 h-3.5 shrink-0"
                        style={{
                          color: t.status === "done" ? "#10B981" : "var(--text-muted)",
                        }}
                      />
                      <span
                        className={`flex-1 truncate ${t.status === "done" ? "line-through opacity-50" : ""}`}
                      >
                        {t.title}
                      </span>
                      {eff && (
                        <span className="font-mono text-[10px] px-1.5 py-0.5 rounded bg-indigo-500/15 text-indigo-300 shrink-0">
                          {formatShortDate(eff)}
                          {hhmm ? ` · ${hhmm}` : ""}
                        </span>
                      )}
                      <span
                        className="font-mono text-[10px] px-1.5 py-0.5 rounded shrink-0"
                        style={{ backgroundColor: "var(--bg-hover)", color: "var(--text-muted)" }}
                      >
                        {t.horizon}
                      </span>
                    </button>
                    <button
                      onClick={() => {
                        pinpointTask(t, { view: eff ? "month" : "auto" });
                        setCommandPaletteOpen(false);
                      }}
                      className="p-1 rounded-md hover:bg-white/10 text-cyan-400 cursor-pointer shrink-0"
                      title={eff ? `Pinpoint on Calendar (${eff})` : "Pinpoint task"}
                    >
                      <LocateFixed className="w-3.5 h-3.5" />
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {/* Notes */}
          {displayNotes.length > 0 && (
            <div>
              <div
                className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Scratchpad Notes
              </div>
              {displayNotes.map((n) => (
                <button
                  key={n.id}
                  onClick={() => {
                    setSection("notes");
                    setCommandPaletteOpen(false);
                  }}
                  className="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-left text-xs transition-colors cursor-pointer hover:bg-white/5"
                >
                  <FileText className="w-3.5 h-3.5 shrink-0 text-amber-400" />
                  <span className="flex-1 truncate">{n.title}</span>
                  <ArrowRight className="w-3 h-3 opacity-40" />
                </button>
              ))}
            </div>
          )}

          {/* Social Spaces */}
          {matchingSocial.length > 0 && (
            <div>
              <div
                className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Social Spaces
              </div>
              <div className="grid grid-cols-2 gap-1">
                {matchingSocial.map((acc) => (
                  <button
                    key={acc.id}
                    onClick={() => {
                      selectSocialAccount(acc.id);
                      setCommandPaletteOpen(false);
                    }}
                    className="flex items-center gap-2 px-2.5 py-1.5 rounded-lg text-left text-xs transition-colors cursor-pointer hover:bg-white/5"
                  >
                    <span
                      className="w-2.5 h-2.5 rounded-full shrink-0"
                      style={{ backgroundColor: acc.color }}
                    />
                    <span className="truncate flex-1">{acc.name}</span>
                    <span className="text-[10px] font-mono opacity-50">{acc.runtime_state}</span>
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Automations (Instant Trigger) */}
          {matchingAutomations.length > 0 && (
            <div>
              <div
                className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Automations (Instant Run)
              </div>
              {matchingAutomations.map((auto) => (
                <div
                  key={auto.id}
                  className="w-full flex items-center gap-2 px-2.5 py-1.5 rounded-lg text-xs transition-colors hover:bg-white/5"
                >
                  <button
                    onClick={() => {
                      void runAutomation(auto.id, { source: "command_palette" }, false);
                      setCommandPaletteOpen(false);
                    }}
                    className="flex items-center gap-2 flex-1 min-w-0 text-left cursor-pointer"
                  >
                    <Play className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                    <span className="font-medium truncate">{auto.name}</span>
                    <span className="text-[10px] font-mono opacity-50 shrink-0">
                      {String(auto.trigger?.type ?? "manual")} · {auto.nodes.length} steps
                    </span>
                  </button>
                  <button
                    onClick={() => {
                      setSection("automations");
                      setCommandPaletteOpen(false);
                    }}
                    className="px-1.5 py-0.5 rounded text-[10px] font-mono opacity-60 hover:opacity-100 hover:bg-white/10 cursor-pointer shrink-0"
                  >
                    Edit
                  </button>
                </div>
              ))}
            </div>
          )}

          {/* MCP Tools */}
          {matchingTools.length > 0 && (
            <div>
              <div
                className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Connected MCP Tools
              </div>
              {matchingTools.map((tool) => (
                <button
                  key={`${tool.server_id}-${tool.name}`}
                  onClick={() => {
                    setSection("mcp");
                    setCommandPaletteOpen(false);
                  }}
                  className="w-full flex items-center gap-2.5 px-2.5 py-1.5 rounded-lg text-left text-xs transition-colors cursor-pointer hover:bg-white/5"
                >
                  <Cpu className="w-3.5 h-3.5 text-emerald-400 shrink-0" />
                  <span className="font-mono text-[11.5px]">{tool.name}</span>
                  <span className="text-[11px] truncate flex-1 opacity-55">
                    {tool.description}
                  </span>
                  <span className="text-[10px] font-mono opacity-50">{tool.server_name}</span>
                </button>
              ))}
            </div>
          )}

          {/* App Actions */}
          {quickActions.length > 0 && (
            <div>
              <div
                className="px-2.5 py-1 text-[10px] font-semibold uppercase tracking-wider"
                style={{ color: "var(--text-muted)" }}
              >
                Quick Actions
              </div>
              {quickActions.map((act) => (
                <button
                  key={act.id}
                  onClick={() => {
                    act.run();
                    setCommandPaletteOpen(false);
                  }}
                  className="w-full flex items-center gap-2.5 px-2.5 py-2 rounded-lg text-left text-xs transition-colors cursor-pointer hover:bg-white/5"
                >
                  {act.icon}
                  <span className="flex-1">{act.label}</span>
                </button>
              ))}
            </div>
          )}
        </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

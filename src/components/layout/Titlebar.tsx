import React from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Bot,
  ChevronRight,
  Command,
  Download,
  Flame,
  Minus,
  Pause,
  Play,
  Shield,
  ShieldOff,
  Sparkles,
  Square,
  X,
  Zap,
} from "lucide-react";
import { chamberForSection, getChamberMeta, SECTION_LABELS } from "../../lib/chambers";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { useFocusTimer, usePulse } from "../../store/PulseContext";
import { RemindersRadar } from "../productivity/RemindersRadar";

const fmtTime = (secs: number) => {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
};

const TitlebarTimerPill: React.FC = () => {
  const timer = useFocusTimer();
  const { startFocusTimer, pauseFocusTimer, tasks } = usePulse();
  const timerDisplay =
    timer.mode === "flow" ? fmtTime(timer.elapsedSecs) : fmtTime(timer.remainingSecs);
  const attachedTask = timer.taskId ? tasks.find((t) => t.id === timer.taskId) : null;

  return (
    <AnimatePresence>
      {(timer.running || timer.elapsedSecs > 0) && (
        <motion.div
          initial={{ opacity: 0, scale: 0.92 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.92 }}
          transition={springs.snappy}
          className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border text-xs font-mono"
          style={{
            backgroundColor: timer.running ? "var(--accent-soft)" : "var(--bg-surface)",
            borderColor: timer.running ? "var(--accent-border)" : "var(--border-subtle)",
            color: timer.running ? "var(--accent-hover)" : "var(--text-secondary)",
          }}
        >
          <button
            type="button"
            onClick={() => (timer.running ? pauseFocusTimer() : startFocusTimer())}
            className="cursor-pointer hover:opacity-80"
            title={timer.running ? "Pause Focus Timer" : "Resume Focus Timer"}
            aria-label={timer.running ? "Pause Focus Timer" : "Resume Focus Timer"}
          >
            {timer.running ? <Pause className="w-3 h-3" /> : <Play className="w-3 h-3" />}
          </button>
          <span className="font-semibold">{timerDisplay}</span>
          {attachedTask && (
            <span className="max-w-[110px] truncate font-sans text-[11px] opacity-80">
              · {attachedTask.title}
            </span>
          )}
        </motion.div>
      )}
    </AnimatePresence>
  );
};

export const Titlebar: React.FC = () => {
  const {
    section,
    activeSocialId,
    socialAccounts,
    localLlmStatus,
    focusShield,
    toggleFocusShield,
    setCommandPaletteOpen,
    aiDrawerOpen,
    setAiDrawerOpen,
    comboCount,
    updateInfo,
    updateInstalling,
    updateProgress,
    setUpdateModalOpen,
  } = usePulse();

  const chamberMeta = getChamberMeta(chamberForSection(section));
  const activeSocial =
    section === "social"
      ? socialAccounts.find((a) => a.id === activeSocialId) ?? socialAccounts[0] ?? null
      : null;
  const viewTitle = activeSocial
    ? activeSocial.account_label
      ? `${activeSocial.name} · ${activeSocial.account_label}`
      : activeSocial.name
    : SECTION_LABELS[section] ?? "Today";

  return (
    <header
      className="h-12 shrink-0 flex items-center justify-between gap-4 px-3.5 select-none"
      style={{ backgroundColor: "var(--bg-shell)" }}
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
        if (e.buttons === 1) void api.windowStartDragging();
      }}
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
        void api.windowToggleMaximize();
      }}
    >
      {/* Left: Brand Mark + Spatial Chamber Breadcrumb */}
      <div className="flex items-center gap-2.5 min-w-0">
        <div
          className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0"
          style={{
            background: "linear-gradient(135deg, var(--accent), #8B5CF6)",
            boxShadow: "0 0 16px var(--accent-glow)",
          }}
        >
          <Zap className="w-3.5 h-3.5 text-white" strokeWidth={2.5} />
        </div>
        <span className="font-semibold text-[13.5px] tracking-tight shrink-0">Pulse</span>

        <div className="hidden sm:flex items-center gap-1.5 min-w-0 ml-1">
          <ChevronRight className="w-3.5 h-3.5 opacity-30 shrink-0" />
          <span
            className="inline-flex items-center gap-1.5 text-[11.5px] font-medium shrink-0"
            style={{ color: "var(--text-muted)" }}
          >
            <span
              className="w-1.5 h-1.5 rounded-full"
              style={{ backgroundColor: chamberMeta.accent }}
            />
            {chamberMeta.label}
          </span>
          <ChevronRight className="w-3 h-3 opacity-30 shrink-0" />
          <span
            className="text-[12px] font-medium truncate max-w-[190px]"
            style={{ color: "var(--text-primary)" }}
          >
            {viewTitle}
          </span>
        </div>
      </div>

      {/* Center: Spacious Command Spotlight + Active Ephemeral Pills */}
      <div className="flex items-center gap-2 min-w-0" data-no-drag>
        <button
          type="button"
          onClick={() => setCommandPaletteOpen(true)}
          className="flex items-center justify-between gap-3 h-8 w-52 sm:w-64 md:w-80 lg:w-96 px-3.5 rounded-xl border text-xs transition-all cursor-pointer hover:border-[var(--border-strong)]"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--text-muted)",
          }}
          title="Command Palette & Natural Language Capture (Ctrl+K)"
        >
          <span className="flex items-center gap-2 min-w-0">
            <Command className="w-3.5 h-3.5 shrink-0" style={{ color: "var(--accent)" }} />
            <span className="truncate">Search, capture, or run anything…</span>
          </span>
          <kbd
            className="font-mono text-[10px] px-1.5 py-0.5 rounded-md shrink-0"
            style={{ backgroundColor: "var(--bg-hover)", color: "var(--text-muted)" }}
          >
            Ctrl K
          </kbd>
        </button>

        {/* Ephemeral Combo Streak */}
        <AnimatePresence>
          {comboCount >= 2 && (
            <motion.div
              key={comboCount}
              initial={{ opacity: 0, scale: 0.85, y: -2 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.88 }}
              transition={springs.snappy}
              className="hidden lg:flex items-center gap-1 h-8 px-2.5 rounded-xl text-[11px] font-mono font-semibold text-white shrink-0"
              style={{
                background:
                  comboCount >= 5
                    ? "linear-gradient(135deg, #F43F5E, #F59E0B)"
                    : comboCount >= 3
                      ? "linear-gradient(135deg, #6366F1, #8B5CF6)"
                      : "linear-gradient(135deg, #10B981, #06B6D4)",
              }}
            >
              <Flame className="w-3 h-3" />
              {comboCount}x
            </motion.div>
          )}
        </AnimatePresence>

        {/* Live Reminders Radar */}
        <RemindersRadar />

        {/* Live Focus Timer (only visible while running/active) */}
        <TitlebarTimerPill />
      </div>

      {/* Right: Restrained Action Triad + Native Window Controls */}
      <div className="flex items-center gap-1.5 shrink-0" data-no-drag>
        <AnimatePresence>
          {(updateInfo?.available || updateInstalling) && (
            <motion.button
              key="titlebar-update-pill"
              type="button"
              initial={{ opacity: 0, scale: 0.9 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.9 }}
              transition={springs.snappy}
              onClick={() => setUpdateModalOpen(true)}
              className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border text-[11.5px] font-semibold cursor-pointer hover:brightness-110 transition-all"
              style={{
                backgroundColor: "rgba(16, 185, 129, 0.16)",
                borderColor: "rgba(16, 185, 129, 0.45)",
                color: "#34D399",
              }}
              title={
                updateInstalling
                  ? updateProgress?.detail || "Installing signed Pulse update..."
                  : `Signed Pulse v${updateInfo?.version ?? ""} update available — click to review & install`
              }
            >
              <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 animate-pulse" />
              <Download className="w-3.5 h-3.5" />
              <span>
                {updateInstalling
                  ? `Updating ${Math.round(updateProgress?.percent ?? 0)}%`
                  : `Update v${updateInfo?.version ?? ""}`}
              </span>
            </motion.button>
          )}
        </AnimatePresence>

        <button
          type="button"
          onClick={() => void toggleFocusShield()}
          className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border text-[11.5px] font-medium transition-all cursor-pointer hover:brightness-110"
          style={{
            backgroundColor: focusShield ? "rgba(244, 63, 94, 0.16)" : "var(--bg-surface)",
            borderColor: focusShield ? "rgba(244, 63, 94, 0.45)" : "var(--border-subtle)",
            color: focusShield ? "#FB7185" : "var(--text-secondary)",
          }}
          title="Toggle Focus Shield — locks & mutes social spaces (F)"
        >
          {focusShield ? <Shield className="w-3.5 h-3.5" /> : <ShieldOff className="w-3.5 h-3.5" />}
          <span className="hidden xl:inline">{focusShield ? "Shield ON" : "Shield"}</span>
        </button>

        <button
          type="button"
          onClick={() => setAiDrawerOpen(!aiDrawerOpen)}
          className="flex items-center gap-1.5 h-8 px-2.5 rounded-xl border text-[11.5px] font-medium transition-all cursor-pointer hover:brightness-110"
          style={{
            backgroundColor: aiDrawerOpen ? "var(--accent-soft)" : "var(--bg-surface)",
            borderColor: aiDrawerOpen ? "var(--accent-border)" : "var(--border-subtle)",
            color: aiDrawerOpen ? "var(--accent-hover)" : "var(--text-secondary)",
          }}
          title="Toggle Quick AI & MCP Command Drawer (A)"
        >
          <span
            className="w-1.5 h-1.5 rounded-full"
            style={{
              backgroundColor:
                localLlmStatus?.state === "ready"
                  ? "#10B981"
                  : localLlmStatus?.state === "starting"
                    ? "#F59E0B"
                    : "var(--text-muted)",
            }}
          />
          <Bot className="w-3.5 h-3.5" />
          <span className="hidden xl:inline">Co-Pilot</span>
        </button>

        <button
          type="button"
          onClick={() => void api.toggleQuickCaptureBar()}
          className="w-8 h-8 rounded-xl border flex items-center justify-center transition-all cursor-pointer hover:bg-white/5"
          style={{
            backgroundColor: "var(--bg-surface)",
            borderColor: "var(--border-subtle)",
            color: "var(--accent-hover)",
          }}
          title="Summon Global Floating Quick-Capture Bar (Ctrl+Shift+Space)"
          aria-label="Summon Floating Quick-Capture Bar"
        >
          <Sparkles className="w-3.5 h-3.5" />
        </button>

        <div className="w-px h-4 mx-1" style={{ backgroundColor: "var(--border-subtle)" }} />

        {/* Native Window Controls */}
        <button
          type="button"
          onClick={() => void api.windowMinimize()}
          className="w-7 h-7 rounded-lg flex items-center justify-center transition-colors cursor-pointer hover:bg-white/10"
          style={{ color: "var(--text-secondary)" }}
          title="Minimize"
          aria-label="Minimize window"
        >
          <Minus className="w-3.5 h-3.5" />
        </button>
        <button
          type="button"
          onClick={() => void api.windowToggleMaximize()}
          className="w-7 h-7 rounded-lg flex items-center justify-center transition-colors cursor-pointer hover:bg-white/10"
          style={{ color: "var(--text-secondary)" }}
          title="Maximize / Restore"
          aria-label="Maximize or restore window"
        >
          <Square className="w-3 h-3" />
        </button>
        <button
          type="button"
          onClick={() => void api.windowClose()}
          className="w-7 h-7 rounded-lg flex items-center justify-center transition-colors cursor-pointer hover:bg-rose-500/80 hover:text-white"
          style={{ color: "var(--text-secondary)" }}
          title="Close Pulse"
          aria-label="Close Pulse"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </header>
  );
};

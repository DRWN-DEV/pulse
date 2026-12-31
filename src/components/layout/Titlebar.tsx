import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "motion/react";
import {
  Bot,
  ChevronLeft,
  ChevronRight,
  Command,
  Dna,
  Download,
  Flame,
  Minus,
  Pause,
  Play,
  Radar,
  Shield,
  ShieldOff,
  Sparkles,
  Square,
  X,
  Zap,
} from "lucide-react";
import { chamberForSection, getChamberMeta, SECTION_LABELS } from "../../lib/chambers";
import type { AppSection } from "../../types";
import { springs } from "../../lib/motion";
import { api } from "../../lib/tauri";
import { useDarwinChat } from "../../store/DarwinChatContext";
import { useFocusTimer, usePulse } from "../../store/PulseContext";
import { MicSelectorPopover } from "../common/MicSelectorPopover";
import { GlareHover, HyperText } from "../fx";
import { RemindersRadar } from "../productivity/RemindersRadar";

const TitlebarDarwinBeacon: React.FC<{ inDarwin: boolean; generation: number; onJump: () => void }> = ({
  inDarwin,
  generation,
  onJump,
}) => {
  const { streaming, livePhase, liveTps, voiceStatus, unreadBackgroundReply, clearUnreadBackgroundReply } =
    useDarwinChat();
  const voiceActive = Boolean(voiceStatus && voiceStatus.mode !== "off");
  const aiBusy = streaming || Boolean(livePhase);
  const liveAway = !inDarwin && (aiBusy || voiceActive || Boolean(unreadBackgroundReply));

  const badgeText = (() => {
    if (!liveAway) return `G${generation}`;
    if (voiceStatus?.state === "speaking") return "SPEAKING";
    if (voiceStatus?.state === "listening" && !aiBusy) return "LISTENING";
    if (aiBusy) return liveTps > 0 ? `${liveTps.toFixed(0)}t/s` : "ACTIVE";
    if (voiceStatus?.state === "standby") return "VOICE";
    if (unreadBackgroundReply) return "REPLIED";
    return `G${generation}`;
  })();

  return (
    <div className="hidden sm:inline-flex items-center gap-1 shrink-0">
      <button
        type="button"
        onClick={() => {
          clearUnreadBackgroundReply();
          onJump();
        }}
        className="inline-flex items-center gap-1.5 h-7 px-2.5 rounded-full border text-[11px] font-semibold cursor-pointer transition-all shrink-0 hover:brightness-115"
        style={{
          background: liveAway
            ? "linear-gradient(135deg, rgba(16,185,129,0.28), rgba(34,211,238,0.26))"
            : inDarwin
              ? "linear-gradient(135deg, rgba(34,211,238,0.22), rgba(16,185,129,0.22))"
              : "rgba(7, 21, 33, 0.85)",
          borderColor: liveAway
            ? "rgba(52, 211, 153, 0.72)"
            : inDarwin
              ? "rgba(34, 211, 238, 0.6)"
              : "rgba(34, 211, 238, 0.25)",
          color: liveAway || inDarwin ? "#ECFEFF" : "#67E8F9",
          boxShadow: liveAway
            ? "0 0 22px rgba(16, 185, 129, 0.36)"
            : inDarwin
              ? "0 0 18px rgba(34, 211, 238, 0.28)"
              : "none",
        }}
        title={
          liveAway
            ? "DARWIN is active — click to jump straight back to DARWIN (Press D)"
            : "DARWIN — Beating Heart of Pulse (Press D)"
        }
      >
        <span className="relative flex items-center justify-center w-3.5 h-3.5">
          <span
            className={`absolute inset-0 rounded-full border ${
              liveAway ? "border-emerald-300 animate-ping" : "border-cyan-400/60 darwin-heart-ring"
            }`}
          />
          <Dna className={`w-3 h-3 relative z-10 ${liveAway ? "text-emerald-200" : "text-cyan-300"}`} />
        </span>
        <span className="tracking-wider">DARWIN</span>
        <span
          className={`font-mono text-[9.5px] font-bold ${
            liveAway ? "px-1.5 py-0.2 rounded-full bg-emerald-400/20 text-emerald-200" : "text-emerald-300 opacity-90"
          }`}
        >
          {badgeText}
        </span>
      </button>
      {voiceActive && (
        <MicSelectorPopover placement="down" align="left" compact overlayKey="mic-titlebar" />
      )}
    </div>
  );
};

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
    setSection,
    activeSocialId,
    socialAccounts,
    localLlmStatus,
    darwinGraph,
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

  const activeChamber = chamberForSection(section);
  const chamberMeta = getChamberMeta(activeChamber);
  const activeSocial =
    section === "social"
      ? socialAccounts.find((a) => a.id === activeSocialId) ?? socialAccounts[0] ?? null
      : null;
  const viewTitle = activeSocial
    ? activeSocial.account_label
      ? `${activeSocial.name} · ${activeSocial.account_label}`
      : activeSocial.name
    : SECTION_LABELS[section] ?? "Today";
  const inDarwin = activeChamber === "darwin";

  // Effortless Cockpit Back/Forward Navigation History
  const navHistRef = useRef<AppSection[]>([section]);
  const navIdxRef = useRef<number>(0);
  const navSkipRef = useRef<boolean>(false);
  const [, setNavTick] = useState(0);

  useEffect(() => {
    if (navSkipRef.current) {
      navSkipRef.current = false;
      return;
    }
    const stack = navHistRef.current;
    const idx = navIdxRef.current;
    if (stack[idx] === section) return;
    const next = stack.slice(0, idx + 1);
    next.push(section);
    if (next.length > 30) next.shift();
    navHistRef.current = next;
    navIdxRef.current = next.length - 1;
    setNavTick((t) => t + 1);
  }, [section]);

  const canGoBack = navIdxRef.current > 0;
  const canGoForward = navIdxRef.current < navHistRef.current.length - 1;

  const goBack = () => {
    if (!canGoBack) return;
    navIdxRef.current -= 1;
    navSkipRef.current = true;
    setSection(navHistRef.current[navIdxRef.current]);
    setNavTick((t) => t + 1);
  };

  const goForward = () => {
    if (!canGoForward) return;
    navIdxRef.current += 1;
    navSkipRef.current = true;
    setSection(navHistRef.current[navIdxRef.current]);
    setNavTick((t) => t + 1);
  };

  return (
    <header
      className="h-12 shrink-0 flex items-center justify-between gap-4 px-3.5 select-none relative border-b"
      style={{
        backgroundColor: "var(--bg-shell)",
        borderColor: "rgba(34, 211, 238, 0.14)",
      }}
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
        if (e.buttons === 1) void api.windowStartDragging();
      }}
      onDoubleClick={(e) => {
        if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
        void api.windowToggleMaximize();
      }}
    >
      {/* Left: Brand Mark ━━ DARWIN Beating Heart ━━ Active Chamber Fiber Conduit */}
      <div className="flex items-center gap-1.5 min-w-0" data-no-drag>
        <div
          className="w-7 h-7 rounded-xl flex items-center justify-center shrink-0"
          style={{
            background: "linear-gradient(135deg, #22D3EE, #10B981)",
            boxShadow: "0 0 18px rgba(34, 211, 238, 0.38)",
          }}
        >
          <Zap className="w-3.5 h-3.5 text-[#021319]" strokeWidth={2.75} />
        </div>
        <span className="font-bold text-[13px] tracking-[0.08em] uppercase shrink-0 mr-0.5">
          Pulse
        </span>

        {/* Cockpit Back / Forward Navigation History */}
        <div className="hidden sm:flex items-center gap-0.5 ml-0.5">
          <button
            type="button"
            disabled={!canGoBack}
            onClick={goBack}
            data-noca-label="Navigate Back"
            className="holo-nav-fx w-6 h-6 rounded-lg border border-cyan-500/15 bg-slate-950/60 flex items-center justify-center text-slate-300 hover:text-cyan-200 hover:border-cyan-400/40 disabled:opacity-25 cursor-pointer"
            title="Previous view"
          >
            <ChevronLeft className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            disabled={!canGoForward}
            onClick={goForward}
            data-noca-label="Navigate Forward"
            className="holo-nav-fx w-6 h-6 rounded-lg border border-cyan-500/15 bg-slate-950/60 flex items-center justify-center text-slate-300 hover:text-cyan-200 hover:border-cyan-400/40 disabled:opacity-25 cursor-pointer"
            title="Next view"
          >
            <ChevronRight className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Flowing SVG Fiber Connector -> DARWIN Beating Heart */}
        <svg
          width="26"
          height="14"
          viewBox="0 0 26 14"
          className="hidden sm:block shrink-0 pointer-events-none"
          aria-hidden="true"
        >
          <line x1="0" y1="7" x2="26" y2="7" stroke="rgba(34,211,238,0.22)" strokeWidth="1.2" />
          <line
            x1="0"
            y1="7"
            x2="26"
            y2="7"
            stroke="#22D3EE"
            strokeWidth="1.5"
            className="conduit-stream"
          />
          <circle cx="24" cy="7" r="2" fill="#22D3EE" />
        </svg>

        {/* DARWIN Beating Heart Pill (lights up live when DARWIN is active on another tab; always above WebView2!) */}
        <TitlebarDarwinBeacon
          inDarwin={inDarwin}
          generation={darwinGraph?.generation ?? 1}
          onJump={() => setSection("darwin")}
        />

        {/* Flowing SVG Fiber Branch -> Active Chamber & View */}
        {!inDarwin && (
          <div className="hidden md:flex items-center gap-1.5 min-w-0">
            <svg
              width="30"
              height="14"
              viewBox="0 0 30 14"
              className="shrink-0 pointer-events-none"
              aria-hidden="true"
            >
              <line x1="0" y1="7" x2="30" y2="7" stroke="rgba(34,211,238,0.2)" strokeWidth="1.2" />
              <line
                x1="0"
                y1="7"
                x2="30"
                y2="7"
                stroke={chamberMeta.accent}
                strokeWidth="1.6"
                className="conduit-stream-fast"
              />
              <circle cx="2" cy="7" r="1.8" fill="#22D3EE" />
              <circle cx="28" cy="7" r="2.2" fill={chamberMeta.accent} />
            </svg>
            <span
              className="inline-flex items-center gap-1.5 h-6 px-2.5 rounded-full border text-[11px] font-medium shrink-0"
              style={{
                backgroundColor: "rgba(7, 21, 33, 0.78)",
                borderColor: `${chamberMeta.accent}44`,
                color: "var(--text-primary)",
              }}
            >
              <span
                className="w-1.5 h-1.5 rounded-full"
                style={{
                  backgroundColor: chamberMeta.accent,
                  boxShadow: `0 0 8px ${chamberMeta.accent}`,
                }}
              />
              <span>{chamberMeta.label}</span>
              <span className="opacity-35">/</span>
              <HyperText
                as="span"
                duration={340}
                className="truncate max-w-[140px] text-cyan-100"
              >
                {viewTitle}
              </HyperText>
            </span>
          </div>
        )}

        {/* Quick-Jump Trends Radar shortcut right beside active chamber */}
        {section !== "trends" && (
          <GlareHover
            borderRadius="9999px"
            glareColor="#22d3ee"
            glareOpacity={0.34}
            variant="streak"
            className="hidden xl:inline-flex shrink-0"
          >
            <button
              type="button"
              data-noca-label="Open Trends Radar"
              onClick={() => setSection("trends")}
              className="holo-nav-fx inline-flex items-center gap-1 h-6 px-2.5 rounded-full border border-cyan-500/25 bg-cyan-500/10 text-[10.5px] font-medium text-cyan-200/95 hover:border-cyan-400/55 cursor-pointer"
              title="Jump directly to Autonomous Trends Radar (Y)"
            >
              <Radar className="w-3 h-3 text-cyan-400" />
              Radar
            </button>
          </GlareHover>
        )}
      </div>

      {/* Center: Spacious Command Spotlight + Active Ephemeral Pills */}
      <div className="flex items-center justify-center gap-2 min-w-0 flex-1 max-w-[560px]" data-no-drag>
        <button
          type="button"
          onClick={() => setCommandPaletteOpen(true)}
          className="flex items-center justify-between gap-2.5 h-8 flex-1 min-w-[160px] max-w-[340px] px-3 rounded-xl border text-xs transition-all cursor-pointer hover:border-[var(--border-strong)]"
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

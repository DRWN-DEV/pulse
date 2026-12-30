import React, { Suspense, lazy, useEffect, useRef, useState } from "react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { Mic, MicOff, Radio, VolumeX, X } from "lucide-react";
import { ErrorBoundary } from "./components/common/ErrorBoundary";
import { ToastContainer } from "./components/common/ToastContainer";
import { LeftRail } from "./components/layout/LeftRail";
import { StatusDeck } from "./components/layout/StatusDeck";
import { Titlebar } from "./components/layout/Titlebar";
import { TodayView } from "./components/productivity/TodayView";
import { pageVariants, springs } from "./lib/motion";
import { api } from "./lib/tauri";
import { PulseProvider, usePulse } from "./store/PulseContext";
import type { VoiceStatus, VoiceTranscriptEvent } from "./types";

// Lazy-loaded modals & drawers: zero parse/eval cost during cold boot, instant load from local assets on first open
const SettingsModal = lazy(() =>
  import("./components/common/SettingsModal").then((m) => ({ default: m.SettingsModal }))
);
const ShortcutsModal = lazy(() =>
  import("./components/common/ShortcutsModal").then((m) => ({ default: m.ShortcutsModal }))
);
const UpdateModal = lazy(() =>
  import("./components/common/UpdateModal").then((m) => ({ default: m.UpdateModal }))
);
const CommandPalette = lazy(() =>
  import("./components/layout/CommandPalette").then((m) => ({ default: m.CommandPalette }))
);
const AiCommandDrawer = lazy(() =>
  import("./components/mcp/AiCommandDrawer").then((m) => ({ default: m.AiCommandDrawer }))
);
const McpElicitationModal = lazy(() =>
  import("./components/mcp/McpElicitationModal").then((m) => ({ default: m.McpElicitationModal }))
);
const DailyRolloverModal = lazy(() =>
  import("./components/productivity/DailyRolloverModal").then((m) => ({
    default: m.DailyRolloverModal,
  }))
);
const TaskDetailDrawer = lazy(() =>
  import("./components/productivity/TaskDetailDrawer").then((m) => ({
    default: m.TaskDetailDrawer,
  }))
);
const TriageDeckModal = lazy(() =>
  import("./components/productivity/TriageDeckModal").then((m) => ({ default: m.TriageDeckModal }))
);
const AddSocialModal = lazy(() =>
  import("./components/social/AddSocialModal").then((m) => ({ default: m.AddSocialModal }))
);
const BrowserCustomizeModal = lazy(() =>
  import("./components/browser/BrowserCustomizeModal").then((m) => ({
    default: m.BrowserCustomizeModal,
  }))
);
const ReviewPublishModal = lazy(() =>
  import("./components/automations/ReviewPublishModal").then((m) => ({
    default: m.ReviewPublishModal,
  }))
);

function useOpenedOnce(open: boolean): boolean {
  const openedRef = useRef(false);
  if (open) openedRef.current = true;
  return openedRef.current;
}

// Route-level code splitting: TodayView stays eager for instant boot, secondary views load on demand
const DarwinHubView = lazy(() =>
  import("./components/darwin/DarwinHubView").then((m) => ({ default: m.DarwinHubView }))
);
const AnalyticsView = lazy(() =>
  import("./components/productivity/AnalyticsView").then((m) => ({ default: m.AnalyticsView }))
);
const GoalsView = lazy(() =>
  import("./components/productivity/GoalsView").then((m) => ({ default: m.GoalsView }))
);
const InboxView = lazy(() =>
  import("./components/productivity/InboxView").then((m) => ({ default: m.InboxView }))
);
const MonthView = lazy(() =>
  import("./components/productivity/MonthView").then((m) => ({ default: m.MonthView }))
);
const NotesView = lazy(() =>
  import("./components/productivity/NotesView").then((m) => ({ default: m.NotesView }))
);
const SmartFiltersView = lazy(() =>
  import("./components/productivity/SmartFiltersView").then((m) => ({ default: m.SmartFiltersView }))
);
const WeekView = lazy(() =>
  import("./components/productivity/WeekView").then((m) => ({ default: m.WeekView }))
);
const SocialViewport = lazy(() =>
  import("./components/social/SocialViewport").then((m) => ({ default: m.SocialViewport }))
);
const BrowserView = lazy(() =>
  import("./components/browser/BrowserView").then((m) => ({ default: m.BrowserView }))
);
const TrendsDashboardView = lazy(() =>
  import("./components/trends/TrendsDashboardView").then((m) => ({
    default: m.TrendsDashboardView,
  }))
);
const StoryboardView = lazy(() =>
  import("./components/storyboard/StoryboardView").then((m) => ({ default: m.StoryboardView }))
);
const ClipboardVaultView = lazy(() =>
  import("./components/studio/ClipboardVaultView").then((m) => ({ default: m.ClipboardVaultView }))
);
const ContentDraftsView = lazy(() =>
  import("./components/studio/ContentDraftsView").then((m) => ({ default: m.ContentDraftsView }))
);
const PopoutCardWindow = lazy(() =>
  import("./components/windows/PopoutCardWindow").then((m) => ({ default: m.PopoutCardWindow }))
);
const QuickCaptureWindow = lazy(() =>
  import("./components/windows/QuickCaptureWindow").then((m) => ({ default: m.QuickCaptureWindow }))
);

const ViewFallback: React.FC = () => (
  <div className="h-full w-full flex items-center justify-center">
    <div
      className="w-5 h-5 rounded-full border-2 border-t-transparent animate-spin"
      style={{ borderColor: "var(--accent)", borderTopColor: "transparent" }}
    />
  </div>
);

const PulseShell: React.FC = () => {
  const {
    section,
    setSection,
    loading,
    settings,
    commandPaletteOpen,
    setCommandPaletteOpen,
    shortcutsOpen,
    setShortcutsOpen,
    settingsOpen,
    setSettingsOpen,
    updateModalOpen,
    setUpdateModalOpen,
    updateInstalling,
    addSocialOpen,
    setAddSocialOpen,
    browserCustomizeOpen,
    setBrowserCustomizeOpen,
    rolloverOpen,
    setRolloverOpen,
    remindersRadarOpen,
    setRemindersRadarOpen,
    triageDeckOpen,
    setTriageDeckOpen,
    setAiDrawerOpen,
    aiDrawerOpen,
    sidebarCollapsed,
    setSidebarCollapsed,
    selectedTaskId,
    setSelectedTaskId,
    pendingElicitation,
    toggleFocusShield,
    automations,
    automationRuns,
    activeReviewRunId,
    setActiveReviewRunId,
    refreshAutomations,
    refreshAll,
    refreshLocalLlm,
    localLlmStatus,
    localLlmModels,
    pushToast,
  } = usePulse();

  // Global cross-chamber DARWIN Voice Link state & background transcript handler
  // (when on DARWIN tab, DarwinBrainView owns transcripts directly; on any other chamber, App.tsx handles hands-free voice!)
  const [globalVoiceStatus, setGlobalVoiceStatus] = useState<VoiceStatus | null>(null);
  const [bgVoiceRunning, setBgVoiceRunning] = useState(false);
  const sectionRef = useRef(section);
  sectionRef.current = section;
  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const llmStatusRef = useRef(localLlmStatus);
  llmStatusRef.current = localLlmStatus;
  const llmModelsRef = useRef(localLlmModels);
  llmModelsRef.current = localLlmModels;
  const bgVoiceRunningRef = useRef(bgVoiceRunning);
  bgVoiceRunningRef.current = bgVoiceRunning;

  useEffect(() => {
    void api.voiceGetStatus().then(setGlobalVoiceStatus).catch(() => {});
    const unsubs = [
      api.onEvent<VoiceStatus>("pulse://voice-state", (st) => {
        setGlobalVoiceStatus(st);
      }),
      api.onEvent<{ action: string; mode?: string }>("pulse://voice-hotkey", (ev) => {
        if (ev.action === "needs_install") {
          setSection("darwin");
          pushToast(
            "Install DARWIN's 100% CPU Voice Pack (~350 MB) from the Voice button in DARWIN or Settings.",
            "info"
          );
        } else if (ev.action === "toggled" && ev.mode === "live") {
          pushToast("DARWIN Voice Link active (0 MB GPU VRAM) — listening...", "info");
        }
      }),
      api.onEvent<VoiceTranscriptEvent>("pulse://voice-transcript", async (ev) => {
        const spoken = (ev.text ?? "").trim();
        if (!spoken || !ev.auto_send) return;
        // When DARWIN chamber is mounted, DarwinBrainView handles the live turn directly
        if (sectionRef.current === "darwin" || sectionRef.current === "local_ai") return;
        if (bgVoiceRunningRef.current) return;
        setBgVoiceRunning(true);
        try {
          const curSettings = settingsRef.current;
          if (curSettings.ai_provider === "local" && llmStatusRef.current?.state !== "ready") {
            const target = llmModelsRef.current.find(
              (m) => m.downloaded && !m.id.toLowerCase().includes("dflash") && !m.name.toLowerCase().includes("draft")
            );
            if (target) {
              await api.startLocalLlmModel(target.id);
              await refreshLocalLlm();
            }
          }
          await api.aiChatStream(
            [{ role: "user", content: spoken, timestamp: new Date().toISOString() }],
            true,
            {
              fastMode: true,
              voiceMode: true,
              providerOverride: curSettings.ai_provider,
              modelOverride: curSettings.ai_provider === "local" ? undefined : curSettings.ai_model,
            }
          );
          await refreshAll();
        } catch (err) {
          pushToast(`DARWIN Voice error: ${String(err)}`, "error");
        } finally {
          setBgVoiceRunning(false);
        }
      }),
    ];
    return () => {
      unsubs.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [pushToast, refreshAll, refreshLocalLlm, setSection]);

  const mountCommandPalette = useOpenedOnce(commandPaletteOpen);
  const mountTaskDrawer = useOpenedOnce(selectedTaskId !== null);
  const mountRollover = useOpenedOnce(rolloverOpen);
  const mountTriage = useOpenedOnce(triageDeckOpen);
  const mountAddSocial = useOpenedOnce(addSocialOpen);
  const mountBrowserCustomize = useOpenedOnce(browserCustomizeOpen);
  const mountAiDrawer = useOpenedOnce(aiDrawerOpen);
  const mountElicitation = useOpenedOnce(pendingElicitation !== null);
  const mountSettings = useOpenedOnce(settingsOpen);
  const mountUpdate = useOpenedOnce(updateModalOpen);
  const mountShortcuts = useOpenedOnce(shortcutsOpen);

  const activeReviewRun = activeReviewRunId
    ? automationRuns.find((r) => r.id === activeReviewRunId && r.status === "waiting_approval") ?? null
    : null;
  const activeReviewAutoName = activeReviewRun
    ? automations.find((a) => a.id === activeReviewRun.automation_id)?.name ?? "Studio Workflow"
    : "";

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandPaletteOpen(true);
        return;
      }

      if ((e.ctrlKey || e.metaKey) && e.key === "\\") {
        e.preventDefault();
        setSidebarCollapsed(!sidebarCollapsed);
        return;
      }

      if (e.key === "Escape") {
        setCommandPaletteOpen(false);
        setShortcutsOpen(false);
        setSettingsOpen(false);
        if (!updateInstalling) setUpdateModalOpen(false);
        setAddSocialOpen(false);
        setBrowserCustomizeOpen(false);
        setRolloverOpen(false);
        setRemindersRadarOpen(false);
        setTriageDeckOpen(false);
        setAiDrawerOpen(false);
        setSelectedTaskId(null);
        return;
      }

      if (inInput || e.ctrlKey || e.metaKey || e.altKey || triageDeckOpen || commandPaletteOpen) return;

      switch (e.key) {
        case "1":
          setSection("inbox");
          break;
        case "2":
          setSection("today");
          break;
        case "3":
          setSection("week");
          break;
        case "4":
          setSection("month");
          break;
        case "5":
          setSection("goals");
          break;
        case "6":
          setSection("storyboard");
          break;
        case "7":
          setSection("drafts");
          break;
        case "8":
          setSection("clipboard");
          break;
        case "9":
        case "g":
        case "G":
          setSection("browser");
          break;
        case "y":
        case "Y":
          setSection("trends");
          break;
        case "d":
        case "D":
          setSection("darwin");
          break;
        case "n":
        case "N":
          e.preventDefault();
          setCommandPaletteOpen(true);
          break;
        case "b":
        case "B":
          e.preventDefault();
          void api.toggleQuickCaptureBar();
          break;
        case "f":
        case "F":
          e.preventDefault();
          void toggleFocusShield();
          break;
        case "m":
        case "M":
          setSection("mcp");
          break;
        case "l":
        case "L":
          setSection("local_ai");
          break;
        case "w":
        case "W":
          setSection("automations");
          break;
        case "r":
        case "R":
          e.preventDefault();
          setRemindersRadarOpen(!remindersRadarOpen);
          break;
        case "t":
        case "T":
          e.preventDefault();
          setTriageDeckOpen(!triageDeckOpen);
          break;
        case "a":
        case "A":
          setAiDrawerOpen(!aiDrawerOpen);
          break;
        case "?":
          e.preventDefault();
          setShortcutsOpen(true);
          break;
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    aiDrawerOpen,
    commandPaletteOpen,
    setAddSocialOpen,
    setBrowserCustomizeOpen,
    setAiDrawerOpen,
    setCommandPaletteOpen,
    remindersRadarOpen,
    setRemindersRadarOpen,
    setRolloverOpen,
    setSection,
    setSelectedTaskId,
    setSettingsOpen,
    setShortcutsOpen,
    setSidebarCollapsed,
    setTriageDeckOpen,
    setUpdateModalOpen,
    sidebarCollapsed,
    toggleFocusShield,
    triageDeckOpen,
    updateInstalling,
  ]);

  const renderMain = () => {
    if (loading) {
      return (
        <div className="h-full flex flex-col items-center justify-center gap-3 text-xs" style={{ color: "var(--text-muted)" }}>
          <div
            className="w-5 h-5 rounded-full border-2 border-t-transparent animate-spin"
            style={{ borderColor: "var(--accent)", borderTopColor: "transparent" }}
          />
          <span className="font-mono">Starting Pulse...</span>
        </div>
      );
    }
    switch (section) {
      case "inbox":
        return <InboxView />;
      case "today":
        return <TodayView />;
      case "week":
        return <WeekView />;
      case "month":
        return <MonthView />;
      case "goals":
        return <GoalsView />;
      case "filters":
        return <SmartFiltersView />;
      case "notes":
        return <NotesView />;
      case "analytics":
        return <AnalyticsView />;
      case "storyboard":
        return <StoryboardView />;
      case "drafts":
        return <ContentDraftsView />;
      case "clipboard":
        return <ClipboardVaultView />;
      case "social":
        return <SocialViewport />;
      case "browser":
        return <BrowserView />;
      case "trends":
        return <TrendsDashboardView />;
      case "darwin":
      case "local_ai":
      case "automations":
      case "mcp":
        return <DarwinHubView />;
    }
  };

  const viewKey =
    section === "darwin" || section === "local_ai" || section === "automations" || section === "mcp"
      ? "darwin_hub"
      : section;

  return (
    <MotionConfig
      reducedMotion={settings.motion_intensity === "reduced" ? "always" : "user"}
      transition={springs.snappy}
    >
      <div
        className="h-screen w-screen flex flex-col overflow-hidden relative"
        style={{ backgroundColor: "var(--bg-shell)", color: "var(--text-primary)" }}
      >
        {/* Subtle restrained ambient canopy glow */}
        <div className="canvas-ambient" />

        <div className="relative z-10 h-full w-full flex flex-col overflow-hidden">
          <Titlebar />
          <div className="flex-1 flex min-h-0 overflow-hidden">
            <LeftRail />
            {/* Inset Framed Holographic Glass Stage — clear spatial separation between chrome & work */}
            <div className="flex-1 min-w-0 min-h-0 pr-2.5 pb-2 pt-1 flex">
              <main className="pulse-stage flex-1 min-w-0 min-h-0 rounded-2xl overflow-hidden relative">
                {/* 4-Corner Luminous Holographic Glass Reticle Accents (pointer-events-none, zero WebView impact) */}
                <span className="pointer-events-none absolute top-0 left-0 w-3.5 h-3.5 border-t-[1.5px] border-l-[1.5px] border-cyan-400/55 rounded-tl-2xl z-30" />
                <span className="pointer-events-none absolute top-0 right-0 w-3.5 h-3.5 border-t-[1.5px] border-r-[1.5px] border-cyan-400/55 rounded-tr-2xl z-30" />
                <span className="pointer-events-none absolute bottom-0 left-0 w-3.5 h-3.5 border-b-[1.5px] border-l-[1.5px] border-cyan-400/40 rounded-bl-2xl z-30" />
                <span className="pointer-events-none absolute bottom-0 right-0 w-3.5 h-3.5 border-b-[1.5px] border-r-[1.5px] border-cyan-400/40 rounded-br-2xl z-30" />

                <ErrorBoundary resetKey={viewKey} label="Workspace">
                  <AnimatePresence mode="popLayout" initial={false}>
                    <motion.div
                      key={viewKey}
                      variants={pageVariants}
                      initial="initial"
                      animate="animate"
                      exit="exit"
                      className="absolute inset-0 h-full w-full"
                    >
                      <Suspense fallback={<ViewFallback />}>{renderMain()}</Suspense>
                    </motion.div>
                  </AnimatePresence>
                </ErrorBoundary>
              </main>
            </div>
          </div>
          <StatusDeck />
        </div>

        {/* Cross-Chamber Floating DARWIN Voice Pill (shown when Voice Link is live outside DARWIN view) */}
        <AnimatePresence>
          {section !== "darwin" &&
            section !== "local_ai" &&
            globalVoiceStatus &&
            globalVoiceStatus.mode !== "off" && (
              <motion.div
                key="global-voice-hud"
                initial={{ opacity: 0, y: 12, scale: 0.96 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: 10, scale: 0.96 }}
                transition={springs.snappy}
                className="fixed bottom-10 left-1/2 -translate-x-1/2 z-40 flex items-center gap-2 px-3 py-1.5 rounded-2xl border backdrop-blur-2xl shadow-2xl"
                style={{
                  backgroundColor: "rgba(4, 15, 25, 0.92)",
                  borderColor:
                    globalVoiceStatus.state === "speaking"
                      ? "rgba(52, 211, 153, 0.55)"
                      : "rgba(34, 211, 238, 0.45)",
                  boxShadow: "0 0 24px rgba(34, 211, 238, 0.2)",
                }}
              >
                <Radio
                  className={`w-3.5 h-3.5 ${
                    globalVoiceStatus.state === "speaking"
                      ? "text-emerald-400 animate-pulse"
                      : "text-cyan-400 animate-pulse"
                  }`}
                />
                <span className="text-[11px] font-medium text-cyan-50 whitespace-nowrap">
                  DARWIN Voice ·{" "}
                  {globalVoiceStatus.muted
                    ? "Muted"
                    : globalVoiceStatus.state === "speaking"
                      ? "Speaking"
                      : globalVoiceStatus.state === "transcribing"
                        ? "Transcribing..."
                        : globalVoiceStatus.state === "thinking" || bgVoiceRunning
                          ? "Thinking..."
                          : globalVoiceStatus.state === "standby"
                            ? `Say "${globalVoiceStatus.config.wake_phrase}"`
                            : "Listening..."}
                </span>
                {(globalVoiceStatus.speaking || bgVoiceRunning) && (
                  <button
                    type="button"
                    onClick={() => void api.voiceInterrupt()}
                    className="h-5 px-1.5 rounded-md text-[10px] font-semibold bg-amber-500/20 text-amber-300 border border-amber-400/35 cursor-pointer flex items-center gap-0.5"
                    title="Interrupt DARWIN"
                  >
                    <VolumeX className="w-2.5 h-2.5" />
                    Stop
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void api.voiceSetMuted(!globalVoiceStatus.muted)}
                  className="p-1 rounded-md hover:bg-white/10 cursor-pointer"
                  style={{ color: globalVoiceStatus.muted ? "#FB7185" : "#67E8F9" }}
                  title={globalVoiceStatus.muted ? "Unmute mic" : "Mute mic"}
                >
                  {globalVoiceStatus.muted ? <MicOff className="w-3 h-3" /> : <Mic className="w-3 h-3" />}
                </button>
                <button
                  type="button"
                  onClick={() => setSection("darwin")}
                  className="h-5 px-1.5 rounded-md text-[10px] font-medium text-cyan-300 hover:bg-cyan-500/15 border border-cyan-500/25 cursor-pointer"
                >
                  Open DARWIN
                </button>
                <button
                  type="button"
                  onClick={() => void api.voiceSetMode("off")}
                  className="p-0.5 rounded-md hover:bg-rose-500/20 text-slate-400 hover:text-rose-300 cursor-pointer"
                  title="Disconnect Voice Link"
                >
                  <X className="w-3 h-3" />
                </button>
              </motion.div>
            )}
        </AnimatePresence>

        {/* Spring-Animated Modals, Drawers & Toasts (loaded lazily on first open for fast startup) */}
        <Suspense fallback={null}>
          {mountCommandPalette && <CommandPalette />}
          {mountTaskDrawer && <TaskDetailDrawer />}
          {mountRollover && <DailyRolloverModal />}
          {mountTriage && <TriageDeckModal />}
          {mountAddSocial && <AddSocialModal />}
          {mountBrowserCustomize && <BrowserCustomizeModal />}
          {mountAiDrawer && <AiCommandDrawer />}
          {mountElicitation && <McpElicitationModal />}
          <AnimatePresence>
            {activeReviewRun && (
              <ReviewPublishModal
                key={activeReviewRun.id}
                run={activeReviewRun}
                automationName={activeReviewAutoName}
                onClose={() => setActiveReviewRunId(null)}
                onResolve={async (runId, approved, editedPayload) => {
                  try {
                    const res = await api.resolveAutomationApproval(
                      runId,
                      approved,
                      editedPayload ?? null
                    );
                    await refreshAutomations();
                    pushToast(
                      approved
                        ? `Approved & completed (${res.status}) — captions staged!`
                        : "Workflow stopped at review gate.",
                      approved ? "success" : "warning"
                    );
                  } catch (err) {
                    pushToast(`Review action failed: ${String(err)}`, "error");
                  }
                }}
                onCopyText={(txt) => {
                  void api.copyTextToClipboard(txt);
                  pushToast("Copied post to clipboard", "success");
                }}
              />
            )}
          </AnimatePresence>
          {mountSettings && <SettingsModal />}
          {mountUpdate && <UpdateModal />}
          {mountShortcuts && <ShortcutsModal />}
        </Suspense>
        <ToastContainer />
      </div>
    </MotionConfig>
  );
};

export function App() {
  const params = new URLSearchParams(window.location.search);
  const winMode = params.get("window");

  if (winMode === "quick-capture") {
    return (
      <MotionConfig reducedMotion="user" transition={springs.snappy}>
        <ErrorBoundary label="Quick Capture">
          <Suspense fallback={<ViewFallback />}>
            <QuickCaptureWindow />
          </Suspense>
        </ErrorBoundary>
      </MotionConfig>
    );
  }
  if (winMode === "popout") {
    const cardId = params.get("cardId") || "";
    return (
      <MotionConfig reducedMotion="user" transition={springs.snappy}>
        <ErrorBoundary label="Pop-Out Window">
          <Suspense fallback={<ViewFallback />}>
            <PopoutCardWindow cardId={cardId} />
          </Suspense>
        </ErrorBoundary>
      </MotionConfig>
    );
  }

  return (
    <ErrorBoundary label="Pulse Shell">
      <PulseProvider>
        <PulseShell />
      </PulseProvider>
    </ErrorBoundary>
  );
}

export default App;

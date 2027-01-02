import React, { Suspense, lazy, useEffect, useRef } from "react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { ArrowRight, Dna, Mic, MicOff, Radio, Square, VolumeX, X } from "lucide-react";
import { ErrorBoundary } from "./components/common/ErrorBoundary";
import { BorderBeam, ClickSpark, GsapStage } from "./components/fx";
import { MicSelectorPopover } from "./components/common/MicSelectorPopover";
import { NocaOverlay } from "./components/common/NocaOverlay";
import { ToastContainer } from "./components/common/ToastContainer";
import { LeftRail } from "./components/layout/LeftRail";
import { StatusDeck } from "./components/layout/StatusDeck";
import { Titlebar } from "./components/layout/Titlebar";
import { TodayView } from "./components/productivity/TodayView";
import { springs } from "./lib/motion";
import { api } from "./lib/tauri";
import { DarwinChatProvider, useDarwinChat } from "./store/DarwinChatContext";
import { PulseProvider, usePulse } from "./store/PulseContext";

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
const PulseGuideView = lazy(() =>
  import("./components/common/PulseGuideView").then((m) => ({ default: m.PulseGuideView }))
);
const WorkflowRigView = lazy(() =>
  import("./components/workflow/WorkflowRigView").then((m) => ({ default: m.WorkflowRigView }))
);
const VideoEditorView = lazy(() =>
  import("./components/editor/VideoEditorView").then((m) => ({ default: m.VideoEditorView }))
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

const DarwinActiveTopBanner: React.FC = () => {
  const { section, setSection } = usePulse();
  const {
    streaming,
    streamText,
    streamTools,
    livePhase,
    liveTps,
    voiceStatus,
    unreadBackgroundReply,
    clearUnreadBackgroundReply,
    stopStream,
  } = useDarwinChat();

  const onDarwinView = section === "darwin" || section === "local_ai";
  // Native WebView2 surfaces (Social / Browser) sit above DOM; Titlebar displays the always-on-top beacon there!
  const isNativeWebview = section === "social" || section === "browser";
  const voiceActive = Boolean(voiceStatus && voiceStatus.mode !== "off");
  const aiBusy = streaming || Boolean(livePhase);
  const show = !onDarwinView && !isNativeWebview && (aiBusy || voiceActive || Boolean(unreadBackgroundReply));

  const lastTool = streamTools.length > 0 ? streamTools[streamTools.length - 1] : null;
  const liveSnippet = streamText
    .replace(/<think>[\s\S]*?<\/think>/gi, "")
    .replace(/[*_`#>]/g, "")
    .replace(/\s+/g, " ")
    .trim()
    .slice(-80);

  const statusHeadline = (() => {
    if (voiceStatus?.state === "speaking") return "DARWIN Speaking";
    if (voiceStatus?.state === "transcribing") return "DARWIN Transcribing...";
    if (voiceStatus?.state === "listening" && !aiBusy) return "DARWIN Listening...";
    if (aiBusy) {
      if (lastTool) return `DARWIN · ${lastTool.tool_name}`;
      if (liveTps > 0) return `DARWIN Active · ${liveTps.toFixed(0)} tok/s`;
      return livePhase?.phase === "prefilling_kv"
        ? "DARWIN Prefilling..."
        : "DARWIN Active";
    }
    if (voiceStatus?.state === "standby") {
      return `DARWIN Voice Standby · "${voiceStatus.config.wake_phrase}"`;
    }
    if (unreadBackgroundReply) return "DARWIN Replied";
    return "DARWIN Active";
  })();

  const isEmerald = voiceStatus?.state === "speaking" || (!aiBusy && Boolean(unreadBackgroundReply));

  return (
    <AnimatePresence>
      {show && (
        <motion.div
          key="darwin-active-top-popup"
          initial={{ opacity: 0, y: -18, scale: 0.95 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -14, scale: 0.95 }}
          transition={springs.snappy}
          className="absolute top-3 left-1/2 -translate-x-1/2 z-40 max-w-[min(620px,calc(100%-24px))] flex items-center gap-2 pl-2.5 pr-2 py-1.5 rounded-2xl border backdrop-blur-2xl shadow-2xl"
          style={{
            backgroundColor: "rgba(4, 15, 26, 0.94)",
            borderColor: isEmerald ? "rgba(52, 211, 153, 0.58)" : "rgba(34, 211, 238, 0.55)",
            boxShadow: isEmerald
              ? "0 8px 32px rgba(16, 185, 129, 0.24)"
              : "0 8px 32px rgba(34, 211, 238, 0.22)",
          }}
        >
          <button
            type="button"
            onClick={() => {
              clearUnreadBackgroundReply();
              setSection("darwin");
            }}
            className="flex items-center gap-2 min-w-0 flex-1 text-left cursor-pointer group"
            title="Click to return to DARWIN"
          >
            <span className="relative flex items-center justify-center w-6 h-6 rounded-xl shrink-0 bg-cyan-500/15 border border-cyan-400/40">
              <span
                className={`absolute inset-0 rounded-xl border ${
                  isEmerald ? "border-emerald-400/60" : "border-cyan-400/60"
                } animate-ping opacity-35`}
              />
              {voiceActive && !aiBusy ? (
                <Radio className={`w-3.5 h-3.5 ${isEmerald ? "text-emerald-300" : "text-cyan-300"}`} />
              ) : (
                <Dna className={`w-3.5 h-3.5 ${isEmerald ? "text-emerald-300" : "text-cyan-300"}`} />
              )}
            </span>

            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-1.5">
                <span
                  className={`text-[11.5px] font-bold tracking-wide truncate ${
                    isEmerald ? "text-emerald-200" : "text-cyan-100"
                  }`}
                >
                  {statusHeadline}
                </span>
                {voiceActive && (
                  <span className="px-1.5 py-0.2 rounded font-mono text-[9px] bg-emerald-500/15 text-emerald-300 border border-emerald-500/25 shrink-0">
                    VOICE
                  </span>
                )}
              </div>
              {(liveSnippet || unreadBackgroundReply) && (
                <div className="text-[10.5px] text-slate-300/85 truncate">
                  {liveSnippet || unreadBackgroundReply}
                </div>
              )}
            </div>

            <span className="hidden sm:inline-flex items-center gap-1 px-2 py-0.5 rounded-lg text-[10.5px] font-semibold bg-cyan-400/15 text-cyan-200 border border-cyan-400/30 group-hover:bg-cyan-400/25 transition-colors shrink-0">
              Return
              <ArrowRight className="w-3 h-3" />
            </span>
          </button>

          <div className="flex items-center gap-1 pl-1.5 border-l border-slate-700/60 shrink-0">
            {voiceActive && (
              <>
                <button
                  type="button"
                  onClick={() => void api.voiceSetMuted(!voiceStatus?.muted)}
                  className="p-1 rounded-lg hover:bg-white/10 cursor-pointer"
                  style={{ color: voiceStatus?.muted ? "#FB7185" : "#67E8F9" }}
                  title={voiceStatus?.muted ? "Unmute mic" : "Mute mic"}
                >
                  {voiceStatus?.muted ? <MicOff className="w-3.5 h-3.5" /> : <Mic className="w-3.5 h-3.5" />}
                </button>
                <MicSelectorPopover placement="down" align="right" compact overlayKey="mic-pill" />
              </>
            )}
            {(aiBusy || voiceStatus?.speaking) && (
              <button
                type="button"
                onClick={() => {
                  void stopStream();
                  if (voiceStatus?.speaking) void api.voiceInterrupt();
                }}
                className="h-6 px-2 rounded-lg text-[10px] font-semibold bg-rose-500/20 text-rose-300 border border-rose-400/35 hover:bg-rose-500/30 flex items-center gap-1 cursor-pointer"
                title="Stop DARWIN"
              >
                {voiceStatus?.speaking ? <VolumeX className="w-3 h-3" /> : <Square className="w-2.5 h-2.5" />}
                Stop
              </button>
            )}
            {!aiBusy && voiceActive && (
              <button
                type="button"
                onClick={() => void api.voiceSetMode("off")}
                className="p-1 rounded-lg hover:bg-rose-500/20 text-slate-400 hover:text-rose-300 cursor-pointer"
                title="Disconnect Voice Link"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}
            {!aiBusy && !voiceActive && unreadBackgroundReply && (
              <button
                type="button"
                onClick={clearUnreadBackgroundReply}
                className="p-1 rounded-lg hover:bg-white/10 text-slate-400 hover:text-white cursor-pointer"
                title="Dismiss"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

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
    pushToast,
  } = usePulse();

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
    const onUnhandledRejection = (event: PromiseRejectionEvent) => {
      const reason = event.reason instanceof Error ? event.reason.message : String(event.reason ?? "");
      if (reason) {
        console.warn("[Pulse] Caught unhandled promise rejection:", reason);
      }
      event.preventDefault();
    };
    window.addEventListener("unhandledrejection", onUnhandledRejection);
    return () => window.removeEventListener("unhandledrejection", onUnhandledRejection);
  }, []);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT" ||
          target.isContentEditable);

      if (e.key === "F1") {
        e.preventDefault();
        setSection("guide");
        return;
      }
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
      case "editor":
        return <VideoEditorView />;
      case "rig":
        return <WorkflowRigView />;
      case "darwin":
      case "local_ai":
      case "automations":
      case "mcp":
        return <DarwinHubView />;
      case "guide":
        return <PulseGuideView />;
      default:
        return <TodayView />;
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
      <ClickSpark
        sparkColor={["#22d3ee", "#2dd4bf", "#34d399"]}
        shape="streak"
        sparkCount={7}
        sparkSize={10}
        sparkRadius={22}
        sparkWidth={1.6}
        duration={320}
        glow={0.55}
        disabled={
          settings.motion_intensity !== "hyper" ||
          section === "social" ||
          section === "browser"
        }
        className="h-screen w-screen flex flex-col overflow-hidden"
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
              <main
                className="pulse-stage flex-1 min-w-0 min-h-0 rounded-2xl overflow-hidden relative"
                style={{
                  viewTransitionName:
                    section === "social" || section === "browser"
                      ? undefined
                      : "pulse-stage",
                }}
              >
                {/* 4-Corner Luminous Holographic Glass Reticle Accents (pointer-events-none, zero WebView impact) */}
                <span className="pointer-events-none absolute top-0 left-0 w-3.5 h-3.5 border-t-[1.5px] border-l-[1.5px] border-cyan-400/55 rounded-tl-2xl z-30" />
                <span className="pointer-events-none absolute top-0 right-0 w-3.5 h-3.5 border-t-[1.5px] border-r-[1.5px] border-cyan-400/55 rounded-tr-2xl z-30" />
                <span className="pointer-events-none absolute bottom-0 left-0 w-3.5 h-3.5 border-b-[1.5px] border-l-[1.5px] border-cyan-400/40 rounded-bl-2xl z-30" />
                <span className="pointer-events-none absolute bottom-0 right-0 w-3.5 h-3.5 border-b-[1.5px] border-r-[1.5px] border-cyan-400/40 rounded-br-2xl z-30" />

                {/* Official Magic UI BorderBeam: pure GPU offset-path neon plasma beam around active workspace */}
                {settings.motion_intensity === "hyper" &&
                  section !== "social" &&
                  section !== "browser" && (
                    <BorderBeam
                      size={220}
                      duration={11}
                      borderWidth={1.5}
                      colorFrom="#22d3ee"
                      colorTo="#10b981"
                      className="z-30 opacity-75"
                    />
                  )}

                {/* Top Floating "DARWIN Active" Clickable Popup whenever DARWIN is working/speaking while on other tabs */}
                <DarwinActiveTopBanner />

                <ErrorBoundary resetKey={viewKey} label="Workspace">
                  <GsapStage
                    stageKey={section}
                    disabled={
                      settings.motion_intensity === "reduced" ||
                      section === "social" ||
                      section === "browser"
                    }
                    className="absolute inset-0 h-full w-full"
                  >
                    <Suspense fallback={<ViewFallback />}>{renderMain()}</Suspense>
                  </GsapStage>
                </ErrorBoundary>
              </main>
            </div>
          </div>
          <StatusDeck />
        </div>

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
        <NocaOverlay />
        <ToastContainer />
      </ClickSpark>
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
        <DarwinChatProvider>
          <PulseShell />
        </DarwinChatProvider>
      </PulseProvider>
    </ErrorBoundary>
  );
}

export default App;

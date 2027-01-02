import React, {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  addDaysISO,
  formatShortDate,
  formatTimeHHMM,
  horizonForDateISO,
  normalizeDateISO,
  shiftTimeHHMM,
  todayISO,
} from "../lib/dates";
import { runStageViewTransition } from "../lib/viewTransition";
import {
  playCompletionChime,
  playFocusDoneBell,
  setFocusAmbience,
} from "../lib/sound";
import { handleNocaRequest } from "../lib/nocaBridge";
import { api } from "../lib/tauri";
import type {
  AdBlockStats,
  AiUiActionEvent,
  AnalyticsSummary,
  AppSection,
  AppSettings,
  AppUpdateInfo,
  AppUpdateProgressEvent,
  Automation,
  AutomationEngineStatus,
  AutomationRun,
  BackupInfo,
  BrainStatus,
  BrowserBookmark,
  BrowserSettings,
  BrowserTab,
  BuiltInMcpStatus,
  ClipboardItem,
  ContentDraft,
  CopilotUiEvent,
  CreateSocialAccountInput,
  CreateTaskInput,
  DarwinGraphPayload,
  Goal,
  Habit,
  Horizon,
  LocalLlmModel,
  LocalLlmStatus,
  McpElicitationRequest,
  McpLogEntry,
  McpMacro,
  McpPromptInfo,
  McpResourceInfo,
  McpServerConfig,
  McpToolInfo,
  Note,
  ScrapeRecipe,
  ScrapeSnapshot,
  SocialAccount,
  SocialModalDraft,
  Storyboard,
  StoryboardCard,
  StoryboardEdge,
  SystemMetrics,
  Tag,
  Task,
  TrendDashboardPayload,
  UpdateSocialAccountInput,
  UpdateTaskInput,
  VideoEditProject,
  VideoStyleSkill,
  WorkflowNodeStatus,
  WorkflowRigConfig,
  WorkflowRigPreset,
  WorkspacePreset,
} from "../types";

export interface ToastItem {
  id: string;
  message: string;
  tone?: "info" | "success" | "warning" | "error";
  undoAction?: () => Promise<void> | void;
  actionLabel?: string;
}

export interface FlowThread {
  id: string;
  label: string;
  actionLabel: string;
  accent: string;
  run: () => void;
}

export interface FocusTimerState {
  running: boolean;
  mode: "pomodoro" | "flow" | "short_break" | "long_break";
  totalSecs: number;
  remainingSecs: number;
  elapsedSecs: number;
  taskId: string | null;
  ambienceOn: boolean;
}

interface PulseContextValue {
  // Navigation & Motion
  section: AppSection;
  setSection: (s: AppSection) => void;
  comboCount: number;

  activeSocialId: string | null;
  selectSocialAccount: (id: string) => void;
  splitViewMode: "none" | "tasks" | "notes" | "drafts";
  setSplitViewMode: (m: "none" | "tasks" | "notes" | "drafts") => void;
  sidebarCollapsed: boolean;
  setSidebarCollapsed: (v: boolean) => void;
  selectedTaskId: string | null;
  setSelectedTaskId: (id: string | null) => void;
  pinpointedTaskId: string | null;
  pinpointTask: (
    taskOrId: string | Task,
    opts?: { view?: "auto" | "month" | "week" | "today" | "inbox"; openDrawer?: boolean }
  ) => void;
  selectedCalendarDate: string | null;
  setSelectedCalendarDate: (iso: string | null) => void;
  openCalendarOnDate: (iso?: string | null) => void;

  // Storyboard & Studio State
  storyboards: Storyboard[];
  activeBoardId: string | null;
  setActiveBoardId: (id: string | null) => void;
  boardCards: StoryboardCard[];
  boardEdges: StoryboardEdge[];
  clipboardItems: ClipboardItem[];
  workspacePresets: WorkspacePreset[];
  activePresetId: string | null;
  contentDrafts: ContentDraft[];
  activeDraftId: string | null;
  setActiveDraftId: (id: string | null) => void;
  mcpMacros: McpMacro[];
  backups: BackupInfo[];
  flowThread: FlowThread | null;
  publishFlowThread: (thread: Omit<FlowThread, "id">) => void;
  dismissFlowThread: () => void;
  openSocialSplitView: (opts: {
    accountId?: string | null;
    platform?: string;
    splitMode: "tasks" | "notes" | "drafts";
    copyText?: string;
  }) => Promise<boolean>;
  handoffToStoryboard: (opts: {
    title: string;
    body?: string;
    cardType?: StoryboardCard["card_type"];
    assetHash?: string | null;
    dataJson?: Record<string, unknown>;
    openBoard?: boolean;
  }) => Promise<void>;
  handoffToCaptionDraft: (opts: {
    title: string;
    platform?: string;
    socialAccountId?: string | null;
    hook?: string;
    caption?: string;
    hashtags?: string[];
    openVault?: boolean;
  }) => Promise<ContentDraft | null>;
  handoffToTask: (opts: {
    title: string;
    notesMd?: string;
    socialAccountId?: string | null;
    horizon?: Horizon;
    tagNames?: string[];
  }) => Promise<Task | null>;
  applyPreset: (preset: WorkspacePreset) => Promise<void>;

  // Modals & drawers
  commandPaletteOpen: boolean;
  setCommandPaletteOpen: (v: boolean) => void;
  settingsOpen: boolean;
  setSettingsOpen: (v: boolean) => void;
  shortcutsOpen: boolean;
  setShortcutsOpen: (v: boolean) => void;
  addSocialOpen: boolean;
  setAddSocialOpen: (v: boolean) => void;
  socialModalDraft: SocialModalDraft | null;
  openAddSocialModal: (preset?: {
    platform?: string;
    name?: string;
    url?: string;
    icon?: string;
    color?: string;
  }) => void;
  openEditSocialModal: (account: SocialAccount) => void;
  rolloverOpen: boolean;
  setRolloverOpen: (v: boolean) => void;
  remindersRadarOpen: boolean;
  setRemindersRadarOpen: (v: boolean) => void;
  triageDeckOpen: boolean;
  setTriageDeckOpen: (v: boolean) => void;
  aiDrawerOpen: boolean;
  setAiDrawerOpen: (v: boolean) => void;

  // Data
  tasks: Task[];
  tags: Tag[];
  goals: Goal[];
  habits: Habit[];
  notes: Note[];
  analytics: AnalyticsSummary | null;
  socialAccounts: SocialAccount[];
  focusShield: boolean;
  // Pulse Browser
  browserTabs: BrowserTab[];
  activeBrowserTabId: string | null;
  setActiveBrowserTabId: (id: string | null) => void;
  browserSettings: BrowserSettings;
  adBlockStats: AdBlockStats | null;
  browserBookmarks: BrowserBookmark[];
  scrapeRecipes: ScrapeRecipe[];
  scrapeSnapshots: ScrapeSnapshot[];
  browserCustomizeOpen: boolean;
  setBrowserCustomizeOpen: (v: boolean) => void;
  browserScraperOpen: boolean;
  setBrowserScraperOpen: (v: boolean) => void;
  activeScrapeSnapshotId: string | null;
  setActiveScrapeSnapshotId: (id: string | null) => void;
  refreshBrowser: () => Promise<void>;
  openBrowserUrl: (url: string, title?: string) => Promise<void>;
  createBrowserTab: (url?: string, title?: string, pinned?: boolean) => Promise<BrowserTab | null>;
  closeBrowserTab: (tabId: string) => Promise<void>;
  selectBrowserTab: (tabId: string) => void;
  updateBrowserSettings: (next: BrowserSettings) => Promise<void>;
  // Autonomous Trends Radar & DARWIN Evolving Brain
  trendDashboard: TrendDashboardPayload | null;
  trendsSweeping: boolean;
  refreshTrends: () => Promise<void>;
  darwinGraph: DarwinGraphPayload | null;
  refreshDarwin: () => Promise<void>;
  // Modular Workflow Rig & AI Video Editing Space
  workflowRig: WorkflowRigConfig | null;
  workflowPresets: WorkflowRigPreset[];
  refreshWorkflowRig: () => Promise<void>;
  saveWorkflowRig: (rig: WorkflowRigConfig) => Promise<void>;
  applyWorkflowPreset: (presetId: string, respectLocks?: boolean) => Promise<void>;
  setWorkflowNodeStatus: (nodeId: string, status: WorkflowNodeStatus) => Promise<void>;
  reorderWorkflowNode: (nodeId: string, delta: -1 | 1) => Promise<void>;
  editorProjects: VideoEditProject[];
  editorStyleSkills: VideoStyleSkill[];
  refreshEditor: () => Promise<void>;
  mcpServers: McpServerConfig[];
  mcpTools: McpToolInfo[];
  mcpResources: McpResourceInfo[];
  mcpPrompts: McpPromptInfo[];
  mcpLogs: McpLogEntry[];
  builtinMcp: BuiltInMcpStatus | null;
  localLlmStatus: LocalLlmStatus | null;
  localLlmModels: LocalLlmModel[];
  automations: Automation[];
  automationRuns: AutomationRun[];
  automationStatus: AutomationEngineStatus | null;
  selectedAutomationId: string | null;
  setSelectedAutomationId: (id: string | null) => void;
  highlightedNodeId: string | null;
  setHighlightedNodeId: (id: string | null) => void;
  pendingElicitation: McpElicitationRequest | null;
  setPendingElicitation: (req: McpElicitationRequest | null) => void;
  activeReviewRunId: string | null;
  setActiveReviewRunId: (runId: string | null) => void;
  brainStatus: BrainStatus | null;
  refreshBrainStatus: () => Promise<void>;
  pendingAiPrompt: string | null;
  launchAiPrompt: (prompt: string) => void;
  clearPendingAiPrompt: () => void;
  settings: AppSettings;
  appVersion: string;
  updateInfo: AppUpdateInfo | null;
  updateChecking: boolean;
  updateInstalling: boolean;
  updateProgress: AppUpdateProgressEvent | null;
  updateModalOpen: boolean;
  setUpdateModalOpen: (v: boolean) => void;
  setTransientOverlayOpen: (key: string, open: boolean) => void;
  checkForUpdates: (opts?: { silent?: boolean; openModalIfAvailable?: boolean }) => Promise<AppUpdateInfo | null>;
  installAppUpdate: () => Promise<void>;
  toasts: ToastItem[];
  loading: boolean;

  // Focus Timer (live tick state isolated in FocusTimerContext so 1s ticks never re-render unrelated views)
  activeFocusTaskId: string | null;
  startFocusTimer: (opts?: { taskId?: string | null; mode?: FocusTimerState["mode"]; mins?: number }) => void;
  pauseFocusTimer: () => void;
  resetFocusTimer: (mode?: FocusTimerState["mode"], mins?: number) => void;
  completeFocusNow: () => Promise<void>;
  toggleAmbience: () => void;

  // Actions
  pushToast: (
    message: string,
    tone?: ToastItem["tone"],
    undoAction?: () => Promise<void> | void,
    actionLabel?: string
  ) => void;
  dismissToast: (id: string) => void;
  snoozeTask: (task: Task, preset: "plus1h" | "today" | "tomorrow" | "next_week") => Promise<void>;
  refreshAll: () => Promise<void>;
  refreshProductivity: () => Promise<void>;
  refreshSocial: () => Promise<void>;
  refreshMcp: () => Promise<void>;
  refreshLocalLlm: () => Promise<void>;
  refreshAutomations: () => Promise<void>;
  refreshStudio: (boardIdOverride?: string | null) => Promise<void>;
  runAutomation: (
    id: string,
    payload?: Record<string, unknown>,
    dryRun?: boolean
  ) => Promise<AutomationRun | null>;

  createTask: (input: CreateTaskInput) => Promise<Task | null>;
  quickCapture: (text: string) => Promise<Task | null>;
  updateTask: (input: UpdateTaskInput) => Promise<Task | null>;
  toggleTaskDone: (task: Task) => Promise<void>;
  deleteTask: (task: Task) => Promise<void>;
  toggleFocusShield: (forced?: boolean) => Promise<void>;
  createSocialAccount: (input: CreateSocialAccountInput) => Promise<SocialAccount | null>;
  updateSocialAccount: (input: UpdateSocialAccountInput) => Promise<SocialAccount | null>;
  deleteSocialAccount: (id: string) => Promise<void>;
  sleepSocial: (id: string) => Promise<void>;
  sleepAllSocial: () => Promise<void>;
  updateSettings: (patch: Partial<Omit<AppSettings, "has_api_key">>) => Promise<void>;
}

const DEFAULT_SETTINGS: AppSettings = {
  theme: "dark",
  accent: "indigo",
  motion_intensity: "hyper",
  performance_mode: "full_potential",
  global_hotkey: "Ctrl+Shift+Space",
  default_sleep_mins: 15,
  focus_shield_auto: true,
  focus_sound_enabled: true,
  minimize_to_tray: true,
  reminder_notifications: true,
  auto_backup_hours: 6,
  mcp_server_port: 41937,
  mcp_server_enabled: true,
  ai_provider: "gemini",
  ai_model: "gemini-3.5-flash-lite",
  ai_endpoint: "",
  has_api_key: false,
};

const DEFAULT_BROWSER_SETTINGS: BrowserSettings = {
  tab_layout: "top",
  search_engine: "google",
  custom_search_url: "https://www.google.com/search?q=%s",
  adblock_level: "standard",
  allowlisted_domains: [],
  custom_block_domains: [],
  auto_sleep_mins: 20,
  force_dark: false,
  show_bookmarks_bar: true,
  compact_chrome: false,
  homepage_url: "pulse://newtab",
  custom_css_by_domain: {},
};

const PulseContext = createContext<PulseContextValue | null>(null);
const TelemetryContext = createContext<SystemMetrics | null>(null);
const FocusTimerContext = createContext<FocusTimerState | null>(null);

const TelemetryProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);

  useEffect(() => {
    let alive = true;
    const poll = async () => {
      if (document.visibilityState !== "visible") return;
      try {
        const m = await api.getSystemMetrics();
        if (alive) setMetrics(m);
      } catch {
        // ignore transient errors
      }
    };
    void poll();
    const interval = window.setInterval(() => void poll(), 5000);
    const onVisibility = () => {
      if (document.visibilityState === "visible") void poll();
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      alive = false;
      window.clearInterval(interval);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  return <TelemetryContext.Provider value={metrics}>{children}</TelemetryContext.Provider>;
};

const VALID_APP_SECTIONS: ReadonlySet<AppSection> = new Set<AppSection>([
  "inbox",
  "today",
  "week",
  "month",
  "goals",
  "filters",
  "notes",
  "analytics",
  "storyboard",
  "clipboard",
  "drafts",
  "local_ai",
  "automations",
  "mcp",
  "social",
  "browser",
  "trends",
  "darwin",
  "guide",
]);

function normalizeFrontendSection(raw?: string | null): AppSection | null {
  if (!raw) return null;
  const trimmed = raw.trim().toLowerCase();
  if (VALID_APP_SECTIONS.has(trimmed as AppSection)) {
    return trimmed as AppSection;
  }
  const norm = trimmed.replace(/[_-]+/g, " ").replace(/\s+/g, " ");
  const aliases: Record<string, AppSection> = {
    "this week": "week",
    weekly: "week",
    "this month": "month",
    monthly: "month",
    calendar: "month",
    plan: "today",
    tasks: "today",
    reminders: "today",
    scratchpad: "notes",
    "smart filters": "filters",
    "goals & okrs": "goals",
    "goals and okrs": "goals",
    okrs: "goals",
    studio: "storyboard",
    storyboards: "storyboard",
    "caption vault": "drafts",
    captions: "drafts",
    socials: "social",
    "social spaces": "social",
    "social media": "social",
    "web browser": "browser",
    radar: "trends",
    "trends radar": "trends",
    "local ai": "darwin",
    ai: "darwin",
    brain: "darwin",
    neural: "darwin",
    constellation: "darwin",
    workflows: "automations",
    "mcp hub": "mcp",
    "mcp protocol": "mcp",
    "darwin research": "darwin",
    "deep research": "darwin",
    "darwin vault": "darwin",
    "knowledge vault": "darwin",
    manual: "guide",
    "app manual": "guide",
    "pulse guide": "guide",
    playbook: "guide",
    "how to use": "guide",
    capabilities: "guide",
    help: "guide",
  };
  return aliases[norm] ?? null;
}

function matchSocialAccountInList(
  accounts: SocialAccount[],
  accountId?: string | null,
  platformOrName?: string | null
): SocialAccount | null {
  const idQ = (accountId ?? "").trim().toLowerCase();
  if (idQ) {
    const exact = accounts.find((a) => a.id.toLowerCase() === idQ);
    if (exact) return exact;
  }
  const q = (platformOrName ?? idQ).trim().toLowerCase();
  if (!q) return null;
  const qNoAt = q.replace(/^@/, "");
  const platAlias: Record<string, string> = {
    telegram: "telegram",
    "telegram web": "telegram",
    tg: "telegram",
    tiktok: "tiktok",
    "tik tok": "tiktok",
    instagram: "instagram",
    insta: "instagram",
    ig: "instagram",
    youtube: "youtube",
    "youtube studio": "youtube",
    yt: "youtube",
    twitter: "x",
    x: "x",
    "x / twitter": "x",
    facebook: "facebook",
    fb: "facebook",
    threads: "threads",
    linkedin: "linkedin",
    reddit: "reddit",
    discord: "discord",
  };
  const canonPlat = platAlias[q] ?? q;
  return (
    accounts.find(
      (a) =>
        (a.account_label && a.account_label.toLowerCase().replace(/^@/, "") === qNoAt) ||
        a.name.toLowerCase() === q
    ) ??
    accounts.find((a) => a.platform.toLowerCase() === canonPlat) ??
    (qNoAt.length >= 3
      ? accounts.find(
          (a) =>
            a.name.toLowerCase().includes(qNoAt) ||
            (a.account_label && a.account_label.toLowerCase().includes(qNoAt))
        ) ?? null
      : null)
  );
}

export const PulseProvider: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const [section, setSectionRaw] = useState<AppSection>("today");
  const [comboCount, setComboCount] = useState(0);
  const comboResetRef = useRef<number | null>(null);

  const [activeSocialId, setActiveSocialId] = useState<string | null>(null);
  const [splitViewMode, setSplitViewMode] = useState<"none" | "tasks" | "notes" | "drafts">("none");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(null);

  const [storyboards, setStoryboards] = useState<Storyboard[]>([]);
  const [activeBoardId, setActiveBoardId] = useState<string | null>(null);
  const [boardCards, setBoardCards] = useState<StoryboardCard[]>([]);
  const [boardEdges, setBoardEdges] = useState<StoryboardEdge[]>([]);
  const [clipboardItems, setClipboardItems] = useState<ClipboardItem[]>([]);
  const [workspacePresets, setWorkspacePresets] = useState<WorkspacePreset[]>([]);
  const [activePresetId, setActivePresetId] = useState<string | null>(null);
  const [contentDrafts, setContentDrafts] = useState<ContentDraft[]>([]);
  const [activeDraftId, setActiveDraftId] = useState<string | null>(null);
  const [flowThread, setFlowThread] = useState<FlowThread | null>(null);
  const flowThreadTimerRef = useRef<number | null>(null);
  const [mcpMacros, setMcpMacros] = useState<McpMacro[]>([]);
  const [backups, setBackups] = useState<BackupInfo[]>([]);

  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [browserCustomizeOpen, setBrowserCustomizeOpen] = useState(false);
  const [browserScraperOpen, setBrowserScraperOpen] = useState(false);
  const [activeScrapeSnapshotId, setActiveScrapeSnapshotId] = useState<string | null>(null);
  const [browserTabs, setBrowserTabs] = useState<BrowserTab[]>([]);
  const [activeBrowserTabId, setActiveBrowserTabId] = useState<string | null>(null);
  const [browserSettings, setBrowserSettings] = useState<BrowserSettings>(DEFAULT_BROWSER_SETTINGS);
  const [adBlockStats, setAdBlockStats] = useState<AdBlockStats | null>(null);
  const [browserBookmarks, setBrowserBookmarks] = useState<BrowserBookmark[]>([]);
  const [scrapeRecipes, setScrapeRecipes] = useState<ScrapeRecipe[]>([]);
  const [scrapeSnapshots, setScrapeSnapshots] = useState<ScrapeSnapshot[]>([]);
  const [trendDashboard, setTrendDashboard] = useState<TrendDashboardPayload | null>(null);
  const [trendsSweeping, setTrendsSweeping] = useState(false);
  const [darwinGraph, setDarwinGraph] = useState<DarwinGraphPayload | null>(null);
  const [addSocialOpen, setAddSocialOpenState] = useState(false);
  const [socialModalDraft, setSocialModalDraft] = useState<SocialModalDraft | null>(null);
  const setAddSocialOpen = useCallback((v: boolean) => {
    setAddSocialOpenState(v);
    if (!v) setSocialModalDraft(null);
  }, []);
  const openAddSocialModal = useCallback(
    (preset?: { platform?: string; name?: string; url?: string; icon?: string; color?: string }) => {
      if (preset?.platform) {
        setSocialModalDraft({
          mode: "add_to_platform",
          platform: preset.platform,
          name: preset.name,
          url: preset.url,
          icon: preset.icon,
          color: preset.color,
        });
      } else {
        setSocialModalDraft({ mode: "create" });
      }
      setAddSocialOpenState(true);
    },
    []
  );
  const openEditSocialModal = useCallback((account: SocialAccount) => {
    setSocialModalDraft({ mode: "edit", account });
    setAddSocialOpenState(true);
  }, []);
  const [rolloverOpen, setRolloverOpen] = useState(false);
  const [remindersRadarOpen, setRemindersRadarOpen] = useState(false);
  const [triageDeckOpen, setTriageDeckOpen] = useState(false);
  const [aiDrawerOpen, setAiDrawerOpen] = useState(false);
  const [pinpointedTaskId, setPinpointedTaskId] = useState<string | null>(null);
  const pinpointTimerRef = useRef<number | null>(null);

  const [tasks, setTasks] = useState<Task[]>([]);
  const [tags, setTags] = useState<Tag[]>([]);
  const [goals, setGoals] = useState<Goal[]>([]);
  const [habits, setHabits] = useState<Habit[]>([]);
  const [notes, setNotes] = useState<Note[]>([]);
  const [analytics, setAnalytics] = useState<AnalyticsSummary | null>(null);
  const [socialAccounts, setSocialAccounts] = useState<SocialAccount[]>([]);
  const [focusShield, setFocusShieldState] = useState(false);
  const [mcpServers, setMcpServers] = useState<McpServerConfig[]>([]);
  const [mcpTools, setMcpTools] = useState<McpToolInfo[]>([]);
  const [mcpResources, setMcpResources] = useState<McpResourceInfo[]>([]);
  const [mcpPrompts, setMcpPrompts] = useState<McpPromptInfo[]>([]);
  const [mcpLogs, setMcpLogs] = useState<McpLogEntry[]>([]);
  const [builtinMcp, setBuiltinMcp] = useState<BuiltInMcpStatus | null>(null);
  const [localLlmStatus, setLocalLlmStatus] = useState<LocalLlmStatus | null>(null);
  const [localLlmModels, setLocalLlmModels] = useState<LocalLlmModel[]>([]);
  const [automations, setAutomations] = useState<Automation[]>([]);
  const [automationRuns, setAutomationRuns] = useState<AutomationRun[]>([]);
  const [automationStatus, setAutomationStatus] = useState<AutomationEngineStatus | null>(null);
  const [selectedAutomationId, setSelectedAutomationId] = useState<string | null>(null);
  const [selectedCalendarDate, setSelectedCalendarDate] = useState<string | null>(null);
  const [highlightedNodeId, setHighlightedNodeId] = useState<string | null>(null);
  const [pendingElicitation, setPendingElicitation] = useState<McpElicitationRequest | null>(null);
  const [activeReviewRunId, setActiveReviewRunId] = useState<string | null>(null);
  const [brainStatus, setBrainStatus] = useState<BrainStatus | null>(null);
  const [pendingAiPrompt, setPendingAiPrompt] = useState<string | null>(null);
  const [workflowRig, setWorkflowRig] = useState<WorkflowRigConfig | null>(null);
  const [workflowPresets, setWorkflowPresets] = useState<WorkflowRigPreset[]>([]);
  const [editorProjects, setEditorProjects] = useState<VideoEditProject[]>([]);
  const [editorStyleSkills, setEditorStyleSkills] = useState<VideoStyleSkill[]>([]);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [appVersion, setAppVersion] = useState<string>("1.0.2");
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<AppUpdateProgressEvent | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [transientOverlays, setTransientOverlays] = useState<string[]>([]);
  const setTransientOverlayOpen = useCallback((key: string, open: boolean) => {
    setTransientOverlays((prev) => {
      const exists = prev.includes(key);
      if (open) return exists ? prev : [...prev, key];
      return exists ? prev.filter((k) => k !== key) : prev;
    });
  }, []);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [loading, setLoading] = useState(true);

  const [timer, setTimer] = useState<FocusTimerState>({
    running: false,
    mode: "pomodoro",
    totalSecs: 25 * 60,
    remainingSecs: 25 * 60,
    elapsedSecs: 0,
    taskId: null,
    ambienceOn: false,
  });

  const settingsRef = useRef(settings);
  settingsRef.current = settings;
  const activeBoardRef = useRef(activeBoardId);
  activeBoardRef.current = activeBoardId;
  const storyboardsRef = useRef(storyboards);
  storyboardsRef.current = storyboards;
  const socialAccountsRef = useRef(socialAccounts);
  socialAccountsRef.current = socialAccounts;
  const tasksRef = useRef(tasks);
  tasksRef.current = tasks;
  const sectionRef = useRef(section);
  sectionRef.current = section;

  const publishFlowThread = useCallback((thread: Omit<FlowThread, "id">) => {
    if (flowThreadTimerRef.current !== null) {
      window.clearTimeout(flowThreadTimerRef.current);
    }
    const id = `flow-${Date.now()}`;
    setFlowThread({ ...thread, id });
    flowThreadTimerRef.current = window.setTimeout(() => {
      setFlowThread((prev) => (prev?.id === id ? null : prev));
      flowThreadTimerRef.current = null;
    }, 32000);
  }, []);

  const dismissFlowThread = useCallback(() => {
    if (flowThreadTimerRef.current !== null) {
      window.clearTimeout(flowThreadTimerRef.current);
      flowThreadTimerRef.current = null;
    }
    setFlowThread(null);
  }, []);

  const pushToast = useCallback(
    (
      message: string,
      tone: ToastItem["tone"] = "info",
      undoAction?: () => Promise<void> | void,
      actionLabel?: string
    ) => {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
      setToasts((prev) => [...prev.slice(-3), { id, message, tone, undoAction, actionLabel }]);
      window.setTimeout(() => {
        setToasts((prev) => prev.filter((t) => t.id !== id));
      }, undoAction ? 6000 : 3400);
    },
    []
  );

  const dismissToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const setSection = useCallback((next: AppSection) => {
    const prev = sectionRef.current;
    const involvesNativeWebview =
      prev === "social" || prev === "browser" || next === "social" || next === "browser";
    if (next !== "social") {
      void api.hideAllSocial(true);
    }
    if (next !== "browser") {
      void api.browserHideAll();
    }
    if (prev === next || involvesNativeWebview) {
      setSectionRaw(next);
      return;
    }
    runStageViewTransition(() => {
      setSectionRaw(next);
    });
  }, []);

  const selectSocialAccount = useCallback((id: string) => {
    void api.browserHideAll();
    setActiveSocialId(id);
    setSectionRaw("social");
  }, []);

  const launchAiPrompt = useCallback((prompt: string) => {
    const clean = prompt.trim();
    if (!clean) return;
    setPendingAiPrompt(clean);
    setSectionRaw("local_ai");
    void api.hideAllSocial(true);
    void api.browserHideAll();
  }, []);

  const clearPendingAiPrompt = useCallback(() => {
    setPendingAiPrompt(null);
  }, []);

  const refreshProductivity = useCallback(async () => {
    try {
      const [t, tg, g, h, n, a] = await Promise.all([
        api.listTasks(),
        api.listTags(),
        api.listGoals(),
        api.listHabits(),
        api.listNotes(),
        api.getAnalytics(),
      ]);
      const sanitizedTasks = t.map((item) => {
        const ns = normalizeDateISO(item.scheduled_date);
        const nd = normalizeDateISO(item.due_date);
        return {
          ...item,
          scheduled_date: ns ?? nd,
          due_date: nd ?? ns,
          time_block_start: item.time_block_start ? formatTimeHHMM(item.time_block_start) || item.time_block_start : null,
          time_block_end: item.time_block_end ? formatTimeHHMM(item.time_block_end) || item.time_block_end : null,
        };
      });
      setTasks(sanitizedTasks);
      setTags(tg);
      setGoals(g);
      setHabits(h);
      setNotes(n);
      setAnalytics(a);
    } catch (e) {
      console.error("refreshProductivity failed", e);
    }
  }, []);

  const refreshSocial = useCallback(async () => {
    try {
      const [accounts, shield] = await Promise.all([
        api.listSocialAccounts(),
        api.getFocusShield(),
      ]);
      setSocialAccounts((prev) => {
        if (
          prev.length === accounts.length &&
          prev.every((p, i) => {
            const n = accounts[i];
            return (
              p.id === n.id &&
              p.name === n.name &&
              p.account_label === n.account_label &&
              p.url === n.url &&
              p.current_url === n.current_url &&
              p.color === n.color &&
              p.runtime_state === n.runtime_state &&
              p.muted === n.muted &&
              p.feed_blocker === n.feed_blocker &&
              p.zoom_level === n.zoom_level &&
              p.user_agent_mode === n.user_agent_mode &&
              p.auto_sleep_mins === n.auto_sleep_mins &&
              p.is_pinned === n.is_pinned &&
              p.sort_order === n.sort_order
            );
          })
        ) {
          return prev;
        }
        return accounts;
      });
      setFocusShieldState((prev) => (prev === shield ? prev : shield));
    } catch (e) {
      console.error("refreshSocial failed", e);
    }
  }, []);

  const refreshMcp = useCallback(async () => {
    try {
      const [servers, tools, resources, prompts, logs, builtin, macros] = await Promise.all([
        api.listMcpServers(),
        api.listMcpTools(),
        api.listMcpResources(),
        api.listMcpPrompts(),
        api.listMcpLogs(),
        api.getBuiltinMcpStatus(),
        api.listMcpMacros(),
      ]);
      setMcpServers(servers);
      setMcpTools(tools);
      setMcpResources(resources);
      setMcpPrompts(prompts);
      setMcpLogs(logs);
      setBuiltinMcp(builtin);
      setMcpMacros(macros);
    } catch (e) {
      console.error("refreshMcp failed", e);
    }
  }, []);

  const refreshLocalLlm = useCallback(async () => {
    try {
      const [st, models] = await Promise.all([
        api.getLocalLlmStatus(),
        api.listLocalLlmModels(),
      ]);
      setLocalLlmStatus(st);
      setLocalLlmModels(models);
    } catch (e) {
      console.error("refreshLocalLlm failed", e);
    }
  }, []);

  const refreshAutomations = useCallback(async () => {
    try {
      const [list, runs, status] = await Promise.all([
        api.listAutomations(),
        api.listAutomationRuns(null, 60),
        api.getAutomationEngineStatus(),
      ]);
      setAutomations(list);
      setAutomationRuns(runs);
      setAutomationStatus(status);
    } catch (e) {
      console.error("refreshAutomations failed", e);
    }
  }, []);

  const refreshBrainStatus = useCallback(async () => {
    try {
      const st = await api.getBrainStatus();
      setBrainStatus(st);
    } catch {
      // non-fatal during boot
    }
  }, []);

  const refreshStudio = useCallback(async (boardIdOverride?: string | null) => {
    try {
      const [boards, clips, presets, drafts, bks] = await Promise.all([
        api.listStoryboards(),
        api.listClipboardItems(80),
        api.listWorkspacePresets(),
        api.listContentDrafts(),
        api.listBackups(),
      ]);
      setStoryboards(boards);
      setClipboardItems(clips);
      setWorkspacePresets(presets);
      setContentDrafts(drafts);
      setBackups(bks);

      const existingActive =
        activeBoardRef.current && boards.some((b) => b.id === activeBoardRef.current)
          ? activeBoardRef.current
          : null;
      const targetBoard =
        boardIdOverride !== undefined
          ? boardIdOverride
          : existingActive ?? boards[0]?.id ?? null;

      if (targetBoard) {
        setActiveBoardId(targetBoard);
        const [cards, edges] = await Promise.all([
          api.listStoryboardCards(targetBoard),
          api.listStoryboardEdges(targetBoard),
        ]);
        setBoardCards(cards);
        setBoardEdges(edges);
      } else {
        setActiveBoardId(null);
        setBoardCards([]);
        setBoardEdges([]);
      }
    } catch (e) {
      console.error("refreshStudio failed", e);
    }
  }, []);

  // Reload cards & connectors whenever activeBoardId changes
  useEffect(() => {
    if (!activeBoardId) return;
    void Promise.all([
      api.listStoryboardCards(activeBoardId),
      api.listStoryboardEdges(activeBoardId),
    ])
      .then(([cards, edges]) => {
        setBoardCards(cards);
        setBoardEdges(edges);
      })
      .catch(() => {});
  }, [activeBoardId]);

  const refreshBrowser = useCallback(async () => {
    try {
      const [tabs, bSettings, stats, bookmarks, recipes, snaps] = await Promise.all([
        api.browserListTabs().catch(() => [] as BrowserTab[]),
        api.browserGetSettings().catch(() => DEFAULT_BROWSER_SETTINGS),
        api.browserGetAdblockStats().catch(() => null),
        api.browserListBookmarks().catch(() => [] as BrowserBookmark[]),
        api.browserListScrapeRecipes().catch(() => [] as ScrapeRecipe[]),
        api.browserListScrapeSnapshots(30).catch(() => [] as ScrapeSnapshot[]),
      ]);
      setBrowserTabs(tabs);
      setBrowserSettings(bSettings);
      if (stats) setAdBlockStats(stats);
      setBrowserBookmarks(bookmarks);
      setScrapeRecipes(recipes);
      setScrapeSnapshots(snaps);
      setActiveBrowserTabId((prev) => {
        if (prev && tabs.some((t) => t.id === prev)) return prev;
        const active = tabs.find((t) => t.is_active) ?? tabs[0];
        return active?.id ?? null;
      });
    } catch (e) {
      console.error("Failed to refresh browser state", e);
    }
  }, []);

  const selectBrowserTab = useCallback((tabId: string) => {
    void api.hideAllSocial(true);
    setActiveBrowserTabId(tabId);
    setSectionRaw("browser");
  }, []);

  const createBrowserTab = useCallback(
    async (url?: string, title?: string, pinned?: boolean): Promise<BrowserTab | null> => {
      try {
        void api.hideAllSocial(true);
        const tab = await api.browserCreateTab(url ?? null, title ?? null, pinned ?? false);
        // Immediately seed React tab list BEFORE switching section so BrowserView never sees
        // browserTabs.length === 0 and never overwrites a programmatic search tab with pulse://newtab!
        setBrowserTabs((prev) => [
          ...prev.filter((t) => t.id !== tab.id).map((t) => ({ ...t, is_active: false })),
          { ...tab, is_active: true },
        ]);
        setActiveBrowserTabId(tab.id);
        setSectionRaw("browser");
        await refreshBrowser();
        return tab;
      } catch (e) {
        pushToast(`Failed to open browser tab: ${String(e)}`, "error");
        return null;
      }
    },
    [pushToast, refreshBrowser]
  );

  const closeBrowserTab = useCallback(
    async (tabId: string) => {
      try {
        const remaining = await api.browserCloseTab(tabId);
        setBrowserTabs(remaining);
        setActiveBrowserTabId((prev) => {
          if (prev && prev !== tabId && remaining.some((t) => t.id === prev)) return prev;
          const active = remaining.find((t) => t.is_active) ?? remaining[0];
          return active?.id ?? null;
        });
      } catch (e) {
        pushToast(`Failed to close tab: ${String(e)}`, "error");
      }
    },
    [pushToast]
  );

  const openBrowserUrl = useCallback(
    async (url: string, title?: string) => {
      const clean = url.trim();
      if (!clean) {
        setSection("browser");
        return;
      }
      await createBrowserTab(clean, title);
    },
    [createBrowserTab, setSection]
  );

  const updateBrowserSettings = useCallback(
    async (next: BrowserSettings) => {
      try {
        const saved = await api.browserUpdateSettings(next);
        setBrowserSettings(saved);
        const stats = await api.browserGetAdblockStats().catch(() => null);
        if (stats) setAdBlockStats(stats);
      } catch (e) {
        pushToast(`Failed to save browser settings: ${String(e)}`, "error");
      }
    },
    [pushToast]
  );

  const refreshTrends = useCallback(async () => {
    try {
      const dash = await api.trendsGetDashboard();
      setTrendDashboard(dash);
      setTrendsSweeping(dash.is_sweeping);
    } catch (e) {
      console.error("Failed to refresh trends dashboard", e);
    }
  }, []);

  const refreshDarwin = useCallback(async () => {
    try {
      const graph = await api.darwinGetGraph();
      setDarwinGraph(graph);
    } catch (e) {
      console.error("Failed to refresh DARWIN brain", e);
    }
  }, []);

  const refreshWorkflowRig = useCallback(async () => {
    try {
      const [rig, presets] = await Promise.all([
        api.workflowGetRig(),
        api.workflowListPresets(),
      ]);
      setWorkflowRig(rig);
      setWorkflowPresets(presets);
    } catch (e) {
      console.error("Failed to refresh workflow rig", e);
    }
  }, []);

  const refreshEditor = useCallback(async () => {
    try {
      const [projects, skills] = await Promise.all([
        api.editorListProjects(),
        api.editorListStyleSkills(),
      ]);
      setEditorProjects(projects);
      setEditorStyleSkills(skills);
    } catch (e) {
      console.error("Failed to refresh video editor", e);
    }
  }, []);

  const saveWorkflowRig = useCallback(
    async (nextRig: WorkflowRigConfig) => {
      try {
        const saved = await api.workflowSaveRig(nextRig);
        setWorkflowRig(saved);
        const presets = await api.workflowListPresets();
        setWorkflowPresets(presets);
        const socialNode = saved.nodes.find((n) => n.id === "social");
        if (socialNode?.status === "detached") {
          void api.sleepAllSocial().catch(() => {});
        }
        const browserNode = saved.nodes.find((n) => n.id === "browser");
        if (browserNode?.status === "detached") {
          void api.browserSleepAll().catch(() => {});
        }
      } catch (e) {
        pushToast(`Failed saving Workflow Rig: ${String(e)}`, "error");
      }
    },
    [pushToast]
  );

  const applyWorkflowPreset = useCallback(
    async (presetId: string, respectLocks = true) => {
      try {
        const saved = await api.workflowApplyPreset(presetId, respectLocks);
        setWorkflowRig(saved);
        const presets = await api.workflowListPresets();
        setWorkflowPresets(presets);
        const matched = presets.find((p) => p.id === saved.active_preset_id);
        if (saved.nodes.find((n) => n.id === "social")?.status === "detached") {
          void api.sleepAllSocial().catch(() => {});
        }
        if (saved.nodes.find((n) => n.id === "browser")?.status === "detached") {
          void api.browserSleepAll().catch(() => {});
        }
        if (matched?.default_section && section !== "rig") {
          setSection(matched.default_section as AppSection);
        }
        pushToast(`Applied workflow preset "${matched?.name ?? presetId}"`, "success");
      } catch (e) {
        pushToast(`Workflow preset error: ${String(e)}`, "error");
      }
    },
    [pushToast, section, setSection]
  );

  const setWorkflowNodeStatus = useCallback(
    async (nodeId: string, status: WorkflowNodeStatus) => {
      if (!workflowRig) return;
      const next: WorkflowRigConfig = {
        ...workflowRig,
        nodes: workflowRig.nodes.map((n) => (n.id === nodeId ? { ...n, status } : n)),
      };
      await saveWorkflowRig(next);
      pushToast(
        status === "locked"
          ? `Locked ${nodeId.toUpperCase()} node to dock`
          : status === "detached"
            ? `Detached ${nodeId.toUpperCase()} (dormant · data preserved)`
            : status === "headless"
              ? `${nodeId.toUpperCase()} set to Headless background`
              : `Docked ${nodeId.toUpperCase()} node`,
        "info"
      );
    },
    [workflowRig, saveWorkflowRig, pushToast]
  );

  const reorderWorkflowNode = useCallback(
    async (nodeId: string, delta: -1 | 1) => {
      if (!workflowRig) return;
      const sorted = [...workflowRig.nodes].sort((a, b) => a.order - b.order);
      const idx = sorted.findIndex((n) => n.id === nodeId);
      const target = idx + delta;
      if (idx < 0 || target < 0 || target >= sorted.length) return;
      const swapped = [...sorted];
      const tmp = swapped[idx];
      swapped[idx] = swapped[target];
      swapped[target] = tmp;
      const reindexed = swapped.map((n, i) => ({ ...n, order: i }));
      await saveWorkflowRig({ ...workflowRig, nodes: reindexed });
    },
    [workflowRig, saveWorkflowRig]
  );

  const refreshAll = useCallback(async () => {
    const failsafe = window.setTimeout(() => setLoading(false), 3500);
    try {
      const sRes = await api.getSettings().catch(() => null);
      if (sRes) setSettings(sRes);
      await Promise.allSettled([
        refreshProductivity(),
        refreshSocial(),
        refreshBrowser(),
        refreshTrends(),
        refreshDarwin(),
        refreshWorkflowRig(),
        refreshEditor(),
        refreshMcp(),
        refreshLocalLlm(),
        refreshAutomations(),
        refreshStudio(),
      ]);
    } catch (e) {
      console.error("Initial load error", e);
    } finally {
      window.clearTimeout(failsafe);
      setLoading(false);
    }
  }, [
    refreshAutomations,
    refreshBrowser,
    refreshDarwin,
    refreshEditor,
    refreshLocalLlm,
    refreshMcp,
    refreshProductivity,
    refreshSocial,
    refreshStudio,
    refreshTrends,
    refreshWorkflowRig,
  ]);

  useEffect(() => {
    if (section !== "social") {
      void api.hideAllSocial(true);
    }
    if (section !== "browser") {
      void api.browserHideAll();
    }
  }, [section]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", settings.theme);
    document.documentElement.setAttribute("data-accent", settings.accent);
    document.documentElement.setAttribute("data-motion", settings.motion_intensity || "hyper");
  }, [settings.theme, settings.accent, settings.motion_intensity]);

  const hasOverlay =
    commandPaletteOpen ||
    settingsOpen ||
    shortcutsOpen ||
    addSocialOpen ||
    browserCustomizeOpen ||
    rolloverOpen ||
    remindersRadarOpen ||
    triageDeckOpen ||
    aiDrawerOpen ||
    updateModalOpen ||
    pendingElicitation !== null ||
    activeReviewRunId !== null ||
    selectedTaskId !== null ||
    transientOverlays.length > 0;

  useEffect(() => {
    if (section === "social") {
      void api.setSocialOverlayPaused(hasOverlay);
    }
    if (section === "browser") {
      void api.browserSetOverlayPaused(hasOverlay);
    }
  }, [section, hasOverlay]);

  useEffect(() => {
    void refreshAll();

    const unlisteners: Promise<() => void>[] = [
      api.onEvent("pulse://quick-capture", () => setCommandPaletteOpen(true)),
      api.onEvent("pulse://toggle-focus-shield", async () => {
        const cur = await api.getFocusShield();
        const next = await api.setFocusShield(!cur);
        setFocusShieldState(next);
        pushToast(
          next ? "Focus Shield engaged — social spaces locked & muted" : "Focus Shield disengaged",
          next ? "warning" : "info"
        );
      }),
      api.onEvent("pulse://sleep-all-social", async () => {
        const count = await api.sleepAllSocial();
        await refreshSocial();
        pushToast(`Hibernated ${count} social webview(s) — RAM reclaimed`, "success");
      }),
      api.onEvent("pulse://social-state-changed", () => void refreshSocial()),
      api.onEvent<{ account_id: string; url: string }>("pulse://social-url-changed", (ev) => {
        setSocialAccounts((prev) =>
          prev.map((a) => (a.id === ev.account_id ? { ...a, current_url: ev.url } : a))
        );
      }),
      api.onEvent("pulse://browser-state-changed", () => void refreshBrowser()),
      api.onEvent<{ tab_id: string; url: string; title?: string }>(
        "pulse://browser-url-changed",
        (ev) => {
          setBrowserTabs((prev) =>
            prev.map((t) =>
              t.id === ev.tab_id
                ? { ...t, url: ev.url, title: ev.title && ev.title.trim() ? ev.title : t.title }
                : t
            )
          );
        }
      ),
      api.onEvent<{ tab_id: string; tab_blocked: number; total_blocked: number; host?: string }>(
        "pulse://browser-adblock-tick",
        (ev) => {
          setBrowserTabs((prev) =>
            prev.map((t) =>
              t.id === ev.tab_id
                ? {
                    ...t,
                    blocked_count: ev.tab_blocked,
                    blocked_hosts:
                      ev.host && !t.blocked_hosts.includes(ev.host)
                        ? [ev.host, ...t.blocked_hosts].slice(0, 12)
                        : t.blocked_hosts,
                  }
                : t
            )
          );
          setAdBlockStats((prev) =>
            prev
              ? {
                  ...prev,
                  total_blocked: ev.total_blocked,
                  tab_blocked: ev.tab_blocked,
                  est_mb_saved: +((ev.total_blocked * 68) / 1024).toFixed(2),
                  recent_hosts:
                    ev.host && !prev.recent_hosts.includes(ev.host)
                      ? [ev.host, ...prev.recent_hosts].slice(0, 20)
                      : prev.recent_hosts,
                }
              : prev
          );
        }
      ),
      api.onEvent<ScrapeSnapshot>("pulse://browser-scrape-ready", (snap) => {
        setScrapeSnapshots((prev) => [snap, ...prev.filter((s) => s.id !== snap.id)].slice(0, 40));
        setActiveScrapeSnapshotId(snap.id);
      }),
      api.onEvent("pulse://trends-updated", () => void refreshTrends()),
      api.onEvent<{ sweeping: boolean }>("pulse://trends-sweep-state", (ev) => {
        setTrendsSweeping(Boolean(ev?.sweeping));
      }),
      api.onEvent("pulse://darwin-updated", () => void refreshDarwin()),
      api.onEvent<McpLogEntry>("pulse://mcp-log", (entry) => {
        setMcpLogs((prev) => [...prev.slice(-249), entry]);
      }),
      api.onEvent("pulse://mcp-status-changed", () => void refreshMcp()),
      api.onEvent("pulse://llm-status-changed", () => void refreshLocalLlm()),
      api.onEvent("pulse://automations-changed", () => void refreshAutomations()),
      api.onEvent("pulse://automation-run-updated", () => void refreshAutomations()),
      api.onEvent<{ title: string; body: string }>("pulse://automation-toast", (ev) => {
        pushToast(`${ev.title}: ${ev.body}`, "success");
      }),
      api.onEvent<{ run_id?: string; automation_name: string; prompt: string }>(
        "pulse://automation-approval-needed",
        (ev) => {
          pushToast(`Studio Review ready: ${ev.automation_name}`, "warning");
          void refreshAutomations().then(() => {
            if (ev.run_id) {
              setActiveReviewRunId(ev.run_id);
            }
          });
        }
      ),
      api.onEvent("pulse://clipboard-updated", () => {
        void api.listClipboardItems(80).then(setClipboardItems).catch(() => {});
      }),
      api.onEvent("pulse://storyboard-updated", () => void refreshStudio()),
      api.onEvent<WorkflowRigConfig>("pulse://workflow-rig-updated", (rig) => {
        if (rig && Array.isArray(rig.nodes)) {
          setWorkflowRig(rig);
          void api.workflowListPresets().then(setWorkflowPresets).catch(() => {});
        } else {
          void refreshWorkflowRig();
        }
      }),
      api.onEvent("pulse://editor-updated", () => void refreshEditor()),
      api.onEvent<{ domain?: string; source?: string }>("pulse://sync", (ev) => {
        const dom = ev?.domain || "all";
        scheduleLiveSync(dom);
      }),
      api.onEvent("pulse://action-ledger-updated", () => {
        scheduleLiveSync("all");
      }),
      api.onEvent("pulse://external-data-mutated", () => {
        scheduleLiveSync("all");
      }),
      api.onEvent<McpElicitationRequest>("pulse://mcp-elicitation-request", (req) => {
        setPendingElicitation(req);
      }),
      api.onEvent<AppUpdateInfo>("pulse://update-available", (info) => {
        setUpdateInfo(info);
        if (info.available && info.version) {
          pushToast(
            `Pulse v${info.version} is available (Ed25519 signed)`,
            "success",
            () => setUpdateModalOpen(true),
            "View Update"
          );
        }
      }),
      api.onEvent<AppUpdateProgressEvent>("pulse://update-progress", (prog) => {
        setUpdateProgress(prog);
        if (prog.phase === "error") {
          setUpdateInstalling(false);
        }
      }),
      api.onEvent("pulse://check-updates", () => {
        setUpdateModalOpen(true);
        void api
          .checkForUpdates(false)
          .then((info) => setUpdateInfo(info))
          .catch(() => {});
      }),
    ];

    void api.getAppVersion().then(setAppVersion).catch(() => {});
    void api
      .getCachedUpdateInfo()
      .then((cached) => {
        if (cached) setUpdateInfo(cached);
      })
      .catch(() => {});

    let syncTimer: number | null = null;
    let pendingDomain: "productivity" | "all" = "productivity";
    function scheduleLiveSync(domain: string) {
      if (
        domain === "all" ||
        domain === "studio" ||
        domain === "storyboard" ||
        domain === "automations"
      ) {
        pendingDomain = "all";
      }
      if (syncTimer !== null) return;
      syncTimer = window.setTimeout(() => {
        syncTimer = null;
        const mode = pendingDomain;
        pendingDomain = "productivity";
        void refreshProductivity();
        void refreshBrainStatus();
        if (mode === "all") {
          void refreshStudio();
          void refreshAutomations();
          void refreshSocial();
          void refreshBrowser();
          void refreshTrends();
          void refreshDarwin();
          void api.getBuiltinMcpStatus().then(setBuiltinMcp).catch(() => {});
        }
      }, 65);
    }

    let lastFocusSyncAt = 0;
    const triggerFocusSync = () => {
      const now = Date.now();
      // Clicking between a native Social WebView2 and the Pulse UI fires `window.focus` on every
      // click — throttle focus-triggered full reloads so normal navigation stays instant.
      if (now - lastFocusSyncAt < 4000) return;
      lastFocusSyncAt = now;
      scheduleLiveSync("all");
    };
    const onWindowFocus = () => triggerFocusSync();
    const onVisibility = () => {
      if (document.visibilityState === "visible") triggerFocusSync();
    };
    window.addEventListener("focus", onWindowFocus);
    document.addEventListener("visibilitychange", onVisibility);

    void refreshBrainStatus();

    return () => {
      if (syncTimer !== null) window.clearTimeout(syncTimer);
      window.removeEventListener("focus", onWindowFocus);
      document.removeEventListener("visibilitychange", onVisibility);
      unlisteners.forEach((p) => p.then((fn) => fn()).catch(() => {}));
    };
  }, [pushToast, refreshAll, refreshAutomations, refreshBrainStatus, refreshBrowser, refreshDarwin, refreshLocalLlm, refreshMcp, refreshProductivity, refreshSocial, refreshStudio, refreshTrends]);

  const timerRef = useRef(timer);
  timerRef.current = timer;

  const logCompletedTimer = useCallback(
    async (snapshot: FocusTimerState) => {
      const mins = Math.max(1, Math.round(snapshot.elapsedSecs / 60));
      setFocusAmbience(false);
      playFocusDoneBell(settingsRef.current.focus_sound_enabled);
      try {
        await api.logFocusSession(snapshot.taskId, mins, snapshot.mode, true);
        await refreshProductivity();
        pushToast(`Deep work complete — logged ${mins}m`, "success");
      } catch (e) {
        pushToast(`Failed logging focus session: ${String(e)}`, "error");
      }
    },
    [pushToast, refreshProductivity]
  );

  useEffect(() => {
    if (!timer.running) return;
    const id = window.setInterval(() => {
      setTimer((prev) => {
        if (!prev.running) return prev;
        if (prev.mode === "flow") {
          return { ...prev, elapsedSecs: prev.elapsedSecs + 1 };
        }
        if (prev.remainingSecs <= 1) {
          const finished: FocusTimerState = {
            ...prev,
            running: false,
            remainingSecs: 0,
            elapsedSecs: prev.elapsedSecs + 1,
            ambienceOn: false,
          };
          void logCompletedTimer(finished);
          return finished;
        }
        return {
          ...prev,
          remainingSecs: prev.remainingSecs - 1,
          elapsedSecs: prev.elapsedSecs + 1,
        };
      });
    }, 1000);
    return () => window.clearInterval(id);
  }, [timer.running, logCompletedTimer]);

  const toggleFocusShield = useCallback(
    async (forced?: boolean) => {
      const target = forced !== undefined ? forced : !focusShield;
      const actual = await api.setFocusShield(target);
      setFocusShieldState(actual);
      pushToast(
        actual
          ? "Focus Shield ON — social tabs locked & audio muted"
          : "Focus Shield OFF — social spaces unlocked",
        actual ? "warning" : "info"
      );
    },
    [focusShield, pushToast]
  );

  const applyPreset = useCallback(
    async (preset: WorkspacePreset) => {
      setActivePresetId(preset.id);
      if (preset.storyboard_id) {
        setActiveBoardId(preset.storyboard_id);
      }
      setSplitViewMode(preset.split_view_mode);
      if (preset.target_section === "social" && preset.social_account_id) {
        await api.browserHideAll();
        const shieldActual = await api.setFocusShield(preset.focus_shield);
        setFocusShieldState(shieldActual);
        setActiveSocialId(preset.social_account_id);
        setSectionRaw("social");
      } else {
        // Switch away and hide/clear active WebViews BEFORE updating Focus Shield
        // so `setFocusShield(false)` can never resurrect a hidden Social/Browser WebView over other tabs!
        setSectionRaw(preset.target_section);
        await api.hideAllSocial(true);
        if (preset.target_section !== "browser") {
          await api.browserHideAll();
        }
        const shieldActual = await api.setFocusShield(preset.focus_shield);
        setFocusShieldState(shieldActual);
      }
      pushToast(`Switched to "${preset.name}" workspace preset`, "success");
    },
    [pushToast]
  );

  const startFocusTimer = useCallback(
    (opts?: { taskId?: string | null; mode?: FocusTimerState["mode"]; mins?: number }) => {
      setTimer((prev) => {
        const mode = opts?.mode ?? prev.mode;
        const defaultMins =
          mode === "pomodoro" ? 25 : mode === "short_break" ? 5 : mode === "long_break" ? 15 : 45;
        const mins = opts?.mins ?? (opts?.mode ? defaultMins : Math.ceil(prev.totalSecs / 60));
        const resetClock = opts?.mode !== undefined || opts?.mins !== undefined || prev.remainingSecs <= 0;
        return {
          ...prev,
          running: true,
          mode,
          taskId: opts?.taskId !== undefined ? opts.taskId : prev.taskId,
          totalSecs: resetClock ? mins * 60 : prev.totalSecs,
          remainingSecs: resetClock ? mins * 60 : prev.remainingSecs,
          elapsedSecs: resetClock ? 0 : prev.elapsedSecs,
        };
      });
      if (settingsRef.current.focus_shield_auto && (opts?.mode ?? timerRef.current.mode) !== "short_break") {
        void toggleFocusShield(true);
      }
      void api.emitAutomationEvent("focus_timer_started", {
        mode: opts?.mode ?? timerRef.current.mode,
        mins: opts?.mins ?? Math.ceil(timerRef.current.totalSecs / 60),
        task_id: opts?.taskId ?? timerRef.current.taskId,
      });
    },
    [toggleFocusShield]
  );

  const pauseFocusTimer = useCallback(() => {
    setTimer((prev) => ({ ...prev, running: false }));
    setFocusAmbience(false);
  }, []);

  const resetFocusTimer = useCallback((mode?: FocusTimerState["mode"], mins?: number) => {
    const m = mode ?? timerRef.current.mode;
    const dur = mins ?? (m === "pomodoro" ? 25 : m === "short_break" ? 5 : m === "long_break" ? 15 : 45);
    setFocusAmbience(false);
    setTimer((prev) => ({
      ...prev,
      running: false,
      mode: m,
      totalSecs: dur * 60,
      remainingSecs: dur * 60,
      elapsedSecs: 0,
      ambienceOn: false,
    }));
  }, []);

  // Live AI Workspace Action Bus: executes timer, Focus Shield, Storyboard & Split-View commands from Local AI
  useEffect(() => {
    const unsub = api.onEvent<AiUiActionEvent>("pulse://ai-ui-action", (ev) => {
      if (ev.type === "focus_control") {
        if (ev.action === "pause") {
          pauseFocusTimer();
          pushToast("AI paused Focus Timer", "info");
        } else if (ev.action === "reset") {
          resetFocusTimer(ev.mode, ev.mins);
          pushToast("AI reset Focus Timer", "info");
        } else {
          startFocusTimer({
            taskId: ev.task_id ?? null,
            mode: ev.mode ?? "pomodoro",
            mins: ev.mins ?? 25,
          });
          pushToast(`AI started ${ev.mins ?? 25}m ${ev.mode ?? "pomodoro"} focus session`, "success");
        }
        if (ev.focus_shield !== undefined && ev.focus_shield !== null) {
          void toggleFocusShield(ev.focus_shield);
        }
        if (ev.ambience !== undefined && ev.ambience !== null) {
          setFocusAmbience(ev.ambience);
          setTimer((prev) => ({ ...prev, ambienceOn: Boolean(ev.ambience) }));
        }
      } else if (ev.type === "open_storyboard" && ev.board_id) {
        setActiveBoardId(ev.board_id);
        void refreshStudio(ev.board_id);
        pushToast("AI generated a connected Storyboard with Flow Arrows!", "success");
      } else if (ev.type === "switch_workspace") {
        void (async () => {
          if (ev.board_id) setActiveBoardId(ev.board_id);
          if (ev.split_view) setSplitViewMode(ev.split_view);
          if (ev.date && /^\d{4}-\d{2}-\d{2}/.test(ev.date)) {
            setSelectedCalendarDate(ev.date.slice(0, 10));
          }
          const rawSecLow = (ev.section ?? "").trim().toLowerCase();
          if (rawSecLow === "darwin_research" || rawSecLow === "deep_research") {
            sessionStorage.setItem(
              "pulse:pending_darwin_stage",
              JSON.stringify({ mode: "research" })
            );
            setSectionRaw("darwin");
            await api.hideAllSocial(true);
            await api.browserHideAll();
            window.dispatchEvent(new CustomEvent("pulse:darwin-stage-mode", { detail: { mode: "research" } }));
            pushToast("AI opened DARWIN → Deep Research", "info");
            return;
          }
          if (rawSecLow === "darwin_vault" || rawSecLow === "knowledge_vault") {
            sessionStorage.setItem(
              "pulse:pending_darwin_stage",
              JSON.stringify({ mode: "vault" })
            );
            setSectionRaw("darwin");
            await api.hideAllSocial(true);
            await api.browserHideAll();
            window.dispatchEvent(new CustomEvent("pulse:darwin-stage-mode", { detail: { mode: "vault" } }));
            pushToast("AI opened DARWIN → Knowledge Vault", "info");
            return;
          }
          const matchedSocial =
            ev.social_account_id || ev.social_platform
              ? matchSocialAccountInList(
                  socialAccountsRef.current,
                  ev.social_account_id,
                  ev.social_platform
                )
              : ev.section && !normalizeFrontendSection(ev.section)
                ? matchSocialAccountInList(socialAccountsRef.current, null, ev.section)
                : null;
          const resolvedSection =
            matchedSocial || ev.section === "social"
              ? ("social" as AppSection)
              : normalizeFrontendSection(ev.section);

          if (resolvedSection === "social") {
            await api.browserHideAll();
            if (ev.focus_shield !== undefined && ev.focus_shield !== null) {
              await toggleFocusShield(ev.focus_shield);
            }
            const targetId =
              matchedSocial?.id ??
              ev.social_account_id ??
              socialAccountsRef.current[0]?.id ??
              null;
            if (targetId) {
              selectSocialAccount(targetId);
            } else {
              setSectionRaw("social");
            }
          } else if (resolvedSection) {
            setSectionRaw(resolvedSection);
            await api.hideAllSocial(true);
            if (resolvedSection !== "browser") {
              await api.browserHideAll();
            }
            if (ev.focus_shield !== undefined && ev.focus_shield !== null) {
              await toggleFocusShield(ev.focus_shield);
            }
          }
          pushToast(
            `AI switched workspace → ${ev.display_name ?? matchedSocial?.name ?? resolvedSection ?? "ready"}`,
            "info"
          );
        })();
      }
    });
    return () => {
      void unsub.then((fn) => fn());
    };
  }, [
    pauseFocusTimer,
    pushToast,
    refreshStudio,
    resetFocusTimer,
    selectSocialAccount,
    setSection,
    startFocusTimer,
    toggleFocusShield,
  ]);

  // Report live UI telemetry into Rust BrainManager (Layer 1 Manifesto awareness)
  const activeBoardObj = storyboards.find((b) => b.id === activeBoardId) ?? null;
  const activeSocialObj = socialAccounts.find((a) => a.id === activeSocialId) ?? null;
  const activeFocusTaskObj = tasks.find((t) => t.id === timer.taskId) ?? null;
  useEffect(() => {
    void api
      .reportUiContext({
        active_section: section,
        active_storyboard_id: activeBoardObj?.id ?? null,
        active_storyboard_name: activeBoardObj?.name ?? null,
        active_social_id: activeSocialObj?.id ?? null,
        active_social_name: activeSocialObj?.name ?? null,
        active_automation_id: selectedAutomationId,
        focus_timer_running: timer.running,
        focus_timer_mode: timer.mode,
        focus_timer_remaining_secs: timer.remainingSecs,
        focus_task_title: activeFocusTaskObj?.title ?? null,
      })
      .catch(() => {});
  }, [
    section,
    activeBoardObj?.id,
    activeBoardObj?.name,
    activeSocialObj?.id,
    activeSocialObj?.name,
    selectedAutomationId,
    timer.running,
    timer.mode,
    activeFocusTaskObj?.title,
  ]);

  // Listen for `pulse:copilot_ui` live UI commands from Local AI & external MCP hosts (`drive_ui`)
  useEffect(() => {
    const unsub = api.onEvent<CopilotUiEvent>("pulse:copilot_ui", (ev) => {
      const p = ev.payload ?? {};
      switch (ev.command) {
        case "navigate": {
          const rawTarget = String(p.section ?? p.tab ?? p.target ?? "");
          const rawLow = rawTarget.trim().toLowerCase();
          if (rawLow === "darwin_research" || rawLow === "deep_research" || rawLow === "deep research") {
            sessionStorage.setItem(
              "pulse:pending_darwin_stage",
              JSON.stringify({ mode: "research" })
            );
            void api.hideAllSocial(true);
            void api.browserHideAll();
            setSectionRaw("darwin");
            window.dispatchEvent(new CustomEvent("pulse:darwin-stage-mode", { detail: { mode: "research" } }));
            break;
          }
          if (rawLow === "darwin_vault" || rawLow === "knowledge_vault" || rawLow === "darwin vault") {
            sessionStorage.setItem(
              "pulse:pending_darwin_stage",
              JSON.stringify({ mode: "vault" })
            );
            void api.hideAllSocial(true);
            void api.browserHideAll();
            setSectionRaw("darwin");
            window.dispatchEvent(new CustomEvent("pulse:darwin-stage-mode", { detail: { mode: "vault" } }));
            break;
          }
          const navDate =
            typeof p.date === "string"
              ? p.date
              : typeof p.selected_date === "string"
                ? p.selected_date
                : null;
          if (navDate && /^\d{4}-\d{2}-\d{2}/.test(navDate)) {
            setSelectedCalendarDate(navDate.slice(0, 10));
          }
          if (
            typeof p.split_view === "string" &&
            ["none", "tasks", "notes", "drafts"].includes(p.split_view)
          ) {
            setSplitViewMode(p.split_view as "none" | "tasks" | "notes" | "drafts");
          }
          const rawAccId = typeof p.social_account_id === "string" ? p.social_account_id : null;
          const rawPlat = typeof p.social_platform === "string" ? p.social_platform : null;
          const matchedSocial =
            rawAccId || rawPlat
              ? matchSocialAccountInList(socialAccountsRef.current, rawAccId, rawPlat)
              : rawTarget && !normalizeFrontendSection(rawTarget)
                ? matchSocialAccountInList(socialAccountsRef.current, null, rawTarget)
                : null;
          const resolvedSection =
            matchedSocial || rawTarget.trim().toLowerCase() === "social"
              ? ("social" as AppSection)
              : normalizeFrontendSection(rawTarget);

          if (resolvedSection === "social") {
            void api.browserHideAll();
            const targetId =
              matchedSocial?.id ?? rawAccId ?? socialAccountsRef.current[0]?.id ?? null;
            if (targetId) {
              selectSocialAccount(targetId);
            } else {
              setSectionRaw("social");
            }
          } else if (resolvedSection) {
            void api.hideAllSocial(true);
            if (resolvedSection !== "browser") {
              void api.browserHideAll();
            }
            setSectionRaw(resolvedSection);
          }
          break;
        }
        case "open_browser_url": {
          const url = String(p.url ?? "pulse://newtab");
          const title = typeof p.title === "string" ? p.title : undefined;
          void openBrowserUrl(url, title);
          break;
        }
        case "wake_browser_tab": {
          const tabId = String(p.tab_id ?? p.id ?? "");
          void api.hideAllSocial(true);
          if (tabId) {
            sessionStorage.setItem("pulse:pending_wake_tab", tabId);
            setActiveBrowserTabId(tabId);
          }
          setSectionRaw("browser");
          if (tabId) {
            window.dispatchEvent(
              new CustomEvent("pulse:wake-browser-tab", { detail: { tabId } })
            );
            window.setTimeout(() => {
              window.dispatchEvent(
                new CustomEvent("pulse:wake-browser-tab", { detail: { tabId } })
              );
            }, 140);
          }
          break;
        }
        case "open_darwin_research": {
          const query = typeof p.query === "string" ? p.query : "";
          const runId = typeof p.run_id === "string" ? p.run_id : undefined;
          const running = typeof p.running === "boolean" ? p.running : undefined;
          const autoRun = typeof p.auto_run === "boolean" ? p.auto_run : undefined;
          const detail = { query, runId, running, autoRun };
          sessionStorage.setItem(
            "pulse:pending_darwin_stage",
            JSON.stringify({ mode: "research", ...detail })
          );
          void api.hideAllSocial(true);
          void api.browserHideAll();
          setSectionRaw("darwin");
          window.dispatchEvent(new CustomEvent("pulse:darwin-deep-research", { detail }));
          window.setTimeout(() => {
            window.dispatchEvent(new CustomEvent("pulse:darwin-deep-research", { detail }));
          }, 150);
          break;
        }
        case "open_darwin_vault": {
          sessionStorage.setItem(
            "pulse:pending_darwin_stage",
            JSON.stringify({ mode: "vault" })
          );
          void api.hideAllSocial(true);
          void api.browserHideAll();
          setSectionRaw("darwin");
          window.dispatchEvent(new CustomEvent("pulse:darwin-stage-mode", { detail: { mode: "vault" } }));
          break;
        }
        case "open_automation": {
          const autoId = String(p.automation_id ?? p.id ?? "");
          if (autoId) setSelectedAutomationId(autoId);
          void api.hideAllSocial(true);
          void api.browserHideAll();
          setSectionRaw("automations");
          void refreshAutomations();
          break;
        }
        case "highlight_node": {
          const autoId = String(p.automation_id ?? "");
          const nodeId = String(p.node_id ?? "");
          if (autoId) setSelectedAutomationId(autoId);
          if (nodeId) {
            setHighlightedNodeId(nodeId);
            window.setTimeout(() => {
              setHighlightedNodeId((cur) => (cur === nodeId ? null : cur));
            }, 6000);
          }
          void api.hideAllSocial(true);
          void api.browserHideAll();
          setSectionRaw("automations");
          break;
        }
        case "open_storyboard": {
          const boardId = String(p.board_id ?? p.storyboard_id ?? "");
          if (boardId) {
            setActiveBoardId(boardId);
            void refreshStudio(boardId);
          }
          void api.hideAllSocial(true);
          void api.browserHideAll();
          setSectionRaw("storyboard");
          break;
        }
        case "open_social_split": {
          const split = String(p.split_view ?? "drafts") as "none" | "tasks" | "notes" | "drafts";
          setSplitViewMode(split);
          const accId = String(p.social_account_id ?? "");
          if (accId) {
            selectSocialAccount(accId);
          } else if (socialAccountsRef.current[0]) {
            selectSocialAccount(socialAccountsRef.current[0].id);
          }
          break;
        }
        case "pinpoint_task": {
          const tid = String(p.task_id ?? p.id ?? "");
          if (tid) {
            const view = (typeof p.view === "string" ? p.view : "auto") as
              | "auto"
              | "month"
              | "week"
              | "today"
              | "inbox";
            const found = tasksRef.current.find((t) => t.id === tid);
            const effDate = found?.scheduled_date || found?.due_date || null;
            if (effDate) setSelectedCalendarDate(effDate.slice(0, 10));
            const targetSec: AppSection =
              view !== "auto"
                ? view
                : effDate
                  ? "month"
                  : found?.horizon === "inbox"
                    ? "inbox"
                    : found?.horizon === "week"
                      ? "week"
                      : "today";
            void api.hideAllSocial(true);
            void api.browserHideAll();
            setSectionRaw(targetSec);
            setPinpointedTaskId(tid);
            if (pinpointTimerRef.current) window.clearTimeout(pinpointTimerRef.current);
            pinpointTimerRef.current = window.setTimeout(() => {
              setPinpointedTaskId((cur) => (cur === tid ? null : cur));
            }, 3800);
            const tryScroll = (attemptsLeft: number) => {
              const el = document.querySelector(`[data-task-id="${CSS.escape(tid)}"]`);
              if (el) {
                el.scrollIntoView({ behavior: "smooth", block: "center" });
              } else if (attemptsLeft > 0) {
                window.setTimeout(() => tryScroll(attemptsLeft - 1), 110);
              }
            };
            window.setTimeout(() => tryScroll(5), 90);
          }
          break;
        }
        case "toggle_focus_shield": {
          const forced = typeof p.active === "boolean" ? p.active : undefined;
          void toggleFocusShield(forced);
          break;
        }
        case "open_modal": {
          const modal = String(p.modal ?? p.target ?? "settings").toLowerCase();
          const tab = typeof p.tab === "string" ? p.tab : null;
          if (modal === "settings") {
            setSettingsOpen(true);
            if (tab) {
              window.setTimeout(() => {
                window.dispatchEvent(new CustomEvent("pulse:open-settings-tab", { detail: { tab } }));
              }, 35);
            }
          } else if (modal === "command_palette" || modal === "palette") {
            setCommandPaletteOpen(true);
          } else if (modal === "shortcuts") {
            setShortcutsOpen(true);
          } else if (modal === "triage" || modal === "triage_deck") {
            setTriageDeckOpen(true);
          } else if (modal === "copilot_drawer" || modal === "ai_drawer") {
            setAiDrawerOpen(true);
          } else if (modal === "add_social") {
            setAddSocialOpen(true);
          } else if (modal === "browser_customize") {
            setBrowserCustomizeOpen(true);
          } else if (modal === "rollover") {
            setRolloverOpen(true);
          } else if (modal === "update") {
            setUpdateModalOpen(true);
          }
          break;
        }
        case "close_modal": {
          setSettingsOpen(false);
          setCommandPaletteOpen(false);
          setShortcutsOpen(false);
          setTriageDeckOpen(false);
          setAiDrawerOpen(false);
          setAddSocialOpen(false);
          setBrowserCustomizeOpen(false);
          setRolloverOpen(false);
          setUpdateModalOpen(false);
          break;
        }
      }
    });
    return () => {
      void unsub.then((fn) => fn());
    };
  }, [openBrowserUrl, refreshAutomations, refreshStudio, selectSocialAccount, setAddSocialOpen, toggleFocusShield]);

  // Listen for synchronous Pulse-NOCA observation & DOM control requests (`pulse://noca-request`)
  useEffect(() => {
    const callbacks = {
      getActiveSection: () => sectionRef.current,
      navigate: (
        target: AppSection,
        date?: string | null,
        socialAccountId?: string | null,
        socialPlatform?: string | null
      ) => {
        if (date && /^\d{4}-\d{2}-\d{2}/.test(date)) {
          setSelectedCalendarDate(date.slice(0, 10));
        }
        const matchedSocial =
          socialAccountId || socialPlatform
            ? matchSocialAccountInList(socialAccountsRef.current, socialAccountId, socialPlatform)
            : target && !normalizeFrontendSection(target)
              ? matchSocialAccountInList(socialAccountsRef.current, null, target)
              : null;
        const resolved =
          matchedSocial || String(target).trim().toLowerCase() === "social"
            ? ("social" as AppSection)
            : normalizeFrontendSection(target);

        if (resolved === "social") {
          void api.browserHideAll();
          const targetId =
            matchedSocial?.id ?? socialAccountId ?? socialAccountsRef.current[0]?.id ?? null;
          if (targetId) {
            selectSocialAccount(targetId);
          } else {
            setSectionRaw("social");
          }
          return;
        }
        if (resolved) {
          void api.hideAllSocial(true);
          if (resolved !== "browser") {
            void api.browserHideAll();
          }
          setSectionRaw(resolved);
        }
      },
      openModal: (rawModal: string, tab?: string | null) => {
        const modal = rawModal.trim().toLowerCase();
        if (modal === "settings") {
          setSettingsOpen(true);
          if (tab) {
            window.setTimeout(() => {
              window.dispatchEvent(new CustomEvent("pulse:open-settings-tab", { detail: { tab } }));
            }, 35);
          }
          return true;
        }
        if (modal === "command_palette" || modal === "palette") {
          setCommandPaletteOpen(true);
          return true;
        }
        if (modal === "shortcuts") {
          setShortcutsOpen(true);
          return true;
        }
        if (modal === "triage" || modal === "triage_deck") {
          setTriageDeckOpen(true);
          return true;
        }
        if (modal === "copilot_drawer" || modal === "ai_drawer") {
          setAiDrawerOpen(true);
          return true;
        }
        if (modal === "add_social") {
          setAddSocialOpen(true);
          return true;
        }
        if (modal === "browser_customize") {
          setBrowserCustomizeOpen(true);
          return true;
        }
        if (modal === "rollover") {
          setRolloverOpen(true);
          return true;
        }
        if (modal === "update") {
          setUpdateModalOpen(true);
          return true;
        }
        return false;
      },
      closeModal: (rawModal?: string | null) => {
        const m = (rawModal ?? "").trim().toLowerCase();
        if (!m || m === "all" || m === "active_modal") {
          setSettingsOpen(false);
          setCommandPaletteOpen(false);
          setShortcutsOpen(false);
          setTriageDeckOpen(false);
          setAiDrawerOpen(false);
          setAddSocialOpen(false);
          setBrowserCustomizeOpen(false);
          setRolloverOpen(false);
          setUpdateModalOpen(false);
          return true;
        }
        if (m === "settings") setSettingsOpen(false);
        else if (m === "command_palette" || m === "palette") setCommandPaletteOpen(false);
        else if (m === "shortcuts") setShortcutsOpen(false);
        else if (m === "triage" || m === "triage_deck") setTriageDeckOpen(false);
        else if (m === "copilot_drawer" || m === "ai_drawer") setAiDrawerOpen(false);
        else if (m === "add_social") setAddSocialOpen(false);
        else if (m === "browser_customize") setBrowserCustomizeOpen(false);
        else if (m === "rollover") setRolloverOpen(false);
        else if (m === "update") setUpdateModalOpen(false);
        return true;
      },
    };

    const unsub = api.onEvent<unknown>("pulse://noca-request", (req) => {
      void handleNocaRequest(req, callbacks);
    });
    return () => {
      void unsub.then((fn) => fn());
    };
  }, [selectSocialAccount, setAddSocialOpen]);

  const openCalendarOnDate = useCallback(
    (iso?: string | null) => {
      if (iso && /^\d{4}-\d{2}-\d{2}/.test(iso)) {
        setSelectedCalendarDate(iso.slice(0, 10));
      }
      setSection("month");
    },
    [setSection]
  );

  const pinpointTask = useCallback(
    (
      taskOrId: string | Task,
      opts?: { view?: "auto" | "month" | "week" | "today" | "inbox"; openDrawer?: boolean }
    ) => {
      const task =
        typeof taskOrId === "string"
          ? tasksRef.current.find((t) => t.id === taskOrId) ?? null
          : taskOrId;
      const tid = typeof taskOrId === "string" ? taskOrId : taskOrId.id;
      const effDate = task?.scheduled_date || task?.due_date || null;
      const requested = opts?.view ?? "auto";

      let targetSec: AppSection;
      if (requested !== "auto") {
        targetSec = requested;
      } else if (effDate) {
        targetSec = "month";
      } else if (task?.horizon === "inbox" || task?.status === "inbox") {
        targetSec = "inbox";
      } else if (task?.horizon === "week") {
        targetSec = "week";
      } else if (task?.horizon === "backlog") {
        targetSec = "filters";
      } else {
        targetSec = "today";
      }

      if (effDate) {
        setSelectedCalendarDate(effDate.slice(0, 10));
      }
      setSection(targetSec);
      if (opts?.openDrawer) {
        setSelectedTaskId(tid);
      }
      setPinpointedTaskId(tid);
      if (pinpointTimerRef.current) window.clearTimeout(pinpointTimerRef.current);
      pinpointTimerRef.current = window.setTimeout(() => {
        setPinpointedTaskId((cur) => (cur === tid ? null : cur));
      }, 3800);

      const tryScroll = (attemptsLeft: number) => {
        const el = document.querySelector(`[data-task-id="${CSS.escape(tid)}"]`);
        if (el) {
          el.scrollIntoView({ behavior: "smooth", block: "center" });
        } else if (attemptsLeft > 0) {
          window.setTimeout(() => tryScroll(attemptsLeft - 1), 110);
        }
      };
      window.setTimeout(() => tryScroll(5), 90);
    },
    [setSection]
  );

  const completeFocusNow = useCallback(async () => {
    const snap = timerRef.current;
    setTimer((prev) => ({ ...prev, running: false, ambienceOn: false }));
    if (snap.elapsedSecs >= 30) {
      await logCompletedTimer(snap);
    } else {
      setFocusAmbience(false);
      pushToast("Focus session under 30s — not logged", "info");
    }
    resetFocusTimer(snap.mode);
  }, [logCompletedTimer, pushToast, resetFocusTimer]);

  const toggleAmbience = useCallback(() => {
    setTimer((prev) => {
      const next = !prev.ambienceOn;
      setFocusAmbience(next);
      return { ...prev, ambienceOn: next };
    });
  }, []);

  const createTask = useCallback(
    async (input: CreateTaskInput) => {
      try {
        const created = await api.createTask(input);
        await refreshProductivity();
        pushToast(`Added "${created.title}"`, "success");
        return created;
      } catch (e) {
        pushToast(`Failed creating task: ${String(e)}`, "error");
        return null;
      }
    },
    [pushToast, refreshProductivity]
  );

  const quickCapture = useCallback(
    async (text: string) => {
      if (!text.trim()) return null;
      try {
        const created = await api.quickCaptureCreate(text.trim());
        await refreshProductivity();
        const eff = created.scheduled_date || created.due_date;
        const hhmm = formatTimeHHMM(created.time_block_start);
        const dest = eff
          ? `${formatShortDate(eff)}${hhmm ? ` · ${hhmm}` : ""}`
          : created.horizon;
        pushToast(
          `Captured "${created.title}" → ${dest}`,
          "success",
          () => pinpointTask(created, { view: eff ? "month" : "auto" }),
          "Pinpoint"
        );
        return created;
      } catch (e) {
        pushToast(`Capture failed: ${String(e)}`, "error");
        return null;
      }
    },
    [pinpointTask, pushToast, refreshProductivity]
  );

  const updateTask = useCallback(
    async (input: UpdateTaskInput) => {
      try {
        const updated = await api.updateTask(input);
        setTasks((prev) => prev.map((t) => (t.id === updated.id ? updated : t)));
        void refreshProductivity();
        return updated;
      } catch (e) {
        pushToast(`Update failed: ${String(e)}`, "error");
        return null;
      }
    },
    [pushToast, refreshProductivity]
  );

  const snoozeTask = useCallback(
    async (task: Task, preset: "plus1h" | "today" | "tomorrow" | "next_week") => {
      const prev = {
        horizon: task.horizon,
        scheduled_date: task.scheduled_date,
        due_date: task.due_date,
        time_block_start: task.time_block_start,
        time_block_end: task.time_block_end,
        status: task.status,
      };
      const today = todayISO();
      let nextDate = task.scheduled_date || task.due_date || today;
      let nextStart = task.time_block_start;
      let nextEnd = task.time_block_end;
      let label = "";

      if (preset === "plus1h") {
        nextDate = task.scheduled_date || task.due_date || today;
        if (nextDate < today) nextDate = today;
        const dur = task.effort_mins || 30;
        nextStart = shiftTimeHHMM(task.time_block_start, 60);
        nextEnd = shiftTimeHHMM(nextStart, dur);
        label = `${formatShortDate(nextDate)} · ${nextStart}`;
      } else if (preset === "today") {
        nextDate = today;
        label = "Today";
      } else if (preset === "tomorrow") {
        nextDate = addDaysISO(new Date(), 1);
        label = `Tomorrow (${nextDate})`;
      } else {
        nextDate = addDaysISO(new Date(), 7);
        label = `Next week (${formatShortDate(nextDate)})`;
      }

      const nextHorizon = horizonForDateISO(nextDate);
      const updated = await updateTask({
        id: task.id,
        horizon: nextHorizon,
        status: task.status === "inbox" ? "todo" : task.status,
        scheduled_date: nextDate,
        due_date: nextDate,
        time_block_start: nextStart,
        time_block_end: nextEnd,
      });
      if (updated) {
        pushToast(
          `Moved "${task.title}" → ${label}`,
          "info",
          async () => {
            await updateTask({
              id: task.id,
              horizon: prev.horizon,
              status: prev.status,
              scheduled_date: prev.scheduled_date,
              due_date: prev.due_date,
              time_block_start: prev.time_block_start,
              time_block_end: prev.time_block_end,
            });
          },
          "Undo"
        );
      }
    },
    [pushToast, updateTask]
  );

  const toggleTaskDone = useCallback(
    async (task: Task) => {
      const prevStatus = task.status;
      const nextStatus = task.status === "done" ? "todo" : "done";
      setTasks((prev) =>
        prev.map((t) => (t.id === task.id ? { ...t, status: nextStatus } : t))
      );
      if (nextStatus === "done") {
        let nextCombo = 1;
        setComboCount((c) => {
          nextCombo = c + 1;
          return nextCombo;
        });
        if (comboResetRef.current) window.clearTimeout(comboResetRef.current);
        comboResetRef.current = window.setTimeout(() => setComboCount(0), 60_000);
        playCompletionChime(settingsRef.current.focus_sound_enabled, nextCombo);
      }
      try {
        await api.updateTask({ id: task.id, status: nextStatus });
        await refreshProductivity();
        if (nextStatus === "done") {
          pushToast(
            task.recurrence_rule
              ? `Completed "${task.title}" (next ${task.recurrence_rule} scheduled)`
              : `Completed "${task.title}"`,
            "success",
            async () => {
              await api.updateTask({ id: task.id, status: prevStatus });
              await refreshProductivity();
            }
          );
        }
      } catch (e) {
        await refreshProductivity();
        pushToast(`Failed updating task: ${String(e)}`, "error");
      }
    },
    [pushToast, refreshProductivity]
  );

  const deleteTask = useCallback(
    async (task: Task) => {
      setTasks((prev) => prev.filter((t) => t.id !== task.id));
      if (selectedTaskId === task.id) setSelectedTaskId(null);
      try {
        await api.deleteTask(task.id);
        await refreshProductivity();
        pushToast(`Deleted "${task.title}"`, "info", async () => {
          await api.createTask({
            title: task.title,
            notes_md: task.notes_md,
            status: task.status,
            horizon: task.horizon,
            priority: task.priority,
            due_date: task.due_date,
            scheduled_date: task.scheduled_date,
            time_block_start: task.time_block_start,
            time_block_end: task.time_block_end,
            effort_mins: task.effort_mins,
            recurrence_rule: task.recurrence_rule,
            goal_id: task.goal_id,
            social_account_id: task.social_account_id,
            tag_names: task.tags.map((t) => t.name),
          });
          await refreshProductivity();
        });
      } catch (e) {
        await refreshProductivity();
        pushToast(`Delete failed: ${String(e)}`, "error");
      }
    },
    [pushToast, refreshProductivity, selectedTaskId]
  );

  const createSocialAccount = useCallback(
    async (input: CreateSocialAccountInput) => {
      try {
        const created = await api.createSocialAccount(input);
        await refreshSocial();
        pushToast(`Added "${created.name}" with isolated session profile`, "success");
        return created;
      } catch (e) {
        pushToast(`Failed adding social app: ${String(e)}`, "error");
        return null;
      }
    },
    [pushToast, refreshSocial]
  );

  const updateSocialAccount = useCallback(
    async (input: UpdateSocialAccountInput) => {
      try {
        const updated = await api.updateSocialAccount(input);
        await refreshSocial();
        pushToast(`Updated "${updated.name}" profile`, "success");
        return updated;
      } catch (e) {
        pushToast(`Failed updating social account: ${String(e)}`, "error");
        return null;
      }
    },
    [pushToast, refreshSocial]
  );

  const deleteSocialAccount = useCallback(
    async (id: string) => {
      try {
        const target = socialAccounts.find((a) => a.id === id);
        const sibling = target
          ? socialAccounts.find(
              (a) => a.id !== id && a.platform.toLowerCase() === target.platform.toLowerCase()
            )
          : null;
        await api.deleteSocialAccount(id);
        if (activeSocialId === id) {
          if (sibling) {
            setActiveSocialId(sibling.id);
          } else {
            setActiveSocialId(null);
            setSection("today");
          }
        }
        await refreshSocial();
        pushToast("Removed social account and cleaned its isolated profile", "info");
      } catch (e) {
        pushToast(`Failed removing workspace: ${String(e)}`, "error");
      }
    },
    [activeSocialId, pushToast, refreshSocial, setSection, socialAccounts]
  );

  const sleepSocial = useCallback(
    async (id: string) => {
      await api.sleepSocialAccount(id);
      await refreshSocial();
      pushToast("WebView hibernated — RAM released (session preserved on disk)", "success");
    },
    [pushToast, refreshSocial]
  );

  const sleepAllSocial = useCallback(async () => {
    const count = await api.sleepAllSocial();
    await refreshSocial();
    pushToast(`Hibernated ${count} social webview(s)`, "success");
  }, [pushToast, refreshSocial]);

  const runAutomation = useCallback(
    async (id: string, payload?: Record<string, unknown>, dryRun = false) => {
      try {
        const res = await api.runAutomation(id, payload, dryRun);
        await refreshAutomations();
        if (!dryRun) {
          void refreshProductivity();
          void refreshStudio();
        }
        if (res.status === "waiting_approval") {
          pushToast("Workflow paused at Approval Gate — review in Automations", "warning");
        } else if (res.status === "failed") {
          pushToast(`Automation failed: ${res.error_message ?? "Unknown error"}`, "error");
        } else if (dryRun) {
          pushToast(`Dry-run complete (${res.steps_log.length} steps, ${res.duration_ms}ms)`, "info");
        } else {
          pushToast(`Automation succeeded (${res.duration_ms}ms)`, "success");
        }
        return res;
      } catch (e) {
        pushToast(`Automation error: ${String(e)}`, "error");
        return null;
      }
    },
    [pushToast, refreshAutomations, refreshProductivity, refreshStudio]
  );

  const checkForUpdates = useCallback(
    async (opts?: { silent?: boolean; openModalIfAvailable?: boolean }) => {
      setUpdateChecking(true);
      try {
        const info = await api.checkForUpdates(false);
        setUpdateInfo(info);
        if (info.available && info.version) {
          if (opts?.openModalIfAvailable) {
            setUpdateModalOpen(true);
          } else if (!opts?.silent) {
            pushToast(
              `Pulse v${info.version} is ready to install`,
              "success",
              () => setUpdateModalOpen(true),
              "Install"
            );
          }
        } else if (!opts?.silent) {
          if (info.status === "offline") {
            pushToast(info.message || "Unable to check for updates while offline", "warning");
          } else if (info.status === "error") {
            pushToast(info.message || "Update check failed", "error");
          } else {
            pushToast(info.message || `Pulse v${info.current_version} is up to date`, "info");
          }
        }
        return info;
      } catch (e) {
        if (!opts?.silent) {
          pushToast(`Update check failed: ${String(e)}`, "error");
        }
        return null;
      } finally {
        setUpdateChecking(false);
      }
    },
    [pushToast]
  );

  const installAppUpdate = useCallback(async () => {
    setUpdateInstalling(true);
    setUpdateProgress({
      phase: "downloading",
      downloaded_bytes: 0,
      total_bytes: null,
      percent: 0,
      detail: "Starting signed update download...",
    });
    try {
      await api.installAppUpdate();
    } catch (e) {
      setUpdateInstalling(false);
      pushToast(`Update install failed: ${String(e)}`, "error");
    }
  }, [pushToast]);

  const openSocialSplitView = useCallback(
    async (opts: {
      accountId?: string | null;
      platform?: string;
      splitMode: "tasks" | "notes" | "drafts";
      copyText?: string;
    }) => {
      const list = socialAccountsRef.current;
      const target =
        (opts.accountId ? list.find((a) => a.id === opts.accountId) : null) ??
        (opts.platform
          ? list.find(
              (a) =>
                a.platform.toLowerCase() === opts.platform!.toLowerCase() ||
                a.name.toLowerCase().includes(opts.platform!.toLowerCase())
            )
          : null) ??
        list[0] ??
        null;

      if (!target) {
        pushToast("Add a Social Space first to launch Split-View", "warning");
        setAddSocialOpen(true);
        return false;
      }

      if (opts.copyText && opts.copyText.trim()) {
        await api.copyTextToClipboard(opts.copyText).catch(() => {});
      }
      setSplitViewMode(opts.splitMode);
      selectSocialAccount(target.id);
      pushToast(
        opts.copyText
          ? `Copied & opened ${target.name} beside ${opts.splitMode}`
          : `Opened ${target.name} with ${opts.splitMode} Split-View`,
        "success"
      );
      return true;
    },
    [pushToast, selectSocialAccount, setAddSocialOpen]
  );

  const handoffToStoryboard = useCallback(
    async (opts: {
      title: string;
      body?: string;
      cardType?: StoryboardCard["card_type"];
      assetHash?: string | null;
      dataJson?: Record<string, unknown>;
      openBoard?: boolean;
    }) => {
      try {
        let boardId = activeBoardRef.current || storyboardsRef.current[0]?.id || null;
        if (!boardId) {
          const createdBoard = await api.createStoryboard(
            "Pulse Production Board",
            "Auto-created from cross-chamber workflow handoff"
          );
          boardId = createdBoard.id;
          setActiveBoardId(boardId);
        }
        await api.createStoryboardCard({
          board_id: boardId,
          card_type: opts.cardType ?? "note",
          title: opts.title.trim().slice(0, 64) || "Untitled Beat",
          asset_hash: opts.assetHash ?? null,
          data_json: opts.dataJson ?? { body: opts.body ?? "" },
        });
        await refreshStudio(boardId);
        if (opts.openBoard !== false) {
          setSection("storyboard");
          pushToast(`Added "${opts.title.slice(0, 36)}" to Storyboard`, "success");
          publishFlowThread({
            label: "Card pinned on Storyboard",
            actionLabel: "Sync beats → Today",
            accent: "#22D3EE",
            run: () => {
              dismissFlowThread();
              setSection("storyboard");
            },
          });
        } else {
          pushToast(
            `Pinned "${opts.title.slice(0, 36)}" to Storyboard`,
            "success",
            () => setSection("storyboard"),
            "Open Board"
          );
          publishFlowThread({
            label: `Pinned "${opts.title.slice(0, 28)}"`,
            actionLabel: "Open Storyboard →",
            accent: "#22D3EE",
            run: () => {
              dismissFlowThread();
              setSection("storyboard");
            },
          });
        }
      } catch (e) {
        pushToast(`Storyboard handoff failed: ${String(e)}`, "error");
      }
    },
    [dismissFlowThread, publishFlowThread, pushToast, refreshStudio, setSection]
  );

  const handoffToCaptionDraft = useCallback(
    async (opts: {
      title: string;
      platform?: string;
      socialAccountId?: string | null;
      hook?: string;
      caption?: string;
      hashtags?: string[];
      openVault?: boolean;
    }) => {
      try {
        const platform = (opts.platform || "tiktok").toLowerCase();
        const created = await api.upsertContentDraft({
          title: opts.title.trim().slice(0, 72) || "New Post Draft",
          platform,
          social_account_id: opts.socialAccountId ?? null,
          hook: opts.hook ?? opts.title.trim().slice(0, 120),
          caption: opts.caption ?? "",
          hashtags: opts.hashtags ?? ["#creator", "#workflow"],
          checklist: [
            { id: `ck-${Date.now()}-1`, label: "Opening hook tightened", done: false },
            { id: `ck-${Date.now()}-2`, label: "CTA & hashtags ready", done: false },
          ],
          status: "drafting",
        });
        await refreshStudio();
        setActiveDraftId(created.id);
        if (opts.openVault !== false) {
          setSection("drafts");
        }
        pushToast(`Created ${platform.toUpperCase()} draft in Caption Vault`, "success");
        publishFlowThread({
          label: `Draft ready (${platform})`,
          actionLabel: `Open ${platform} Split-View →`,
          accent: "#EC4899",
          run: () => {
            dismissFlowThread();
            void openSocialSplitView({
              accountId: opts.socialAccountId,
              platform,
              splitMode: "drafts",
            });
          },
        });
        return created;
      } catch (e) {
        pushToast(`Caption draft handoff failed: ${String(e)}`, "error");
        return null;
      }
    },
    [dismissFlowThread, openSocialSplitView, publishFlowThread, pushToast, refreshStudio, setSection]
  );

  const handoffToTask = useCallback(
    async (opts: {
      title: string;
      notesMd?: string;
      socialAccountId?: string | null;
      horizon?: Horizon;
      tagNames?: string[];
    }) => {
      try {
        const horizon = opts.horizon ?? "today";
        const created = await api.createTask({
          title: opts.title.trim().slice(0, 120) || "Follow-up Task",
          notes_md: opts.notesMd ?? "",
          horizon,
          priority: 2,
          scheduled_date: horizon === "today" ? todayISO() : null,
          social_account_id: opts.socialAccountId ?? null,
          tag_names: opts.tagNames ?? ["workflow"],
        });
        await refreshProductivity();
        pushToast(
          `Scheduled "${created.title.slice(0, 38)}" in ${horizon === "today" ? "Today" : horizon}`,
          "success",
          () => pinpointTask(created),
          "View Task"
        );
        publishFlowThread({
          label: `Task queued: ${created.title.slice(0, 26)}`,
          actionLabel: "Start Focus Block →",
          accent: "#10B981",
          run: () => {
            dismissFlowThread();
            startFocusTimer({ taskId: created.id });
            setSection("today");
          },
        });
        return created;
      } catch (e) {
        pushToast(`Task handoff failed: ${String(e)}`, "error");
        return null;
      }
    },
    [dismissFlowThread, pinpointTask, publishFlowThread, pushToast, refreshProductivity, setSection, startFocusTimer]
  );

  const updateSettings = useCallback(
    async (patch: Partial<Omit<AppSettings, "has_api_key">>) => {
      try {
        const next = await api.updateSettings(patch);
        setSettings(next);
        if (patch.mcp_server_enabled !== undefined || patch.mcp_server_port !== undefined) {
          void api.getBuiltinMcpStatus().then(setBuiltinMcp).catch(() => {});
        }
      } catch (e) {
        pushToast(`Settings error: ${String(e)}`, "error");
      }
    },
    [pushToast]
  );

  const activeFocusTaskId = timer.running ? timer.taskId : null;

  const value = useMemo<PulseContextValue>(
    () => ({
      section,
      setSection,
      comboCount,
      activeSocialId,
      selectSocialAccount,
      splitViewMode,
      setSplitViewMode,
      sidebarCollapsed,
      setSidebarCollapsed,
      selectedTaskId,
      setSelectedTaskId,
      pinpointedTaskId,
      pinpointTask,
      selectedCalendarDate,
      setSelectedCalendarDate,
      openCalendarOnDate,
      storyboards,
      activeBoardId,
      setActiveBoardId,
      boardCards,
      boardEdges,
      clipboardItems,
      workspacePresets,
      activePresetId,
      contentDrafts,
      activeDraftId,
      setActiveDraftId,
      mcpMacros,
      backups,
      flowThread,
      publishFlowThread,
      dismissFlowThread,
      openSocialSplitView,
      handoffToStoryboard,
      handoffToCaptionDraft,
      handoffToTask,
      applyPreset,
      commandPaletteOpen,
      setCommandPaletteOpen,
      settingsOpen,
      setSettingsOpen,
      shortcutsOpen,
      setShortcutsOpen,
      addSocialOpen,
      setAddSocialOpen,
      socialModalDraft,
      openAddSocialModal,
      openEditSocialModal,
      rolloverOpen,
      setRolloverOpen,
      remindersRadarOpen,
      setRemindersRadarOpen,
      triageDeckOpen,
      setTriageDeckOpen,
      aiDrawerOpen,
      setAiDrawerOpen,
      tasks,
      tags,
      goals,
      habits,
      notes,
      analytics,
      socialAccounts,
      focusShield,
      browserTabs,
      activeBrowserTabId,
      setActiveBrowserTabId,
      browserSettings,
      adBlockStats,
      browserBookmarks,
      scrapeRecipes,
      scrapeSnapshots,
      browserCustomizeOpen,
      setBrowserCustomizeOpen,
      browserScraperOpen,
      setBrowserScraperOpen,
      activeScrapeSnapshotId,
      setActiveScrapeSnapshotId,
      refreshBrowser,
      openBrowserUrl,
      createBrowserTab,
      closeBrowserTab,
      selectBrowserTab,
      updateBrowserSettings,
      trendDashboard,
      trendsSweeping,
      refreshTrends,
      darwinGraph,
      refreshDarwin,
      workflowRig,
      workflowPresets,
      refreshWorkflowRig,
      saveWorkflowRig,
      applyWorkflowPreset,
      setWorkflowNodeStatus,
      reorderWorkflowNode,
      editorProjects,
      editorStyleSkills,
      refreshEditor,
      mcpServers,
      mcpTools,
      mcpResources,
      mcpPrompts,
      mcpLogs,
      builtinMcp,
      localLlmStatus,
      localLlmModels,
      automations,
      automationRuns,
      automationStatus,
      selectedAutomationId,
      setSelectedAutomationId,
      highlightedNodeId,
      setHighlightedNodeId,
      pendingElicitation,
      setPendingElicitation,
      activeReviewRunId,
      setActiveReviewRunId,
      brainStatus,
      refreshBrainStatus,
      pendingAiPrompt,
      launchAiPrompt,
      clearPendingAiPrompt,
      settings,
      appVersion,
      updateInfo,
      updateChecking,
      updateInstalling,
      updateProgress,
      updateModalOpen,
      setUpdateModalOpen,
      setTransientOverlayOpen,
      checkForUpdates,
      installAppUpdate,
      toasts,
      loading,
      activeFocusTaskId,
      startFocusTimer,
      pauseFocusTimer,
      resetFocusTimer,
      completeFocusNow,
      toggleAmbience,
      pushToast,
      dismissToast,
      snoozeTask,
      refreshAll,
      refreshProductivity,
      refreshSocial,
      refreshMcp,
      refreshLocalLlm,
      refreshAutomations,
      refreshStudio,
      runAutomation,
      createTask,
      quickCapture,
      updateTask,
      toggleTaskDone,
      deleteTask,
      toggleFocusShield,
      createSocialAccount,
      updateSocialAccount,
      deleteSocialAccount,
      sleepSocial,
      sleepAllSocial,
      updateSettings,
    }),
    [
      section,
      setSection,
      comboCount,
      activeSocialId,
      selectSocialAccount,
      splitViewMode,
      sidebarCollapsed,
      selectedTaskId,
      pinpointedTaskId,
      pinpointTask,
      selectedCalendarDate,
      openCalendarOnDate,
      storyboards,
      activeBoardId,
      boardCards,
      boardEdges,
      clipboardItems,
      workspacePresets,
      activePresetId,
      contentDrafts,
      activeDraftId,
      mcpMacros,
      backups,
      flowThread,
      publishFlowThread,
      dismissFlowThread,
      openSocialSplitView,
      handoffToStoryboard,
      handoffToCaptionDraft,
      handoffToTask,
      applyPreset,
      commandPaletteOpen,
      settingsOpen,
      shortcutsOpen,
      addSocialOpen,
      setAddSocialOpen,
      socialModalDraft,
      openAddSocialModal,
      openEditSocialModal,
      rolloverOpen,
      remindersRadarOpen,
      triageDeckOpen,
      aiDrawerOpen,
      tasks,
      tags,
      goals,
      habits,
      notes,
      analytics,
      socialAccounts,
      focusShield,
      browserTabs,
      activeBrowserTabId,
      browserSettings,
      adBlockStats,
      browserBookmarks,
      scrapeRecipes,
      scrapeSnapshots,
      browserCustomizeOpen,
      browserScraperOpen,
      activeScrapeSnapshotId,
      refreshBrowser,
      openBrowserUrl,
      createBrowserTab,
      closeBrowserTab,
      selectBrowserTab,
      updateBrowserSettings,
      trendDashboard,
      trendsSweeping,
      refreshTrends,
      darwinGraph,
      refreshDarwin,
      workflowRig,
      workflowPresets,
      refreshWorkflowRig,
      saveWorkflowRig,
      applyWorkflowPreset,
      setWorkflowNodeStatus,
      reorderWorkflowNode,
      editorProjects,
      editorStyleSkills,
      refreshEditor,
      mcpServers,
      mcpTools,
      mcpResources,
      mcpPrompts,
      mcpLogs,
      builtinMcp,
      localLlmStatus,
      localLlmModels,
      automations,
      automationRuns,
      automationStatus,
      selectedAutomationId,
      highlightedNodeId,
      pendingElicitation,
      activeReviewRunId,
      brainStatus,
      refreshBrainStatus,
      pendingAiPrompt,
      launchAiPrompt,
      clearPendingAiPrompt,
      settings,
      appVersion,
      updateInfo,
      updateChecking,
      updateInstalling,
      updateProgress,
      updateModalOpen,
      setTransientOverlayOpen,
      checkForUpdates,
      installAppUpdate,
      toasts,
      loading,
      activeFocusTaskId,
      startFocusTimer,
      pauseFocusTimer,
      resetFocusTimer,
      completeFocusNow,
      toggleAmbience,
      pushToast,
      dismissToast,
      snoozeTask,
      refreshAll,
      refreshProductivity,
      refreshSocial,
      refreshMcp,
      refreshLocalLlm,
      refreshAutomations,
      refreshStudio,
      runAutomation,
      createTask,
      quickCapture,
      updateTask,
      toggleTaskDone,
      deleteTask,
      toggleFocusShield,
      createSocialAccount,
      updateSocialAccount,
      deleteSocialAccount,
      sleepSocial,
      sleepAllSocial,
      updateSettings,
    ]
  );

  return (
    <PulseContext.Provider value={value}>
      <FocusTimerContext.Provider value={timer}>
        <TelemetryProvider>{children}</TelemetryProvider>
      </FocusTimerContext.Provider>
    </PulseContext.Provider>
  );
};

export function usePulse() {
  const ctx = useContext(PulseContext);
  if (!ctx) throw new Error("usePulse must be used within PulseProvider");
  return ctx;
}

export function useTelemetry(): SystemMetrics | null {
  return useContext(TelemetryContext);
}

export function useFocusTimer(): FocusTimerState {
  const ctx = useContext(FocusTimerContext);
  if (!ctx) throw new Error("useFocusTimer must be used within PulseProvider");
  return ctx;
}

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  ActionLedgerEntry,
  AdBlockStats,
  AiChatMessage,
  AiChatSession,
  AiPcTelemetrySnapshot,
  AnalyticsSummary,
  AppSettings,
  AppUpdateInfo,
  AssetRecord,
  Automation,
  AutomationEngineStatus,
  AutomationRun,
  BackupInfo,
  BrainStatus,
  BrowserBookmark,
  BrowserHistoryEntry,
  BrowserSettings,
  BrowserTab,
  BuiltInMcpStatus,
  ClipboardItem,
  ContentDraft,
  CopilotBuildAutomationResponse,
  CreateSocialAccountInput,
  CreateTaskInput,
  DarwinAbsorbInput,
  DarwinAskRequest,
  DarwinAskResponse,
  DarwinEdge,
  DarwinEvolutionEvent,
  DarwinGraphPayload,
  DarwinNode,
  DarwinSettings,
  DarwinUpdateNodeInput,
  DraftChecklistItem,
  DrawStroke,
  FocusSession,
  GlobalSearchResult,
  Goal,
  Habit,
  HfModelSearchHit,
  HfRepoGgufFile,
  LocalLlmConfig,
  LocalLlmModel,
  LocalLlmStatus,
  McpLogEntry,
  McpMacro,
  McpMacroRunResult,
  McpMacroStep,
  McpPromptInfo,
  McpResourceInfo,
  McpServerConfig,
  McpToolInfo,
  NocaConfig,
  NocaStatus,
  Note,
  ParsedQuickCapture,
  ScrapeRecipe,
  ScrapeSnapshot,
  SemanticMemoryHit,
  SocialAccount,
  Storyboard,
  StoryboardCard,
  StoryboardEdge,
  StoryboardPipelineResult,
  EdgeAnchor,
  EdgeStyle,
  BrollImportResult,
  BrollSearchResponse,
  BrollSuggestionSlot,
  EditorAiPromptResult,
  EditorHardwareInfo,
  EditorMagicResult,
  EditorRenderOptions,
  EditorRenderResult,
  Subtask,
  SystemMetrics,
  Tag,
  Task,
  TimelineEvent,
  TrendCluster,
  TrendDashboardPayload,
  TrendSettings,
  TrendSource,
  UiContextSnapshot,
  UpdateSocialAccountInput,
  UpdateTaskInput,
  UpsertAutomationInput,
  UpsertBookmarkInput,
  UpsertScrapeRecipeInput,
  UpsertTrendSourceInput,
  VideoAnalysisResult,
  VideoEditProject,
  VideoEngineStatus,
  VideoStyleSkill,
  VoiceConfig,
  VoiceEvalReport,
  VoiceInputDeviceInfo,
  VoiceMicTestResult,
  VoiceStatus,
  WorkflowRigConfig,
  WorkflowRigPreset,
  WorkspacePreset,
} from "../types";

export const api = {
  // Productivity — Tasks
  listTasks: () => invoke<Task[]>("list_tasks"),
  createTask: (input: CreateTaskInput) => invoke<Task>("create_task", { input }),
  quickCaptureParse: (text: string) => invoke<ParsedQuickCapture>("quick_capture_parse", { text }),
  quickCaptureCreate: (text: string) => invoke<Task>("quick_capture_create", { text }),
  updateTask: (input: UpdateTaskInput) => invoke<Task>("update_task", { input }),
  deleteTask: (id: string) => invoke<void>("delete_task", { id }),
  addSubtask: (taskId: string, title: string) =>
    invoke<Subtask>("add_subtask", { taskId, title }),
  toggleSubtask: (id: string, isDone: boolean) =>
    invoke<void>("toggle_subtask", { id, isDone }),
  deleteSubtask: (id: string) => invoke<void>("delete_subtask", { id }),
  listTags: () => invoke<Tag[]>("list_tags"),
  rolloverTasks: (taskIds: string[], target: "today" | "tomorrow" | "week" | "backlog") =>
    invoke<number>("rollover_tasks", { taskIds, target }),
  logFocusSession: (
    taskId: string | null,
    durationMins: number,
    mode: string,
    completed: boolean
  ) => invoke<FocusSession>("log_focus_session", { taskId, durationMins, mode, completed }),

  // Goals (OKRs)
  listGoals: () => invoke<Goal[]>("list_goals"),
  createGoal: (input: {
    title: string;
    description?: string;
    horizon: "quarterly" | "yearly";
    period_label: string;
    color?: string;
    target_value?: number;
    current_value?: number;
    unit?: string;
  }) => invoke<Goal>("create_goal", { input }),
  updateGoal: (input: {
    id: string;
    title?: string;
    description?: string;
    horizon?: string;
    period_label?: string;
    color?: string;
    target_value?: number;
    current_value?: number;
    unit?: string;
    status?: string;
  }) => invoke<Goal>("update_goal", { input }),
  deleteGoal: (id: string) => invoke<void>("delete_goal", { id }),

  // Habits
  listHabits: () => invoke<Habit[]>("list_habits"),
  createHabit: (input: {
    title: string;
    icon?: string;
    color?: string;
    frequency?: string;
    target_per_week?: number;
  }) => invoke<Habit>("create_habit", { input }),
  toggleHabitDate: (habitId: string, date?: string) =>
    invoke<Habit>("toggle_habit_date", { habitId, date: date ?? null }),
  deleteHabit: (id: string) => invoke<void>("delete_habit", { id }),

  // Notes & Global FTS5 Search
  listNotes: () => invoke<Note[]>("list_notes"),
  createNote: (input: {
    title: string;
    content_md?: string;
    task_id?: string | null;
    social_account_id?: string | null;
    pinned?: boolean;
  }) => invoke<Note>("create_note", { input }),
  updateNote: (input: {
    id: string;
    title?: string;
    content_md?: string;
    task_id?: string | null;
    social_account_id?: string | null;
    pinned?: boolean;
  }) => invoke<Note>("update_note", { input }),
  deleteNote: (id: string) => invoke<void>("delete_note", { id }),
  globalSearch: (query: string) => invoke<GlobalSearchResult>("global_search", { query }),
  getAnalytics: () => invoke<AnalyticsSummary>("get_analytics"),

  // Social Media Hub (Native Multi-WebView)
  listSocialAccounts: () => invoke<SocialAccount[]>("list_social_accounts"),
  createSocialAccount: (input: CreateSocialAccountInput) =>
    invoke<SocialAccount>("create_social_account", { input }),
  updateSocialAccount: (input: UpdateSocialAccountInput) =>
    invoke<SocialAccount>("update_social_account", { input }),
  deleteSocialAccount: (id: string) => invoke<void>("delete_social_account", { id }),
  activateSocial: (
    accountId: string,
    bounds: { x: number; y: number; width: number; height: number }
  ) => invoke<SocialAccount>("activate_social", { accountId, bounds }),
  syncSocialBounds: (bounds: { x: number; y: number; width: number; height: number }) =>
    invoke<void>("sync_social_bounds", { bounds }),
  hideAllSocial: (clearActive: boolean) =>
    invoke<void>("hide_all_social", { clearActive }),
  setSocialOverlayPaused: (paused: boolean) =>
    invoke<void>("set_social_overlay_paused", { paused }),
  socialNavAction: (
    accountId: string,
    action: "back" | "forward" | "reload" | "goto",
    targetUrl?: string
  ) => invoke<void>("social_nav_action", { accountId, action, targetUrl: targetUrl ?? null }),
  setSocialMuted: (accountId: string, muted: boolean) =>
    invoke<void>("set_social_muted", { accountId, muted }),
  setSocialSleepMins: (accountId: string, mins: number) =>
    invoke<void>("set_social_sleep_mins", { accountId, mins }),
  sleepSocialAccount: (accountId: string) =>
    invoke<void>("sleep_social_account", { accountId }),
  sleepAllSocial: () => invoke<number>("sleep_all_social"),
  clearSocialSession: (accountId: string) =>
    invoke<void>("clear_social_session", { accountId }),
  setFocusShield: (enabled: boolean) => invoke<boolean>("set_focus_shield", { enabled }),
  getFocusShield: () => invoke<boolean>("get_focus_shield"),
  setSocialFeedBlocker: (accountId: string, enabled: boolean) =>
    invoke<void>("set_social_feed_blocker", { accountId, enabled }),
  setSocialZoom: (accountId: string, zoom: number) =>
    invoke<void>("set_social_zoom", { accountId, zoom }),
  setSocialUaMode: (accountId: string, mode: "desktop" | "mobile") =>
    invoke<SocialAccount>("set_social_ua_mode", { accountId, mode }),
  captureSocialFrame: (
    accountId: string,
    boardId?: string | null,
    crop?: { x: number; y: number; width: number; height: number } | null
  ) =>
    invoke<StoryboardCard>("capture_social_frame", {
      accountId,
      boardId: boardId ?? null,
      crop: crop ?? null,
    }),
  openExternal: (url: string) => openUrl(url),

  // Storyboards, Asset Vault & PureRef Pop-Outs
  listStoryboards: () => invoke<Storyboard[]>("list_storyboards"),
  createStoryboard: (name: string, description?: string, aspectRatio?: string) =>
    invoke<Storyboard>("create_storyboard", {
      name,
      description: description ?? null,
      aspectRatio: aspectRatio ?? "9:16",
    }),
  deleteStoryboard: (id: string) => invoke<void>("delete_storyboard", { id }),
  deleteAllStoryboards: () => invoke<number>("delete_all_storyboards"),
  clearStoryboardCards: (boardId: string) =>
    invoke<number>("clear_storyboard_cards", { boardId }),
  listStoryboardCards: (boardId: string) =>
    invoke<StoryboardCard[]>("list_storyboard_cards", { boardId }),
  getStoryboardCard: (id: string) => invoke<StoryboardCard | null>("get_storyboard_card", { id }),
  createStoryboardCard: (input: {
    board_id: string;
    card_type: StoryboardCard["card_type"];
    title: string;
    x?: number;
    y?: number;
    width?: number;
    height?: number;
    asset_hash?: string | null;
    data_json?: Record<string, unknown>;
    annotations_json?: DrawStroke[];
    duration_secs?: number;
  }) => invoke<StoryboardCard>("create_storyboard_card", { input }),
  updateStoryboardCard: (input: {
    id: string;
    title?: string;
    x?: number;
    y?: number;
    width?: number;
    height?: number;
    z_index?: number;
    data_json?: Record<string, unknown>;
    annotations_json?: DrawStroke[];
    duration_secs?: number;
    seq_order?: number;
    linked_task_id?: string | null;
  }) => invoke<StoryboardCard>("update_storyboard_card", { input }),
  deleteStoryboardCard: (id: string) => invoke<void>("delete_storyboard_card", { id }),
  reorderStoryboardSequence: (orderedIds: string[]) =>
    invoke<void>("reorder_storyboard_sequence", { orderedIds }),
  autoLayoutStoryboard: (boardId: string, connectMissing = true) =>
    invoke<{ cards_arranged: number; edges_created: number }>("auto_layout_storyboard", {
      boardId,
      connectMissing,
    }),
  listStoryboardEdges: (boardId: string) =>
    invoke<StoryboardEdge[]>("list_storyboard_edges", { boardId }),
  createStoryboardEdge: (input: {
    board_id: string;
    from_card_id: string;
    to_card_id: string;
    from_anchor?: EdgeAnchor;
    to_anchor?: EdgeAnchor;
    label?: string;
    color?: string;
    style?: EdgeStyle;
  }) => invoke<StoryboardEdge>("create_storyboard_edge", { input }),
  updateStoryboardEdge: (input: {
    id: string;
    from_card_id?: string;
    to_card_id?: string;
    from_anchor?: EdgeAnchor;
    to_anchor?: EdgeAnchor;
    label?: string;
    color?: string;
    style?: EdgeStyle;
  }) => invoke<StoryboardEdge>("update_storyboard_edge", { input }),
  deleteStoryboardEdge: (id: string) => invoke<void>("delete_storyboard_edge", { id }),
  autoConnectStoryboardSequence: (boardId: string) =>
    invoke<StoryboardEdge[]>("auto_connect_storyboard_sequence", { boardId }),
  syncStoryboardToTasks: (boardId: string, horizon: string) =>
    invoke<Task[]>("sync_storyboard_to_tasks", { boardId, horizon }),
  ingestAssetBytes: (bytes: number[], fileName: string, mimeType?: string) =>
    invoke<AssetRecord>("ingest_asset_bytes", {
      bytes,
      fileName,
      mimeType: mimeType ?? null,
    }),
  ingestAssetPath: (filePath: string) => invoke<AssetRecord>("ingest_asset_path", { filePath }),
  /** Zero-freeze binary streaming upload directly to Pulse's local Axum vault server (handles 2GB+ videos in ~30ms). */
  uploadAssetFile: async (file: File): Promise<AssetRecord> => {
    try {
      const mcp = await invoke<BuiltInMcpStatus>("get_builtin_mcp_status");
      const port = mcp?.port || 41937;
      const resp = await fetch(`http://127.0.0.1:${port}/vault/upload`, {
        method: "POST",
        headers: {
          "x-file-name": encodeURIComponent(file.name),
          "content-type": file.type || "application/octet-stream",
        },
        body: file,
      });
      if (resp.ok) {
        return (await resp.json()) as AssetRecord;
      }
    } catch {
      // Fall back to Tauri IPC only for small files if local HTTP server is disabled
    }
    const buf = new Uint8Array(await file.arrayBuffer());
    return invoke<AssetRecord>("ingest_asset_bytes", {
      bytes: Array.from(buf),
      fileName: file.name,
      mimeType: file.type || null,
    });
  },
  getVideoEngineStatus: () => invoke<VideoEngineStatus>("get_video_engine_status"),
  analyzeVideoAsset: (opts: {
    pathOrHash: string;
    boardId?: string | null;
    cardId?: string | null;
    creativeGoal?: string | null;
    platforms?: string[] | null;
    allowCloud?: boolean;
  }) =>
    invoke<VideoAnalysisResult>("analyze_video_asset", {
      pathOrHash: opts.pathOrHash,
      boardId: opts.boardId ?? null,
      cardId: opts.cardId ?? null,
      creativeGoal: opts.creativeGoal ?? null,
      platforms: opts.platforms ?? null,
      allowCloud: opts.allowCloud ?? true,
    }),
  listVideoAnalyses: (limit?: number) =>
    invoke<VideoAnalysisResult[]>("list_video_analyses", { limit: limit ?? 30 }),
  getVideoAnalysis: (assetHash: string) =>
    invoke<VideoAnalysisResult | null>("get_video_analysis", { assetHash }),
  spawnVideoBeatsToBoard: (assetHash: string, boardId: string) =>
    invoke<StoryboardCard[]>("spawn_video_beats_to_board", { assetHash, boardId }),
  runStoryboardPipeline: (boardId: string, createDrafts?: boolean) =>
    invoke<StoryboardPipelineResult>("run_storyboard_pipeline", {
      boardId,
      createDrafts: createDrafts ?? true,
    }),
  triggerVideoAutomation: (opts: {
    pathOrHash: string;
    fileName?: string | null;
    boardId?: string | null;
    cardId?: string | null;
    automationId?: string | null;
  }) =>
    invoke<AutomationRun>("trigger_video_automation", {
      pathOrHash: opts.pathOrHash,
      fileName: opts.fileName ?? null,
      boardId: opts.boardId ?? null,
      cardId: opts.cardId ?? null,
      automationId: opts.automationId ?? null,
    }),
  ingestClipboardImageToBoard: (boardId?: string | null, title?: string | null) =>
    invoke<StoryboardCard>("ingest_clipboard_image_to_board", {
      boardId: boardId ?? null,
      title: title ?? null,
    }),
  listAssets: () => invoke<AssetRecord[]>("list_assets"),

  // Clipboard Vault, Presets, Drafts, Macros
  listClipboardItems: (limit?: number) =>
    invoke<ClipboardItem[]>("list_clipboard_items", { limit: limit ?? 80 }),
  toggleClipboardPin: (id: string, pinned: boolean) =>
    invoke<void>("toggle_clipboard_pin", { id, pinned }),
  deleteClipboardItem: (id: string) => invoke<void>("delete_clipboard_item", { id }),
  clearUnpinnedClipboard: () => invoke<void>("clear_unpinned_clipboard"),
  copyTextToClipboard: (text: string) => invoke<void>("copy_text_to_clipboard", { text }),
  listWorkspacePresets: () => invoke<WorkspacePreset[]>("list_workspace_presets"),
  upsertWorkspacePreset: (input: {
    id?: string;
    name: string;
    icon?: string;
    color?: string;
    description?: string;
    target_section: string;
    social_account_id?: string | null;
    split_view_mode?: string;
    storyboard_id?: string | null;
    focus_shield?: boolean;
    task_filter?: string | null;
  }) => invoke<WorkspacePreset>("upsert_workspace_preset", { input }),
  deleteWorkspacePreset: (id: string) => invoke<void>("delete_workspace_preset", { id }),
  listContentDrafts: () => invoke<ContentDraft[]>("list_content_drafts"),
  upsertContentDraft: (input: {
    id?: string;
    title: string;
    platform?: string;
    social_account_id?: string | null;
    hook?: string;
    caption?: string;
    hashtags?: string[];
    checklist?: DraftChecklistItem[];
    status?: string;
  }) => invoke<ContentDraft>("upsert_content_draft", { input }),
  deleteContentDraft: (id: string) => invoke<void>("delete_content_draft", { id }),
  listMcpMacros: () => invoke<McpMacro[]>("list_mcp_macros"),
  upsertMcpMacro: (input: {
    id?: string;
    name: string;
    description?: string;
    hotkey?: string | null;
    schedule_hhmm?: string | null;
    steps: McpMacroStep[];
  }) => invoke<McpMacro>("upsert_mcp_macro", { input }),
  deleteMcpMacro: (id: string) => invoke<void>("delete_mcp_macro", { id }),
  runMcpMacro: (id: string) => invoke<McpMacroRunResult>("run_mcp_macro", { id }),

  // Floating Quick-Capture, PureRef Pop-Outs, Backups & Vault Secrets
  toggleQuickCaptureBar: () => invoke<boolean>("toggle_quick_capture_bar"),
  hideQuickCaptureBar: () => invoke<void>("hide_quick_capture_bar"),
  openPopoutCard: (cardId: string) => invoke<string>("open_popout_card", { cardId }),
  setPopoutOpacity: (label: string, opacity: number) =>
    invoke<void>("set_popout_opacity", { label, opacity }),
  setPopoutClickThrough: (label: string, enabled: boolean) =>
    invoke<void>("set_popout_click_through", { label, enabled }),
  restoreAllPopoutsClickable: () => invoke<number>("restore_all_popouts_clickable"),
  setPopoutAlwaysOnTop: (label: string, pinned: boolean) =>
    invoke<void>("set_popout_always_on_top", { label, pinned }),
  closeNamedWindow: (label: string) => invoke<void>("close_named_window", { label }),
  startDraggingNamedWindow: (label: string) =>
    invoke<void>("start_dragging_named_window", { label }),
  createBackupNow: () => invoke<BackupInfo>("create_backup_now"),
  listBackups: () => invoke<BackupInfo[]>("list_backups"),
  exportWorkspaceZip: () => invoke<string>("export_workspace_zip"),
  exportWorkspaceMarkdown: () => invoke<string>("export_workspace_markdown"),
  saveNamedSecret: (keyName: string, secretValue: string) =>
    invoke<string[]>("save_named_secret", { keyName, secretValue }),
  listNamedSecrets: () => invoke<string[]>("list_named_secrets"),
  emitMainRefresh: () => invoke<void>("emit_main_refresh"),

  // MCP Engine & AI
  listMcpServers: () => invoke<McpServerConfig[]>("list_mcp_servers"),
  upsertMcpServer: (input: {
    id?: string;
    name: string;
    transport: "stdio" | "http";
    command?: string | null;
    args?: string[];
    env?: Record<string, string>;
    url?: string | null;
    headers?: Record<string, string>;
    enabled?: boolean;
    auto_restart?: boolean;
    preset_key?: string | null;
  }) => invoke<McpServerConfig>("upsert_mcp_server", { input }),
  deleteMcpServer: (id: string) => invoke<void>("delete_mcp_server", { id }),
  importMcpJson: (rawJson: string) => invoke<McpServerConfig[]>("import_mcp_json", { rawJson }),
  connectMcpServer: (id: string) => invoke<McpServerConfig>("connect_mcp_server", { id }),
  disconnectMcpServer: (id: string) => invoke<void>("disconnect_mcp_server", { id }),
  listMcpTools: () => invoke<McpToolInfo[]>("list_mcp_tools"),
  listMcpResources: () => invoke<McpResourceInfo[]>("list_mcp_resources"),
  listMcpPrompts: () => invoke<McpPromptInfo[]>("list_mcp_prompts"),
  callMcpTool: (serverId: string, toolName: string, args: Record<string, unknown>) =>
    invoke<unknown>("call_mcp_tool", { serverId, toolName, arguments: args }),
  readMcpResource: (serverId: string, uri: string) =>
    invoke<unknown>("read_mcp_resource", { serverId, uri }),
  getMcpPrompt: (serverId: string, name: string, args: Record<string, unknown>) =>
    invoke<unknown>("get_mcp_prompt", { serverId, name, arguments: args }),
  listMcpLogs: () => invoke<McpLogEntry[]>("list_mcp_logs"),
  clearMcpLogs: () => invoke<void>("clear_mcp_logs"),
  getBuiltinMcpStatus: () => invoke<BuiltInMcpStatus>("get_builtin_mcp_status"),
  toggleBuiltinMcpServer: (enabled: boolean, port?: number) =>
    invoke<BuiltInMcpStatus>("toggle_builtin_mcp_server", { enabled, port: port ?? null }),
  aiChat: (messages: AiChatMessage[], enableMcpTools: boolean, fastMode?: boolean) =>
    invoke<AiChatMessage>("ai_chat", {
      request: {
        messages,
        enable_mcp_tools: enableMcpTools,
        fast_mode: fastMode ?? null,
      },
    }),
  aiChatStream: (
    messages: AiChatMessage[],
    enableMcpTools: boolean,
    opts?: {
      fastMode?: boolean;
      requestId?: string;
      providerOverride?: string;
      modelOverride?: string;
      voiceMode?: boolean;
    }
  ) =>
    invoke<AiChatMessage>("ai_chat_stream", {
      request: {
        messages,
        enable_mcp_tools: enableMcpTools,
        fast_mode: opts?.fastMode ?? null,
        request_id: opts?.requestId ?? null,
        provider_override: opts?.providerOverride ?? null,
        model_override: opts?.modelOverride ?? null,
        voice_mode: opts?.voiceMode ?? null,
      },
    }),
  stopAiStream: () => invoke<void>("stop_ai_stream"),

  // Local GPU LLM Engine (Universal Hardware-Adaptive 3-Layer Stack)
  getLocalLlmStatus: () => invoke<LocalLlmStatus>("get_local_llm_status"),
  benchmarkLocalLlmRuntime: () =>
    invoke<import("../types").LlmRuntimeBenchmark>("benchmark_local_llm_runtime"),
  getAiPcTelemetry: () => invoke<AiPcTelemetrySnapshot>("get_ai_pc_telemetry"),
  restartLocalLlmModel: () => invoke<LocalLlmStatus>("restart_local_llm_model"),
  listLocalLlmModels: () => invoke<LocalLlmModel[]>("list_local_llm_models"),
  updateLocalLlmConfig: (input: Partial<LocalLlmConfig>) =>
    invoke<LocalLlmConfig>("update_local_llm_config", { input }),
  installLocalLlmEngine: (backend: string) =>
    invoke<string>("install_local_llm_engine", { backend }),
  downloadLocalLlmModel: (modelId: string) =>
    invoke<string>("download_local_llm_model", { modelId }),
  downloadHfGguf: (
    repoId: string,
    fileName: string,
    downloadUrl: string,
    sizeBytes: number
  ) =>
    invoke<string>("download_hf_gguf", {
      repoId,
      fileName,
      downloadUrl,
      sizeBytes,
    }),
  cancelLocalLlmDownload: (id: string) => invoke<void>("cancel_local_llm_download", { id }),
  deleteLocalLlmModel: (modelId: string) => invoke<void>("delete_local_llm_model", { modelId }),
  importLocalGgufFile: (filePath: string) =>
    invoke<LocalLlmModel>("import_local_gguf_file", { filePath }),
  startLocalLlmModel: (modelId: string) =>
    invoke<LocalLlmStatus>("start_local_llm_model", { modelId }),
  boostLocalLlmVram: () => invoke<LocalLlmStatus>("boost_local_llm_vram"),
  stopLocalLlmModel: () => invoke<LocalLlmStatus>("stop_local_llm_model"),
  searchHfGgufModels: (query: string) =>
    invoke<HfModelSearchHit[]>("search_hf_gguf_models", { query }),
  listHfRepoGgufs: (repoId: string) => invoke<HfRepoGgufFile[]>("list_hf_repo_ggufs", { repoId }),
  listAiSessions: () => invoke<AiChatSession[]>("list_ai_sessions"),
  saveAiSession: (id: string | null, title: string, messages: AiChatMessage[]) =>
    invoke<AiChatSession>("save_ai_session", { id, title, messages }),
  deleteAiSession: (id: string) => invoke<void>("delete_ai_session", { id }),
  getLiveAiContextPreview: () => invoke<string>("get_live_ai_context_preview"),

  // Native Rust Automations Engine
  listAutomations: () => invoke<Automation[]>("list_automations"),
  upsertAutomation: (input: UpsertAutomationInput) =>
    invoke<Automation>("upsert_automation", { input }),
  setAutomationEnabled: (id: string, enabled: boolean) =>
    invoke<Automation>("set_automation_enabled", { id, enabled }),
  setAutomationStrictLocal: (id: string, strictLocal: boolean) =>
    invoke<Automation>("set_automation_strict_local", { id, strictLocal }),
  setGpuIdleUnloadMins: (mins: number) =>
    invoke<AutomationEngineStatus>("set_gpu_idle_unload_mins", { mins }),
  deleteAutomation: (id: string) => invoke<void>("delete_automation", { id }),
  runAutomation: (id: string, payload?: Record<string, unknown>, dryRun?: boolean) =>
    invoke<AutomationRun>("run_automation", {
      id,
      payload: payload ?? null,
      dryRun: dryRun ?? false,
    }),
  listAutomationRuns: (automationId?: string | null, limit?: number) =>
    invoke<AutomationRun[]>("list_automation_runs", {
      automationId: automationId ?? null,
      limit: limit ?? 50,
    }),
  clearAutomationRuns: (automationId?: string | null) =>
    invoke<void>("clear_automation_runs", { automationId: automationId ?? null }),
  resolveAutomationApproval: (
    runId: string,
    approved: boolean,
    editedPayload?: Record<string, unknown> | null
  ) =>
    invoke<AutomationRun>("resolve_automation_approval", {
      runId,
      approved,
      editedPayload: editedPayload ?? null,
    }),
  getAutomationEngineStatus: () =>
    invoke<AutomationEngineStatus>("get_automation_engine_status"),
  emitAutomationEvent: (eventType: string, payload?: Record<string, unknown>) =>
    invoke<void>("emit_automation_event", { eventType, payload: payload ?? null }),

  // Pulse OS Cognitive Brain, Semantic Memory & Co-Pilot
  reportUiContext: (snapshot: UiContextSnapshot) =>
    invoke<void>("report_ui_context", { snapshot }),
  getBrainStatus: () => invoke<BrainStatus>("get_brain_status"),
  getBrainManifesto: () => invoke<string>("get_brain_manifesto"),
  getSpatialWorldMap: () => invoke<string>("get_spatial_world_map"),
  listActionLedger: (limit?: number) =>
    invoke<ActionLedgerEntry[]>("list_action_ledger", { limit: limit ?? 30 }),
  clearActionLedger: () => invoke<void>("clear_action_ledger"),
  listRecentEvents: () => invoke<TimelineEvent[]>("list_recent_events"),
  searchSemanticMemory: (query: string, kinds?: string[] | null, topK?: number) =>
    invoke<SemanticMemoryHit[]>("search_semantic_memory", {
      query,
      kinds: kinds ?? null,
      topK: topK ?? 6,
    }),
  reindexSemanticMemory: () => invoke<number>("reindex_semantic_memory"),
  copilotBuildAutomation: (
    prompt: string,
    currentAutomationId?: string | null,
    autoSave?: boolean
  ) =>
    invoke<CopilotBuildAutomationResponse>("copilot_build_automation", {
      prompt,
      currentAutomationId: currentAutomationId ?? null,
      autoSave: autoSave ?? false,
    }),
  applyAutomationSpec: (specJson: Record<string, unknown>, openInBuilder?: boolean) =>
    invoke<Automation>("apply_automation_spec", {
      specJson,
      openInBuilder: openInBuilder ?? true,
    }),
  resolveMcpElicitation: (requestId: string, response: Record<string, unknown>) =>
    invoke<void>("resolve_mcp_elicitation", { requestId, response }),

  // Pulse Browser (Native Rust WebView2 + Ad-Block + Analytics & Trend Scraper)
  browserListTabs: () => invoke<BrowserTab[]>("browser_list_tabs"),
  browserCreateTab: (url?: string | null, title?: string | null, pinned?: boolean) =>
    invoke<BrowserTab>("browser_create_tab", {
      url: url ?? null,
      title: title ?? null,
      pinned: pinned ?? false,
    }),
  browserCloseTab: (tabId: string) => invoke<BrowserTab[]>("browser_close_tab", { tabId }),
  browserDuplicateTab: (tabId: string) => invoke<BrowserTab>("browser_duplicate_tab", { tabId }),
  browserTogglePinTab: (tabId: string) => invoke<BrowserTab[]>("browser_toggle_pin_tab", { tabId }),
  browserActivateTab: (
    tabId: string,
    bounds: { x: number; y: number; width: number; height: number }
  ) => invoke<BrowserTab>("browser_activate_tab", { tabId, bounds }),
  browserNavigateTab: (
    tabId: string,
    input: string,
    bounds?: { x: number; y: number; width: number; height: number } | null
  ) => invoke<BrowserTab>("browser_navigate_tab", { tabId, input, bounds: bounds ?? null }),
  browserNavAction: (
    tabId: string,
    action: "back" | "forward" | "reload" | "stop" | "devtools"
  ) => invoke<void>("browser_nav_action", { tabId, action }),
  browserSyncBounds: (bounds: { x: number; y: number; width: number; height: number }) =>
    invoke<void>("browser_sync_bounds", { bounds }),
  browserHideAll: () => invoke<void>("browser_hide_all"),
  browserSetOverlayPaused: (paused: boolean) =>
    invoke<void>("browser_set_overlay_paused", { paused }),
  browserSetMuted: (tabId: string, muted: boolean) =>
    invoke<void>("browser_set_muted", { tabId, muted }),
  browserSetZoom: (tabId: string, zoom: number) =>
    invoke<void>("browser_set_zoom", { tabId, zoom }),
  browserToggleReaderMode: (tabId: string) =>
    invoke<boolean>("browser_toggle_reader_mode", { tabId }),
  browserToggleForceDark: (tabId: string) =>
    invoke<boolean>("browser_toggle_force_dark", { tabId }),
  browserFindInPage: (tabId: string, query: string) =>
    invoke<void>("browser_find_in_page", { tabId, query }),
  browserSleepTab: (tabId: string) => invoke<void>("browser_sleep_tab", { tabId }),
  browserSleepAll: () => invoke<number>("browser_sleep_all"),
  browserGetSettings: () => invoke<BrowserSettings>("browser_get_settings"),
  browserUpdateSettings: (settings: BrowserSettings) =>
    invoke<BrowserSettings>("browser_update_settings", { settings }),
  browserGetAdblockStats: () => invoke<AdBlockStats>("browser_get_adblock_stats"),
  browserListBookmarks: () => invoke<BrowserBookmark[]>("browser_list_bookmarks"),
  browserUpsertBookmark: (input: UpsertBookmarkInput) =>
    invoke<BrowserBookmark>("browser_upsert_bookmark", { input }),
  browserDeleteBookmark: (id: string) => invoke<void>("browser_delete_bookmark", { id }),
  browserListHistory: (query?: string | null, limit?: number) =>
    invoke<BrowserHistoryEntry[]>("browser_list_history", {
      query: query ?? null,
      limit: limit ?? 50,
    }),
  browserClearHistory: () => invoke<void>("browser_clear_history"),
  browserListScrapeRecipes: () => invoke<ScrapeRecipe[]>("browser_list_scrape_recipes"),
  browserUpsertScrapeRecipe: (input: UpsertScrapeRecipeInput) =>
    invoke<ScrapeRecipe>("browser_upsert_scrape_recipe", { input }),
  browserDeleteScrapeRecipe: (id: string) => invoke<void>("browser_delete_scrape_recipe", { id }),
  browserScrapePage: (opts: {
    tabId?: string | null;
    url?: string | null;
    selector?: string | null;
    recipeName?: string | null;
  }) =>
    invoke<ScrapeSnapshot>("browser_scrape_page", {
      tabId: opts.tabId ?? null,
      url: opts.url ?? null,
      selector: opts.selector ?? null,
      recipeName: opts.recipeName ?? null,
    }),
  browserListScrapeSnapshots: (limit?: number) =>
    invoke<ScrapeSnapshot[]>("browser_list_scrape_snapshots", { limit: limit ?? 30 }),
  browserDeleteScrapeSnapshot: (id: string) =>
    invoke<void>("browser_delete_scrape_snapshot", { id }),
  browserCaptureScreenshot: (tabId: string, boardId?: string | null) =>
    invoke<StoryboardCard>("browser_capture_screenshot", { tabId, boardId: boardId ?? null }),

  // Autonomous Trend Intelligence Engine
  trendsGetDashboard: () => invoke<TrendDashboardPayload>("trends_get_dashboard"),
  trendsRunSweep: (opts?: {
    sourceIds?: string[] | null;
    runAiSynthesis?: boolean | null;
    absorbDarwin?: boolean | null;
    aiEngine?: string | null;
  }) =>
    invoke<TrendDashboardPayload>("trends_run_sweep", {
      sourceIds: opts?.sourceIds ?? null,
      runAiSynthesis: opts?.runAiSynthesis ?? null,
      absorbDarwin: opts?.absorbDarwin ?? null,
      aiEngine: opts?.aiEngine ?? null,
    }),
  trendsSynthesizeClusters: (clusterId?: string | null, aiEngine?: string | null) =>
    invoke<TrendCluster[]>("trends_synthesize_clusters", {
      clusterId: clusterId ?? null,
      aiEngine: aiEngine ?? null,
    }),
  trendsUpsertSource: (input: UpsertTrendSourceInput) =>
    invoke<TrendSource>("trends_upsert_source", { input }),
  trendsDeleteSource: (id: string) => invoke<void>("trends_delete_source", { id }),
  trendsUpdateSettings: (settings: TrendSettings) =>
    invoke<TrendSettings>("trends_update_settings", { settings }),
  trendsClearData: () => invoke<void>("trends_clear_data"),
  trendsTrackUrl: (url: string, name?: string | null, category?: string | null) =>
    invoke<TrendSource>("trends_track_url", {
      url,
      name: name ?? null,
      category: category ?? null,
    }),

  // DARWIN — Evolving Constellation Knowledge Brain
  darwinGetGraph: () => invoke<DarwinGraphPayload>("darwin_get_graph"),
  darwinAbsorbThought: (input: DarwinAbsorbInput) =>
    invoke<DarwinNode>("darwin_absorb_thought", { input }),
  darwinAbsorbEcosystem: () =>
    invoke<{ absorbed: number; synapses_forged: number }>("darwin_absorb_ecosystem"),
  darwinAbsorbTrendCluster: (clusterId: string) =>
    invoke<number>("darwin_absorb_trend_cluster", { clusterId }),
  darwinUpdateNode: (input: DarwinUpdateNodeInput) =>
    invoke<DarwinNode>("darwin_update_node", { input }),
  darwinDeleteNode: (id: string) => invoke<void>("darwin_delete_node", { id }),
  darwinTouchNode: (id: string) => invoke<void>("darwin_touch_node", { id }),
  darwinLinkNodes: (
    sourceId: string,
    targetId: string,
    relationType?: string | null,
    evidence?: string | null
  ) =>
    invoke<DarwinEdge>("darwin_link_nodes", {
      sourceId,
      targetId,
      relationType: relationType ?? null,
      evidence: evidence ?? null,
    }),
  darwinDeleteEdge: (edgeId: string) => invoke<void>("darwin_delete_edge", { edgeId }),
  darwinEvolve: (useAi?: boolean, aiEngine?: string | null) =>
    invoke<DarwinEvolutionEvent>("darwin_evolve", {
      useAi: useAi ?? true,
      aiEngine: aiEngine ?? null,
    }),
  darwinAsk: (request: DarwinAskRequest) =>
    invoke<DarwinAskResponse>("darwin_ask", { request }),
  darwinUpdateSettings: (settings: DarwinSettings) =>
    invoke<DarwinSettings>("darwin_update_settings", { settings }),
  darwinDiscardNodes: (ids: string[], permanent = false) =>
    invoke<import("../types").DarwinDiscardResult>("darwin_discard_nodes", { ids, permanent }),
  darwinClearVaultScope: (params: {
    domain?: string | null;
    folder?: string | null;
    tier?: string | null;
    permanent?: boolean;
  }) =>
    invoke<import("../types").DarwinDiscardResult>("darwin_clear_vault_scope", {
      domain: params.domain ?? null,
      folder: params.folder ?? null,
      tier: params.tier ?? null,
      permanent: params.permanent ?? false,
    }),
  darwinRestoreNodes: (ids: string[]) =>
    invoke<number>("darwin_restore_nodes", { ids }),
  darwinListDiscarded: () =>
    invoke<DarwinNode[]>("darwin_list_discarded"),
  darwinPurgeTrash: () =>
    invoke<number>("darwin_purge_trash"),
  darwinCleanupAudit: () =>
    invoke<import("../types").DarwinCleanupReport>("darwin_cleanup_audit"),
  darwinAutoOrganize: () =>
    invoke<import("../types").DarwinOrganizeResult>("darwin_auto_organize"),
  darwinRunDeepResearch: (request: import("../types").DeepResearchRequest) =>
    invoke<import("../types").DeepResearchRun>("darwin_run_deep_research", { request }),
  darwinNocaBrowseGather: (params: {
    topic: string;
    focus?: string;
    openLiveBrowser?: boolean;
    seedUrl?: string | null;
    aiEngine?: string;
    depth?: string;
    absorbDarwin?: boolean;
    createContentKit?: boolean;
  }) =>
    invoke<{ run: import("../types").DeepResearchRun; content_kit: Record<string, unknown> | null }>(
      "darwin_noca_browse_gather",
      {
        topic: params.topic,
        focus: params.focus ?? "news_content",
        openLiveBrowser: params.openLiveBrowser ?? true,
        seedUrl: params.seedUrl ?? null,
        aiEngine: params.aiEngine ?? "auto",
        depth: params.depth ?? "standard",
        absorbDarwin: params.absorbDarwin ?? true,
        createContentKit: params.createContentKit ?? false,
      }
    ),
  darwinCreateContentKit: (params: {
    runId?: string | null;
    topic?: string | null;
    platforms?: string[];
  }) =>
    invoke<Record<string, unknown>>("darwin_create_content_kit", {
      runId: params.runId ?? null,
      topic: params.topic ?? null,
      platforms: params.platforms ?? ["tiktok", "youtube", "x"],
    }),
  darwinListResearchRuns: (limit = 25) =>
    invoke<import("../types").DeepResearchRun[]>("darwin_list_research_runs", { limit }),
  darwinDeleteResearchRun: (id: string) =>
    invoke<void>("darwin_delete_research_run", { id }),
  darwinOpenClawStatus: (gatewayUrl?: string | null) =>
    invoke<import("../types").OpenClawStatus>("darwin_openclaw_status", {
      gatewayUrl: gatewayUrl ?? null,
    }),
  darwinConnectOpenClawMcp: () =>
    invoke<McpServerConfig>("darwin_connect_openclaw_mcp"),

  // DARWIN Live Voice Link (100% CPU-Only, 0 MB VRAM)
  voiceGetStatus: () => invoke<VoiceStatus>("voice_get_status"),
  voiceUpdateConfig: (config: VoiceConfig) =>
    invoke<VoiceStatus>("voice_update_config", { config }),
  voiceInstallPack: () => invoke<VoiceStatus>("voice_install_pack"),
  voiceSetMode: (mode: string) => invoke<VoiceStatus>("voice_set_mode", { mode }),
  voiceSetMuted: (muted: boolean) => invoke<VoiceStatus>("voice_set_muted", { muted }),
  voiceInterrupt: () => invoke<VoiceStatus>("voice_interrupt"),
  voiceSpeakText: (text: string) => invoke<void>("voice_speak_text", { text }),
  voicePreview: (voiceId?: string, speed?: number) =>
    invoke<void>("voice_preview", {
      voiceId: voiceId ?? null,
      speed: speed ?? null,
    }),
  voiceListCustomVoices: () =>
    invoke<import("../types").CustomVoiceProfile[]>("voice_list_custom_voices"),
  voiceImportCustomVoice: (input: {
    name: string;
    filePath?: string | null;
    audioBase64?: string | null;
    sourceFilename?: string | null;
  }) =>
    invoke<VoiceStatus>("voice_import_custom_voice", {
      name: input.name,
      filePath: input.filePath ?? null,
      audioBase64: input.audioBase64 ?? null,
      sourceFilename: input.sourceFilename ?? null,
    }),
  voiceDeleteCustomVoice: (id: string) =>
    invoke<VoiceStatus>("voice_delete_custom_voice", { id }),
  voiceListInputDevices: () => invoke<VoiceInputDeviceInfo[]>("voice_list_input_devices"),
  voiceTestMic: (durationSecs?: number) =>
    invoke<VoiceMicTestResult>("voice_test_mic", {
      durationSecs: durationSecs ?? 3.5,
    }),
  voiceInstallJarvisDataset: () => invoke<VoiceStatus>("voice_install_jarvis_dataset"),
  voiceInstallSttTier: (tier: string) =>
    invoke<VoiceStatus>("voice_install_stt_tier", { tier }),
  voiceEvaluateWavDir: (dirPath: string) =>
    invoke<VoiceEvalReport>("voice_evaluate_wav_dir", { dirPath }),

  // Pulse-NOCA Full App & WebView2 Control Engine (0 MB GPU VRAM)
  nocaGetStatus: () => invoke<NocaStatus>("noca_get_status"),
  nocaUpdateConfig: (config: NocaConfig) =>
    invoke<NocaStatus>("noca_update_config", { config }),
  nocaObserve: (target?: string, query?: string) =>
    invoke<Record<string, unknown>>("noca_observe", {
      target: target ?? "app",
      query: query ?? null,
    }),
  nocaAct: (request: Record<string, unknown>) =>
    invoke<Record<string, unknown>>("noca_act", { request }),
  nocaAbort: () => invoke<NocaStatus>("noca_abort"),
  // Modular Workflow Rig (Lockable / Dockable Nodes & Presets)
  workflowGetRig: () => invoke<WorkflowRigConfig>("workflow_get_rig"),
  workflowSaveRig: (rig: WorkflowRigConfig) =>
    invoke<WorkflowRigConfig>("workflow_save_rig", { rig }),
  workflowListPresets: () => invoke<WorkflowRigPreset[]>("workflow_list_presets"),
  workflowApplyPreset: (presetId: string, respectLocks = true) =>
    invoke<WorkflowRigConfig>("workflow_apply_preset", {
      presetId,
      respectLocks,
    }),

  // AI Video Editing Space & Reference Video Style Skill Studio
  editorListProjects: () => invoke<VideoEditProject[]>("editor_list_projects"),
  editorGetProject: (id: string) =>
    invoke<VideoEditProject | null>("editor_get_project", { id }),
  editorCreateProject: (input: {
    name: string;
    description?: string | null;
    aspectRatio?: string | null;
    sourcePathOrHash?: string | null;
  }) =>
    invoke<VideoEditProject>("editor_create_project", {
      name: input.name,
      description: input.description ?? null,
      aspectRatio: input.aspectRatio ?? null,
      sourcePathOrHash: input.sourcePathOrHash ?? null,
    }),
  editorUpdateProject: (project: VideoEditProject) =>
    invoke<VideoEditProject>("editor_update_project", { project }),
  editorDeleteProject: (id: string) => invoke<void>("editor_delete_project", { id }),
  editorApplyOperations: (projectId: string, operations: Record<string, unknown>[]) =>
    invoke<VideoEditProject>("editor_apply_operations", { projectId, operations }),
  editorAiPromptEdit: (projectId: string, prompt: string, allowCloud = true) =>
    invoke<EditorAiPromptResult>("editor_ai_prompt_edit", {
      projectId,
      prompt,
      allowCloud,
    }),
  editorRenderProject: (
    projectId: string,
    outputPath?: string | null,
    options?: EditorRenderOptions | null
  ) =>
    invoke<EditorRenderResult>("editor_render_project", {
      projectId,
      outputPath: outputPath ?? null,
      options: options ?? null,
    }),
  editorGetHardwareInfo: () => invoke<EditorHardwareInfo>("editor_get_hardware_info"),
  editorRemoveSilences: (
    projectId: string,
    noiseDb = -32,
    minSilenceSec = 0.45,
    padSec = 0.08
  ) =>
    invoke<EditorMagicResult>("editor_remove_silences", {
      projectId,
      noiseDb,
      minSilenceSec,
      padSec,
    }),
  editorDetectBeats: (projectId: string, clipId?: string | null) =>
    invoke<EditorMagicResult>("editor_detect_beats", {
      projectId,
      clipId: clipId ?? null,
    }),
  editorGenerateProxy: (projectId: string, clipId: string) =>
    invoke<EditorMagicResult>("editor_generate_proxy", {
      projectId,
      clipId,
    }),
  editorExtractWaveform: (projectId: string, clipId: string) =>
    invoke<VideoEditProject>("editor_extract_waveform", {
      projectId,
      clipId,
    }),
  editorDeleteTranscriptRange: (
    projectId: string,
    clipId: string,
    startSec: number,
    endSec: number
  ) =>
    invoke<EditorMagicResult>("editor_delete_transcript_range", {
      projectId,
      clipId,
      startSec,
      endSec,
    }),
  editorSearchBroll: (
    query: string,
    orientation?: string | null,
    sourceFilter?: string | null,
    limit?: number
  ) =>
    invoke<BrollSearchResponse>("editor_search_broll", {
      query,
      orientation: orientation ?? null,
      sourceFilter: sourceFilter ?? null,
      limit: limit ?? 24,
    }),
  editorImportBroll: (input: {
    downloadUrl: string;
    fallbackPreviewUrl?: string | null;
    title: string;
    saveToDownloads?: boolean;
    projectId?: string | null;
    track?: number;
    atSec?: number | null;
  }) =>
    invoke<BrollImportResult>("editor_import_broll", {
      downloadUrl: input.downloadUrl,
      fallbackPreviewUrl: input.fallbackPreviewUrl ?? null,
      title: input.title,
      saveToDownloads: input.saveToDownloads ?? true,
      projectId: input.projectId ?? null,
      track: input.track ?? 1,
      atSec: input.atSec ?? null,
    }),
  editorSuggestBroll: (projectId: string) =>
    invoke<BrollSuggestionSlot[]>("editor_suggest_broll", { projectId }),
  editorSaveBrollApiKey: (provider: "pexels" | "pixabay", apiKey: string) =>
    invoke<void>("editor_save_broll_api_key", { provider, apiKey }),
  editorAutoCaptionClip: (projectId: string, clipId?: string | null) =>
    invoke<EditorMagicResult>("editor_auto_caption_clip", {
      projectId,
      clipId: clipId ?? null,
    }),
  editorApplyAnalysisCaptions: (projectId: string, analysisId: string) =>
    invoke<VideoEditProject>("editor_apply_analysis_captions", {
      projectId,
      analysisId,
    }),
  editorListStyleSkills: () => invoke<VideoStyleSkill[]>("editor_list_style_skills"),
  editorExtractStyleSkill: (input: {
    pathOrHash: string;
    name?: string | null;
    category?: string | null;
    focusNotes?: string | null;
    allowCloud?: boolean;
  }) =>
    invoke<VideoStyleSkill>("editor_extract_style_skill", {
      pathOrHash: input.pathOrHash,
      name: input.name ?? null,
      category: input.category ?? null,
      focusNotes: input.focusNotes ?? null,
      allowCloud: input.allowCloud ?? true,
    }),
  editorUpsertStyleSkill: (skill: VideoStyleSkill) =>
    invoke<VideoStyleSkill>("editor_upsert_style_skill", { skill }),
  editorDeleteStyleSkill: (id: string) => invoke<void>("editor_delete_style_skill", { id }),
  editorApplyStyleSkill: (projectId: string, skillId: string) =>
    invoke<VideoEditProject>("editor_apply_style_skill", { projectId, skillId }),
  editorAnalyzeDroppedVideo: (
    pathOrHash: string,
    creativeGoal?: string | null,
    allowCloud = true
  ) =>
    invoke<VideoAnalysisResult>("editor_analyze_dropped_video", {
      pathOrHash,
      creativeGoal: creativeGoal ?? null,
      allowCloud,
    }),
  nocaReportResponse: (
    requestId: string,
    payload: Record<string, unknown> | null,
    error: string | null
  ) =>
    invoke<boolean>("noca_report_response", {
      requestId,
      payload,
      error,
    }),
  nocaClearAudit: () => invoke<NocaStatus>("noca_clear_audit"),

  // Settings, Keychain, Telemetry, Window
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (input: Partial<Omit<AppSettings, "has_api_key">>) =>
    invoke<AppSettings>("update_settings", { input }),
  saveApiKey: (secret: string, provider?: string) =>
    invoke<boolean>("save_api_key", { secret, provider: provider ?? null }),
  getConfiguredAiProviders: () => invoke<string[]>("get_configured_ai_providers"),
  testAiProviderConnection: (provider: string, model?: string, endpoint?: string) =>
    invoke<string>("test_ai_provider_connection", {
      provider,
      model: model ?? null,
      endpoint: endpoint ?? null,
    }),
  listAiProviderModels: (provider: string, endpoint?: string) =>
    invoke<string[]>("list_ai_provider_models", {
      provider,
      endpoint: endpoint ?? null,
    }),
  getSystemMetrics: () => invoke<SystemMetrics>("get_system_metrics"),
  getAppVersion: () => invoke<string>("get_app_version"),
  checkForUpdates: (notify?: boolean) =>
    invoke<AppUpdateInfo>("check_for_updates", { notify: notify ?? false }),
  getCachedUpdateInfo: () => invoke<AppUpdateInfo | null>("get_cached_update_info"),
  installAppUpdate: () => invoke<void>("install_app_update"),
  windowMinimize: () => invoke<void>("window_minimize"),
  windowToggleMaximize: () => invoke<boolean>("window_toggle_maximize"),
  windowClose: () => invoke<void>("window_close"),
  windowStartDragging: () => invoke<void>("window_start_dragging"),

  onEvent: <T,>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> =>
    listen<T>(event, (e) => handler(e.payload)),
};

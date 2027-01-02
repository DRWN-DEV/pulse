export type Horizon = "inbox" | "today" | "week" | "month" | "backlog";
export type TaskStatus = "inbox" | "todo" | "in_progress" | "done" | "archived";
export type ThemeMode = "dark" | "light";
export type AccentTheme = "indigo" | "emerald" | "amber" | "rose" | "cyan";

export type AppSection =
  | "inbox"
  | "today"
  | "week"
  | "month"
  | "goals"
  | "filters"
  | "notes"
  | "analytics"
  | "storyboard"
  | "clipboard"
  | "drafts"
  | "local_ai"
  | "automations"
  | "mcp"
  | "social"
  | "browser"
  | "trends"
  | "editor"
  | "rig"
  | "darwin"
  | "guide";

export interface Tag {
  id: string;
  name: string;
  color: string;
}

export interface Subtask {
  id: string;
  task_id: string;
  title: string;
  is_done: boolean;
  sort_order: number;
}

export interface Task {
  id: string;
  title: string;
  notes_md: string;
  status: TaskStatus;
  horizon: Horizon;
  priority: number; // 0 = none, 1 = low, 2 = medium, 3 = high
  due_date: string | null; // YYYY-MM-DD
  scheduled_date: string | null; // YYYY-MM-DD
  time_block_start: string | null; // HH:MM
  time_block_end: string | null; // HH:MM
  effort_mins: number | null;
  actual_mins: number;
  recurrence_rule: string | null; // daily | weekdays | weekly | monthly | null
  goal_id: string | null;
  social_account_id: string | null;
  sort_order: number;
  completed_at: string | null;
  created_at: string;
  updated_at: string;
  subtasks: Subtask[];
  tags: Tag[];
}

export interface CreateTaskInput {
  title: string;
  notes_md?: string;
  status?: TaskStatus;
  horizon?: Horizon;
  priority?: number;
  due_date?: string | null;
  scheduled_date?: string | null;
  time_block_start?: string | null;
  time_block_end?: string | null;
  effort_mins?: number | null;
  recurrence_rule?: string | null;
  goal_id?: string | null;
  social_account_id?: string | null;
  tag_names?: string[];
}

export interface UpdateTaskInput {
  id: string;
  title?: string;
  notes_md?: string;
  status?: TaskStatus;
  horizon?: Horizon;
  priority?: number;
  due_date?: string | null;
  scheduled_date?: string | null;
  time_block_start?: string | null;
  time_block_end?: string | null;
  effort_mins?: number | null;
  actual_mins?: number;
  recurrence_rule?: string | null;
  goal_id?: string | null;
  social_account_id?: string | null;
  sort_order?: number;
  tag_names?: string[];
}

export interface ParsedQuickCapture {
  title: string;
  priority: number;
  due_date: string | null;
  scheduled_date: string | null;
  time_block_start: string | null;
  time_block_end: string | null;
  effort_mins: number | null;
  recurrence_rule: string | null;
  horizon: Horizon;
  tags: string[];
}

export interface Goal {
  id: string;
  title: string;
  description: string;
  horizon: "quarterly" | "yearly";
  period_label: string;
  color: string;
  target_value: number;
  current_value: number;
  unit: string;
  status: "active" | "completed" | "paused";
  linked_task_count: number;
  completed_task_count: number;
  progress_pct: number;
  created_at: string;
  updated_at: string;
}

export interface Habit {
  id: string;
  title: string;
  icon: string;
  color: string;
  frequency: "daily" | "weekly";
  target_per_week: number;
  current_streak: number;
  best_streak: number;
  completed_today: boolean;
  recent_dates: string[]; // YYYY-MM-DD completed in last 112 days
  created_at: string;
}

export interface Note {
  id: string;
  title: string;
  content_md: string;
  task_id: string | null;
  social_account_id: string | null;
  pinned: boolean;
  created_at: string;
  updated_at: string;
}

export interface FocusSession {
  id: string;
  task_id: string | null;
  started_at: string;
  ended_at: string | null;
  duration_mins: number;
  mode: "pomodoro" | "flow" | "short_break" | "long_break";
  completed: boolean;
}

export interface AnalyticsSummary {
  completed_today: number;
  completed_this_week: number;
  completed_this_month: number;
  overdue_count: number;
  focus_mins_today: number;
  focus_mins_week: number;
  completion_by_horizon: { horizon: string; total: number; completed: number }[];
  daily_velocity: { date: string; completed: number; focus_mins: number }[];
  tag_breakdown: { tag: string; color: string; count: number }[];
  habit_heatmap: { date: string; count: number }[];
}

export interface SocialAccount {
  id: string;
  name: string;
  platform: string;
  account_label: string;
  url: string;
  current_url: string;
  icon: string;
  color: string;
  profile_dir_key: string;
  is_pinned: boolean;
  auto_sleep_mins: number;
  muted: boolean;
  feed_blocker: boolean;
  zoom_level: number;
  user_agent_mode: "desktop" | "mobile";
  sort_order: number;
  runtime_state: "sleeping" | "active" | "background";
  last_active_at: string | null;
}

export interface CreateSocialAccountInput {
  name: string;
  platform: string;
  account_label?: string;
  url: string;
  icon: string;
  color: string;
  auto_sleep_mins?: number;
}

export interface UpdateSocialAccountInput {
  id: string;
  name?: string;
  account_label?: string;
  url?: string;
  color?: string;
  auto_sleep_mins?: number;
  is_pinned?: boolean;
}

export interface SocialModalDraft {
  mode: "create" | "add_to_platform" | "edit";
  platform?: string;
  name?: string;
  url?: string;
  icon?: string;
  color?: string;
  account?: SocialAccount;
}

export interface McpServerConfig {
  id: string;
  name: string;
  transport: "stdio" | "http";
  command: string | null;
  args: string[];
  env: Record<string, string>;
  url: string | null;
  headers: Record<string, string>;
  enabled: boolean;
  auto_restart: boolean;
  preset_key: string | null;
  status: "disconnected" | "connecting" | "connected" | "error";
  last_error: string | null;
  tool_count: number;
  resource_count: number;
  prompt_count: number;
}

export interface McpToolInfo {
  server_id: string;
  server_name: string;
  name: string;
  description: string | null;
  input_schema: Record<string, unknown>;
}

export interface McpResourceInfo {
  server_id: string;
  server_name: string;
  uri: string;
  name: string;
  description: string | null;
  mime_type: string | null;
}

export interface McpPromptInfo {
  server_id: string;
  server_name: string;
  name: string;
  description: string | null;
  arguments: { name: string; description?: string; required?: boolean }[];
}

export interface McpLogEntry {
  id: string;
  timestamp: string;
  server_id: string;
  server_name: string;
  direction: "outbound" | "inbound" | "system";
  method: string;
  payload: unknown;
  duration_ms: number | null;
  is_error: boolean;
}

export interface BuiltInMcpStatus {
  running: boolean;
  port: number;
  http_endpoint: string;
  executable_path: string;
  exposed_tools: number;
  requests_served: number;
}

export interface SystemMetrics {
  app_ram_mb: number;
  webview_ram_mb: number;
  total_ram_mb: number;
  cpu_percent: number;
  active_webviews: number;
  sleeping_webviews: number;
  connected_mcp_servers: number;
  uptime_secs: number;
}

export interface AppSettings {
  theme: ThemeMode;
  accent: AccentTheme;
  motion_intensity: "hyper" | "snappy" | "reduced";
  performance_mode?: "full_potential" | "balanced" | "eco";
  global_hotkey: string;
  default_sleep_mins: number;
  focus_shield_auto: boolean;
  focus_sound_enabled: boolean;
  minimize_to_tray: boolean;
  reminder_notifications: boolean;
  auto_backup_hours: number;
  mcp_server_port: number;
  mcp_server_enabled: boolean;
  ai_provider:
    | "local"
    | "gemini"
    | "openai"
    | "anthropic"
    | "openrouter"
    | "deepseek"
    | "groq"
    | "ollama"
    | "custom";
  ai_model: string;
  ai_endpoint: string;
  has_api_key: boolean;
}

export interface GlobalSearchResult {
  tasks: Task[];
  notes: Note[];
}

export interface AiToolCallTrace {
  server_name: string;
  tool_name: string;
  arguments: unknown;
  result: unknown;
  is_error?: boolean;
}

export interface AiChatMessage {
  role: "user" | "assistant" | "tool";
  content: string;
  tool_calls?: AiToolCallTrace[];
  timestamp: string;
}

export interface AssetRecord {
  hash: string;
  file_name: string;
  mime_type: string;
  media_kind: "image" | "video" | "audio" | "file";
  size_bytes: number;
  width: number | null;
  height: number | null;
  duration_secs: number | null;
  file_path: string;
  thumb_path: string | null;
  media_url: string;
  thumb_url: string | null;
  created_at: string;
}

export interface Storyboard {
  id: string;
  name: string;
  description: string;
  aspect_ratio: "9:16" | "16:9" | "1:1";
  card_count: number;
  total_duration_secs: number;
  created_at: string;
  updated_at: string;
}

export interface DrawStroke {
  id: string;
  tool: "pen" | "arrow" | "rect" | "text";
  color: string;
  width: number;
  points: { x: number; y: number }[];
  text?: string;
}

export interface StoryboardCard {
  id: string;
  board_id: string;
  card_type: "image" | "video" | "audio" | "palette" | "web" | "widget" | "script" | "note";
  title: string;
  x: number;
  y: number;
  width: number;
  height: number;
  z_index: number;
  asset_hash: string | null;
  media_url: string | null;
  thumb_url: string | null;
  data_json: Record<string, unknown>;
  annotations_json: DrawStroke[];
  duration_secs: number;
  seq_order: number;
  linked_task_id: string | null;
  created_at: string;
  updated_at: string;
}

export type EdgeAnchor = "top" | "right" | "bottom" | "left" | "auto";
export type EdgeStyle = "animated" | "solid" | "dashed";

export interface StoryboardEdge {
  id: string;
  board_id: string;
  from_card_id: string;
  to_card_id: string;
  from_anchor: EdgeAnchor;
  to_anchor: EdgeAnchor;
  label: string;
  color: string;
  style: EdgeStyle;
  created_at: string;
}

export interface ClipboardItem {
  id: string;
  kind: "text" | "link" | "hex" | "image";
  content: string;
  asset_hash: string | null;
  media_url: string | null;
  thumb_url: string | null;
  pinned: boolean;
  created_at: string;
}

export interface WorkspacePreset {
  id: string;
  name: string;
  icon: string;
  color: string;
  description: string;
  target_section: AppSection;
  social_account_id: string | null;
  split_view_mode: "none" | "tasks" | "notes" | "drafts";
  storyboard_id: string | null;
  focus_shield: boolean;
  task_filter: string | null;
  created_at: string;
}

export interface DraftChecklistItem {
  id: string;
  label: string;
  done: boolean;
}

export interface ContentDraft {
  id: string;
  title: string;
  platform: string;
  social_account_id: string | null;
  hook: string;
  caption: string;
  hashtags: string[];
  checklist: DraftChecklistItem[];
  status: "idea" | "drafting" | "ready" | "posted";
  created_at: string;
  updated_at: string;
}

export interface McpMacroStep {
  server_id: string;
  tool_name: string;
  arguments: Record<string, unknown>;
}

export interface McpMacro {
  id: string;
  name: string;
  description: string;
  hotkey: string | null;
  schedule_hhmm: string | null;
  steps: McpMacroStep[];
  last_run_at: string | null;
  created_at: string;
}

export interface McpMacroRunResult {
  macro_id: string;
  macro_name: string;
  outputs: {
    server_name: string;
    tool_name: string;
    arguments: unknown;
    result: unknown;
    is_error: boolean;
  }[];
  ran_at: string;
}

export interface BackupInfo {
  file_name: string;
  file_path: string;
  size_bytes: number;
  created_at: string;
}

export interface GpuHardwareInfo {
  gpu_name: string;
  vendor: "nvidia" | "amd" | "cpu" | string;
  vram_total_mb: number;
  vram_used_mb: number;
  vram_free_mb: number;
  temperature_c: number | null;
  gpu_util_pct: number | null;
  cuda_version: string | null;
  cpu_threads: number;
  recommended_backend: "cuda13" | "cuda12" | "vulkan" | string;
}

export interface LocalLlmConfig {
  backend: "cuda13" | "cuda12" | "vulkan" | string;
  ctx_size: number;
  gpu_layers: number;
  kv_cache_quant: "q8_0" | "q4_0" | "f16" | string;
  flash_attn: boolean;
  threads: number;
  temperature: number;
  max_tokens: number;
  fast_mode: boolean;
  inject_live_tasks: boolean;
  speculative_mode?: "auto" | "dflash" | "ngram" | "off" | string;
}

export interface LlmRuntimeBenchmark {
  model_id: string;
  model_name: string;
  backend: string;
  spec_accelerator: string | null;
  vram_used_mb: number;
  vram_free_mb: number;
  vram_total_mb: number;
  cold_ttft_ms: number;
  warm_kv_ttft_ms: number;
  kv_cached_tokens: number;
  decode_tok_per_sec: number;
  retrieval_ms: number;
  recommendation: string;
  benchmarked_at: string;
}

export interface LocalLlmModel {
  id: string;
  name: string;
  repo_id: string;
  file_name: string;
  download_url: string;
  quant: string;
  params_label: string;
  size_bytes: number;
  vram_est_gb: number;
  description: string;
  is_default: boolean;
  supports_thinking: boolean;
  downloaded: boolean;
  local_path: string | null;
  partial_bytes: number;
}

export interface LocalLlmDownloadProgress {
  id: string;
  name: string;
  downloaded_bytes: number;
  total_bytes: number;
  percent: number;
  speed_mbps: number;
  eta_secs: number;
  status: "downloading" | "extracting" | "done" | "cancelled" | "error" | string;
  error: string | null;
}

export interface LocalLlmStatus {
  state: "stopped" | "starting" | "ready" | "error" | string;
  engine_installed: boolean;
  installed_backends: string[];
  active_model_id: string | null;
  active_model_name: string | null;
  active_backend: string | null;
  port: number;
  endpoint: string;
  ctx_size: number;
  gpu_layers_used: number;
  uptime_secs: number;
  last_error: string | null;
  hardware: GpuHardwareInfo;
  config: LocalLlmConfig;
  active_downloads: LocalLlmDownloadProgress[];
  vision_enabled?: boolean;
  vision_projector?: string | null;
  spec_accelerator?: string | null;
}

export interface HfModelSearchHit {
  repo_id: string;
  downloads: number;
  likes: number;
  tags: string[];
}

export interface HfRepoGgufFile {
  repo_id: string;
  file_name: string;
  quant: string;
  size_bytes: number;
  vram_fit:
    | "fits_gpu"
    | "tight_gpu"
    | "hybrid_offload"
    | "cpu_friendly"
    | "cpu_heavy"
    | "ideal_8gb"
    | "tight_8gb"
    | "unknown"
    | string;
  download_url: string;
}

export interface LlmStreamChunkEvent {
  request_id: string;
  delta: string;
  reasoning_delta: string;
  tokens: number;
  tok_per_sec: number;
  ttft_ms: number;
}

export interface LlmEnginePhaseEvent {
  request_id: string;
  phase:
    | "idle"
    | "assembling_context"
    | "prefilling_kv"
    | "deep_reasoning"
    | "generating"
    | "running_tool"
    | "enforcing_action"
    | "recovering"
    | string;
  detail: string;
  active_tool?: string | null;
  reasoning_tier?: "off_minimal" | "low_medium" | "high" | string;
  reasoning_budget?: number;
  retrieval_ms?: number;
  round: number;
  max_rounds: number;
  prompt_tokens?: number;
  ctx_size?: number;
}

export interface AiPcTelemetrySnapshot {
  sys_cpu_pct: number;
  sys_ram_used_gb: number;
  sys_ram_total_gb: number;
  sys_ram_pct: number;
  pulse_ram_mb: number;
  webview_ram_mb: number;
  llama_ram_mb: number;
  llama_cpu_pct: number;
  llama_pid: number | null;
  gpu_name: string;
  vendor: string;
  gpu_util_pct: number;
  gpu_mem_ctrl_pct: number;
  vram_used_mb: number;
  vram_free_mb: number;
  vram_total_mb: number;
  temperature_c: number | null;
  power_draw_w: number | null;
  power_limit_w: number | null;
  gpu_clock_mhz: number | null;
  cuda_version: string | null;
  engine_state: string;
  active_model_name: string | null;
  active_backend: string | null;
  gpu_layers_used: number;
  phase: string;
  phase_detail: string;
  active_tool: string | null;
  round: number;
  max_rounds: number;
  tok_per_sec: number;
  peak_tok_per_sec: number;
  ttft_ms: number;
  generated_tokens: number;
  prompt_tokens: number;
  ctx_size: number;
  elapsed_ms: number;
  last_chunk_age_ms: number;
  stall_warning: boolean;
  stalls_recovered: number;
  tools_executed: number;
  slot_processing: boolean | null;
  kv_cached_tokens?: number;
  retrieval_ms?: number;
  reasoning_tier?: string;
  cache_hit?: boolean;
  fast_path?: string | null;
  spec_accelerator?: string | null;
}

export interface LlmStreamDoneEvent {
  request_id: string;
  message: AiChatMessage;
  stats: {
    ttft_ms: number;
    tok_per_sec: number;
    tokens: number;
    prompt_tokens_est?: number;
    kv_cached_tokens?: number;
    retrieval_ms?: number;
    reasoning_tier?: string;
    cache_hit?: boolean;
    fast_path?: string | null;
    ctx_size?: number;
  };
}

export interface AiChatSession {
  id: string;
  title: string;
  messages: AiChatMessage[];
  created_at: string;
  updated_at: string;
}

export interface AiUiActionEvent {
  type: "focus_control" | "switch_workspace" | "open_storyboard" | "navigate";
  action?: "start" | "pause" | "reset";
  mode?: "pomodoro" | "flow" | "short_break";
  mins?: number;
  task_id?: string | null;
  focus_shield?: boolean | null;
  ambience?: boolean | null;
  section?: AppSection;
  social_account_id?: string | null;
  social_platform?: string | null;
  display_name?: string | null;
  date?: string | null;
  split_view?: "none" | "tasks" | "notes" | "drafts" | null;
  board_id?: string | null;
}

// ============================================================
// NATIVE RUST AUTOMATIONS ENGINE
// ============================================================

export type AutomationTriggerType =
  | "schedule"
  | "pulse_event"
  | "folder_watch"
  | "clipboard_pattern"
  | "manual"
  | "webhook"
  | "mcp_trigger";

export type AutomationLane = "native_local" | "local_gpu" | "external_cloud";

export type AutomationNodeType =
  | "pulse_tool"
  | "create_task"
  | "create_note"
  | "create_caption_draft"
  | "add_storyboard_card"
  | "analyze_video"
  | "generate_social_pack"
  | "extract_storyboard_beats"
  | "social_publish_pack"
  | "local_shell"
  | "local_ai_prompt"
  | "cloud_ai_prompt"
  | "mcp_tool"
  | "focus_shield"
  | "social_action"
  | "switch_workspace"
  | "notify"
  | "http_request"
  | "scrape_url"
  | "run_trend_pulse"
  | "darwin_absorb"
  | "condition"
  | "delay"
  | "approval_gate";

export interface AutomationNode {
  id: string;
  node_type: AutomationNodeType | string;
  label: string;
  x: number;
  y: number;
  config: Record<string, unknown>;
}

export interface AutomationEdge {
  id: string;
  from: string;
  to: string;
  condition_branch?: "true" | "false" | null;
}

export interface Automation {
  id: string;
  name: string;
  description: string;
  icon: string;
  color: string;
  enabled: boolean;
  strict_local: boolean;
  builder_mode: "linear" | "graph";
  trigger: Record<string, unknown>;
  nodes: AutomationNode[];
  edges: AutomationEdge[];
  scoped_mcp_tools: string[];
  created_at: string;
  updated_at: string;
  last_run_at: string | null;
  run_count: number;
}

export interface UpsertAutomationInput {
  id?: string;
  name: string;
  description?: string;
  icon?: string;
  color?: string;
  enabled?: boolean;
  strict_local?: boolean;
  builder_mode?: "linear" | "graph";
  trigger: Record<string, unknown>;
  nodes: AutomationNode[];
  edges: AutomationEdge[];
  scoped_mcp_tools?: string[];
}

export interface AutomationStepLog {
  node_id: string;
  node_type: string;
  label: string;
  lane: AutomationLane | string;
  status: "success" | "failed" | "skipped" | "waiting_approval" | "dry_run" | string;
  duration_ms: number;
  resolved_input: unknown;
  output: unknown;
  error: string | null;
}

export interface AutomationRun {
  id: string;
  automation_id: string;
  status: "running" | "waiting_approval" | "success" | "failed" | "dry_run" | string;
  trigger_payload: unknown;
  steps_log: AutomationStepLog[];
  duration_ms: number;
  error_message: string | null;
  started_at: string;
  finished_at: string | null;
}

export interface AutomationEngineStatus {
  total_automations: number;
  enabled_automations: number;
  active_runs: number;
  waiting_approvals: number;
  watched_folders: number;
  webhook_base_url: string;
  native_lane_active: number;
  gpu_lane_busy: boolean;
  gpu_lane_queued: number;
  external_lane_active: number;
  gpu_vram_free_mb: number;
  gpu_vram_total_mb: number;
  gpu_idle_unload_mins: number;
}

// ============================================================
// PULSE OS COGNITIVE BRAIN, SEMANTIC MEMORY & CO-PILOT
// ============================================================

export interface TimelineEvent {
  id: string;
  timestamp: string;
  event_type: string;
  summary: string;
  payload: Record<string, unknown>;
}

export interface SemanticMemoryHit {
  id: string;
  kind: "note" | "clipboard" | "draft" | "storyboard" | "automation" | "mcp_tool" | string;
  source_id: string;
  title: string;
  snippet: string;
  score: number;
  metadata: Record<string, unknown>;
  updated_at: string;
}

export interface UiContextSnapshot {
  active_section: string;
  active_storyboard_id?: string | null;
  active_storyboard_name?: string | null;
  active_social_id?: string | null;
  active_social_name?: string | null;
  active_automation_id?: string | null;
  focus_timer_running?: boolean;
  focus_timer_mode?: string | null;
  focus_timer_remaining_secs?: number;
  focus_task_title?: string | null;
}

export interface ActionLedgerEntry {
  id: string;
  actor: "local_ai" | "mcp_server" | "automation" | "user" | string;
  tool_name: string;
  module: string;
  action: string;
  entity_id?: string | null;
  entity_title: string;
  location_hint: string;
  summary: string;
  created_at: string;
}

export interface BrainStatus {
  indexed_memories: number;
  recent_events: number;
  vec_extension_active: boolean;
  active_section: string;
}

export interface McpElicitationRequest {
  request_id: string;
  server_id: string;
  server_name: string;
  message: string;
  mode?: string;
  url?: string;
  requested_schema?: {
    type?: string;
    properties?: Record<
      string,
      {
        type?: string;
        title?: string;
        description?: string;
        enum?: string[];
        default?: unknown;
      }
    >;
    required?: string[];
  };
}

export interface CopilotUiEvent {
  command:
    | "navigate"
    | "open_automation"
    | "highlight_node"
    | "open_storyboard"
    | "open_social_split"
    | "toggle_focus_shield"
    | string;
  payload: Record<string, unknown>;
}

export interface AutomationActionCardStep {
  id: string;
  title: string;
  action_type: string;
  lane: AutomationLane | string;
}

export interface AutomationActionCard {
  kind:
    | "automation_proposal"
    | "automation_saved"
    | "automation_run_result"
    | "caption_draft_created"
    | "tasks_created"
    | "tasks_bulk_updated"
    | "storyboard_created"
    | "focus_controlled"
    | "note_created"
    | "goal_created"
    | string;
  automation_id?: string | null;
  name: string;
  description?: string;
  strict_local?: boolean;
  trigger?: Record<string, unknown>;
  steps?: AutomationActionCardStep[];
  spec?: Record<string, unknown>;
  status?: string;
  duration_ms?: number;
  steps_count?: number;
  dry_run?: boolean;
  // Universal interactive workflow card payloads
  draft?: ContentDraft;
  tasks?: Task[];
  date?: string;
  horizon?: string;
  board_id?: string;
  aspect_ratio?: string;
  total_secs?: number;
  edges_count?: number;
  scenes?: { id: string; title: string; card_type: string; duration_secs: number }[];
  action?: string;
  mode?: string;
  mins?: number;
  focus_shield?: boolean;
  note_id?: string;
  preview?: string;
  goal_id?: string;
  target_value?: number;
  unit?: string;
  affected_count?: number;
  affected_titles?: string[];
  remaining_open?: number;
}

export interface CopilotBuildAutomationResponse {
  engine: string;
  summary: string;
  action_card: AutomationActionCard;
  automation?: Automation | null;
  validated_spec?: Record<string, unknown> | null;
}

// ============================================================
// STUDIO VIDEO INTELLIGENCE & MULTI-PLATFORM SOCIAL SYNTHESIS
// ============================================================

export interface VideoKeyframe {
  timestamp_secs: number;
  label: string;
  asset_hash: string;
  media_url: string;
  thumb_url: string | null;
  scene_score: number | null;
}

export interface VideoAudioTelemetry {
  has_audio: boolean;
  mean_volume_db: number | null;
  max_volume_db: number | null;
  hook_energy: "punchy" | "balanced" | "soft" | "silent" | string;
  silence_gaps: number[];
}

export interface VideoStoryboardBeat {
  beat_index: number;
  timecode: string;
  duration_secs: number;
  title: string;
  shot_type: string;
  camera_move: string;
  visual_direction: string;
  dialogue_vo: string;
  keyframe_hash: string | null;
}

export interface SocialPostVariant {
  platform: string;
  enabled: boolean;
  hook: string;
  caption: string;
  hashtags: string[];
  cta: string;
  best_time: string;
  tone_note: string;
}

export interface TranscriptSegment {
  start_secs: number;
  end_secs: number;
  text: string;
}

export interface VideoEngineStatus {
  ffmpeg_available: boolean;
  whisper_installed: boolean;
  whisper_model_installed: boolean;
  vision_model_ready: boolean;
  vision_model_name: string | null;
  available_vision_models: string[];
}

export interface VideoAnalysisProgressEvent {
  stage: string;
  percent: number;
  detail: string;
  asset_hash: string;
}

export interface VideoAnalysisResult {
  id: string;
  asset_hash: string;
  board_id: string | null;
  card_id: string | null;
  file_name: string;
  file_path: string;
  duration_secs: number;
  width: number;
  height: number;
  aspect_ratio: string;
  fps: number;
  video_codec: string;
  audio_codec: string | null;
  bitrate_kbps: number;
  audio: VideoAudioTelemetry;
  palette_hex: string[];
  keyframes: VideoKeyframe[];
  ai_summary: string;
  creative_angle: string;
  hook_score: number;
  pacing_verdict: string;
  viral_hooks: string[];
  recommended_cuts: string[];
  storyboard_beats: VideoStoryboardBeat[];
  platform_posts: SocialPostVariant[];
  vision_mode: string;
  transcript?: string;
  transcript_segments?: TranscriptSegment[];
  visual_description?: string;
  genre_vibe?: string;
  contact_sheet_url?: string | null;
  scene_cut_timestamps?: number[];
  needs_vision_rerun?: boolean;
  created_at: string;
}

export interface StoryboardPipelineResult {
  ok: boolean;
  board_id: string;
  board_name: string;
  steps_executed: number;
  ordered_card_ids: string[];
  ordered_edge_ids: string[];
  note_id: string;
  draft_ids: string[];
  treatment_md: string;
}

export interface AppUpdateInfo {
  current_version: string;
  available: boolean;
  version?: string | null;
  notes?: string | null;
  pub_date?: string | null;
  checked_at: string;
  status: "up_to_date" | "available" | "offline" | "error";
  message?: string | null;
}

export interface AppUpdateProgressEvent {
  phase: "checking" | "downloading" | "installing" | "restarting" | "error";
  downloaded_bytes: number;
  total_bytes?: number | null;
  percent: number;
  detail: string;
}

// ============================================================
// PULSE BROWSER (NATIVE RUST WEBVIEW2 + AD-BLOCK + ANALYTICS SCRAPER)
// ============================================================

export type BrowserTabLayout = "top" | "sidebar";
export type BrowserSearchEngine =
  | "google"
  | "duckduckgo"
  | "brave"
  | "perplexity"
  | "bing"
  | "youtube"
  | "github"
  | "reddit"
  | "custom";
export type AdBlockLevel = "off" | "standard" | "aggressive";

export interface BrowserTab {
  id: string;
  title: string;
  url: string;
  pinned: boolean;
  muted: boolean;
  zoom_level: number;
  user_agent_mode: "desktop" | "mobile" | string;
  reader_mode: boolean;
  force_dark: boolean;
  loading: boolean;
  is_active: boolean;
  runtime_state: "newtab" | "active" | "background" | "sleeping" | string;
  blocked_count: number;
  blocked_hosts: string[];
  last_active_at: string;
}

export interface BrowserSettings {
  tab_layout: BrowserTabLayout | string;
  search_engine: BrowserSearchEngine | string;
  custom_search_url: string;
  adblock_level: AdBlockLevel | string;
  allowlisted_domains: string[];
  custom_block_domains: string[];
  auto_sleep_mins: number;
  force_dark: boolean;
  show_bookmarks_bar: boolean;
  compact_chrome: boolean;
  homepage_url: string;
  custom_css_by_domain: Record<string, string>;
}

export interface AdBlockStats {
  level: AdBlockLevel | string;
  total_blocked: number;
  tab_blocked: number;
  recent_hosts: string[];
  rules_count: number;
  est_mb_saved: number;
  allowlisted_domains: string[];
}

export interface BrowserBookmark {
  id: string;
  title: string;
  url: string;
  folder: string;
  favicon_color: string;
  is_speed_dial: boolean;
  sort_order: number;
  created_at: string;
}

export interface UpsertBookmarkInput {
  id?: string | null;
  title: string;
  url: string;
  folder?: string | null;
  favicon_color?: string | null;
  is_speed_dial?: boolean | null;
}

export interface BrowserHistoryEntry {
  id: string;
  url: string;
  title: string;
  visit_count: number;
  last_visited_at: string;
}

export interface ScrapeRecipe {
  id: string;
  name: string;
  domain_pattern: string;
  selector: string;
  extract_mode: string;
  notes: string;
  created_at: string;
}

export interface UpsertScrapeRecipeInput {
  id?: string | null;
  name: string;
  domain_pattern?: string | null;
  selector: string;
  extract_mode?: string | null;
  notes?: string | null;
}

export interface ScrapeSnapshot {
  id: string;
  url: string;
  domain: string;
  title: string;
  recipe_name: string;
  word_count: number;
  links_count: number;
  images_count: number;
  tables_count: number;
  items_count: number;
  summary_json: string;
  payload_json: string;
  diff_json: string;
  created_at: string;
}

// ============================================================
// AUTONOMOUS TREND INTELLIGENCE ENGINE
// ============================================================

export type TrendSourceType =
  | "google_trends_rss"
  | "hackernews_api"
  | "reddit_json"
  | "github_trending"
  | "rss_atom"
  | "devto_api"
  | "web_scrape";

export type TrendCategory =
  | "ai_tech"
  | "viral_creator"
  | "business"
  | "dev_oss"
  | "news"
  | "custom";

export interface TrendSource {
  id: string;
  name: string;
  source_type: TrendSourceType | string;
  category: TrendCategory | string;
  target: string;
  keywords_filter: string;
  enabled: boolean;
  color: string;
  last_fetched_at: string | null;
  last_error: string | null;
  signal_count: number;
  created_at: string;
}

export interface UpsertTrendSourceInput {
  id?: string | null;
  name: string;
  source_type: string;
  category?: string | null;
  target: string;
  keywords_filter?: string | null;
  enabled?: boolean | null;
  color?: string | null;
}

export interface TrendSignal {
  id: string;
  source_id: string;
  source_name: string;
  source_type: string;
  category: string;
  title: string;
  url: string;
  summary: string;
  author: string;
  image_url: string;
  engagement_score: number;
  engagement_delta: number;
  velocity_score: number;
  keywords: string[];
  cluster_id: string | null;
  first_seen_at: string;
  last_seen_at: string;
  seen_count: number;
}

export interface TrendCluster {
  id: string;
  topic: string;
  slug: string;
  category: string;
  stage: "breakout" | "accelerating" | "peaking" | "steady" | "cooling" | string;
  momentum_score: number;
  velocity_delta_pct: number;
  convergence_count: number;
  signal_count: number;
  sources: string[];
  keywords: string[];
  sample_urls: string[];
  top_signal_title: string;
  top_signal_url: string;
  ai_summary: string;
  why_trending: string;
  creative_angles: string[];
  opportunity_score: number;
  predicted_lifespan: string;
  recommended_action: string;
  ai_engine_used: string;
  sparkline: number[];
  first_seen_at: string;
  updated_at: string;
}

export interface TrendSettings {
  auto_sync_enabled: boolean;
  sync_interval_mins: number;
  auto_ai_synthesize: boolean;
  auto_absorb_darwin: boolean;
  ai_engine: string;
  focus_niches: string[];
  geo: string;
  time_window_hours?: number;
  min_momentum?: number;
  min_convergence?: number;
  exclude_keywords?: string[];
  darwin_min_momentum?: number;
  darwin_max_absorb?: number;
  max_clusters?: number;
  source_weights?: Record<string, number>;
}

export interface TrendTimelineBucket {
  label: string;
  total_signals: number;
  avg_momentum: number;
  breakouts: number;
}

export interface TrendDashboardPayload {
  sources: TrendSource[];
  clusters: TrendCluster[];
  signals: TrendSignal[];
  settings: TrendSettings;
  last_sweep_at: string | null;
  is_sweeping: boolean;
  total_signals_24h: number;
  breakout_count: number;
  convergence_count: number;
  velocity_timeline: TrendTimelineBucket[];
}

// ============================================================
// DARWIN — EVOLVING CONSTELLATION KNOWLEDGE BRAIN
// ============================================================

export type DarwinNodeKind =
  | "thought"
  | "note"
  | "trend"
  | "goal"
  | "task"
  | "storyboard"
  | "capture"
  | "synthesis";

export interface DarwinNode {
  id: string;
  kind: DarwinNodeKind | "research" | string;
  source_ref: string | null;
  title: string;
  content: string;
  evolved_summary: string;
  concepts: string[];
  constellation_id: string | null;
  constellation_name: string;
  importance: number;
  luminosity: number;
  evolution_gen: number;
  access_count: number;
  pinned: boolean;
  superseded_by: string | null;
  x: number;
  y: number;
  domain: string;
  folder: string;
  tier: "core" | "research" | "inbox" | "archived" | string;
  quality_score: number;
  discarded: boolean;
  created_at: string;
  updated_at: string;
  last_accessed_at: string;
}

export interface DarwinEdge {
  id: string;
  source_id: string;
  target_id: string;
  relation_type:
    | "semantic"
    | "causal"
    | "evolves_from"
    | "amplifies"
    | "contradicts"
    | "inspired_by"
    | "wikilink"
    | "manual"
    | string;
  weight: number;
  evidence: string;
  reinforced_count: number;
  created_at: string;
  updated_at: string;
}

export interface DarwinConstellation {
  id: string;
  name: string;
  theme: string;
  color: string;
  star_count: number;
  avg_luminosity: number;
  anchor_x: number;
  anchor_y: number;
  evolution_gen: number;
  summary: string;
  updated_at: string;
}

export interface DarwinEvolutionEvent {
  id: string;
  generation: number;
  mode: "fast_rust" | "local_ai" | "cloud_ai" | string;
  engine_used: string;
  nodes_absorbed: number;
  synapses_forged: number;
  synapses_pruned: number;
  stars_refined: number;
  syntheses_born: number;
  constellations_count: number;
  summary: string;
  created_at: string;
}

export interface DarwinSettings {
  ai_engine: string;
  auto_absorb: boolean;
  auto_evolve: boolean;
}

export interface DarwinDomainSummary {
  domain: string;
  count: number;
  folders: string[];
  core_count: number;
  research_count: number;
}

export interface DarwinCleanupCandidate {
  node_id: string;
  title: string;
  kind: string;
  domain: string;
  quality_score: number;
  reason: string;
  duplicate_of_id: string | null;
  duplicate_of_title: string | null;
}

export interface DarwinCleanupReport {
  duplicates: DarwinCleanupCandidate[];
  low_signal: DarwinCleanupCandidate[];
  total_candidates: number;
}

export interface DarwinDiscardResult {
  discarded_count: number;
  permanent: boolean;
}

export interface DarwinOrganizeResult {
  organized_count: number;
  domains_count: number;
}

export interface DarwinGraphPayload {
  nodes: DarwinNode[];
  edges: DarwinEdge[];
  constellations: DarwinConstellation[];
  evolution_log: DarwinEvolutionEvent[];
  settings: DarwinSettings;
  generation: number;
  total_synapses: number;
  avg_connectivity: number;
  last_evolved_at: string | null;
  discarded_count: number;
  domains: DarwinDomainSummary[];
}

export interface DarwinAbsorbInput {
  title: string;
  content: string;
  kind?: string | null;
  concepts?: string[] | null;
  pinned?: boolean | null;
  run_ai_enrich?: boolean | null;
  ai_engine?: string | null;
  domain?: string | null;
  folder?: string | null;
  tier?: string | null;
}

export interface DarwinUpdateNodeInput {
  id: string;
  title?: string | null;
  content?: string | null;
  concepts?: string[] | null;
  pinned?: boolean | null;
  x?: number | null;
  y?: number | null;
  domain?: string | null;
  folder?: string | null;
  tier?: string | null;
  quality_score?: number | null;
  discarded?: boolean | null;
}

export interface DeepResearchRequest {
  query: string;
  depth?: "quick" | "standard" | "deep";
  ai_engine?: string | null;
  research_mode?: "auto" | "native" | "openclaw";
  openclaw_gateway_url?: string | null;
  absorb_darwin?: boolean;
  domain?: string | null;
  folder?: string | null;
}

export interface DeepResearchSource {
  title: string;
  url: string;
  provider: string;
  snippet: string;
  extracted_text: string;
  relevance_score: number;
}

export interface DeepResearchRun {
  id: string;
  query: string;
  depth: string;
  engine_used: string;
  openclaw_used: boolean;
  domain: string;
  folder: string;
  sub_queries: string[];
  sources: DeepResearchSource[];
  report_md: string;
  executive_summary: string;
  key_findings: string[];
  absorbed_node_ids: string[];
  master_node_id: string | null;
  duration_ms: number;
  created_at: string;
}

export interface OpenClawStatus {
  cli_detected: boolean;
  cli_path: string | null;
  cli_version: string | null;
  gateway_reachable: boolean;
  gateway_url: string;
  mcp_connected: boolean;
  native_engine_ready: boolean;
}

export interface DeepResearchProgressEvent {
  query: string;
  stage: string;
  percent: number;
  detail: string;
  sources_found: number;
}

export interface DarwinAskRequest {
  question: string;
  ai_engine?: string | null;
  model_override?: string | null;
  mode?: "ask" | "briefing" | "connections" | "challenge" | string | null;
  focus_node_id?: string | null;
}

export interface DarwinAskResponse {
  answer: string;
  engine_used: string;
  activated_node_ids: string[];
  activated_edge_ids: string[];
  cited_nodes: DarwinNode[];
  suggested_synthesis_title: string;
  timestamp: string;
}

// ============================================================
// DARWIN LIVE VOICE LINK (100% CPU-ONLY, 0 MB GPU VRAM)
// ============================================================

export type VoiceTtsEngine = "pocket" | "kokoro";
export type VoiceSttEngine = "auto" | "moonshine" | "parakeet" | "parakeet_v3" | "sensevoice" | "whisper";
export type VoiceNoiseSuppressionMode = "auto" | "strong" | "light" | "off";
export type VoiceTurnDetectionMode = "smart" | "fast" | "patient";
export type VoiceMode = "off" | "wake_standby" | "live" | "dictation";
export type VoiceEngineState =
  | "idle"
  | "standby"
  | "listening"
  | "transcribing"
  | "thinking"
  | "speaking";
export type VoicePersona = "butler" | "tactician" | "baritone" | "concise";

export interface CustomVoiceProfile {
  id: string;
  name: string;
  source_filename: string;
  duration_secs: number;
  created_at: string;
}

export interface VoiceConfig {
  tts_engine: VoiceTtsEngine | string;
  stt_engine: VoiceSttEngine | string;
  language?: string;
  noise_suppression?: VoiceNoiseSuppressionMode | string;
  turn_detection_mode?: VoiceTurnDetectionMode | string;
  dynamic_vocab_biasing?: boolean;
  two_pass_escalation?: boolean;
  models_dir_override?: string | null;
  voice_id: string;
  persona: VoicePersona | string;
  speed: number;
  holo_dsp: boolean;
  expressive_prosody: boolean;
  wake_word_enabled: boolean;
  wake_phrase: string;
  barge_in_enabled: boolean;
  follow_up_window_secs: number;
  auto_speak_replies: boolean;
  global_voice_hotkey: string;
  volume: number;
  input_device?: string | null;
  audio_output_profile?: "auto" | "headphones" | "speakers" | "safe" | string;
  barge_in_sensitivity?: "high" | "balanced" | "low" | string;
}

export interface VoiceInputDeviceInfo {
  name: string;
  is_default: boolean;
  sample_rate: number;
  channels: number;
}

export interface VoiceMicTestResult {
  device_name: string;
  native_sample_rate: number;
  channels: number;
  stt_engine: string;
  duration_secs: number;
  peak_dbfs: number;
  noise_floor_dbfs: number;
  snr_db: number;
  vad_segments: number;
  raw_transcript: string;
  transcript: string;
  asr_ms: number;
  diagnosis: string;
}

export interface VoiceSttTierInfo {
  id: string;
  name: string;
  tier_label: string;
  license: string;
  languages: string;
  size_mb: number;
  min_ram_gb: number;
  installed: boolean;
  recommended: boolean;
  description: string;
}

export interface VoiceEvalClipResult {
  filename: string;
  audio_secs: number;
  asr_ms: number;
  rtf: number;
  raw_transcript: string;
  transcript: string;
  vocab_repaired: boolean;
  expected: string | null;
  wer: number | null;
  exact_match: boolean | null;
}

export interface VoiceEvalReport {
  directory: string;
  stt_engine: string;
  language: string;
  noise_suppression: string;
  clip_count: number;
  scored_clip_count: number;
  overall_wer: number | null;
  exact_match_pct: number | null;
  median_asr_ms: number;
  p95_asr_ms: number;
  avg_rtf: number;
  process_ram_mb: number;
  ram_delta_mb: number;
  clips: VoiceEvalClipResult[];
}

export interface VoiceStatus {
  pack_installed: boolean;
  pocket_installed: boolean;
  jarvis_installed: boolean;
  kokoro_installed: boolean;
  parakeet_installed: boolean;
  parakeet_v3_installed?: boolean;
  moonshine_installed?: boolean;
  sensevoice_installed?: boolean;
  whisper_installed: boolean;
  smart_turn_onnx_detected?: boolean;
  active_stt_engine?: string;
  recommended_stt_engine?: string;
  recommended_reason?: string;
  resolved_models_dir?: string;
  stt_tiers?: VoiceSttTierInfo[];
  downloading: boolean;
  download_stage: string | null;
  download_percent: number;
  mode: VoiceMode | string;
  state: VoiceEngineState | string;
  muted: boolean;
  speaking: boolean;
  last_error: string | null;
  aec3_active?: boolean;
  loopback_active?: boolean;
  aec_erle_db?: number;
  aec_delay_ms?: number;
  config: VoiceConfig;
  custom_voices: CustomVoiceProfile[];
}

export interface VoiceAmplitudeEvent {
  source: "mic" | "tts" | string;
  level: number;
  state: VoiceEngineState | string;
}

export interface VoiceTranscriptEvent {
  text: string;
  mode: VoiceMode | string;
  auto_send: boolean;
}

export type NocaPolicyMode = "full" | "supervised" | "read_only";

export interface NocaConfig {
  policy_mode: NocaPolicyMode | string;
  highlight_actions: boolean;
  allow_browser_control: boolean;
  allow_social_control: boolean;
  allow_screen_control?: boolean;
  max_batch_steps: number;
}

export interface NocaAuditEntry {
  id: string;
  timestamp: string;
  source: string;
  surface: string;
  action: string;
  target_label: string;
  obs_id_before: string | null;
  obs_id_after: string | null;
  ok: boolean;
  evidence: string;
  duration_ms: number;
}

export interface NocaStatus {
  enabled: boolean;
  aborted: boolean;
  last_obs_id: string | null;
  http_endpoint: string;
  config: NocaConfig;
  recent_actions: NocaAuditEntry[];
}

// ============================================================
// MODULAR WORKFLOW RIG (LOCKABLE / DOCKABLE NODES & PRESETS)
// ============================================================

export type WorkflowNodeId =
  | "plan"
  | "notes"
  | "studio"
  | "editor"
  | "social"
  | "radar"
  | "browser";

export type WorkflowNodeStatus = "locked" | "docked" | "detached" | "headless";

export interface WorkflowNodeState {
  id: WorkflowNodeId | string;
  status: WorkflowNodeStatus | string;
  order: number;
  hidden_sections: string[];
}

export interface WorkflowConduit {
  id: string;
  from_node: string;
  to_node: string;
  label: string;
  action_hint: string;
  enabled: boolean;
}

export interface WorkflowRigPreset {
  id: string;
  name: string;
  tagline: string;
  color: string;
  icon: string;
  built_in: boolean;
  docked_nodes: string[];
  locked_nodes: string[];
  default_section: AppSection | string;
  darwin_modules: string[];
}

export interface WorkflowRigConfig {
  active_preset_id: string;
  nodes: WorkflowNodeState[];
  conduits: WorkflowConduit[];
  darwin_modules: string[];
  custom_presets: WorkflowRigPreset[];
}

// ============================================================
// AI VIDEO EDITING SPACE & REFERENCE STYLE SKILL STUDIO
// ============================================================

export interface EditorColorGrade {
  preset: string;
  exposure: number;
  contrast: number;
  highlights: number;
  shadows: number;
  whites: number;
  blacks: number;
  temperature: number;
  tint: number;
  saturation: number;
  vibrance: number;
  sharpness: number;
  vignette: number;
  grain: number;
  lift_rgb: [number, number, number];
  gamma_rgb: [number, number, number];
  gain_rgb: [number, number, number];
}

export interface EditorKeyframe {
  id: string;
  time_sec: number;
  property: "scale" | "pos_x" | "pos_y" | "rotation" | "opacity" | "volume" | "blur" | string;
  value: number;
  easing: "linear" | "ease_in" | "ease_out" | "ease_in_out" | "spring" | string;
}

export interface EditorTrackMeta {
  id: string;
  name: string;
  kind: "video" | "motion" | "text" | "audio" | string;
  muted: boolean;
  solo: boolean;
  locked: boolean;
  visible: boolean;
  volume: number;
  height_px: number;
}

export interface EditorClip {
  id: string;
  label: string;
  source_path: string;
  asset_hash?: string | null;
  preview_url?: string | null;
  thumb_url?: string | null;
  proxy_url?: string | null;
  proxy_path?: string | null;
  track: number;
  start_sec: number;
  duration_sec: number;
  in_sec: number;
  out_sec: number;
  source_duration_secs: number;
  speed: number;
  volume: number;
  opacity: number;
  zoom_scale: number;
  zoom_end_scale: number;
  pan_x: number;
  pan_y: number;
  rotation?: number;
  flip_h?: boolean;
  flip_v?: boolean;
  crop_top?: number;
  crop_bottom?: number;
  crop_left?: number;
  crop_right?: number;
  blur?: number;
  blend_mode?: string;
  fade_in_sec?: number;
  fade_out_sec?: number;
  muted?: boolean;
  locked?: boolean;
  disabled?: boolean;
  transition_in: string;
  transition_out: string;
  color_grade: string;
  color_tuning?: EditorColorGrade | null;
  keyframes?: EditorKeyframe[];
  waveform_peaks?: number[];
  transcript_segments?: TranscriptSegment[];
  notes: string;
}

export interface EditorMotionGraphic {
  id: string;
  kind: string;
  label: string;
  title: string;
  subtitle: string;
  start_sec: number;
  duration_sec: number;
  x_pct: number;
  y_pct: number;
  width_pct: number;
  height_pct: number;
  accent_color: string;
  bg_color: string;
  text_color: string;
  animation_in: string;
  animation_out: string;
  easing: string;
  params_json: string;
}

export interface EditorTextElement {
  id: string;
  text: string;
  role: string;
  start_sec: number;
  duration_sec: number;
  x_pct: number;
  y_pct: number;
  font_family: string;
  font_size: number;
  font_weight: number;
  color: string;
  highlight_color: string;
  bg_color: string;
  stroke_color: string;
  animation: string;
  emphasis_words: string[];
  uppercase: boolean;
}

export interface EditorAudioTrackItem {
  id: string;
  label: string;
  kind: string;
  source_path?: string | null;
  asset_hash?: string | null;
  sfx_preset?: string | null;
  start_sec: number;
  duration_sec: number;
  volume: number;
  fade_in_sec: number;
  fade_out_sec: number;
  duck_under_voice: boolean;
}

export interface EditorTimelineMarker {
  id: string;
  time_sec: number;
  label: string;
  color: string;
  kind: string;
}

export interface EditorTimelineData {
  aspect_ratio: string;
  fps: number;
  width: number;
  height: number;
  duration_secs: number;
  global_color_grade: string;
  color_grade?: EditorColorGrade;
  applied_skill_id?: string | null;
  applied_skill_name?: string | null;
  tracks?: EditorTrackMeta[];
  in_point_sec?: number | null;
  out_point_sec?: number | null;
  snap_enabled?: boolean;
  ripple_enabled?: boolean;
  beat_timestamps?: number[];
  clips: EditorClip[];
  motion_graphics: EditorMotionGraphic[];
  text_elements: EditorTextElement[];
  audio_items: EditorAudioTrackItem[];
  markers: EditorTimelineMarker[];
}

export interface VideoEditProject {
  id: string;
  name: string;
  description: string;
  source_analysis_id?: string | null;
  applied_skill_id?: string | null;
  last_render_path?: string | null;
  timeline: EditorTimelineData;
  created_at: string;
  updated_at: string;
}

export interface StylePacingProfile {
  avg_shot_secs: number;
  median_shot_secs: number;
  cuts_per_min: number;
  hook_window_secs: number;
  hook_cuts: number;
  rhythm_curve: string;
  j_cut_offset_secs: number;
  zoom_pulse_interval_secs: number;
  pattern_interrupt_secs: number;
  shot_durations_sample: number[];
}

export interface StyleBeatTemplate {
  phase: string;
  start_pct: number;
  end_pct: number;
  purpose: string;
  visual_cue: string;
  audio_cue: string;
}

export interface StyleStorytellingBlueprint {
  hook_archetype: string;
  narrative_structure: string;
  beat_sequence: StyleBeatTemplate[];
  tension_release_cadence: string;
  cta_timing_pct: number;
  retention_techniques: string[];
}

export interface StyleVisualDna {
  palette_hex: string[];
  color_grade_preset: string;
  contrast_profile: string;
  saturation_profile: string;
  lighting_mood: string;
  framing_style: string;
  primary_transition: string;
  secondary_transition: string;
  camera_motion_pattern: string;
}

export interface StyleTypographyMotionSpec {
  caption_style: string;
  caption_position_y_pct: number;
  font_family: string;
  font_weight: number;
  uppercase: boolean;
  primary_text_color: string;
  highlight_color: string;
  text_animation: string;
  motion_density: string;
  motion_templates: string[];
  emphasis_rule: string;
}

export interface StyleAudioMixSpec {
  target_lufs: number;
  speech_wpm: number;
  music_energy: string;
  music_duck_db: number;
  sfx_cadence: string;
  preferred_sfx: string[];
}

export interface VideoStyleSkill {
  id: string;
  name: string;
  summary: string;
  category: string;
  reference_asset_hash?: string | null;
  reference_filename: string;
  reference_preview_url?: string | null;
  reference_thumb_url?: string | null;
  reference_duration_secs: number;
  reference_aspect_ratio: string;
  pacing_profile: StylePacingProfile;
  storytelling_blueprint: StyleStorytellingBlueprint;
  visual_dna: StyleVisualDna;
  typography_motion_spec: StyleTypographyMotionSpec;
  audio_mix_spec: StyleAudioMixSpec;
  ai_execution_rules: string[];
  skill_markdown: string;
  engine_used: string;
  created_at: string;
  updated_at: string;
}

export interface EditorRenderResult {
  project_id: string;
  output_path: string;
  duration_secs: number;
  file_size_bytes: number;
  ffmpeg_command_summary: string;
  encoder_used?: string;
  rendered_at: string;
}

export interface EditorAiPromptResult {
  project: VideoEditProject;
  summary: string;
  assistant_reply?: string;
  applied_notes?: string[];
  operations_applied: number;
  engine_used: string;
}

export interface EditorHardwareInfo {
  ffmpeg_available: boolean;
  ffprobe_available: boolean;
  hw_encoder: string;
  hw_encoder_label: string;
  available_encoders: string[];
  active_ai_engine: string;
  active_ai_model: string;
  local_llm_ready: boolean;
  cloud_provider_ready?: string | null;
}

export interface EditorRenderOptions {
  output_path?: string | null;
  preset?: "youtube_1080p" | "youtube_4k" | "tiktok_9_16_60" | "fast_draft_720p" | "master_high" | string;
  fps?: number;
  use_hw_accel?: boolean;
  normalize_lufs?: boolean;
  in_sec?: number | null;
  out_sec?: number | null;
}

export interface EditorMagicResult {
  project: VideoEditProject;
  action: string;
  summary: string;
  items_affected: number;
}

export interface BrollVideoItem {
  id: string;
  title: string;
  source: string;
  preview_url: string;
  download_url: string;
  thumbnail_url?: string | null;
  page_url?: string | null;
  duration_secs?: number | null;
  width?: number | null;
  height?: number | null;
  orientation: string;
  license: string;
  author: string;
  tags: string[];
}

export interface BrollSearchResponse {
  query: string;
  items: BrollVideoItem[];
  sources_queried: string[];
  source_counts: Record<string, number>;
  elapsed_ms: number;
  has_pexels_key: boolean;
  has_pixabay_key: boolean;
}

export interface BrollImportResult {
  title: string;
  asset_hash: string;
  vault_path: string;
  downloads_path?: string | null;
  preview_url: string;
  project?: VideoEditProject | null;
  clip_id?: string | null;
}

export interface BrollSuggestionSlot {
  time_sec: number;
  duration_sec: number;
  context_line: string;
  search_query: string;
  reason: string;
}

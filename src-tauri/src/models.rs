use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subtask {
    pub id: String,
    pub task_id: String,
    pub title: String,
    pub is_done: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub notes_md: String,
    pub status: String,
    pub horizon: String,
    pub priority: i64,
    pub due_date: Option<String>,
    pub scheduled_date: Option<String>,
    pub time_block_start: Option<String>,
    pub time_block_end: Option<String>,
    pub effort_mins: Option<i64>,
    pub actual_mins: i64,
    pub recurrence_rule: Option<String>,
    pub goal_id: Option<String>,
    pub social_account_id: Option<String>,
    pub sort_order: i64,
    pub completed_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub subtasks: Vec<Subtask>,
    pub tags: Vec<Tag>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTaskInput {
    pub title: String,
    pub notes_md: Option<String>,
    pub status: Option<String>,
    pub horizon: Option<String>,
    pub priority: Option<i64>,
    pub due_date: Option<String>,
    pub scheduled_date: Option<String>,
    pub time_block_start: Option<String>,
    pub time_block_end: Option<String>,
    pub effort_mins: Option<i64>,
    pub recurrence_rule: Option<String>,
    pub goal_id: Option<String>,
    pub social_account_id: Option<String>,
    pub tag_names: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateTaskInput {
    pub id: String,
    pub title: Option<String>,
    pub notes_md: Option<String>,
    pub status: Option<String>,
    pub horizon: Option<String>,
    pub priority: Option<i64>,
    pub due_date: Option<Option<String>>,
    pub scheduled_date: Option<Option<String>>,
    pub time_block_start: Option<Option<String>>,
    pub time_block_end: Option<Option<String>>,
    pub effort_mins: Option<Option<i64>>,
    pub actual_mins: Option<i64>,
    pub recurrence_rule: Option<Option<String>>,
    pub goal_id: Option<Option<String>>,
    pub social_account_id: Option<Option<String>>,
    pub sort_order: Option<i64>,
    pub tag_names: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedQuickCapture {
    pub title: String,
    pub priority: i64,
    pub due_date: Option<String>,
    pub scheduled_date: Option<String>,
    pub time_block_start: Option<String>,
    pub time_block_end: Option<String>,
    pub effort_mins: Option<i64>,
    pub recurrence_rule: Option<String>,
    pub horizon: String,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub title: String,
    pub description: String,
    pub horizon: String,
    pub period_label: String,
    pub color: String,
    pub target_value: f64,
    pub current_value: f64,
    pub unit: String,
    pub status: String,
    pub linked_task_count: i64,
    pub completed_task_count: i64,
    pub progress_pct: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateGoalInput {
    pub title: String,
    pub description: Option<String>,
    pub horizon: String,
    pub period_label: String,
    pub color: Option<String>,
    pub target_value: Option<f64>,
    pub current_value: Option<f64>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateGoalInput {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub horizon: Option<String>,
    pub period_label: Option<String>,
    pub color: Option<String>,
    pub target_value: Option<f64>,
    pub current_value: Option<f64>,
    pub unit: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Habit {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub color: String,
    pub frequency: String,
    pub target_per_week: i64,
    pub current_streak: i64,
    pub best_streak: i64,
    pub completed_today: bool,
    pub recent_dates: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateHabitInput {
    pub title: String,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub frequency: Option<String>,
    pub target_per_week: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content_md: String,
    pub task_id: Option<String>,
    pub social_account_id: Option<String>,
    pub pinned: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateNoteInput {
    pub title: String,
    pub content_md: Option<String>,
    pub task_id: Option<String>,
    pub social_account_id: Option<String>,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateNoteInput {
    pub id: String,
    pub title: Option<String>,
    pub content_md: Option<String>,
    pub task_id: Option<Option<String>>,
    pub social_account_id: Option<Option<String>>,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusSession {
    pub id: String,
    pub task_id: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_mins: i64,
    pub mode: String,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorizonStat {
    pub horizon: String,
    pub total: i64,
    pub completed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyVelocityPoint {
    pub date: String,
    pub completed: i64,
    pub focus_mins: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagBreakdownPoint {
    pub tag: String,
    pub color: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeatmapPoint {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyticsSummary {
    pub completed_today: i64,
    pub completed_this_week: i64,
    pub completed_this_month: i64,
    pub overdue_count: i64,
    pub focus_mins_today: i64,
    pub focus_mins_week: i64,
    pub completion_by_horizon: Vec<HorizonStat>,
    pub daily_velocity: Vec<DailyVelocityPoint>,
    pub tag_breakdown: Vec<TagBreakdownPoint>,
    pub habit_heatmap: Vec<HeatmapPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialAccount {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub account_label: String,
    pub url: String,
    pub current_url: String,
    pub icon: String,
    pub color: String,
    pub profile_dir_key: String,
    pub is_pinned: bool,
    pub auto_sleep_mins: i64,
    pub muted: bool,
    pub feed_blocker: bool,
    pub zoom_level: f64,
    pub user_agent_mode: String, // "desktop" | "mobile"
    pub sort_order: i64,
    pub runtime_state: String,
    pub last_active_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateSocialAccountInput {
    pub name: String,
    pub platform: String,
    pub account_label: Option<String>,
    pub url: String,
    pub icon: String,
    pub color: String,
    pub auto_sleep_mins: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateSocialAccountInput {
    pub id: String,
    pub name: Option<String>,
    pub account_label: Option<String>,
    pub url: Option<String>,
    pub color: Option<String>,
    pub auto_sleep_mins: Option<i64>,
    pub is_pinned: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SocialBounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub transport: String,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub url: Option<String>,
    pub headers: HashMap<String, String>,
    pub enabled: bool,
    pub auto_restart: bool,
    pub preset_key: Option<String>,
    pub status: String,
    pub last_error: Option<String>,
    pub tool_count: usize,
    pub resource_count: usize,
    pub prompt_count: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertMcpServerInput {
    pub id: Option<String>,
    pub name: String,
    pub transport: String,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub env: Option<HashMap<String, String>>,
    pub url: Option<String>,
    pub headers: Option<HashMap<String, String>>,
    pub enabled: Option<bool>,
    pub auto_restart: Option<bool>,
    pub preset_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInfo {
    pub server_id: String,
    pub server_name: String,
    pub name: String,
    pub description: Option<String>,
    pub input_schema: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpResourceInfo {
    pub server_id: String,
    pub server_name: String,
    pub uri: String,
    pub name: String,
    pub description: Option<String>,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpPromptArgument {
    pub name: String,
    pub description: Option<String>,
    pub required: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpPromptInfo {
    pub server_id: String,
    pub server_name: String,
    pub name: String,
    pub description: Option<String>,
    pub arguments: Vec<McpPromptArgument>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpLogEntry {
    pub id: String,
    pub timestamp: String,
    pub server_id: String,
    pub server_name: String,
    pub direction: String,
    pub method: String,
    pub payload: serde_json::Value,
    pub duration_ms: Option<u64>,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltInMcpStatus {
    pub running: bool,
    pub port: u16,
    pub http_endpoint: String,
    pub executable_path: String,
    pub exposed_tools: usize,
    pub requests_served: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemMetrics {
    pub app_ram_mb: f64,
    pub webview_ram_mb: f64,
    pub total_ram_mb: f64,
    pub cpu_percent: f32,
    pub active_webviews: usize,
    pub sleeping_webviews: usize,
    pub connected_mcp_servers: usize,
    pub uptime_secs: u64,
}

fn default_performance_mode() -> String {
    "full_potential".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub theme: String,
    pub accent: String,
    pub motion_intensity: String, // "hyper" | "snappy" | "reduced"
    #[serde(default = "default_performance_mode")]
    pub performance_mode: String, // "full_potential" | "balanced" | "eco"
    pub global_hotkey: String,
    pub default_sleep_mins: i64,
    pub focus_shield_auto: bool,
    pub focus_sound_enabled: bool,
    pub minimize_to_tray: bool,
    pub reminder_notifications: bool,
    pub auto_backup_hours: i64,
    pub mcp_server_port: u16,
    pub mcp_server_enabled: bool,
    pub ai_provider: String,
    pub ai_model: String,
    pub ai_endpoint: String,
    pub has_api_key: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateSettingsInput {
    pub theme: Option<String>,
    pub accent: Option<String>,
    pub motion_intensity: Option<String>,
    pub performance_mode: Option<String>,
    pub global_hotkey: Option<String>,
    pub default_sleep_mins: Option<i64>,
    pub focus_shield_auto: Option<bool>,
    pub focus_sound_enabled: Option<bool>,
    pub minimize_to_tray: Option<bool>,
    pub reminder_notifications: Option<bool>,
    pub auto_backup_hours: Option<i64>,
    pub mcp_server_port: Option<u16>,
    pub mcp_server_enabled: Option<bool>,
    pub ai_provider: Option<String>,
    pub ai_model: Option<String>,
    pub ai_endpoint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSearchResult {
    pub tasks: Vec<Task>,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiToolCallTrace {
    pub server_name: String,
    pub tool_name: String,
    pub arguments: serde_json::Value,
    pub result: serde_json::Value,
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiChatMessage {
    pub role: String,
    pub content: String,
    pub tool_calls: Option<Vec<AiToolCallTrace>>,
    pub timestamp: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AiChatRequest {
    pub messages: Vec<AiChatMessage>,
    pub enable_mcp_tools: bool,
    #[serde(default)]
    pub fast_mode: Option<bool>,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub provider_override: Option<String>,
    #[serde(default)]
    pub model_override: Option<String>,
    #[serde(default)]
    pub voice_mode: Option<bool>,
}

// ============================================================
// STORYBOARD, ASSET VAULT, CLIPBOARD, PRESETS, DRAFTS, MACROS
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetRecord {
    pub hash: String,
    pub file_name: String,
    pub mime_type: String,
    pub media_kind: String, // "image" | "video" | "audio" | "file"
    pub size_bytes: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub duration_secs: Option<f64>,
    pub file_path: String,
    pub thumb_path: Option<String>,
    pub media_url: String,
    pub thumb_url: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Storyboard {
    pub id: String,
    pub name: String,
    pub description: String,
    pub aspect_ratio: String, // "9:16" | "16:9" | "1:1"
    pub card_count: i64,
    pub total_duration_secs: f64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryboardCard {
    pub id: String,
    pub board_id: String,
    pub card_type: String, // "image" | "video" | "audio" | "palette" | "web" | "script" | "note"
    pub title: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z_index: i64,
    pub asset_hash: Option<String>,
    pub media_url: Option<String>,
    pub thumb_url: Option<String>,
    pub data_json: serde_json::Value,
    pub annotations_json: serde_json::Value,
    pub duration_secs: f64,
    pub seq_order: i64,
    pub linked_task_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateStoryboardCardInput {
    pub board_id: String,
    pub card_type: String,
    pub title: String,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub asset_hash: Option<String>,
    pub data_json: Option<serde_json::Value>,
    pub annotations_json: Option<serde_json::Value>,
    pub duration_secs: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateStoryboardCardInput {
    pub id: String,
    pub title: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub z_index: Option<i64>,
    pub data_json: Option<serde_json::Value>,
    pub annotations_json: Option<serde_json::Value>,
    pub duration_secs: Option<f64>,
    pub seq_order: Option<i64>,
    pub linked_task_id: Option<Option<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoryboardEdge {
    pub id: String,
    pub board_id: String,
    pub from_card_id: String,
    pub to_card_id: String,
    pub from_anchor: String, // "top" | "right" | "bottom" | "left" | "auto"
    pub to_anchor: String,   // "top" | "right" | "bottom" | "left" | "auto"
    pub label: String,
    pub color: String,
    pub style: String, // "animated" | "solid" | "dashed"
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateStoryboardEdgeInput {
    pub board_id: String,
    pub from_card_id: String,
    pub to_card_id: String,
    pub from_anchor: Option<String>,
    pub to_anchor: Option<String>,
    pub label: Option<String>,
    pub color: Option<String>,
    pub style: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateStoryboardEdgeInput {
    pub id: String,
    pub from_card_id: Option<String>,
    pub to_card_id: Option<String>,
    pub from_anchor: Option<String>,
    pub to_anchor: Option<String>,
    pub label: Option<String>,
    pub color: Option<String>,
    pub style: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub kind: String, // "text" | "link" | "hex" | "image"
    pub content: String,
    pub asset_hash: Option<String>,
    pub media_url: Option<String>,
    pub thumb_url: Option<String>,
    pub pinned: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePreset {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color: String,
    pub description: String,
    pub target_section: String,
    pub social_account_id: Option<String>,
    pub split_view_mode: String, // "none" | "tasks" | "notes" | "drafts"
    pub storyboard_id: Option<String>,
    pub focus_shield: bool,
    pub task_filter: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertWorkspacePresetInput {
    pub id: Option<String>,
    pub name: String,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub description: Option<String>,
    pub target_section: String,
    pub social_account_id: Option<String>,
    pub split_view_mode: Option<String>,
    pub storyboard_id: Option<String>,
    pub focus_shield: Option<bool>,
    pub task_filter: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentDraft {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub social_account_id: Option<String>,
    pub hook: String,
    pub caption: String,
    pub hashtags: Vec<String>,
    pub checklist: Vec<DraftChecklistItem>,
    pub status: String, // "idea" | "drafting" | "ready" | "posted"
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftChecklistItem {
    pub id: String,
    pub label: String,
    pub done: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertContentDraftInput {
    pub id: Option<String>,
    pub title: String,
    pub platform: Option<String>,
    pub social_account_id: Option<String>,
    pub hook: Option<String>,
    pub caption: Option<String>,
    pub hashtags: Option<Vec<String>>,
    pub checklist: Option<Vec<DraftChecklistItem>>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpMacroStep {
    pub server_id: String, // "pulse-builtin" or external server id
    pub tool_name: String,
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpMacro {
    pub id: String,
    pub name: String,
    pub description: String,
    pub hotkey: Option<String>,
    pub schedule_hhmm: Option<String>,
    pub steps: Vec<McpMacroStep>,
    pub last_run_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertMcpMacroInput {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub hotkey: Option<String>,
    pub schedule_hhmm: Option<String>,
    pub steps: Vec<McpMacroStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpMacroRunResult {
    pub macro_id: String,
    pub macro_name: String,
    pub outputs: Vec<AiToolCallTrace>,
    pub ran_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub file_name: String,
    pub file_path: String,
    pub size_bytes: u64,
    pub created_at: String,
}

// ============================================================
// LOCAL GPU LLM ENGINE (8GB VRAM OPTIMIZED)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuHardwareInfo {
    pub gpu_name: String,
    pub vendor: String, // "nvidia" | "amd" | "cpu"
    pub vram_total_mb: u64,
    pub vram_used_mb: u64,
    pub vram_free_mb: u64,
    pub temperature_c: Option<u32>,
    pub gpu_util_pct: Option<u32>,
    pub cuda_version: Option<String>,
    pub cpu_threads: u32,
    pub recommended_backend: String, // "cuda13" | "cuda12" | "vulkan"
}

fn default_speculative_mode() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmConfig {
    pub backend: String,        // "cuda13" | "cuda12" | "vulkan"
    pub ctx_size: u32,          // 4096 | 8192 | 16384 | 32768
    pub gpu_layers: i32,        // -1 = smart auto for detected GPU VRAM, 0..99 explicit
    pub kv_cache_quant: String, // "q8_0" | "q4_0" | "f16"
    pub flash_attn: bool,
    pub threads: u32,
    pub temperature: f32,
    pub max_tokens: u32,
    pub fast_mode: bool,        // true = Tier-0 direct instant output; false = Smart 3-Tier dynamic reasoning
    pub inject_live_tasks: bool,
    #[serde(default = "default_speculative_mode")]
    pub speculative_mode: String, // "auto" | "dflash" | "ngram" | "off"
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateLocalLlmConfigInput {
    pub backend: Option<String>,
    pub ctx_size: Option<u32>,
    pub gpu_layers: Option<i32>,
    pub kv_cache_quant: Option<String>,
    pub flash_attn: Option<bool>,
    pub threads: Option<u32>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
    pub fast_mode: Option<bool>,
    pub inject_live_tasks: Option<bool>,
    pub speculative_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmRuntimeBenchmark {
    pub model_id: String,
    pub model_name: String,
    pub backend: String,
    pub spec_accelerator: Option<String>,
    pub vram_used_mb: u64,
    pub vram_free_mb: u64,
    pub vram_total_mb: u64,
    pub cold_ttft_ms: u64,
    pub warm_kv_ttft_ms: u64,
    pub kv_cached_tokens: usize,
    pub decode_tok_per_sec: f64,
    pub retrieval_ms: f64,
    pub recommendation: String,
    pub benchmarked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmModel {
    pub id: String,
    pub name: String,
    pub repo_id: String,
    pub file_name: String,
    pub download_url: String,
    pub quant: String,
    pub params_label: String,
    pub size_bytes: u64,
    pub vram_est_gb: f64,
    pub description: String,
    pub is_default: bool,
    pub supports_thinking: bool,
    pub downloaded: bool,
    pub local_path: Option<String>,
    pub partial_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmDownloadProgress {
    pub id: String,
    pub name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f64,
    pub speed_mbps: f64,
    pub eta_secs: u64,
    pub status: String, // "downloading" | "extracting" | "done" | "cancelled" | "error"
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmStatus {
    pub state: String, // "stopped" | "starting" | "ready" | "error"
    pub engine_installed: bool,
    pub installed_backends: Vec<String>,
    pub active_model_id: Option<String>,
    pub active_model_name: Option<String>,
    pub active_backend: Option<String>,
    pub port: u16,
    pub endpoint: String,
    pub ctx_size: u32,
    pub gpu_layers_used: i32,
    pub uptime_secs: u64,
    pub last_error: Option<String>,
    pub hardware: GpuHardwareInfo,
    pub config: LocalLlmConfig,
    pub active_downloads: Vec<LocalLlmDownloadProgress>,
    #[serde(default)]
    pub vision_enabled: bool,
    #[serde(default)]
    pub vision_projector: Option<String>,
    #[serde(default)]
    pub spec_accelerator: Option<String>,
}

/// Real-time combined PC Hardware + GPU + Local AI Neural Engine telemetry snapshot
/// powering Pulse's Live AI & PC Mini-Dashboard Cockpit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiPcTelemetrySnapshot {
    // PC System Hardware
    pub sys_cpu_pct: f32,
    pub sys_ram_used_gb: f64,
    pub sys_ram_total_gb: f64,
    pub sys_ram_pct: f32,
    pub pulse_ram_mb: f64,
    pub webview_ram_mb: f64,
    pub llama_ram_mb: f64,
    pub llama_cpu_pct: f32,
    pub llama_pid: Option<u32>,
    // NVIDIA / GPU Live Hardware
    pub gpu_name: String,
    pub vendor: String,
    pub gpu_util_pct: u32,
    pub gpu_mem_ctrl_pct: u32,
    pub vram_used_mb: u64,
    pub vram_free_mb: u64,
    pub vram_total_mb: u64,
    pub temperature_c: Option<u32>,
    pub power_draw_w: Option<f32>,
    pub power_limit_w: Option<f32>,
    pub gpu_clock_mhz: Option<u32>,
    pub cuda_version: Option<String>,
    // Local AI Neural Engine Live Pipeline
    pub engine_state: String,
    pub active_model_name: Option<String>,
    pub active_backend: Option<String>,
    pub gpu_layers_used: i32,
    pub phase: String, // "idle" | "assembling_context" | "prefilling_kv" | "generating" | "running_tool" | "enforcing_action" | "recovering"
    pub phase_detail: String,
    pub active_tool: Option<String>,
    pub round: u8,
    pub max_rounds: u8,
    pub tok_per_sec: f64,
    pub peak_tok_per_sec: f64,
    pub ttft_ms: u64,
    pub generated_tokens: u64,
    pub prompt_tokens: usize,
    pub ctx_size: usize,
    pub elapsed_ms: u64,
    pub last_chunk_age_ms: u64,
    pub stall_warning: bool,
    pub stalls_recovered: u32,
    pub tools_executed: u32,
    pub slot_processing: Option<bool>,
    #[serde(default)]
    pub kv_cached_tokens: usize,
    #[serde(default)]
    pub retrieval_ms: f64,
    #[serde(default)]
    pub reasoning_tier: String,
    #[serde(default)]
    pub cache_hit: bool,
    #[serde(default)]
    pub fast_path: Option<String>,
    #[serde(default)]
    pub spec_accelerator: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HfModelSearchHit {
    pub repo_id: String,
    pub downloads: u64,
    pub likes: u64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HfRepoGgufFile {
    pub repo_id: String,
    pub file_name: String,
    pub quant: String,
    pub size_bytes: u64,
    pub vram_fit: String, // "ideal_8gb" | "tight_8gb" | "hybrid_offload" | "unknown"
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiChatSession {
    pub id: String,
    pub title: String,
    pub messages: Vec<AiChatMessage>,
    pub created_at: String,
    pub updated_at: String,
}

// ============================================================
// NATIVE RUST AUTOMATIONS ENGINE (WORKFLOWS, TRIGGERS & RUNS)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationNode {
    pub id: String,
    pub node_type: String,
    pub label: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub config: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationEdge {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub condition_branch: Option<String>, // None | "true" | "false"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub color: String,
    pub enabled: bool,
    #[serde(default)]
    pub strict_local: bool,
    pub builder_mode: String, // "linear" | "graph"
    pub trigger: Value,
    pub nodes: Vec<AutomationNode>,
    pub edges: Vec<AutomationEdge>,
    pub scoped_mcp_tools: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
    pub last_run_at: Option<String>,
    pub run_count: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertAutomationInput {
    pub id: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub icon: Option<String>,
    pub color: Option<String>,
    pub enabled: Option<bool>,
    pub strict_local: Option<bool>,
    pub builder_mode: Option<String>,
    pub trigger: Value,
    pub nodes: Vec<AutomationNode>,
    pub edges: Vec<AutomationEdge>,
    pub scoped_mcp_tools: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationStepLog {
    pub node_id: String,
    pub node_type: String,
    pub label: String,
    #[serde(default = "default_step_lane")]
    pub lane: String, // "native_local" | "local_gpu" | "external_cloud"
    pub status: String, // "success" | "failed" | "skipped" | "waiting_approval" | "dry_run"
    pub duration_ms: i64,
    pub resolved_input: Value,
    pub output: Value,
    pub error: Option<String>,
}

fn default_step_lane() -> String {
    "native_local".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationRun {
    pub id: String,
    pub automation_id: String,
    pub status: String, // "running" | "waiting_approval" | "success" | "failed" | "dry_run"
    pub trigger_payload: Value,
    pub steps_log: Vec<AutomationStepLog>,
    pub duration_ms: i64,
    pub error_message: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomationEngineStatus {
    pub total_automations: usize,
    pub enabled_automations: usize,
    pub active_runs: usize,
    pub waiting_approvals: usize,
    pub watched_folders: usize,
    pub webhook_base_url: String,
    pub native_lane_active: usize,
    pub gpu_lane_busy: bool,
    pub gpu_lane_queued: usize,
    pub external_lane_active: usize,
    pub gpu_vram_free_mb: u64,
    pub gpu_vram_total_mb: u64,
    pub gpu_idle_unload_mins: u32,
}

// ============================================================
// PHASE 1: COGNITIVE CORE (3-LAYER BRAIN, SEMANTIC MEMORY & MCP PARITY)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub id: String,
    pub timestamp: String,
    pub time_hhmm: String,
    pub event_type: String,
    pub summary: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticMemoryHit {
    pub id: String,
    pub kind: String, // "note" | "clipboard" | "draft" | "storyboard_card" | "automation" | "mcp_tool" | "task"
    pub ref_id: String,
    pub title: String,
    pub snippet: String,
    pub score: f64,
    pub metadata: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiContextSnapshot {
    pub active_section: String,
    pub active_storyboard_id: Option<String>,
    pub active_storyboard_name: Option<String>,
    pub active_automation_id: Option<String>,
    pub active_social_id: Option<String>,
    pub focus_timer_running: bool,
    pub focus_timer_mode: Option<String>,
    pub focus_timer_remaining_secs: i64,
    pub focus_task_title: Option<String>,
}

impl Default for UiContextSnapshot {
    fn default() -> Self {
        Self {
            active_section: "today".to_string(),
            active_storyboard_id: None,
            active_storyboard_name: None,
            active_automation_id: None,
            active_social_id: None,
            focus_timer_running: false,
            focus_timer_mode: None,
            focus_timer_remaining_secs: 0,
            focus_task_title: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpElicitationRequest {
    pub request_id: String,
    pub server_id: String,
    pub server_name: String,
    pub mode: String, // "form" | "url"
    pub message: String,
    pub requested_schema: Option<Value>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainStatus {
    pub vec_extension_active: bool,
    pub indexed_memories: usize,
    pub recent_events_count: usize,
    pub manifesto_est_tokens: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionLedgerEntry {
    pub id: String,
    pub actor: String,         // "local_ai" | "mcp_server" | "automation" | "user"
    pub tool_name: String,
    pub module: String,        // "tasks" | "storyboard" | "drafts" | "notes" | "goals" | "automations" | "clipboard" | "workspace"
    pub action: String,        // "create" | "update" | "delete" | "run" | "navigate"
    pub entity_id: Option<String>,
    pub entity_title: String,
    pub location_hint: String, // e.g. "Storyboard > Pulse 2.0 Launch Reel > Card #2"
    pub summary: String,
    pub created_at: String,
}

// ============================================================
// STUDIO VIDEO INTELLIGENCE & MULTI-PLATFORM SOCIAL SYNTHESIS
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoKeyframe {
    pub timestamp_secs: f64,
    pub label: String,
    pub asset_hash: String,
    pub media_url: String,
    pub thumb_url: Option<String>,
    pub scene_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoAudioTelemetry {
    pub has_audio: bool,
    pub mean_volume_db: Option<f64>,
    pub max_volume_db: Option<f64>,
    pub hook_energy: String, // "punchy" | "balanced" | "soft" | "silent"
    pub silence_gaps: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoStoryboardBeat {
    pub beat_index: usize,
    pub timecode: String,
    pub duration_secs: f64,
    pub title: String,
    pub shot_type: String,
    pub camera_move: String,
    pub visual_direction: String,
    pub dialogue_vo: String,
    pub keyframe_hash: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocialPostVariant {
    pub platform: String, // "tiktok" | "instagram" | "youtube" | "x" | "linkedin" | "threads"
    #[serde(default = "default_true_bool")]
    pub enabled: bool,
    pub hook: String,
    pub caption: String,
    #[serde(default)]
    pub hashtags: Vec<String>,
    #[serde(default)]
    pub cta: String,
    #[serde(default)]
    pub best_time: String,
    #[serde(default)]
    pub tone_note: String,
}

fn default_true_bool() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub start_secs: f64,
    pub end_secs: f64,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoEngineStatus {
    pub ffmpeg_available: bool,
    pub whisper_installed: bool,
    pub whisper_model_installed: bool,
    pub vision_model_ready: bool,
    pub vision_model_name: Option<String>,
    pub available_vision_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoAnalysisResult {
    pub id: String,
    pub asset_hash: String,
    pub board_id: Option<String>,
    pub card_id: Option<String>,
    pub file_name: String,
    pub file_path: String,
    pub duration_secs: f64,
    pub width: i64,
    pub height: i64,
    pub aspect_ratio: String,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: Option<String>,
    pub bitrate_kbps: i64,
    pub audio: VideoAudioTelemetry,
    pub palette_hex: Vec<String>,
    pub keyframes: Vec<VideoKeyframe>,
    pub ai_summary: String,
    pub creative_angle: String,
    pub hook_score: i64,
    pub pacing_verdict: String,
    pub viral_hooks: Vec<String>,
    pub recommended_cuts: Vec<String>,
    pub storyboard_beats: Vec<VideoStoryboardBeat>,
    pub platform_posts: Vec<SocialPostVariant>,
    pub vision_mode: String,
    #[serde(default)]
    pub transcript: String,
    #[serde(default)]
    pub transcript_segments: Vec<TranscriptSegment>,
    #[serde(default)]
    pub visual_description: String,
    #[serde(default)]
    pub genre_vibe: String,
    #[serde(default)]
    pub contact_sheet_url: Option<String>,
    #[serde(default)]
    pub scene_cut_timestamps: Vec<f64>,
    #[serde(default)]
    pub needs_vision_rerun: bool,
    pub created_at: String,
}

// ============================================================
// SIGNED AUTO-UPDATER (Ed25519 / tauri-plugin-updater)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub available: bool,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub pub_date: Option<String>,
    pub checked_at: String,
    /// "up_to_date" | "available" | "offline" | "error"
    pub status: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateProgressEvent {
    /// "checking" | "downloading" | "installing" | "restarting" | "error"
    pub phase: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f64,
    pub detail: String,
}

// ============================================================
// PULSE BROWSER (NATIVE RUST WEBVIEW2 + AD-BLOCK + ANALYTICS SCRAPER)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserTab {
    pub id: String,
    pub title: String,
    pub url: String,
    pub pinned: bool,
    pub muted: bool,
    pub zoom_level: f64,
    pub user_agent_mode: String, // "desktop" | "mobile"
    pub reader_mode: bool,
    pub force_dark: bool,
    pub loading: bool,
    pub is_active: bool,
    pub runtime_state: String, // "newtab" | "active" | "background" | "sleeping"
    pub blocked_count: u64,
    pub blocked_hosts: Vec<String>,
    pub last_active_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    pub tab_layout: String, // "top" | "sidebar"
    pub search_engine: String, // "google" | "duckduckgo" | "brave" | "perplexity" | "bing" | "youtube" | "github" | "reddit" | "custom"
    pub custom_search_url: String,
    pub adblock_level: String, // "off" | "standard" | "aggressive"
    pub allowlisted_domains: Vec<String>,
    pub custom_block_domains: Vec<String>,
    pub auto_sleep_mins: i64, // 0 = never sleep
    pub force_dark: bool,
    pub show_bookmarks_bar: bool,
    pub compact_chrome: bool,
    pub homepage_url: String,
    pub custom_css_by_domain: std::collections::HashMap<String, String>,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            tab_layout: "top".to_string(),
            search_engine: "google".to_string(),
            custom_search_url: "https://www.google.com/search?q=%s".to_string(),
            adblock_level: "standard".to_string(),
            allowlisted_domains: Vec::new(),
            custom_block_domains: Vec::new(),
            auto_sleep_mins: 20,
            force_dark: false,
            show_bookmarks_bar: true,
            compact_chrome: false,
            homepage_url: "pulse://newtab".to_string(),
            custom_css_by_domain: std::collections::HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdBlockStats {
    pub level: String,
    pub total_blocked: u64,
    pub tab_blocked: u64,
    pub recent_hosts: Vec<String>,
    pub rules_count: usize,
    pub est_mb_saved: f64,
    pub allowlisted_domains: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserBookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub folder: String,
    pub favicon_color: String,
    pub is_speed_dial: bool,
    pub sort_order: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertBookmarkInput {
    pub id: Option<String>,
    pub title: String,
    pub url: String,
    pub folder: Option<String>,
    pub favicon_color: Option<String>,
    pub is_speed_dial: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserHistoryEntry {
    pub id: String,
    pub url: String,
    pub title: String,
    pub visit_count: i64,
    pub last_visited_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeRecipe {
    pub id: String,
    pub name: String,
    pub domain_pattern: String,
    pub selector: String,
    pub extract_mode: String,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertScrapeRecipeInput {
    pub id: Option<String>,
    pub name: String,
    pub domain_pattern: Option<String>,
    pub selector: String,
    pub extract_mode: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScrapeSnapshot {
    pub id: String,
    pub url: String,
    pub domain: String,
    pub title: String,
    pub recipe_name: String,
    pub word_count: i64,
    pub links_count: i64,
    pub images_count: i64,
    pub tables_count: i64,
    pub items_count: i64,
    pub summary_json: String,
    pub payload_json: String,
    pub diff_json: String,
    pub created_at: String,
}

// ============================================================
// AUTONOMOUS TREND INTELLIGENCE ENGINE
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendSource {
    pub id: String,
    pub name: String,
    /// "google_trends_rss" | "hackernews_api" | "reddit_json" | "github_trending" | "rss_atom" | "devto_api" | "web_scrape"
    pub source_type: String,
    /// "ai_tech" | "viral_creator" | "business" | "dev_oss" | "news" | "custom"
    pub category: String,
    /// URL, subreddit name, search query, or geo code (e.g. "US")
    pub target: String,
    pub keywords_filter: String,
    pub enabled: bool,
    pub color: String,
    pub last_fetched_at: Option<String>,
    pub last_error: Option<String>,
    pub signal_count: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpsertTrendSourceInput {
    pub id: Option<String>,
    pub name: String,
    pub source_type: String,
    pub category: Option<String>,
    pub target: String,
    pub keywords_filter: Option<String>,
    pub enabled: Option<bool>,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendSignal {
    pub id: String,
    pub source_id: String,
    pub source_name: String,
    pub source_type: String,
    pub category: String,
    pub title: String,
    pub url: String,
    pub summary: String,
    pub author: String,
    pub image_url: String,
    pub engagement_score: f64,
    pub engagement_delta: f64,
    pub velocity_score: f64,
    pub keywords: Vec<String>,
    pub cluster_id: Option<String>,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub seen_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendCluster {
    pub id: String,
    pub topic: String,
    pub slug: String,
    pub category: String,
    /// "breakout" | "accelerating" | "peaking" | "steady" | "cooling"
    pub stage: String,
    pub momentum_score: f64,
    pub velocity_delta_pct: f64,
    pub convergence_count: i64,
    pub signal_count: i64,
    pub sources: Vec<String>,
    pub keywords: Vec<String>,
    pub sample_urls: Vec<String>,
    pub top_signal_title: String,
    pub top_signal_url: String,
    pub ai_summary: String,
    pub why_trending: String,
    pub creative_angles: Vec<String>,
    pub opportunity_score: i64,
    pub predicted_lifespan: String,
    pub recommended_action: String,
    pub ai_engine_used: String,
    pub sparkline: Vec<f64>,
    pub first_seen_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TrendSettings {
    pub auto_sync_enabled: bool,
    pub sync_interval_mins: i64,
    pub auto_ai_synthesize: bool,
    pub auto_absorb_darwin: bool,
    /// "auto" | "local" | "gemini" | "anthropic" | "openai" | "openrouter" | "deepseek" | "groq" | "ollama" | "custom"
    pub ai_engine: String,
    pub focus_niches: Vec<String>,
    pub geo: String,
    pub time_window_hours: i64,
    pub min_momentum: f64,
    pub min_convergence: i64,
    pub exclude_keywords: Vec<String>,
    pub darwin_min_momentum: f64,
    pub darwin_max_absorb: i64,
    pub max_clusters: i64,
    pub source_weights: std::collections::HashMap<String, f64>,
}

impl Default for TrendSettings {
    fn default() -> Self {
        Self {
            auto_sync_enabled: true,
            sync_interval_mins: 180,
            auto_ai_synthesize: true,
            auto_absorb_darwin: true,
            ai_engine: "auto".to_string(),
            focus_niches: vec![
                "AI".to_string(),
                "Rust".to_string(),
                "Creator Tools".to_string(),
                "Automation".to_string(),
            ],
            geo: "US".to_string(),
            time_window_hours: 48,
            min_momentum: 0.0,
            min_convergence: 1,
            exclude_keywords: Vec::new(),
            darwin_min_momentum: 55.0,
            darwin_max_absorb: 10,
            max_clusters: 32,
            source_weights: std::collections::HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendTimelineBucket {
    pub label: String,
    pub total_signals: i64,
    pub avg_momentum: f64,
    pub breakouts: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrendDashboardPayload {
    pub sources: Vec<TrendSource>,
    pub clusters: Vec<TrendCluster>,
    pub signals: Vec<TrendSignal>,
    pub settings: TrendSettings,
    pub last_sweep_at: Option<String>,
    pub is_sweeping: bool,
    pub total_signals_24h: i64,
    pub breakout_count: i64,
    pub convergence_count: i64,
    pub velocity_timeline: Vec<TrendTimelineBucket>,
}

// ============================================================
// DARWIN — LIVING 3D EVOLVING CONSTELLATION KNOWLEDGE BRAIN
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinNode {
    pub id: String,
    /// "thought" | "note" | "trend" | "goal" | "task" | "storyboard" | "capture" | "synthesis" | "research"
    pub kind: String,
    pub source_ref: Option<String>,
    pub title: String,
    pub content: String,
    pub evolved_summary: String,
    pub concepts: Vec<String>,
    pub constellation_id: Option<String>,
    pub constellation_name: String,
    pub importance: f64,
    pub luminosity: f64,
    pub evolution_gen: i64,
    pub access_count: i64,
    pub pinned: bool,
    pub superseded_by: Option<String>,
    pub x: f64,
    pub y: f64,
    /// Structural Knowledge Vault Pillar (e.g. "Deep Research", "Trends & Signals", "Strategy & Goals", "Creative Studio", "Engineering & Code", "Daily Operations", "Personal Notes", "General")
    #[serde(default = "default_darwin_domain")]
    pub domain: String,
    /// Sub-collection / topic folder within `domain`
    #[serde(default = "default_darwin_folder")]
    pub folder: String,
    /// Knowledge tier: "core" (Evergreen) | "research" (Evidence) | "inbox" (Raw) | "archived"
    #[serde(default = "default_darwin_tier")]
    pub tier: String,
    /// Computed signal-to-noise quality score `[0.0..=1.0]`
    #[serde(default = "default_darwin_quality")]
    pub quality_score: f64,
    /// Soft-discarded flag (in DARWIN Trash until restored or permanently purged)
    #[serde(default)]
    pub discarded: bool,
    pub created_at: String,
    pub updated_at: String,
    pub last_accessed_at: String,
}

fn default_darwin_domain() -> String {
    "General".to_string()
}
fn default_darwin_folder() -> String {
    "Inbox".to_string()
}
fn default_darwin_tier() -> String {
    "inbox".to_string()
}
fn default_darwin_quality() -> f64 {
    0.65
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinEdge {
    pub id: String,
    pub source_id: String,
    pub target_id: String,
    /// "semantic" | "causal" | "evolves_from" | "amplifies" | "contradicts" | "inspired_by" | "wikilink" | "manual"
    pub relation_type: String,
    pub weight: f64,
    pub evidence: String,
    pub reinforced_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinConstellation {
    pub id: String,
    pub name: String,
    pub theme: String,
    pub color: String,
    pub star_count: i64,
    pub avg_luminosity: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub evolution_gen: i64,
    pub summary: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinEvolutionEvent {
    pub id: String,
    pub generation: i64,
    /// "fast_rust" | "local_ai" | "cloud_ai"
    pub mode: String,
    pub engine_used: String,
    pub nodes_absorbed: i64,
    pub synapses_forged: i64,
    pub synapses_pruned: i64,
    pub stars_refined: i64,
    pub syntheses_born: i64,
    pub constellations_count: i64,
    pub summary: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DarwinSettings {
    pub ai_engine: String,
    pub auto_absorb: bool,
    pub auto_evolve: bool,
}

impl Default for DarwinSettings {
    fn default() -> Self {
        Self {
            ai_engine: "auto".to_string(),
            auto_absorb: true,
            auto_evolve: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinDomainSummary {
    pub domain: String,
    pub count: i64,
    pub folders: Vec<String>,
    pub core_count: i64,
    pub research_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinCleanupCandidate {
    pub node_id: String,
    pub title: String,
    pub kind: String,
    pub domain: String,
    pub quality_score: f64,
    pub reason: String,
    pub duplicate_of_id: Option<String>,
    pub duplicate_of_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinCleanupReport {
    pub duplicates: Vec<DarwinCleanupCandidate>,
    pub low_signal: Vec<DarwinCleanupCandidate>,
    pub total_candidates: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinDiscardResult {
    pub discarded_count: i64,
    pub permanent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinOrganizeResult {
    pub organized_count: i64,
    pub domains_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinGraphPayload {
    pub nodes: Vec<DarwinNode>,
    pub edges: Vec<DarwinEdge>,
    pub constellations: Vec<DarwinConstellation>,
    pub evolution_log: Vec<DarwinEvolutionEvent>,
    pub settings: DarwinSettings,
    pub generation: i64,
    pub total_synapses: i64,
    pub avg_connectivity: f64,
    pub last_evolved_at: Option<String>,
    #[serde(default)]
    pub discarded_count: i64,
    #[serde(default)]
    pub domains: Vec<DarwinDomainSummary>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DarwinAbsorbInput {
    pub title: String,
    pub content: String,
    pub kind: Option<String>,
    pub concepts: Option<Vec<String>>,
    pub pinned: Option<bool>,
    pub run_ai_enrich: Option<bool>,
    pub ai_engine: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub tier: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DarwinUpdateNodeInput {
    pub id: String,
    pub title: Option<String>,
    pub content: Option<String>,
    pub concepts: Option<Vec<String>>,
    pub pinned: Option<bool>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub tier: Option<String>,
    #[serde(default)]
    pub quality_score: Option<f64>,
    #[serde(default)]
    pub discarded: Option<bool>,
}

// ============================================================
// DARWIN DEEP RESEARCH & OPENCLAW BRIDGE
// ============================================================

#[derive(Debug, Clone, Deserialize)]
pub struct DeepResearchRequest {
    pub query: String,
    /// "quick" | "standard" | "deep"
    #[serde(default)]
    pub depth: Option<String>,
    /// "auto" | "local" | "gemini" | "anthropic" | "openai" | "openrouter" | "deepseek" | "groq" | "ollama" | "custom"
    #[serde(default)]
    pub ai_engine: Option<String>,
    /// "auto" | "native" | "openclaw"
    #[serde(default)]
    pub research_mode: Option<String>,
    #[serde(default)]
    pub openclaw_gateway_url: Option<String>,
    #[serde(default)]
    pub absorb_darwin: Option<bool>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepResearchSource {
    pub title: String,
    pub url: String,
    pub provider: String,
    pub snippet: String,
    pub extracted_text: String,
    pub relevance_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeepResearchRun {
    pub id: String,
    pub query: String,
    pub depth: String,
    pub engine_used: String,
    pub openclaw_used: bool,
    pub domain: String,
    pub folder: String,
    pub sub_queries: Vec<String>,
    pub sources: Vec<DeepResearchSource>,
    pub report_md: String,
    pub executive_summary: String,
    pub key_findings: Vec<String>,
    pub absorbed_node_ids: Vec<String>,
    pub master_node_id: Option<String>,
    pub duration_ms: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenClawStatus {
    pub cli_detected: bool,
    pub cli_path: Option<String>,
    pub cli_version: Option<String>,
    pub gateway_reachable: bool,
    pub gateway_url: String,
    pub mcp_connected: bool,
    pub native_engine_ready: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DarwinAskRequest {
    pub question: String,
    pub ai_engine: Option<String>,
    pub model_override: Option<String>,
    /// "ask" | "briefing" | "connections" | "challenge"
    pub mode: Option<String>,
    pub focus_node_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DarwinAskResponse {
    pub answer: String,
    pub engine_used: String,
    pub activated_node_ids: Vec<String>,
    pub activated_edge_ids: Vec<String>,
    pub cited_nodes: Vec<DarwinNode>,
    pub suggested_synthesis_title: String,
    pub timestamp: String,
}

// ============================================================
// DARWIN LIVE VOICE LINK (100% CPU-ONLY, 0 MB GPU VRAM)
// ============================================================

fn default_tts_engine() -> String {
    "pocket".to_string()
}
fn default_stt_engine() -> String {
    "auto".to_string()
}
fn default_voice_language() -> String {
    "auto".to_string()
}
fn default_noise_suppression() -> String {
    "auto".to_string()
}
fn default_turn_detection_mode() -> String {
    "smart".to_string()
}
fn default_voice_id() -> String {
    "jarvis_authentic".to_string()
}
fn default_voice_persona() -> String {
    "butler".to_string()
}
fn default_voice_speed() -> f32 {
    1.0
}
fn default_voice_true() -> bool {
    true
}
fn default_wake_phrase() -> String {
    "Hey Darwin".to_string()
}
fn default_follow_up_secs() -> u32 {
    12
}
fn default_voice_hotkey() -> String {
    "Ctrl+Shift+V".to_string()
}
fn default_voice_volume() -> f32 {
    0.95
}
fn default_audio_output_profile() -> String {
    "auto".to_string()
}
fn default_barge_in_sensitivity() -> String {
    "balanced".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomVoiceProfile {
    pub id: String,
    pub name: String,
    pub source_filename: String,
    pub duration_secs: f32,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {
    /// "pocket" (Kyutai Pocket TTS in pure Rust, default) | "kokoro" (Kokoro-82M ONNX CPU)
    #[serde(default = "default_tts_engine")]
    pub tts_engine: String,
    /// "auto" (hardware-adaptive) | "moonshine" | "parakeet" | "parakeet_v3" | "sensevoice" | "whisper"
    #[serde(default = "default_stt_engine")]
    pub stt_engine: String,
    /// Preferred speech recognition language ("auto" | "en" | "es" | "fr" | "de" | "ja" | "ko" | "zh" | "tl" | ...)
    #[serde(default = "default_voice_language")]
    pub language: String,
    /// Pure-Rust CPU spectral noise suppression: "auto" | "strong" | "light" | "off"
    #[serde(default = "default_noise_suppression")]
    pub noise_suppression: String,
    /// Adaptive end-of-turn pause tolerance: "smart" | "fast" | "patient"
    #[serde(default = "default_turn_detection_mode")]
    pub turn_detection_mode: String,
    /// Dynamically bias recognition & phonetic repair using active Pulse workspace entities (local-only)
    #[serde(default = "default_voice_true")]
    pub dynamic_vocab_biasing: bool,
    /// Optional Two-Pass Confidence Escalation: re-run low-confidence clips on a secondary installed STT engine
    #[serde(default)]
    pub two_pass_escalation: bool,
    /// Optional user-managed local voice models directory for fully offline / air-gapped installs
    #[serde(default)]
    pub models_dir_override: Option<String>,
    #[serde(default = "default_voice_id")]
    pub voice_id: String,
    #[serde(default = "default_voice_persona")]
    pub persona: String,
    #[serde(default = "default_voice_speed")]
    pub speed: f32,
    #[serde(default = "default_voice_true")]
    pub holo_dsp: bool,
    /// Dynamic Affective Prosody & Human Speech Cadence (emotional temperature, warmth & micro-pauses)
    #[serde(default = "default_voice_true")]
    pub expressive_prosody: bool,
    #[serde(default = "default_voice_true")]
    pub wake_word_enabled: bool,
    #[serde(default = "default_wake_phrase")]
    pub wake_phrase: String,
    #[serde(default = "default_voice_true")]
    pub barge_in_enabled: bool,
    #[serde(default = "default_follow_up_secs")]
    pub follow_up_window_secs: u32,
    #[serde(default = "default_voice_true")]
    pub auto_speak_replies: bool,
    #[serde(default = "default_voice_hotkey")]
    pub global_voice_hotkey: String,
    #[serde(default = "default_voice_volume")]
    pub volume: f32,
    /// Optional explicit Windows microphone name (`None` = system default recording device)
    #[serde(default)]
    pub input_device: Option<String>,
    /// Full-duplex echo cancellation & barge-in tuning: `"auto"` | `"headphones"` | `"speakers"`
    #[serde(default = "default_audio_output_profile")]
    pub audio_output_profile: String,
    /// Mid-sentence barge-in responsiveness: `"high"` | `"balanced"` | `"low"`
    #[serde(default = "default_barge_in_sensitivity")]
    pub barge_in_sensitivity: String,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            tts_engine: default_tts_engine(),
            stt_engine: default_stt_engine(),
            language: default_voice_language(),
            noise_suppression: default_noise_suppression(),
            turn_detection_mode: default_turn_detection_mode(),
            dynamic_vocab_biasing: true,
            two_pass_escalation: false,
            models_dir_override: None,
            voice_id: default_voice_id(),
            persona: default_voice_persona(),
            speed: default_voice_speed(),
            holo_dsp: true,
            expressive_prosody: true,
            wake_word_enabled: true,
            wake_phrase: default_wake_phrase(),
            barge_in_enabled: true,
            follow_up_window_secs: default_follow_up_secs(),
            auto_speak_replies: true,
            global_voice_hotkey: default_voice_hotkey(),
            volume: default_voice_volume(),
            input_device: None,
            audio_output_profile: default_audio_output_profile(),
            barge_in_sensitivity: default_barge_in_sensitivity(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceInputDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceMicTestResult {
    pub device_name: String,
    pub native_sample_rate: u32,
    pub channels: u16,
    pub stt_engine: String,
    pub duration_secs: f32,
    pub peak_dbfs: f32,
    pub noise_floor_dbfs: f32,
    pub snr_db: f32,
    pub vad_segments: usize,
    pub raw_transcript: String,
    pub transcript: String,
    pub asr_ms: u64,
    pub diagnosis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceSttTierInfo {
    pub id: String,
    pub name: String,
    pub tier_label: String,
    pub license: String,
    pub languages: String,
    pub size_mb: u32,
    pub min_ram_gb: u32,
    pub installed: bool,
    pub recommended: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceEvalClipResult {
    pub filename: String,
    pub audio_secs: f32,
    pub asr_ms: u64,
    pub rtf: f32,
    pub raw_transcript: String,
    pub transcript: String,
    pub vocab_repaired: bool,
    pub expected: Option<String>,
    pub wer: Option<f32>,
    pub exact_match: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceEvalReport {
    pub directory: String,
    pub stt_engine: String,
    pub language: String,
    pub noise_suppression: String,
    pub clip_count: usize,
    pub scored_clip_count: usize,
    pub overall_wer: Option<f32>,
    pub exact_match_pct: Option<f32>,
    pub median_asr_ms: u64,
    pub p95_asr_ms: u64,
    pub avg_rtf: f32,
    pub process_ram_mb: f32,
    pub ram_delta_mb: f32,
    pub clips: Vec<VoiceEvalClipResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceStatus {
    pub pack_installed: bool,
    pub pocket_installed: bool,
    pub jarvis_installed: bool,
    pub kokoro_installed: bool,
    pub parakeet_installed: bool,
    #[serde(default)]
    pub parakeet_v3_installed: bool,
    #[serde(default)]
    pub moonshine_installed: bool,
    #[serde(default)]
    pub sensevoice_installed: bool,
    pub whisper_installed: bool,
    #[serde(default)]
    pub smart_turn_onnx_detected: bool,
    #[serde(default)]
    pub active_stt_engine: String,
    #[serde(default)]
    pub recommended_stt_engine: String,
    #[serde(default)]
    pub recommended_reason: String,
    #[serde(default)]
    pub resolved_models_dir: String,
    #[serde(default)]
    pub stt_tiers: Vec<VoiceSttTierInfo>,
    pub downloading: bool,
    pub download_stage: Option<String>,
    pub download_percent: f32,
    /// "off" | "wake_standby" | "live" | "dictation"
    pub mode: String,
    /// "idle" | "standby" | "listening" | "transcribing" | "thinking" | "speaking"
    pub state: String,
    pub muted: bool,
    pub speaking: bool,
    pub last_error: Option<String>,
    /// Live WebRTC AEC3 + WASAPI System Loopback telemetry (0 MB GPU VRAM)
    #[serde(default)]
    pub aec3_active: bool,
    #[serde(default)]
    pub loopback_active: bool,
    #[serde(default)]
    pub aec_erle_db: f32,
    #[serde(default)]
    pub aec_delay_ms: i32,
    pub config: VoiceConfig,
    pub custom_voices: Vec<CustomVoiceProfile>,
}

// ============================================================
// PULSE-NOCA AUTONOMOUS GUI & BROWSER CONTROL ENGINE
// ============================================================

fn default_noca_policy_mode() -> String {
    "full".to_string()
}
fn default_noca_true() -> bool {
    true
}
fn default_noca_batch_steps() -> u32 {
    8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NocaConfig {
    /// "full" (autonomous app control, default) | "supervised" | "read_only"
    #[serde(default = "default_noca_policy_mode")]
    pub policy_mode: String,
    #[serde(default = "default_noca_true")]
    pub highlight_actions: bool,
    #[serde(default = "default_noca_true")]
    pub allow_browser_control: bool,
    #[serde(default = "default_noca_true")]
    pub allow_social_control: bool,
    /// Allow Pulse-NOCA to observe visible OS windows/screen and click/type anywhere on screen (`SendInput`)
    #[serde(default = "default_noca_true")]
    pub allow_screen_control: bool,
    #[serde(default = "default_noca_batch_steps")]
    pub max_batch_steps: u32,
}

impl Default for NocaConfig {
    fn default() -> Self {
        Self {
            policy_mode: default_noca_policy_mode(),
            highlight_actions: true,
            allow_browser_control: true,
            allow_social_control: true,
            allow_screen_control: true,
            max_batch_steps: default_noca_batch_steps(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NocaAuditEntry {
    pub id: String,
    pub timestamp: String,
    pub source: String,
    pub surface: String,
    pub action: String,
    pub target_label: String,
    pub obs_id_before: Option<String>,
    pub obs_id_after: Option<String>,
    pub ok: bool,
    pub evidence: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NocaStatus {
    pub enabled: bool,
    pub aborted: bool,
    pub last_obs_id: Option<String>,
    pub http_endpoint: String,
    pub config: NocaConfig,
    pub recent_actions: Vec<NocaAuditEntry>,
}

// ============================================================
// MODULAR WORKFLOW RIG (LOCKABLE / DOCKABLE NODES & PRESETS)
// ============================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowNodeState {
    /// "plan" | "notes" | "studio" | "editor" | "social" | "radar" | "browser"
    pub id: String,
    /// "locked" | "docked" | "detached" | "headless"
    pub status: String,
    pub order: i32,
    #[serde(default)]
    pub hidden_sections: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowConduit {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub label: String,
    pub action_hint: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRigPreset {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub color: String,
    pub icon: String,
    #[serde(default)]
    pub built_in: bool,
    pub docked_nodes: Vec<String>,
    #[serde(default)]
    pub locked_nodes: Vec<String>,
    pub default_section: String,
    #[serde(default)]
    pub darwin_modules: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowRigConfig {
    pub active_preset_id: String,
    pub nodes: Vec<WorkflowNodeState>,
    #[serde(default)]
    pub conduits: Vec<WorkflowConduit>,
    #[serde(default)]
    pub darwin_modules: Vec<String>,
    #[serde(default)]
    pub custom_presets: Vec<WorkflowRigPreset>,
}

// ============================================================
// AI VIDEO EDITING SPACE & REFERENCE STYLE SKILL STUDIO
// ============================================================

fn default_one_f64() -> f64 {
    1.0
}
fn default_editor_fps() -> i32 {
    30
}
fn default_editor_width() -> i32 {
    1080
}
fn default_editor_height() -> i32 {
    1920
}
fn default_editor_aspect() -> String {
    "9:16".to_string()
}
fn default_color_grade() -> String {
    "neutral".to_string()
}
fn default_transition() -> String {
    "cut".to_string()
}
fn default_font_family() -> String {
    "Inter".to_string()
}
fn default_font_size() -> f64 {
    48.0
}
fn default_font_weight() -> i32 {
    800
}
fn default_easing() -> String {
    "spring".to_string()
}
fn default_blend_mode() -> String {
    "normal".to_string()
}
fn default_hundred_f64() -> f64 {
    100.0
}
fn default_rgb_zero() -> [f64; 3] {
    [0.0, 0.0, 0.0]
}
fn default_rgb_one() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}
fn default_track_height() -> i32 {
    44
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorColorGrade {
    #[serde(default = "default_color_grade")]
    pub preset: String,
    #[serde(default)]
    pub exposure: f64,      // -2.0 .. 2.0
    #[serde(default)]
    pub contrast: f64,      // -100 .. 100
    #[serde(default)]
    pub highlights: f64,    // -100 .. 100
    #[serde(default)]
    pub shadows: f64,       // -100 .. 100
    #[serde(default)]
    pub whites: f64,        // -100 .. 100
    #[serde(default)]
    pub blacks: f64,        // -100 .. 100
    #[serde(default)]
    pub temperature: f64,   // -100 .. 100
    #[serde(default)]
    pub tint: f64,          // -100 .. 100
    #[serde(default = "default_hundred_f64")]
    pub saturation: f64,    // 0 .. 200 (100 = neutral)
    #[serde(default)]
    pub vibrance: f64,      // -100 .. 100
    #[serde(default)]
    pub sharpness: f64,     // 0 .. 100
    #[serde(default)]
    pub vignette: f64,      // 0 .. 100
    #[serde(default)]
    pub grain: f64,         // 0 .. 100
    #[serde(default = "default_rgb_zero")]
    pub lift_rgb: [f64; 3], // shadows wheel (-0.5 .. 0.5)
    #[serde(default = "default_rgb_one")]
    pub gamma_rgb: [f64; 3], // midtones wheel (0.4 .. 2.2)
    #[serde(default = "default_rgb_one")]
    pub gain_rgb: [f64; 3], // highlights wheel (0.4 .. 2.2)
}

impl Default for EditorColorGrade {
    fn default() -> Self {
        Self {
            preset: default_color_grade(),
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            temperature: 0.0,
            tint: 0.0,
            saturation: 100.0,
            vibrance: 0.0,
            sharpness: 0.0,
            vignette: 0.0,
            grain: 0.0,
            lift_rgb: [0.0, 0.0, 0.0],
            gamma_rgb: [1.0, 1.0, 1.0],
            gain_rgb: [1.0, 1.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorKeyframe {
    pub id: String,
    pub time_sec: f64,
    /// "scale" | "pos_x" | "pos_y" | "rotation" | "opacity" | "volume" | "blur"
    pub property: String,
    pub value: f64,
    #[serde(default = "default_easing")]
    pub easing: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorTrackMeta {
    pub id: String,
    pub name: String,
    /// "video" | "motion" | "text" | "audio"
    pub kind: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "default_true_bool")]
    pub visible: bool,
    #[serde(default = "default_one_f64")]
    pub volume: f64,
    #[serde(default = "default_track_height")]
    pub height_px: i32,
}

pub fn default_editor_tracks() -> Vec<EditorTrackMeta> {
    vec![
        EditorTrackMeta { id: "V2".into(), name: "V2 · B-Roll / PiP".into(), kind: "video".into(), muted: false, solo: false, locked: false, visible: true, volume: 1.0, height_px: 44 },
        EditorTrackMeta { id: "V1".into(), name: "V1 · Main Video".into(), kind: "video".into(), muted: false, solo: false, locked: false, visible: true, volume: 1.0, height_px: 54 },
        EditorTrackMeta { id: "FX1".into(), name: "FX1 · Motion GFX".into(), kind: "motion".into(), muted: false, solo: false, locked: false, visible: true, volume: 1.0, height_px: 34 },
        EditorTrackMeta { id: "T1".into(), name: "T1 · Captions".into(), kind: "text".into(), muted: false, solo: false, locked: false, visible: true, volume: 1.0, height_px: 34 },
        EditorTrackMeta { id: "A1".into(), name: "A1 · Dialogue / VO".into(), kind: "audio".into(), muted: false, solo: false, locked: false, visible: true, volume: 1.0, height_px: 38 },
        EditorTrackMeta { id: "A2".into(), name: "A2 · Music & SFX".into(), kind: "audio".into(), muted: false, solo: false, locked: false, visible: true, volume: 0.85, height_px: 38 },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorClip {
    pub id: String,
    pub label: String,
    pub source_path: String,
    #[serde(default)]
    pub asset_hash: Option<String>,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub thumb_url: Option<String>,
    #[serde(default)]
    pub proxy_url: Option<String>,
    #[serde(default)]
    pub proxy_path: Option<String>,
    #[serde(default)]
    pub track: i32,
    pub start_sec: f64,
    pub duration_sec: f64,
    #[serde(default)]
    pub in_sec: f64,
    pub out_sec: f64,
    #[serde(default)]
    pub source_duration_secs: f64,
    #[serde(default = "default_one_f64")]
    pub speed: f64,
    #[serde(default = "default_one_f64")]
    pub volume: f64,
    #[serde(default = "default_one_f64")]
    pub opacity: f64,
    #[serde(default = "default_one_f64")]
    pub zoom_scale: f64,
    #[serde(default = "default_one_f64")]
    pub zoom_end_scale: f64,
    #[serde(default)]
    pub pan_x: f64,
    #[serde(default)]
    pub pan_y: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub crop_top: f64,
    #[serde(default)]
    pub crop_bottom: f64,
    #[serde(default)]
    pub crop_left: f64,
    #[serde(default)]
    pub crop_right: f64,
    #[serde(default)]
    pub blur: f64,
    #[serde(default = "default_blend_mode")]
    pub blend_mode: String,
    #[serde(default)]
    pub fade_in_sec: f64,
    #[serde(default)]
    pub fade_out_sec: f64,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default = "default_transition")]
    pub transition_in: String,
    #[serde(default = "default_transition")]
    pub transition_out: String,
    #[serde(default = "default_color_grade")]
    pub color_grade: String,
    #[serde(default)]
    pub color_tuning: Option<EditorColorGrade>,
    #[serde(default)]
    pub keyframes: Vec<EditorKeyframe>,
    #[serde(default)]
    pub waveform_peaks: Vec<f32>,
    #[serde(default)]
    pub transcript_segments: Vec<TranscriptSegment>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorMotionGraphic {
    pub id: String,
    /// "lower_third" | "callout_box" | "progress_bar" | "kinetic_badge" | "glow_frame" | "arrow_pointer" | "sound_wave" | "stat_counter" | "chapter_pill"
    pub kind: String,
    pub label: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    pub start_sec: f64,
    pub duration_sec: f64,
    pub x_pct: f64,
    pub y_pct: f64,
    pub width_pct: f64,
    pub height_pct: f64,
    #[serde(default)]
    pub accent_color: String,
    #[serde(default)]
    pub bg_color: String,
    #[serde(default)]
    pub text_color: String,
    #[serde(default)]
    pub animation_in: String,
    #[serde(default)]
    pub animation_out: String,
    #[serde(default = "default_easing")]
    pub easing: String,
    #[serde(default)]
    pub params_json: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorTextElement {
    pub id: String,
    pub text: String,
    /// "hook" | "caption" | "title" | "callout" | "cta"
    #[serde(default)]
    pub role: String,
    pub start_sec: f64,
    pub duration_sec: f64,
    pub x_pct: f64,
    pub y_pct: f64,
    #[serde(default = "default_font_family")]
    pub font_family: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default = "default_font_weight")]
    pub font_weight: i32,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub highlight_color: String,
    #[serde(default)]
    pub bg_color: String,
    #[serde(default)]
    pub stroke_color: String,
    #[serde(default)]
    pub animation: String,
    #[serde(default)]
    pub emphasis_words: Vec<String>,
    #[serde(default)]
    pub uppercase: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorAudioTrackItem {
    pub id: String,
    pub label: String,
    /// "voiceover" | "music" | "sfx"
    pub kind: String,
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default)]
    pub asset_hash: Option<String>,
    #[serde(default)]
    pub sfx_preset: Option<String>,
    pub start_sec: f64,
    pub duration_sec: f64,
    #[serde(default = "default_one_f64")]
    pub volume: f64,
    #[serde(default)]
    pub fade_in_sec: f64,
    #[serde(default)]
    pub fade_out_sec: f64,
    #[serde(default)]
    pub duck_under_voice: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorTimelineMarker {
    pub id: String,
    pub time_sec: f64,
    pub label: String,
    pub color: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorTimelineData {
    #[serde(default = "default_editor_aspect")]
    pub aspect_ratio: String,
    #[serde(default = "default_editor_fps")]
    pub fps: i32,
    #[serde(default = "default_editor_width")]
    pub width: i32,
    #[serde(default = "default_editor_height")]
    pub height: i32,
    #[serde(default)]
    pub duration_secs: f64,
    #[serde(default = "default_color_grade")]
    pub global_color_grade: String,
    #[serde(default)]
    pub color_grade: EditorColorGrade,
    #[serde(default)]
    pub applied_skill_id: Option<String>,
    #[serde(default)]
    pub applied_skill_name: Option<String>,
    #[serde(default = "default_editor_tracks")]
    pub tracks: Vec<EditorTrackMeta>,
    #[serde(default)]
    pub in_point_sec: Option<f64>,
    #[serde(default)]
    pub out_point_sec: Option<f64>,
    #[serde(default = "default_true_bool")]
    pub snap_enabled: bool,
    #[serde(default)]
    pub ripple_enabled: bool,
    #[serde(default)]
    pub beat_timestamps: Vec<f64>,
    #[serde(default)]
    pub clips: Vec<EditorClip>,
    #[serde(default)]
    pub motion_graphics: Vec<EditorMotionGraphic>,
    #[serde(default)]
    pub text_elements: Vec<EditorTextElement>,
    #[serde(default)]
    pub audio_items: Vec<EditorAudioTrackItem>,
    #[serde(default)]
    pub markers: Vec<EditorTimelineMarker>,
}

impl Default for EditorTimelineData {
    fn default() -> Self {
        Self {
            aspect_ratio: default_editor_aspect(),
            fps: default_editor_fps(),
            width: default_editor_width(),
            height: default_editor_height(),
            duration_secs: 15.0,
            global_color_grade: default_color_grade(),
            color_grade: EditorColorGrade::default(),
            applied_skill_id: None,
            applied_skill_name: None,
            tracks: default_editor_tracks(),
            in_point_sec: None,
            out_point_sec: None,
            snap_enabled: true,
            ripple_enabled: false,
            beat_timestamps: Vec::new(),
            clips: Vec::new(),
            motion_graphics: Vec::new(),
            text_elements: Vec::new(),
            audio_items: Vec::new(),
            markers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoEditProject {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub source_analysis_id: Option<String>,
    #[serde(default)]
    pub applied_skill_id: Option<String>,
    #[serde(default)]
    pub last_render_path: Option<String>,
    pub timeline: EditorTimelineData,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StylePacingProfile {
    pub avg_shot_secs: f64,
    pub median_shot_secs: f64,
    pub cuts_per_min: f64,
    pub hook_window_secs: f64,
    pub hook_cuts: i32,
    /// "punchy_fast" | "accelerating" | "rhythmic" | "cinematic_slow" | "balanced"
    pub rhythm_curve: String,
    pub j_cut_offset_secs: f64,
    pub zoom_pulse_interval_secs: f64,
    pub pattern_interrupt_secs: f64,
    #[serde(default)]
    pub shot_durations_sample: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StyleBeatTemplate {
    pub phase: String,
    pub start_pct: f64,
    pub end_pct: f64,
    pub purpose: String,
    pub visual_cue: String,
    pub audio_cue: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StyleStorytellingBlueprint {
    pub hook_archetype: String,
    pub narrative_structure: String,
    #[serde(default)]
    pub beat_sequence: Vec<StyleBeatTemplate>,
    pub tension_release_cadence: String,
    pub cta_timing_pct: f64,
    #[serde(default)]
    pub retention_techniques: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StyleVisualDna {
    #[serde(default)]
    pub palette_hex: Vec<String>,
    pub color_grade_preset: String,
    pub contrast_profile: String,
    pub saturation_profile: String,
    pub lighting_mood: String,
    pub framing_style: String,
    pub primary_transition: String,
    pub secondary_transition: String,
    pub camera_motion_pattern: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StyleTypographyMotionSpec {
    pub caption_style: String,
    pub caption_position_y_pct: f64,
    pub font_family: String,
    pub font_weight: i32,
    pub uppercase: bool,
    pub primary_text_color: String,
    pub highlight_color: String,
    pub text_animation: String,
    pub motion_density: String,
    #[serde(default)]
    pub motion_templates: Vec<String>,
    pub emphasis_rule: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct StyleAudioMixSpec {
    pub target_lufs: f64,
    pub speech_wpm: f64,
    pub music_energy: String,
    pub music_duck_db: f64,
    pub sfx_cadence: String,
    #[serde(default)]
    pub preferred_sfx: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoStyleSkill {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub category: String,
    #[serde(default)]
    pub reference_asset_hash: Option<String>,
    #[serde(default)]
    pub reference_filename: String,
    #[serde(default)]
    pub reference_preview_url: Option<String>,
    #[serde(default)]
    pub reference_thumb_url: Option<String>,
    #[serde(default)]
    pub reference_duration_secs: f64,
    #[serde(default = "default_editor_aspect")]
    pub reference_aspect_ratio: String,
    pub pacing_profile: StylePacingProfile,
    pub storytelling_blueprint: StyleStorytellingBlueprint,
    pub visual_dna: StyleVisualDna,
    pub typography_motion_spec: StyleTypographyMotionSpec,
    pub audio_mix_spec: StyleAudioMixSpec,
    #[serde(default)]
    pub ai_execution_rules: Vec<String>,
    #[serde(default)]
    pub skill_markdown: String,
    #[serde(default)]
    pub engine_used: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorRenderResult {
    pub project_id: String,
    pub output_path: String,
    pub duration_secs: f64,
    pub file_size_bytes: u64,
    pub ffmpeg_command_summary: String,
    #[serde(default)]
    pub encoder_used: String,
    pub rendered_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorAiPromptResult {
    pub project: VideoEditProject,
    pub summary: String,
    #[serde(default)]
    pub assistant_reply: String,
    #[serde(default)]
    pub applied_notes: Vec<String>,
    pub operations_applied: usize,
    pub engine_used: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorHardwareInfo {
    pub ffmpeg_available: bool,
    pub ffprobe_available: bool,
    pub hw_encoder: String,
    pub hw_encoder_label: String,
    pub available_encoders: Vec<String>,
    pub active_ai_engine: String,
    pub active_ai_model: String,
    pub local_llm_ready: bool,
    pub cloud_provider_ready: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EditorRenderOptions {
    #[serde(default)]
    pub output_path: Option<String>,
    /// "youtube_1080p" | "youtube_4k" | "tiktok_9_16_60" | "fast_draft_720p" | "master_high"
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub fps: Option<i32>,
    #[serde(default)]
    pub use_hw_accel: Option<bool>,
    #[serde(default)]
    pub normalize_lufs: Option<bool>,
    #[serde(default)]
    pub in_sec: Option<f64>,
    #[serde(default)]
    pub out_sec: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorMagicResult {
    pub project: VideoEditProject,
    pub action: String,
    pub summary: String,
    pub items_affected: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrollVideoItem {
    pub id: String,
    pub title: String,
    /// "mixkit" | "coverr" | "wikimedia" | "archive" | "pexels" | "pixabay" | "custom_url"
    pub source: String,
    pub preview_url: String,
    pub download_url: String,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub page_url: Option<String>,
    #[serde(default)]
    pub duration_secs: Option<f64>,
    #[serde(default)]
    pub width: Option<i32>,
    #[serde(default)]
    pub height: Option<i32>,
    /// "landscape" | "portrait" | "square"
    #[serde(default)]
    pub orientation: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrollSearchResponse {
    pub query: String,
    pub items: Vec<BrollVideoItem>,
    pub sources_queried: Vec<String>,
    pub source_counts: std::collections::HashMap<String, usize>,
    pub elapsed_ms: u64,
    pub has_pexels_key: bool,
    pub has_pixabay_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrollImportResult {
    pub title: String,
    pub asset_hash: String,
    pub vault_path: String,
    pub downloads_path: Option<String>,
    pub preview_url: String,
    pub project: Option<VideoEditProject>,
    pub clip_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrollSuggestionSlot {
    pub time_sec: f64,
    pub duration_sec: f64,
    pub context_line: String,
    pub search_query: String,
    pub reason: String,
}

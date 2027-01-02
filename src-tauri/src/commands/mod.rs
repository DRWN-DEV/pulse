use crate::automations::AutomationManager;
use crate::brain::{validate_automation_spec, BrainManager};
use crate::browser::BrowserManager;
use crate::darwin::DarwinManager;
use crate::db::Database;
use crate::llm::{make_custom_model_record, LocalLlmManager};
use crate::mcp::ai::{run_ai_command, run_ai_command_streaming};
use crate::mcp::server::execute_mcp_macro;
use crate::mcp::McpManager;
use crate::models::{
    ActionLedgerEntry, AdBlockStats, AiChatMessage, AiChatRequest, AiChatSession,
    AiPcTelemetrySnapshot, AnalyticsSummary, AppSettings, AppUpdateInfo, AssetRecord, Automation,
    AutomationEngineStatus, AutomationRun, BackupInfo, BrainStatus, BrowserBookmark,
    BrowserHistoryEntry, BrowserSettings, BrowserTab, BuiltInMcpStatus, ClipboardItem,
    ContentDraft, CreateGoalInput, CreateHabitInput, CreateNoteInput, CreateSocialAccountInput,
    CreateStoryboardCardInput, CreateStoryboardEdgeInput, CreateTaskInput, CustomVoiceProfile,
    DarwinAbsorbInput,
    DarwinAskRequest, DarwinAskResponse, DarwinCleanupReport, DarwinDiscardResult, DarwinEdge,
    DarwinEvolutionEvent, DarwinGraphPayload, DarwinNode, DarwinOrganizeResult, DarwinSettings,
    DarwinUpdateNodeInput, DeepResearchRequest, DeepResearchRun, FocusSession,
    GlobalSearchResult, Goal, Habit, HfModelSearchHit, HfRepoGgufFile, LocalLlmConfig,
    LocalLlmModel, LocalLlmStatus, McpLogEntry, McpMacro, McpMacroRunResult, McpPromptInfo,
    McpResourceInfo, McpServerConfig, McpToolInfo, NocaConfig, NocaStatus, Note, OpenClawStatus,
    ParsedQuickCapture,
    ScrapeRecipe,
    ScrapeSnapshot, SemanticMemoryHit, SocialAccount, SocialBounds, Storyboard, StoryboardCard,
    StoryboardEdge, Subtask, SystemMetrics, Tag, Task, TimelineEvent, TrendCluster,
    TrendDashboardPayload, TrendSettings, TrendSource, UiContextSnapshot,
    UpdateGoalInput, UpdateLocalLlmConfigInput, UpdateNoteInput, UpdateSettingsInput,
    UpdateStoryboardCardInput, UpdateStoryboardEdgeInput, UpdateTaskInput, UpsertAutomationInput,
    UpsertBookmarkInput, UpsertContentDraftInput, UpsertMcpMacroInput, UpsertMcpServerInput,
    UpsertScrapeRecipeInput, UpsertTrendSourceInput, UpsertWorkspacePresetInput, VideoAnalysisResult,
    VideoEditProject, VideoEngineStatus, VideoStyleSkill, VoiceConfig, VoiceEvalReport,
    VoiceInputDeviceInfo, VoiceMicTestResult, VoiceStatus, WorkflowRigConfig, WorkflowRigPreset,
    WorkspacePreset, BrollImportResult, BrollSearchResponse, BrollSuggestionSlot,
    EditorAiPromptResult, EditorHardwareInfo, EditorMagicResult,
    EditorRenderOptions, EditorRenderResult,
};
use crate::nlp::parse_quick_capture;
use crate::noca::NocaManager;
use crate::research::ResearchEngine;
use crate::social::SocialManager;
use crate::system::{
    has_ai_api_key, has_provider_api_key, list_configured_ai_providers, save_ai_api_key,
    save_provider_api_key, sync_all_global_hotkeys, SharedTelemetry,
};
use crate::trends::TrendEngine;
use crate::updater::UpdaterManager;
use crate::vault::{
    ingest_clipboard_image_now, list_vault_secret_names, read_vault_secret, save_vault_secret,
    write_clipboard_text, AssetVault,
};
use crate::voice::VoiceManager;
use crate::windows as pulse_windows;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;

pub struct AppState {
    pub db: Database,
    pub social: SocialManager,
    pub browser: BrowserManager,
    pub mcp: McpManager,
    pub llm: LocalLlmManager,
    pub voice: VoiceManager,
    pub automations: AutomationManager,
    pub brain: BrainManager,
    pub trends: TrendEngine,
    pub darwin: DarwinManager,
    pub research: ResearchEngine,
    pub noca: NocaManager,
    pub telemetry: SharedTelemetry,
    pub vault: AssetVault,
    pub updater: UpdaterManager,
}

fn spawn_brain_reindex(brain: &BrainManager) {
    let b = brain.clone();
    tauri::async_runtime::spawn(async move {
        let _ = b.reindex_all_memories().await;
    });
}

fn emit_sync(app: &AppHandle, domain: &str, source: &str) {
    let _ = app.emit(
        "pulse://sync",
        json!({ "domain": domain, "source": source }),
    );
}

// ============================================================
// PRODUCTIVITY: TASKS, SUBTASKS, TAGS, NLP, ROLLOVER, FOCUS
// ============================================================

#[tauri::command]
pub fn list_tasks(state: State<'_, AppState>) -> Result<Vec<Task>, String> {
    state.db.list_tasks()
}

#[tauri::command]
pub fn create_task(app: AppHandle, state: State<'_, AppState>, input: CreateTaskInput) -> Result<Task, String> {
    let created = state.db.create_task(input)?;
    let tag_names: Vec<String> = created.tags.iter().map(|t| t.name.clone()).collect();
    let payload = json!({
        "task_id": created.id,
        "title": created.title,
        "horizon": created.horizon,
        "priority": created.priority,
        "tags": tag_names,
    });
    state.automations.emit_pulse_event("task_created", payload.clone());
    if !created.tags.is_empty() {
        state.automations.emit_pulse_event("task_tagged", payload);
    }
    emit_sync(&app, "productivity", "ui");
    Ok(created)
}

#[tauri::command]
pub fn quick_capture_parse(text: String) -> ParsedQuickCapture {
    parse_quick_capture(&text)
}

#[tauri::command]
pub fn quick_capture_create(app: AppHandle, state: State<'_, AppState>, text: String) -> Result<Task, String> {
    let parsed = parse_quick_capture(&text);
    let created = state.db.create_task(CreateTaskInput {
        title: parsed.title,
        notes_md: None,
        status: None,
        horizon: Some(parsed.horizon),
        priority: Some(parsed.priority),
        due_date: parsed.due_date,
        scheduled_date: parsed.scheduled_date,
        time_block_start: parsed.time_block_start,
        time_block_end: parsed.time_block_end,
        effort_mins: parsed.effort_mins,
        recurrence_rule: parsed.recurrence_rule,
        goal_id: None,
        social_account_id: None,
        tag_names: Some(parsed.tags),
    })?;
    let tag_names: Vec<String> = created.tags.iter().map(|t| t.name.clone()).collect();
    let payload = json!({
        "task_id": created.id,
        "title": created.title,
        "horizon": created.horizon,
        "priority": created.priority,
        "tags": tag_names,
    });
    state.automations.emit_pulse_event("task_created", payload.clone());
    if !created.tags.is_empty() {
        state.automations.emit_pulse_event("task_tagged", payload);
    }
    emit_sync(&app, "productivity", "quick_capture");
    Ok(created)
}

#[tauri::command]
pub fn update_task(app: AppHandle, state: State<'_, AppState>, input: UpdateTaskInput) -> Result<Task, String> {
    let was_done = state
        .db
        .get_task(&input.id)
        .ok()
        .flatten()
        .map(|t| t.status == "done")
        .unwrap_or(false);
    let updated = state.db.update_task(input)?;
    if !was_done && updated.status == "done" {
        let tag_names: Vec<String> = updated.tags.iter().map(|t| t.name.clone()).collect();
        state.automations.emit_pulse_event(
            "task_completed",
            json!({
                "task_id": updated.id,
                "title": updated.title,
                "horizon": updated.horizon,
                "tags": tag_names,
            }),
        );
    }
    emit_sync(&app, "productivity", "ui");
    Ok(updated)
}

#[tauri::command]
pub fn delete_task(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_task(&id)?;
    emit_sync(&app, "productivity", "ui");
    Ok(())
}

#[tauri::command]
pub fn add_subtask(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    title: String,
) -> Result<Subtask, String> {
    let sub = state.db.add_subtask(&task_id, &title)?;
    emit_sync(&app, "productivity", "ui");
    Ok(sub)
}

#[tauri::command]
pub fn toggle_subtask(app: AppHandle, state: State<'_, AppState>, id: String, is_done: bool) -> Result<(), String> {
    state.db.toggle_subtask(&id, is_done)?;
    emit_sync(&app, "productivity", "ui");
    Ok(())
}

#[tauri::command]
pub fn delete_subtask(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_subtask(&id)?;
    emit_sync(&app, "productivity", "ui");
    Ok(())
}

#[tauri::command]
pub fn list_tags(state: State<'_, AppState>) -> Result<Vec<Tag>, String> {
    state.db.list_tags()
}

#[tauri::command]
pub fn rollover_tasks(
    app: AppHandle,
    state: State<'_, AppState>,
    task_ids: Vec<String>,
    target: String,
) -> Result<usize, String> {
    let n = state.db.rollover_tasks(&task_ids, &target)?;
    emit_sync(&app, "productivity", "ui");
    Ok(n)
}

#[tauri::command]
pub fn log_focus_session(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: Option<String>,
    duration_mins: i64,
    mode: String,
    completed: bool,
) -> Result<FocusSession, String> {
    let session = state
        .db
        .log_focus_session(task_id, duration_mins, &mode, completed)?;
    if completed {
        let _ = app
            .notification()
            .builder()
            .title("Pulse Focus Session Complete")
            .body(format!("Logged {duration_mins}m of deep work ({mode})."))
            .show();
        state.automations.emit_pulse_event(
            "focus_timer_finished",
            json!({
                "session_id": session.id,
                "task_id": session.task_id,
                "duration_mins": duration_mins,
                "mode": mode,
            }),
        );
    }
    Ok(session)
}

// ============================================================
// GOALS (OKRs), HABITS, NOTES, SEARCH, ANALYTICS
// ============================================================

#[tauri::command]
pub fn list_goals(state: State<'_, AppState>) -> Result<Vec<Goal>, String> {
    state.db.list_goals()
}

#[tauri::command]
pub fn create_goal(app: AppHandle, state: State<'_, AppState>, input: CreateGoalInput) -> Result<Goal, String> {
    let g = state.db.create_goal(input)?;
    emit_sync(&app, "productivity", "ui");
    Ok(g)
}

#[tauri::command]
pub fn update_goal(app: AppHandle, state: State<'_, AppState>, input: UpdateGoalInput) -> Result<Goal, String> {
    let g = state.db.update_goal(input)?;
    emit_sync(&app, "productivity", "ui");
    Ok(g)
}

#[tauri::command]
pub fn delete_goal(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_goal(&id)?;
    emit_sync(&app, "productivity", "ui");
    Ok(())
}

#[tauri::command]
pub fn list_habits(state: State<'_, AppState>) -> Result<Vec<Habit>, String> {
    state.db.list_habits()
}

#[tauri::command]
pub fn create_habit(state: State<'_, AppState>, input: CreateHabitInput) -> Result<Habit, String> {
    state.db.create_habit(input)
}

#[tauri::command]
pub fn toggle_habit_date(
    state: State<'_, AppState>,
    habit_id: String,
    date: Option<String>,
) -> Result<Habit, String> {
    state.db.toggle_habit_date(&habit_id, date)
}

#[tauri::command]
pub fn delete_habit(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_habit(&id)
}

#[tauri::command]
pub fn list_notes(state: State<'_, AppState>) -> Result<Vec<Note>, String> {
    state.db.list_notes()
}

#[tauri::command]
pub fn create_note(app: AppHandle, state: State<'_, AppState>, input: CreateNoteInput) -> Result<Note, String> {
    let note = state.db.create_note(input)?;
    spawn_brain_reindex(&state.brain);
    emit_sync(&app, "productivity", "ui");
    Ok(note)
}

#[tauri::command]
pub fn update_note(app: AppHandle, state: State<'_, AppState>, input: UpdateNoteInput) -> Result<Note, String> {
    let note = state.db.update_note(input)?;
    spawn_brain_reindex(&state.brain);
    emit_sync(&app, "productivity", "ui");
    Ok(note)
}

#[tauri::command]
pub fn delete_note(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_note(&id)?;
    spawn_brain_reindex(&state.brain);
    emit_sync(&app, "productivity", "ui");
    Ok(())
}

#[tauri::command]
pub fn global_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<GlobalSearchResult, String> {
    let tasks = state.db.search_tasks_fts(&query, 20)?;
    let notes = state.db.search_notes_fts(&query, 15)?;
    Ok(GlobalSearchResult { tasks, notes })
}

#[tauri::command]
pub fn get_analytics(state: State<'_, AppState>) -> Result<AnalyticsSummary, String> {
    state.db.get_analytics()
}

// ============================================================
// NATIVE SOCIAL MEDIA HUB (MULTI-WEBVIEW2)
// ============================================================

#[tauri::command]
pub fn list_social_accounts(state: State<'_, AppState>) -> Result<Vec<SocialAccount>, String> {
    let accounts = state.db.list_social_accounts()?;
    Ok(state.social.enrich_accounts(accounts))
}

#[tauri::command]
pub fn create_social_account(
    state: State<'_, AppState>,
    input: CreateSocialAccountInput,
) -> Result<SocialAccount, String> {
    let created = state.db.create_social_account(input)?;
    Ok(state.social.enrich_account(created))
}

#[tauri::command]
pub fn update_social_account(
    state: State<'_, AppState>,
    input: crate::models::UpdateSocialAccountInput,
) -> Result<SocialAccount, String> {
    let updated = state.db.update_social_account(input)?;
    state.social.sync_keep_alive(&updated.id, updated.auto_sleep_mins);
    Ok(state.social.enrich_account(updated))
}

#[tauri::command]
pub fn delete_social_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let _ = state.social.sleep_account(&app, &id);
    if let Some(profile_key) = state.db.delete_social_account(&id)? {
        if let Ok(base) = app.path().app_local_data_dir() {
            let dir = base.join("social_profiles").join(profile_key);
            if dir.exists() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn activate_social(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    bounds: SocialBounds,
) -> Result<SocialAccount, String> {
    let social = state.social.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || social.activate(&app, &db, &account_id, bounds))
        .await
        .map_err(|e| format!("Social activation task failed: {e}"))?
}

#[tauri::command]
pub fn sync_social_bounds(
    app: AppHandle,
    state: State<'_, AppState>,
    bounds: SocialBounds,
) -> Result<(), String> {
    state.social.sync_bounds(&app, bounds)
}

#[tauri::command]
pub fn hide_all_social(
    app: AppHandle,
    state: State<'_, AppState>,
    clear_active: bool,
) -> Result<(), String> {
    state.social.hide_all(&app, clear_active);
    Ok(())
}

#[tauri::command]
pub fn set_social_overlay_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<(), String> {
    state.social.set_overlay_paused(&app, paused);
    Ok(())
}

#[tauri::command]
pub fn social_nav_action(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    action: String,
    target_url: Option<String>,
) -> Result<(), String> {
    state
        .social
        .navigate_action(&app, &account_id, &action, target_url)
}

#[tauri::command]
pub fn set_social_muted(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    muted: bool,
) -> Result<(), String> {
    state.social.set_muted(&app, &state.db, &account_id, muted)
}

#[tauri::command]
pub fn set_social_sleep_mins(
    state: State<'_, AppState>,
    account_id: String,
    mins: i64,
) -> Result<(), String> {
    let clamped = mins.clamp(0, 240);
    state.db.set_social_sleep_mins(&account_id, clamped)?;
    state.social.sync_keep_alive(&account_id, clamped);
    Ok(())
}

#[tauri::command]
pub async fn sleep_social_account(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<(), String> {
    let social = state.social.clone();
    tokio::task::spawn_blocking(move || social.sleep_account(&app, &account_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sleep_all_social(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let social = state.social.clone();
    tokio::task::spawn_blocking(move || social.sleep_all(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_social_session(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<(), String> {
    let social = state.social.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || social.clear_session(&app, &db, &account_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_focus_shield(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let actual = state.social.set_focus_shield(&app, enabled);
    state.automations.emit_pulse_event(
        "focus_shield_toggled",
        json!({ "enabled": actual }),
    );
    Ok(actual)
}

#[tauri::command]
pub fn get_focus_shield(state: State<'_, AppState>) -> bool {
    state.social.is_focus_shield_active()
}

// ============================================================
// NATIVE RUST MCP ENGINE & AI COMMAND DRAWER
// ============================================================

#[tauri::command]
pub async fn list_mcp_servers(state: State<'_, AppState>) -> Result<Vec<McpServerConfig>, String> {
    let servers = state.db.list_mcp_servers()?;
    Ok(state.mcp.enrich_servers(servers).await)
}

#[tauri::command]
pub async fn upsert_mcp_server(
    state: State<'_, AppState>,
    input: UpsertMcpServerInput,
) -> Result<McpServerConfig, String> {
    let saved = state.db.upsert_mcp_server(input)?;
    let fallback = saved.clone();
    Ok(state
        .mcp
        .enrich_servers(vec![saved])
        .await
        .into_iter()
        .next()
        .unwrap_or(fallback))
}

#[tauri::command]
pub async fn delete_mcp_server(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.mcp.disconnect_server(&id).await;
    state.db.delete_mcp_server(&id)
}

#[tauri::command]
pub async fn import_mcp_json(
    state: State<'_, AppState>,
    raw_json: String,
) -> Result<Vec<McpServerConfig>, String> {
    let imported = state.db.import_mcp_servers_json(&raw_json)?;
    Ok(state.mcp.enrich_servers(imported).await)
}

#[tauri::command]
pub async fn connect_mcp_server(
    state: State<'_, AppState>,
    id: String,
) -> Result<McpServerConfig, String> {
    state.mcp.connect_server(&state.db, &id).await
}

#[tauri::command]
pub async fn disconnect_mcp_server(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.mcp.disconnect_server(&id).await;
    Ok(())
}

#[tauri::command]
pub async fn list_mcp_tools(state: State<'_, AppState>) -> Result<Vec<McpToolInfo>, String> {
    Ok(state.mcp.list_all_tools().await)
}

#[tauri::command]
pub async fn list_mcp_resources(state: State<'_, AppState>) -> Result<Vec<McpResourceInfo>, String> {
    Ok(state.mcp.list_all_resources().await)
}

#[tauri::command]
pub async fn list_mcp_prompts(state: State<'_, AppState>) -> Result<Vec<McpPromptInfo>, String> {
    Ok(state.mcp.list_all_prompts().await)
}

#[tauri::command]
pub async fn call_mcp_tool(
    state: State<'_, AppState>,
    server_id: String,
    tool_name: String,
    arguments: Value,
) -> Result<Value, String> {
    state.mcp.call_tool(&server_id, &tool_name, arguments).await
}

#[tauri::command]
pub async fn read_mcp_resource(
    state: State<'_, AppState>,
    server_id: String,
    uri: String,
) -> Result<Value, String> {
    state.mcp.read_resource(&server_id, &uri).await
}

#[tauri::command]
pub async fn get_mcp_prompt(
    state: State<'_, AppState>,
    server_id: String,
    name: String,
    arguments: Value,
) -> Result<Value, String> {
    state.mcp.get_prompt(&server_id, &name, arguments).await
}

#[tauri::command]
pub async fn list_mcp_logs(state: State<'_, AppState>) -> Result<Vec<McpLogEntry>, String> {
    Ok(state.mcp.list_logs().await)
}

#[tauri::command]
pub async fn clear_mcp_logs(state: State<'_, AppState>) -> Result<(), String> {
    state.mcp.clear_logs().await;
    Ok(())
}

#[tauri::command]
pub fn get_builtin_mcp_status(state: State<'_, AppState>) -> BuiltInMcpStatus {
    state.mcp.builtin_status()
}

#[tauri::command]
pub async fn toggle_builtin_mcp_server(
    state: State<'_, AppState>,
    enabled: bool,
    port: Option<u16>,
) -> Result<BuiltInMcpStatus, String> {
    let target_port = port.unwrap_or_else(|| {
        state
            .db
            .get_setting("mcp_server_port")
            .ok()
            .flatten()
            .and_then(|s| s.parse().ok())
            .unwrap_or(41937)
    });
    state
        .db
        .set_setting("mcp_server_enabled", if enabled { "true" } else { "false" })?;
    state
        .db
        .set_setting("mcp_server_port", &target_port.to_string())?;
    if enabled {
        state
            .mcp
            .start_builtin_http_server(state.db.clone(), target_port)
            .await
    } else {
        state.mcp.stop_builtin_http_server().await;
        Ok(state.mcp.builtin_status())
    }
}

#[tauri::command]
pub async fn ai_chat(
    state: State<'_, AppState>,
    request: AiChatRequest,
) -> Result<AiChatMessage, String> {
    run_ai_command(&state.db, &state.mcp, &state.llm, request).await
}

#[tauri::command]
pub async fn ai_chat_stream(
    app: AppHandle,
    state: State<'_, AppState>,
    request: AiChatRequest,
) -> Result<AiChatMessage, String> {
    state.voice.set_ai_turn_in_flight(true);
    let res = run_ai_command_streaming(
        app.clone(),
        &state.db,
        &state.mcp,
        &state.llm,
        Some(&state.voice),
        request,
    )
    .await;
    state.voice.set_ai_turn_in_flight(false);
    // Recover from "thinking" ONLY when no newer AI turn is active and no TTS is speaking/queued!
    if !state.voice.is_ai_turn_in_flight() && (res.is_err() || !state.voice.is_speaking_or_queued()) {
        state.voice.recover_from_thinking(&app, &state.db);
    }
    res
}

#[tauri::command]
pub fn stop_ai_stream(app: AppHandle, state: State<'_, AppState>) {
    state.llm.cancel_active_stream();
    state.voice.interrupt_speech(&app, &state.db, None);
}

// ============================================================
// LOCAL GPU LLM ENGINE (8GB VRAM OPTIMIZED)
// ============================================================

#[tauri::command]
pub async fn get_local_llm_status(state: State<'_, AppState>) -> Result<LocalLlmStatus, String> {
    let llm = state.llm.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || llm.status(&db))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_ai_pc_telemetry(
    state: State<'_, AppState>,
) -> Result<AiPcTelemetrySnapshot, String> {
    let llm = state.llm.clone();
    let tel = state.telemetry.clone();
    let meta = llm.llama_runtime_meta();
    let llama_pid = meta.pid;
    let engine_state = meta.state;
    let active_model_name = meta.model_name;
    let active_backend = meta.backend;
    let gpu_layers_used = meta.gpu_layers_used;
    let srv_ctx = meta.ctx_size;
    let live_ai = llm.live_ai_state();
    let slot_processing = if engine_state == "ready" {
        llm.probe_slot_processing().await
    } else {
        None
    };

    let llm_probe = llm.clone();
    let (pc_stats, gpu) = tokio::task::spawn_blocking(move || {
        let pc = tel.pc_and_llama_stats(llama_pid);
        let g = llm_probe.probe_live_gpu_metrics();
        (pc, g)
    })
    .await
    .map_err(|e| e.to_string())?;

    let elapsed_ms = live_ai
        .started_at
        .map(|s| s.elapsed().as_millis() as u64)
        .unwrap_or(0);
    let last_chunk_age_ms = live_ai
        .last_activity_at
        .map(|s| s.elapsed().as_millis() as u64)
        .unwrap_or(0);
    let is_active = live_ai.phase != "idle";
    let stall_warning = is_active && last_chunk_age_ms >= 9000 && gpu.gpu_util_pct <= 2;

    Ok(AiPcTelemetrySnapshot {
        sys_cpu_pct: pc_stats.0,
        sys_ram_used_gb: pc_stats.1,
        sys_ram_total_gb: pc_stats.2,
        sys_ram_pct: pc_stats.3,
        pulse_ram_mb: pc_stats.4,
        webview_ram_mb: pc_stats.5,
        llama_ram_mb: pc_stats.6,
        llama_cpu_pct: pc_stats.7,
        llama_pid,
        gpu_name: gpu.gpu_name,
        vendor: gpu.vendor,
        gpu_util_pct: gpu.gpu_util_pct,
        gpu_mem_ctrl_pct: gpu.gpu_mem_ctrl_pct,
        vram_used_mb: gpu.vram_used_mb,
        vram_free_mb: gpu.vram_free_mb,
        vram_total_mb: gpu.vram_total_mb,
        temperature_c: gpu.temperature_c,
        power_draw_w: gpu.power_draw_w,
        power_limit_w: gpu.power_limit_w,
        gpu_clock_mhz: gpu.gpu_clock_mhz,
        cuda_version: gpu.cuda_version,
        engine_state,
        active_model_name,
        active_backend,
        gpu_layers_used,
        phase: live_ai.phase,
        phase_detail: live_ai.phase_detail,
        active_tool: live_ai.active_tool,
        round: live_ai.round,
        max_rounds: live_ai.max_rounds,
        tok_per_sec: live_ai.tok_per_sec,
        peak_tok_per_sec: live_ai.peak_tok_per_sec,
        ttft_ms: live_ai.ttft_ms,
        generated_tokens: live_ai.generated_tokens,
        prompt_tokens: live_ai.prompt_tokens,
        ctx_size: if live_ai.ctx_size > 0 { live_ai.ctx_size } else { srv_ctx },
        elapsed_ms,
        last_chunk_age_ms,
        stall_warning,
        stalls_recovered: live_ai.stalls_recovered,
        tools_executed: live_ai.tools_executed,
        slot_processing,
        kv_cached_tokens: live_ai.kv_cached_tokens,
        retrieval_ms: live_ai.retrieval_ms,
        reasoning_tier: live_ai.reasoning_tier,
        cache_hit: live_ai.cache_hit,
        fast_path: live_ai.fast_path,
        spec_accelerator: llm.active_spec_accelerator(),
    })
}

#[tauri::command]
pub async fn benchmark_local_llm_runtime(
    state: State<'_, AppState>,
) -> Result<crate::models::LlmRuntimeBenchmark, String> {
    let t_ret = std::time::Instant::now();
    let _ = state.brain.search_memory("priority tasks storyboard trends", None, 5);
    let retrieval_ms = t_ret.elapsed().as_secs_f64() * 1000.0;
    state
        .llm
        .benchmark_active_runtime(&state.db, retrieval_ms)
        .await
}

#[tauri::command]
pub async fn restart_local_llm_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalLlmStatus, String> {
    state.llm.cancel_active_stream();
    state.llm.finish_inference();
    let active_id = state.llm.active_model_id().or_else(|| {
        state
            .llm
            .list_models(&state.db)
            .into_iter()
            .find(|m| m.downloaded)
            .map(|m| m.id)
    });
    state.llm.stop_server();
    let _ = app.emit("pulse://llm-status-changed", ());
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    if let Some(mid) = active_id {
        state.llm.start_model(&app, &state.db, &mid).await
    } else {
        Ok(state.llm.status(&state.db))
    }
}

#[tauri::command]
pub fn list_local_llm_models(state: State<'_, AppState>) -> Vec<LocalLlmModel> {
    state.llm.list_models(&state.db)
}

#[tauri::command]
pub async fn update_local_llm_config(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateLocalLlmConfigInput,
) -> Result<LocalLlmConfig, String> {
    let llm = state.llm.clone();
    let db = state.db.clone();
    let updated = tokio::task::spawn_blocking(move || {
        let hw = llm.probe_hardware();
        db.update_local_llm_config(input, &hw.recommended_backend, hw.cpu_threads)
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("pulse://llm-status-changed", ());
    Ok(updated)
}

#[tauri::command]
pub async fn install_local_llm_engine(
    app: AppHandle,
    state: State<'_, AppState>,
    backend: String,
) -> Result<String, String> {
    let res = state.llm.install_engine(&app, &backend).await?;
    let _ = state.db.set_setting("llm_backend", &backend);
    let _ = app.emit("pulse://llm-status-changed", ());
    Ok(res)
}

#[tauri::command]
pub async fn download_local_llm_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<String, String> {
    let model = state
        .llm
        .list_models(&state.db)
        .into_iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| format!("Model `{model_id}` not found"))?;
    state.llm.download_model(&app, &state.db, model).await
}

#[tauri::command]
pub async fn download_hf_gguf(
    app: AppHandle,
    state: State<'_, AppState>,
    repo_id: String,
    file_name: String,
    download_url: String,
    size_bytes: u64,
) -> Result<String, String> {
    let model = make_custom_model_record(&repo_id, &file_name, &download_url, size_bytes);
    state.llm.download_model(&app, &state.db, model).await
}

#[tauri::command]
pub fn cancel_local_llm_download(state: State<'_, AppState>, id: String) {
    state.llm.cancel_download(&id);
}

#[tauri::command]
pub fn delete_local_llm_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<(), String> {
    state.llm.delete_model(&state.db, &model_id)?;
    let _ = app.emit("pulse://llm-status-changed", ());
    Ok(())
}

#[tauri::command]
pub fn import_local_gguf_file(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<LocalLlmModel, String> {
    let p = std::path::Path::new(file_path.trim());
    if !p.exists() || !p.is_file() {
        return Err(format!("GGUF file not found: {file_path}"));
    }
    let fname = p
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid file path".to_string())?;
    let bytes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let mut rec = make_custom_model_record("local-disk", fname, "", bytes);
    rec.downloaded = true;
    rec.local_path = Some(p.to_string_lossy().to_string());
    rec.partial_bytes = bytes;
    rec.description = format!("Imported from {}", p.display());
    state.db.upsert_custom_llm_model(&rec)?;
    let _ = app.emit("pulse://llm-status-changed", ());
    Ok(rec)
}

#[tauri::command]
pub async fn start_local_llm_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<LocalLlmStatus, String> {
    // Pre-flight VRAM Guard: if loading a large GPU model while VRAM is tight, automatically
    // hibernate idle Social & Browser WebViews first so 100% of model layers stay in dedicated VRAM
    // (preventing the 4 tok/s WDDM / partial CPU offload cliff — cookies & logins stay 100% persistent!).
    let target_model_mb = state
        .llm
        .list_models(&state.db)
        .into_iter()
        .find(|m| m.id == model_id)
        .map(|m| m.size_bytes as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);
    if target_model_mb >= 2800.0 {
        let gpu = state.llm.probe_live_gpu_metrics_fresh();
        if gpu.vendor == "nvidia"
            && gpu.vram_total_mb > 0
            && (gpu.vram_free_mb as f64) < target_model_mb + 1100.0
        {
            let _ = state.social.sleep_all(&app);
            let _ = state.browser.sleep_all(&app);
            tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        }
    }
    state.llm.start_model(&app, &state.db, &model_id).await
}

#[tauri::command]
pub async fn boost_local_llm_vram(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalLlmStatus, String> {
    // Reclaim BOTH Social & Browser WebView2 GPU compositor VRAM first, then reload at 100% GPU layers
    let _ = state.social.sleep_all(&app);
    let _ = state.browser.sleep_all(&app);
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    let active_id = state.llm.active_model_id().or_else(|| {
        state
            .llm
            .list_models(&state.db)
            .into_iter()
            .find(|m| m.downloaded)
            .map(|m| m.id)
    });
    if let Some(mid) = active_id {
        state.llm.start_model(&app, &state.db, &mid).await
    } else {
        Ok(state.llm.status(&state.db))
    }
}

#[tauri::command]
pub fn stop_local_llm_model(app: AppHandle, state: State<'_, AppState>) -> LocalLlmStatus {
    state.llm.stop_server();
    let _ = app.emit("pulse://llm-status-changed", ());
    state.llm.status(&state.db)
}

#[tauri::command]
pub async fn search_hf_gguf_models(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<HfModelSearchHit>, String> {
    state.llm.search_hf_models(&query).await
}

#[tauri::command]
pub async fn list_hf_repo_ggufs(
    state: State<'_, AppState>,
    repo_id: String,
) -> Result<Vec<HfRepoGgufFile>, String> {
    state.llm.list_hf_repo_ggufs(&repo_id).await
}

#[tauri::command]
pub fn list_ai_sessions(state: State<'_, AppState>) -> Result<Vec<AiChatSession>, String> {
    state.db.list_ai_sessions()
}

#[tauri::command]
pub fn save_ai_session(
    state: State<'_, AppState>,
    id: Option<String>,
    title: String,
    messages: Vec<AiChatMessage>,
) -> Result<AiChatSession, String> {
    state.db.upsert_ai_session(id, &title, &messages)
}

#[tauri::command]
pub fn delete_ai_session(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_ai_session(&id)
}

#[tauri::command]
pub async fn get_live_ai_context_preview(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.brain.assemble_prompt_context("", 0).await)
}

// ============================================================
// SETTINGS, KEYCHAIN, TELEMETRY HUD & WINDOW CONTROLS
// ============================================================

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        let mut s = db.get_app_settings(has_ai_api_key())?;
        s.has_api_key = has_provider_api_key(&s.ai_provider);
        Ok(s)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateSettingsInput,
) -> Result<AppSettings, String> {
    let new_hotkey = input.global_hotkey.clone();
    let new_mcp_port = input.mcp_server_port;
    let new_mcp_enabled = input.mcp_server_enabled;

    let mut updated = state.db.update_app_settings(input, has_ai_api_key())?;
    updated.has_api_key = has_provider_api_key(&updated.ai_provider);

    if let Some(hk) = new_hotkey {
        sync_all_global_hotkeys(&app, &hk, &state.db, &state.automations, &state.voice);
    }
    if new_mcp_port.is_some() || new_mcp_enabled.is_some() {
        if updated.mcp_server_enabled {
            let _ = state
                .mcp
                .start_builtin_http_server(state.db.clone(), updated.mcp_server_port)
                .await;
        } else {
            state.mcp.stop_builtin_http_server().await;
        }
    }
    Ok(updated)
}

#[tauri::command]
pub fn save_api_key(secret: String, provider: Option<String>) -> Result<bool, String> {
    if let Some(ref p) = provider {
        save_provider_api_key(p, &secret)?;
        Ok(has_provider_api_key(p))
    } else {
        save_ai_api_key(&secret)?;
        Ok(has_ai_api_key())
    }
}

#[tauri::command]
pub fn get_configured_ai_providers() -> Vec<String> {
    list_configured_ai_providers()
}

#[tauri::command]
pub async fn test_ai_provider_connection(
    state: State<'_, AppState>,
    provider: String,
    model: Option<String>,
    endpoint: Option<String>,
) -> Result<String, String> {
    crate::mcp::ai::test_provider_connection(&state.db, &provider, model.as_deref(), endpoint.as_deref()).await
}

#[tauri::command]
pub async fn list_ai_provider_models(
    state: State<'_, AppState>,
    provider: String,
    endpoint: Option<String>,
) -> Result<Vec<String>, String> {
    crate::mcp::ai::list_provider_models(&state.db, &provider, endpoint.as_deref()).await
}

#[tauri::command]
pub async fn get_system_metrics(state: State<'_, AppState>) -> Result<SystemMetrics, String> {
    let total_social = state.db.count_social_accounts();
    let (social_active, social_sleeping) = state.social.counts(total_social);
    let (browser_active, browser_sleeping) = state.browser.counts();
    let active_wv = social_active + browser_active;
    let sleeping_wv = social_sleeping + browser_sleeping;
    let connected_mcp = state.mcp.connected_count().await;
    let telemetry = state.telemetry.clone();
    tokio::task::spawn_blocking(move || telemetry.snapshot(active_wv, sleeping_wv, connected_mcp))
        .await
        .map_err(|e| format!("Telemetry task failed: {e}"))
}

#[tauri::command]
pub fn window_minimize(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_window("main") {
        win.minimize().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn window_toggle_maximize(app: AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_window("main") {
        let is_max = win.is_maximized().unwrap_or(false);
        if is_max {
            win.unmaximize().map_err(|e| e.to_string())?;
            return Ok(false);
        } else {
            win.maximize().map_err(|e| e.to_string())?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[tauri::command]
pub async fn window_close(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let minimize_to_tray = state
        .db
        .get_setting("minimize_to_tray")
        .ok()
        .flatten()
        .map(|v| v == "true")
        .unwrap_or(true);
    if minimize_to_tray {
        // Hide window immediately, then hibernate social webviews off the UI thread for near-zero idle RAM
        if let Some(win) = app.get_window("main") {
            win.hide().map_err(|e| e.to_string())?;
        }
        let social = state.social.clone();
        let browser = state.browser.clone();
        let app_clone = app.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = social.sleep_for_tray(&app_clone);
            browser.hide_all(&app_clone);
        })
        .await;
        return Ok(());
    }
    if let Some(win) = app.get_window("main") {
        win.close().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn window_start_dragging(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_window("main") {
        win.start_dragging().map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ============================================================
// SOCIAL HUB UPGRADES: FEED BLOCKER, ZOOM, UA, INSTANT SNIP
// ============================================================

#[tauri::command]
pub fn set_social_feed_blocker(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    enabled: bool,
) -> Result<(), String> {
    state.social.set_feed_blocker(&app, &state.db, &account_id, enabled)
}

#[tauri::command]
pub fn set_social_zoom(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    zoom: f64,
) -> Result<(), String> {
    state.social.set_zoom(&app, &state.db, &account_id, zoom)
}

#[tauri::command]
pub async fn set_social_ua_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    mode: String,
) -> Result<SocialAccount, String> {
    let social = state.social.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || social.set_user_agent_mode(&app, &db, &account_id, &mode))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn capture_social_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    board_id: Option<String>,
    crop: Option<SocialBounds>,
) -> Result<StoryboardCard, String> {
    let asset = state
        .social
        .capture_social_frame(&app, &state.db, &state.vault, &account_id, crop)?;
    let target_board = match board_id.filter(|s| !s.trim().is_empty()) {
        Some(id) => id,
        None => state
            .db
            .list_storyboards()?
            .into_iter()
            .next()
            .map(|b| b.id)
            .ok_or_else(|| "No storyboard found".to_string())?,
    };
    let acc_name = state
        .db
        .get_social_account(&account_id)?
        .map(|a| a.name)
        .unwrap_or_else(|| "Social".to_string());
    let card = state.db.create_storyboard_card(CreateStoryboardCardInput {
        board_id: target_board,
        card_type: "image".to_string(),
        title: format!("{acc_name} Reference Snip"),
        x: None,
        y: None,
        width: Some(360.0),
        height: Some(290.0),
        asset_hash: Some(asset.hash),
        data_json: Some(serde_json::json!({ "source": acc_name })),
        annotations_json: None,
        duration_secs: Some(3.0),
    })?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(card)
}

// ============================================================
// STORYBOARDS, FLOATING CARDS, ASSET VAULT & ANIMATIC SYNC
// ============================================================

#[tauri::command]
pub fn list_storyboards(state: State<'_, AppState>) -> Result<Vec<Storyboard>, String> {
    state.db.list_storyboards()
}

#[tauri::command]
pub fn create_storyboard(
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    aspect_ratio: Option<String>,
) -> Result<Storyboard, String> {
    let sb = state.db.create_storyboard(&name, description, aspect_ratio)?;
    state.automations.emit_pulse_event(
        "storyboard_created",
        json!({ "board_id": sb.id, "name": sb.name }),
    );
    Ok(sb)
}

#[tauri::command]
pub fn delete_storyboard(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_storyboard(&id)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    let _ = app.emit(
        "pulse://external-data-mutated",
        json!({ "domain": "studio", "action": "delete_storyboard", "id": id }),
    );
    emit_sync(&app, "studio", "ui");
    Ok(())
}

#[tauri::command]
pub fn delete_all_storyboards(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let removed = state.db.delete_all_storyboards()?;
    let _ = app.emit("pulse://storyboard-updated", ());
    let _ = app.emit(
        "pulse://external-data-mutated",
        json!({ "domain": "studio", "action": "delete_all_storyboards", "count": removed }),
    );
    emit_sync(&app, "studio", "ui");
    Ok(removed)
}

#[tauri::command]
pub fn clear_storyboard_cards(
    app: AppHandle,
    state: State<'_, AppState>,
    board_id: String,
) -> Result<usize, String> {
    let removed = state.db.clear_storyboard_cards(&board_id)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    let _ = app.emit(
        "pulse://external-data-mutated",
        json!({ "domain": "studio", "action": "clear_storyboard_cards", "board_id": board_id, "count": removed }),
    );
    emit_sync(&app, "studio", "ui");
    Ok(removed)
}

#[tauri::command]
pub fn list_storyboard_cards(
    state: State<'_, AppState>,
    board_id: String,
) -> Result<Vec<StoryboardCard>, String> {
    state.db.list_storyboard_cards(&board_id)
}

#[tauri::command]
pub fn get_storyboard_card(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<StoryboardCard>, String> {
    state.db.get_storyboard_card(&id)
}

#[tauri::command]
pub fn create_storyboard_card(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateStoryboardCardInput,
) -> Result<StoryboardCard, String> {
    let card = state.db.create_storyboard_card(input)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    state.automations.emit_pulse_event(
        "storyboard_updated",
        json!({ "board_id": card.board_id, "card_id": card.id, "title": card.title }),
    );
    spawn_brain_reindex(&state.brain);
    Ok(card)
}

#[tauri::command]
pub fn update_storyboard_card(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateStoryboardCardInput,
) -> Result<StoryboardCard, String> {
    let card = state.db.update_storyboard_card(input)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    spawn_brain_reindex(&state.brain);
    Ok(card)
}

#[tauri::command]
pub fn delete_storyboard_card(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_storyboard_card(&id)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    spawn_brain_reindex(&state.brain);
    Ok(())
}

#[tauri::command]
pub fn reorder_storyboard_sequence(
    app: AppHandle,
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<(), String> {
    state.db.reorder_storyboard_sequence(&ordered_ids)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(())
}

#[tauri::command]
pub fn auto_layout_storyboard(
    app: AppHandle,
    state: State<'_, AppState>,
    board_id: String,
    connect_missing: Option<bool>,
) -> Result<serde_json::Value, String> {
    let (cards_arranged, edges_created) = state
        .db
        .auto_layout_storyboard(&board_id, connect_missing.unwrap_or(true))?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(serde_json::json!({
        "cards_arranged": cards_arranged,
        "edges_created": edges_created
    }))
}

#[tauri::command]
pub fn list_storyboard_edges(
    state: State<'_, AppState>,
    board_id: String,
) -> Result<Vec<StoryboardEdge>, String> {
    state.db.list_storyboard_edges(&board_id)
}

#[tauri::command]
pub fn create_storyboard_edge(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateStoryboardEdgeInput,
) -> Result<StoryboardEdge, String> {
    let edge = state.db.create_storyboard_edge(input)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(edge)
}

#[tauri::command]
pub fn update_storyboard_edge(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateStoryboardEdgeInput,
) -> Result<StoryboardEdge, String> {
    let edge = state.db.update_storyboard_edge(input)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(edge)
}

#[tauri::command]
pub fn delete_storyboard_edge(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_storyboard_edge(&id)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(())
}

#[tauri::command]
pub fn auto_connect_storyboard_sequence(
    app: AppHandle,
    state: State<'_, AppState>,
    board_id: String,
) -> Result<Vec<StoryboardEdge>, String> {
    let edges = state.db.auto_connect_storyboard_sequence(&board_id)?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(edges)
}

#[tauri::command]
pub fn sync_storyboard_to_tasks(
    app: AppHandle,
    state: State<'_, AppState>,
    board_id: String,
    horizon: String,
) -> Result<Vec<Task>, String> {
    let tasks = state.db.sync_storyboard_to_tasks(&board_id, &horizon)?;
    let _ = app.emit("pulse://external-data-mutated", ());
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(tasks)
}

#[tauri::command]
pub async fn ingest_asset_bytes(
    state: State<'_, AppState>,
    bytes: Vec<u8>,
    file_name: String,
    mime_type: Option<String>,
) -> Result<AssetRecord, String> {
    let vault = state.vault.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || {
        vault.ingest_bytes(&db, &bytes, &file_name, mime_type.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ingest_asset_path(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<AssetRecord, String> {
    let vault = state.vault.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || vault.ingest_local_file(&db, &file_path))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn get_video_engine_status(
    state: State<'_, AppState>,
) -> Result<VideoEngineStatus, String> {
    let db = state.db.clone();
    let llm = state.llm.clone();
    let vault = state.vault.clone();
    tokio::task::spawn_blocking(move || crate::video::video_engine_status(&db, &llm, &vault))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn analyze_video_asset(
    app: AppHandle,
    state: State<'_, AppState>,
    path_or_hash: String,
    board_id: Option<String>,
    card_id: Option<String>,
    creative_goal: Option<String>,
    platforms: Option<Vec<String>>,
    allow_cloud: Option<bool>,
) -> Result<VideoAnalysisResult, String> {
    let result = state
        .automations
        .analyze_video_via_engine(
            &path_or_hash,
            board_id,
            card_id,
            creative_goal,
            platforms.unwrap_or_default(),
            allow_cloud.unwrap_or(true),
        )
        .await?;
    let _ = app.emit("pulse://storyboard-updated", ());
    let _ = app.emit("pulse://external-data-mutated", ());
    emit_sync(&app, "storyboard", "video_analyzed");
    Ok(result)
}

#[tauri::command]
pub fn list_video_analyses(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<VideoAnalysisResult>, String> {
    state.db.list_video_analyses(limit.unwrap_or(30))
}

#[tauri::command]
pub fn get_video_analysis(
    state: State<'_, AppState>,
    asset_hash: String,
) -> Result<Option<VideoAnalysisResult>, String> {
    state.db.get_video_analysis_by_hash(&asset_hash)
}

#[tauri::command]
pub fn spawn_video_beats_to_board(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_hash: String,
    board_id: String,
) -> Result<Vec<StoryboardCard>, String> {
    let analysis = state
        .db
        .get_video_analysis_by_hash(&asset_hash)?
        .ok_or_else(|| format!("No video analysis found for `{asset_hash}`"))?;
    let existing = state.db.list_storyboard_cards(&board_id)?;
    let start_y = existing
        .iter()
        .map(|c| c.y + c.height)
        .fold(40.0_f64, f64::max)
        + 40.0;

    let mut created: Vec<StoryboardCard> = Vec::new();
    let mut prev_id: Option<String> = None;

    // 1. Spawn dominant color palette card
    if !analysis.palette_hex.is_empty() {
        let pal = state.db.create_storyboard_card(CreateStoryboardCardInput {
            board_id: board_id.clone(),
            card_type: "palette".to_string(),
            title: format!("Film Palette · {}", analysis.file_name),
            x: Some(80.0),
            y: Some(start_y),
            width: Some(290.0),
            height: Some(230.0),
            asset_hash: None,
            data_json: Some(json!({
                "colors": analysis.palette_hex,
                "source_video": analysis.asset_hash
            })),
            annotations_json: None,
            duration_secs: Some(2.0),
        })?;
        created.push(pal);
    }

    // 2. Spawn auto-wired beat cards with extracted keyframes
    for (idx, beat) in analysis.storyboard_beats.iter().enumerate() {
        let col = (idx % 3) as f64;
        let row = (idx / 3) as f64;
        let card = state.db.create_storyboard_card(CreateStoryboardCardInput {
            board_id: board_id.clone(),
            card_type: "script".to_string(),
            title: format!("{} · {}", beat.title, beat.timecode),
            x: Some(410.0 + col * 360.0),
            y: Some(start_y + row * 280.0),
            width: Some(330.0),
            height: Some(245.0),
            asset_hash: beat.keyframe_hash.clone(),
            data_json: Some(json!({
                "sceneNumber": format!("{:02}", beat.beat_index),
                "shotType": beat.shot_type,
                "cameraMove": beat.camera_move,
                "visual": beat.visual_direction,
                "dialogue": beat.dialogue_vo,
                "timecode": beat.timecode,
                "status": "scripted",
                "source_video": analysis.asset_hash
            })),
            annotations_json: None,
            duration_secs: Some(beat.duration_secs.max(1.0)),
        })?;
        if let Some(ref from_id) = prev_id {
            let _ = state.db.create_storyboard_edge(CreateStoryboardEdgeInput {
                board_id: board_id.clone(),
                from_card_id: from_id.clone(),
                to_card_id: card.id.clone(),
                from_anchor: Some("right".to_string()),
                to_anchor: Some("left".to_string()),
                label: Some(beat.camera_move.clone()),
                color: Some("#6366F1".to_string()),
                style: Some("animated".to_string()),
            });
        }
        prev_id = Some(card.id.clone());
        created.push(card);
    }

    let _ = app.emit("pulse://storyboard-updated", ());
    emit_sync(&app, "storyboard", "video_beats_spawned");
    Ok(created)
}

#[tauri::command]
pub async fn run_storyboard_pipeline(
    app: AppHandle,
    state: State<'_, AppState>,
    board_id: String,
    create_drafts: Option<bool>,
) -> Result<Value, String> {
    let db = state.db.clone();
    let drafts = create_drafts.unwrap_or(true);
    let out = tokio::task::spawn_blocking(move || {
        crate::mcp::server::run_storyboard_treatment_sync(&db, &board_id, drafts)
    })
    .await
    .map_err(|e| e.to_string())??;
    emit_sync(&app, "all", "storyboard_executed");
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(out)
}

#[tauri::command]
pub async fn trigger_video_automation(
    state: State<'_, AppState>,
    path_or_hash: String,
    file_name: Option<String>,
    board_id: Option<String>,
    card_id: Option<String>,
    automation_id: Option<String>,
) -> Result<AutomationRun, String> {
    let _ = state.db.ensure_studio_video_automation_seeded();
    let target_auto = automation_id
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "auto-video-to-social-studio".to_string());

    // If path_or_hash matches a vault asset, pass both asset_hash & file_path
    let (asset_hash, file_path, resolved_name) = if let Ok(Some(asset)) = state.db.get_asset(&path_or_hash) {
        (asset.hash, asset.file_path, file_name.unwrap_or(asset.file_name))
    } else {
        let asset = state.vault.ingest_local_file(&state.db, &path_or_hash)?;
        (asset.hash, asset.file_path, file_name.unwrap_or(asset.file_name))
    };

    let payload = json!({
        "asset_hash": asset_hash,
        "file_path": file_path,
        "file_name": resolved_name,
        "board_id": board_id,
        "card_id": card_id,
        "source": "studio_video_pipeline"
    });
    state
        .automations
        .execute_automation(&target_auto, payload, false)
        .await
}

#[tauri::command]
pub fn ingest_clipboard_image_to_board(
    app: AppHandle,
    state: State<'_, AppState>,
    board_id: Option<String>,
    title: Option<String>,
) -> Result<StoryboardCard, String> {
    let asset = ingest_clipboard_image_now(&state.db, &state.vault)?;
    let target_board = match board_id.filter(|s| !s.trim().is_empty()) {
        Some(id) => id,
        None => state
            .db
            .list_storyboards()?
            .into_iter()
            .next()
            .map(|b| b.id)
            .ok_or_else(|| "No storyboard exists".to_string())?,
    };
    let card = state.db.create_storyboard_card(CreateStoryboardCardInput {
        board_id: target_board,
        card_type: "image".to_string(),
        title: title
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Clipboard Screenshot".to_string()),
        x: None,
        y: None,
        width: Some(360.0),
        height: Some(280.0),
        asset_hash: Some(asset.hash),
        data_json: Some(serde_json::json!({ "source": "clipboard" })),
        annotations_json: None,
        duration_secs: Some(3.0),
    })?;
    let _ = app.emit("pulse://storyboard-updated", ());
    Ok(card)
}

#[tauri::command]
pub fn list_assets(state: State<'_, AppState>) -> Result<Vec<AssetRecord>, String> {
    state.db.list_assets()
}

// ============================================================
// CLIPBOARD HISTORY VAULT, WORKSPACE PRESETS, DRAFTS, MACROS
// ============================================================

#[tauri::command]
pub fn list_clipboard_items(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ClipboardItem>, String> {
    state.db.list_clipboard_items(limit.unwrap_or(80))
}

#[tauri::command]
pub fn toggle_clipboard_pin(
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<(), String> {
    state.db.toggle_clipboard_pin(&id, pinned)
}

#[tauri::command]
pub fn delete_clipboard_item(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_clipboard_item(&id)
}

#[tauri::command]
pub fn clear_unpinned_clipboard(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_unpinned_clipboard()
}

#[tauri::command]
pub fn copy_text_to_clipboard(text: String) -> Result<(), String> {
    write_clipboard_text(&text)
}

#[tauri::command]
pub fn list_workspace_presets(state: State<'_, AppState>) -> Result<Vec<WorkspacePreset>, String> {
    state.db.list_workspace_presets()
}

#[tauri::command]
pub fn upsert_workspace_preset(
    state: State<'_, AppState>,
    input: UpsertWorkspacePresetInput,
) -> Result<WorkspacePreset, String> {
    state.db.upsert_workspace_preset(input)
}

#[tauri::command]
pub fn delete_workspace_preset(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_workspace_preset(&id)
}

#[tauri::command]
pub fn list_content_drafts(state: State<'_, AppState>) -> Result<Vec<ContentDraft>, String> {
    state.db.list_content_drafts()
}

#[tauri::command]
pub fn upsert_content_draft(
    state: State<'_, AppState>,
    input: UpsertContentDraftInput,
) -> Result<ContentDraft, String> {
    let is_new = input.id.is_none();
    let draft = state.db.upsert_content_draft(input)?;
    if is_new {
        state.automations.emit_pulse_event(
            "caption_draft_added",
            json!({
                "draft_id": draft.id,
                "title": draft.title,
                "platform": draft.platform,
            }),
        );
    }
    spawn_brain_reindex(&state.brain);
    Ok(draft)
}

#[tauri::command]
pub fn delete_content_draft(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_content_draft(&id)?;
    spawn_brain_reindex(&state.brain);
    Ok(())
}

#[tauri::command]
pub fn list_mcp_macros(state: State<'_, AppState>) -> Result<Vec<McpMacro>, String> {
    state.db.list_mcp_macros()
}

#[tauri::command]
pub fn upsert_mcp_macro(
    state: State<'_, AppState>,
    input: UpsertMcpMacroInput,
) -> Result<McpMacro, String> {
    state.db.upsert_mcp_macro(input)
}

#[tauri::command]
pub fn delete_mcp_macro(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_mcp_macro(&id)
}

#[tauri::command]
pub async fn run_mcp_macro(
    state: State<'_, AppState>,
    id: String,
) -> Result<McpMacroRunResult, String> {
    execute_mcp_macro(&state.db, &state.mcp, &id).await
}

// ============================================================
// FLOATING QUICK-CAPTURE, PUREREF POP-OUTS, BACKUPS & SECRETS
// ============================================================

#[tauri::command]
pub async fn toggle_quick_capture_bar(app: AppHandle) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || pulse_windows::toggle_quick_capture_window(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn hide_quick_capture_bar(app: AppHandle) {
    pulse_windows::hide_quick_capture_window(&app);
}

#[tauri::command]
pub async fn open_popout_card(
    app: AppHandle,
    state: State<'_, AppState>,
    card_id: String,
) -> Result<String, String> {
    let card = state
        .db
        .get_storyboard_card(&card_id)?
        .ok_or_else(|| format!("Card not found: {card_id}"))?;
    tokio::task::spawn_blocking(move || {
        pulse_windows::open_popout_card_window(
            &app,
            &card.id,
            &card.title,
            card.width + 40.0,
            card.height + 64.0,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn set_popout_opacity(app: AppHandle, label: String, opacity: f64) -> Result<(), String> {
    pulse_windows::set_popout_opacity(&app, &label, opacity)
}

#[tauri::command]
pub fn set_popout_click_through(app: AppHandle, label: String, enabled: bool) -> Result<(), String> {
    pulse_windows::set_popout_click_through(&app, &label, enabled)
}

#[tauri::command]
pub fn restore_all_popouts_clickable(app: AppHandle) -> usize {
    pulse_windows::restore_all_popouts_clickable(&app)
}

#[tauri::command]
pub fn set_popout_always_on_top(app: AppHandle, label: String, pinned: bool) -> Result<(), String> {
    pulse_windows::set_popout_always_on_top(&app, &label, pinned)
}

#[tauri::command]
pub fn close_named_window(app: AppHandle, label: String) -> Result<(), String> {
    pulse_windows::close_named_window(&app, &label)
}

#[tauri::command]
pub fn start_dragging_named_window(app: AppHandle, label: String) -> Result<(), String> {
    pulse_windows::start_dragging_named_window(&app, &label)
}

#[tauri::command]
pub async fn create_backup_now(state: State<'_, AppState>) -> Result<BackupInfo, String> {
    let vault = state.vault.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || vault.create_backup_snapshot(&db))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupInfo>, String> {
    let vault = state.vault.clone();
    tokio::task::spawn_blocking(move || vault.list_backups())
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_workspace_zip(state: State<'_, AppState>) -> Result<String, String> {
    let vault = state.vault.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || vault.export_workspace_zip(&db))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn export_workspace_markdown(state: State<'_, AppState>) -> Result<String, String> {
    let vault = state.vault.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || vault.export_workspace_markdown(&db))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn save_named_secret(
    state: State<'_, AppState>,
    key_name: String,
    secret_value: String,
) -> Result<Vec<String>, String> {
    save_vault_secret(&state.db, &key_name, &secret_value)?;
    Ok(list_vault_secret_names(&state.db))
}

#[tauri::command]
pub fn list_named_secrets(state: State<'_, AppState>) -> Vec<String> {
    list_vault_secret_names(&state.db)
}

#[tauri::command]
pub fn get_named_secret(key_name: String) -> Option<String> {
    read_vault_secret(&key_name)
}

#[tauri::command]
pub fn emit_main_refresh(app: AppHandle) {
    let _ = app.emit("pulse://external-data-mutated", ());
    let _ = app.emit("pulse://storyboard-updated", ());
}

// ============================================================
// NATIVE RUST AUTOMATIONS ENGINE COMMANDS
// ============================================================

fn resync_automation_triggers(app: &AppHandle, state: &AppState) {
    state.automations.sync_folder_watchers();
    let main_hk = state
        .db
        .get_setting("global_hotkey")
        .ok()
        .flatten()
        .unwrap_or_else(|| "Ctrl+Shift+Space".to_string());
    sync_all_global_hotkeys(app, &main_hk, &state.db, &state.automations, &state.voice);
}

#[tauri::command]
pub fn get_app_version() -> String {
    UpdaterManager::current_version()
}

#[tauri::command]
pub async fn check_for_updates(
    app: AppHandle,
    state: State<'_, AppState>,
    notify: Option<bool>,
) -> Result<AppUpdateInfo, String> {
    state
        .updater
        .check(&app, notify.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn get_cached_update_info(state: State<'_, AppState>) -> Result<Option<AppUpdateInfo>, String> {
    Ok(state.updater.last_checked_info().await)
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .updater
        .install_pending(&app, &state.llm, &state.social, &state.browser)
        .await
}

// ============================================================
// PULSE BROWSER (NATIVE RUST WEBVIEW2 + AD-BLOCK + ANALYTICS SCRAPER)
// ============================================================

#[tauri::command]
pub fn browser_list_tabs(state: State<'_, AppState>) -> Vec<BrowserTab> {
    state.browser.list_tabs()
}

#[tauri::command]
pub fn browser_create_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    url: Option<String>,
    title: Option<String>,
    pinned: Option<bool>,
) -> Result<BrowserTab, String> {
    state.browser.create_tab(&app, url.as_deref(), title.as_deref(), pinned.unwrap_or(false))
}

#[tauri::command]
pub async fn browser_close_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<Vec<BrowserTab>, String> {
    let browser = state.browser.clone();
    tokio::task::spawn_blocking(move || browser.close_tab(&app, &tab_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn browser_duplicate_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<BrowserTab, String> {
    state.browser.duplicate_tab(&app, &tab_id)
}

#[tauri::command]
pub fn browser_toggle_pin_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<Vec<BrowserTab>, String> {
    state.browser.toggle_pin_tab(&app, &tab_id)
}

#[tauri::command]
pub async fn browser_activate_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    bounds: SocialBounds,
) -> Result<BrowserTab, String> {
    let browser = state.browser.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || browser.activate_tab(&app, &db, &tab_id, bounds))
        .await
        .map_err(|e| format!("Browser activation failed: {e}"))?
}

#[tauri::command]
pub async fn browser_navigate_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    input: String,
    bounds: Option<SocialBounds>,
) -> Result<BrowserTab, String> {
    let browser = state.browser.clone();
    let db = state.db.clone();
    tokio::task::spawn_blocking(move || browser.navigate_tab(&app, &db, &tab_id, &input, bounds))
        .await
        .map_err(|e| format!("Browser navigation failed: {e}"))?
}

#[tauri::command]
pub fn browser_nav_action(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    action: String,
) -> Result<(), String> {
    state.browser.nav_action(&app, &tab_id, &action)
}

#[tauri::command]
pub fn browser_sync_bounds(
    app: AppHandle,
    state: State<'_, AppState>,
    bounds: SocialBounds,
) -> Result<(), String> {
    state.browser.sync_bounds(&app, bounds)
}

#[tauri::command]
pub fn browser_hide_all(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.browser.hide_all(&app);
    Ok(())
}

#[tauri::command]
pub fn browser_set_overlay_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<(), String> {
    state.browser.set_overlay_paused(&app, paused);
    Ok(())
}

#[tauri::command]
pub fn browser_set_muted(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    muted: bool,
) -> Result<(), String> {
    state.browser.set_tab_muted(&app, &tab_id, muted)
}

#[tauri::command]
pub fn browser_set_zoom(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    zoom: f64,
) -> Result<(), String> {
    state.browser.set_tab_zoom(&app, &tab_id, zoom)
}

#[tauri::command]
pub fn browser_toggle_reader_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<bool, String> {
    state.browser.toggle_reader_mode(&app, &tab_id)
}

#[tauri::command]
pub fn browser_toggle_force_dark(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<bool, String> {
    state.browser.toggle_force_dark(&app, &tab_id)
}

#[tauri::command]
pub fn browser_find_in_page(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    query: String,
) -> Result<(), String> {
    state.browser.find_in_page(&app, &tab_id, &query)
}

#[tauri::command]
pub async fn browser_sleep_tab(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
) -> Result<(), String> {
    let browser = state.browser.clone();
    tokio::task::spawn_blocking(move || browser.sleep_tab(&app, &tab_id))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn browser_sleep_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<usize, String> {
    let browser = state.browser.clone();
    tokio::task::spawn_blocking(move || browser.sleep_all(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn browser_get_settings(state: State<'_, AppState>) -> BrowserSettings {
    state.browser.get_settings()
}

#[tauri::command]
pub fn browser_update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: BrowserSettings,
) -> Result<BrowserSettings, String> {
    state.browser.update_settings(&app, &state.db, settings)
}

#[tauri::command]
pub fn browser_get_adblock_stats(state: State<'_, AppState>) -> AdBlockStats {
    state.browser.adblock_stats()
}

#[tauri::command]
pub fn browser_list_bookmarks(state: State<'_, AppState>) -> Result<Vec<BrowserBookmark>, String> {
    state.db.list_browser_bookmarks()
}

#[tauri::command]
pub fn browser_upsert_bookmark(
    state: State<'_, AppState>,
    input: UpsertBookmarkInput,
) -> Result<BrowserBookmark, String> {
    state.db.upsert_browser_bookmark(input)
}

#[tauri::command]
pub fn browser_delete_bookmark(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_browser_bookmark(&id)
}

#[tauri::command]
pub fn browser_list_history(
    state: State<'_, AppState>,
    query: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<BrowserHistoryEntry>, String> {
    state.db.list_browser_history(query.as_deref(), limit.unwrap_or(50))
}

#[tauri::command]
pub fn browser_clear_history(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_browser_history()
}

#[tauri::command]
pub fn browser_list_scrape_recipes(state: State<'_, AppState>) -> Result<Vec<ScrapeRecipe>, String> {
    state.db.list_scrape_recipes()
}

#[tauri::command]
pub fn browser_upsert_scrape_recipe(
    state: State<'_, AppState>,
    input: UpsertScrapeRecipeInput,
) -> Result<ScrapeRecipe, String> {
    state.db.upsert_scrape_recipe(input)
}

#[tauri::command]
pub fn browser_delete_scrape_recipe(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_scrape_recipe(&id)
}

#[tauri::command]
pub async fn browser_scrape_page(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: Option<String>,
    url: Option<String>,
    selector: Option<String>,
    recipe_name: Option<String>,
) -> Result<ScrapeSnapshot, String> {
    let snap = state
        .browser
        .scrape_and_store(
            &app,
            &state.db,
            tab_id.as_deref(),
            url.as_deref(),
            selector.as_deref(),
            recipe_name.as_deref(),
        )
        .await?;
    spawn_brain_reindex(&state.brain);
    Ok(snap)
}

#[tauri::command]
pub fn browser_list_scrape_snapshots(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ScrapeSnapshot>, String> {
    state.db.list_scrape_snapshots(limit.unwrap_or(30))
}

#[tauri::command]
pub fn browser_delete_scrape_snapshot(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.delete_scrape_snapshot(&id)
}

#[tauri::command]
pub async fn browser_capture_screenshot(
    app: AppHandle,
    state: State<'_, AppState>,
    tab_id: String,
    board_id: Option<String>,
) -> Result<StoryboardCard, String> {
    let browser = state.browser.clone();
    let db = state.db.clone();
    let vault = state.vault.clone();
    let app_cap = app.clone();
    let tid = tab_id.clone();
    let asset = tokio::task::spawn_blocking(move || {
        browser.capture_tab_screenshot(&app_cap, &db, &vault, &tid)
    })
    .await
    .map_err(|e| e.to_string())??;

    let target_board = match board_id.filter(|s| !s.trim().is_empty()) {
        Some(b) => b,
        None => {
            let boards = state.db.list_storyboards()?;
            if let Some(first) = boards.first() {
                first.id.clone()
            } else {
                state
                    .db
                    .create_storyboard(
                        "Research Board",
                        Some("Captured from Pulse Browser".to_string()),
                        Some("16:9".to_string()),
                    )?
                    .id
            }
        }
    };
    let card = state.db.create_storyboard_card(CreateStoryboardCardInput {
        board_id: target_board,
        card_type: "image".to_string(),
        title: format!("Web Capture · {}", asset.file_name),
        x: Some(120.0),
        y: Some(120.0),
        width: Some(360.0),
        height: Some(240.0),
        duration_secs: Some(4.0),
        asset_hash: Some(asset.hash),
        data_json: Some(json!({ "source": "pulse_browser", "media_url": asset.media_url })),
        annotations_json: None,
    })?;
    let _ = app.emit("pulse://storyboard-updated", ());
    let _ = app.emit("pulse://external-data-mutated", ());
    Ok(card)
}

#[tauri::command]
pub fn list_automations(state: State<'_, AppState>) -> Result<Vec<Automation>, String> {
    state.db.list_automations()
}

// ============================================================
// AUTONOMOUS TREND INTELLIGENCE ENGINE
// ============================================================

#[tauri::command]
pub fn trends_get_dashboard(state: State<'_, AppState>) -> Result<TrendDashboardPayload, String> {
    state.trends.get_dashboard()
}

#[tauri::command]
pub async fn trends_run_sweep(
    app: AppHandle,
    state: State<'_, AppState>,
    source_ids: Option<Vec<String>>,
    run_ai_synthesis: Option<bool>,
    absorb_darwin: Option<bool>,
    ai_engine: Option<String>,
) -> Result<TrendDashboardPayload, String> {
    let settings = state.db.get_trend_settings();
    let res = state
        .trends
        .run_sweep(
            Some(&app),
            source_ids.as_deref(),
            run_ai_synthesis.unwrap_or(settings.auto_ai_synthesize),
            absorb_darwin.unwrap_or(settings.auto_absorb_darwin),
            ai_engine.as_deref(),
        )
        .await?;
    spawn_brain_reindex(&state.brain);
    Ok(res)
}

#[tauri::command]
pub async fn trends_synthesize_clusters(
    app: AppHandle,
    state: State<'_, AppState>,
    cluster_id: Option<String>,
    ai_engine: Option<String>,
) -> Result<Vec<TrendCluster>, String> {
    let res = state
        .trends
        .synthesize_clusters(Some(&app), cluster_id.as_deref(), ai_engine.as_deref())
        .await?;
    spawn_brain_reindex(&state.brain);
    Ok(res)
}

#[tauri::command]
pub fn trends_upsert_source(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpsertTrendSourceInput,
) -> Result<TrendSource, String> {
    let saved = state.db.upsert_trend_source(input)?;
    let _ = app.emit("pulse://trends-updated", ());
    Ok(saved)
}

#[tauri::command]
pub fn trends_delete_source(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_trend_source(&id)?;
    let _ = app.emit("pulse://trends-updated", ());
    Ok(())
}

#[tauri::command]
pub fn trends_update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: TrendSettings,
) -> Result<TrendSettings, String> {
    let saved = state.db.save_trend_settings(&settings)?;
    let _ = app.emit("pulse://trends-updated", ());
    Ok(saved)
}

#[tauri::command]
pub fn trends_clear_data(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_trend_data()?;
    let _ = app.emit("pulse://trends-updated", ());
    Ok(())
}

#[tauri::command]
pub fn trends_track_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    name: Option<String>,
    category: Option<String>,
) -> Result<TrendSource, String> {
    let clean = url.trim();
    if clean.is_empty() {
        return Err("URL is required".to_string());
    }
    let host = url::Url::parse(clean)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "Custom Source".to_string());
    let is_feed = clean.ends_with(".xml")
        || clean.ends_with("/feed")
        || clean.contains("rss")
        || clean.contains("atom");
    let saved = state.db.upsert_trend_source(UpsertTrendSourceInput {
        id: None,
        name: name.filter(|s| !s.trim().is_empty()).unwrap_or(host),
        source_type: if is_feed { "rss_atom" } else { "web_scrape" }.to_string(),
        category: Some(category.unwrap_or_else(|| "custom".to_string())),
        target: clean.to_string(),
        keywords_filter: Some(String::new()),
        enabled: Some(true),
        color: Some("#06B6D4".to_string()),
    })?;
    let _ = app.emit("pulse://trends-updated", ());
    Ok(saved)
}

// ============================================================
// DARWIN — EVOLVING CONSTELLATION KNOWLEDGE BRAIN
// ============================================================

#[tauri::command]
pub fn darwin_get_graph(state: State<'_, AppState>) -> Result<DarwinGraphPayload, String> {
    state.darwin.get_graph()
}

#[tauri::command]
pub async fn darwin_absorb_thought(
    app: AppHandle,
    state: State<'_, AppState>,
    input: DarwinAbsorbInput,
) -> Result<DarwinNode, String> {
    let star = state.darwin.absorb_thought(Some(&app), input).await?;
    spawn_brain_reindex(&state.brain);
    Ok(star)
}

#[tauri::command]
pub fn darwin_absorb_ecosystem(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Value, String> {
    let (absorbed, linked) = state.darwin.absorb_pulse_ecosystem(Some(&app))?;
    let gen = state.db.get_darwin_generation();
    let _ = state.darwin.rebuild_constellations(gen);
    let _ = app.emit("pulse://darwin-updated", ());
    Ok(json!({ "absorbed": absorbed, "synapses_forged": linked }))
}

#[tauri::command]
pub fn darwin_absorb_trend_cluster(
    app: AppHandle,
    state: State<'_, AppState>,
    cluster_id: String,
) -> Result<i64, String> {
    let clusters = state.db.list_trend_clusters(60)?;
    let target: Vec<TrendCluster> = clusters.into_iter().filter(|c| c.id == cluster_id).collect();
    if target.is_empty() {
        return Err("Trend cluster not found".to_string());
    }
    let added = state.darwin.absorb_trend_clusters(&target)?;
    let _ = app.emit("pulse://darwin-updated", ());
    Ok(added)
}

#[tauri::command]
pub fn darwin_update_node(
    app: AppHandle,
    state: State<'_, AppState>,
    input: DarwinUpdateNodeInput,
) -> Result<DarwinNode, String> {
    state.darwin.update_star(Some(&app), input)
}

#[tauri::command]
pub fn darwin_delete_node(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_darwin_node(&id)?;
    let _ = app.emit("pulse://darwin-updated", ());
    Ok(())
}

#[tauri::command]
pub fn darwin_touch_node(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.db.touch_darwin_node(&id, 0.06)
}

#[tauri::command]
pub fn darwin_link_nodes(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
    target_id: String,
    relation_type: Option<String>,
    evidence: Option<String>,
) -> Result<DarwinEdge, String> {
    let (edge, _) = state.db.upsert_darwin_edge(
        &source_id,
        &target_id,
        relation_type.as_deref().unwrap_or("manual"),
        0.85,
        evidence.as_deref().unwrap_or("Manually connected"),
    )?;
    let _ = app.emit("pulse://darwin-updated", ());
    Ok(edge)
}

#[tauri::command]
pub fn darwin_delete_edge(
    app: AppHandle,
    state: State<'_, AppState>,
    edge_id: String,
) -> Result<(), String> {
    state.db.delete_darwin_edge(&edge_id)?;
    let _ = app.emit("pulse://darwin-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn darwin_evolve(
    app: AppHandle,
    state: State<'_, AppState>,
    use_ai: Option<bool>,
    ai_engine: Option<String>,
) -> Result<DarwinEvolutionEvent, String> {
    let ev = state
        .darwin
        .evolve_brain(Some(&app), use_ai.unwrap_or(true), ai_engine.as_deref())
        .await?;
    spawn_brain_reindex(&state.brain);
    Ok(ev)
}

#[tauri::command]
pub async fn darwin_ask(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DarwinAskRequest,
) -> Result<DarwinAskResponse, String> {
    state.darwin.ask_darwin(Some(&app), request).await
}

#[tauri::command]
pub fn darwin_update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: DarwinSettings,
) -> Result<DarwinSettings, String> {
    let saved = state.db.save_darwin_settings(&settings)?;
    let _ = app.emit("pulse://darwin-updated", ());
    Ok(saved)
}

#[tauri::command]
pub fn darwin_discard_nodes(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
    permanent: Option<bool>,
) -> Result<DarwinDiscardResult, String> {
    state
        .darwin
        .discard_nodes(Some(&app), &ids, permanent.unwrap_or(false))
}

#[tauri::command]
pub fn darwin_clear_vault_scope(
    app: AppHandle,
    state: State<'_, AppState>,
    domain: Option<String>,
    folder: Option<String>,
    tier: Option<String>,
    permanent: Option<bool>,
) -> Result<DarwinDiscardResult, String> {
    state.darwin.clear_vault_scope(
        Some(&app),
        domain.as_deref(),
        folder.as_deref(),
        tier.as_deref(),
        permanent.unwrap_or(false),
    )
}

#[tauri::command]
pub fn darwin_restore_nodes(
    app: AppHandle,
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<i64, String> {
    state.darwin.restore_nodes(Some(&app), &ids)
}

#[tauri::command]
pub fn darwin_list_discarded(state: State<'_, AppState>) -> Result<Vec<DarwinNode>, String> {
    state.db.list_discarded_darwin_nodes()
}

#[tauri::command]
pub fn darwin_purge_trash(app: AppHandle, state: State<'_, AppState>) -> Result<i64, String> {
    state.darwin.purge_trash(Some(&app))
}

#[tauri::command]
pub fn darwin_cleanup_audit(state: State<'_, AppState>) -> Result<DarwinCleanupReport, String> {
    state.darwin.find_cleanup_candidates()
}

#[tauri::command]
pub fn darwin_auto_organize(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DarwinOrganizeResult, String> {
    state.darwin.auto_organize_vault(Some(&app))
}

#[tauri::command]
pub async fn darwin_run_deep_research(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DeepResearchRequest,
) -> Result<DeepResearchRun, String> {
    let run = state
        .research
        .run_deep_research(Some(&app), request)
        .await?;
    spawn_brain_reindex(&state.brain);
    Ok(run)
}

#[tauri::command]
pub fn darwin_list_research_runs(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<DeepResearchRun>, String> {
    state.db.list_research_runs(limit.unwrap_or(25))
}

#[tauri::command]
pub fn darwin_delete_research_run(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_research_run(&id)?;
    let _ = app.emit("pulse://research-updated", ());
    Ok(())
}

#[tauri::command]
pub async fn darwin_openclaw_status(
    state: State<'_, AppState>,
    gateway_url: Option<String>,
) -> Result<OpenClawStatus, String> {
    Ok(state
        .research
        .openclaw_status(gateway_url.as_deref())
        .await)
}

#[tauri::command]
pub async fn darwin_connect_openclaw_mcp(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<McpServerConfig, String> {
    let cfg = state.research.connect_openclaw_mcp().await?;
    let _ = app.emit("pulse://external-data-mutated", ());
    Ok(cfg)
}

#[tauri::command]
pub fn upsert_automation(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpsertAutomationInput,
) -> Result<Automation, String> {
    let saved = state.db.upsert_automation(input)?;
    resync_automation_triggers(&app, &state);
    let _ = app.emit("pulse://automations-changed", ());
    spawn_brain_reindex(&state.brain);
    Ok(saved)
}

#[tauri::command]
pub fn set_automation_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<Automation, String> {
    let saved = state.db.set_automation_enabled(&id, enabled)?;
    resync_automation_triggers(&app, &state);
    let _ = app.emit("pulse://automations-changed", ());
    Ok(saved)
}

#[tauri::command]
pub fn set_automation_strict_local(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    strict_local: bool,
) -> Result<Automation, String> {
    let saved = state.db.set_automation_strict_local(&id, strict_local)?;
    let _ = app.emit("pulse://automations-changed", ());
    Ok(saved)
}

#[tauri::command]
pub async fn set_gpu_idle_unload_mins(
    app: AppHandle,
    state: State<'_, AppState>,
    mins: u32,
) -> Result<AutomationEngineStatus, String> {
    state.automations.set_gpu_idle_unload_mins(mins)?;
    let _ = app.emit("pulse://automations-changed", ());
    Ok(state.automations.status().await)
}

#[tauri::command]
pub fn delete_automation(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_automation(&id)?;
    resync_automation_triggers(&app, &state);
    let _ = app.emit("pulse://automations-changed", ());
    spawn_brain_reindex(&state.brain);
    Ok(())
}

#[tauri::command]
pub async fn run_automation(
    state: State<'_, AppState>,
    id: String,
    payload: Option<Value>,
    dry_run: Option<bool>,
) -> Result<AutomationRun, String> {
    let trigger_payload = payload.unwrap_or_else(|| json!({ "source": "manual" }));
    state
        .automations
        .execute_automation(&id, trigger_payload, dry_run.unwrap_or(false))
        .await
}

#[tauri::command]
pub fn list_automation_runs(
    state: State<'_, AppState>,
    automation_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<AutomationRun>, String> {
    state
        .db
        .list_automation_runs(automation_id.as_deref(), limit.unwrap_or(50))
}

#[tauri::command]
pub fn clear_automation_runs(
    app: AppHandle,
    state: State<'_, AppState>,
    automation_id: Option<String>,
) -> Result<(), String> {
    state.db.clear_automation_runs(automation_id.as_deref())?;
    let _ = app.emit("pulse://automations-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn resolve_automation_approval(
    state: State<'_, AppState>,
    run_id: String,
    approved: bool,
    edited_payload: Option<Value>,
) -> Result<AutomationRun, String> {
    state
        .automations
        .resolve_approval(&run_id, approved, edited_payload)
        .await
}

#[tauri::command]
pub async fn get_automation_engine_status(
    state: State<'_, AppState>,
) -> Result<AutomationEngineStatus, String> {
    Ok(state.automations.status().await)
}

#[tauri::command]
pub fn emit_automation_event(
    state: State<'_, AppState>,
    event_type: String,
    payload: Option<Value>,
) {
    state
        .automations
        .emit_pulse_event(&event_type, payload.unwrap_or_else(|| json!({})));
}

// ============================================================
// PULSE OS COGNITIVE BRAIN, SEMANTIC MEMORY & CO-PILOT
// ============================================================

#[tauri::command]
pub fn report_ui_context(state: State<'_, AppState>, snapshot: UiContextSnapshot) {
    state.brain.update_ui_context(snapshot);
}

#[tauri::command]
pub async fn get_brain_status(state: State<'_, AppState>) -> Result<BrainStatus, String> {
    Ok(state.brain.status().await)
}

#[tauri::command]
pub async fn get_brain_manifesto(state: State<'_, AppState>) -> Result<String, String> {
    Ok(state.brain.build_manifesto().await)
}

#[tauri::command]
pub fn get_spatial_world_map(state: State<'_, AppState>) -> String {
    state.brain.build_spatial_world_map()
}

#[tauri::command]
pub fn list_action_ledger(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ActionLedgerEntry>, String> {
    state.db.list_action_ledger(limit.unwrap_or(30))
}

#[tauri::command]
pub fn clear_action_ledger(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_action_ledger()?;
    let _ = app.emit("pulse://action-ledger-updated", ());
    Ok(())
}

#[tauri::command]
pub fn list_recent_events(state: State<'_, AppState>) -> Vec<TimelineEvent> {
    state.brain.recent_events()
}

#[tauri::command]
pub fn search_semantic_memory(
    state: State<'_, AppState>,
    query: String,
    kinds: Option<Vec<String>>,
    top_k: Option<usize>,
) -> Result<Vec<SemanticMemoryHit>, String> {
    state
        .brain
        .search_memory(&query, kinds.as_deref(), top_k.unwrap_or(6).clamp(1, 25))
}

#[tauri::command]
pub async fn reindex_semantic_memory(state: State<'_, AppState>) -> Result<usize, String> {
    state.brain.reindex_all_memories().await
}

#[tauri::command]
pub async fn apply_automation_spec(
    app: AppHandle,
    state: State<'_, AppState>,
    spec_json: Value,
    open_in_builder: Option<bool>,
) -> Result<Automation, String> {
    let input = validate_automation_spec(&spec_json)?;
    let saved = state.db.upsert_automation(input)?;
    resync_automation_triggers(&app, &state);
    let _ = app.emit("pulse://automations-changed", ());
    spawn_brain_reindex(&state.brain);
    if open_in_builder.unwrap_or(true) {
        let _ = app.emit(
            "pulse:copilot_ui",
            json!({
                "command": "open_automation",
                "payload": { "automation_id": saved.id, "name": saved.name }
            }),
        );
    }
    Ok(saved)
}

#[tauri::command]
pub async fn resolve_mcp_elicitation(
    state: State<'_, AppState>,
    request_id: String,
    response: Value,
) -> Result<(), String> {
    state.mcp.resolve_elicitation(&request_id, response).await
}

#[tauri::command]
pub async fn copilot_build_automation(
    app: AppHandle,
    state: State<'_, AppState>,
    prompt: String,
    current_automation_id: Option<String>,
    auto_save: Option<bool>,
) -> Result<Value, String> {
    let trimmed = prompt.trim();
    if trimmed.is_empty() {
        return Err("Describe the automation you want to build or modify.".to_string());
    }

    let existing_ctx = current_automation_id
        .as_deref()
        .and_then(|id| state.db.get_automation(id).ok().flatten());

    let settings = state
        .db
        .get_app_settings(has_ai_api_key())
        .unwrap_or_else(|_| AppSettings {
            theme: "dark".into(),
            accent: "indigo".into(),
            motion_intensity: "snappy".into(),
            performance_mode: "full_potential".into(),
            global_hotkey: "Ctrl+Shift+Space".into(),
            default_sleep_mins: 15,
            focus_shield_auto: true,
            focus_sound_enabled: true,
            minimize_to_tray: true,
            reminder_notifications: true,
            auto_backup_hours: 12,
            mcp_server_port: 41937,
            mcp_server_enabled: true,
            ai_provider: "local".into(),
            ai_model: String::new(),
            ai_endpoint: String::new(),
            has_api_key: false,
        });

    let llm_available = if settings.ai_provider == "local" {
        state.llm.status(&state.db).state == "ready"
    } else {
        settings.has_api_key || settings.ai_provider == "ollama"
    };

    let mode = if auto_save.unwrap_or(false) {
        "save_and_open"
    } else {
        "preview"
    };

    if llm_available {
        let edit_note = existing_ctx
            .as_ref()
            .map(|a| {
                let nodes_val = serde_json::to_value(&a.nodes).unwrap_or_else(|_| json!([]));
                format!(
                    "\nCurrent open workflow to edit (keep its id {:?} if editing): name={:?}, trigger={}, nodes={}",
                    a.id, a.name, a.trigger, nodes_val
                )
            })
            .unwrap_or_default();

        let architect_prompt = format!(
            "Build or edit a Pulse Automation for this user request: \"{}\".{}\n\
             IMMEDIATELY call the `build_or_edit_automation` tool with `mode: \"{}\"` and a complete, valid `spec_json` \
             containing `name`, `description`, `strict_local`, `trigger` (type + config), `nodes` (id, title, action_type, config), and `edges`. \
             Use `{{{{trigger.*}}}}` or `{{{{steps.<id>.output}}}}` template variables where appropriate.",
            trimmed, edit_note, mode
        );

        let req = AiChatRequest {
            messages: vec![AiChatMessage {
                role: "user".to_string(),
                content: architect_prompt,
                tool_calls: None,
                timestamp: chrono::Utc::now().to_rfc3339(),
            }],
            enable_mcp_tools: true,
            fast_mode: Some(true),
            request_id: None,
            provider_override: None,
            model_override: None,
            voice_mode: None,
        };

        if let Ok(reply) = run_ai_command(&state.db, &state.mcp, &state.llm, req).await {
            if let Some(calls) = &reply.tool_calls {
                for tc in calls.iter().rev() {
                    if tc.tool_name == "build_or_edit_automation" && !tc.is_error {
                        if let Some(card) = tc.result.get("action_card") {
                            if auto_save.unwrap_or(false) {
                                resync_automation_triggers(&app, &state);
                            }
                            return Ok(json!({
                                "engine": if settings.ai_provider == "local" { "local-gpu" } else { settings.ai_provider.as_str() },
                                "summary": reply.content,
                                "action_card": card,
                                "automation": tc.result.get("automation"),
                                "validated_spec": tc.result.get("validated_spec"),
                            }));
                        }
                    }
                }
            }
        }
    }

    // Deterministic Rust compiler fallback (instant, zero-VRAM, always produces a validated spec)
    let compiled_spec = compile_prompt_to_automation_spec(trimmed, existing_ctx.as_ref());
    let validated = validate_automation_spec(&compiled_spec)?;
    let steps_preview: Vec<Value> = validated
        .nodes
        .iter()
        .map(|n| {
            json!({
                "id": n.id,
                "title": n.label,
                "action_type": n.node_type,
                "lane": crate::automations::classify_node_lane(&n.node_type),
            })
        })
        .collect();

    if auto_save.unwrap_or(false) {
        let saved = state.db.upsert_automation(validated)?;
        resync_automation_triggers(&app, &state);
        let _ = app.emit("pulse://automations-changed", ());
        spawn_brain_reindex(&state.brain);
        let _ = app.emit(
            "pulse:copilot_ui",
            json!({
                "command": "open_automation",
                "payload": { "automation_id": saved.id, "name": saved.name }
            }),
        );
        return Ok(json!({
            "engine": "rust-compiler",
            "summary": format!("Compiled and saved **{}** ({} steps). Start Local GPU AI for full LLM reasoning.", saved.name, steps_preview.len()),
            "automation": saved,
            "action_card": {
                "kind": "automation_saved",
                "automation_id": saved.id,
                "name": saved.name,
                "description": saved.description,
                "strict_local": saved.strict_local,
                "trigger": saved.trigger,
                "steps": steps_preview,
                "spec": compiled_spec,
            }
        }));
    }

    Ok(json!({
        "engine": "rust-compiler",
        "summary": format!(
            "Drafted **{}** ({} steps) using Pulse's instant Rust workflow compiler. Review, Dry-Run, or Apply below.",
            validated.name,
            steps_preview.len()
        ),
        "validated_spec": compiled_spec,
        "action_card": {
            "kind": "automation_proposal",
            "automation_id": validated.id,
            "name": validated.name,
            "description": validated.description,
            "strict_local": validated.strict_local,
            "trigger": validated.trigger,
            "steps": steps_preview,
            "spec": compiled_spec,
        }
    }))
}

fn compile_prompt_to_automation_spec(prompt: &str, existing: Option<&Automation>) -> Value {
    let lower = prompt.to_lowercase();

    // 1. Infer trigger
    let trigger = if lower.contains("clipboard") || lower.contains("copy") || lower.contains("copied") {
        let pattern = if lower.contains("tiktok") {
            "tiktok\\.com"
        } else if lower.contains("youtube") || lower.contains("youtu.be") {
            "youtu(\\.be|be\\.com)"
        } else if lower.contains("instagram") {
            "instagram\\.com"
        } else if lower.contains("http") || lower.contains("url") || lower.contains("link") {
            "https?://"
        } else {
            ".+"
        };
        json!({ "type": "clipboard_pattern", "pattern": pattern, "media_kind": "any" })
    } else if lower.contains("folder") || lower.contains("file") || lower.contains("drop") || lower.contains("download") {
        json!({ "type": "folder_watch", "path": "", "extensions": ["mp4", "png", "jpg", "md"] })
    } else if lower.contains("every morning") || lower.contains("daily") || lower.contains("every day") {
        let time = if lower.contains("7am") || lower.contains("07:00") {
            "07:00"
        } else if lower.contains("8am") || lower.contains("08:00") {
            "08:00"
        } else if lower.contains("10am") || lower.contains("10:00") {
            "10:00"
        } else {
            "09:00"
        };
        json!({ "type": "schedule", "mode": "daily", "time": time })
    } else if lower.contains("every hour") || lower.contains("hourly") {
        json!({ "type": "schedule", "mode": "interval", "interval_mins": 60 })
    } else if lower.contains("webhook") || lower.contains("http trigger") {
        json!({ "type": "webhook", "secret": "" })
    } else if lower.contains("focus") && (lower.contains("start") || lower.contains("finish") || lower.contains("end")) {
        let ev = if lower.contains("start") { "focus_timer_started" } else { "focus_timer_finished" };
        json!({ "type": "pulse_event", "event": ev })
    } else if lower.contains("task completed") || lower.contains("complete a task") {
        json!({ "type": "pulse_event", "event": "task_completed" })
    } else if lower.contains("task created") || lower.contains("new task") {
        json!({ "type": "pulse_event", "event": "task_created" })
    } else {
        json!({ "type": "manual" })
    };

    // 2. Infer action steps
    fn push_node(nodes: &mut Vec<Value>, title: &str, action_type: &str, config: Value) {
        let id = format!("step_{}", nodes.len() + 1);
        nodes.push(json!({
            "id": id,
            "label": title,
            "node_type": action_type,
            "config": config,
        }));
    }

    let mut nodes: Vec<Value> = Vec::new();

    if lower.contains("ai") || lower.contains("summar") || lower.contains("draft") || lower.contains("hook") || lower.contains("brainstorm") || lower.contains("brief") {
        push_node(
            &mut nodes,
            "Local AI Synthesis",
            "local_ai_prompt",
            json!({
                "prompt": format!("Execute this workflow step cleanly and concisely for: {}. Trigger context: {{{{trigger}}}}", prompt),
                "thinking": false,
                "max_tokens": 512,
                "json_mode": false
            }),
        );
    }

    if lower.contains("focus shield") || lower.contains("block social") || lower.contains("deep work") || lower.contains("lock social") {
        push_node(
            &mut nodes,
            "Enable Focus Shield",
            "focus_shield",
            json!({
                "enabled": !lower.contains("disable") && !lower.contains("turn off")
            }),
        );
    }

    if lower.contains("caption") || lower.contains("tiktok") || lower.contains("instagram") || lower.contains("reel") || lower.contains("post") {
        let platform = if lower.contains("instagram") {
            "instagram"
        } else if lower.contains("youtube") {
            "youtube"
        } else if lower.contains("twitter") || lower.contains(" x ") {
            "x"
        } else {
            "tiktok"
        };
        let body_tpl = if !nodes.is_empty() {
            "{{steps.step_1.output}}"
        } else {
            "{{trigger.content}}"
        };
        push_node(
            &mut nodes,
            "Save to Caption Vault",
            "pulse_tool",
            json!({
                "tool_name": "pulse_create_content_draft",
                "arguments": {
                    "platform": platform,
                    "title": format!("Auto Draft: {}", prompt.chars().take(42).collect::<String>()),
                    "caption": body_tpl,
                    "hashtags": ["#pulse", "#content"]
                }
            }),
        );
    }

    if lower.contains("storyboard") || lower.contains("pin") || lower.contains("scene") || lower.contains("card") {
        let content_tpl = if !nodes.is_empty() { "{{steps.step_1.output}}" } else { "{{trigger}}" };
        push_node(
            &mut nodes,
            "Create Storyboard Card",
            "pulse_tool",
            json!({
                "tool_name": "pulse_create_note",
                "arguments": {
                    "title": format!("Storyboard Beat: {}", prompt.chars().take(40).collect::<String>()),
                    "content_md": content_tpl
                }
            }),
        );
    }

    if lower.contains("task") || lower.contains("todo") || lower.contains("schedule") || lower.contains("remind") || nodes.is_empty() {
        let notes_tpl = if !nodes.is_empty() { "{{steps.step_1.output}}" } else { "Created by Pulse Automation" };
        push_node(
            &mut nodes,
            "Create Today Task",
            "pulse_tool",
            json!({
                "tool_name": "pulse_create_task",
                "arguments": {
                    "title": format!("Flow: {}", prompt.chars().take(64).collect::<String>()),
                    "horizon": "today",
                    "priority": if lower.contains("urgent") || lower.contains("high") { 3 } else { 2 },
                    "notes_md": notes_tpl
                }
            }),
        );
    }

    if lower.contains("note") || lower.contains("scratchpad") || lower.contains("log") {
        let content_tpl = if !nodes.is_empty() { "{{steps.step_1.output}}" } else { "{{trigger}}" };
        push_node(
            &mut nodes,
            "Save Scratchpad Note",
            "pulse_tool",
            json!({
                "tool_name": "pulse_create_note",
                "arguments": {
                    "title": format!("Auto Note: {}", prompt.chars().take(42).collect::<String>()),
                    "content_md": content_tpl
                }
            }),
        );
    }

    let strict_local = !lower.contains("webhook") && !lower.contains("cloud") && !lower.contains("slack") && !lower.contains("discord");
    if lower.contains("send webhook") || lower.contains("post to ") || lower.contains("slack") || lower.contains("discord") {
        let summary_tpl = if !nodes.is_empty() { "{{steps.step_1.output}}" } else { "{{trigger}}" };
        push_node(
            &mut nodes,
            "External HTTP Webhook",
            "http_request",
            json!({
                "url": "https://example.com/webhook",
                "method": "POST",
                "body": { "summary": summary_tpl }
            }),
        );
    }

    push_node(
        &mut nodes,
        "Notify Completion",
        "notify",
        json!({
            "title": "Pulse Automation Finished",
            "body": format!("Completed workflow for: {}", prompt.chars().take(60).collect::<String>())
        }),
    );

    let clean_name = existing
        .map(|e| e.name.clone())
        .unwrap_or_else(|| {
            let snippet: String = prompt
                .split_whitespace()
                .take(5)
                .collect::<Vec<_>>()
                .join(" ");
            if snippet.is_empty() {
                "Custom Pulse Automation".to_string()
            } else {
                snippet
            }
        });

    json!({
        "id": existing.map(|e| e.id.clone()),
        "name": clean_name,
        "description": format!("Generated from prompt: {}", prompt.chars().take(160).collect::<String>()),
        "icon": "sparkles",
        "color": "#6366f1",
        "enabled": true,
        "strict_local": strict_local,
        "builder_mode": "linear",
        "trigger": trigger,
        "nodes": nodes,
    })
}

// ============================================================
// DARWIN LIVE VOICE LINK COMMANDS (100% CPU-ONLY, 0 MB VRAM)
// ============================================================

#[tauri::command]
pub fn voice_get_status(state: State<'_, AppState>) -> VoiceStatus {
    state.voice.status(&state.db)
}

#[tauri::command]
pub fn voice_update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: VoiceConfig,
) -> Result<VoiceStatus, String> {
    let prev = state.voice.get_config(&state.db);
    let updated = state.voice.update_config(&state.db, config)?;
    if prev.global_voice_hotkey != updated.global_voice_hotkey {
        let main_hk = state
            .db
            .get_setting("global_hotkey")
            .ok()
            .flatten()
            .unwrap_or_else(|| "Ctrl+Shift+Space".to_string());
        sync_all_global_hotkeys(&app, &main_hk, &state.db, &state.automations, &state.voice);
    }
    if prev.wake_phrase != updated.wake_phrase
        || prev.stt_engine != updated.stt_engine
        || prev.language != updated.language
        || prev.turn_detection_mode != updated.turn_detection_mode
        || prev.two_pass_escalation != updated.two_pass_escalation
        || prev.models_dir_override != updated.models_dir_override
        || prev.input_device != updated.input_device
    {
        if let Err(err) = state
            .voice
            .reload_mic_if_active(app.clone(), state.db.clone())
        {
            // Roll back broken microphone selection cleanly so live voice capture stays operational!
            if prev.input_device != updated.input_device {
                let mut reverted = updated.clone();
                reverted.input_device = prev.input_device.clone();
                let _ = state.voice.update_config(&state.db, reverted);
                let _ = state
                    .voice
                    .reload_mic_if_active(app.clone(), state.db.clone());
            }
            return Err(err);
        }
    }
    let st = state.voice.status(&state.db);
    let _ = app.emit("pulse://voice-state", &st);
    Ok(st)
}

#[tauri::command]
pub async fn voice_install_pack(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<VoiceStatus, String> {
    state.voice.install_voice_pack(&app, &state.db).await
}

#[tauri::command]
pub async fn voice_set_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
) -> Result<VoiceStatus, String> {
    state.voice.set_mode(&app, &state.db, &mode).await
}

#[tauri::command]
pub fn voice_set_muted(
    app: AppHandle,
    state: State<'_, AppState>,
    muted: bool,
) -> VoiceStatus {
    state.voice.set_muted(&app, &state.db, muted)
}

#[tauri::command]
pub fn voice_interrupt(app: AppHandle, state: State<'_, AppState>) -> VoiceStatus {
    state
        .voice
        .interrupt_speech(&app, &state.db, Some(&state.llm));
    state.voice.status(&state.db)
}

#[tauri::command]
pub fn voice_speak_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<(), String> {
    state.voice.speak_now(&app, &state.db, &text, None, None)
}

#[tauri::command]
pub fn voice_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    voice_id: Option<String>,
    speed: Option<f32>,
) -> Result<(), String> {
    let sample = "Good evening, sir. All DARWIN constellations are online and humming nicely — shall we get to work, or are we pretending to take a break first?";
    state.voice.speak_now(
        &app,
        &state.db,
        sample,
        voice_id.as_deref(),
        speed,
    )
}

#[tauri::command]
pub fn voice_list_custom_voices(state: State<'_, AppState>) -> Vec<CustomVoiceProfile> {
    state.voice.list_custom_voices()
}

#[tauri::command]
pub fn voice_import_custom_voice(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    file_path: Option<String>,
    audio_base64: Option<String>,
    source_filename: Option<String>,
) -> Result<VoiceStatus, String> {
    state.voice.import_custom_voice(
        &app,
        &state.db,
        &name,
        file_path.as_deref(),
        audio_base64.as_deref(),
        source_filename.as_deref(),
    )
}

#[tauri::command]
pub fn voice_delete_custom_voice(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<VoiceStatus, String> {
    state.voice.delete_custom_voice(&app, &state.db, &id)
}

#[tauri::command]
pub fn voice_list_input_devices(state: State<'_, AppState>) -> Vec<VoiceInputDeviceInfo> {
    state.voice.list_input_devices()
}

#[tauri::command]
pub async fn voice_test_mic(
    state: State<'_, AppState>,
    duration_secs: Option<f32>,
) -> Result<VoiceMicTestResult, String> {
    let voice = state.voice.clone();
    let db = state.db.clone();
    let dur = duration_secs.unwrap_or(3.5);
    tokio::task::spawn_blocking(move || voice.test_microphone_asr(&db, dur))
        .await
        .map_err(|e| format!("Mic test task error: {e}"))?
}

#[tauri::command]
pub async fn voice_install_jarvis_dataset(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<VoiceStatus, String> {
    state.voice.install_jarvis_dataset(&app, &state.db).await
}

#[tauri::command]
pub async fn voice_install_stt_tier(
    app: AppHandle,
    state: State<'_, AppState>,
    tier: String,
) -> Result<VoiceStatus, String> {
    state.voice.install_stt_tier(&app, &state.db, &tier).await
}

#[tauri::command]
pub async fn voice_evaluate_wav_dir(
    state: State<'_, AppState>,
    dir_path: String,
) -> Result<VoiceEvalReport, String> {
    let voice = state.voice.clone();
    let db = state.db.clone();
    let path = std::path::PathBuf::from(dir_path.trim());
    tokio::task::spawn_blocking(move || crate::voice::eval::evaluate_wav_directory(&voice, &db, &path))
        .await
        .map_err(|e| format!("Voice eval task error: {e}"))?
}

// ============================================================
// PULSE-NOCA AUTONOMOUS GUI & BROWSER CONTROL COMMANDS
// ============================================================

#[tauri::command]
pub fn noca_get_status(state: State<'_, AppState>) -> NocaStatus {
    let port = state
        .mcp
        .builtin_port
        .load(std::sync::atomic::Ordering::Relaxed) as u16;
    state.noca.status(&state.db, port)
}

#[tauri::command]
pub fn noca_update_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: NocaConfig,
) -> Result<NocaStatus, String> {
    let _ = state.noca.update_config(&state.db, config)?;
    let port = state
        .mcp
        .builtin_port
        .load(std::sync::atomic::Ordering::Relaxed) as u16;
    let st = state.noca.status(&state.db, port);
    let _ = app.emit("pulse://noca-status-changed", &st);
    Ok(st)
}

#[tauri::command]
pub async fn noca_observe(
    state: State<'_, AppState>,
    target: Option<String>,
    query: Option<String>,
) -> Result<Value, String> {
    state
        .noca
        .observe(
            &state.db,
            target.as_deref().unwrap_or("app"),
            query.as_deref(),
        )
        .await
}

#[tauri::command]
pub async fn noca_act(
    state: State<'_, AppState>,
    request: Value,
) -> Result<Value, String> {
    state.noca.execute_action(&state.db, "ui", &request).await
}

#[tauri::command]
pub fn noca_abort(app: AppHandle, state: State<'_, AppState>) -> NocaStatus {
    state.noca.abort_active();
    let port = state
        .mcp
        .builtin_port
        .load(std::sync::atomic::Ordering::Relaxed) as u16;
    let st = state.noca.status(&state.db, port);
    let _ = app.emit("pulse://noca-status-changed", &st);
    st
}

#[tauri::command]
pub fn noca_report_response(
    state: State<'_, AppState>,
    request_id: String,
    payload: Option<Value>,
    error: Option<String>,
) -> bool {
    let res = match error {
        Some(err) if !err.trim().is_empty() => Err(err),
        _ => Ok(payload.unwrap_or(Value::Null)),
    };
    state.noca.resolve_response(&request_id, res)
}

#[tauri::command]
pub fn noca_clear_audit(app: AppHandle, state: State<'_, AppState>) -> NocaStatus {
    state.noca.clear_audit_log();
    let port = state
        .mcp
        .builtin_port
        .load(std::sync::atomic::Ordering::Relaxed) as u16;
    let st = state.noca.status(&state.db, port);
    let _ = app.emit("pulse://noca-status-changed", &st);
    st
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn darwin_noca_browse_gather(
    app: AppHandle,
    state: State<'_, AppState>,
    topic: String,
    focus: Option<String>,
    open_live_browser: Option<bool>,
    seed_url: Option<String>,
    ai_engine: Option<String>,
    depth: Option<String>,
    absorb_darwin: Option<bool>,
    create_content_kit: Option<bool>,
) -> Result<Value, String> {
    let (run, kit) = state
        .research
        .run_noca_browse_and_gather(
            Some(&app),
            &topic,
            focus.as_deref().unwrap_or("news_content"),
            open_live_browser.unwrap_or(true),
            seed_url.as_deref(),
            ai_engine.as_deref().unwrap_or("auto"),
            depth.as_deref().unwrap_or("standard"),
            absorb_darwin.unwrap_or(true),
            create_content_kit.unwrap_or(false),
        )
        .await?;
    Ok(json!({ "run": run, "content_kit": kit }))
}

#[tauri::command]
pub async fn darwin_create_content_kit(
    app: AppHandle,
    state: State<'_, AppState>,
    run_id: Option<String>,
    topic: Option<String>,
    platforms: Option<Vec<String>>,
) -> Result<Value, String> {
    let mut final_topic = topic.unwrap_or_default().trim().to_string();
    let mut brief = String::new();
    let mut findings: Vec<String> = Vec::new();
    let mut urls: Vec<String> = Vec::new();
    if let Some(rid) = run_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(runs) = state.db.list_research_runs(40) {
            if let Some(found) = runs.into_iter().find(|r| r.id == rid) {
                if final_topic.is_empty() {
                    final_topic = found.query;
                }
                brief = found.report_md;
                findings = found.key_findings;
                urls = found.sources.into_iter().take(6).map(|s| s.url).collect();
            }
        }
    }
    let plat_list = platforms
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| vec!["tiktok".into(), "youtube".into(), "x".into()]);
    let plat_refs: Vec<&str> = plat_list.iter().map(String::as_str).collect();
    let res = state.research.build_content_kit_from_topic(
        &final_topic,
        &brief,
        &findings,
        &plat_refs,
        &urls,
    )?;
    let _ = app.emit("pulse://storyboard-updated", Value::Null);
    let _ = app.emit("pulse://external-data-mutated", Value::Null);
    if let Some(bid) = res.get("storyboard_id").and_then(|v| v.as_str()) {
        let _ = app.emit(
            "pulse:copilot_ui",
            json!({
                "command": "open_storyboard",
                "payload": { "board_id": bid }
            }),
        );
    }
    Ok(res)
}

// ============================================================
// MODULAR WORKFLOW RIG COMMANDS (LOCKABLE / DOCKABLE NODES)
// ============================================================

#[tauri::command]
pub fn workflow_get_rig(state: State<'_, AppState>) -> WorkflowRigConfig {
    state.db.get_workflow_rig()
}

#[tauri::command]
pub fn workflow_save_rig(
    app: AppHandle,
    state: State<'_, AppState>,
    rig: WorkflowRigConfig,
) -> Result<WorkflowRigConfig, String> {
    let saved = state.db.save_workflow_rig(&rig)?;
    let _ = app.emit("pulse://workflow-rig-updated", &saved);
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "workflow_rig" }));
    Ok(saved)
}

#[tauri::command]
pub fn workflow_list_presets(state: State<'_, AppState>) -> Vec<WorkflowRigPreset> {
    let rig = state.db.get_workflow_rig();
    let mut out = crate::editor::builtin_workflow_presets();
    out.extend(rig.custom_presets);
    out
}

#[tauri::command]
pub fn workflow_apply_preset(
    app: AppHandle,
    state: State<'_, AppState>,
    preset_id: String,
    respect_locks: Option<bool>,
) -> Result<WorkflowRigConfig, String> {
    let current = state.db.get_workflow_rig();
    let (next_rig, preset) = crate::editor::apply_workflow_preset_to_rig(
        current,
        &preset_id,
        respect_locks.unwrap_or(true),
    )?;
    let saved = state.db.save_workflow_rig(&next_rig)?;
    let _ = app.emit("pulse://workflow-rig-updated", &saved);
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "workflow_preset", "preset_id": preset.id }));
    Ok(saved)
}

// ============================================================
// AI VIDEO EDITING SPACE & REFERENCE STYLE SKILL COMMANDS
// ============================================================

#[tauri::command]
pub fn editor_list_projects(state: State<'_, AppState>) -> Result<Vec<VideoEditProject>, String> {
    state.db.list_video_edit_projects()
}

#[tauri::command]
pub fn editor_get_project(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<VideoEditProject>, String> {
    state.db.get_video_edit_project(&id)
}

#[tauri::command]
pub fn editor_create_project(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    description: Option<String>,
    aspect_ratio: Option<String>,
    source_path_or_hash: Option<String>,
) -> Result<VideoEditProject, String> {
    let proj = crate::editor::create_project_with_optional_media(
        &state.db,
        Some(&state.vault),
        &name,
        description.as_deref().unwrap_or(""),
        aspect_ratio.as_deref(),
        source_path_or_hash.as_deref(),
    )?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": proj.id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_create" }));
    Ok(proj)
}

#[tauri::command]
pub fn editor_update_project(
    app: AppHandle,
    state: State<'_, AppState>,
    mut project: VideoEditProject,
) -> Result<VideoEditProject, String> {
    crate::editor::recalculate_timeline_duration(&mut project.timeline);
    let saved = state.db.upsert_video_edit_project(project)?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": saved.id }));
    Ok(saved)
}

#[tauri::command]
pub fn editor_delete_project(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_video_edit_project(&id)?;
    let _ = app.emit("pulse://editor-updated", json!({ "deleted_id": id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_delete" }));
    Ok(())
}

#[tauri::command]
pub fn editor_apply_operations(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    operations: Vec<Value>,
) -> Result<VideoEditProject, String> {
    let (saved, _, _) = crate::editor::apply_timeline_operations(
        &state.db,
        Some(&state.vault),
        &project_id,
        &operations,
    )?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": saved.id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_ops" }));
    Ok(saved)
}

#[tauri::command]
pub async fn editor_ai_prompt_edit(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    prompt: String,
    allow_cloud: Option<bool>,
) -> Result<EditorAiPromptResult, String> {
    crate::editor::ai_edit_project_with_prompt(
        &state.db,
        Some(&state.mcp),
        &state.llm,
        Some(&state.vault),
        Some(&app),
        &project_id,
        &prompt,
        allow_cloud.unwrap_or(true),
    )
    .await
}

#[tauri::command]
pub async fn editor_render_project(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    output_path: Option<String>,
    options: Option<EditorRenderOptions>,
) -> Result<EditorRenderResult, String> {
    let db = state.db.clone();
    let vault = state.vault.clone();
    let pid = project_id.clone();
    let app_c = app.clone();
    let mut opts = options.unwrap_or_default();
    if opts.output_path.is_none() {
        opts.output_path = output_path;
    }
    let res = tokio::task::spawn_blocking(move || {
        crate::editor::render_project_to_mp4_with_options(&db, &vault, Some(&app_c), &pid, opts)
    })
    .await
    .map_err(|e| format!("Render worker failed: {e}"))??;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": project_id, "rendered": true }));
    Ok(res)
}

#[tauri::command]
pub async fn editor_get_hardware_info(
    state: State<'_, AppState>,
) -> Result<EditorHardwareInfo, String> {
    let db = state.db.clone();
    let llm = state.llm.clone();
    tokio::task::spawn_blocking(move || crate::editor::probe_video_hardware_capabilities(&db, &llm))
        .await
        .map_err(|e| format!("Hardware probe failed: {e}"))
}

#[tauri::command]
pub async fn editor_remove_silences(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    noise_db: Option<f64>,
    min_silence_sec: Option<f64>,
    pad_sec: Option<f64>,
) -> Result<EditorMagicResult, String> {
    let db = state.db.clone();
    let pid = project_id.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::editor::auto_remove_silences_in_project(
            &db,
            &pid,
            noise_db.unwrap_or(-32.0),
            min_silence_sec.unwrap_or(0.45),
            pad_sec.unwrap_or(0.08),
        )
    })
    .await
    .map_err(|e| format!("Silence remover worker failed: {e}"))??;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": project_id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_magic" }));
    Ok(res)
}

#[tauri::command]
pub async fn editor_detect_beats(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    clip_id: Option<String>,
) -> Result<EditorMagicResult, String> {
    let db = state.db.clone();
    let pid = project_id.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::editor::detect_audio_beats_in_project(&db, &pid, clip_id.as_deref())
    })
    .await
    .map_err(|e| format!("Beat detector failed: {e}"))??;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": project_id }));
    Ok(res)
}

#[tauri::command]
pub async fn editor_generate_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    clip_id: String,
) -> Result<EditorMagicResult, String> {
    let db = state.db.clone();
    let vault = state.vault.clone();
    let pid = project_id.clone();
    let res = tokio::task::spawn_blocking(move || {
        crate::editor::generate_clip_proxy_ffmpeg(&db, &vault, &pid, &clip_id)
    })
    .await
    .map_err(|e| format!("Proxy generator failed: {e}"))??;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": project_id }));
    Ok(res)
}

#[tauri::command]
pub async fn editor_extract_waveform(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    clip_id: String,
) -> Result<VideoEditProject, String> {
    let db = state.db.clone();
    let pid = project_id.clone();
    let saved = tokio::task::spawn_blocking(move || -> Result<VideoEditProject, String> {
        let mut proj = db
            .get_video_edit_project(&pid)?
            .ok_or_else(|| format!("Project '{pid}' not found."))?;
        if let Some(c) = proj.timeline.clips.iter_mut().find(|x| x.id == clip_id) {
            c.waveform_peaks = crate::editor::extract_waveform_peaks_ffmpeg(&c.source_path, 140);
        }
        db.upsert_video_edit_project(proj)
    })
    .await
    .map_err(|e| format!("Waveform extraction failed: {e}"))??;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": project_id }));
    Ok(saved)
}

#[tauri::command]
pub fn editor_delete_transcript_range(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    clip_id: String,
    start_sec: f64,
    end_sec: f64,
) -> Result<EditorMagicResult, String> {
    let res = crate::editor::delete_transcript_range_ripple(
        &state.db,
        &project_id,
        &clip_id,
        start_sec,
        end_sec,
    )?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": project_id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_text_cut" }));
    Ok(res)
}

#[tauri::command]
pub async fn editor_search_broll(
    query: String,
    orientation: Option<String>,
    source_filter: Option<String>,
    limit: Option<usize>,
) -> Result<BrollSearchResponse, String> {
    crate::editor::broll::search_broll_videos(
        &query,
        orientation.as_deref(),
        source_filter.as_deref(),
        limit.unwrap_or(24),
    )
    .await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn editor_import_broll(
    app: AppHandle,
    state: State<'_, AppState>,
    download_url: String,
    fallback_preview_url: Option<String>,
    title: String,
    save_to_downloads: Option<bool>,
    project_id: Option<String>,
    track: Option<i32>,
    at_sec: Option<f64>,
) -> Result<BrollImportResult, String> {
    crate::editor::broll::download_and_import_broll(
        &state.db,
        &state.vault,
        Some(&app),
        &download_url,
        fallback_preview_url.as_deref(),
        &title,
        save_to_downloads.unwrap_or(true),
        project_id.as_deref(),
        track.unwrap_or(1),
        at_sec,
    )
    .await
}

#[tauri::command]
pub async fn editor_suggest_broll(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<Vec<BrollSuggestionSlot>, String> {
    crate::editor::broll::suggest_broll_for_project(
        &state.db,
        Some(&state.mcp),
        &state.llm,
        &project_id,
    )
    .await
}

#[tauri::command]
pub fn editor_save_broll_api_key(provider: String, api_key: String) -> Result<(), String> {
    crate::editor::broll::save_broll_api_key(&provider, &api_key)
}

#[tauri::command]
pub async fn editor_auto_caption_clip(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    clip_id: Option<String>,
) -> Result<EditorMagicResult, String> {
    let proj = state
        .db
        .get_video_edit_project(&project_id)?
        .ok_or_else(|| format!("Project '{project_id}' not found."))?;
    let clip = if let Some(cid) = clip_id.as_deref() {
        proj.timeline.clips.iter().find(|c| c.id == cid)
    } else {
        proj.timeline.clips.first()
    }
    .cloned()
    .ok_or_else(|| "Import a video clip before running 1-Click Auto-Captions.".to_string())?;

    let target = clip
        .asset_hash
        .as_deref()
        .unwrap_or(clip.source_path.as_str());
    let analysis = crate::video::analyze_video_with_ai(
        &state.db,
        &state.llm,
        &state.vault,
        Some(&app),
        target,
        None,
        None,
        Some("Extract accurate spoken transcript segments & scene cuts for kinetic captions".to_string()),
        vec!["tiktok".into()],
        false,
    )
    .await?;

    let seg_count = analysis.transcript_segments.len();
    let updated =
        crate::editor::apply_analysis_captions_to_project(&state.db, &project_id, &analysis)?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": updated.id }));
    let _ = app.emit(
        "pulse://external-data-mutated",
        json!({ "source": "editor_auto_captions" }),
    );
    Ok(EditorMagicResult {
        project: updated,
        action: "auto_captions".to_string(),
        summary: if seg_count > 0 {
            format!("Generated {seg_count} timed kinetic captions & unlocked Text-Based Editing!")
        } else {
            "Analyzed clip & added scene cut markers (no spoken dialogue detected).".to_string()
        },
        items_affected: seg_count,
    })
}

#[tauri::command]
pub fn editor_apply_analysis_captions(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    analysis_id: String,
) -> Result<VideoEditProject, String> {
    let analyses = state.db.list_video_analyses(40)?;
    let analysis = analyses
        .into_iter()
        .find(|a| a.id == analysis_id)
        .ok_or_else(|| format!("Video analysis '{analysis_id}' not found."))?;
    let saved = crate::editor::apply_analysis_captions_to_project(&state.db, &project_id, &analysis)?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": saved.id }));
    Ok(saved)
}

#[tauri::command]
pub fn editor_list_style_skills(state: State<'_, AppState>) -> Result<Vec<VideoStyleSkill>, String> {
    state.db.list_video_style_skills()
}

#[tauri::command]
pub async fn editor_extract_style_skill(
    app: AppHandle,
    state: State<'_, AppState>,
    path_or_hash: String,
    name: Option<String>,
    category: Option<String>,
    focus_notes: Option<String>,
    allow_cloud: Option<bool>,
) -> Result<VideoStyleSkill, String> {
    crate::editor::extract_style_skill_from_video(
        &state.db,
        &state.llm,
        &state.vault,
        Some(&app),
        &path_or_hash,
        name,
        category,
        focus_notes,
        allow_cloud.unwrap_or(true),
    )
    .await
}

#[tauri::command]
pub fn editor_upsert_style_skill(
    app: AppHandle,
    state: State<'_, AppState>,
    mut skill: VideoStyleSkill,
) -> Result<VideoStyleSkill, String> {
    skill.skill_markdown = crate::editor::compile_ai_optimized_skill_markdown(&skill);
    let saved = state.db.upsert_video_style_skill(skill)?;
    let _ = app.emit("pulse://editor-updated", json!({ "skill_id": saved.id }));
    Ok(saved)
}

#[tauri::command]
pub fn editor_delete_style_skill(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    state.db.delete_video_style_skill(&id)?;
    let _ = app.emit("pulse://editor-updated", json!({ "deleted_skill_id": id }));
    Ok(())
}

#[tauri::command]
pub fn editor_apply_style_skill(
    app: AppHandle,
    state: State<'_, AppState>,
    project_id: String,
    skill_id: String,
) -> Result<VideoEditProject, String> {
    let skill = crate::editor::find_style_skill_by_id_or_name(&state.db, &skill_id)?
        .ok_or_else(|| format!("Style Skill '{skill_id}' not found."))?;
    let mut proj = state
        .db
        .get_video_edit_project(&project_id)?
        .ok_or_else(|| format!("Video project '{project_id}' not found."))?;
    crate::editor::apply_style_skill_to_timeline(&mut proj, &skill);
    let saved = state.db.upsert_video_edit_project(proj)?;
    let _ = app.emit("pulse://editor-updated", json!({ "project_id": saved.id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_apply_skill" }));
    Ok(saved)
}

#[tauri::command]
pub async fn editor_analyze_dropped_video(
    app: AppHandle,
    state: State<'_, AppState>,
    path_or_hash: String,
    creative_goal: Option<String>,
    allow_cloud: Option<bool>,
) -> Result<VideoAnalysisResult, String> {
    let result = crate::video::analyze_video_with_ai(
        &state.db,
        &state.llm,
        &state.vault,
        Some(&app),
        &path_or_hash,
        None,
        None,
        creative_goal,
        vec!["tiktok".into(), "instagram".into(), "youtube".into()],
        allow_cloud.unwrap_or(true),
    )
    .await?;
    let _ = state
        .darwin
        .absorb_thought(
            Some(&app),
            crate::models::DarwinAbsorbInput {
                title: format!("Video Analysis: {}", result.file_name),
                content: format!(
                    "{}\nAspect: {} · Duration: {:.1}s · Cuts: {} · Hook Score: {}/100\nTranscript: {}",
                    result.ai_summary,
                    result.aspect_ratio,
                    result.duration_secs,
                    result.scene_cut_timestamps.len(),
                    result.hook_score,
                    result.transcript.chars().take(600).collect::<String>()
                ),
                kind: Some("video_analysis".to_string()),
                concepts: Some(vec![
                    "video-analysis".to_string(),
                    result.aspect_ratio.clone(),
                ]),
                pinned: Some(false),
                run_ai_enrich: Some(false),
                ai_engine: None,
                domain: Some("Creative Studio".to_string()),
                folder: Some("Video Analyses".to_string()),
                tier: Some("knowledge".to_string()),
            },
        )
        .await;
    let _ = app.emit("pulse://editor-updated", json!({ "analysis_id": result.id }));
    let _ = app.emit("pulse://external-data-mutated", json!({ "source": "editor_video_analysis" }));
    Ok(result)
}

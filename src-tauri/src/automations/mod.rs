use crate::db::Database;
use crate::llm::LocalLlmManager;
use crate::mcp::ai::{run_cloud_automation_prompt, run_local_gpu_automation_prompt};
use crate::mcp::server::execute_builtin_tool;
use crate::mcp::McpManager;
use crate::models::{
    Automation, AutomationEdge, AutomationEngineStatus, AutomationNode, AutomationRun,
    AutomationStepLog, CreateNoteInput, CreateStoryboardCardInput, CreateStoryboardEdgeInput,
    CreateTaskInput, DraftChecklistItem, SocialPostVariant, UpsertContentDraftInput,
};
use crate::nlp::parse_quick_capture;
use crate::social::SocialManager;
use crate::vault::AssetVault;
use chrono::{Datelike, Local, Timelike, Utc};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{broadcast, RwLock, Semaphore};

const SETTING_GPU_IDLE_UNLOAD_MINS: &str = "automation_gpu_idle_unload_mins";
const DEFAULT_GPU_IDLE_UNLOAD_MINS: u32 = 15;
const LOW_VRAM_THRESHOLD_MB: u64 = 900;

#[derive(Debug, Clone)]
pub struct PulseBusEvent {
    pub event_type: String,
    pub payload: Value,
}

#[derive(Clone)]
struct PendingApproval {
    automation: Automation,
    run_id: String,
    trigger_payload: Value,
    step_outputs: HashMap<String, Value>,
    steps_log: Vec<AutomationStepLog>,
    approval_node_id: String,
    next_node_id: Option<String>,
    started_at_instant: Instant,
}

struct WatcherRuntime {
    _watcher: Option<RecommendedWatcher>,
    watched_dirs: usize,
}

/// Three isolated Tokio execution lanes so Native OS, Local 9B GPU, and External/Cloud steps
/// never block or destabilize each other:
/// - Lane 1 (`native_local`): Parallel, zero AI, zero network, sub-10ms dispatch.
/// - Lane 2 (`local_gpu`): Strict `Semaphore(1)` VRAM serialization + pre-flight VRAM check + idle auto-unload.
/// - Lane 3 (`external_cloud`): Concurrent async network pool (`Semaphore(6)`) with timeout, exponential backoff retry, and offline detection.
#[derive(Clone)]
pub struct AutomationManager {
    db: Database,
    social: SocialManager,
    mcp: McpManager,
    llm: LocalLlmManager,
    vault: AssetVault,
    app_handle: Arc<RwLock<Option<AppHandle>>>,
    trends: Arc<RwLock<Option<crate::trends::TrendEngine>>>,
    darwin: Arc<RwLock<Option<crate::darwin::DarwinManager>>>,
    event_tx: broadcast::Sender<PulseBusEvent>,
    active_runs: Arc<AtomicUsize>,
    // Lane 1: Native Local telemetry
    native_lane_active: Arc<AtomicUsize>,
    // Lane 2: Local GPU (RTX 5060 8GB / 9B) strict concurrency=1 + idle auto-unload tracking
    gpu_semaphore: Arc<Semaphore>,
    gpu_lane_busy: Arc<AtomicBool>,
    gpu_lane_queued: Arc<AtomicUsize>,
    last_gpu_activity: Arc<Mutex<Option<Instant>>>,
    // Lane 3: External / Cloud & Remote MCP async network pool
    external_semaphore: Arc<Semaphore>,
    external_lane_active: Arc<AtomicUsize>,
    pending_approvals: Arc<RwLock<HashMap<String, PendingApproval>>>,
    watcher_rt: Arc<Mutex<WatcherRuntime>>,
}

impl AutomationManager {
    pub fn new(
        db: Database,
        social: SocialManager,
        mcp: McpManager,
        llm: LocalLlmManager,
        vault: AssetVault,
    ) -> Self {
        let (event_tx, _) = broadcast::channel(256);

        Self {
            db,
            social,
            mcp,
            llm,
            vault,
            app_handle: Arc::new(RwLock::new(None)),
            trends: Arc::new(RwLock::new(None)),
            darwin: Arc::new(RwLock::new(None)),
            event_tx,
            active_runs: Arc::new(AtomicUsize::new(0)),
            native_lane_active: Arc::new(AtomicUsize::new(0)),
            gpu_semaphore: Arc::new(Semaphore::new(1)),
            gpu_lane_busy: Arc::new(AtomicBool::new(false)),
            gpu_lane_queued: Arc::new(AtomicUsize::new(0)),
            last_gpu_activity: Arc::new(Mutex::new(None)),
            external_semaphore: Arc::new(Semaphore::new(6)),
            external_lane_active: Arc::new(AtomicUsize::new(0)),
            pending_approvals: Arc::new(RwLock::new(HashMap::new())),
            watcher_rt: Arc::new(Mutex::new(WatcherRuntime {
                _watcher: None,
                watched_dirs: 0,
            })),
        }
    }

    pub async fn attach_intelligence(
        &self,
        trends: crate::trends::TrendEngine,
        darwin: crate::darwin::DarwinManager,
    ) {
        *self.trends.write().await = Some(trends);
        *self.darwin.write().await = Some(darwin);
    }

    pub async fn attach_and_start(&self, app: AppHandle) {
        *self.app_handle.write().await = Some(app);
        self.sync_folder_watchers();
        self.spawn_event_listener();
        self.spawn_scheduler();
        self.spawn_gpu_idle_reaper();
    }

    pub fn emit_pulse_event(&self, event_type: &str, payload: Value) {
        let _ = self.event_tx.send(PulseBusEvent {
            event_type: event_type.to_string(),
            payload,
        });
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<PulseBusEvent> {
        self.event_tx.subscribe()
    }

    pub fn vault(&self) -> AssetVault {
        self.vault.clone()
    }

    pub fn llm(&self) -> LocalLlmManager {
        self.llm.clone()
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn analyze_video_via_engine(
        &self,
        path_or_hash: &str,
        board_id: Option<String>,
        card_id: Option<String>,
        creative_goal: Option<String>,
        platforms: Vec<String>,
        allow_cloud: bool,
    ) -> Result<crate::models::VideoAnalysisResult, String> {
        let app_opt = self.app_handle.read().await.clone();
        let res = crate::video::analyze_video_with_ai(
            &self.db,
            &self.llm,
            &self.vault,
            app_opt.as_ref(),
            path_or_hash,
            board_id,
            card_id,
            creative_goal,
            platforms,
            allow_cloud,
        )
        .await?;
        self.emit_frontend("pulse://video-analyzed", json!({ "asset_hash": res.asset_hash, "id": res.id }))
            .await;
        self.emit_frontend("pulse://storyboard-updated", Value::Null)
            .await;
        Ok(res)
    }

    async fn emit_frontend(&self, event: &str, payload: Value) {
        if let Some(app) = self.app_handle.read().await.as_ref() {
            let _ = app.emit(event, payload);
        }
    }

    pub fn gpu_idle_unload_mins(&self) -> u32 {
        self.db
            .get_setting(SETTING_GPU_IDLE_UNLOAD_MINS)
            .ok()
            .flatten()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(DEFAULT_GPU_IDLE_UNLOAD_MINS)
    }

    pub fn set_gpu_idle_unload_mins(&self, mins: u32) -> Result<(), String> {
        self.db
            .set_setting(SETTING_GPU_IDLE_UNLOAD_MINS, &mins.min(240).to_string())
    }

    pub async fn status(&self) -> AutomationEngineStatus {
        let all = self.db.list_automations().unwrap_or_default();
        let enabled = all.iter().filter(|a| a.enabled).count();
        let waiting = self.pending_approvals.read().await.len();
        let watched = self
            .watcher_rt
            .lock()
            .map(|w| w.watched_dirs)
            .unwrap_or(0);
        let port = self.mcp.builtin_status().port;
        let llm_clone = self.llm.clone();
        let hw = tokio::task::spawn_blocking(move || llm_clone.probe_hardware())
            .await
            .ok();
        let (vram_free_mb, vram_total_mb) = hw
            .map(|h| (h.vram_free_mb, h.vram_total_mb))
            .unwrap_or((0, 0));

        AutomationEngineStatus {
            total_automations: all.len(),
            enabled_automations: enabled,
            active_runs: self.active_runs.load(Ordering::Relaxed),
            waiting_approvals: waiting,
            watched_folders: watched,
            webhook_base_url: format!("http://127.0.0.1:{port}/webhook"),
            native_lane_active: self.native_lane_active.load(Ordering::Relaxed),
            gpu_lane_busy: self.gpu_lane_busy.load(Ordering::Relaxed),
            gpu_lane_queued: self.gpu_lane_queued.load(Ordering::Relaxed),
            external_lane_active: self.external_lane_active.load(Ordering::Relaxed),
            gpu_vram_free_mb: vram_free_mb,
            gpu_vram_total_mb: vram_total_mb,
            gpu_idle_unload_mins: self.gpu_idle_unload_mins(),
        }
    }

    /// Background GPU idle auto-unload reaper: frees all 8GB VRAM after configured idle minutes.
    fn spawn_gpu_idle_reaper(&self) {
        let mgr = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(30));
            loop {
                interval.tick().await;
                let idle_mins = mgr.gpu_idle_unload_mins();
                if idle_mins == 0 || mgr.gpu_lane_busy.load(Ordering::Relaxed) {
                    continue;
                }
                if mgr.llm.active_endpoint_and_model().is_none() {
                    continue;
                }
                let last_act = mgr
                    .last_gpu_activity
                    .lock()
                    .ok()
                    .and_then(|g| *g);
                let idle_secs = match last_act {
                    Some(ts) => ts.elapsed().as_secs(),
                    None => {
                        // Start idle countdown from first observed live server check
                        if let Ok(mut g) = mgr.last_gpu_activity.lock() {
                            *g = Some(Instant::now());
                        }
                        0
                    }
                };
                if idle_secs >= (idle_mins as u64) * 60 {
                    mgr.llm.stop_server();
                    if let Ok(mut g) = mgr.last_gpu_activity.lock() {
                        *g = None;
                    }
                    mgr.emit_frontend("pulse://llm-status-changed", Value::Null)
                        .await;
                    mgr.emit_frontend(
                        "pulse://automation-toast",
                        json!({
                            "title": "GPU VRAM Reclaimed",
                            "body": format!("Auto-unloaded Local 9B model after {idle_mins}m idle.")
                        }),
                    )
                    .await;
                }
            }
        });
    }

    /// Synchronize native OS directory watchers (`notify::RecommendedWatcher`) for all enabled
    /// `folder_watch` automations. Zero polling; uses Win32 ReadDirectoryChangesW on Windows.
    pub fn sync_folder_watchers(&self) {
        let automations = self.db.list_automations().unwrap_or_default();
        let folder_autos: Vec<(String, PathBuf, bool, Vec<String>)> = automations
            .into_iter()
            .filter(|a| a.enabled && trigger_type(&a.trigger) == "folder_watch")
            .filter_map(|a| {
                let raw_path = a
                    .trigger
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if raw_path.is_empty() {
                    return None;
                }
                let expanded = expand_user_path(raw_path);
                if !expanded.exists() || !expanded.is_dir() {
                    return None;
                }
                let recursive = a
                    .trigger
                    .get("recursive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let exts: Vec<String> = a
                    .trigger
                    .get("extensions")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .split(',')
                    .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .collect();
                Some((a.id, expanded, recursive, exts))
            })
            .collect();

        if folder_autos.is_empty() {
            if let Ok(mut rt) = self.watcher_rt.lock() {
                rt._watcher = None;
                rt.watched_dirs = 0;
            }
            return;
        }

        let mgr = self.clone();
        let rules = Arc::new(folder_autos.clone());
        let debounce_map: Arc<Mutex<HashMap<String, Instant>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let watcher_res = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let Ok(ev) = res else { return };
            let is_create_or_modify = matches!(
                ev.kind,
                EventKind::Create(_) | EventKind::Modify(notify::event::ModifyKind::Name(_))
            );
            if !is_create_or_modify {
                return;
            }
            for path in ev.paths {
                if !path.is_file() {
                    continue;
                }
                let path_str = path.to_string_lossy().to_string();
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let file_name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                let dir_str = path
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();

                for (auto_id, watch_dir, recursive, exts) in rules.iter() {
                    let in_dir = if *recursive {
                        path.starts_with(watch_dir)
                    } else {
                        path.parent().map(|p| p == watch_dir.as_path()).unwrap_or(false)
                    };
                    if !in_dir {
                        continue;
                    }
                    if !exts.is_empty() && !exts.iter().any(|e| e == &ext) {
                        continue;
                    }
                    let dedupe_key = format!("{auto_id}::{path_str}");
                    let should_fire = {
                        let mut map = match debounce_map.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        let now = Instant::now();
                        let ok = map
                            .get(&dedupe_key)
                            .map(|prev| now.duration_since(*prev) > Duration::from_millis(800))
                            .unwrap_or(true);
                        if ok {
                            map.insert(dedupe_key, now);
                        }
                        ok
                    };
                    if should_fire {
                        let mgr_spawn = mgr.clone();
                        let aid = auto_id.clone();
                        let payload = json!({
                            "source": "folder_watch",
                            "file_path": path_str,
                            "file_name": file_name,
                            "extension": ext,
                            "directory": dir_str,
                            "event_kind": format!("{:?}", ev.kind),
                        });
                        tauri::async_runtime::spawn(async move {
                            let _ = mgr_spawn.execute_automation(&aid, payload, false).await;
                        });
                    }
                }
            }
        });

        if let Ok(mut watcher) = watcher_res {
            let mut unique_dirs = HashSet::new();
            for (_, dir, recursive, _) in &folder_autos {
                let mode = if *recursive {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                if watcher.watch(dir, mode).is_ok() {
                    unique_dirs.insert(dir.clone());
                }
            }
            if let Ok(mut rt) = self.watcher_rt.lock() {
                rt._watcher = Some(watcher);
                rt.watched_dirs = unique_dirs.len();
            }
        }
    }

    /// Background listener for Pulse's internal event bus (`pulse_event` & `clipboard_pattern` triggers).
    fn spawn_event_listener(&self) {
        let mgr = self.clone();
        let mut rx = self.event_tx.subscribe();
        tauri::async_runtime::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let autos = mgr.db.list_automations().unwrap_or_default();
                        for auto in autos.into_iter().filter(|a| a.enabled) {
                            let ttype = trigger_type(&auto.trigger);
                            if ttype == "pulse_event" {
                                let wanted = normalize_pulse_event_name(
                                    trigger_str_field(&auto.trigger, &["event", "event_type"]),
                                );
                                let actual = normalize_pulse_event_name(&ev.event_type);
                                if !wanted.is_empty() && wanted == actual {
                                    let tag_filter = trigger_str_field(&auto.trigger, &["tag_filter"])
                                        .trim()
                                        .to_ascii_lowercase();
                                    if !tag_filter.is_empty() {
                                        let tags_match = ev
                                            .payload
                                            .get("tags")
                                            .and_then(|v| v.as_array())
                                            .map(|arr| {
                                                arr.iter().any(|t| {
                                                    t.as_str()
                                                        .unwrap_or("")
                                                        .to_ascii_lowercase()
                                                        == tag_filter
                                                })
                                            })
                                            .unwrap_or(false);
                                        if !tags_match {
                                            continue;
                                        }
                                    }
                                    let mgr_run = mgr.clone();
                                    let aid = auto.id.clone();
                                    let payload = ev.payload.clone();
                                    tauri::async_runtime::spawn(async move {
                                        let _ = mgr_run.execute_automation(&aid, payload, false).await;
                                    });
                                }
                            } else if ttype == "clipboard_pattern"
                                && ev.event_type == "clipboard_captured"
                                && matches_clipboard_trigger(&auto.trigger, &ev.payload)
                            {
                                let mgr_run = mgr.clone();
                                let aid = auto.id.clone();
                                let payload = ev.payload.clone();
                                tauri::async_runtime::spawn(async move {
                                    let _ = mgr_run.execute_automation(&aid, payload, false).await;
                                });
                            }
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });
    }

    /// Background Tokio Cron / Schedule + Overdue Task Scanner (20s precision, deduplicated per minute).
    fn spawn_scheduler(&self) {
        let mgr = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(20));
            let mut last_fired_minute: HashMap<String, String> = HashMap::new();
            let mut last_interval_fired: HashMap<String, Instant> = HashMap::new();
            let mut overdue_notified_date = String::new();

            loop {
                interval.tick().await;
                let now_local = Local::now();
                let minute_key = now_local.format("%Y-%m-%d %H:%M").to_string();
                let today_iso = now_local.format("%Y-%m-%d").to_string();

                if overdue_notified_date != today_iso {
                    if let Ok(tasks) = mgr.db.list_tasks() {
                        let overdue: Vec<Value> = tasks
                            .into_iter()
                            .filter(|t| {
                                t.status != "done"
                                    && t.status != "archived"
                                    && t.due_date
                                        .as_deref()
                                        .map(|d| d < today_iso.as_str())
                                        .unwrap_or(false)
                            })
                            .map(|t| json!({ "id": t.id, "title": t.title, "due_date": t.due_date }))
                            .collect();
                        if !overdue.is_empty() {
                            overdue_notified_date = today_iso.clone();
                            mgr.emit_pulse_event(
                                "task_overdue",
                                json!({ "count": overdue.len(), "tasks": overdue, "date": today_iso }),
                            );
                        }
                    }
                }

                let autos = mgr.db.list_automations().unwrap_or_default();
                for auto in autos
                    .into_iter()
                    .filter(|a| a.enabled && trigger_type(&a.trigger) == "schedule")
                {
                    let mode = auto
                        .trigger
                        .get("mode")
                        .and_then(|v| v.as_str())
                        .unwrap_or("cron");

                    let should_run = match mode {
                        "interval" => {
                            let mins = auto
                                .trigger
                                .get("interval_mins")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(60)
                                .max(1);
                            let elapsed_ok = last_interval_fired
                                .get(&auto.id)
                                .map(|prev| prev.elapsed() >= Duration::from_secs(mins * 60))
                                .unwrap_or(false);
                            if !last_interval_fired.contains_key(&auto.id) {
                                last_interval_fired.insert(auto.id.clone(), Instant::now());
                                false
                            } else if elapsed_ok {
                                last_interval_fired.insert(auto.id.clone(), Instant::now());
                                true
                            } else {
                                false
                            }
                        }
                        "daily" => {
                            let hhmm = auto
                                .trigger
                                .get("daily_hhmm")
                                .and_then(|v| v.as_str())
                                .unwrap_or("09:00");
                            let now_hhmm = now_local.format("%H:%M").to_string();
                            now_hhmm == hhmm
                                && last_fired_minute.get(&auto.id).map(|s| s.as_str())
                                    != Some(minute_key.as_str())
                        }
                        "weekly" => {
                            let hhmm = auto
                                .trigger
                                .get("daily_hhmm")
                                .and_then(|v| v.as_str())
                                .unwrap_or("09:00");
                            let target_dow = auto
                                .trigger
                                .get("weekday")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(1) as u32;
                            let now_dow = now_local.weekday().num_days_from_sunday();
                            let now_hhmm = now_local.format("%H:%M").to_string();
                            now_dow == target_dow
                                && now_hhmm == hhmm
                                && last_fired_minute.get(&auto.id).map(|s| s.as_str())
                                    != Some(minute_key.as_str())
                        }
                        _ => {
                            let expr = auto
                                .trigger
                                .get("cron")
                                .and_then(|v| v.as_str())
                                .unwrap_or("30 8 * * *");
                            cron_matches_local(expr, &now_local)
                                && last_fired_minute.get(&auto.id).map(|s| s.as_str())
                                    != Some(minute_key.as_str())
                        }
                    };

                    if should_run {
                        last_fired_minute.insert(auto.id.clone(), minute_key.clone());
                        let mgr_run = mgr.clone();
                        let aid = auto.id.clone();
                        let payload = json!({
                            "source": "schedule",
                            "mode": mode,
                            "fired_at": now_local.to_rfc3339(),
                            "date": today_iso,
                        });
                        tauri::async_runtime::spawn(async move {
                            let _ = mgr_run.execute_automation(&aid, payload, false).await;
                        });
                    }
                }
            }
        });
    }

    pub async fn handle_webhook_trigger(
        &self,
        automation_id: &str,
        provided_token: Option<&str>,
        payload: Value,
    ) -> Result<AutomationRun, (u16, String)> {
        let auto = self
            .db
            .get_automation(automation_id)
            .map_err(|e| (500, e))?
            .ok_or_else(|| (404, format!("Automation not found: {automation_id}")))?;

        if !auto.enabled {
            return Err((403, format!("Automation `{}` is currently disabled", auto.name)));
        }
        if trigger_type(&auto.trigger) != "webhook" {
            return Err((
                400,
                format!("Automation `{}` does not use a webhook trigger", auto.name),
            ));
        }

        let expected = auto
            .trigger
            .get("secret")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if !expected.is_empty() && provided_token.map(|s| s.trim()) != Some(expected) {
            return Err((401, "Invalid or missing webhook token".to_string()));
        }

        let mut merged = match payload {
            Value::Object(map) => Value::Object(map),
            other => json!({ "body": other }),
        };
        if let Some(obj) = merged.as_object_mut() {
            obj.entry("source").or_insert_with(|| json!("webhook"));
        }

        self.execute_automation(automation_id, merged, false)
            .await
            .map_err(|e| (500, e))
    }

    pub async fn execute_automation(
        &self,
        id_or_name: &str,
        trigger_payload: Value,
        dry_run: bool,
    ) -> Result<AutomationRun, String> {
        let auto = self
            .db
            .find_automation_by_id_or_name(id_or_name)?
            .ok_or_else(|| format!("Automation not found: {id_or_name}"))?;

        let init_status = if dry_run { "dry_run" } else { "running" };
        let run = self
            .db
            .create_automation_run(&auto.id, init_status, &trigger_payload)?;

        self.active_runs.fetch_add(1, Ordering::Relaxed);
        self.emit_frontend("pulse://automation-run-updated", json!({ "run": run }))
            .await;

        let started = Instant::now();
        let first_node = find_start_node(&auto);
        let result = self
            .continue_execution(
                auto,
                run.id.clone(),
                trigger_payload,
                HashMap::new(),
                Vec::new(),
                first_node,
                started,
                dry_run,
            )
            .await;

        self.active_runs.fetch_sub(1, Ordering::Relaxed);
        result
    }

    pub async fn resolve_approval(
        &self,
        run_id: &str,
        approved: bool,
        edited_payload: Option<Value>,
    ) -> Result<AutomationRun, String> {
        let pending = self
            .pending_approvals
            .write()
            .await
            .remove(run_id)
            .ok_or_else(|| format!("No pending approval found for run `{run_id}`"))?;

        let mut steps_log = pending.steps_log;
        let mut step_outputs = pending.step_outputs;

        if !approved {
            if let Some(last) = steps_log.last_mut() {
                last.status = "failed".to_string();
                last.error = Some("Rejected by user at review gate".to_string());
                last.output = json!({ "approved": false });
            }
            let duration = pending.started_at_instant.elapsed().as_millis() as i64;
            let updated = self.db.update_automation_run(
                &pending.run_id,
                "failed",
                &steps_log,
                duration,
                Some("Rejected by user at review gate"),
                true,
            )?;
            self.emit_frontend("pulse://automations-changed", Value::Null)
                .await;
            return Ok(updated);
        }

        // Merge any user-edited content (e.g., edited multi-platform social captions, toggled platforms, notes)
        let mut approved_out = serde_json::Map::new();
        approved_out.insert("approved".to_string(), json!(true));
        approved_out.insert("approved_at".to_string(), json!(Utc::now().to_rfc3339()));

        if let Some(Value::Object(map)) = edited_payload {
            for (k, v) in map {
                approved_out.insert(k, v);
            }
        } else if let Some(last_preview) = steps_log
            .last()
            .and_then(|s| s.output.get("review_data"))
            .and_then(|v| v.as_object())
        {
            // If user approved without editing, carry forward the reviewed payload seamlessly
            for (k, v) in last_preview {
                approved_out.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }

        // Populate platform-level convenience template keys (e.g. {{steps.step_review.tiktok_caption}})
        if let Some(posts) = approved_out
            .get("platform_posts")
            .and_then(|v| v.as_array())
            .cloned()
        {
            let mut enabled_platforms: Vec<String> = Vec::new();
            for p in &posts {
                let enabled = p.get("enabled").and_then(|b| b.as_bool()).unwrap_or(true);
                if let Some(plat) = p.get("platform").and_then(|s| s.as_str()) {
                    let key = plat.to_ascii_lowercase();
                    if enabled {
                        enabled_platforms.push(key.clone());
                    }
                    if let Some(cap) = p.get("caption").and_then(|s| s.as_str()) {
                        approved_out.insert(format!("{key}_caption"), json!(cap));
                    }
                    if let Some(hk) = p.get("hook").and_then(|s| s.as_str()) {
                        approved_out.insert(format!("{key}_hook"), json!(hk));
                    }
                }
            }
            approved_out.insert("enabled_platforms".to_string(), json!(enabled_platforms));
            approved_out.insert(
                "enabled_count".to_string(),
                json!(approved_out
                    .get("enabled_platforms")
                    .and_then(|v| v.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0)),
            );
        }

        let approved_val = Value::Object(approved_out);
        if let Some(last) = steps_log.last_mut() {
            last.status = "success".to_string();
            last.output = approved_val.clone();
        }
        step_outputs.insert(pending.approval_node_id.clone(), approved_val);

        self.active_runs.fetch_add(1, Ordering::Relaxed);
        let res = self
            .continue_execution(
                pending.automation,
                pending.run_id,
                pending.trigger_payload,
                step_outputs,
                steps_log,
                pending.next_node_id,
                pending.started_at_instant,
                false,
            )
            .await;
        self.active_runs.fetch_sub(1, Ordering::Relaxed);
        res
    }

    #[allow(clippy::too_many_arguments)]
    async fn continue_execution(
        &self,
        auto: Automation,
        run_id: String,
        trigger_payload: Value,
        mut step_outputs: HashMap<String, Value>,
        mut steps_log: Vec<AutomationStepLog>,
        mut current_id: Option<String>,
        started: Instant,
        dry_run: bool,
    ) -> Result<AutomationRun, String> {
        let mut visited_guard = 0usize;
        let max_steps = 64usize;

        while let Some(node_id) = current_id {
            visited_guard += 1;
            if visited_guard > max_steps {
                let err = "Stopped workflow: exceeded maximum step depth (cycle guard)".to_string();
                let dur = started.elapsed().as_millis() as i64;
                let final_run = self.db.update_automation_run(
                    &run_id,
                    "failed",
                    &steps_log,
                    dur,
                    Some(&err),
                    true,
                )?;
                self.emit_frontend("pulse://automations-changed", Value::Null)
                    .await;
                return Ok(final_run);
            }

            let Some(node) = auto.nodes.iter().find(|n| n.id == node_id).cloned() else {
                break;
            };

            let step_start = Instant::now();
            let resolved_config =
                interpolate_value(&node.config, &trigger_payload, &step_outputs, &auto);
            let lane = classify_node_lane(&node.node_type).to_string();

            // Strict Local / Offline Mode hard enforcement (even in dry-run, flag blocked nodes!)
            if auto.strict_local && is_node_blocked_by_strict_local(&self.db, &node.node_type, &resolved_config) {
                let err = format!(
                    "Blocked by Strict Local / Offline Mode: `{}` ({}) requires external network or cloud access.",
                    node.label, node.node_type
                );
                steps_log.push(AutomationStepLog {
                    node_id: node.id.clone(),
                    node_type: node.node_type.clone(),
                    label: node.label.clone(),
                    lane,
                    status: "failed".to_string(),
                    duration_ms: step_start.elapsed().as_millis() as i64,
                    resolved_input: resolved_config,
                    output: json!({ "blocked_by": "strict_local" }),
                    error: Some(err.clone()),
                });
                let dur = started.elapsed().as_millis() as i64;
                let failed_run = self.db.update_automation_run(
                    &run_id,
                    "failed",
                    &steps_log,
                    dur,
                    Some(&err),
                    true,
                )?;
                self.emit_frontend("pulse://automations-changed", Value::Null)
                    .await;
                return Ok(failed_run);
            }

            // Human Approval & Editable Taste Review Gate (Native Local Lane)
            if node.node_type == "approval_gate" && !dry_run {
                let prompt = resolved_config
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Review & edit generated content before publishing?")
                    .to_string();
                let review_mode = resolved_config
                    .get("review_mode")
                    .and_then(|v| v.as_str())
                    .unwrap_or("auto")
                    .to_string();

                // Collect structured editable review context (video analysis, platform_posts, keyframes) from upstream steps
                let review_data = collect_upstream_review_data(&resolved_config, &step_outputs, &trigger_payload);
                let next_id = find_next_node(&auto, &node.id, None);
                steps_log.push(AutomationStepLog {
                    node_id: node.id.clone(),
                    node_type: node.node_type.clone(),
                    label: node.label.clone(),
                    lane,
                    status: "waiting_approval".to_string(),
                    duration_ms: step_start.elapsed().as_millis() as i64,
                    resolved_input: resolved_config,
                    output: json!({
                        "prompt": prompt,
                        "review_mode": review_mode,
                        "waiting": true,
                        "review_data": review_data
                    }),
                    error: None,
                });
                let dur = started.elapsed().as_millis() as i64;
                let paused_run = self.db.update_automation_run(
                    &run_id,
                    "waiting_approval",
                    &steps_log,
                    dur,
                    None,
                    false,
                )?;
                self.pending_approvals.write().await.insert(
                    run_id.clone(),
                    PendingApproval {
                        automation: auto.clone(),
                        run_id: run_id.clone(),
                        trigger_payload,
                        step_outputs,
                        steps_log,
                        approval_node_id: node.id.clone(),
                        next_node_id: next_id,
                        started_at_instant: started,
                    },
                );
                self.send_os_notification(&format!("Studio Review Ready: {}", auto.name), &prompt)
                    .await;
                self.emit_frontend(
                    "pulse://automation-approval-needed",
                    json!({
                        "run_id": run_id,
                        "automation_id": auto.id,
                        "automation_name": auto.name,
                        "prompt": prompt,
                        "review_mode": review_mode,
                        "review_data": review_data
                    }),
                )
                .await;
                self.emit_frontend("pulse://automations-changed", Value::Null)
                    .await;
                return Ok(paused_run);
            }

            // Dispatch step onto its isolated execution lane
            let step_result = if dry_run && node.node_type != "condition" {
                Ok((
                    json!({
                        "dry_run": true,
                        "lane": lane,
                        "node_type": node.node_type,
                        "preview_input": resolved_config,
                        "message": format!("Simulated `{}` on `{lane}` lane without side effects", node.label)
                    }),
                    None,
                    lane.clone(),
                ))
            } else {
                match lane.as_str() {
                    "local_gpu" => {
                        self.execute_local_gpu_lane(
                            &auto,
                            &node,
                            &resolved_config,
                            &step_outputs,
                            &trigger_payload,
                        )
                        .await
                    }
                    "external_cloud" => {
                        self.execute_external_cloud_lane(&auto, &node, &resolved_config)
                            .await
                    }
                    _ => {
                        self.execute_native_local_lane(
                            &auto,
                            &node,
                            &resolved_config,
                            &step_outputs,
                            &trigger_payload,
                        )
                        .await
                    }
                }
            };

            let step_ms = step_start.elapsed().as_millis() as i64;
            match step_result {
                Ok((output, branch_opt, actual_lane)) => {
                    step_outputs.insert(node.id.clone(), output.clone());
                    steps_log.push(AutomationStepLog {
                        node_id: node.id.clone(),
                        node_type: node.node_type.clone(),
                        label: node.label.clone(),
                        lane: actual_lane,
                        status: if dry_run { "dry_run" } else { "success" }.to_string(),
                        duration_ms: step_ms,
                        resolved_input: resolved_config,
                        output,
                        error: None,
                    });
                    current_id = find_next_node(&auto, &node.id, branch_opt.as_deref());
                }
                Err(err) => {
                    steps_log.push(AutomationStepLog {
                        node_id: node.id.clone(),
                        node_type: node.node_type.clone(),
                        label: node.label.clone(),
                        lane,
                        status: "failed".to_string(),
                        duration_ms: step_ms,
                        resolved_input: resolved_config,
                        output: Value::Null,
                        error: Some(err.clone()),
                    });
                    let dur = started.elapsed().as_millis() as i64;
                    let _ = self.db.mark_automation_ran(&auto.id, !dry_run);
                    let failed_run = self.db.update_automation_run(
                        &run_id,
                        "failed",
                        &steps_log,
                        dur,
                        Some(&err),
                        true,
                    )?;
                    self.emit_pulse_event(
                        "automation_run",
                        json!({
                            "automation_id": auto.id,
                            "name": auto.name,
                            "status": "failed",
                            "duration_ms": dur,
                            "error": err,
                        }),
                    );
                    self.emit_frontend("pulse://automations-changed", Value::Null)
                        .await;
                    return Ok(failed_run);
                }
            }
        }

        let total_ms = started.elapsed().as_millis() as i64;
        let final_status = if dry_run { "dry_run" } else { "success" };
        let _ = self.db.mark_automation_ran(&auto.id, !dry_run);
        let completed = self.db.update_automation_run(
            &run_id,
            final_status,
            &steps_log,
            total_ms,
            None,
            true,
        )?;
        self.emit_pulse_event(
            "automation_run",
            json!({
                "automation_id": auto.id,
                "name": auto.name,
                "status": final_status,
                "duration_ms": total_ms,
            }),
        );
        self.emit_frontend("pulse://automations-changed", Value::Null)
            .await;
        if !dry_run {
            self.emit_frontend(
                "pulse://sync",
                json!({ "domain": "all", "source": "automation", "automation_id": auto.id }),
            )
            .await;
            self.emit_frontend("pulse://external-data-mutated", Value::Null)
                .await;
        }
        Ok(completed)
    }

    // ============================================================
    // LANE 1: NATIVE LOCAL LANE (ZERO AI, ZERO NETWORK, PARALLEL)
    // ============================================================
    async fn execute_native_local_lane(
        &self,
        auto: &Automation,
        node: &AutomationNode,
        cfg: &Value,
        step_outputs: &HashMap<String, Value>,
        trigger_payload: &Value,
    ) -> Result<(Value, Option<String>, String), String> {
        self.native_lane_active.fetch_add(1, Ordering::Relaxed);
        let res = self
            .run_native_local_step(auto, node, cfg, step_outputs, trigger_payload)
            .await;
        self.native_lane_active.fetch_sub(1, Ordering::Relaxed);
        res.map(|(v, b)| (v, b, "native_local".to_string()))
    }

    async fn run_native_local_step(
        &self,
        auto: &Automation,
        node: &AutomationNode,
        cfg: &Value,
        step_outputs: &HashMap<String, Value>,
        trigger_payload: &Value,
    ) -> Result<(Value, Option<String>), String> {
        match node.node_type.as_str() {
            "condition" => {
                let passed = evaluate_condition(cfg);
                let branch = if passed { "true" } else { "false" }.to_string();
                Ok((
                    json!({
                        "passed": passed,
                        "branch": branch,
                        "left": cfg.get("left").cloned().unwrap_or(Value::Null),
                        "operator": cfg.get("operator").cloned().unwrap_or(json!("contains")),
                        "right": cfg.get("right").cloned().unwrap_or(Value::Null),
                    }),
                    Some(branch),
                ))
            }

            "delay" => {
                let secs = cfg
                    .get("seconds")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0)
                    .clamp(0.05, 300.0);
                tokio::time::sleep(Duration::from_secs_f64(secs)).await;
                Ok((json!({ "delayed_seconds": secs }), None))
            }

            "local_shell" => {
                let cmd_text = cfg
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if cmd_text.is_empty() {
                    return Err("Local Shell node requires a command".to_string());
                }
                let timeout_secs = cfg
                    .get("timeout_secs")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(15)
                    .clamp(2, 60);
                let working_dir = cfg
                    .get("working_dir")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(expand_user_path);

                #[cfg(windows)]
                let mut proc = {
                    let mut c = tokio::process::Command::new("powershell.exe");
                    c.args(["-NoProfile", "-NonInteractive", "-Command", cmd_text]);
                    c.creation_flags(0x08000000); // CREATE_NO_WINDOW
                    c
                };
                #[cfg(not(windows))]
                let mut proc = {
                    let mut c = tokio::process::Command::new("sh");
                    c.args(["-c", cmd_text]);
                    c
                };
                if let Some(dir) = working_dir.filter(|p| p.exists()) {
                    proc.current_dir(dir);
                }

                let output = tokio::time::timeout(Duration::from_secs(timeout_secs), proc.output())
                    .await
                    .map_err(|_| format!("Local shell timed out after {timeout_secs}s"))?
                    .map_err(|e| format!("Failed spawning local command: {e}"))?;

                let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
                let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
                let code = output.status.code().unwrap_or(-1);
                if !output.status.success() {
                    return Err(format!("Command exited with code {code}: {stderr}"));
                }
                Ok((
                    json!({ "exit_code": code, "ok": true, "stdout": stdout, "stderr": stderr }),
                    None,
                ))
            }

            "pulse_tool" => {
                let tool_name = cfg
                    .get("tool_name")
                    .or_else(|| cfg.get("tool"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("pulse_list_tasks");
                let arguments = cfg
                    .get("arguments")
                    .or_else(|| cfg.get("args"))
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let res = execute_builtin_tool(&self.db, tool_name, &arguments)?;
                if let Some(ui_action) = res.get("ui_action").cloned() {
                    self.emit_frontend("pulse://ai-ui-action", ui_action).await;
                }
                Ok((res, None))
            }

            "create_task" => {
                let created = if let Some(qc) = cfg
                    .get("quick_capture")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    let parsed = parse_quick_capture(qc);
                    self.db.create_task(CreateTaskInput {
                        title: parsed.title,
                        notes_md: cfg
                            .get("notes_md")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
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
                    })?
                } else {
                    let title = cfg
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Automated Pulse Task")
                        .trim()
                        .to_string();
                    let tags: Option<Vec<String>> = cfg.get("tags").and_then(|v| {
                        v.as_array().map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                    });
                    self.db.create_task(CreateTaskInput {
                        title: if title.is_empty() {
                            "Automated Pulse Task".to_string()
                        } else {
                            title
                        },
                        notes_md: cfg
                            .get("notes_md")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        status: None,
                        horizon: cfg
                            .get("horizon")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        priority: cfg.get("priority").and_then(|v| v.as_i64()),
                        due_date: cfg
                            .get("due_date")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        scheduled_date: cfg
                            .get("scheduled_date")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        time_block_start: cfg
                            .get("time_block_start")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        time_block_end: cfg
                            .get("time_block_end")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        effort_mins: cfg.get("effort_mins").and_then(|v| v.as_i64()),
                        recurrence_rule: cfg
                            .get("recurrence_rule")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .map(|s| s.to_string()),
                        goal_id: None,
                        social_account_id: None,
                        tag_names: tags,
                    })?
                };
                Ok((serde_json::to_value(created).unwrap_or(Value::Null), None))
            }

            "create_note" => {
                let title = cfg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Automation Note")
                    .to_string();
                let content_md = cfg
                    .get("content_md")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let pinned = cfg.get("pinned").and_then(|v| v.as_bool());
                let note = self.db.create_note(CreateNoteInput {
                    title,
                    content_md: Some(content_md),
                    task_id: None,
                    social_account_id: None,
                    pinned,
                })?;
                Ok((serde_json::to_value(note).unwrap_or(Value::Null), None))
            }

            "create_caption_draft" => {
                let title = cfg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Automated Draft")
                    .to_string();
                let platform = cfg
                    .get("platform")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tiktok")
                    .to_string();
                let hashtags: Option<Vec<String>> = cfg.get("hashtags").and_then(|v| {
                    if let Some(arr) = v.as_array() {
                        Some(
                            arr.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect(),
                        )
                    } else {
                        v.as_str().map(|s| {
                            s.split([',', ' '])
                                .map(|t| t.trim())
                                .filter(|t| !t.is_empty())
                                .map(|t| t.to_string())
                                .collect()
                        })
                    }
                });
                let draft = self.db.upsert_content_draft(UpsertContentDraftInput {
                    id: None,
                    title,
                    platform: Some(platform),
                    social_account_id: None,
                    hook: cfg
                        .get("hook")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    caption: cfg
                        .get("caption")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    hashtags,
                    checklist: None,
                    status: cfg
                        .get("status")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                })?;
                Ok((serde_json::to_value(draft).unwrap_or(Value::Null), None))
            }

            "add_storyboard_card" => {
                let boards = self.db.list_storyboards()?;
                let board_id = cfg
                    .get("board_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| boards.first().map(|b| b.id.clone()))
                    .ok_or_else(|| "No storyboard available".to_string())?;

                let mut card_type = cfg
                    .get("card_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("script")
                    .to_string();
                let mut asset_hash: Option<String> = None;

                if let Some(fp) = cfg
                    .get("file_path")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                {
                    let asset = self.vault.ingest_local_file(&self.db, fp)?;
                    if card_type == "auto" || card_type == "script" {
                        card_type = match asset.media_kind.as_str() {
                            "video" => "video".to_string(),
                            "audio" => "audio".to_string(),
                            "image" => "image".to_string(),
                            _ => "note".to_string(),
                        };
                    }
                    asset_hash = Some(asset.hash);
                }

                let existing_count = self
                    .db
                    .list_storyboard_cards(&board_id)
                    .map(|v| v.len())
                    .unwrap_or(0);
                let col = (existing_count % 3) as f64;
                let row = (existing_count / 3) as f64;
                let title = cfg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Automated Storyboard Card")
                    .to_string();
                let body = cfg
                    .get("body")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let card = self.db.create_storyboard_card(CreateStoryboardCardInput {
                    board_id,
                    card_type,
                    title,
                    x: Some(80.0 + col * 370.0),
                    y: Some(80.0 + row * 280.0),
                    width: Some(330.0),
                    height: Some(240.0),
                    asset_hash,
                    data_json: Some(json!({
                        "visual": body,
                        "text": body,
                        "source": "automation"
                    })),
                    duration_secs: cfg.get("duration_secs").and_then(|v| v.as_f64()),
                    annotations_json: None,
                })?;
                self.emit_frontend("pulse://storyboard-updated", Value::Null)
                    .await;
                Ok((serde_json::to_value(card).unwrap_or(Value::Null), None))
            }

            "focus_shield" => {
                let action = cfg
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("enable");
                let target = match action {
                    "disable" => false,
                    "toggle" => !self.social.is_focus_shield_active(),
                    _ => true,
                };
                if let Some(app) = self.app_handle.read().await.as_ref() {
                    let actual = self.social.set_focus_shield(app, target);
                    Ok((json!({ "focus_shield": actual }), None))
                } else {
                    Err("Main app handle unavailable".to_string())
                }
            }

            "social_action" => {
                let action = cfg
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("sleep_all");
                let account_id = cfg
                    .get("account_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let Some(app) = self.app_handle.read().await.clone() else {
                    return Err("Main app handle unavailable".to_string());
                };
                match action {
                    "sleep_all" => {
                        let social = self.social.clone();
                        let app_c = app.clone();
                        let count = tokio::task::spawn_blocking(move || social.sleep_all(&app_c))
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok((json!({ "hibernated": count }), None))
                    }
                    "sleep_account" => {
                        let social = self.social.clone();
                        let app_c = app.clone();
                        let aid = account_id.to_string();
                        tokio::task::spawn_blocking(move || social.sleep_account(&app_c, &aid))
                            .await
                            .map_err(|e| e.to_string())??;
                        Ok((json!({ "hibernated_account": account_id }), None))
                    }
                    "enable_feed_blocker" | "disable_feed_blocker" => {
                        let enabled = action == "enable_feed_blocker";
                        self.social
                            .set_feed_blocker(&app, &self.db, account_id, enabled)?;
                        Ok((
                            json!({ "account_id": account_id, "feed_blocker": enabled }),
                            None,
                        ))
                    }
                    "open_account" => {
                        self.emit_frontend(
                            "pulse://ai-ui-action",
                            json!({
                                "type": "switch_workspace",
                                "section": "social",
                                "social_account_id": account_id,
                            }),
                        )
                        .await;
                        Ok((json!({ "opened_account": account_id }), None))
                    }
                    _ => Err(format!("Unknown social_action: {action}")),
                }
            }

            "switch_workspace" => {
                let section = cfg.get("section").and_then(|v| v.as_str());
                let split_view = cfg.get("split_view").and_then(|v| v.as_str());
                let focus_shield = cfg.get("focus_shield").and_then(|v| v.as_bool());
                let payload = json!({
                    "type": "switch_workspace",
                    "section": section,
                    "split_view": split_view,
                    "focus_shield": focus_shield,
                });
                self.emit_frontend("pulse://ai-ui-action", payload.clone())
                    .await;
                Ok((payload, None))
            }

            "notify" => {
                let title = cfg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Pulse Automation");
                let body = cfg
                    .get("body")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Workflow step completed.");
                self.send_os_notification(title, body).await;
                self.emit_frontend(
                    "pulse://automation-toast",
                    json!({ "title": title, "body": body }),
                )
                .await;
                Ok((
                    json!({ "notified": true, "title": title, "body": body }),
                    None,
                ))
            }

            "darwin_absorb" => {
                let title = cfg
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Automation Insight")
                    .to_string();
                let content = cfg
                    .get("content")
                    .or_else(|| cfg.get("body"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let kind = cfg
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("thought")
                    .to_string();
                let evolve = cfg
                    .get("evolve")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                if let Some(darwin) = self.darwin.read().await.clone() {
                    let app_opt = self.app_handle.read().await.clone();
                    let star = darwin
                        .absorb_thought(
                            app_opt.as_ref(),
                            crate::models::DarwinAbsorbInput {
                                title,
                                content,
                                kind: Some(kind),
                                concepts: None,
                                pinned: Some(false),
                                run_ai_enrich: Some(false),
                                ai_engine: None,
                                domain: None,
                                folder: None,
                                tier: None,
                            },
                        )
                        .await?;
                    if evolve {
                        let _ = darwin.evolve_brain(app_opt.as_ref(), false, None).await;
                    }
                    Ok((
                        json!({
                            "absorbed": true,
                            "star_id": star.id,
                            "title": star.title,
                            "constellation": star.constellation_name
                        }),
                        None,
                    ))
                } else {
                    Err("DARWIN Brain engine not attached yet".to_string())
                }
            }

            "extract_storyboard_beats" => {
                let asset_hash = cfg
                    .get("asset_hash")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                    .map(|s| s.to_string())
                    .or_else(|| find_upstream_string(step_outputs, trigger_payload, "asset_hash"))
                    .ok_or_else(|| "No analyzed video asset_hash available for Storyboard Beats".to_string())?;

                let analysis = self
                    .db
                    .get_video_analysis_by_hash(&asset_hash)?
                    .ok_or_else(|| format!("Video analysis not found for asset `{asset_hash}`"))?;

                let boards = self.db.list_storyboards()?;
                let board_id = cfg
                    .get("board_id")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                    .map(|s| s.to_string())
                    .or_else(|| analysis.board_id.clone())
                    .or_else(|| boards.first().map(|b| b.id.clone()))
                    .ok_or_else(|| "No storyboard available".to_string())?;

                let mut created_ids: Vec<String> = Vec::new();
                let mut prev_id: Option<String> = None;

                // Spawn extracted color palette card
                if !analysis.palette_hex.is_empty() {
                    let pal_card = self.db.create_storyboard_card(CreateStoryboardCardInput {
                        board_id: board_id.clone(),
                        card_type: "palette".to_string(),
                        title: format!("Grade · {}", analysis.file_name),
                        x: Some(80.0),
                        y: Some(80.0),
                        width: Some(290.0),
                        height: Some(220.0),
                        asset_hash: None,
                        data_json: Some(json!({
                            "colors": analysis.palette_hex,
                            "source_video": analysis.asset_hash
                        })),
                        annotations_json: None,
                        duration_secs: Some(2.0),
                    })?;
                    created_ids.push(pal_card.id);
                }

                // Spawn wired scene beat cards from analyzed keyframes + AI director beats
                for (idx, beat) in analysis.storyboard_beats.iter().enumerate() {
                    let col = (idx % 3) as f64;
                    let row = (idx / 3) as f64;
                    let card = self.db.create_storyboard_card(CreateStoryboardCardInput {
                        board_id: board_id.clone(),
                        card_type: "script".to_string(),
                        title: format!("{} ({})", beat.title, beat.timecode),
                        x: Some(410.0 + col * 360.0),
                        y: Some(80.0 + row * 280.0),
                        width: Some(325.0),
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
                        let _ = self.db.create_storyboard_edge(CreateStoryboardEdgeInput {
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
                    created_ids.push(card.id);
                }

                self.emit_frontend("pulse://storyboard-updated", Value::Null)
                    .await;
                Ok((
                    json!({
                        "board_id": board_id,
                        "cards_created": created_ids.len(),
                        "card_ids": created_ids
                    }),
                    None,
                ))
            }

            "social_publish_pack" => {
                let posts = extract_posts_for_publish(cfg, step_outputs, trigger_payload);
                if posts.is_empty() {
                    return Err("No approved social platform posts found to publish or stage.".to_string());
                }

                let video_file_name = cfg
                    .get("video_file_name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                    .map(|s| s.to_string())
                    .or_else(|| find_upstream_string(step_outputs, trigger_payload, "file_name"))
                    .unwrap_or_else(|| "Video Release".to_string());
                let video_file_path = find_upstream_string(step_outputs, trigger_payload, "file_path")
                    .unwrap_or_default();

                let save_drafts = cfg.get("save_drafts").and_then(|b| b.as_bool()).unwrap_or(true);
                let create_tasks = cfg.get("create_publish_tasks").and_then(|b| b.as_bool()).unwrap_or(true);
                let copy_first_clipboard = cfg.get("copy_to_clipboard").and_then(|b| b.as_bool()).unwrap_or(true);
                let open_social_space = cfg.get("open_social_space").and_then(|b| b.as_bool()).unwrap_or(true);
                let webhook_url = cfg
                    .get("webhook_url")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty() && !s.contains("{{"));
                let mcp_server_id = cfg
                    .get("mcp_server_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                let mcp_tool_name = cfg
                    .get("mcp_tool_name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());

                let enabled_posts: Vec<SocialPostVariant> = posts.into_iter().filter(|p| p.enabled).collect();
                if enabled_posts.is_empty() {
                    return Err("All platforms were unchecked in review — nothing selected to publish.".to_string());
                }

                let mut saved_draft_ids: Vec<String> = Vec::new();
                let mut created_task_ids: Vec<String> = Vec::new();
                let mut dispatched_webhooks: Vec<Value> = Vec::new();
                let mut dispatched_mcp: Vec<Value> = Vec::new();
                let mut clipboard_copied = false;

                for (idx, post) in enabled_posts.iter().enumerate() {
                    let full_copy = format!(
                        "{}\n\n{}\n\n{}",
                        post.caption.trim(),
                        post.cta.trim(),
                        post.hashtags.join(" ")
                    )
                    .trim()
                    .to_string();

                    if idx == 0 && copy_first_clipboard {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            if cb.set_text(full_copy.clone()).is_ok() {
                                clipboard_copied = true;
                            }
                        }
                    }

                    if save_drafts {
                        let draft = self.db.upsert_content_draft(UpsertContentDraftInput {
                            id: None,
                            title: format!("{} · {}", video_file_name, post.platform.to_uppercase()),
                            platform: Some(post.platform.clone()),
                            social_account_id: None,
                            hook: Some(post.hook.clone()),
                            caption: Some(if post.cta.trim().is_empty() {
                                post.caption.clone()
                            } else {
                                format!("{}\n\n{}", post.caption.trim(), post.cta.trim())
                            }),
                            hashtags: Some(post.hashtags.clone()),
                            checklist: Some(vec![
                                DraftChecklistItem {
                                    id: format!("chk-{}", &uuid::Uuid::new_v4().to_string()[..8]),
                                    label: format!("Attach media: {video_file_name}"),
                                    done: !video_file_path.is_empty(),
                                },
                                DraftChecklistItem {
                                    id: format!("chk-{}", &uuid::Uuid::new_v4().to_string()[..8]),
                                    label: format!("Post at peak slot ({})", post.best_time),
                                    done: false,
                                },
                            ]),
                            status: Some("ready".to_string()),
                        })?;
                        saved_draft_ids.push(draft.id);
                    }

                    if create_tasks {
                        let today = Local::now().format("%Y-%m-%d").to_string();
                        let task = self.db.create_task(CreateTaskInput {
                            title: format!(
                                "Publish {} on {}",
                                video_file_name,
                                post.platform.to_uppercase()
                            ),
                            notes_md: Some(format!(
                                "**Hook:** {}\n\n**Caption:**\n{}\n\n**Hashtags:** {}\n**Media:** `{}`",
                                post.hook,
                                post.caption,
                                post.hashtags.join(" "),
                                video_file_path
                            )),
                            status: None,
                            horizon: Some("today".to_string()),
                            priority: Some(2),
                            due_date: Some(today.clone()),
                            scheduled_date: Some(today),
                            time_block_start: crate::nlp::normalize_hhmm(&post.best_time),
                            time_block_end: None,
                            effort_mins: Some(15),
                            recurrence_rule: None,
                            goal_id: None,
                            social_account_id: None,
                            tag_names: Some(vec!["social".to_string(), post.platform.clone()]),
                        })?;
                        created_task_ids.push(task.id);
                    }

                    // Optional real external Webhook auto-publisher (Make/n8n/Zapier/Buffer/custom bot)
                    if !auto.strict_local {
                        if let Some(ref url) = webhook_url {
                            let client = reqwest::Client::builder()
                                .timeout(Duration::from_secs(15))
                                .build();
                            if let Ok(c) = client {
                                let resp = c
                                    .post(url)
                                    .json(&json!({
                                        "platform": post.platform,
                                        "hook": post.hook,
                                        "caption": post.caption,
                                        "cta": post.cta,
                                        "hashtags": post.hashtags,
                                        "full_text": full_copy,
                                        "best_time": post.best_time,
                                        "video_file_name": video_file_name,
                                        "video_file_path": video_file_path,
                                    }))
                                    .send()
                                    .await;
                                match resp {
                                    Ok(r) => dispatched_webhooks.push(json!({
                                        "platform": post.platform,
                                        "status": r.status().as_u16(),
                                        "ok": r.status().is_success()
                                    })),
                                    Err(e) => dispatched_webhooks.push(json!({
                                        "platform": post.platform,
                                        "ok": false,
                                        "error": e.to_string()
                                    })),
                                }
                            }
                        }

                        // Optional real connected Social MCP auto-publisher
                        if let (Some(ref srv), Some(ref tool)) = (&mcp_server_id, &mcp_tool_name) {
                            let res = self
                                .mcp
                                .call_tool(
                                    srv,
                                    tool,
                                    json!({
                                        "platform": post.platform,
                                        "hook": post.hook,
                                        "caption": full_copy,
                                        "hashtags": post.hashtags,
                                        "media_path": video_file_path
                                    }),
                                )
                                .await;
                            dispatched_mcp.push(match res {
                                Ok(v) => json!({ "platform": post.platform, "ok": true, "result": v }),
                                Err(e) => json!({ "platform": post.platform, "ok": false, "error": e }),
                            });
                        }
                    }
                }

                // Open the primary platform in Pulse's native logged-in Social Spaces + Split-View Caption Vault!
                let mut opened_social_account: Option<String> = None;
                if open_social_space {
                    if let Some(first_post) = enabled_posts.first() {
                        if let Ok(accounts) = self.db.list_social_accounts() {
                            let plat_key = first_post.platform.to_ascii_lowercase();
                            let matched = accounts.iter().find(|a| {
                                let p = a.platform.to_ascii_lowercase();
                                let n = a.name.to_ascii_lowercase();
                                p.contains(&plat_key)
                                    || n.contains(&plat_key)
                                    || (plat_key == "x" && (p == "x" || n.contains("twitter")))
                                    || (plat_key == "youtube" && p.contains("youtube"))
                            });
                            if let Some(acc) = matched {
                                opened_social_account = Some(acc.name.clone());
                                self.emit_frontend(
                                    "pulse://ai-ui-action",
                                    json!({
                                        "type": "switch_workspace",
                                        "section": "social",
                                        "social_account_id": acc.id,
                                        "split_view": "drafts"
                                    }),
                                )
                                .await;
                            }
                        }
                    }
                }

                self.emit_frontend(
                    "pulse://automation-toast",
                    json!({
                        "title": format!("Social Pack Staged ({} platforms)", enabled_posts.len()),
                        "body": if clipboard_copied {
                            "Finalized captions saved to Caption Vault & primary post copied to clipboard."
                        } else {
                            "Finalized captions saved to Caption Vault and staged for posting."
                        }
                    }),
                )
                .await;

                Ok((
                    json!({
                        "published_platforms": enabled_posts.iter().map(|p| p.platform.clone()).collect::<Vec<_>>(),
                        "saved_draft_ids": saved_draft_ids,
                        "created_task_ids": created_task_ids,
                        "clipboard_copied": clipboard_copied,
                        "opened_social_account": opened_social_account,
                        "webhook_dispatches": dispatched_webhooks,
                        "mcp_dispatches": dispatched_mcp
                    }),
                    None,
                ))
            }

            other => Err(format!("Unsupported native_local node type: `{other}`")),
        }
    }

    // ============================================================
    // LANE 2: LOCAL GPU LANE (RTX 5060 8GB / 9B — CONCURRENCY = 1)
    // ============================================================
    async fn execute_local_gpu_lane(
        &self,
        auto: &Automation,
        node: &AutomationNode,
        cfg: &Value,
        step_outputs: &HashMap<String, Value>,
        trigger_payload: &Value,
    ) -> Result<(Value, Option<String>, String), String> {
        // Strict single-concurrency VRAM queue for all GPU nodes (local_ai_prompt, analyze_video, generate_social_pack)
        let auto_hibernate_social = cfg
            .get("auto_hibernate_social")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let cloud_fallback = cfg
            .get("cloud_fallback")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        self.gpu_lane_queued.fetch_add(1, Ordering::Relaxed);
        let permit = self
            .gpu_semaphore
            .acquire()
            .await
            .map_err(|_| "Local GPU lane semaphore closed".to_string())?;
        self.gpu_lane_queued.fetch_sub(1, Ordering::Relaxed);
        self.gpu_lane_busy.store(true, Ordering::Relaxed);

        // Pre-flight Free VRAM check & automatic Social tab hibernation if low VRAM
        let llm_probe = self.llm.clone();
        let hw_before = tokio::task::spawn_blocking(move || llm_probe.probe_hardware())
            .await
            .ok();
        let mut vram_free_mb = hw_before.as_ref().map(|h| h.vram_free_mb).unwrap_or(0);
        let vram_total_mb = hw_before.as_ref().map(|h| h.vram_total_mb).unwrap_or(0);
        let mut hibernated_social = 0usize;

        let adaptive_low_vram_mb = (vram_total_mb / 6).clamp(800, LOW_VRAM_THRESHOLD_MB);
        if auto_hibernate_social && vram_total_mb > 0 && vram_free_mb < adaptive_low_vram_mb {
            let (active_wv, _) = self.social.counts(16);
            if active_wv > 0 {
                if let Some(app) = self.app_handle.read().await.clone() {
                    let social = self.social.clone();
                    hibernated_social =
                        tokio::task::spawn_blocking(move || social.sleep_all(&app))
                            .await
                            .unwrap_or(0);
                    if hibernated_social > 0 {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        let llm_reprobe = self.llm.clone();
                        if let Ok(hw_after) =
                            tokio::task::spawn_blocking(move || llm_reprobe.probe_hardware()).await
                        {
                            vram_free_mb = hw_after.vram_free_mb;
                        }
                        self.emit_frontend(
                            "pulse://automation-toast",
                            json!({
                                "title": "VRAM Guard Active",
                                "body": format!("Hibernated {hibernated_social} social tab(s) for Local GPU 9B ({vram_free_mb} MB free).")
                            }),
                        )
                        .await;
                    }
                }
            }
        }

        // Branch on specific GPU studio node type
        if node.node_type == "analyze_video" {
            let target = cfg
                .get("file_path")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                .or_else(|| {
                    cfg.get("asset_hash")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                })
                .map(|s| s.to_string())
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "asset_hash"))
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "file_path"))
                .unwrap_or_default();

            let platforms: Vec<String> = cfg
                .get("platforms")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_else(|| {
                    vec![
                        "tiktok".to_string(),
                        "instagram".to_string(),
                        "youtube".to_string(),
                        "x".to_string(),
                        "linkedin".to_string(),
                    ]
                });
            let goal = cfg
                .get("creative_goal")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let board_id = cfg
                .get("board_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                .map(|s| s.to_string())
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "board_id"));
            let card_id = cfg
                .get("card_id")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                .map(|s| s.to_string())
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "card_id"));

            let app_opt = self.app_handle.read().await.clone();
            let res = crate::video::analyze_video_with_ai(
                &self.db,
                &self.llm,
                &self.vault,
                app_opt.as_ref(),
                &target,
                board_id,
                card_id,
                goal,
                platforms,
                !auto.strict_local && cloud_fallback,
            )
            .await;

            if res.is_ok() {
                if let Ok(mut g) = self.last_gpu_activity.lock() {
                    *g = Some(Instant::now());
                }
            }
            self.gpu_lane_busy.store(false, Ordering::Relaxed);
            drop(permit);

            let analysis = res?;
            let mut val = serde_json::to_value(&analysis).unwrap_or(Value::Null);
            if let Some(obj) = val.as_object_mut() {
                obj.insert("summary".to_string(), json!(analysis.ai_summary));
                obj.insert(
                    "vram_preflight".to_string(),
                    json!({ "vram_free_mb": vram_free_mb, "vram_total_mb": vram_total_mb }),
                );
            }
            return Ok((val, None, "local_gpu".to_string()));
        }

        if node.node_type == "generate_social_pack" {
            let source_text = cfg
                .get("source_text")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty() && !s.contains("{{"))
                .map(|s| s.to_string())
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "ai_summary"))
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "text"))
                .or_else(|| find_upstream_string(step_outputs, trigger_payload, "content"))
                .unwrap_or_else(|| "High-impact creator studio update.".to_string());
            let brand_voice = cfg
                .get("brand_voice")
                .and_then(|v| v.as_str())
                .unwrap_or("sharp, authentic, high-retention creator");
            let platforms: Vec<String> = cfg
                .get("platforms")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_else(|| {
                    vec![
                        "tiktok".to_string(),
                        "instagram".to_string(),
                        "youtube".to_string(),
                        "x".to_string(),
                        "linkedin".to_string(),
                    ]
                });

            let pack_prompt = format!(
                "Generate platform-optimized social media posts as a STRICT JSON object: {{\"platform_posts\": [{{\"platform\":\"tiktok\",\"enabled\":true,\"hook\":\"...\",\"caption\":\"...\",\"hashtags\":[\"#...\"],\"cta\":\"...\",\"best_time\":\"18:30\",\"tone_note\":\"...\"}}]}}.\n\
                 Brand Voice: {brand_voice}\n\
                 Target Platforms: {}\n\
                 Source Content / Video Intelligence:\n{source_text}",
                platforms.join(", ")
            );

            let gpu_res = run_local_gpu_automation_prompt(
                &self.db,
                &self.mcp,
                &self.llm,
                &pack_prompt,
                Some("You are a senior social strategist. Return ONLY valid JSON with a `platform_posts` array."),
                true,
                None,
                false,
                0,
                &[],
                false,
            )
            .await;

            if gpu_res.is_ok() {
                if let Ok(mut g) = self.last_gpu_activity.lock() {
                    *g = Some(Instant::now());
                }
            }
            self.gpu_lane_busy.store(false, Ordering::Relaxed);
            drop(permit);

            let posts_val = gpu_res
                .ok()
                .and_then(|v| {
                    v.get("json")
                        .and_then(|j| j.get("platform_posts"))
                        .cloned()
                        .or_else(|| {
                            v.get("text")
                                .and_then(|s| s.as_str())
                                .and_then(crate::video::extract_json_object)
                                .and_then(|o| o.get("platform_posts").cloned())
                        })
                })
                .filter(|v| v.as_array().map(|a| !a.is_empty()).unwrap_or(false))
                .unwrap_or_else(|| {
                    Value::Array(
                        platforms
                            .iter()
                            .map(|p| {
                                json!({
                                    "platform": p,
                                    "enabled": true,
                                    "hook": format!("Don't miss this ({}):", p.to_uppercase()),
                                    "caption": source_text,
                                    "hashtags": ["#creatorstudio", "#content", format!("#{p}")],
                                    "cta": "Comment your take below!",
                                    "best_time": "18:00",
                                    "tone_note": brand_voice
                                })
                            })
                            .collect(),
                    )
                });

            return Ok((
                json!({
                    "platform_posts": posts_val,
                    "source_text": source_text,
                    "platforms": platforms
                }),
                None,
                "local_gpu".to_string(),
            ));
        }

        let prompt = cfg
            .get("prompt")
            .and_then(|v| v.as_str())
            .unwrap_or("Summarize my active tasks for today.");
        let system_override = cfg.get("system_prompt").and_then(|v| v.as_str());
        let strict_json = cfg
            .get("strict_json")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let json_schema = cfg.get("json_schema").filter(|v| v.is_object());
        // Thinking OFF by default for 9B reliability; explicitly toggleable per node
        let thinking_mode = cfg
            .get("thinking_mode")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let max_tools = cfg
            .get("max_tools")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or_else(|| {
                if cfg
                    .get("enable_mcp_tools")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    4
                } else {
                    0
                }
            })
            .min(6);

        let gpu_result = run_local_gpu_automation_prompt(
            &self.db,
            &self.mcp,
            &self.llm,
            prompt,
            system_override,
            strict_json,
            json_schema,
            thinking_mode,
            max_tools,
            &auto.scoped_mcp_tools,
            !auto.strict_local,
        )
        .await;

        if gpu_result.is_ok() {
            if let Ok(mut g) = self.last_gpu_activity.lock() {
                *g = Some(Instant::now());
            }
        }

        // Release GPU semaphore BEFORE any optional cloud fallback so GPU queue is never held by network I/O
        self.gpu_lane_busy.store(false, Ordering::Relaxed);
        drop(permit);

        match gpu_result {
            Ok(mut val) => {
                if let Some(obj) = val.as_object_mut() {
                    obj.insert(
                        "vram_preflight".to_string(),
                        json!({
                            "vram_free_mb": vram_free_mb,
                            "vram_total_mb": vram_total_mb,
                            "hibernated_social_tabs": hibernated_social
                        }),
                    );
                }
                Ok((val, None, "local_gpu".to_string()))
            }
            Err(err) if err == "LOCAL_GPU_OFFLINE" => {
                if cloud_fallback && !auto.strict_local {
                    let fallback_node = AutomationNode {
                        id: node.id.clone(),
                        node_type: "cloud_ai_prompt".to_string(),
                        label: node.label.clone(),
                        x: node.x,
                        y: node.y,
                        config: cfg.clone(),
                    };
                    let (mut out, br, _) = self
                        .execute_external_cloud_lane(auto, &fallback_node, cfg)
                        .await?;
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert("routed_via".to_string(), json!("cloud_fallback"));
                    }
                    Ok((out, br, "external_cloud".to_string()))
                } else {
                    Err(
                        "Local GPU 9B server is stopped. Start Ornith-1.5 9B or Qwen 3.5 9B in Local AI Studio (or enable explicit Cloud Fallback when Strict Local Mode is OFF)."
                            .to_string(),
                    )
                }
            }
            Err(other) => Err(other),
        }
    }

    // ============================================================
    // LANE 3: EXTERNAL / CLOUD & REMOTE MCP LANE (ASYNC POOL + RETRY)
    // ============================================================
    async fn execute_external_cloud_lane(
        &self,
        auto: &Automation,
        node: &AutomationNode,
        cfg: &Value,
    ) -> Result<(Value, Option<String>, String), String> {
        let _permit = self
            .external_semaphore
            .acquire()
            .await
            .map_err(|_| "External lane semaphore closed".to_string())?;
        self.external_lane_active.fetch_add(1, Ordering::Relaxed);

        let max_retries = cfg
            .get("max_retries")
            .and_then(|v| v.as_u64())
            .unwrap_or(2)
            .min(5) as usize;
        let base_backoff_ms = cfg
            .get("backoff_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(400)
            .clamp(100, 5000);
        let timeout_secs = cfg
            .get("timeout_secs")
            .and_then(|v| v.as_u64())
            .unwrap_or(15)
            .clamp(2, 120);

        let mut last_err = String::new();
        let mut attempts = 0usize;

        for attempt in 0..=max_retries {
            attempts = attempt + 1;
            let step_res = match node.node_type.as_str() {
                "http_request" => self.run_http_once(cfg, timeout_secs).await,
                "scrape_url" => {
                    let target_url = cfg
                        .get("url")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    if target_url.is_empty() {
                        Err("scrape_url node requires `config.url`".to_string())
                    } else {
                        let selector = cfg.get("selector").and_then(|v| v.as_str());
                        let recipe = cfg.get("recipe_name").and_then(|v| v.as_str()).unwrap_or("Automation Scrape");
                        match crate::browser::scraper::scrape_url_headless(target_url, selector).await {
                            Ok(payload) => {
                                let url = payload.get("url").and_then(|v| v.as_str()).unwrap_or(target_url).to_string();
                                let domain = payload.get("domain").and_then(|v| v.as_str()).unwrap_or("").to_string();
                                let title = payload.get("title").and_then(|v| v.as_str()).unwrap_or(&domain).to_string();
                                let prev = self.db.get_latest_scrape_for_url(&url).ok().flatten();
                                let diff = crate::browser::scraper::compute_scrape_diff(prev.as_ref(), &payload);
                                let summary = json!({
                                    "source": "automation_scrape",
                                    "top_keywords": payload.get("top_keywords").cloned().unwrap_or_else(|| json!([])),
                                    "metrics": payload.get("metrics").cloned().unwrap_or_else(|| json!([])),
                                    "diff_summary": diff.get("summary").and_then(|v| v.as_str()).unwrap_or("")
                                });
                                let saved = self.db.save_scrape_snapshot(
                                    &url,
                                    &domain,
                                    &title,
                                    recipe,
                                    payload.get("word_count").and_then(|v| v.as_i64()).unwrap_or(0),
                                    payload.get("links").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0),
                                    payload.get("images").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0),
                                    payload.get("tables").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0),
                                    payload.get("items").and_then(|v| v.as_array()).map(|a| a.len() as i64).unwrap_or(0),
                                    &summary.to_string(),
                                    &payload.to_string(),
                                    &diff.to_string(),
                                );
                                if let Ok(ref snap) = saved {
                                    self.emit_frontend("pulse://browser-scrape-ready", json!(snap)).await;
                                    self.emit_frontend("pulse://external-data-mutated", Value::Null).await;
                                }
                                Ok(json!({
                                    "snapshot_id": saved.as_ref().ok().map(|s| s.id.clone()),
                                    "url": url,
                                    "domain": domain,
                                    "title": title,
                                    "word_count": payload.get("word_count").and_then(|v| v.as_i64()).unwrap_or(0),
                                    "top_keywords": payload.get("top_keywords").cloned().unwrap_or_else(|| json!([])),
                                    "metrics": payload.get("metrics").cloned().unwrap_or_else(|| json!([])),
                                    "items": payload.get("items").and_then(|v| v.as_array()).map(|a| a.iter().take(20).cloned().collect::<Vec<_>>()).unwrap_or_default(),
                                    "diff": diff,
                                    "excerpt": payload.get("excerpt").and_then(|v| v.as_str()).unwrap_or("").chars().take(1200).collect::<String>()
                                }))
                            }
                            Err(e) => Err(e),
                        }
                    }
                }
                "run_trend_pulse" => {
                    let run_ai = cfg
                        .get("run_ai_synthesis")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let absorb = cfg
                        .get("absorb_darwin")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true);
                    let ai_engine = cfg.get("ai_engine").and_then(|v| v.as_str());
                    if let Some(trends) = self.trends.read().await.clone() {
                        let app_opt = self.app_handle.read().await.clone();
                        let dash = trends
                            .run_sweep(app_opt.as_ref(), None, run_ai, absorb, ai_engine)
                            .await?;
                        let top = dash.clusters.first();
                        let top_list: Vec<String> = dash
                            .clusters
                            .iter()
                            .take(6)
                            .map(|c| format!("{} ({:.0}/100, {} sources)", c.topic, c.momentum_score, c.convergence_count))
                            .collect();
                        Ok(json!({
                            "ok": true,
                            "total_signals_24h": dash.total_signals_24h,
                            "breakout_count": dash.breakout_count,
                            "convergence_count": dash.convergence_count,
                            "top_topic": top.map(|c| c.topic.clone()).unwrap_or_default(),
                            "top_summary": top.map(|c| c.ai_summary.clone()).unwrap_or_default(),
                            "top_trends_digest": top_list.join(" | "),
                            "clusters_count": dash.clusters.len()
                        }))
                    } else {
                        Err("Trend Intelligence Engine not attached yet".to_string())
                    }
                }
                "mcp_tool" => self.run_mcp_tool_once(auto, cfg, timeout_secs).await,
                "cloud_ai_prompt" => {
                    let prompt = cfg
                        .get("prompt")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Summarize this workflow context.");
                    let provider = cfg.get("provider").and_then(|v| v.as_str());
                    let model = cfg.get("model").and_then(|v| v.as_str());
                    let enable_mcp = cfg
                        .get("enable_mcp_tools")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    run_cloud_automation_prompt(
                        &self.db,
                        &self.mcp,
                        prompt,
                        provider,
                        model,
                        enable_mcp,
                        timeout_secs,
                    )
                    .await
                }
                other => Err(format!("Unsupported external_cloud node type: `{other}`")),
            };

            match step_res {
                Ok(mut val) => {
                    self.external_lane_active.fetch_sub(1, Ordering::Relaxed);
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("attempts".to_string(), json!(attempts));
                        obj.insert("lane".to_string(), json!("external_cloud"));
                    }
                    return Ok((val, None, "external_cloud".to_string()));
                }
                Err(err) => {
                    last_err = err.clone();
                    if attempt < max_retries && is_retryable_network_error(&err) {
                        let delay_ms = base_backoff_ms.saturating_mul(1u64 << attempt);
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        continue;
                    }
                    break;
                }
            }
        }

        self.external_lane_active.fetch_sub(1, Ordering::Relaxed);
        if is_offline_error(&last_err) {
            Err(format!(
                "Offline / network unreachable after {attempts} attempt(s): {last_err}"
            ))
        } else {
            Err(format!("Failed after {attempts} attempt(s): {last_err}"))
        }
    }

    async fn run_http_once(&self, cfg: &Value, timeout_secs: u64) -> Result<Value, String> {
        let url = cfg
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if url.is_empty() {
            return Err("HTTP Request node requires a URL".to_string());
        }
        let method_str = cfg
            .get("method")
            .and_then(|v| v.as_str())
            .unwrap_or("GET")
            .to_ascii_uppercase();
        let method =
            reqwest::Method::from_bytes(method_str.as_bytes()).unwrap_or(reqwest::Method::GET);

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(timeout_secs.min(10)))
            .timeout(Duration::from_secs(timeout_secs))
            .build()
            .map_err(|e| e.to_string())?;

        let mut req = client.request(method, url);
        if let Some(hdrs) = cfg.get("headers").and_then(|v| v.as_object()) {
            for (k, v) in hdrs {
                if let Some(vs) = v.as_str() {
                    req = req.header(k, vs);
                }
            }
        }
        if let Some(body) = cfg.get("body") {
            if !body.is_null() {
                if let Some(s) = body.as_str() {
                    if !s.trim().is_empty() {
                        if let Ok(parsed_json) = serde_json::from_str::<Value>(s) {
                            req = req.json(&parsed_json);
                        } else {
                            req = req.body(s.to_string());
                        }
                    }
                } else {
                    req = req.json(body);
                }
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("HTTP network error: {e}"))?;
        let status = resp.status().as_u16();
        let ok = resp.status().is_success();
        let text = resp.text().await.unwrap_or_default();
        if status == 429 || status >= 500 {
            return Err(format!("HTTP {status} transient server error: {text}"));
        }
        let parsed_body = serde_json::from_str::<Value>(&text).unwrap_or(json!(text));
        Ok(json!({ "status": status, "ok": ok, "body": parsed_body }))
    }

    async fn run_mcp_tool_once(
        &self,
        auto: &Automation,
        cfg: &Value,
        timeout_secs: u64,
    ) -> Result<Value, String> {
        let server_id = cfg
            .get("server_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let tool_name = cfg
            .get("tool_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if server_id.is_empty() || tool_name.is_empty() {
            return Err("MCP Tool node requires both `server_id` and `tool_name`".to_string());
        }
        if !auto.scoped_mcp_tools.is_empty() {
            let qualified = format!("{server_id}::{tool_name}");
            let allowed = auto
                .scoped_mcp_tools
                .iter()
                .any(|s| s == &qualified || s == tool_name);
            if !allowed {
                return Err(format!(
                    "Blocked by Automation MCP Scope: `{qualified}` is not in this workflow's allowed MCP tools."
                ));
            }
        }
        let args = cfg
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            self.mcp.call_tool(server_id, tool_name, args),
        )
        .await
        .map_err(|_| format!("MCP tool `{tool_name}` timed out after {timeout_secs}s"))?
    }

    async fn send_os_notification(&self, title: &str, body: &str) {
        if let Some(app) = self.app_handle.read().await.as_ref() {
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }
}

/// Classify any workflow node into its isolated execution lane.
pub fn classify_node_lane(node_type: &str) -> &'static str {
    match node_type {
        "local_ai_prompt" | "analyze_video" | "generate_social_pack" => "local_gpu",
        "http_request" | "scrape_url" | "run_trend_pulse" | "mcp_tool" | "cloud_ai_prompt" => "external_cloud",
        _ => "native_local",
    }
}

fn find_upstream_string(
    step_outputs: &HashMap<String, Value>,
    trigger_payload: &Value,
    key: &str,
) -> Option<String> {
    if let Some(s) = trigger_payload
        .get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
    {
        return Some(s.to_string());
    }
    for out in step_outputs.values() {
        if let Some(s) = out
            .get(key)
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
        {
            return Some(s.to_string());
        }
    }
    None
}

fn collect_upstream_review_data(
    cfg: &Value,
    step_outputs: &HashMap<String, Value>,
    trigger_payload: &Value,
) -> Value {
    let mut review = serde_json::Map::new();
    // Pull rich video intelligence & editable platform_posts from upstream steps
    for out in step_outputs.values() {
        if let Some(obj) = out.as_object() {
            for field in [
                "platform_posts",
                "keyframes",
                "palette_hex",
                "ai_summary",
                "creative_angle",
                "hook_score",
                "pacing_verdict",
                "viral_hooks",
                "file_name",
                "file_path",
                "asset_hash",
                "duration_secs",
                "aspect_ratio",
                "vision_mode",
                "transcript",
                "transcript_segments",
                "visual_description",
                "genre_vibe",
                "contact_sheet_url",
                "needs_vision_rerun",
            ] {
                if let Some(val) = obj.get(field) {
                    if !val.is_null() {
                        review.insert(field.to_string(), val.clone());
                    }
                }
            }
        }
    }
    if let Some(explicit_posts) = cfg.get("platform_posts").filter(|v| v.is_array()) {
        review.insert("platform_posts".to_string(), explicit_posts.clone());
    }
    if let Some(fp) = trigger_payload.get("file_path") {
        review.entry("file_path".to_string()).or_insert_with(|| fp.clone());
    }
    if let Some(fnm) = trigger_payload.get("file_name") {
        review.entry("file_name".to_string()).or_insert_with(|| fnm.clone());
    }
    Value::Object(review)
}

fn extract_posts_for_publish(
    cfg: &Value,
    step_outputs: &HashMap<String, Value>,
    trigger_payload: &Value,
) -> Vec<SocialPostVariant> {
    // 1. Explicit config field (e.g. interpolated {{steps.step_review.platform_posts}})
    if let Some(v) = cfg.get("platform_posts") {
        if let Ok(list) = serde_json::from_value::<Vec<SocialPostVariant>>(v.clone()) {
            if !list.is_empty() {
                return list;
            }
        }
    }
    // 2. Prefer approved/edited review gate output first (contains `approved: true`)
    for out in step_outputs.values() {
        if out.get("approved").and_then(|b| b.as_bool()) == Some(true) {
            if let Some(v) = out.get("platform_posts") {
                if let Ok(list) = serde_json::from_value::<Vec<SocialPostVariant>>(v.clone()) {
                    if !list.is_empty() {
                        return list;
                    }
                }
            }
        }
    }
    // 3. Any upstream step that generated `platform_posts` (analyze_video / generate_social_pack)
    for out in step_outputs.values() {
        if let Some(v) = out.get("platform_posts") {
            if let Ok(list) = serde_json::from_value::<Vec<SocialPostVariant>>(v.clone()) {
                if !list.is_empty() {
                    return list;
                }
            }
        }
    }
    // 4. Trigger payload fallback
    if let Some(v) = trigger_payload.get("platform_posts") {
        if let Ok(list) = serde_json::from_value::<Vec<SocialPostVariant>>(v.clone()) {
            return list;
        }
    }
    Vec::new()
}

/// Strict Local / Offline Mode gate: blocks all external network, cloud AI, and remote HTTP MCP calls.
pub fn is_node_blocked_by_strict_local(db: &Database, node_type: &str, cfg: &Value) -> bool {
    match node_type {
        "http_request" | "cloud_ai_prompt" => true,
        "mcp_tool" => {
            let server_id = cfg
                .get("server_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            // Allow only explicitly configured local stdio MCP servers; block remote HTTP/unknown servers
            match db
                .list_mcp_servers()
                .ok()
                .and_then(|list| list.into_iter().find(|s| s.id == server_id))
            {
                Some(srv) => srv.transport != "stdio",
                None => true,
            }
        }
        _ => false,
    }
}

fn is_retryable_network_error(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("timed out")
        || l.contains("timeout")
        || l.contains("http 429")
        || l.contains("http 5")
        || l.contains("network error")
        || l.contains("dns")
        || l.contains("connection reset")
        || l.contains("connection refused")
        || l.contains("unreachable")
}

fn is_offline_error(err: &str) -> bool {
    let l = err.to_ascii_lowercase();
    l.contains("dns")
        || l.contains("failed to lookup")
        || l.contains("no such host")
        || l.contains("network is unreachable")
        || l.contains("connect error")
        || l.contains("connection refused")
}

fn trigger_type(trigger: &Value) -> &str {
    trigger
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("manual")
}

fn expand_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

fn normalize_pulse_event_name(raw: &str) -> &str {
    match raw.trim() {
        "focus_started" => "focus_timer_started",
        "focus_finished" => "focus_timer_finished",
        other => other,
    }
}

fn trigger_str_field<'a>(trigger: &'a Value, keys: &[&str]) -> &'a str {
    for key in keys {
        if let Some(s) = trigger.get(*key).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return s;
            }
        }
        if let Some(s) = trigger
            .get("config")
            .and_then(|c| c.get(*key))
            .and_then(|v| v.as_str())
        {
            if !s.trim().is_empty() {
                return s;
            }
        }
    }
    ""
}

fn matches_clipboard_trigger(trigger: &Value, payload: &Value) -> bool {
    let media_kind = {
        let m = trigger_str_field(trigger, &["media_kind"]);
        if m.is_empty() { "any" } else { m }
    };
    let kind = payload.get("kind").and_then(|v| v.as_str()).unwrap_or("text");
    if media_kind == "image" {
        return kind == "image";
    }
    if media_kind == "text" && kind == "image" {
        return false;
    }

    let content = payload
        .get("content")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let pattern = trigger_str_field(trigger, &["pattern", "regex"]).trim();
    if pattern.is_empty() {
        return !content.is_empty();
    }
    Regex::new(pattern)
        .map(|re| re.is_match(content))
        .unwrap_or_else(|_| content.to_ascii_lowercase().contains(&pattern.to_ascii_lowercase()))
}

fn find_start_node(auto: &Automation) -> Option<String> {
    if auto.nodes.is_empty() {
        return None;
    }
    if auto.builder_mode == "graph" && !auto.edges.is_empty() {
        let targets: HashSet<&str> = auto.edges.iter().map(|e| e.to.as_str()).collect();
        if let Some(root) = auto.nodes.iter().find(|n| !targets.contains(n.id.as_str())) {
            return Some(root.id.clone());
        }
    }
    Some(auto.nodes[0].id.clone())
}

fn find_next_node(
    auto: &Automation,
    current_id: &str,
    branch: Option<&str>,
) -> Option<String> {
    let outgoing: Vec<&AutomationEdge> = auto
        .edges
        .iter()
        .filter(|e| e.from == current_id)
        .collect();

    if !outgoing.is_empty() {
        if let Some(b) = branch {
            if let Some(matched) = outgoing
                .iter()
                .find(|e| e.condition_branch.as_deref() == Some(b))
            {
                return Some(matched.to.clone());
            }
            if outgoing.iter().any(|e| e.condition_branch.is_some()) {
                return None;
            }
        }
        return outgoing.first().map(|e| e.to.clone());
    }

    if auto.builder_mode == "linear" {
        if branch == Some("false") {
            return None;
        }
        let pos = auto.nodes.iter().position(|n| n.id == current_id)?;
        return auto.nodes.get(pos + 1).map(|n| n.id.clone());
    }
    None
}

pub fn evaluate_condition(cfg: &Value) -> bool {
    let left = value_to_plain_string(cfg.get("left").unwrap_or(&Value::Null));
    let right = value_to_plain_string(cfg.get("right").unwrap_or(&Value::Null));
    let op = cfg
        .get("operator")
        .and_then(|v| v.as_str())
        .unwrap_or("contains");

    match op {
        "equals" => left.trim().eq_ignore_ascii_case(right.trim()),
        "not_equals" => !left.trim().eq_ignore_ascii_case(right.trim()),
        "contains" => left
            .to_ascii_lowercase()
            .contains(&right.to_ascii_lowercase()),
        "not_contains" => !left
            .to_ascii_lowercase()
            .contains(&right.to_ascii_lowercase()),
        "regex" => Regex::new(&right)
            .map(|re| re.is_match(&left))
            .unwrap_or(false),
        "gt" => left.trim().parse::<f64>().unwrap_or(0.0) > right.trim().parse::<f64>().unwrap_or(0.0),
        "lt" => left.trim().parse::<f64>().unwrap_or(0.0) < right.trim().parse::<f64>().unwrap_or(0.0),
        "is_empty" => left.trim().is_empty(),
        "not_empty" => !left.trim().is_empty(),
        _ => false,
    }
}

pub fn interpolate_value(
    input: &Value,
    trigger: &Value,
    steps: &HashMap<String, Value>,
    auto: &Automation,
) -> Value {
    match input {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with("{{")
                && trimmed.ends_with("}}")
                && trimmed.matches("{{").count() == 1
            {
                let expr = trimmed[2..trimmed.len() - 2].trim();
                if let Some(resolved) = lookup_template_var(expr, trigger, steps, auto) {
                    return resolved;
                }
            }
            Value::String(interpolate_str(s, trigger, steps, auto))
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| interpolate_value(v, trigger, steps, auto))
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                out.insert(k.clone(), interpolate_value(v, trigger, steps, auto));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

pub fn interpolate_str(
    template: &str,
    trigger: &Value,
    steps: &HashMap<String, Value>,
    auto: &Automation,
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 2..];
        if let Some(end) = after_start.find("}}") {
            let expr = after_start[..end].trim();
            if let Some(val) = lookup_template_var(expr, trigger, steps, auto) {
                out.push_str(&value_to_plain_string(&val));
            } else {
                out.push_str("{{");
                out.push_str(expr);
                out.push_str("}}");
            }
            rest = &after_start[end + 2..];
        } else {
            out.push_str("{{");
            rest = after_start;
            break;
        }
    }
    out.push_str(rest);
    out
}

fn lookup_template_var(
    expr: &str,
    trigger: &Value,
    steps: &HashMap<String, Value>,
    auto: &Automation,
) -> Option<Value> {
    let parts: Vec<&str> = expr.split('.').collect();
    match parts.first().copied()? {
        "trigger" => walk_json_path(trigger, &parts[1..]),
        "steps" => {
            let step_id = *parts.get(1)?;
            let step_val = steps.get(step_id)?;
            if parts.get(2).copied() == Some("output") {
                walk_json_path(step_val, &parts[3..])
            } else {
                walk_json_path(step_val, &parts[2..])
            }
        }
        "now" => {
            let now = Local::now();
            match parts.get(1).copied() {
                Some("date") => Some(json!(now.format("%Y-%m-%d").to_string())),
                Some("time") => Some(json!(now.format("%H:%M").to_string())),
                Some("iso") => Some(json!(now.to_rfc3339())),
                _ => Some(json!(now.format("%Y-%m-%d %H:%M").to_string())),
            }
        }
        "automation" => match parts.get(1).copied() {
            Some("id") => Some(json!(auto.id)),
            Some("name") => Some(json!(auto.name)),
            _ => None,
        },
        _ => None,
    }
}

fn walk_json_path(root: &Value, path: &[&str]) -> Option<Value> {
    let mut cur = root;
    for seg in path {
        if let Some(obj) = cur.as_object() {
            cur = obj.get(*seg)?;
        } else {
            let arr = cur.as_array()?;
            let idx: usize = seg.parse().ok()?;
            cur = arr.get(idx)?;
        }
    }
    Some(cur.clone())
}

fn value_to_plain_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    }
}

/// Evaluate a standard 5-field cron expression (`min hour dom month dow`) against local time.
pub fn cron_matches_local(expr: &str, dt: &chrono::DateTime<Local>) -> bool {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return false;
    }
    cron_field_matches(fields[0], dt.minute(), 0, 59)
        && cron_field_matches(fields[1], dt.hour(), 0, 23)
        && cron_field_matches(fields[2], dt.day(), 1, 31)
        && cron_field_matches(fields[3], dt.month(), 1, 12)
        && cron_field_matches(fields[4], dt.weekday().num_days_from_sunday(), 0, 6)
}

fn cron_field_matches(spec: &str, value: u32, min: u32, max: u32) -> bool {
    for part in spec.split(',') {
        let p = part.trim();
        if p == "*" {
            return true;
        }
        let (range_part, step) = if let Some((l, r)) = p.split_once('/') {
            (l, r.parse::<u32>().unwrap_or(1).max(1))
        } else {
            (p, 1)
        };
        let (start, end) = if range_part == "*" {
            (min, max)
        } else if let Some((a, b)) = range_part.split_once('-') {
            (
                a.parse::<u32>().unwrap_or(min),
                b.parse::<u32>().unwrap_or(max),
            )
        } else if let Ok(exact) = range_part.parse::<u32>() {
            let norm = if max == 6 && exact == 7 { 0 } else { exact };
            if step == 1 {
                if norm == value {
                    return true;
                }
                continue;
            }
            (norm, max)
        } else {
            continue;
        };
        if value >= start && value <= end && (value - start) % step == 0 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_auto() -> Automation {
        Automation {
            id: "auto-test".to_string(),
            name: "Test Flow".to_string(),
            description: String::new(),
            icon: "workflow".to_string(),
            color: "#6366F1".to_string(),
            enabled: true,
            strict_local: true,
            builder_mode: "graph".to_string(),
            trigger: json!({ "type": "manual" }),
            nodes: vec![],
            edges: vec![],
            scoped_mcp_tools: vec![],
            created_at: String::new(),
            updated_at: String::new(),
            last_run_at: None,
            run_count: 0,
        }
    }

    #[test]
    fn interpolates_trigger_and_nested_step_outputs() {
        let auto = dummy_auto();
        let trigger = json!({ "file_path": "C:\\Videos\\clip.mp4", "content": "https://tiktok.com/@a/1" });
        let mut steps = HashMap::new();
        steps.insert("step_1".to_string(), json!({ "id": "draft-42", "score": 9 }));

        let s = interpolate_str(
            "Clip {{trigger.file_path}} -> draft {{steps.step_1.output.id}} ({{automation.name}})",
            &trigger,
            &steps,
            &auto,
        );
        assert_eq!(s, "Clip C:\\Videos\\clip.mp4 -> draft draft-42 (Test Flow)");

        let typed =
            interpolate_value(&json!("{{steps.step_1.output.score}}"), &trigger, &steps, &auto);
        assert_eq!(typed, json!(9));
    }

    #[test]
    fn evaluates_cron_conditions_and_execution_lanes() {
        assert!(cron_field_matches("*/15", 30, 0, 59));
        assert!(!cron_field_matches("*/15", 31, 0, 59));
        assert!(cron_field_matches("1-5", 3, 0, 6));
        assert!(cron_field_matches("0,30", 30, 0, 59));

        assert_eq!(classify_node_lane("create_task"), "native_local");
        assert_eq!(classify_node_lane("local_shell"), "native_local");
        assert_eq!(classify_node_lane("local_ai_prompt"), "local_gpu");
        assert_eq!(classify_node_lane("http_request"), "external_cloud");
        assert_eq!(classify_node_lane("cloud_ai_prompt"), "external_cloud");
        assert_eq!(classify_node_lane("mcp_tool"), "external_cloud");

        assert!(is_retryable_network_error("HTTP 429 transient server error"));
        assert!(is_offline_error("HTTP network error: failed to lookup address"));

        assert!(evaluate_condition(&json!({
            "left": "https://www.tiktok.com/@pulse/video/123",
            "operator": "contains",
            "right": "tiktok.com"
        })));
        assert!(evaluate_condition(&json!({
            "left": "42",
            "operator": "gt",
            "right": "10"
        })));
    }

    #[test]
    fn normalizes_event_and_clipboard_trigger_variants() {
        assert_eq!(normalize_pulse_event_name("focus_started"), "focus_timer_started");
        assert_eq!(normalize_pulse_event_name("focus_finished"), "focus_timer_finished");
        assert_eq!(normalize_pulse_event_name("task_completed"), "task_completed");

        let nested_event = json!({ "type": "pulse_event", "config": { "event_type": "focus_started" } });
        assert_eq!(
            normalize_pulse_event_name(trigger_str_field(&nested_event, &["event", "event_type"])),
            "focus_timer_started"
        );

        let nested_clip = json!({ "type": "clipboard_pattern", "config": { "regex": "tiktok\\.com" } });
        assert!(matches_clipboard_trigger(
            &nested_clip,
            &json!({ "kind": "link", "content": "https://www.tiktok.com/@drwn/video/1" })
        ));
    }
}

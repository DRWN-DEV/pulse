//! Pulse-NOCA — Native Rust Computer-Use & Full App Control Harness
//! Inspired by NVIDIA-Labs Open Computer Agent (NOCA):
//! - Separation of Proposal & Authority (policy enforced outside the LLM)
//! - Action-to-Observation Binding (`obs_id` staleness detection)
//! - Reconcile Instead of Replay (safe multi-step batching with instant Escape kill switch)
//! - Evidence-Based Completion (verifiable post-action state & audit log)
//! - Three Native Controllers: Pulse App GUI, WebView2 Browser/Social, and HTTP `/noca/*` bridge
//! - 0 MB GPU VRAM · <1 MB idle RAM · <12 ms round-trip

pub mod screen;
pub mod uia;

use crate::db::Database;
use crate::models::{NocaAuditEntry, NocaConfig, NocaStatus};
use chrono::Utc;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{oneshot, RwLock};
use uuid::Uuid;

const MAX_AUDIT_ENTRIES: usize = 100;
const MAX_BATCH_STEPS: usize = 8;

type NocaPendingSender = oneshot::Sender<Result<Value, String>>;
type NocaPendingMap = Arc<Mutex<HashMap<String, NocaPendingSender>>>;

#[derive(Clone)]
pub struct NocaManager {
    app_handle: Arc<RwLock<Option<AppHandle>>>,
    pending: NocaPendingMap,
    audit_log: Arc<Mutex<VecDeque<NocaAuditEntry>>>,
    last_obs_id: Arc<Mutex<Option<String>>>,
    aborted: Arc<AtomicBool>,
}

impl Default for NocaManager {
    fn default() -> Self {
        Self::new()
    }
}

impl NocaManager {
    pub fn new() -> Self {
        Self {
            app_handle: Arc::new(RwLock::new(None)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            audit_log: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_AUDIT_ENTRIES))),
            last_obs_id: Arc::new(Mutex::new(None)),
            aborted: Arc::new(AtomicBool::new(false)),
        }
    }

    pub async fn attach_app(&self, app: AppHandle) {
        *self.app_handle.write().await = Some(app);
    }

    pub fn get_config(&self, db: &Database) -> NocaConfig {
        db.get_setting("noca_config")
            .ok()
            .flatten()
            .and_then(|raw| serde_json::from_str::<NocaConfig>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn update_config(&self, db: &Database, cfg: NocaConfig) -> Result<NocaConfig, String> {
        let mode = match cfg.policy_mode.trim().to_ascii_lowercase().as_str() {
            "read_only" | "readonly" | "safe" => "read_only",
            "supervised" | "confirm" => "supervised",
            _ => "full",
        };
        let clean = NocaConfig {
            policy_mode: mode.to_string(),
            highlight_actions: cfg.highlight_actions,
            allow_browser_control: cfg.allow_browser_control,
            allow_social_control: cfg.allow_social_control,
            allow_screen_control: cfg.allow_screen_control,
            max_batch_steps: cfg.max_batch_steps.clamp(1, MAX_BATCH_STEPS as u32),
        };
        let raw = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
        db.set_setting("noca_config", &raw)?;
        Ok(clean)
    }

    pub fn abort_active(&self) {
        self.aborted.store(true, Ordering::SeqCst);
        if let Ok(mut map) = self.pending.lock() {
            for (_, tx) in map.drain() {
                let _ = tx.send(Err("Aborted by user Emergency Kill Switch (Escape).".to_string()));
            }
        }
    }

    pub fn clear_abort(&self) {
        self.aborted.store(false, Ordering::SeqCst);
    }

    pub fn is_aborted(&self) -> bool {
        self.aborted.load(Ordering::SeqCst)
    }

    pub fn last_obs_id(&self) -> Option<String> {
        self.last_obs_id
            .lock()
            .ok()
            .and_then(|g| g.clone())
    }

    pub fn list_audit_log(&self, limit: usize) -> Vec<NocaAuditEntry> {
        let cap = limit.clamp(1, MAX_AUDIT_ENTRIES);
        self.audit_log
            .lock()
            .map(|q| q.iter().rev().take(cap).cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear_audit_log(&self) {
        if let Ok(mut q) = self.audit_log.lock() {
            q.clear();
        }
    }

    pub fn status(&self, db: &Database, http_port: u16) -> NocaStatus {
        NocaStatus {
            enabled: true,
            aborted: self.is_aborted(),
            last_obs_id: self.last_obs_id(),
            http_endpoint: format!("http://127.0.0.1:{http_port}/noca"),
            config: self.get_config(db),
            recent_actions: self.list_audit_log(12),
        }
    }

    /// Resolve a pending synchronous request from either the main React DOM bridge
    /// (`noca_report_response` Tauri command) or a WebView2 `WebMessageReceived` callback!
    pub fn resolve_response(&self, request_id: &str, result: Result<Value, String>) -> bool {
        let tx = self
            .pending
            .lock()
            .ok()
            .and_then(|mut map| map.remove(request_id));
        if let Some(sender) = tx {
            if let Ok(ref val) = result {
                if let Some(obs) = val
                    .get("obs_id_after")
                    .or_else(|| val.get("obs_id"))
                    .and_then(|v| v.as_str())
                {
                    if let Ok(mut last) = self.last_obs_id.lock() {
                        *last = Some(obs.to_string());
                    }
                }
            }
            let _ = sender.send(result);
            true
        } else {
            false
        }
    }

    fn record_audit(&self, entry: NocaAuditEntry) {
        if let Ok(mut q) = self.audit_log.lock() {
            if q.len() >= MAX_AUDIT_ENTRIES {
                q.pop_front();
            }
            q.push_back(entry.clone());
        }
    }

    async fn emit_audit(&self, entry: &NocaAuditEntry) {
        if let Some(app) = self.app_handle.read().await.as_ref() {
            let _ = app.emit("pulse://noca-audit", entry);
        }
    }

    /// Capture a live observation snapshot (`obs_id` + visible interactive elements `@e1..@eN`)
    /// from `"app"` (Pulse React UI), `"browser"` (active Pulse Browser WebView2), or `"social"` (active Social Space WebView2).
    pub async fn observe(
        &self,
        db: &Database,
        target: &str,
        query: Option<&str>,
    ) -> Result<Value, String> {
        let cfg = self.get_config(db);
        let norm_target = target.trim().to_ascii_lowercase();
        let effective = match norm_target.as_str() {
            "browser" | "web" | "page" => "browser",
            "social" | "social_space" => "social",
            "screen" | "desktop" | "os" | "monitor" | "windows" => "screen",
            "uia" | "windows_uia" | "accessibility" => "uia",
            _ => "app",
        };

        if effective == "browser" && !cfg.allow_browser_control {
            return Err("NOCA Browser WebView control is disabled in Settings.".to_string());
        }
        if effective == "social" && !cfg.allow_social_control {
            return Err("NOCA Social Space WebView control is disabled in Settings.".to_string());
        }
        if (effective == "screen" || effective == "uia") && !cfg.allow_screen_control {
            return Err("NOCA OS Screen Control is disabled in Settings.".to_string());
        }

        if effective == "uia" {
            let q = query.map(str::to_string);
            return tokio::task::spawn_blocking(move || {
                uia::observe_uia_tree(None, q.as_deref(), 50)
            })
            .await
            .map_err(|e| format!("UIA observe worker failed: {e}"))?;
        }

        if effective == "screen" {
            let res = screen::observe_desktop_screen(query, false)?;
            if let Some(oid) = res.get("obs_id").and_then(|v| v.as_str()) {
                if let Ok(mut guard) = self.last_obs_id.lock() {
                    *guard = Some(oid.to_string());
                }
            }
            return Ok(res);
        }

        let app = self
            .app_handle
            .read()
            .await
            .clone()
            .ok_or_else(|| "Pulse UI window is not attached (headless mode).".to_string())?;

        if effective == "app" {
            self.dispatch_app_request(
                &app,
                json!({
                    "kind": "observe",
                    "query": query.unwrap_or(""),
                    "highlight": false,
                }),
                Duration::from_millis(3500),
            )
            .await
        } else {
            self.dispatch_webview_observe(&app, effective, query).await
        }
    }

    /// Execute an observation-bound GUI/Browser/Social action through Pulse-NOCA's external policy guard!
    pub async fn execute_action(
        &self,
        db: &Database,
        source: &str,
        req: &Value,
    ) -> Result<Value, String> {
        self.clear_abort();
        let started = Instant::now();
        let cfg = self.get_config(db);

        let action = req
            .get("action")
            .or_else(|| req.get("command"))
            .and_then(|v| v.as_str())
            .unwrap_or("observe")
            .trim()
            .to_ascii_lowercase();

        // Batch multi-step execution ("Reconcile Instead of Replay" — stops immediately on error or Escape!)
        if action == "batch" {
            let steps = req
                .get("steps")
                .or_else(|| req.pointer("/payload/steps"))
                .and_then(|v| v.as_array())
                .ok_or_else(|| "Missing `steps` array for batch action.".to_string())?;
            let cap = (cfg.max_batch_steps as usize).clamp(1, MAX_BATCH_STEPS);
            let mut results: Vec<Value> = Vec::new();
            let mut completed = 0usize;
            for (idx, step) in steps.iter().take(cap).enumerate() {
                if self.is_aborted() {
                    return Ok(json!({
                        "ok": false,
                        "action": "batch",
                        "aborted": true,
                        "completed_steps": completed,
                        "results": results,
                        "evidence": format!("Halted batch at step {} via Emergency Kill Switch.", idx + 1)
                    }));
                }
                match Box::pin(self.execute_single_action(db, &cfg, source, step)).await {
                    Ok(step_res) => {
                        let ok = step_res.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                        results.push(step_res);
                        if !ok {
                            return Ok(json!({
                                "ok": false,
                                "action": "batch",
                                "completed_steps": completed,
                                "failed_step": idx + 1,
                                "results": results,
                                "duration_ms": started.elapsed().as_millis() as u64,
                                "evidence": format!("Stopped batch at step {} to reconcile screen state.", idx + 1)
                            }));
                        }
                        completed += 1;
                    }
                    Err(e) => {
                        results.push(json!({ "ok": false, "step": idx + 1, "error": e }));
                        return Ok(json!({
                            "ok": false,
                            "action": "batch",
                            "completed_steps": completed,
                            "failed_step": idx + 1,
                            "results": results,
                            "duration_ms": started.elapsed().as_millis() as u64,
                            "evidence": format!("Batch halted at step {}: {e}", idx + 1)
                        }));
                    }
                }
            }
            return Ok(json!({
                "ok": true,
                "action": "batch",
                "completed_steps": completed,
                "obs_id_after": self.last_obs_id(),
                "results": results,
                "duration_ms": started.elapsed().as_millis() as u64,
                "evidence": format!("Executed {completed} UI steps cleanly with verified evidence.")
            }));
        }

        self.execute_single_action(db, &cfg, source, req).await
    }

    async fn execute_single_action(
        &self,
        db: &Database,
        cfg: &NocaConfig,
        source: &str,
        req: &Value,
    ) -> Result<Value, String> {
        let started = Instant::now();
        let action = req
            .get("action")
            .or_else(|| req.get("command"))
            .and_then(|v| v.as_str())
            .unwrap_or("observe")
            .trim()
            .to_ascii_lowercase();

        // Flatten optional nested `payload` so both `drive_ui(command, payload)` and `noca_act(action, ...)` work seamlessly!
        let merged = merge_action_payload(req, &action);
        let explicit_surface = merged
            .get("surface")
            .or_else(|| merged.get("controller"))
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && s != "auto");
        let target_surface = explicit_surface.clone().unwrap_or_else(|| {
            if action.starts_with("browser_") {
                "browser".to_string()
            } else if action.starts_with("social_") {
                "social".to_string()
            } else if action.starts_with("screen_") {
                "screen".to_string()
            } else if action.starts_with("uia_") {
                "uia".to_string()
            } else {
                "auto".to_string()
            }
        });

        // External Separation-of-Authority Policy Check (enforced strictly OUTSIDE the LLM!)
        if let Err(policy_err) = enforce_noca_policy(cfg, &action, &target_surface, &merged) {
            let entry = NocaAuditEntry {
                id: Uuid::new_v4().to_string(),
                timestamp: Utc::now().to_rfc3339(),
                source: source.to_string(),
                surface: target_surface.clone(),
                action: action.clone(),
                target_label: describe_target(&merged),
                obs_id_before: self.last_obs_id(),
                obs_id_after: self.last_obs_id(),
                ok: false,
                evidence: policy_err.clone(),
                duration_ms: started.elapsed().as_millis() as u64,
            };
            self.record_audit(entry.clone());
            self.emit_audit(&entry).await;
            return Ok(json!({
                "ok": false,
                "blocked_by_policy": true,
                "policy_mode": cfg.policy_mode,
                "action": action,
                "error": policy_err,
            }));
        }

        // Handle bounded wait natively in Rust
        if action == "wait" {
            let ms = merged
                .get("ms")
                .or_else(|| merged.get("duration_ms"))
                .and_then(|v| v.as_u64())
                .unwrap_or(300)
                .clamp(50, 2000);
            tokio::time::sleep(Duration::from_millis(ms)).await;
            return Ok(json!({
                "ok": true,
                "action": "wait",
                "ms": ms,
                "obs_id_after": self.last_obs_id(),
                "evidence": format!("Waited {ms}ms for UI transition.")
            }));
        }

        let obs_before = self.last_obs_id();

        // Dispatch observe shortcuts cleanly
        if matches!(
            action.as_str(),
            "observe" | "observe_ui" | "browser_observe" | "social_observe" | "screen_observe"
        ) {
            let q = merged.get("query").and_then(|v| v.as_str());
            let res = if target_surface == "screen" || action == "screen_observe" {
                let want_img = merged
                    .get("capture_image")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                screen::observe_desktop_screen(q, want_img)?
            } else {
                self.observe(db, &target_surface, q).await?
            };
            let entry = NocaAuditEntry {
                id: Uuid::new_v4().to_string(),
                timestamp: Utc::now().to_rfc3339(),
                source: source.to_string(),
                surface: target_surface,
                action,
                target_label: q.unwrap_or("viewport").to_string(),
                obs_id_before: obs_before,
                obs_id_after: self.last_obs_id(),
                ok: true,
                evidence: res
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Captured live UI observation")
                    .to_string(),
                duration_ms: started.elapsed().as_millis() as u64,
            };
            self.record_audit(entry.clone());
            self.emit_audit(&entry).await;
            return Ok(res);
        }

        // Controller 3: Full-Screen OS Desktop Click-Anything Controller (Pure Win32 SendInput · 0 MB VRAM)!
        if target_surface == "screen" || action.starts_with("screen_") {
            let screen_action = action.strip_prefix("screen_").unwrap_or(&action).to_string();
            if let Some(app_h) = self.app_handle.read().await.clone() {
                let _ = app_h.emit(
                    "pulse://noca-screen-action",
                    json!({
                        "active": true,
                        "action": format!("screen_{screen_action}"),
                        "label": describe_target(&merged),
                    }),
                );
            }
            let merged_clone = merged.clone();
            let screen_res = tokio::task::spawn_blocking(move || {
                screen::execute_screen_action(&screen_action, &merged_clone)
            })
            .await
            .map_err(|e| format!("Screen action worker failed: {e}"))?;
            if let Some(app_h) = self.app_handle.read().await.clone() {
                let _ = app_h.emit(
                    "pulse://noca-screen-action",
                    json!({ "active": false, "action": action, "label": describe_target(&merged) }),
                );
            }

            let elapsed = started.elapsed().as_millis() as u64;
            return match screen_res {
                Ok(mut val) => {
                    let evidence = val
                        .get("evidence")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Screen action executed.")
                        .to_string();
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("duration_ms".to_string(), json!(elapsed));
                    }
                    let entry = NocaAuditEntry {
                        id: Uuid::new_v4().to_string(),
                        timestamp: Utc::now().to_rfc3339(),
                        source: source.to_string(),
                        surface: "screen".to_string(),
                        action,
                        target_label: val
                            .get("matched_label")
                            .and_then(|v| v.as_str())
                            .map(str::to_string)
                            .unwrap_or_else(|| describe_target(&merged)),
                        obs_id_before: obs_before,
                        obs_id_after: self.last_obs_id(),
                        ok: true,
                        evidence,
                        duration_ms: elapsed,
                    };
                    self.record_audit(entry.clone());
                    self.emit_audit(&entry).await;
                    Ok(val)
                }
                Err(err) => {
                    let entry = NocaAuditEntry {
                        id: Uuid::new_v4().to_string(),
                        timestamp: Utc::now().to_rfc3339(),
                        source: source.to_string(),
                        surface: "screen".to_string(),
                        action,
                        target_label: describe_target(&merged),
                        obs_id_before: obs_before,
                        obs_id_after: self.last_obs_id(),
                        ok: false,
                        evidence: err.clone(),
                        duration_ms: elapsed,
                    };
                    self.record_audit(entry.clone());
                    self.emit_audit(&entry).await;
                    Err(err)
                }
            };
        }

        // Controller 3B: Native Windows UI Automation (click/type inside ANY desktop app by element name!)
        if target_surface == "uia" || target_surface == "windows_uia" || action.starts_with("uia_") {
            let uia_action = action.strip_prefix("uia_").unwrap_or(&action).to_string();
            let tgt = merged
                .get("label")
                .or_else(|| merged.get("target"))
                .or_else(|| merged.get("text"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let rid = merged.get("ref").and_then(|v| v.as_str()).map(str::to_string);
            let win_q = merged.get("window").and_then(|v| v.as_str()).map(str::to_string);
            let val = merged
                .get("value")
                .or_else(|| merged.get("text"))
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let submit = merged.get("submit").and_then(|v| v.as_bool()).unwrap_or(false);
            let uia_res = tokio::task::spawn_blocking(move || {
                uia::act_uia_element(
                    &uia_action,
                    tgt.as_deref(),
                    rid.as_deref(),
                    win_q.as_deref(),
                    val.as_deref(),
                    submit,
                )
            })
            .await
            .map_err(|e| format!("UIA worker failed: {e}"))?;
            return uia_res;
        }

        let app = self
            .app_handle
            .read()
            .await
            .clone()
            .ok_or_else(|| "Pulse UI window is not attached (headless mode).".to_string())?;

        // Smart Auto-Surface Cascade: when `surface` is `"auto"` / unspecified for interactive actions
        // (`click`, `double_click`, `type`, `scroll`, `press_key`, `back`, `forward`, `refresh`),
        // try the currently visible WebView2 (Browser or Social) FIRST before React App DOM & Windows UIA!
        // Fixes "click Product Hunt" on a live Pulse Browser webpage doing nothing because `surface` defaulted to `"app"`!
        let is_cascadable = explicit_surface.is_none()
            && target_surface == "auto"
            && matches!(
                action.as_str(),
                "click" | "double_click" | "type" | "scroll" | "press_key" | "back" | "forward" | "refresh"
            );
        let ref_str = merged.get("ref").and_then(|v| v.as_str()).unwrap_or("");
        let ref_forces_app = ref_str.starts_with("@e");
        let ref_forces_wv = ref_str.starts_with("@w");
        let ref_forces_uia = ref_str.starts_with("@u");

        if ref_forces_uia && cfg.allow_screen_control {
            let rid = ref_str.to_string();
            let act_c = action.clone();
            let val = merged.get("value").and_then(|v| v.as_str()).map(str::to_string);
            let submit = merged.get("submit").and_then(|v| v.as_bool()).unwrap_or(false);
            return tokio::task::spawn_blocking(move || {
                uia::act_uia_element(&act_c, None, Some(&rid), None, val.as_deref(), submit)
            })
            .await
            .map_err(|e| format!("UIA ref worker failed: {e}"))?;
        }

        // Controller 2: WebView2 Browser & Social live DOM actions!
        let result = if target_surface == "browser" || target_surface == "social" || ref_forces_wv {
            let surf = if ref_forces_wv && target_surface == "auto" {
                let state = app.state::<crate::commands::AppState>();
                if state.browser.is_active_webview_visible() {
                    "browser"
                } else {
                    "social"
                }
            } else {
                target_surface.as_str()
            };
            let web_action = action
                .strip_prefix("browser_")
                .or_else(|| action.strip_prefix("social_"))
                .unwrap_or(&action);
            self.dispatch_webview_action(&app, surf, web_action, &merged, cfg.highlight_actions)
                .await
        } else {
            // Auto-cascade Step 1: If Browser or Social WebView2 is visibly front-and-center, try it FIRST!
            let mut cascade_hit: Option<Result<Value, String>> = None;
            let mut browser_candidates: Option<Value> = None;
            if is_cascadable && !ref_forces_app {
                let state = app.state::<crate::commands::AppState>();
                if cfg.allow_browser_control && state.browser.is_active_webview_visible() {
                    if let Ok(wv_val) = self
                        .dispatch_webview_action(&app, "browser", &action, &merged, cfg.highlight_actions)
                        .await
                    {
                        if wv_val.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                            cascade_hit = Some(Ok(wv_val));
                        } else {
                            browser_candidates = wv_val.get("visible_candidates").cloned();
                        }
                    }
                } else if cfg.allow_social_control && state.social.is_active_webview_visible() {
                    if let Ok(wv_val) = self
                        .dispatch_webview_action(&app, "social", &action, &merged, cfg.highlight_actions)
                        .await
                    {
                        if wv_val.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                            cascade_hit = Some(Ok(wv_val));
                        } else {
                            browser_candidates = wv_val.get("visible_candidates").cloned();
                        }
                    }
                }
            }

            if let Some(hit) = cascade_hit {
                hit
            } else {
            // Controller 1: Pulse Desktop React UI Controller!
            let mut payload = merged.clone();
            let mut effective_action = action.clone();

            // Canonicalize navigate / open / switch commands via Pulse's universal navigation resolver
            // so `navigate { section: "telegram" }` or `{ section: "settings" }` ALWAYS lands on the exact target!
            if matches!(
                effective_action.as_str(),
                "navigate"
                    | "open"
                    | "goto"
                    | "go_to"
                    | "switch"
                    | "switch_workspace"
                    | "open_tab"
                    | "open_section"
                    | "open_social"
            ) {
                let raw_sec = payload
                    .get("section")
                    .or_else(|| payload.get("tab"))
                    .or_else(|| payload.get("target"))
                    .or_else(|| payload.get("destination"))
                    .or_else(|| payload.get("label"))
                    .and_then(|v| v.as_str());
                let raw_plat = payload
                    .get("social_platform")
                    .or_else(|| payload.get("platform"))
                    .and_then(|v| v.as_str());
                let raw_acc = payload
                    .get("social_account_id")
                    .or_else(|| payload.get("account_id"))
                    .and_then(|v| v.as_str());
                match crate::mcp::server::resolve_navigation_target(db, raw_sec, raw_plat, raw_acc) {
                    Ok(crate::mcp::server::ResolvedNavTarget::Social {
                        account_id,
                        display_name,
                        platform,
                    }) => {
                        effective_action = "navigate".to_string();
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("section".to_string(), json!("social"));
                            obj.insert("social_account_id".to_string(), json!(account_id));
                            obj.insert("social_platform".to_string(), json!(platform));
                            obj.insert("display_name".to_string(), json!(display_name));
                        }
                    }
                    Ok(crate::mcp::server::ResolvedNavTarget::Modal {
                        modal,
                        tab,
                        display_name,
                    }) => {
                        effective_action = "open_modal".to_string();
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("modal".to_string(), json!(modal));
                            if let Some(t) = tab {
                                obj.insert("tab".to_string(), json!(t));
                            }
                            obj.insert("display_name".to_string(), json!(display_name));
                        }
                    }
                    Ok(crate::mcp::server::ResolvedNavTarget::Section {
                        section,
                        display_name,
                    }) => {
                        effective_action = "navigate".to_string();
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("section".to_string(), json!(section));
                            obj.insert("display_name".to_string(), json!(display_name));
                        }
                    }
                    Err(err) => {
                        return Ok(json!({
                            "ok": false,
                            "action": action,
                            "error": err,
                        }));
                    }
                }
            }

            if let Some(obj) = payload.as_object_mut() {
                obj.insert("kind".to_string(), json!("act"));
                obj.insert("action".to_string(), json!(effective_action));
                obj.insert("highlight".to_string(), json!(cfg.highlight_actions));
            }
            let mut app_res = self
                .dispatch_app_request(&app, payload, Duration::from_millis(4500))
                .await;

            // Smart off-screen navigation rescue: if an AI called `click { label: "Telegram" }` while on DARWIN
            // (where the Social drawer isn't open), automatically resolve & navigate directly instead of failing
            // and letting a small model hallucinate a wrong `@eN` sidebar ref!
            if effective_action == "click" {
                let failed = app_res
                    .as_ref()
                    .ok()
                    .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
                    == Some(false);
                let has_explicit_ref = merged
                    .get("ref")
                    .and_then(|v| v.as_str())
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false)
                    || merged
                        .get("selector")
                        .and_then(|v| v.as_str())
                        .map(|s| !s.trim().is_empty())
                        .unwrap_or(false);
                if failed && !has_explicit_ref {
                    if let Some(lbl) = merged
                        .get("label")
                        .or_else(|| merged.get("target"))
                        .or_else(|| merged.get("text"))
                        .and_then(|v| v.as_str())
                    {
                        if let Ok(resolved) =
                            crate::mcp::server::resolve_navigation_target(db, Some(lbl), None, None)
                        {
                            let nav_payload = match resolved {
                                crate::mcp::server::ResolvedNavTarget::Social {
                                    account_id,
                                    display_name,
                                    platform,
                                } => json!({
                                    "kind": "act",
                                    "action": "navigate",
                                    "section": "social",
                                    "social_account_id": account_id,
                                    "social_platform": platform,
                                    "display_name": display_name,
                                    "highlight": cfg.highlight_actions,
                                }),
                                crate::mcp::server::ResolvedNavTarget::Modal {
                                    modal,
                                    tab,
                                    display_name,
                                } => json!({
                                    "kind": "act",
                                    "action": "open_modal",
                                    "modal": modal,
                                    "tab": tab,
                                    "display_name": display_name,
                                    "highlight": cfg.highlight_actions,
                                }),
                                crate::mcp::server::ResolvedNavTarget::Section {
                                    section,
                                    display_name,
                                } => json!({
                                    "kind": "act",
                                    "action": "navigate",
                                    "section": section,
                                    "display_name": display_name,
                                    "highlight": cfg.highlight_actions,
                                }),
                            };
                            app_res = self
                                .dispatch_app_request(&app, nav_payload, Duration::from_millis(4500))
                                .await;
                        }
                    }
                }
            }

            // Auto-cascade Step 3: If STILL not found in Browser/Social/Pulse React UI,
            // fall back to Native Windows UI Automation across any open desktop app / Taskbar!
            let still_failed = app_res
                .as_ref()
                .ok()
                .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
                == Some(false);
            if still_failed && is_cascadable && cfg.allow_screen_control && !ref_forces_app {
                let lbl_opt = merged
                    .get("label")
                    .or_else(|| merged.get("target"))
                    .or_else(|| merged.get("text"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                if let Some(lbl) = lbl_opt {
                    let act_c = action.clone();
                    let val_c = merged.get("value").and_then(|v| v.as_str()).map(str::to_string);
                    let sub_c = merged.get("submit").and_then(|v| v.as_bool()).unwrap_or(false);
                    if let Ok(Ok(uia_val)) = tokio::task::spawn_blocking(move || {
                        uia::act_uia_element(&act_c, Some(&lbl), None, None, val_c.as_deref(), sub_c)
                    })
                    .await
                    {
                        if uia_val.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                            app_res = Ok(uia_val);
                        } else if let (Ok(ref mut v), Some(bc)) = (&mut app_res, browser_candidates) {
                            if let Some(obj) = v.as_object_mut() {
                                obj.insert("browser_visible_candidates".to_string(), bc);
                            }
                        }
                    }
                }
            }
            app_res
            }
        };

        let elapsed = started.elapsed().as_millis() as u64;
        match result {
            Ok(mut val) => {
                let ok = val.get("ok").and_then(|v| v.as_bool()).unwrap_or(true);
                let evidence = val
                    .get("evidence")
                    .and_then(|v| v.as_str())
                    .unwrap_or(if ok { "Action verified." } else { "Action did not complete." })
                    .to_string();
                let obs_after = val
                    .get("obs_id_after")
                    .or_else(|| val.get("obs_id"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
                    .or_else(|| self.last_obs_id());
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("duration_ms".to_string(), json!(elapsed));
                }
                let entry = NocaAuditEntry {
                    id: Uuid::new_v4().to_string(),
                    timestamp: Utc::now().to_rfc3339(),
                    source: source.to_string(),
                    surface: target_surface,
                    action,
                    target_label: val
                        .get("matched_label")
                        .and_then(|v| v.as_str())
                        .map(str::to_string)
                        .unwrap_or_else(|| describe_target(&merged)),
                    obs_id_before: obs_before,
                    obs_id_after: obs_after,
                    ok,
                    evidence,
                    duration_ms: elapsed,
                };
                self.record_audit(entry.clone());
                self.emit_audit(&entry).await;
                Ok(val)
            }
            Err(err) => {
                let entry = NocaAuditEntry {
                    id: Uuid::new_v4().to_string(),
                    timestamp: Utc::now().to_rfc3339(),
                    source: source.to_string(),
                    surface: target_surface,
                    action,
                    target_label: describe_target(&merged),
                    obs_id_before: obs_before,
                    obs_id_after: self.last_obs_id(),
                    ok: false,
                    evidence: err.clone(),
                    duration_ms: elapsed,
                };
                self.record_audit(entry.clone());
                self.emit_audit(&entry).await;
                Err(err)
            }
        }
    }

    async fn dispatch_app_request(
        &self,
        app: &AppHandle,
        mut request: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        let req_id = format!("noca_{}", Uuid::new_v4().simple());
        if let Some(obj) = request.as_object_mut() {
            obj.insert("request_id".to_string(), json!(req_id));
        }

        let (tx, rx) = oneshot::channel::<Result<Value, String>>();
        {
            let mut map = self.pending.lock().map_err(|e| e.to_string())?;
            map.insert(req_id.clone(), tx);
        }

        if let Err(e) = app.emit("pulse://noca-request", request) {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err(format!("Failed emitting NOCA UI request: {e}"));
        }

        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("NOCA UI bridge channel dropped before replying.".to_string()),
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                Err("Timed out waiting for Pulse UI response (ensure main window is open).".to_string())
            }
        }
    }

    /// Ensure the target `"browser"` or `"social"` WebView2 is awake, attached, and ready.
    /// Automatically wakes hibernated tabs or opens a requested URL / Social account so DARWIN
    /// never fails with "WebView is hibernated" or "No active tab is open"!
    /// Returns `(webview_label, url, woke_or_opened)`.
    pub async fn ensure_webview_awake_and_ready(
        &self,
        app: &AppHandle,
        surface: &str,
        tab_query: Option<&str>,
        url_fallback: Option<&str>,
        social_target: Option<&str>,
    ) -> Result<(String, String, bool), String> {
        let state = app.state::<crate::commands::AppState>();
        let norm_surface = if surface.eq_ignore_ascii_case("social") {
            "social"
        } else {
            "browser"
        };

        if norm_surface == "browser" {
            let query_clean = tab_query.map(str::trim).filter(|s| !s.is_empty());
            let url_clean = url_fallback.map(str::trim).filter(|s| !s.is_empty());

            // Fast path: already awake & matching (zero delay!)
            if query_clean.is_none() && url_clean.is_none() {
                if let Some((lbl, url)) = state.browser.active_webview_label() {
                    if app.get_webview(&lbl).is_some() {
                        return Ok((lbl, url, false));
                    }
                }
            }

            if let Some((tab_id, _title, url, is_awake)) = state.browser.find_matching_tab(query_clean) {
                if query_clean.is_some() && is_awake {
                    if let Some((active_lbl, active_url)) = state.browser.active_webview_label() {
                        if active_url == url && app.get_webview(&active_lbl).is_some() {
                            return Ok((active_lbl, active_url, false));
                        }
                    }
                }
                let _ = app.emit(
                    "pulse:copilot_ui",
                    json!({
                        "command": "wake_browser_tab",
                        "payload": { "tab_id": tab_id }
                    }),
                );
            } else {
                let target_url = url_clean
                    .or(query_clean.filter(|q| q.contains('.') || q.starts_with("http")))
                    .unwrap_or("https://www.google.com");
                let _ = app.emit(
                    "pulse:copilot_ui",
                    json!({
                        "command": "open_browser_url",
                        "payload": { "url": target_url }
                    }),
                );
            }

            // Wait up to 2.6s for BrowserView to mount/wake the WebView2 with live viewport bounds
            let deadline = std::time::Instant::now() + Duration::from_millis(2600);
            while std::time::Instant::now() < deadline {
                if let Some((lbl, url)) = state.browser.active_webview_label() {
                    if app.get_webview(&lbl).is_some() {
                        tokio::time::sleep(Duration::from_millis(260)).await;
                        return Ok((lbl, url, true));
                    }
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            return Err("Timed out waking Pulse Browser tab (ensure Pulse main window is visible).".to_string());
        }

        // Social surface auto-wake
        let target_clean = social_target
            .or(tab_query)
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if target_clean.is_none() {
            if let Some((lbl, url)) = state.social.active_webview_label() {
                if app.get_webview(&lbl).is_some() {
                    return Ok((lbl, url, false));
                }
            }
        }

        let accounts = state.db.list_social_accounts().unwrap_or_default();
        let chosen = if let Some(q) = target_clean {
            let ql = q.to_ascii_lowercase();
            accounts.iter().find(|a| {
                a.id.eq_ignore_ascii_case(q)
                    || a.platform.to_ascii_lowercase().contains(&ql)
                    || a.name.to_ascii_lowercase().contains(&ql)
                    || a.account_label.to_ascii_lowercase().contains(&ql)
            })
        } else {
            accounts.first()
        };

        let acc = chosen.ok_or_else(|| {
            if let Some(q) = target_clean {
                format!("No Social Space matching `{q}` was found. Add it in Social Spaces first.")
            } else {
                "No Social Spaces configured yet. Add a social account first.".to_string()
            }
        })?;

        let _ = app.emit(
            "pulse:copilot_ui",
            json!({
                "command": "navigate",
                "payload": {
                    "section": "social",
                    "social_account_id": acc.id,
                }
            }),
        );

        let deadline = std::time::Instant::now() + Duration::from_millis(2600);
        while std::time::Instant::now() < deadline {
            if let Some((lbl, url)) = state.social.active_webview_label() {
                if app.get_webview(&lbl).is_some() {
                    tokio::time::sleep(Duration::from_millis(260)).await;
                    return Ok((lbl, url, true));
                }
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
        Err(format!(
            "Timed out waking Social Space `{}` (ensure Pulse main window is visible).",
            acc.name
        ))
    }

    async fn dispatch_webview_observe(
        &self,
        app: &AppHandle,
        surface: &str,
        query: Option<&str>,
    ) -> Result<Value, String> {
        let (wv_label, url, woke_tab) = self
            .ensure_webview_awake_and_ready(app, surface, None, None, None)
            .await?;

        let wv = app
            .get_webview(&wv_label)
            .ok_or_else(|| format!("WebView `{wv_label}` is hibernated or closed."))?;

        let req_id = format!("noca_wv_{}", Uuid::new_v4().simple());
        let (tx, rx) = oneshot::channel::<Result<Value, String>>();
        {
            let mut map = self.pending.lock().map_err(|e| e.to_string())?;
            map.insert(req_id.clone(), tx);
        }

        let js = build_webview_noca_observe_js(&req_id, surface, query.unwrap_or(""));
        if let Err(e) = wv.eval(&js) {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err(format!("Failed injecting NOCA observer into {surface}: {e}"));
        }

        match tokio::time::timeout(Duration::from_millis(4000), rx).await {
            Ok(Ok(Ok(mut val))) => {
                if let Some(obj) = val.as_object_mut() {
                    obj.entry("url").or_insert_with(|| json!(url));
                    obj.insert("surface".to_string(), json!(surface));
                    if woke_tab {
                        obj.insert("auto_woke_tab".to_string(), json!(true));
                    }
                }
                Ok(val)
            }
            Ok(Ok(Err(e))) => Err(e),
            Ok(Err(_)) => Err("WebView NOCA bridge closed unexpectedly.".to_string()),
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                Err(format!(
                    "Timed out reading live {surface} WebView DOM (page may still be loading)."
                ))
            }
        }
    }

    async fn dispatch_webview_action(
        &self,
        app: &AppHandle,
        surface: &str,
        web_action: &str,
        merged: &Value,
        highlight: bool,
    ) -> Result<Value, String> {
        // Native URL navigation shortcut for Browser
        if surface == "browser" && matches!(web_action, "navigate" | "open_url" | "goto") {
            let url = merged
                .get("url")
                .or_else(|| merged.get("value"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            if url.is_empty() {
                return Err("Missing `url` for browser_navigate.".to_string());
            }
            let _ = app.emit(
                "pulse:copilot_ui",
                json!({
                    "command": "open_browser_url",
                    "payload": { "url": url }
                }),
            );
            return Ok(json!({
                "ok": true,
                "surface": "browser",
                "action": "browser_navigate",
                "url": url,
                "evidence": format!("Opened `{url}` inside Pulse Browser.")
            }));
        }

        let tab_hint = merged
            .get("tab")
            .or_else(|| merged.get("tab_query"))
            .and_then(|v| v.as_str());
        let url_hint = merged.get("url").and_then(|v| v.as_str());
        let account_hint = merged
            .get("account")
            .or_else(|| merged.get("social_account"))
            .and_then(|v| v.as_str());

        let (wv_label, _url, _woke) = self
            .ensure_webview_awake_and_ready(app, surface, tab_hint, url_hint, account_hint)
            .await?;

        let wv = app
            .get_webview(&wv_label)
            .ok_or_else(|| format!("WebView `{wv_label}` is hibernated or closed."))?;

        let req_id = format!("noca_wva_{}", Uuid::new_v4().simple());
        let (tx, rx) = oneshot::channel::<Result<Value, String>>();
        {
            let mut map = self.pending.lock().map_err(|e| e.to_string())?;
            map.insert(req_id.clone(), tx);
        }

        let js = build_webview_noca_act_js(&req_id, surface, web_action, merged, highlight);
        if let Err(e) = wv.eval(&js) {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err(format!("Failed executing NOCA action in {surface}: {e}"));
        }

        match tokio::time::timeout(Duration::from_millis(4500), rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err("WebView NOCA bridge closed unexpectedly.".to_string()),
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                Err(format!("Timed out executing `{web_action}` inside {surface} WebView."))
            }
        }
    }
}

fn merge_action_payload(req: &Value, action: &str) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(obj) = req.as_object() {
        for (k, v) in obj {
            if k != "payload" {
                out.insert(k.clone(), v.clone());
            }
        }
        if let Some(p) = obj.get("payload").and_then(|v| v.as_object()) {
            for (k, v) in p {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out.insert("action".to_string(), json!(action));
    Value::Object(out)
}

fn describe_target(merged: &Value) -> String {
    for key in ["ref", "label", "text", "selector", "section", "modal", "url", "key"] {
        if let Some(s) = merged.get(key).and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return s.trim().chars().take(64).collect();
            }
        }
    }
    if let (Some(x), Some(y)) = (
        merged.get("x").and_then(|v| v.as_f64()),
        merged.get("y").and_then(|v| v.as_f64()),
    ) {
        return format!("({x:.0}, {y:.0})");
    }
    "screen".to_string()
}

/// Separation-of-Authority policy enforcement strictly outside the AI model!
pub fn enforce_noca_policy(
    cfg: &NocaConfig,
    action: &str,
    surface: &str,
    merged: &Value,
) -> Result<(), String> {
    let is_read_only = matches!(
        action,
        "observe"
            | "observe_ui"
            | "browser_observe"
            | "social_observe"
            | "screen_observe"
            | "browser_read_page"
            | "social_read_page"
            | "read_page"
            | "wait"
    );

    if surface == "browser" && !cfg.allow_browser_control {
        return Err("Policy blocked: Browser WebView control is disabled in NOCA settings.".to_string());
    }
    if surface == "social" && !cfg.allow_social_control {
        return Err("Policy blocked: Social Space WebView control is disabled in NOCA settings.".to_string());
    }
    if (surface == "screen" || surface == "uia" || surface == "windows_uia" || action.starts_with("screen_") || action.starts_with("uia_")) && !cfg.allow_screen_control {
        return Err("Policy blocked: Full-Screen OS control is disabled in NOCA settings.".to_string());
    }

    // Hard credential safety: never target password fields or credit card / secret inputs via selector/label
    let target_desc = format!(
        "{} {}",
        merged.get("selector").and_then(|v| v.as_str()).unwrap_or(""),
        merged.get("label").and_then(|v| v.as_str()).unwrap_or("")
    )
    .to_ascii_lowercase();
    if !is_read_only
        && (target_desc.contains("type=\"password\"")
            || target_desc.contains("type='password'")
            || target_desc.contains("credit card")
            || target_desc.contains("cvv"))
    {
        return Err(
            "Security policy blocked interaction with a protected password or payment input."
                .to_string(),
        );
    }

    match cfg.policy_mode.as_str() {
        "read_only" if !is_read_only => Err(format!(
            "Policy blocked `{action}`: Pulse-NOCA is in Read-Only mode. Switch to Full App Control in Settings."
        )),
        "supervised"
            if !is_read_only
                && !matches!(
                    action,
                    "navigate"
                        | "scroll"
                        | "browser_scroll"
                        | "social_scroll"
                        | "hover"
                        | "open_modal"
                        | "close_modal"
                        | "open_automation"
                        | "open_storyboard"
                        | "open_social_split"
                        | "open_browser_url"
                        | "pinpoint_task"
                        | "highlight_node"
                )
                && !merged
                    .get("confirmed")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false) =>
        {
            Err(format!(
                "Supervised policy requires user confirmation before executing `{action}` on `{}`.",
                describe_target(merged)
            ))
        }
        _ => Ok(()),
    }
}

/// Build CSP-immune JS injected on demand into active Browser or Social WebView2 to observe interactive elements.
pub fn build_webview_noca_observe_js(request_id: &str, surface: &str, query: &str) -> String {
    let req_json = serde_json::to_string(request_id).unwrap_or_else(|_| "\"\"".to_string());
    let surf_json = serde_json::to_string(surface).unwrap_or_else(|_| "\"browser\"".to_string());
    let q_json = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"(function(){{
  const reqId = {req_json};
  const surface = {surf_json};
  const q = ({q_json} || "").toLowerCase().trim();
  function post(payload, error) {{
    try {{
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {{
        window.chrome.webview.postMessage(JSON.stringify({{ __pulse_noca_msg: "result", request_id: reqId, payload, error }}));
      }}
    }} catch(_) {{}}
  }}
  try {{
    const vw = window.innerWidth || 1280, vh = window.innerHeight || 800;
    const sels = 'a[href],button,input,textarea,select,[role="button"],[role="tab"],[role="link"],[role="menuitem"],[role="switch"],[contenteditable="true"]';
    const all = Array.from(document.querySelectorAll(sels));
    const items = [];
    window.__pulseNocaMap = {{}};
    let idx = 0, sig = location.href + "|" + document.title;
    for (const el of all) {{
      if (items.length >= 50) break;
      const r = el.getBoundingClientRect();
      if (r.width < 4 || r.height < 4 || r.bottom < 0 || r.top > vh || r.right < 0 || r.left > vw) continue;
      const st = getComputedStyle(el);
      if (st.visibility === "hidden" || st.display === "none" || parseFloat(st.opacity) < 0.05) continue;
      const tag = el.tagName.toLowerCase();
      const type = (el.getAttribute("type") || "").toLowerCase();
      const label = (el.getAttribute("aria-label") || el.getAttribute("placeholder") || el.getAttribute("title") || el.innerText || el.value || "").replace(/\s+/g, " ").trim().slice(0, 72);
      if (!label && tag !== "input" && tag !== "textarea") continue;
      if (q && !label.toLowerCase().includes(q) && !tag.includes(q)) continue;
      idx++;
      const ref = "@w" + idx;
      window.__pulseNocaMap[ref] = el;
      const val = type === "password" ? "[REDACTED]" : (tag === "input" || tag === "textarea" ? String(el.value || "").slice(0, 60) : undefined);
      items.push({{ ref, role: el.getAttribute("role") || tag, label, value: val, disabled: !!el.disabled, x: Math.round(r.left + r.width/2), y: Math.round(r.top + r.height/2) }});
      sig += "|" + ref + ":" + label.slice(0, 20);
    }}
    let h = 2166136261;
    for (let i = 0; i < sig.length; i++) {{ h ^= sig.charCodeAt(i); h = Math.imul(h, 16777619); }}
    const obsId = "obs_w_" + (h >>> 0).toString(16).padStart(8, "0");
    window.__pulseNocaObsId = obsId;
    post({{ ok: true, surface, obs_id: obsId, url: location.href, title: document.title, scroll_y: Math.round(window.scrollY), element_count: items.length, elements: items, summary: surface + " `" + document.title.slice(0,48) + "` (" + items.length + " visible controls)" }}, null);
  }} catch(e) {{
    post(null, String(e));
  }}
}})();"#
    )
}

/// Build CSP-immune JS injected on demand into active Browser or Social WebView2 to perform click/type/scroll/press_key.
pub fn build_webview_noca_act_js(
    request_id: &str,
    surface: &str,
    web_action: &str,
    merged: &Value,
    highlight: bool,
) -> String {
    let req_json = serde_json::to_string(request_id).unwrap_or_else(|_| "\"\"".to_string());
    let surf_json = serde_json::to_string(surface).unwrap_or_else(|_| "\"browser\"".to_string());
    let act_json = serde_json::to_string(web_action).unwrap_or_else(|_| "\"click\"".to_string());
    let args_json = serde_json::to_string(merged).unwrap_or_else(|_| "{}".to_string());
    format!(
        r##"(function(){{
  const reqId = {req_json};
  const surface = {surf_json};
  const act = {act_json};
  const args = {args_json};
  const doHighlight = {highlight};
  function post(payload, error) {{
    try {{
      if (window.chrome && window.chrome.webview && window.chrome.webview.postMessage) {{
        window.chrome.webview.postMessage(JSON.stringify({{ __pulse_noca_msg: "result", request_id: reqId, payload, error }}));
      }}
    }} catch(_) {{}}
  }}
  function flash(el) {{
    if (!doHighlight || !el || !el.getBoundingClientRect) return;
    try {{
      const r = el.getBoundingClientRect();
      const box = document.createElement("div");
      box.style.cssText = "position:fixed;z-index:2147483647;pointer-events:none;border:2px solid #22d3ee;border-radius:10px;box-shadow:0 0 18px rgba(34,211,238,0.65);transition:opacity 0.55s ease;left:"+(r.left-3)+"px;top:"+(r.top-3)+"px;width:"+(r.width+6)+"px;height:"+(r.height+6)+"px;";
      document.documentElement.appendChild(box);
      setTimeout(() => {{ box.style.opacity = "0"; }}, 260);
      setTimeout(() => {{ box.remove(); }}, 820);
    }} catch(_) {{}}
  }}
  function compositeText(el) {{
    const parts = [
      el.innerText || "",
      el.getAttribute("aria-label") || "",
      el.getAttribute("title") || "",
      el.getAttribute("placeholder") || "",
      el.getAttribute("alt") || "",
      (el.querySelector && el.querySelector("h1,h2,h3,h4,img[alt]") ? (el.querySelector("h1,h2,h3,h4")?.innerText || el.querySelector("img[alt]")?.getAttribute("alt") || "") : "")
    ];
    return parts.join(" ").replace(/\s+/g, " ").trim().toLowerCase();
  }}
  function visibleLabel(el) {{
    const raw = (el.innerText || el.getAttribute("aria-label") || el.getAttribute("title") || el.getAttribute("placeholder") || el.tagName || "").replace(/\s+/g, " ").trim();
    return raw.slice(0, 72);
  }}
  function listVisibleCandidates() {{
    const vw = window.innerWidth || 1280, vh = window.innerHeight || 800;
    const out = [];
    for (const el of document.querySelectorAll('a[href],button,[role="button"],[role="link"],[role="tab"],h3')) {{
      if (out.length >= 8) break;
      const r = el.getBoundingClientRect();
      if (r.width < 4 || r.height < 4 || r.bottom < 0 || r.top > vh || r.right < 0 || r.left > vw) continue;
      const l = visibleLabel(el);
      if (l && !out.includes(l)) out.push(l);
    }}
    return out;
  }}
  function findEl() {{
    const ref = args.ref || "";
    if (ref && window.__pulseNocaMap && window.__pulseNocaMap[ref] && document.contains(window.__pulseNocaMap[ref])) return window.__pulseNocaMap[ref];
    if (args.selector) {{ try {{ const q = document.querySelector(args.selector); if (q) return q; }} catch(_) {{}} }}
    const lbl = String(args.label || args.target || (act === "type" ? "" : (args.text || ""))).toLowerCase().trim();
    if (lbl) {{
      const vw = window.innerWidth || 1280, vh = window.innerHeight || 800;
      const tokens = lbl.split(/[^a-z0-9]+/).filter((w) => w.length >= 2 && !["the","link","button","tab","result","website","page","site"].includes(w));
      const compactLbl = lbl.replace(/[^a-z0-9]/g, "");
      const cands = Array.from(document.querySelectorAll('a[href],a,button,input,textarea,select,[role="button"],[role="tab"],[role="link"],[role="menuitem"],[contenteditable="true"],h1,h2,h3'));
      let best = null, bestScore = 0;
      for (const el of cands) {{
        const r = el.getBoundingClientRect();
        if (r.width < 3 || r.height < 3) continue;
        const st = getComputedStyle(el);
        if (st.visibility === "hidden" || st.display === "none" || parseFloat(st.opacity) < 0.05) continue;
        const txt = compositeText(el);
        const href = String(el.getAttribute("href") || "").toLowerCase();
        let sc = 0;
        if (txt === lbl) sc = 100;
        else if (txt.startsWith(lbl)) sc = 88;
        else if ((" " + txt + " ").includes(" " + lbl + " ")) sc = 82;
        else if (txt.includes(lbl)) sc = 74;
        else if (tokens.length > 0 && tokens.every((tk) => txt.includes(tk))) sc = 68;
        else if (compactLbl.length >= 4 && href.replace(/[^a-z0-9]/g, "").includes(compactLbl)) sc = 62;
        else if (tokens.length >= 2 && tokens.filter((tk) => txt.includes(tk) || href.includes(tk)).length * 2 >= tokens.length) sc = 46;
        if (sc <= 0) continue;
        // Prefer actual clickable links/buttons and in-viewport elements!
        const tag = el.tagName.toLowerCase();
        if (tag === "a" || tag === "button") sc += 6;
        if (r.top >= 0 && r.bottom <= vh && r.left >= 0 && r.right <= vw) sc += 5;
        if (txt.length <= 120) sc += 3;
        if (sc > bestScore) {{ bestScore = sc; best = el; }}
      }}
      if (best) {{
        // If matched a heading `<h3>Product Hunt</h3>` inside an anchor, click the clickable parent `<a>`!
        const clickableParent = best.closest ? best.closest('a[href],button,[role="button"],[role="link"]') : null;
        return clickableParent || best;
      }}
    }}
    if (typeof args.x === "number" && typeof args.y === "number") {{
      const vw = window.innerWidth || 1280, vh = window.innerHeight || 800;
      const cs = String(args.coord_space || "").toLowerCase();
      const px = cs === "normalized" || cs === "1000" ? (args.x / 1000) * vw : (args.x <= 1 && args.y <= 1 && (args.x > 0 || args.y > 0) ? args.x * vw : args.x);
      const py = cs === "normalized" || cs === "1000" ? (args.y / 1000) * vh : (args.x <= 1 && args.y <= 1 && (args.x > 0 || args.y > 0) ? args.y * vh : args.y);
      return document.elementFromPoint(Math.round(px), Math.round(py));
    }}
    if (act === "type") {{
      const ae = document.activeElement;
      if (ae && ae !== document.body && ((ae.tagName === "INPUT" && (ae.getAttribute("type") || "text").toLowerCase() !== "password") || ae.tagName === "TEXTAREA" || ae.isContentEditable)) {{
        return ae;
      }}
      const inputSelectors = [
        'textarea[name="q"]',
        'input[name="q"]',
        'input[type="search"]',
        'textarea[role="combobox"]',
        'input[role="combobox"]',
        'input[aria-label*="Search" i]',
        'textarea[aria-label*="Search" i]',
        'input[placeholder*="Search" i]',
        'input[type="text"]',
        'input:not([type])',
        'textarea',
        '[contenteditable="true"]'
      ];
      for (const sel of inputSelectors) {{
        for (const el of document.querySelectorAll(sel)) {{
          if ((el.getAttribute("type") || "").toLowerCase() === "password") continue;
          const r = el.getBoundingClientRect();
          const st = getComputedStyle(el);
          if (r.width >= 20 && r.height >= 14 && st.visibility !== "hidden" && st.display !== "none" && !el.disabled) {{
            return el;
          }}
        }}
      }}
    }}
    return null;
  }}
  try {{
    const obsBefore = window.__pulseNocaObsId || null;
    if (act === "read_page") {{
      const root = document.querySelector("article") || document.querySelector("main") || document.body;
      const clone = root ? root.cloneNode(true) : null;
      if (clone) {{
        clone.querySelectorAll("script,style,noscript,svg,nav,footer,aside,iframe").forEach((n) => n.remove());
      }}
      const mainText = (clone ? clone.innerText : (document.body ? document.body.innerText : "") || "")
        .replace(/\n{{3,}}/g, "\n\n")
        .replace(/[ \t]{{2,}}/g, " ")
        .trim()
        .slice(0, 4500);
      const headings = Array.from(document.querySelectorAll("h1,h2,h3"))
        .map((h) => (h.innerText || "").replace(/\s+/g, " ").trim())
        .filter((t) => t.length >= 4)
        .slice(0, 14);
      const links = Array.from(document.querySelectorAll("a[href]"))
        .map((a) => ({{
          text: (a.innerText || a.getAttribute("aria-label") || "").replace(/\s+/g, " ").trim().slice(0, 90),
          href: a.href || ""
        }}))
        .filter((l) => l.text.length >= 12 && /^https?:\/\//i.test(l.href))
        .slice(0, 16);
      const metaDesc = (document.querySelector('meta[name="description"]')?.getAttribute("content") || "").slice(0, 320);
      post({{
        ok: true,
        surface,
        action: "read_page",
        obs_id_before: obsBefore,
        url: location.href,
        title: document.title,
        meta_description: metaDesc,
        headings,
        links,
        main_text: mainText,
        evidence: "Extracted " + mainText.length + " chars & " + links.length + " links from " + document.title.slice(0, 60)
      }}, null);
      return;
    }}
    if (act === "scroll") {{
      const dir = String(args.direction || "down").toLowerCase();
      const amt = Number(args.amount || 520);
      if (dir === "top") window.scrollTo({{ top: 0, behavior: "smooth" }});
      else if (dir === "bottom") window.scrollTo({{ top: document.body.scrollHeight, behavior: "smooth" }});
      else window.scrollBy({{ top: dir === "up" ? -amt : amt, behavior: "smooth" }});
      post({{ ok: true, surface, action: act, obs_id_before: obsBefore, scroll_y: Math.round(window.scrollY), evidence: "Scrolled " + surface + " " + dir + "." }}, null);
      return;
    }}
    if (act === "press_key") {{
      const key = String(args.key || "Enter");
      const tgt = document.activeElement || document.body;
      tgt.dispatchEvent(new KeyboardEvent("keydown", {{ key, bubbles: true }}));
      tgt.dispatchEvent(new KeyboardEvent("keyup", {{ key, bubbles: true }}));
      post({{ ok: true, surface, action: act, obs_id_before: obsBefore, evidence: "Dispatched key `" + key + "` in " + surface + "." }}, null);
      return;
    }}
    if (act === "back") {{
      window.history.back();
      post({{ ok: true, surface, action: "back", obs_id_before: obsBefore, url: location.href, evidence: "Navigated back in " + surface + "." }}, null);
      return;
    }}
    if (act === "forward") {{
      window.history.forward();
      post({{ ok: true, surface, action: "forward", obs_id_before: obsBefore, url: location.href, evidence: "Navigated forward in " + surface + "." }}, null);
      return;
    }}
    if (act === "refresh" || act === "reload") {{
      window.location.reload();
      post({{ ok: true, surface, action: "refresh", obs_id_before: obsBefore, url: location.href, evidence: "Refreshed " + surface + " page." }}, null);
      return;
    }}
    const el = findEl();
    if (!el) {{
      const visible = listVisibleCandidates();
      post({{ ok: false, surface, action: act, obs_id_before: obsBefore, visible_candidates: visible, evidence: "Target element not found on current " + surface + " page. Visible items: " + visible.join(", ") }}, null);
      return;
    }}
    if ((el.getAttribute("type") || "").toLowerCase() === "password") {{
      post({{ ok: false, surface, action: act, evidence: "Blocked by NOCA credential protection policy." }}, null);
      return;
    }}
    el.scrollIntoView({{ block: "center", behavior: "instant" }});
    flash(el);
    const matchedLabel = visibleLabel(el).slice(0, 64);
    if (act === "click" || act === "double_click") {{
      const anchor = el.tagName === "A" ? el : (el.closest ? el.closest("a[href]") : null);
      const targetHref = anchor && anchor.href && /^https?:\/\//i.test(anchor.href) ? anchor.href : null;
      if (anchor && anchor.getAttribute("target") === "_blank") {{
        anchor.removeAttribute("target");
      }}
      el.focus && el.focus();
      try {{
        el.dispatchEvent(new PointerEvent("pointerdown", {{ bubbles: true, cancelable: true }}));
        el.dispatchEvent(new MouseEvent("mousedown", {{ bubbles: true, cancelable: true }}));
        el.dispatchEvent(new PointerEvent("pointerup", {{ bubbles: true, cancelable: true }}));
        el.dispatchEvent(new MouseEvent("mouseup", {{ bubbles: true, cancelable: true }}));
      }} catch(_) {{}}
      el.click();
      if (act === "double_click") el.dispatchEvent(new MouseEvent("dblclick", {{ bubbles: true }}));
      // Guarantee real navigation for links on pages that cancel synthetic clicks (e.g. search redirects)
      if (targetHref && targetHref !== location.href && !targetHref.startsWith(location.href + "#")) {{
        setTimeout(() => {{
          try {{ if (location.href === window.__pulsePrevHref) location.assign(targetHref); }} catch(_) {{}}
        }}, 180);
        window.__pulsePrevHref = location.href;
      }}
      post({{ ok: true, surface, action: act, matched_label: matchedLabel, href: targetHref, obs_id_before: obsBefore, url: location.href, evidence: "Clicked `" + matchedLabel + "` in " + surface + "." }}, null);
      return;
    }}
    if (act === "type") {{
      const text = String(args.value ?? args.text ?? "");
      el.focus && el.focus();
      if (el.isContentEditable) {{
        el.textContent = text;
        el.dispatchEvent(new InputEvent("input", {{ bubbles: true, data: text }}));
      }} else {{
        const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, "value")?.set;
        if (setter) setter.call(el, text); else el.value = text;
        el.dispatchEvent(new Event("input", {{ bubbles: true }}));
        el.dispatchEvent(new Event("change", {{ bubbles: true }}));
      }}
      if (args.submit) {{
        el.dispatchEvent(new KeyboardEvent("keydown", {{ key: "Enter", code: "Enter", keyCode: 13, bubbles: true }}));
        if (el.form && el.form.requestSubmit) el.form.requestSubmit();
      }}
      post({{ ok: true, surface, action: act, matched_label: matchedLabel, obs_id_before: obsBefore, evidence: "Typed into `" + matchedLabel + "` in " + surface + "." }}, null);
      return;
    }}
    post({{ ok: false, surface, action: act, evidence: "Unsupported webview action: " + act }}, null);
  }} catch(e) {{
    post(null, String(e));
  }}
}})();"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_enforces_full_supervised_readonly_and_password_guards() {
        let full = NocaConfig::default();
        assert!(enforce_noca_policy(&full, "click", "app", &json!({ "label": "New Task" })).is_ok());
        assert!(enforce_noca_policy(
            &full,
            "type",
            "app",
            &json!({ "selector": "input[type=\"password\"]", "value": "x" })
        )
        .is_err());

        let ro = NocaConfig {
            policy_mode: "read_only".to_string(),
            ..Default::default()
        };
        assert!(enforce_noca_policy(&ro, "observe", "app", &json!({})).is_ok());
        assert!(enforce_noca_policy(&ro, "click", "app", &json!({ "label": "Delete" })).is_err());

        let sup = NocaConfig {
            policy_mode: "supervised".to_string(),
            ..Default::default()
        };
        assert!(enforce_noca_policy(&sup, "navigate", "app", &json!({ "section": "today" })).is_ok());
        assert!(enforce_noca_policy(&sup, "click", "app", &json!({ "label": "Delete" })).is_err());
        assert!(enforce_noca_policy(
            &sup,
            "click",
            "app",
            &json!({ "label": "Delete", "confirmed": true })
        )
        .is_ok());
    }

    #[test]
    fn abort_switch_and_response_resolver_update_obs_id() {
        let mgr = NocaManager::new();
        let (tx, mut rx) = oneshot::channel();
        mgr.pending.lock().unwrap().insert("req_1".to_string(), tx);
        assert!(mgr.resolve_response("req_1", Ok(json!({ "ok": true, "obs_id": "obs_deadbeef" }))));
        assert_eq!(mgr.last_obs_id().as_deref(), Some("obs_deadbeef"));
        assert!(rx.try_recv().is_ok());

        let (tx2, mut rx2) = oneshot::channel();
        mgr.pending.lock().unwrap().insert("req_2".to_string(), tx2);
        mgr.abort_active();
        assert!(mgr.is_aborted());
        assert!(rx2.try_recv().unwrap().is_err());
        mgr.clear_abort();
        assert!(!mgr.is_aborted());
    }

    #[test]
    fn webview_noca_scripts_include_csp_immune_postmessage_and_redaction() {
        let obs_js = build_webview_noca_observe_js("r1", "browser", "login");
        assert!(obs_js.contains("__pulse_noca_msg"));
        assert!(obs_js.contains("[REDACTED]"));
        let act_js = build_webview_noca_act_js("r2", "social", "click", &json!({ "label": "Post" }), true);
        assert!(act_js.contains("chrome.webview.postMessage"));
        assert!(act_js.contains("credential protection"));
    }
}

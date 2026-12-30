use crate::models::SystemMetrics;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const KEYRING_SERVICE: &str = "com.pulse.command";
const KEYRING_AI_KEY: &str = "ai_api_key";
const MIN_PROCESS_REFRESH_INTERVAL: Duration = Duration::from_millis(2000);

struct TelemetryInner {
    sys: System,
    last_proc_refresh: Option<Instant>,
}

pub struct TelemetryState {
    inner: Mutex<TelemetryInner>,
    logical_cpus: f32,
    started_at: Instant,
}

impl Default for TelemetryState {
    fn default() -> Self {
        Self::new()
    }
}

fn collect_descendant_pids(sys: &System, root: Pid, skip: Option<Pid>) -> Vec<Pid> {
    let mut children_map: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for (pid, proc) in sys.processes() {
        if Some(*pid) == skip {
            continue;
        }
        if let Some(parent) = proc.parent() {
            children_map.entry(parent).or_default().push(*pid);
        }
    }
    let mut visited = HashSet::new();
    visited.insert(root);
    let mut queue: VecDeque<(Pid, u8)> = VecDeque::new();
    queue.push_back((root, 0));
    let mut descendants = Vec::new();
    // Up to 3 generations (pulse -> msedgewebview2 browser -> renderer/gpu)
    while let Some((curr, depth)) = queue.pop_front() {
        if depth >= 3 {
            continue;
        }
        if let Some(kids) = children_map.get(&curr) {
            for &kid in kids {
                if visited.insert(kid) {
                    descendants.push(kid);
                    queue.push_back((kid, depth + 1));
                }
            }
        }
    }
    descendants
}

impl TelemetryState {
    pub fn new() -> Self {
        // Defer the initial OS process-table scan until the first off-thread telemetry poll
        // so cold startup remains instant.
        let sys = System::new().expect("Failed initializing sysinfo::System");
        let logical_cpus = std::thread::available_parallelism()
            .map(|n| n.get() as f32)
            .unwrap_or(1.0)
            .max(1.0);
        Self {
            inner: Mutex::new(TelemetryInner {
                sys,
                last_proc_refresh: None,
            }),
            logical_cpus,
            started_at: Instant::now(),
        }
    }

    fn refresh_processes_throttled(inner: &mut TelemetryInner) {
        let should_refresh = inner
            .last_proc_refresh
            .is_none_or(|ts| ts.elapsed() >= MIN_PROCESS_REFRESH_INTERVAL);
        if should_refresh {
            // Lightweight targeted refresh: only memory + CPU (skips exe/cmd/env/disk scans)
            let kind = ProcessRefreshKind::nothing().with_memory().with_cpu();
            inner
                .sys
                .refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
            inner.last_proc_refresh = Some(Instant::now());
        }
    }

    /// Fast combined PC System + Pulse + llama-server process metrics snapshot (~3-5ms).
    /// Returns: (sys_cpu_pct, sys_ram_used_gb, sys_ram_total_gb, sys_ram_pct, pulse_ram_mb, webview_ram_mb, llama_ram_mb, llama_cpu_pct)
    pub fn pc_and_llama_stats(&self, llama_pid: Option<u32>) -> (f32, f64, f64, f32, f64, f64, f64, f32) {
        let mut inner = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        inner.sys.refresh_cpu_usage();
        inner.sys.refresh_memory();
        Self::refresh_processes_throttled(&mut inner);
        let sys = &inner.sys;

        let sys_cpu_pct = (sys.global_cpu_usage().clamp(0.0, 100.0) * 10.0).round() / 10.0;
        let total_mem = sys.total_memory().max(1) as f64;
        let used_mem = sys.used_memory() as f64;
        let sys_ram_total_gb = ((total_mem / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0;
        let sys_ram_used_gb = ((used_mem / (1024.0 * 1024.0 * 1024.0)) * 10.0).round() / 10.0;
        let sys_ram_pct = (((used_mem / total_mem) * 100.0) as f32).clamp(0.0, 100.0);

        let my_pid = Pid::from_u32(std::process::id());
        let pulse_ram_bytes = sys.process(my_pid).map(|p| p.memory()).unwrap_or(0);

        let llama_pid_obj = llama_pid.map(Pid::from_u32);
        let mut llama_ram_bytes = 0u64;
        let mut llama_cpu_raw = 0.0f32;
        if let Some(lp) = llama_pid_obj {
            if let Some(proc) = sys.process(lp) {
                llama_ram_bytes = proc.memory();
                llama_cpu_raw = proc.cpu_usage();
            }
        }

        let mut webview_ram_bytes = 0u64;
        for pid in collect_descendant_pids(sys, my_pid, llama_pid_obj) {
            if let Some(proc) = sys.process(pid) {
                webview_ram_bytes = webview_ram_bytes.saturating_add(proc.memory());
            }
        }

        let pulse_ram_mb = (pulse_ram_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let webview_ram_mb = (webview_ram_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let llama_ram_mb = (llama_ram_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let llama_cpu_pct = (((llama_cpu_raw / self.logical_cpus).clamp(0.0, 100.0)) * 10.0).round() / 10.0;

        (
            sys_cpu_pct,
            sys_ram_used_gb,
            sys_ram_total_gb,
            (sys_ram_pct * 10.0).round() / 10.0,
            pulse_ram_mb,
            webview_ram_mb,
            llama_ram_mb,
            llama_cpu_pct,
        )
    }

    pub fn snapshot(
        &self,
        active_webviews: usize,
        sleeping_webviews: usize,
        connected_mcp_servers: usize,
    ) -> SystemMetrics {
        let mut inner = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        Self::refresh_processes_throttled(&mut inner);
        let sys = &inner.sys;

        let my_pid = Pid::from_u32(std::process::id());
        let mut app_ram_bytes = 0u64;
        let mut webview_ram_bytes = 0u64;
        let mut cpu_percent = 0.0f32;

        if let Some(proc) = sys.process(my_pid) {
            app_ram_bytes = proc.memory();
            cpu_percent = proc.cpu_usage();
        }

        for pid in collect_descendant_pids(sys, my_pid, None) {
            if let Some(proc) = sys.process(pid) {
                webview_ram_bytes = webview_ram_bytes.saturating_add(proc.memory());
                cpu_percent += proc.cpu_usage();
            }
        }

        // Normalize multi-core CPU sum by logical CPU count to match Task Manager (0..100%)
        let normalized_cpu = (cpu_percent / self.logical_cpus).clamp(0.0, 100.0);

        let app_ram_mb = (app_ram_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let webview_ram_mb = (webview_ram_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        let total_ram_mb = ((app_ram_mb + webview_ram_mb) * 10.0).round() / 10.0;

        SystemMetrics {
            app_ram_mb,
            webview_ram_mb,
            total_ram_mb,
            cpu_percent: (normalized_cpu * 10.0).round() / 10.0,
            active_webviews,
            sleeping_webviews,
            connected_mcp_servers,
            uptime_secs: self.started_at.elapsed().as_secs(),
        }
    }
}

const AI_PROVIDERS: &[&str] = &[
    "gemini",
    "anthropic",
    "openai",
    "openrouter",
    "deepseek",
    "groq",
    "custom",
];

fn provider_keyring_key(provider: &str) -> String {
    format!("ai_api_key_{}", provider.trim().to_ascii_lowercase())
}

pub fn save_ai_api_key(secret: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_AI_KEY)
        .map_err(|e| format!("Keychain init failed: {e}"))?;
    if secret.trim().is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(secret.trim())
        .map_err(|e| format!("Failed saving secret to OS Keychain: {e}"))
}

pub fn load_ai_api_key() -> Option<String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_AI_KEY).ok()?;
    entry.get_password().ok().filter(|s| !s.trim().is_empty())
}

pub fn save_provider_api_key(provider: &str, secret: &str) -> Result<(), String> {
    let p = provider.trim().to_ascii_lowercase();
    if p.is_empty() || p == "default" {
        return save_ai_api_key(secret);
    }
    let key = provider_keyring_key(&p);
    let entry = keyring::Entry::new(KEYRING_SERVICE, &key)
        .map_err(|e| format!("Keychain init failed: {e}"))?;
    if secret.trim().is_empty() {
        let _ = entry.delete_credential();
        return Ok(());
    }
    entry
        .set_password(secret.trim())
        .map_err(|e| format!("Failed saving {p} API key to OS Keychain: {e}"))
}

pub fn load_provider_api_key(provider: &str) -> Option<String> {
    let p = provider.trim().to_ascii_lowercase();
    if !p.is_empty() {
        let key = provider_keyring_key(&p);
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &key) {
            if let Ok(val) = entry.get_password() {
                if !val.trim().is_empty() {
                    return Some(val);
                }
            }
        }
    }
    // Backwards-compatible fallback to single legacy AI key ONLY when no per-provider keys exist yet
    if list_configured_ai_providers().is_empty() {
        return load_ai_api_key();
    }
    None
}

pub fn list_configured_ai_providers() -> Vec<String> {
    let mut out = Vec::new();
    for p in AI_PROVIDERS {
        let key = provider_keyring_key(p);
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, &key) {
            if let Ok(val) = entry.get_password() {
                if !val.trim().is_empty() {
                    out.push((*p).to_string());
                }
            }
        }
    }
    out
}

pub fn has_ai_api_key() -> bool {
    load_ai_api_key().is_some() || !list_configured_ai_providers().is_empty()
}

pub fn has_provider_api_key(provider: &str) -> bool {
    load_provider_api_key(provider).is_some()
}

pub fn setup_tray(app: &AppHandle) -> Result<(), String> {
    let show_item = MenuItem::with_id(app, "tray_show", "Open Pulse Command", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let capture_item = MenuItem::with_id(
        app,
        "tray_capture",
        "Quick Capture (Ctrl+Shift+Space)",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let shield_item = MenuItem::with_id(
        app,
        "tray_shield",
        "Toggle Focus Shield",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let sleep_item = MenuItem::with_id(
        app,
        "tray_sleep_social",
        "Hibernate All Social Spaces",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let unlock_popouts = MenuItem::with_id(
        app,
        "tray_unlock_popouts",
        "Restore Click-Through Pop-Outs",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let update_item = MenuItem::with_id(
        app,
        "tray_check_updates",
        "Check for Signed Updates...",
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let sep = PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?;
    let quit_item =
        MenuItem::with_id(app, "tray_quit", "Quit Pulse", true, None::<&str>).map_err(|e| e.to_string())?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &capture_item,
            &shield_item,
            &sleep_item,
            &unlock_popouts,
            &update_item,
            &sep,
            &quit_item,
        ],
    )
    .map_err(|e| e.to_string())?;

    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| "Missing default window icon".to_string())?;

    TrayIconBuilder::with_id("pulse-tray")
        .icon(icon)
        .tooltip("Pulse — Productivity & Social Command OS")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray_show" => bring_main_to_front(app),
            "tray_capture" => {
                let _ = crate::windows::toggle_quick_capture_window(app);
            }
            "tray_shield" => {
                let _ = app.emit("pulse://toggle-focus-shield", ());
            }
            "tray_sleep_social" => {
                let _ = app.emit("pulse://sleep-all-social", ());
            }
            "tray_unlock_popouts" => {
                let _ = crate::windows::restore_all_popouts_clickable(app);
            }
            "tray_check_updates" => {
                bring_main_to_front(app);
                let _ = app.emit("pulse://check-updates", ());
            }
            "tray_quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                bring_main_to_front(tray.app_handle());
            }
        })
        .build(app)
        .map_err(|e| format!("Tray icon setup failed: {e}"))?;

    Ok(())
}

pub fn bring_main_to_front(app: &AppHandle) {
    if let Some(win) = app.get_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn register_global_hotkey(app: &AppHandle, shortcut_str: &str) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let normalized = shortcut_str.trim();
    if normalized.is_empty() {
        return Ok(());
    }
    let handle = app.clone();
    gs.on_shortcut(normalized, move |_app, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            // Summon the tiny Always-on-Top Floating Quick-Capture bar anywhere on Windows
            // without opening or focusing the main window!
            let _ = crate::windows::toggle_quick_capture_window(&handle);
        }
    })
    .map_err(|e| format!("Failed registering global hotkey `{normalized}`: {e}"))?;
    Ok(())
}

/// Register the main Quick-Capture global hotkey, DARWIN Voice Link hotkey, and Automation hotkeys.
pub fn sync_all_global_hotkeys(
    app: &AppHandle,
    main_hotkey: &str,
    db: &crate::db::Database,
    automations: &crate::automations::AutomationManager,
    voice: &crate::voice::VoiceManager,
) {
    let _ = register_global_hotkey(app, main_hotkey);
    let gs = app.global_shortcut();
    let autos = db.list_automations().unwrap_or_default();
    let mut used = std::collections::HashSet::new();
    used.insert(main_hotkey.trim().to_ascii_lowercase());

    // Register DARWIN Live Voice Link global hotkey (default: Ctrl+Shift+V)
    let voice_cfg = voice.get_config(db);
    let voice_hk = voice_cfg.global_voice_hotkey.trim().to_string();
    if !voice_hk.is_empty() && used.insert(voice_hk.to_ascii_lowercase()) {
        let app_v = app.clone();
        let db_v = db.clone();
        let voice_v = voice.clone();
        let _ = gs.on_shortcut(voice_hk.as_str(), move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let app_run = app_v.clone();
                let db_run = db_v.clone();
                let voice_run = voice_v.clone();
                tauri::async_runtime::spawn(async move {
                    let st = voice_run.status(&db_run);
                    if !st.pack_installed || !st.whisper_installed {
                        let _ = app_run.emit(
                            "pulse://voice-hotkey",
                            serde_json::json!({ "action": "needs_install" }),
                        );
                        return;
                    }
                    let next_mode = if st.mode == "live" {
                        if st.config.wake_word_enabled {
                            "wake_standby"
                        } else {
                            "off"
                        }
                    } else {
                        "live"
                    };
                    if let Ok(updated) = voice_run.set_mode(&app_run, &db_run, next_mode).await {
                        let _ = app_run.emit(
                            "pulse://voice-hotkey",
                            serde_json::json!({ "action": "toggled", "mode": updated.mode }),
                        );
                    }
                });
            }
        });
    }

    for auto in autos.into_iter().filter(|a| a.enabled) {
        let ttype = auto
            .trigger
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if ttype != "manual" {
            continue;
        }
        let hk = auto
            .trigger
            .get("hotkey")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if hk.is_empty() || !used.insert(hk.to_ascii_lowercase()) {
            continue;
        }
        let mgr = automations.clone();
        let aid = auto.id.clone();
        let hk_payload = hk.clone();
        let _ = gs.on_shortcut(hk.as_str(), move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let mgr_run = mgr.clone();
                let id_run = aid.clone();
                let hk_str = hk_payload.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = mgr_run
                        .execute_automation(
                            &id_run,
                            serde_json::json!({ "source": "hotkey", "hotkey": hk_str }),
                            false,
                        )
                        .await;
                });
            }
        });
    }
}

pub type SharedTelemetry = Arc<TelemetryState>;

use crate::db::Database;
use crate::models::{AssetRecord, SocialAccount, SocialBounds};
use crate::vault::AssetVault;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};
use url::Url;

const MOBILE_IPHONE_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1";
/// Maximum number of social WebView2 renderers kept warm in RAM simultaneously.
/// Supports instant zero-reload switching across multiple accounts on the same or different platforms;
/// background accounts stay muted/paused (~0% CPU) and older ones auto-hibernate cleanly.
const MAX_WARM_SOCIAL_WEBVIEWS: usize = 4;

#[derive(Debug, Clone)]
struct LoadedSocialWebview {
    label: String,
    current_url: String,
    last_active_at: DateTime<Utc>,
    muted: bool,
    feed_blocker: bool,
    zoom_level: f64,
    user_agent_mode: String,
    keep_alive: bool,
    visible: bool,
}

#[derive(Default)]
struct SocialRuntime {
    active_id: Option<String>,
    /// Monotonic transition token used to cancel stale async `activate()` completions
    /// when the user navigates away or switches presets while WebView2 is still spawning.
    epoch: u64,
    focus_shield: bool,
    overlay_paused: bool,
    last_bounds: Option<SocialBounds>,
    loaded: HashMap<String, LoadedSocialWebview>,
}

#[derive(Clone)]
pub struct SocialManager {
    inner: Arc<Mutex<SocialRuntime>>,
}

impl Default for SocialManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SocialManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(SocialRuntime::default())),
        }
    }

    pub fn is_focus_shield_active(&self) -> bool {
        self.inner.lock().map(|g| g.focus_shield).unwrap_or(false)
    }

    pub fn counts(&self, total_accounts: usize) -> (usize, usize) {
        let active = self.inner.lock().map(|g| g.loaded.len()).unwrap_or(0);
        let sleeping = total_accounts.saturating_sub(active);
        (active, sleeping)
    }

    pub fn active_webview_label(&self) -> Option<(String, String)> {
        let rt = self.inner.lock().ok()?;
        let active_id = rt.active_id.as_deref()?;
        let info = rt.loaded.get(active_id)?;
        Some((info.label.clone(), info.current_url.clone()))
    }

    pub fn is_active_webview_visible(&self) -> bool {
        let Ok(rt) = self.inner.lock() else {
            return false;
        };
        if rt.focus_shield {
            return false;
        }
        rt.active_id
            .as_deref()
            .map(|id| rt.loaded.contains_key(id))
            .unwrap_or(false)
    }

    pub fn enrich_account(&self, mut acc: SocialAccount) -> SocialAccount {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if let Some(info) = guard.loaded.get(&acc.id) {
            acc.current_url = info.current_url.clone();
            acc.last_active_at = Some(info.last_active_at.to_rfc3339());
            acc.muted = info.muted;
            acc.feed_blocker = info.feed_blocker;
            acc.zoom_level = info.zoom_level;
            acc.user_agent_mode = info.user_agent_mode.clone();
            acc.runtime_state = if guard.active_id.as_deref() == Some(&acc.id)
                && !guard.focus_shield
            {
                "active".to_string()
            } else {
                "background".to_string()
            };
        } else {
            acc.runtime_state = "sleeping".to_string();
        }
        acc
    }

    pub fn enrich_accounts(&self, accounts: Vec<SocialAccount>) -> Vec<SocialAccount> {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        accounts
            .into_iter()
            .map(|mut acc| {
                if let Some(info) = guard.loaded.get(&acc.id) {
                    acc.current_url = info.current_url.clone();
                    acc.last_active_at = Some(info.last_active_at.to_rfc3339());
                    acc.muted = info.muted;
                    acc.feed_blocker = info.feed_blocker;
                    acc.zoom_level = info.zoom_level;
                    acc.user_agent_mode = info.user_agent_mode.clone();
                    acc.runtime_state = if guard.active_id.as_deref() == Some(&acc.id)
                        && !guard.focus_shield
                    {
                        "active".to_string()
                    } else {
                        "background".to_string()
                    };
                } else {
                    acc.runtime_state = "sleeping".to_string();
                }
                acc
            })
            .collect()
    }

    fn profile_dir_for(&self, app: &AppHandle, profile_key: &str) -> Result<PathBuf, String> {
        let base = app
            .path()
            .app_local_data_dir()
            .map_err(|e| format!("Failed resolving app_local_data_dir: {e}"))?;
        let dir = base.join("social_profiles").join(profile_key);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed creating isolated profile dir: {e}"))?;
        Ok(dir)
    }

    pub fn activate(
        &self,
        app: &AppHandle,
        db: &Database,
        account_id: &str,
        bounds: SocialBounds,
    ) -> Result<SocialAccount, String> {
        let account = db
            .get_social_account(account_id)?
            .ok_or_else(|| format!("Social account not found: {account_id}"))?;

        let (my_epoch, focus_shield, overlay_paused, prev_loaded_labels, already_exists, saved_muted) = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            rt.epoch = rt.epoch.wrapping_add(1);
            let epoch = rt.epoch;
            rt.last_bounds = Some(bounds.clone());
            rt.active_id = Some(account_id.to_string());
            let prev: Vec<String> = rt
                .loaded
                .iter()
                .filter(|(k, _)| k.as_str() != account_id)
                .map(|(_, v)| v.label.clone())
                .collect();
            let existing_muted = rt.loaded.get(account_id).map(|i| i.muted);
            (
                epoch,
                rt.focus_shield,
                rt.overlay_paused,
                prev,
                existing_muted.is_some(),
                existing_muted.unwrap_or(account.muted),
            )
        };

        // Hide, mute, and pause video/audio in all other social webviews so background feeds burn 0% CPU
        for label in prev_loaded_labels {
            if let Some(wv) = app.get_webview(&label) {
                suspend_background_webview(&wv);
            }
        }
        {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            for (k, v) in rt.loaded.iter_mut() {
                if k != account_id {
                    v.visible = false;
                }
            }
        }

        if focus_shield {
            let _ = app.emit("pulse://social-state-changed", ());
            return Ok(self.enrich_account(account));
        }

        let label = webview_label_for(account_id);
        let safe_w = bounds.width.max(120.0);
        let safe_h = bounds.height.max(120.0);

        if already_exists {
            if let Some(wv) = app.get_webview(&label) {
                let still_active = self
                    .inner
                    .lock()
                    .map(|rt| {
                        rt.epoch == my_epoch
                            && rt.active_id.as_deref() == Some(account_id)
                            && !rt.focus_shield
                            && !rt.overlay_paused
                    })
                    .unwrap_or(false);
                if !still_active || overlay_paused {
                    suspend_background_webview(&wv);
                } else {
                    let _ = wv.set_position(LogicalPosition::new(bounds.x, bounds.y));
                    let _ = wv.set_size(LogicalSize::new(safe_w, safe_h));
                    apply_native_mute(&wv, saved_muted);
                    let _ = wv.show();
                }
                if let Ok(mut rt) = self.inner.lock() {
                    if let Some(info) = rt.loaded.get_mut(account_id) {
                        info.last_active_at = Utc::now();
                        info.keep_alive = account.auto_sleep_mins == 0;
                        info.visible = still_active && !overlay_paused;
                    }
                }
                let _ = app.emit("pulse://social-state-changed", ());
                return Ok(self.enrich_account(account));
            } else if let Ok(mut rt) = self.inner.lock() {
                rt.loaded.remove(account_id);
            }
        }

        // Enforce LRU warm-tab memory cap BEFORE spawning a new Chromium renderer
        self.evict_excess_warm_webviews(app, account_id, MAX_WARM_SOCIAL_WEBVIEWS.saturating_sub(1));

        let window = app
            .get_window("main")
            .ok_or_else(|| "Main window not available".to_string())?;

        // Telegram Web Fix: NEVER boot/wake directly onto a deep private-channel hash (`#-100...`)
        // before Telegram's MTProto dialogs & peer cache hydrate — doing so triggers Telegram's
        // "This channel is private / Something went wrong" popup! Always boot onto clean `/a/` or `/k/`.
        let raw_target_url = if !account.current_url.trim().is_empty() {
            account.current_url.clone()
        } else {
            account.url.clone()
        };
        let target_url_str = sanitize_social_boot_url(&account.platform, &raw_target_url);
        let parsed_url = Url::parse(&target_url_str)
            .or_else(|_| Url::parse(&account.url))
            .map_err(|e| format!("Invalid URL `{target_url_str}`: {e}"))?;

        let profile_dir = self.profile_dir_for(app, &account.profile_dir_key)?;
        let app_nav = app.clone();
        let db_nav = db.clone();
        let mgr_nav = self.clone();
        let acc_id_nav = account_id.to_string();
        let platform_init = account.platform.clone();
        let platform_nav = account.platform.clone();
        let init_script = build_social_init_script(&platform_init, account.feed_blocker);

        // Desktop mode deliberately uses WebView2's authentic Evergreen Chromium User-Agent so
        // `User-Agent` and `Sec-CH-UA` Client Hints always stay 100% consistent for Google OAuth,
        // TikTok, Instagram, X, and Telegram. Only override UA when the user explicitly selects Mobile.
        let mut builder = WebviewBuilder::new(&label, WebviewUrl::External(parsed_url))
            .data_directory(profile_dir)
            .disable_drag_drop_handler()
            .enable_clipboard_access()
            .zoom_hotkeys_enabled(true)
            .browser_accelerator_keys(true)
            .accept_first_mouse(true)
            .devtools(true)
            .initialization_script(&init_script)
            .on_permission_request(|_wv, kind| match kind {
                PermissionKind::Microphone
                | PermissionKind::Camera
                | PermissionKind::Notifications
                | PermissionKind::ClipboardRead
                | PermissionKind::Autoplay
                | PermissionKind::AutomaticDownloads
                | PermissionKind::FileSystemAccess
                | PermissionKind::LocalFonts
                | PermissionKind::WindowManagement => PermissionResponse::Allow,
                _ => PermissionResponse::Default,
            })
            .on_new_window(|url, _features| {
                // Allow OAuth sign-in popups (Google, Apple, Facebook, X, etc.) and about:blank
                // popups inside the same isolated WebView2 profile with `window.opener` intact.
                if is_allowed_popup_url(&url) {
                    NewWindowResponse::Allow
                } else {
                    NewWindowResponse::Deny
                }
            })
            .on_navigation(move |nav_url| {
                let raw_url_s = nav_url.to_string();
                if raw_url_s.starts_with("http://") || raw_url_s.starts_with("https://") {
                    // For Telegram Web, persist the hash-free client root (`/a/` or `/k/`) so waking from
                    // sleep or restarting never deep-links into an unhydrated `#-100...` private channel hash!
                    let persisted_url = sanitize_social_boot_url(&platform_nav, &raw_url_s);
                    if let Ok(mut rt) = mgr_nav.inner.lock() {
                        if let Some(info) = rt.loaded.get_mut(&acc_id_nav) {
                            info.current_url = persisted_url.clone();
                            info.last_active_at = Utc::now();
                        }
                    }
                    let _ = db_nav.update_social_current_url(&acc_id_nav, &persisted_url);
                    let _ = app_nav.emit(
                        "pulse://social-url-changed",
                        serde_json::json!({ "account_id": acc_id_nav, "url": raw_url_s }),
                    );
                }
                true
            });
        if account.user_agent_mode == "mobile" {
            builder = builder.user_agent(MOBILE_IPHONE_UA);
        }

        // Bail out before spawning a new WebView2 if the user already navigated away
        let still_wanted = self
            .inner
            .lock()
            .map(|rt| {
                rt.epoch == my_epoch
                    && rt.active_id.as_deref() == Some(account_id)
                    && !rt.focus_shield
                    && !rt.overlay_paused
            })
            .unwrap_or(false);
        if !still_wanted {
            let _ = app.emit("pulse://social-state-changed", ());
            return Ok(self.enrich_account(account));
        }

        let wv = window
            .add_child(
                builder,
                LogicalPosition::new(bounds.x, bounds.y),
                LogicalSize::new(safe_w, safe_h),
            )
            .map_err(|e| format!("Failed creating native social WebView: {e}"))?;

        apply_full_browser_webview2_settings(&wv, app);

        if (account.zoom_level - 1.0).abs() > 0.01 {
            let _ = wv.set_zoom(account.zoom_level);
        }

        // Re-check epoch AFTER `add_child` finishes: if the user switched to Storyboard / another
        // preset / Focus Shield while WebView2 was initializing, immediately hide & mute it!
        let should_be_visible = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let valid = rt.epoch == my_epoch
                && rt.active_id.as_deref() == Some(account_id)
                && !rt.focus_shield
                && !rt.overlay_paused;
            rt.loaded.insert(
                account_id.to_string(),
                LoadedSocialWebview {
                    label,
                    current_url: target_url_str,
                    last_active_at: Utc::now(),
                    muted: account.muted,
                    feed_blocker: account.feed_blocker,
                    zoom_level: account.zoom_level,
                    user_agent_mode: account.user_agent_mode.clone(),
                    keep_alive: account.auto_sleep_mins == 0,
                    visible: valid,
                },
            );
            valid
        };

        if should_be_visible {
            if account.muted {
                apply_native_mute(&wv, true);
            }
        } else {
            suspend_background_webview(&wv);
        }

        let _ = app.emit("pulse://social-state-changed", ());
        Ok(self.enrich_account(account))
    }

    fn evict_excess_warm_webviews(&self, app: &AppHandle, keep_id: &str, max_others: usize) {
        let to_evict: Vec<(String, String)> = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            let mut candidates: Vec<(String, DateTime<Utc>, String)> = rt
                .loaded
                .iter()
                .filter(|(k, v)| k.as_str() != keep_id && !v.keep_alive)
                .map(|(k, v)| (k.clone(), v.last_active_at, v.label.clone()))
                .collect();
            if candidates.len() <= max_others {
                return;
            }
            // Evict least-recently-used background accounts first
            candidates.sort_by_key(|(_, ts, _)| *ts);
            let excess = candidates.len() - max_others;
            candidates
                .into_iter()
                .take(excess)
                .map(|(id, _, lbl)| {
                    rt.loaded.remove(&id);
                    (id, lbl)
                })
                .collect()
        };

        for (_, label) in to_evict {
            if let Some(wv) = app.get_webview(&label) {
                suspend_background_webview(&wv);
                let _ = wv.close();
            }
        }
    }

    pub fn sync_bounds(&self, app: &AppHandle, bounds: SocialBounds) -> Result<(), String> {
        let active_label = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            rt.last_bounds = Some(bounds.clone());
            if rt.focus_shield || rt.overlay_paused {
                return Ok(());
            }
            rt.active_id
                .as_ref()
                .and_then(|id| rt.loaded.get(id))
                .filter(|info| info.visible)
                .map(|info| info.label.clone())
        };
        if let Some(label) = active_label {
            if let Some(wv) = app.get_webview(&label) {
                let _ = wv.set_position(LogicalPosition::new(bounds.x, bounds.y));
                let _ = wv.set_size(LogicalSize::new(bounds.width.max(120.0), bounds.height.max(120.0)));
            }
        }
        Ok(())
    }

    pub fn hide_all(&self, app: &AppHandle, clear_active: bool) {
        let mut labels: std::collections::HashSet<String> = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if clear_active {
                rt.active_id = None;
                rt.epoch = rt.epoch.wrapping_add(1);
            }
            for info in rt.loaded.values_mut() {
                info.visible = false;
            }
            rt.loaded.values().map(|v| v.label.clone()).collect()
        };
        // Sweep ALL Tauri webviews prefixed with `social_` so even a just-spawned or orphaned
        // WebView2 can NEVER remain floating over Storyboard or other workspace views!
        for wv in app.webviews().into_values() {
            let lbl = wv.label().to_string();
            if lbl.starts_with("social_") {
                labels.insert(lbl);
            }
        }
        for label in labels {
            if let Some(wv) = app.get_webview(&label) {
                suspend_background_webview(&wv);
            }
        }
        if let Some(main_wv) = app.get_webview("main") {
            let _ = main_wv.set_focus();
        }
        let _ = app.emit("pulse://social-state-changed", ());
    }

    pub fn set_overlay_paused(&self, app: &AppHandle, paused: bool) {
        let (active_info, bounds, focus_shield) = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.overlay_paused = paused;
            let focus_shield = rt.focus_shield;
            let active_id = rt.active_id.clone();
            let active = active_id
                .as_deref()
                .and_then(|id| rt.loaded.get_mut(id))
                .map(|i| {
                    i.visible = !paused && !focus_shield;
                    (i.label.clone(), i.muted)
                });
            (active, rt.last_bounds.clone(), focus_shield)
        };
        if let Some((label, saved_muted)) = active_info {
            if let Some(wv) = app.get_webview(&label) {
                if paused || focus_shield {
                    suspend_background_webview(&wv);
                } else {
                    if let Some(b) = bounds {
                        let _ = wv.set_position(LogicalPosition::new(b.x, b.y));
                        let _ = wv.set_size(LogicalSize::new(b.width.max(120.0), b.height.max(120.0)));
                    }
                    apply_native_mute(&wv, saved_muted);
                    let _ = wv.show();
                }
            }
        }
    }

    pub fn set_focus_shield(&self, app: &AppHandle, enabled: bool) -> bool {
        let (all_labels, active_info, overlay_paused, bounds) = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.focus_shield = enabled;
            let overlay_paused = rt.overlay_paused;
            let active_id = rt.active_id.clone();
            let items: Vec<String> = rt.loaded.values().map(|v| v.label.clone()).collect();
            let active = active_id
                .as_deref()
                .and_then(|id| rt.loaded.get_mut(id))
                .map(|v| {
                    v.visible = !enabled && !overlay_paused;
                    (v.label.clone(), v.muted)
                });
            if enabled {
                for v in rt.loaded.values_mut() {
                    v.visible = false;
                }
            }
            (items, active, overlay_paused, rt.last_bounds.clone())
        };

        if enabled {
            for label in all_labels {
                if let Some(wv) = app.get_webview(&label) {
                    suspend_background_webview(&wv);
                }
            }
        } else if !overlay_paused {
            // Only unmute & show the currently active social webview; keep background warm tabs muted!
            if let Some((label, saved_muted)) = active_info {
                if let Some(wv) = app.get_webview(&label) {
                    if let Some(b) = bounds {
                        let _ = wv.set_position(LogicalPosition::new(b.x, b.y));
                        let _ = wv.set_size(LogicalSize::new(b.width.max(120.0), b.height.max(120.0)));
                    }
                    apply_native_mute(&wv, saved_muted);
                    let _ = wv.show();
                }
            }
        }

        let _ = app.emit("pulse://social-state-changed", ());
        enabled
    }

    pub fn set_muted(&self, app: &AppHandle, db: &Database, account_id: &str, muted: bool) -> Result<(), String> {
        db.set_social_muted(account_id, muted)?;
        let label = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            if let Some(info) = rt.loaded.get_mut(account_id) {
                info.muted = muted;
                Some((info.label.clone(), rt.focus_shield))
            } else {
                None
            }
        };
        if let Some((lbl, shield)) = label {
            if let Some(wv) = app.get_webview(&lbl) {
                apply_native_mute(&wv, muted || shield);
            }
        }
        let _ = app.emit("pulse://social-state-changed", ());
        Ok(())
    }

    pub fn set_feed_blocker(&self, app: &AppHandle, db: &Database, account_id: &str, enabled: bool) -> Result<(), String> {
        let acc = db
            .get_social_account(account_id)?
            .ok_or_else(|| format!("Social account not found: {account_id}"))?;
        db.set_social_feed_blocker(account_id, enabled)?;
        let label = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            if let Some(info) = rt.loaded.get_mut(account_id) {
                info.feed_blocker = enabled;
                Some(info.label.clone())
            } else {
                None
            }
        };
        if let Some(lbl) = label {
            if let Some(wv) = app.get_webview(&lbl) {
                let js = build_feed_blocker_script(&acc.platform, enabled);
                let _ = wv.eval(&js);
            }
        }
        let _ = app.emit("pulse://social-state-changed", ());
        Ok(())
    }

    pub fn set_zoom(&self, app: &AppHandle, db: &Database, account_id: &str, zoom: f64) -> Result<(), String> {
        let clamped = zoom.clamp(0.5, 2.0);
        db.set_social_zoom(account_id, clamped)?;
        let label = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            if let Some(info) = rt.loaded.get_mut(account_id) {
                info.zoom_level = clamped;
                Some(info.label.clone())
            } else {
                None
            }
        };
        if let Some(lbl) = label {
            if let Some(wv) = app.get_webview(&lbl) {
                let _ = wv.set_zoom(clamped);
            }
        }
        let _ = app.emit("pulse://social-state-changed", ());
        Ok(())
    }

    pub fn set_user_agent_mode(
        &self,
        app: &AppHandle,
        db: &Database,
        account_id: &str,
        mode: &str,
    ) -> Result<SocialAccount, String> {
        db.set_social_ua_mode(account_id, mode)?;
        let bounds = {
            let rt = self.inner.lock().map_err(|e| e.to_string())?;
            rt.last_bounds.clone()
        };
        // Recreate webview cleanly with the new UA while preserving its isolated persistent profile.
        // Give WebView2 a brief settle window so LevelDB/Cookie file locks flush & release cleanly.
        let _ = self.sleep_account(app, account_id);
        std::thread::sleep(std::time::Duration::from_millis(180));
        if let Some(b) = bounds {
            self.activate(app, db, account_id, b)
        } else {
            let acc = db
                .get_social_account(account_id)?
                .ok_or_else(|| "Account not found".to_string())?;
            Ok(self.enrich_account(acc))
        }
    }

    pub fn sync_keep_alive(&self, account_id: &str, auto_sleep_mins: i64) {
        if let Ok(mut rt) = self.inner.lock() {
            if let Some(info) = rt.loaded.get_mut(account_id) {
                info.keep_alive = auto_sleep_mins == 0;
            }
        }
    }

    /// Capture live rendered pixels from the docked Social WebView2 viewport (Instant Reference Capture)
    /// directly into the Rust Asset Vault!
    pub fn capture_social_frame(
        &self,
        app: &AppHandle,
        db: &Database,
        vault: &AssetVault,
        account_id: &str,
        crop: Option<SocialBounds>,
    ) -> Result<AssetRecord, String> {
        let win = app
            .get_window("main")
            .ok_or_else(|| "Main window unavailable".to_string())?;
        let origin = win.inner_position().map_err(|e| e.to_string())?;
        let scale = win.scale_factor().unwrap_or(1.0);
        let rect = match crop {
            Some(c) => c,
            None => self
                .inner
                .lock()
                .map_err(|e| e.to_string())?
                .last_bounds
                .clone()
                .ok_or_else(|| "Social viewport bounds not initialized".to_string())?,
        };

        let phys_x = origin.x + (rect.x * scale).round() as i32;
        let phys_y = origin.y + (rect.y * scale).round() as i32;
        let phys_w = (rect.width * scale).round() as i32;
        let phys_h = (rect.height * scale).round() as i32;

        vault.capture_screen_rect(db, phys_x, phys_y, phys_w, phys_h, &format!("snip_{account_id}"))
    }

    pub fn sleep_account(&self, app: &AppHandle, account_id: &str) -> Result<(), String> {
        let label = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            if rt.active_id.as_deref() == Some(account_id) {
                rt.active_id = None;
            }
            rt.loaded.remove(account_id).map(|v| v.label)
        };
        if let Some(lbl) = label {
            if let Some(wv) = app.get_webview(&lbl) {
                let _ = wv.close();
            }
        }
        let _ = app.emit("pulse://social-state-changed", ());
        Ok(())
    }

    pub fn sleep_all(&self, app: &AppHandle) -> usize {
        let mut labels: std::collections::HashSet<String> = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.active_id = None;
            rt.epoch = rt.epoch.wrapping_add(1);
            rt.loaded.drain().map(|(_, v)| v.label).collect()
        };
        for wv in app.webviews().into_values() {
            let lbl = wv.label().to_string();
            if lbl.starts_with("social_") {
                labels.insert(lbl);
            }
        }
        let count = labels.len();
        for lbl in labels {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_background_webview(&wv);
                let _ = wv.close();
            }
        }
        let _ = app.emit("pulse://social-state-changed", ());
        count
    }

    /// Hibernates standard social accounts when minimizing to tray, while keeping any user-pinned
    /// `Keep Alive` accounts (`auto_sleep_mins == 0`, e.g. Telegram) quietly suspended in background.
    pub fn sleep_for_tray(&self, app: &AppHandle) -> usize {
        let (to_close, to_suspend): (Vec<String>, Vec<String>) = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.active_id = None;
            rt.epoch = rt.epoch.wrapping_add(1);
            let mut close_ids = Vec::new();
            let mut suspend_labels = Vec::new();
            for (id, info) in rt.loaded.iter_mut() {
                info.visible = false;
                if info.keep_alive {
                    suspend_labels.push(info.label.clone());
                } else {
                    close_ids.push((id.clone(), info.label.clone()));
                }
            }
            let close_labels: Vec<String> = close_ids
                .into_iter()
                .map(|(id, lbl)| {
                    rt.loaded.remove(&id);
                    lbl
                })
                .collect();
            (close_labels, suspend_labels)
        };

        for lbl in &to_suspend {
            if let Some(wv) = app.get_webview(lbl) {
                suspend_background_webview(&wv);
            }
        }
        let count = to_close.len();
        for lbl in to_close {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_background_webview(&wv);
                let _ = wv.close();
            }
        }
        let _ = app.emit("pulse://social-state-changed", ());
        count
    }

    pub fn navigate_action(
        &self,
        app: &AppHandle,
        account_id: &str,
        action: &str,
        target_url: Option<String>,
    ) -> Result<(), String> {
        let label = webview_label_for(account_id);
        let wv = app
            .get_webview(&label)
            .ok_or_else(|| "Social space is currently sleeping. Click to wake it first.".to_string())?;
        match action {
            "back" => wv.eval("window.history.back();").map_err(|e| e.to_string())?,
            "forward" => wv.eval("window.history.forward();").map_err(|e| e.to_string())?,
            "reload" => wv
                .eval(
                    "try { if (location.hostname.endsWith('telegram.org') && location.hash && location.hash.length > 1) { history.replaceState(null, '', location.pathname); } } catch(_) {} window.location.reload();",
                )
                .map_err(|e| e.to_string())?,
            "goto" => {
                let raw = target_url.ok_or_else(|| "Missing target URL".to_string())?;
                let normalized = if raw.starts_with("http://") || raw.starts_with("https://") {
                    raw
                } else {
                    format!("https://{raw}")
                };
                let parsed = Url::parse(&normalized).map_err(|e| format!("Invalid URL: {e}"))?;
                wv.navigate(parsed).map_err(|e| e.to_string())?;
            }
            _ => return Err(format!("Unknown social action: {action}")),
        }
        Ok(())
    }

    pub fn clear_session(&self, app: &AppHandle, db: &Database, account_id: &str) -> Result<(), String> {
        let account = db
            .get_social_account(account_id)?
            .ok_or_else(|| format!("Social account not found: {account_id}"))?;
        let _ = self.sleep_account(app, account_id);
        let profile_dir = self.profile_dir_for(app, &account.profile_dir_key)?;
        for attempt in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(180 + attempt * 120));
            if !profile_dir.exists() {
                break;
            }
            if std::fs::remove_dir_all(&profile_dir).is_ok() {
                break;
            }
        }
        let _ = db.update_social_current_url(account_id, &account.url);
        Ok(())
    }

    pub fn spawn_hibernation_reaper(&self, app: AppHandle, db: Database) {
        let mgr = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
            loop {
                interval.tick().await;
                let accounts = match db.list_social_accounts() {
                    Ok(list) => list,
                    Err(_) => continue,
                };
                let sleep_map: HashMap<String, i64> = accounts
                    .into_iter()
                    .map(|a| (a.id, a.auto_sleep_mins.max(0)))
                    .collect();

                let now = Utc::now();
                let to_sleep: Vec<String> = {
                    let rt = match mgr.inner.lock() {
                        Ok(g) => g,
                        Err(p) => p.into_inner(),
                    };
                    rt.loaded
                        .iter()
                        .filter(|(id, info)| {
                            let is_active =
                                rt.active_id.as_deref() == Some(id.as_str()) && !rt.focus_shield;
                            if is_active || info.keep_alive {
                                return false;
                            }
                            let timeout_mins = *sleep_map.get(*id).unwrap_or(&15);
                            if timeout_mins == 0 {
                                return false;
                            }
                            (now - info.last_active_at).num_minutes() >= timeout_mins
                        })
                        .map(|(id, _)| id.clone())
                        .collect()
                };

                for id in to_sleep {
                    let _ = mgr.sleep_account(&app, &id);
                }
            }
        });
    }
}

fn is_allowed_popup_url(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http" | "about")
}

/// Strip volatile deep-chat hash fragments (`#-100...`, `#@...`) from Telegram Web URLs when
/// booting/persisting so Telegram's MTProto client always hydrates dialogs cleanly before opening
/// private channels/groups (prevents `"This channel is private / Something went wrong"`).
pub fn sanitize_social_boot_url(platform: &str, raw_url: &str) -> String {
    let trimmed = raw_url.trim();
    if platform.eq_ignore_ascii_case("telegram") {
        if let Ok(mut u) = Url::parse(trimmed) {
            if u.host_str().map(|h| h.ends_with("telegram.org")).unwrap_or(false) {
                u.set_fragment(None);
                let path = u.path();
                if path == "/" || path.is_empty() {
                    return "https://web.telegram.org/a/".to_string();
                }
                return u.to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Combined initialization script for every Social WebView2:
/// 1) Requests Chromium Persistent Storage (`navigator.storage.persist()`) so IndexedDB /
///    localStorage session keys (e.g. Telegram Web MTProto auth keys) are never evicted under
///    disk pressure.
/// 2) Applies per-platform Distraction-Free Feed Blocker CSS when enabled.
fn build_social_init_script(platform: &str, feed_blocker_enabled: bool) -> String {
    let persist_js = r#"
        (() => {
            try {
                if (navigator.storage && typeof navigator.storage.persist === 'function') {
                    navigator.storage.persisted().then((already) => {
                        if (!already) {
                            navigator.storage.persist().catch(() => {});
                        }
                    }).catch(() => {});
                }
            } catch (_) {}
        })();
    "#;
    let blocker_js = build_feed_blocker_script(platform, feed_blocker_enabled);
    format!("{persist_js}\n{blocker_js}")
}

fn webview_label_for(account_id: &str) -> String {
    let clean: String = account_id
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    format!("social_{clean}")
}

fn build_feed_blocker_script(platform: &str, enabled: bool) -> String {
    if !enabled {
        return r#"
            (() => {
                const s = document.getElementById('pulse-feed-blocker-style');
                if (s) s.remove();
            })();
        "#
        .to_string();
    }

    let css = match platform.to_ascii_lowercase().as_str() {
        "x" | "twitter" => {
            r#"
            [data-testid="sidebarColumn"],
            [aria-label="Timeline: Your Home Timeline"],
            [aria-label="Timeline: Explore"],
            [aria-label="Timeline: Trending now"] { display: none !important; }
            "#
        }
        "youtube" => {
            r#"
            ytd-browse[page-subtype="home"] #contents,
            ytd-reel-shelf-renderer,
            ytd-rich-section-renderer,
            #related,
            ytd-watch-next-secondary-results-renderer { display: none !important; }
            "#
        }
        "instagram" => {
            r#"
            main section > div > div > div > article,
            a[href*="/reels/"],
            a[href*="/explore/"] { opacity: 0.04 !important; pointer-events: none !important; filter: blur(18px) !important; }
            "#
        }
        "tiktok" => {
            r#"
            [data-e2e="recommend-list-item-container"],
            [data-e2e="feed-video"],
            div[class*="DivMainContainer"] div[class*="DivItemContainer"] { opacity: 0.04 !important; filter: blur(22px) !important; pointer-events: none !important; }
            "#
        }
        "facebook" => {
            r#"
            [role="feed"],
            [aria-label="Stories"],
            [aria-label="Reels"] { display: none !important; }
            "#
        }
        "linkedin" => {
            r#"
            main .scaffold-finite-scroll,
            aside.scaffold-layout__aside { display: none !important; }
            "#
        }
        "telegram" => "",
        _ => {
            r#"
            [role="feed"], [data-testid="sidebarColumn"], ytd-reel-shelf-renderer { display: none !important; }
            "#
        }
    };

    let escaped = css.replace('\\', "\\\\").replace('`', "\\`");
    format!(
        r#"
        (() => {{
            const apply = () => {{
                let st = document.getElementById('pulse-feed-blocker-style');
                if (!st) {{
                    st = document.createElement('style');
                    st.id = 'pulse-feed-blocker-style';
                    (document.head || document.documentElement).appendChild(st);
                }}
                st.textContent = `{escaped}`;
            }};
            apply();
            if (document.readyState === 'loading') {{
                document.addEventListener('DOMContentLoaded', apply, {{ once: true }});
            }}
        }})();
        "#
    )
}

fn pause_media_in_webview(wv: &Webview) {
    let _ = wv.eval(
        "try { document.querySelectorAll('video,audio').forEach(el => { if (!el.paused) el.pause(); }); } catch(_) {}",
    );
}

fn suspend_background_webview(wv: &Webview) {
    let _ = wv.hide();
    // Move offscreen so Windows WebView2 DirectComposition never bleeds over the main UI,
    // while intentionally preserving logical width/height (avoiding 1x1 resize thrash that
    // breaks responsive web apps like Telegram Web's multi-column chat & MTProto peer cache).
    let _ = wv.set_position(LogicalPosition::new(-10000.0, -10000.0));
    apply_native_mute(wv, true);
    pause_media_in_webview(wv);
}

pub fn apply_full_browser_webview2_settings(wv: &Webview, app: &AppHandle) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Profile3, ICoreWebView2Settings4, ICoreWebView2Settings5,
            ICoreWebView2Settings6, ICoreWebView2_13,
            COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
        };
        use webview2_com::{
            take_pwstr, ContainsFullScreenElementChangedEventHandler,
            WebMessageReceivedEventHandler,
        };
        use windows::core::{Interface, BOOL, PWSTR};

        let app_fs = app.clone();
        let app_noca = app.clone();
        let _ = wv.with_webview(move |platform_wv| unsafe {
            if let Ok(core) = platform_wv.controller().CoreWebView2() {
                // Disable WebView2 tracking-prevention throttling on authenticated Social Spaces so
                // multi-DC WebSockets & SharedWorker storage (e.g. Telegram Web cross-DC channels/groups)
                // never fail with "This channel is private / Something went wrong"!
                if let Ok(core13) = core.cast::<ICoreWebView2_13>() {
                    if let Ok(profile) = core13.Profile() {
                        if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                            let _ = p3.SetPreferredTrackingPreventionLevel(
                                COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                            );
                        }
                    }
                }
                if let Ok(settings) = core.Settings() {
                    let _ = settings.SetAreDefaultContextMenusEnabled(true);
                    let _ = settings.SetIsStatusBarEnabled(true);
                    let _ = settings.SetIsZoomControlEnabled(true);
                    let _ = settings.SetAreDevToolsEnabled(true);
                    let _ = settings.SetAreDefaultScriptDialogsEnabled(true);
                    if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                        let _ = s4.SetIsGeneralAutofillEnabled(true);
                        let _ = s4.SetIsPasswordAutosaveEnabled(true);
                    }
                    if let Ok(s5) = settings.cast::<ICoreWebView2Settings5>() {
                        let _ = s5.SetIsPinchZoomEnabled(true);
                    }
                    if let Ok(s6) = settings.cast::<ICoreWebView2Settings6>() {
                        let _ = s6.SetIsSwipeNavigationEnabled(true);
                    }
                }
                let mut token: i64 = 0;
                let _ = core.add_ContainsFullScreenElementChanged(
                    &ContainsFullScreenElementChangedEventHandler::create(Box::new(
                        move |wv_opt, _| {
                            if let Some(c) = wv_opt {
                                let mut is_fs = BOOL(0);
                                if c.ContainsFullScreenElement(&mut is_fs).is_ok() {
                                    if let Some(win) = app_fs.get_window("main") {
                                        let _ = win.set_fullscreen(is_fs.as_bool());
                                    }
                                }
                            }
                            Ok(())
                        },
                    )),
                    &mut token,
                );
                // CSP-Immune Pulse-NOCA WebMessage bridge shared across BOTH Browser Tabs & Social Spaces
                let mut noca_token: i64 = 0;
                let _ = core.add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else {
                            return Ok(());
                        };
                        let mut raw_msg = PWSTR::null();
                        if args.TryGetWebMessageAsString(&mut raw_msg).is_err() {
                            return Ok(());
                        }
                        let text = take_pwstr(raw_msg);
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                            if val.get("__pulse_noca_msg").and_then(|v| v.as_str()) == Some("result") {
                                if let Some(req_id) = val.get("request_id").and_then(|v| v.as_str()) {
                                    let res = if let Some(err) =
                                        val.get("error").and_then(|v| v.as_str())
                                    {
                                        Err(err.to_string())
                                    } else {
                                        Ok(val
                                            .get("payload")
                                            .cloned()
                                            .unwrap_or(serde_json::Value::Null))
                                    };
                                    app_noca
                                        .state::<crate::commands::AppState>()
                                        .noca
                                        .resolve_response(req_id, res);
                                }
                            }
                        }
                        Ok(())
                    })),
                    &mut noca_token,
                );
            }
        });
    }
    #[cfg(not(windows))]
    {
        let _ = (wv, app);
    }
}

fn apply_native_mute(wv: &Webview, muted: bool) {
    #[cfg(windows)]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
        use windows::core::Interface;
        let _ = wv.with_webview(move |platform_wv| unsafe {
            if let Ok(core) = platform_wv.controller().CoreWebView2() {
                if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
                    let _ = core8.SetIsMuted(muted);
                }
            }
        });
    }
    let js = format!(
        "try {{ document.querySelectorAll('video,audio').forEach(el => {{ el.muted = {muted}; }}); }} catch(_) {{}}"
    );
    let _ = wv.eval(&js);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_oauth_and_blank_popups_while_blocking_unsafe_schemes() {
        let google = Url::parse("https://accounts.google.com/o/oauth2/v2/auth?client_id=tiktok").unwrap();
        let blank = Url::parse("about:blank").unwrap();
        let http = Url::parse("http://localhost:8080/callback").unwrap();
        let js = Url::parse("javascript:alert(1)").unwrap();
        let file = Url::parse("file:///C:/Windows/System32").unwrap();
        let data = Url::parse("data:text/html,<h1>x</h1>").unwrap();

        assert!(is_allowed_popup_url(&google));
        assert!(is_allowed_popup_url(&blank));
        assert!(is_allowed_popup_url(&http));
        assert!(!is_allowed_popup_url(&js));
        assert!(!is_allowed_popup_url(&file));
        assert!(!is_allowed_popup_url(&data));
    }

    #[test]
    fn social_init_script_requests_persistent_storage_for_telegram_and_others() {
        let script = build_social_init_script("telegram", false);
        assert!(script.contains("navigator.storage.persist"));
        assert!(script.contains("pulse-feed-blocker-style"));
    }

    #[test]
    fn sanitizes_telegram_private_channel_hashes_while_preserving_other_platforms() {
        assert_eq!(
            sanitize_social_boot_url("telegram", "https://web.telegram.org/k/#-1001987654321"),
            "https://web.telegram.org/k/"
        );
        assert_eq!(
            sanitize_social_boot_url("telegram", "https://web.telegram.org/a/#@private_channel"),
            "https://web.telegram.org/a/"
        );
        assert_eq!(
            sanitize_social_boot_url("telegram", "https://web.telegram.org/"),
            "https://web.telegram.org/a/"
        );
        assert_eq!(
            sanitize_social_boot_url("tiktok", "https://www.tiktok.com/@drwn#clip"),
            "https://www.tiktok.com/@drwn#clip"
        );
    }
}

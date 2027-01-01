pub mod adblock;
pub mod scraper;

use crate::browser::adblock::{build_cosmetic_adblock_js, normalize_host, AdBlockEngine};
use crate::browser::scraper::{
    build_live_dom_scrape_script, compute_scrape_diff, enrich_scrape_payload, scrape_url_headless,
};
use crate::db::Database;
use crate::models::{
    AdBlockStats, AssetRecord, BrowserSettings, BrowserTab, ScrapeSnapshot, SocialBounds,
};
use crate::social::apply_full_browser_webview2_settings;
use crate::vault::AssetVault;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::webview::{NewWindowResponse, PermissionKind, PermissionResponse, WebviewBuilder};
use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Webview, WebviewUrl};
use tokio::sync::oneshot;
use url::Url;
use uuid::Uuid;

const MOBILE_IPHONE_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1";
const MAX_WARM_BROWSER_TABS: usize = 6;
pub const NEWTAB_URL: &str = "pulse://newtab";

#[derive(Debug, Clone)]
struct TabRecord {
    id: String,
    title: String,
    url: String,
    pinned: bool,
    muted: bool,
    zoom_level: f64,
    user_agent_mode: String,
    reader_mode: bool,
    force_dark: bool,
    loading: bool,
    webview_label: Option<String>,
    visible: bool,
    last_active_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
}

struct BrowserRuntime {
    active_tab_id: Option<String>,
    epoch: u64,
    overlay_paused: bool,
    last_bounds: Option<SocialBounds>,
    tabs: Vec<TabRecord>,
    settings: BrowserSettings,
}

impl Default for BrowserRuntime {
    fn default() -> Self {
        let now = Utc::now();
        let initial_id = "btab-home".to_string();
        Self {
            active_tab_id: Some(initial_id.clone()),
            epoch: 0,
            overlay_paused: false,
            last_bounds: None,
            tabs: vec![TabRecord {
                id: initial_id,
                title: "New Tab".to_string(),
                url: NEWTAB_URL.to_string(),
                pinned: false,
                muted: false,
                zoom_level: 1.0,
                user_agent_mode: "desktop".to_string(),
                reader_mode: false,
                force_dark: false,
                loading: false,
                webview_label: None,
                visible: false,
                last_active_at: now,
                created_at: now,
            }],
            settings: BrowserSettings::default(),
        }
    }
}

type PendingScrapeMap = Arc<Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>>;

#[derive(Clone)]
pub struct BrowserManager {
    inner: Arc<Mutex<BrowserRuntime>>,
    adblock: AdBlockEngine,
    pending_scrapes: PendingScrapeMap,
}

impl Default for BrowserManager {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserManager {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(BrowserRuntime::default())),
            adblock: AdBlockEngine::new(),
            pending_scrapes: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn load_settings_from_db(&self, db: &Database) {
        let settings = db.get_browser_settings();
        self.adblock.apply_settings(&settings);
        if let Ok(mut rt) = self.inner.lock() {
            rt.settings = settings;
        }
    }

    pub fn get_settings(&self) -> BrowserSettings {
        self.inner
            .lock()
            .map(|rt| rt.settings.clone())
            .unwrap_or_default()
    }

    pub fn update_settings(
        &self,
        app: &AppHandle,
        db: &Database,
        next: BrowserSettings,
    ) -> Result<BrowserSettings, String> {
        let saved = db.save_browser_settings(&next)?;
        self.adblock.apply_settings(&saved);
        let labels: Vec<(String, String, bool)> = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            rt.settings = saved.clone();
            rt.tabs
                .iter()
                .filter_map(|t| {
                    t.webview_label
                        .clone()
                        .map(|lbl| (lbl, t.url.clone(), t.force_dark))
                })
                .collect()
        };
        // Live-update cosmetic adblock & custom CSS across all warm browser tabs immediately
        for (lbl, url, tab_dark) in labels {
            if let Some(wv) = app.get_webview(&lbl) {
                let host = extract_host(&url);
                let eff_level = if self.adblock.is_domain_allowlisted(&host) {
                    "off".to_string()
                } else {
                    saved.adblock_level.clone()
                };
                let _ = wv.eval(build_cosmetic_adblock_js(&eff_level));
                let _ = wv.eval(build_force_dark_js(saved.force_dark || tab_dark));
                let css = saved.custom_css_by_domain.get(&host).cloned().unwrap_or_default();
                let _ = wv.eval(build_custom_css_js(&css));
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(saved)
    }

    pub fn adblock_stats(&self) -> AdBlockStats {
        let active_id = self
            .inner
            .lock()
            .ok()
            .and_then(|rt| rt.active_tab_id.clone());
        self.adblock.stats(active_id.as_deref())
    }

    pub fn counts(&self) -> (usize, usize) {
        let rt = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        let active = rt.tabs.iter().filter(|t| t.webview_label.is_some()).count();
        let sleeping = rt.tabs.len().saturating_sub(active);
        (active, sleeping)
    }

    pub fn active_webview_label(&self) -> Option<(String, String)> {
        let rt = self.inner.lock().ok()?;
        let active_id = rt.active_tab_id.as_deref()?;
        let tab = rt.tabs.iter().find(|t| t.id == active_id)?;
        let lbl = tab.webview_label.clone()?;
        Some((lbl, tab.url.clone()))
    }

    /// Find an open OR hibernated (sleeping) tab matching `query` by URL/title/id.
    /// When `query` is empty/None, prefers the active real tab (even if sleeping), then
    /// the most-recently-active real tab, so DARWIN/NOCA can wake it seamlessly.
    /// Returns `(tab_id, title, url, is_awake)`.
    pub fn find_matching_tab(&self, query: Option<&str>) -> Option<(String, String, String, bool)> {
        let rt = self.inner.lock().ok()?;
        let q = query.unwrap_or("").trim().to_ascii_lowercase();
        if !q.is_empty() {
            let mut candidates: Vec<&TabRecord> = rt
                .tabs
                .iter()
                .filter(|t| {
                    t.id.to_ascii_lowercase() == q
                        || t.url.to_ascii_lowercase().contains(&q)
                        || t.title.to_ascii_lowercase().contains(&q)
                })
                .collect();
            candidates.sort_by(|a, b| {
                let a_real = a.url != NEWTAB_URL;
                let b_real = b.url != NEWTAB_URL;
                b_real
                    .cmp(&a_real)
                    .then_with(|| b.webview_label.is_some().cmp(&a.webview_label.is_some()))
                    .then_with(|| b.last_active_at.cmp(&a.last_active_at))
            });
            return candidates.first().map(|t| {
                (
                    t.id.clone(),
                    t.title.clone(),
                    t.url.clone(),
                    t.webview_label.is_some(),
                )
            });
        }

        if let Some(active_id) = rt.active_tab_id.as_deref() {
            if let Some(tab) = rt.tabs.iter().find(|t| t.id == active_id && t.url != NEWTAB_URL) {
                return Some((
                    tab.id.clone(),
                    tab.title.clone(),
                    tab.url.clone(),
                    tab.webview_label.is_some(),
                ));
            }
        }
        rt.tabs
            .iter()
            .filter(|t| t.url != NEWTAB_URL)
            .max_by_key(|t| (t.webview_label.is_some(), t.last_active_at))
            .map(|t| {
                (
                    t.id.clone(),
                    t.title.clone(),
                    t.url.clone(),
                    t.webview_label.is_some(),
                )
            })
    }

    pub fn is_active_webview_visible(&self) -> bool {
        let Ok(rt) = self.inner.lock() else {
            return false;
        };
        let Some(active_id) = rt.active_tab_id.as_deref() else {
            return false;
        };
        rt.tabs
            .iter()
            .find(|t| t.id == active_id)
            .map(|t| t.visible && t.webview_label.is_some() && t.url != NEWTAB_URL)
            .unwrap_or(false)
    }

    pub fn list_tabs(&self) -> Vec<BrowserTab> {
        let rt = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        rt.tabs
            .iter()
            .map(|t| {
                let (blocked_count, blocked_hosts) = self.adblock.tab_summary(&t.id);
                let is_active = rt.active_tab_id.as_deref() == Some(t.id.as_str());
                let runtime_state = if t.url == NEWTAB_URL {
                    if is_active { "newtab" } else { "sleeping" }
                } else if t.webview_label.is_some() {
                    if is_active && t.visible {
                        "active"
                    } else {
                        "background"
                    }
                } else {
                    "sleeping"
                };
                BrowserTab {
                    id: t.id.clone(),
                    title: t.title.clone(),
                    url: t.url.clone(),
                    pinned: t.pinned,
                    muted: t.muted,
                    zoom_level: t.zoom_level,
                    user_agent_mode: t.user_agent_mode.clone(),
                    reader_mode: t.reader_mode,
                    force_dark: t.force_dark,
                    loading: t.loading,
                    is_active,
                    runtime_state: runtime_state.to_string(),
                    blocked_count,
                    blocked_hosts,
                    last_active_at: t.last_active_at.to_rfc3339(),
                }
            })
            .collect()
    }

    pub fn create_tab(
        &self,
        app: &AppHandle,
        url_opt: Option<&str>,
        title_opt: Option<&str>,
        pinned: bool,
    ) -> Result<BrowserTab, String> {
        let now = Utc::now();
        let id = format!("btab-{}", &Uuid::new_v4().to_string()[..8]);
        let settings = self.get_settings();
        let resolved_url = match url_opt.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) if raw == NEWTAB_URL => NEWTAB_URL.to_string(),
            Some(raw) => resolve_omnibox_input(raw, &settings),
            None => NEWTAB_URL.to_string(),
        };
        let initial_title = title_opt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| {
                if resolved_url == NEWTAB_URL {
                    "New Tab".to_string()
                } else {
                    extract_host(&resolved_url)
                }
            });

        {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            rt.tabs.push(TabRecord {
                id: id.clone(),
                title: initial_title,
                url: resolved_url,
                pinned,
                muted: false,
                zoom_level: 1.0,
                user_agent_mode: "desktop".to_string(),
                reader_mode: false,
                force_dark: settings.force_dark,
                loading: false,
                webview_label: None,
                visible: false,
                last_active_at: now,
                created_at: now,
            });
            rt.active_tab_id = Some(id.clone());
            rt.epoch = rt.epoch.wrapping_add(1);
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        self.list_tabs()
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| "Created tab disappeared".to_string())
    }

    pub fn close_tab(&self, app: &AppHandle, tab_id: &str) -> Result<Vec<BrowserTab>, String> {
        let label_to_close = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let pos = rt.tabs.iter().position(|t| t.id == tab_id);
            let lbl = pos.and_then(|i| rt.tabs[i].webview_label.clone());
            if let Some(i) = pos {
                rt.tabs.remove(i);
            }
            if rt.tabs.is_empty() {
                let now = Utc::now();
                let default_force_dark = rt.settings.force_dark;
                rt.tabs.push(TabRecord {
                    id: format!("btab-{}", &Uuid::new_v4().to_string()[..8]),
                    title: "New Tab".to_string(),
                    url: NEWTAB_URL.to_string(),
                    pinned: false,
                    muted: false,
                    zoom_level: 1.0,
                    user_agent_mode: "desktop".to_string(),
                    reader_mode: false,
                    force_dark: default_force_dark,
                    loading: false,
                    webview_label: None,
                    visible: false,
                    last_active_at: now,
                    created_at: now,
                });
            }
            if rt.active_tab_id.as_deref() == Some(tab_id) {
                let next_idx = pos.unwrap_or(0).min(rt.tabs.len() - 1);
                rt.active_tab_id = Some(rt.tabs[next_idx].id.clone());
                rt.epoch = rt.epoch.wrapping_add(1);
            }
            lbl
        };

        self.adblock.remove_tab(tab_id);
        if let Some(lbl) = label_to_close {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_browser_webview(&wv);
                let _ = wv.close();
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(self.list_tabs())
    }

    pub fn duplicate_tab(&self, app: &AppHandle, tab_id: &str) -> Result<BrowserTab, String> {
        let (url, title) = {
            let rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| format!("Tab not found: {tab_id}"))?;
            (tab.url.clone(), tab.title.clone())
        };
        self.create_tab(app, Some(&url), Some(&title), false)
    }

    pub fn toggle_pin_tab(&self, app: &AppHandle, tab_id: &str) -> Result<Vec<BrowserTab>, String> {
        {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            if let Some(tab) = rt.tabs.iter_mut().find(|t| t.id == tab_id) {
                tab.pinned = !tab.pinned;
            }
            rt.tabs.sort_by_key(|t| (!t.pinned, t.created_at));
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(self.list_tabs())
    }

    fn profile_dir(&self, app: &AppHandle) -> Result<PathBuf, String> {
        let base = app
            .path()
            .app_local_data_dir()
            .map_err(|e| format!("Failed resolving app_local_data_dir: {e}"))?;
        let dir = base.join("browser_profile").join("default");
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed creating browser profile dir: {e}"))?;
        Ok(dir)
    }

    pub fn activate_tab(
        &self,
        app: &AppHandle,
        db: &Database,
        tab_id: &str,
        bounds: SocialBounds,
    ) -> Result<BrowserTab, String> {
        let (
            my_epoch,
            overlay_paused,
            other_labels,
            tab_snapshot,
            settings,
        ) = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter()
                .find(|t| t.id == tab_id)
                .cloned()
                .ok_or_else(|| format!("Browser tab not found: {tab_id}"))?;
            rt.epoch = rt.epoch.wrapping_add(1);
            let epoch = rt.epoch;
            rt.last_bounds = Some(bounds.clone());
            rt.active_tab_id = Some(tab_id.to_string());
            let others: Vec<String> = rt
                .tabs
                .iter()
                .filter(|t| t.id != tab_id)
                .filter_map(|t| t.webview_label.clone())
                .collect();
            for t in rt.tabs.iter_mut() {
                if t.id != tab_id {
                    t.visible = false;
                }
            }
            (epoch, rt.overlay_paused, others, tab, rt.settings.clone())
        };

        for lbl in other_labels {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_browser_webview(&wv);
            }
        }

        // Pure-React New Tab Startpage burns 0 WebView2 RAM!
        if tab_snapshot.url == NEWTAB_URL {
            let _ = app.emit("pulse://browser-state-changed", ());
            return self
                .list_tabs()
                .into_iter()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| "Tab missing".to_string());
        }

        let label = browser_label_for(tab_id);
        let safe_w = bounds.width.max(120.0);
        let safe_h = bounds.height.max(120.0);

        if tab_snapshot.webview_label.is_some() {
            if let Some(wv) = app.get_webview(&label) {
                let still_active = self
                    .inner
                    .lock()
                    .map(|rt| {
                        rt.epoch == my_epoch
                            && rt.active_tab_id.as_deref() == Some(tab_id)
                            && !rt.overlay_paused
                    })
                    .unwrap_or(false);
                if !still_active || overlay_paused {
                    suspend_browser_webview(&wv);
                } else {
                    let _ = wv.set_position(LogicalPosition::new(bounds.x, bounds.y));
                    let _ = wv.set_size(LogicalSize::new(safe_w, safe_h));
                    apply_browser_mute(&wv, tab_snapshot.muted);
                    let _ = wv.show();
                }
                if let Ok(mut rt) = self.inner.lock() {
                    if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.last_active_at = Utc::now();
                        t.visible = still_active && !overlay_paused;
                    }
                }
                let _ = app.emit("pulse://browser-state-changed", ());
                return self
                    .list_tabs()
                    .into_iter()
                    .find(|t| t.id == tab_id)
                    .ok_or_else(|| "Tab missing".to_string());
            } else if let Ok(mut rt) = self.inner.lock() {
                if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tab_id) {
                    t.webview_label = None;
                }
            }
        }

        self.evict_excess_warm_tabs(app, tab_id, MAX_WARM_BROWSER_TABS.saturating_sub(1));

        let window = app
            .get_window("main")
            .ok_or_else(|| "Main window not available".to_string())?;
        let parsed_url = Url::parse(&tab_snapshot.url)
            .map_err(|e| format!("Invalid URL `{}`: {e}", tab_snapshot.url))?;
        let profile_dir = self.profile_dir(app)?;
        let initial_host = extract_host(&tab_snapshot.url);
        let eff_shield = if self.adblock.is_domain_allowlisted(&initial_host) {
            "off".to_string()
        } else {
            settings.adblock_level.clone()
        };
        let custom_css = settings
            .custom_css_by_domain
            .get(&initial_host)
            .cloned()
            .unwrap_or_default();
        let init_script = build_browser_init_script(
            &eff_shield,
            settings.force_dark || tab_snapshot.force_dark,
            &custom_css,
        );

        let app_nav = app.clone();
        let db_nav = db.clone();
        let mgr_nav = self.clone();
        let tid_nav = tab_id.to_string();

        let app_title = app.clone();
        let mgr_title = self.clone();
        let tid_title = tab_id.to_string();

        let app_load = app.clone();
        let mgr_load = self.clone();
        let tid_load = tab_id.to_string();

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
                if matches!(url.scheme(), "https" | "http" | "about") {
                    NewWindowResponse::Allow
                } else {
                    NewWindowResponse::Deny
                }
            })
            .on_document_title_changed(move |_wv, title| {
                if !title.trim().is_empty() {
                    if let Ok(mut rt) = mgr_title.inner.lock() {
                        if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tid_title) {
                            t.title = title.clone();
                        }
                    }
                    let _ = app_title.emit("pulse://browser-state-changed", ());
                }
            })
            .on_page_load(move |_wv, payload| {
                let is_loading = matches!(payload.event(), tauri::webview::PageLoadEvent::Started);
                if let Ok(mut rt) = mgr_load.inner.lock() {
                    if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tid_load) {
                        t.loading = is_loading;
                        let u = payload.url().to_string();
                        if u.starts_with("http://") || u.starts_with("https://") {
                            t.url = u;
                        }
                    }
                }
                let _ = app_load.emit("pulse://browser-state-changed", ());
            })
            .on_navigation(move |nav_url| {
                let url_s = nav_url.to_string();
                if url_s.starts_with("http://") || url_s.starts_with("https://") {
                    let prev_host = mgr_nav
                        .inner
                        .lock()
                        .ok()
                        .and_then(|rt| {
                            rt.tabs
                                .iter()
                                .find(|t| t.id == tid_nav)
                                .map(|t| extract_host(&t.url))
                        })
                        .unwrap_or_default();
                    let next_host = extract_host(&url_s);
                    if prev_host != next_host {
                        mgr_nav.adblock.reset_tab(&tid_nav);
                    }
                    if let Ok(mut rt) = mgr_nav.inner.lock() {
                        if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tid_nav) {
                            t.url = url_s.clone();
                            t.last_active_at = Utc::now();
                        }
                    }
                    let _ = db_nav.record_browser_history(&url_s, &next_host);
                    let _ = app_nav.emit(
                        "pulse://browser-url-changed",
                        json!({ "tab_id": tid_nav, "url": url_s }),
                    );
                }
                true
            });

        if tab_snapshot.user_agent_mode == "mobile" {
            builder = builder.user_agent(MOBILE_IPHONE_UA);
        }

        let still_wanted = self
            .inner
            .lock()
            .map(|rt| {
                rt.epoch == my_epoch
                    && rt.active_tab_id.as_deref() == Some(tab_id)
                    && !rt.overlay_paused
            })
            .unwrap_or(false);
        if !still_wanted {
            let _ = app.emit("pulse://browser-state-changed", ());
            return self
                .list_tabs()
                .into_iter()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| "Tab missing".to_string());
        }

        let wv = window
            .add_child(
                builder,
                LogicalPosition::new(bounds.x, bounds.y),
                LogicalSize::new(safe_w, safe_h),
            )
            .map_err(|e| format!("Failed creating Pulse Browser WebView: {e}"))?;

        apply_full_browser_webview2_settings(&wv, app);
        self.attach_native_adblock_and_bridge(&wv, app, tab_id);

        if (tab_snapshot.zoom_level - 1.0).abs() > 0.01 {
            let _ = wv.set_zoom(tab_snapshot.zoom_level);
        }

        let should_be_visible = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let valid = rt.epoch == my_epoch
                && rt.active_tab_id.as_deref() == Some(tab_id)
                && !rt.overlay_paused;
            if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tab_id) {
                t.webview_label = Some(label);
                t.last_active_at = Utc::now();
                t.visible = valid;
            }
            valid
        };

        if should_be_visible {
            if tab_snapshot.muted {
                apply_browser_mute(&wv, true);
            }
        } else {
            suspend_browser_webview(&wv);
        }

        let _ = app.emit("pulse://browser-state-changed", ());
        self.list_tabs()
            .into_iter()
            .find(|t| t.id == tab_id)
            .ok_or_else(|| "Tab missing".to_string())
    }

    fn attach_native_adblock_and_bridge(&self, wv: &Webview, app: &AppHandle, tab_id: &str) {
        #[cfg(windows)]
        {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
            };
            use webview2_com::{
                take_pwstr, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
            };
            use windows::core::{HSTRING, PWSTR};

            let adblock = self.adblock.clone();
            let inner_ref = self.inner.clone();
            let pending_ref = self.pending_scrapes.clone();
            let app_emit = app.clone();
            let tid_ad = tab_id.to_string();
            let tid_msg = tab_id.to_string();

            let _ = wv.with_webview(move |platform_wv| unsafe {
                let env = platform_wv.environment();
                if let Ok(core) = platform_wv.controller().CoreWebView2() {
                    // 1. Native Network-Layer Ad & Tracker Blocker (cancels requests BEFORE download!)
                    let _ = core.AddWebResourceRequestedFilter(
                        &HSTRING::from("*"),
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    );
                    let mut ad_token: i64 = 0;
                    let _ = core.add_WebResourceRequested(
                        &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                            let Some(args) = args else {
                                return Ok(());
                            };
                            let Ok(req) = args.Request() else {
                                return Ok(());
                            };
                            let mut uri_raw = PWSTR::null();
                            if req.Uri(&mut uri_raw).is_err() {
                                return Ok(());
                            }
                            let uri = take_pwstr(uri_raw);
                            let page_host = inner_ref
                                .lock()
                                .ok()
                                .and_then(|rt| {
                                    rt.tabs
                                        .iter()
                                        .find(|t| t.id == tid_ad)
                                        .map(|t| extract_host(&t.url))
                                })
                                .unwrap_or_default();

                            if let Some(blocked_host) = adblock.should_block(&uri, &page_host) {
                                if let Ok(resp) = env.CreateWebResourceResponse(
                                    None,
                                    403,
                                    &HSTRING::from("Blocked by Pulse Shield"),
                                    &HSTRING::from(
                                        "Content-Type: text/plain\r\nAccess-Control-Allow-Origin: *",
                                    ),
                                ) {
                                    let _ = args.SetResponse(&resp);
                                }
                                let (tab_count, total_count) =
                                    adblock.record_block(&tid_ad, &blocked_host);
                                if tab_count <= 5 || tab_count % 5 == 0 {
                                    let _ = app_emit.emit(
                                        "pulse://browser-adblock-tick",
                                        json!({
                                            "tab_id": tid_ad,
                                            "tab_blocked": tab_count,
                                            "total_blocked": total_count,
                                            "host": blocked_host
                                        }),
                                    );
                                }
                            }
                            Ok(())
                        })),
                        &mut ad_token,
                    );

                    // 2. Native CSP-Immune DOM Scraper & SPA Telemetry Bridge
                    let mut msg_token: i64 = 0;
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
                            if let Ok(val) = serde_json::from_str::<Value>(&text) {
                                if val.get("__pulse_browser_msg").and_then(|v| v.as_str())
                                    == Some("scrape_result")
                                {
                                    if let Some(req_id) =
                                        val.get("request_id").and_then(|v| v.as_str())
                                    {
                                        let sender = pending_ref
                                            .lock()
                                            .ok()
                                            .and_then(|mut m| m.remove(req_id));
                                        if let Some(tx) = sender {
                                            if let Some(err) =
                                                val.get("error").and_then(|v| v.as_str())
                                            {
                                                let _ = tx.send(Err(err.to_string()));
                                            } else if let Some(payload) = val.get("payload") {
                                                let _ = tx.send(Ok(payload.clone()));
                                            } else {
                                                let _ = tx.send(Err("Empty scrape payload".into()));
                                            }
                                        }
                                    }
                                }
                            }
                            let _ = &tid_msg;
                            Ok(())
                        })),
                        &mut msg_token,
                    );
                }
            });
        }
        #[cfg(not(windows))]
        {
            let _ = (wv, app, tab_id);
        }
    }

    pub fn navigate_tab(
        &self,
        app: &AppHandle,
        db: &Database,
        tab_id: &str,
        raw_input: &str,
        bounds_opt: Option<SocialBounds>,
    ) -> Result<BrowserTab, String> {
        let settings = self.get_settings();
        let target_url = if raw_input.trim() == NEWTAB_URL {
            NEWTAB_URL.to_string()
        } else {
            resolve_omnibox_input(raw_input, &settings)
        };

        let (existing_label, stored_bounds) = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter_mut()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| format!("Browser tab not found: {tab_id}"))?;
            tab.url = target_url.clone();
            tab.title = if target_url == NEWTAB_URL {
                "New Tab".to_string()
            } else {
                extract_host(&target_url)
            };
            tab.reader_mode = false;
            tab.last_active_at = Utc::now();
            (tab.webview_label.clone(), rt.last_bounds.clone())
        };

        self.adblock.reset_tab(tab_id);

        if target_url == NEWTAB_URL {
            if let Some(lbl) = existing_label {
                if let Some(wv) = app.get_webview(&lbl) {
                    suspend_browser_webview(&wv);
                    let _ = wv.close();
                }
                if let Ok(mut rt) = self.inner.lock() {
                    if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tab_id) {
                        t.webview_label = None;
                        t.visible = false;
                    }
                }
            }
            let _ = app.emit("pulse://browser-state-changed", ());
            return self
                .list_tabs()
                .into_iter()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| "Tab missing".to_string());
        }

        let _ = db.record_browser_history(&target_url, &extract_host(&target_url));

        if let Some(lbl) = existing_label {
            if let Some(wv) = app.get_webview(&lbl) {
                let parsed = Url::parse(&target_url)
                    .map_err(|e| format!("Invalid target URL `{target_url}`: {e}"))?;
                wv.navigate(parsed).map_err(|e| e.to_string())?;
                let _ = app.emit("pulse://browser-state-changed", ());
                return self
                    .list_tabs()
                    .into_iter()
                    .find(|t| t.id == tab_id)
                    .ok_or_else(|| "Tab missing".to_string());
            }
        }

        if let Some(b) = bounds_opt.or(stored_bounds) {
            return self.activate_tab(app, db, tab_id, b);
        }

        let _ = app.emit("pulse://browser-state-changed", ());
        self.list_tabs()
            .into_iter()
            .find(|t| t.id == tab_id)
            .ok_or_else(|| "Tab missing".to_string())
    }

    pub fn nav_action(&self, app: &AppHandle, tab_id: &str, action: &str) -> Result<(), String> {
        let lbl = browser_label_for(tab_id);
        let wv = app
            .get_webview(&lbl)
            .ok_or_else(|| "Tab is on Startpage or hibernating.".to_string())?;
        match action {
            "back" => wv.eval("window.history.back();").map_err(|e| e.to_string())?,
            "forward" => wv.eval("window.history.forward();").map_err(|e| e.to_string())?,
            "reload" => wv.eval("window.location.reload();").map_err(|e| e.to_string())?,
            "stop" => wv.eval("window.stop();").map_err(|e| e.to_string())?,
            _ => return Err(format!("Unknown browser action: {action}")),
        }
        Ok(())
    }

    pub fn set_tab_muted(&self, app: &AppHandle, tab_id: &str, muted: bool) -> Result<(), String> {
        let lbl = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter_mut()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| format!("Tab not found: {tab_id}"))?;
            tab.muted = muted;
            tab.webview_label.clone()
        };
        if let Some(l) = lbl {
            if let Some(wv) = app.get_webview(&l) {
                apply_browser_mute(&wv, muted);
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(())
    }

    pub fn set_tab_zoom(&self, app: &AppHandle, tab_id: &str, zoom: f64) -> Result<(), String> {
        let clamped = zoom.clamp(0.5, 2.0);
        let lbl = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter_mut()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| format!("Tab not found: {tab_id}"))?;
            tab.zoom_level = clamped;
            tab.webview_label.clone()
        };
        if let Some(l) = lbl {
            if let Some(wv) = app.get_webview(&l) {
                let _ = wv.set_zoom(clamped);
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(())
    }

    pub fn toggle_reader_mode(&self, app: &AppHandle, tab_id: &str) -> Result<bool, String> {
        let (lbl, next_state) = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter_mut()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| format!("Tab not found: {tab_id}"))?;
            tab.reader_mode = !tab.reader_mode;
            (tab.webview_label.clone(), tab.reader_mode)
        };
        if let Some(l) = lbl {
            if let Some(wv) = app.get_webview(&l) {
                let _ = wv.eval(build_reader_mode_js(next_state));
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(next_state)
    }

    pub fn toggle_force_dark(&self, app: &AppHandle, tab_id: &str) -> Result<bool, String> {
        let (lbl, next_state) = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let tab = rt
                .tabs
                .iter_mut()
                .find(|t| t.id == tab_id)
                .ok_or_else(|| format!("Tab not found: {tab_id}"))?;
            tab.force_dark = !tab.force_dark;
            (tab.webview_label.clone(), tab.force_dark)
        };
        if let Some(l) = lbl {
            if let Some(wv) = app.get_webview(&l) {
                let _ = wv.eval(build_force_dark_js(next_state));
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(next_state)
    }

    pub fn find_in_page(&self, app: &AppHandle, tab_id: &str, query: &str) -> Result<(), String> {
        let lbl = browser_label_for(tab_id);
        let wv = app
            .get_webview(&lbl)
            .ok_or_else(|| "Tab is not active".to_string())?;
        let q = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".to_string());
        wv.eval(format!("try {{ window.find({q}, false, false, true); }} catch(_) {{}}"))
            .map_err(|e| e.to_string())
    }

    pub fn sleep_tab(&self, app: &AppHandle, tab_id: &str) -> Result<(), String> {
        let lbl = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            let mut found = None;
            if let Some(t) = rt.tabs.iter_mut().find(|t| t.id == tab_id) {
                found = t.webview_label.take();
                t.visible = false;
            }
            found
        };
        if let Some(l) = lbl {
            if let Some(wv) = app.get_webview(&l) {
                suspend_browser_webview(&wv);
                let _ = wv.close();
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        Ok(())
    }

    pub fn sleep_all(&self, app: &AppHandle) -> usize {
        let mut labels: HashSet<String> = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.epoch = rt.epoch.wrapping_add(1);
            rt.tabs
                .iter_mut()
                .filter_map(|t| {
                    t.visible = false;
                    t.webview_label.take()
                })
                .collect()
        };
        for wv in app.webviews().into_values() {
            let lbl = wv.label().to_string();
            if lbl.starts_with("browser_") {
                labels.insert(lbl);
            }
        }
        let count = labels.len();
        for lbl in labels {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_browser_webview(&wv);
                let _ = wv.close();
            }
        }
        let _ = app.emit("pulse://browser-state-changed", ());
        count
    }

    fn evict_excess_warm_tabs(&self, app: &AppHandle, keep_id: &str, max_others: usize) {
        let to_evict: Vec<String> = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            let mut candidates: Vec<(usize, DateTime<Utc>, String)> = rt
                .tabs
                .iter()
                .enumerate()
                .filter(|(_, t)| t.id != keep_id && !t.pinned && t.webview_label.is_some())
                .filter_map(|(idx, t)| t.webview_label.clone().map(|l| (idx, t.last_active_at, l)))
                .collect();
            if candidates.len() <= max_others {
                return;
            }
            candidates.sort_by_key(|(_, ts, _)| *ts);
            let excess = candidates.len() - max_others;
            candidates
                .into_iter()
                .take(excess)
                .map(|(idx, _, lbl)| {
                    rt.tabs[idx].webview_label = None;
                    rt.tabs[idx].visible = false;
                    lbl
                })
                .collect()
        };
        for lbl in to_evict {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_browser_webview(&wv);
                let _ = wv.close();
            }
        }
    }

    pub fn sync_bounds(&self, app: &AppHandle, bounds: SocialBounds) -> Result<(), String> {
        let active_label = {
            let mut rt = self.inner.lock().map_err(|e| e.to_string())?;
            rt.last_bounds = Some(bounds.clone());
            if rt.overlay_paused {
                return Ok(());
            }
            let active_id = rt.active_tab_id.clone();
            active_id
                .as_deref()
                .and_then(|id| rt.tabs.iter().find(|t| t.id == id))
                .filter(|t| t.visible)
                .and_then(|t| t.webview_label.clone())
        };
        if let Some(lbl) = active_label {
            if let Some(wv) = app.get_webview(&lbl) {
                let _ = wv.set_position(LogicalPosition::new(bounds.x, bounds.y));
                let _ = wv.set_size(LogicalSize::new(
                    bounds.width.max(120.0),
                    bounds.height.max(120.0),
                ));
            }
        }
        Ok(())
    }

    pub fn hide_all(&self, app: &AppHandle) {
        let mut labels: HashSet<String> = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.epoch = rt.epoch.wrapping_add(1);
            rt.tabs
                .iter_mut()
                .filter_map(|t| {
                    t.visible = false;
                    t.webview_label.clone()
                })
                .collect()
        };
        for wv in app.webviews().into_values() {
            let lbl = wv.label().to_string();
            if lbl.starts_with("browser_") {
                labels.insert(lbl);
            }
        }
        for lbl in labels {
            if let Some(wv) = app.get_webview(&lbl) {
                suspend_browser_webview(&wv);
            }
        }
        if let Some(main_wv) = app.get_webview("main") {
            let _ = main_wv.set_focus();
        }
        let _ = app.emit("pulse://browser-state-changed", ());
    }

    pub fn set_overlay_paused(&self, app: &AppHandle, paused: bool) {
        let (active_info, bounds) = {
            let mut rt = match self.inner.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            rt.overlay_paused = paused;
            let active_id = rt.active_tab_id.clone();
            let active = active_id
                .as_deref()
                .and_then(|id| rt.tabs.iter_mut().find(|t| t.id == id))
                .and_then(|t| {
                    t.visible = !paused && t.webview_label.is_some();
                    t.webview_label.clone().map(|l| (l, t.muted))
                });
            (active, rt.last_bounds.clone())
        };
        if let Some((lbl, muted)) = active_info {
            if let Some(wv) = app.get_webview(&lbl) {
                if paused {
                    suspend_browser_webview(&wv);
                } else {
                    if let Some(b) = bounds {
                        let _ = wv.set_position(LogicalPosition::new(b.x, b.y));
                        let _ = wv.set_size(LogicalSize::new(
                            b.width.max(120.0),
                            b.height.max(120.0),
                        ));
                    }
                    apply_browser_mute(&wv, muted);
                    let _ = wv.show();
                }
            }
        }
    }

    pub fn capture_tab_screenshot(
        &self,
        app: &AppHandle,
        db: &Database,
        vault: &AssetVault,
        tab_id: &str,
    ) -> Result<AssetRecord, String> {
        let win = app
            .get_window("main")
            .ok_or_else(|| "Main window unavailable".to_string())?;
        let origin = win.inner_position().map_err(|e| e.to_string())?;
        let scale = win.scale_factor().unwrap_or(1.0);
        let rect = self
            .inner
            .lock()
            .map_err(|e| e.to_string())?
            .last_bounds
            .clone()
            .ok_or_else(|| "Browser viewport bounds not initialized".to_string())?;
        let phys_x = origin.x + (rect.x * scale).round() as i32;
        let phys_y = origin.y + (rect.y * scale).round() as i32;
        let phys_w = (rect.width * scale).round() as i32;
        let phys_h = (rect.height * scale).round() as i32;
        vault.capture_screen_rect(db, phys_x, phys_y, phys_w, phys_h, &format!("web_{tab_id}"))
    }

    /// Dual-Engine Scrape: extracts live rendered DOM from the active Browser tab (works on SPAs,
    /// logged-in feeds, TikTok/YouTube/X/Reddit/ProductHunt!), or falls back to the high-speed
    /// headless Rust scraper when given a standalone URL or sleeping tab.
    pub async fn scrape_and_store(
        &self,
        app: &AppHandle,
        db: &Database,
        tab_id: Option<&str>,
        url_override: Option<&str>,
        custom_selector: Option<&str>,
        recipe_name: Option<&str>,
    ) -> Result<ScrapeSnapshot, String> {
        let raw_payload = if let Some(url_str) = url_override.filter(|u| !u.trim().is_empty()) {
            scrape_url_headless(url_str, custom_selector).await?
        } else {
            let target_tab = {
                let rt = self.inner.lock().map_err(|e| e.to_string())?;
                let id = tab_id
                    .map(|s| s.to_string())
                    .or_else(|| rt.active_tab_id.clone())
                    .ok_or_else(|| "No active browser tab to scrape".to_string())?;
                rt.tabs
                    .iter()
                    .find(|t| t.id == id)
                    .cloned()
                    .ok_or_else(|| format!("Browser tab not found: {id}"))?
            };
            if target_tab.url == NEWTAB_URL {
                return Err("Navigate to a website first before scraping.".to_string());
            }

            // Try Live Rendered DOM extraction first via CSP-immune WebMessageReceived
            if let Some(lbl) = target_tab.webview_label.as_deref() {
                if let Some(wv) = app.get_webview(lbl) {
                    let req_id = format!("scr-{}", &Uuid::new_v4().to_string()[..10]);
                    let (tx, rx) = oneshot::channel();
                    if let Ok(mut map) = self.pending_scrapes.lock() {
                        map.insert(req_id.clone(), tx);
                    }
                    let js = build_live_dom_scrape_script(&req_id, custom_selector);
                    if wv.eval(&js).is_ok() {
                        match tokio::time::timeout(std::time::Duration::from_secs(7), rx).await {
                            Ok(Ok(Ok(payload))) => enrich_scrape_payload(payload),
                            _ => {
                                if let Ok(mut map) = self.pending_scrapes.lock() {
                                    map.remove(&req_id);
                                }
                                scrape_url_headless(&target_tab.url, custom_selector).await?
                            }
                        }
                    } else {
                        if let Ok(mut map) = self.pending_scrapes.lock() {
                            map.remove(&req_id);
                        }
                        scrape_url_headless(&target_tab.url, custom_selector).await?
                    }
                } else {
                    scrape_url_headless(&target_tab.url, custom_selector).await?
                }
            } else {
                scrape_url_headless(&target_tab.url, custom_selector).await?
            }
        };

        let url = raw_payload
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let domain = raw_payload
            .get("domain")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| extract_host(&url));
        let title = raw_payload
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or(&domain)
            .to_string();

        let previous = db.get_latest_scrape_for_url(&url).ok().flatten();
        let diff = compute_scrape_diff(previous.as_ref(), &raw_payload);

        let word_count = raw_payload
            .get("word_count")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let links_count = raw_payload
            .get("links")
            .and_then(|v| v.as_array())
            .map(|a| a.len() as i64)
            .unwrap_or(0);
        let images_count = raw_payload
            .get("images")
            .and_then(|v| v.as_array())
            .map(|a| a.len() as i64)
            .unwrap_or(0);
        let tables_count = raw_payload
            .get("tables")
            .and_then(|v| v.as_array())
            .map(|a| a.len() as i64)
            .unwrap_or(0);
        let items_count = raw_payload
            .get("items")
            .and_then(|v| v.as_array())
            .map(|a| a.len() as i64)
            .unwrap_or(0);

        let summary = json!({
            "source": raw_payload.get("source").and_then(|v| v.as_str()).unwrap_or("live_dom"),
            "description": raw_payload.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            "reading_mins": raw_payload.get("reading_mins").and_then(|v| v.as_i64()).unwrap_or(1),
            "top_keywords": raw_payload.get("top_keywords").cloned().unwrap_or_else(|| json!([])),
            "metrics": raw_payload.get("metrics").cloned().unwrap_or_else(|| json!([])),
            "hashtags": raw_payload.get("hashtags").cloned().unwrap_or_else(|| json!([])),
            "diff_summary": diff.get("summary").and_then(|v| v.as_str()).unwrap_or(""),
        });

        let saved = db.save_scrape_snapshot(
            &url,
            &domain,
            &title,
            recipe_name.unwrap_or(""),
            word_count,
            links_count,
            images_count,
            tables_count,
            items_count,
            &summary.to_string(),
            &raw_payload.to_string(),
            &diff.to_string(),
        )?;

        let _ = app.emit("pulse://browser-scrape-ready", &saved);
        let _ = app.emit("pulse://external-data-mutated", ());
        Ok(saved)
    }

    pub fn spawn_hibernation_reaper(&self, app: AppHandle) {
        let mgr = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(45));
            loop {
                interval.tick().await;
                let now = Utc::now();
                let to_sleep: Vec<String> = {
                    let rt = match mgr.inner.lock() {
                        Ok(g) => g,
                        Err(p) => p.into_inner(),
                    };
                    let timeout_mins = rt.settings.auto_sleep_mins;
                    if timeout_mins <= 0 {
                        continue;
                    }
                    rt.tabs
                        .iter()
                        .filter(|t| {
                            t.webview_label.is_some()
                                && !t.pinned
                                && rt.active_tab_id.as_deref() != Some(t.id.as_str())
                                && (now - t.last_active_at).num_minutes() >= timeout_mins
                        })
                        .map(|t| t.id.clone())
                        .collect()
                };
                for id in to_sleep {
                    let _ = mgr.sleep_tab(&app, &id);
                }
            }
        });
    }
}

pub fn resolve_omnibox_input(raw: &str, settings: &BrowserSettings) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == NEWTAB_URL {
        return NEWTAB_URL.to_string();
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return trimmed.to_string();
    }
    let looks_like_host = !trimmed.contains(' ')
        && (trimmed.contains('.')
            || trimmed.starts_with("localhost")
            || trimmed.starts_with("127.0.0.1"));
    if looks_like_host {
        let candidate = format!("https://{trimmed}");
        if Url::parse(&candidate).is_ok() {
            return candidate;
        }
    }
    let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
    match settings.search_engine.to_ascii_lowercase().as_str() {
        "duckduckgo" => format!("https://duckduckgo.com/?q={encoded}"),
        "brave" => format!("https://search.brave.com/search?q={encoded}"),
        "perplexity" => format!("https://www.perplexity.ai/search?q={encoded}"),
        "bing" => format!("https://www.bing.com/search?q={encoded}"),
        "youtube" => format!("https://www.youtube.com/results?search_query={encoded}"),
        "github" => format!("https://github.com/search?q={encoded}"),
        "reddit" => format!("https://www.reddit.com/search/?q={encoded}"),
        "custom" if settings.custom_search_url.contains("%s") => {
            settings.custom_search_url.replace("%s", &encoded)
        }
        _ => format!("https://www.google.com/search?q={encoded}"),
    }
}

pub fn extract_host(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(normalize_host))
        .unwrap_or_default()
}

fn browser_label_for(tab_id: &str) -> String {
    let clean: String = tab_id
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    format!("browser_{clean}")
}

fn build_browser_init_script(shield_level: &str, force_dark: bool, custom_css: &str) -> String {
    let persist = r#"
        (() => {
            try {
                if (navigator.storage && typeof navigator.storage.persist === 'function') {
                    navigator.storage.persisted().then((ok) => { if (!ok) navigator.storage.persist().catch(() => {}); }).catch(() => {});
                }
            } catch (_) {}
        })();
    "#;
    let cosmetic = build_cosmetic_adblock_js(shield_level);
    let dark = build_force_dark_js(force_dark);
    let css = build_custom_css_js(custom_css);
    format!("{persist}\n{cosmetic}\n{dark}\n{css}")
}

fn build_force_dark_js(enabled: bool) -> String {
    if !enabled {
        return r#"(() => { const s = document.getElementById('pulse-force-dark'); if (s) s.remove(); })();"#.to_string();
    }
    r#"
        (() => {
            const apply = () => {
                let st = document.getElementById('pulse-force-dark');
                if (!st) {
                    st = document.createElement('style');
                    st.id = 'pulse-force-dark';
                    (document.head || document.documentElement).appendChild(st);
                }
                st.textContent = 'html { filter: invert(0.92) hue-rotate(180deg) !important; background: #0a0a0e !important; } img, video, picture, canvas, iframe, svg image { filter: invert(1) hue-rotate(180deg) !important; }';
            };
            apply();
            if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', apply, { once: true });
        })();
    "#.to_string()
}

fn build_reader_mode_js(enabled: bool) -> String {
    if !enabled {
        return r#"(() => { const el = document.getElementById('pulse-reader-overlay'); if (el) el.remove(); })();"#.to_string();
    }
    r#"
        (() => {
            const existing = document.getElementById('pulse-reader-overlay');
            if (existing) existing.remove();
            const src = document.querySelector('article, main, [role="main"]') || document.body;
            const title = document.title || location.hostname;
            const blocks = Array.from(src.querySelectorAll('h1,h2,h3,p,li,blockquote,pre'))
                .map((n) => ({ tag: n.tagName.toLowerCase(), txt: (n.innerText || '').trim() }))
                .filter((b) => b.txt.length > 0)
                .slice(0, 260);
            const ov = document.createElement('div');
            ov.id = 'pulse-reader-overlay';
            ov.style.cssText = 'position:fixed;inset:0;z-index:2147483647;background:#0d0d12;color:#ececf1;overflow-y:auto;padding:48px 24px 96px;font-family:Inter,system-ui,sans-serif;line-height:1.75;';
            const inner = document.createElement('div');
            inner.style.cssText = 'max-width:740px;margin:0 auto;';
            const h = document.createElement('h1');
            h.textContent = title;
            h.style.cssText = 'font-size:28px;font-weight:700;line-height:1.25;margin-bottom:20px;color:#fff;';
            inner.appendChild(h);
            blocks.forEach((b) => {
                const el = document.createElement(b.tag === 'li' ? 'p' : b.tag);
                el.textContent = b.tag === 'li' ? '• ' + b.txt : b.txt;
                el.style.cssText = b.tag.startsWith('h')
                    ? 'font-size:19px;font-weight:600;margin:24px 0 10px;color:#fff;'
                    : 'font-size:15.5px;margin:0 0 14px;color:#d4d4dc;';
                inner.appendChild(el);
            });
            ov.appendChild(inner);
            document.documentElement.appendChild(ov);
        })();
    "#.to_string()
}

fn build_custom_css_js(css: &str) -> String {
    if css.trim().is_empty() {
        return r#"(() => { const s = document.getElementById('pulse-custom-css'); if (s) s.remove(); })();"#.to_string();
    }
    let escaped = css.replace('\\', "\\\\").replace('`', "\\`");
    format!(
        r#"(() => {{
            const apply = () => {{
                let st = document.getElementById('pulse-custom-css');
                if (!st) {{ st = document.createElement('style'); st.id = 'pulse-custom-css'; (document.head || document.documentElement).appendChild(st); }}
                st.textContent = `{escaped}`;
            }};
            apply();
            if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', apply, {{ once: true }});
        }})();"#
    )
}

fn suspend_browser_webview(wv: &Webview) {
    let _ = wv.hide();
    let _ = wv.set_position(LogicalPosition::new(-10000.0, -10000.0));
    let _ = wv.set_size(LogicalSize::new(1.0, 1.0));
    apply_browser_mute(wv, true);
    let _ = wv.eval(
        "try { document.querySelectorAll('video,audio').forEach(el => { if (!el.paused) el.pause(); }); } catch(_) {}",
    );
}

fn apply_browser_mute(wv: &Webview, muted: bool) {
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
    let _ = wv.eval(format!(
        "try {{ document.querySelectorAll('video,audio').forEach(el => {{ el.muted = {muted}; }}); }} catch(_) {{}}"
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_omnibox_urls_and_search_engines_cleanly() {
        let mut s = BrowserSettings::default();
        assert_eq!(resolve_omnibox_input("trends.google.com", &s), "https://trends.google.com");
        assert_eq!(resolve_omnibox_input("https://github.com/DRWN-DEV/pulse", &s), "https://github.com/DRWN-DEV/pulse");
        assert!(resolve_omnibox_input("rust web scraper", &s).starts_with("https://www.google.com/search?q="));
        s.search_engine = "perplexity".to_string();
        assert!(resolve_omnibox_input("ai video trends", &s).starts_with("https://www.perplexity.ai/search?q="));
        s.search_engine = "custom".to_string();
        s.custom_search_url = "https://kagi.com/search?q=%s".to_string();
        assert_eq!(resolve_omnibox_input("pulse os", &s), "https://kagi.com/search?q=pulse+os");
    }
}
